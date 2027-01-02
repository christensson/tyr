//! `tyr review`: confirm links after their targets changed (ADR 0006).
//!
//! Only link types with `review: true` in the model take part. A link of such a type
//! records the fingerprint of its target as reviewed; it is *suspect* when the target has
//! changed since, and *unreviewed* without a fingerprint. Reviewing writes the target's
//! current fingerprint; listing writes nothing.

use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use super::history::{Mark, ReviewedIn, recorded};
use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::graph::{ItemRef, World};
use crate::review::{LinkReview, fingerprint_in, is_fingerprint, link_review};
use crate::shell::Word;
use crate::vcs::Commit;
use crate::{Result, bail};

pub mod card;
pub(in crate::api) mod kept;
pub mod narrow;
mod same;
pub mod shown;
pub mod undo;
pub mod when;
pub use same::{GroupTarget, ONE_BY_ONE, ONLY_SMALL, ReviewGroup, tyr_here};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewArgs {
    /// Items whose links to mark; to list, paths too (`.`: all).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Only links of this type.
    #[serde(default, rename = "link")]
    pub link_type: Option<String>,
    /// Only links to this item.
    #[serde(default)]
    pub to: Option<String>,
    /// `to`'s `hash`: refused if it changed since.
    #[serde(default)]
    pub expected: Option<String>,
    /// The fingerprint of the one item in `items` as it was read ([`item_read`]): refused if its
    /// text or a field that counts changed since. For a UI that has shown it, so in no schema.
    #[serde(default)]
    #[schemars(skip)]
    pub expected_item: Option<String>,
    /// Mark one of a list's `groups`, narrowed alike; refused if it changed.
    #[serde(default)]
    pub group: Option<String>,
    /// Only links of items this CEL query finds.
    #[serde(default)]
    pub query: Option<String>,
    /// List instead of marking.
    #[serde(default)]
    pub list: bool,
    /// List reviewed links too, with their review's commit.
    #[serde(default)]
    pub all: bool,
    /// At most this many links, `groups` whole; `count` has all.
    #[serde(default)]
    pub limit: Option<usize>,
    /// False: no history read, for no `reviewed_version`.
    #[serde(default = "yes")]
    pub reviewed_version: bool,
    /// List with the versions of tyr, model and commit.
    #[serde(default)]
    pub stamp: bool,
    /// Take reviews of `items` back: the links wait again.
    #[serde(default)]
    pub undo: bool,
    /// With `undo`, and in no schema: these marks that a UI made ([`undo::Made`]), all of them or
    /// none, and only where the files hold them still.
    #[serde(default)]
    #[schemars(skip)]
    pub marks: Vec<undo::Made>,
    /// Set by the MCP server, so in no schema: only links that the call names are marked, not
    /// those of a path or a query ([`only_named`]).
    #[serde(default)]
    #[schemars(skip)]
    pub by_assistant: bool,
}

fn yes() -> bool {
    true
}

impl Default for ReviewArgs {
    fn default() -> Self {
        ReviewArgs {
            items: Vec::new(),
            link_type: None,
            to: None,
            expected: None,
            expected_item: None,
            group: None,
            query: None,
            list: false,
            all: false,
            limit: None,
            reviewed_version: true,
            stamp: false,
            undo: false,
            marks: Vec::new(),
            by_assistant: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewLink {
    /// The item the link is written in.
    pub item: ItemSummary,
    #[serde(rename = "type")]
    pub link_type: String,
    /// The link's target (with its project, for one of another project).
    pub target: ItemSummary,
    /// Where the link stands after this run: `suspect` or `unreviewed` when listed or taken
    /// back, `reviewed` once marked.
    pub state: String,
    /// Once marked: where the link stood before, `suspect` or `unreviewed`. Once
    /// taken back: `reviewed`; absent for a link that waited already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    /// When listed, for a suspect link with version control: the commit after which the
    /// target was as the link records it, the version it was reviewed against. What
    /// changed since is `tyr diff TARGET --base` that commit (for a target of another
    /// project, a commit of that project's history). Absent when it is not found in the
    /// history (reviewed before it was committed, say).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_version: Option<Commit>,
    /// When listed: whether the target's history can be read (its project has version
    /// control, or is in the repository of this project's). Without it, what changed since
    /// the review cannot be shown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history: Option<bool>,
    /// With `reviewed_version`, or once marked: what of the target changed since: `type`,
    /// `text`, names of fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// Once a suspect link is marked, of an item named: the command that shows what changed in
    /// the target since the review before, and so what was confirmed. Absent where that
    /// version is not found, as `reviewed_version`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<Word>,
    /// The one of `groups` it is in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// When listed: what to do before judging it, where the copy of the target's project is
    /// another version than the model names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
    /// Marked although the copy of the target's project is another version than the model names
    /// (its `to` was given): which copy the text was that is now confirmed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<String>,
    /// Once marked: the fingerprint of the target that the link records now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mark: Option<String>,
    /// Of a reviewed link (`all`): the commit that recorded the review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_in: Option<ReviewedIn>,
}

/// Why a listed link's target is shown as it is now, and not as a change since its
/// review: the target's project has no version control (no history to read).
pub const NO_VCS: &str = "no version control: what changed cannot be shown";
/// Why a listed link's target is shown as it is now: the version reviewed is not in the
/// target's history, as far as tyr can tell.
pub const NOT_IN_HISTORY: &str = "the reviewed version was not found among the target's \
     commits (it may have been reviewed before it was committed, the history rewritten, or \
     the model of that time not found)";
/// Why a listed link's target is shown as it is now: the link was never reviewed.
pub const NEVER: &str = "unreviewed: the link records no version of its target";

/// Why the target of a listed link in `state` (`suspect`, `unreviewed`) is shown as it is
/// now: `None` when the version reviewed was found (`reviewed`) and what changed since can
/// be shown. `history`: the target's history can be read (`ReviewLink::history`). Every
/// front end says the same.
pub fn no_diff_reason(state: &str, reviewed: bool, history: bool) -> Option<&'static str> {
    if reviewed {
        return None;
    }
    Some(if state == "unreviewed" {
        NEVER
    } else if !history {
        NO_VCS
    } else {
        NOT_IN_HISTORY
    })
}

impl ReviewLink {
    /// Why its target is shown as it is now (`no_diff_reason`).
    pub fn no_diff_reason(&self) -> Option<&'static str> {
        no_diff_reason(
            &self.state,
            self.reviewed_version.is_some(),
            self.history.unwrap_or(false),
        )
    }
}

/// A link of a reviewed type left out because it is not to be reviewed: it is to be
/// retargeted or removed.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewSkip {
    /// The item the link is written in.
    pub item: ItemSummary,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: ItemSummary,
    /// Why: `its target is obsolete` or `the model does not allow it`, or where a conflict is
    /// open (`conflict`).
    pub reason: String,
    /// The target's file holds an unresolved merge conflict: the link may be right, and is
    /// judged once that is resolved.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub conflict: bool,
    /// What to do before judging it ([`ReviewLink::first`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewResult {
    /// The links that needed review: marked reviewed now, unless `list`. With `limit`, those
    /// to judge one by one come first.
    pub links: Vec<ReviewLink>,
    /// When listed, with version control: the links whose targets have only the same small
    /// change, group by group; with `group`, the one that was marked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ReviewGroup>,
    /// How many links need review, when `limit` left some out of `links`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
    /// How many of all the links listed are suspect, for the last line of the text.
    #[serde(skip)]
    pub suspect: usize,
    /// Links that would need review but are not reviewed: their target is obsolete, the
    /// model does not allow them (`check` reports them), or, when marking, their target's
    /// file holds an unresolved merge conflict; left unchanged.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub skipped: Vec<ReviewSkip>,
    /// With `all`: the links whose review is current, which wait for nothing.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub current: Vec<ReviewLink>,
    /// How many there are, when `limit` left some out of `current`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_count: Option<usize>,
    /// Whether the links were marked reviewed (false with `list`).
    pub reviewed: bool,
    /// With `undo`: `links` wait for review now, those with `was` since their review was taken
    /// back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
    /// When the items named have no link of their own to review: the links of this project
    /// *to* them that wait, which are reviewed in the items they are written in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_these: Option<ToThese>,
    /// Once marked: what the write changed in the check about the items reviewed, one line
    /// each as `check` prints it without the place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
    /// When listed (without `link`): the links other projects write to this project's
    /// items (those listed, those `to` names) that wait for review there, one entry per
    /// project. They are reviewed in their own project, not here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elsewhere: Vec<ReviewElsewhere>,
    /// When listed in a project whose model reviews no link type: why nothing waits for
    /// review here, and how to turn review on. The list is empty but for `elsewhere`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// With `stamp`: which tyr, model and commit made the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::stamp::Stamp>,
}

/// The links to items named for review whose own links are all current.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ToThese {
    /// The items that the links go to, by key (else short id).
    pub items: Vec<String>,
    /// How many of the links are suspect.
    #[serde(default, skip_serializing_if = "none")]
    pub suspect: usize,
    /// How many were never reviewed.
    #[serde(default, skip_serializing_if = "none")]
    pub unreviewed: usize,
    /// The command that lists them; with several `items`, every link that waits.
    pub command: crate::shell::Word,
}

fn none(n: &usize) -> bool {
    *n == 0
}

impl ToThese {
    /// `nothing to review in R-1's own links; 2 links to it are suspect
    /// (`tyr review --list --to R-1`)`.
    pub fn words(&self) -> String {
        match self.items.as_slice() {
            [one] => crate::hint!(
                "nothing to review in {one}'s own links; {} (`{}`)",
                self.waiting(),
                self.command
            ),
            many => crate::hint!(
                "nothing to review in the items' own links; {} (`{}`, for {})",
                self.waiting(),
                self.command,
                many.join(", ")
            ),
        }
    }

    /// `2 links to it are suspect`, in the words every front end uses.
    pub fn waiting(&self) -> String {
        let to = if self.items.len() == 1 { "it" } else { "them" };
        let count = |n: usize, state: &str| match n {
            1 => format!("1 link to {to} is {state}"),
            n => format!("{n} links to {to} are {state}"),
        };
        match (self.suspect, self.unreviewed) {
            (s, 0) => count(s, "suspect"),
            (0, u) => count(u, "unreviewed"),
            (s, u) => format!("{}, {u} unreviewed", count(s, "suspect")),
        }
    }
}

/// The links of this project to `items` (its own) that wait for review, of type `link_type`
/// when given; `None` when none does.
pub fn to_these(ws: &Workspace, items: &[usize], link_type: Option<&str>) -> Option<ToThese> {
    let w = ws.snapshot().world();
    let mut out = ToThese {
        items: Vec::new(),
        suspect: 0,
        unreviewed: 0,
        command: "tyr review --list".into(),
    };
    for &i in items {
        let me = ItemRef::local(i);
        let before = (out.suspect, out.unreviewed);
        for e in w.edges(me) {
            if e.outgoing
                || !e.other.is_local()
                || e.other == me
                || link_type.is_some_and(|t| t != w.link(&e).link_type)
            {
                continue;
            }
            match crate::review::edge_word(&w, me, &e) {
                Some("suspect") => out.suspect += 1,
                Some(_) => out.unreviewed += 1,
                None => {}
            }
        }
        if (out.suspect, out.unreviewed) != before {
            let name = crate::graph::unique_name(ws.project(), ws.graph(), ws.item(i));
            out.items.push(name);
        }
    }
    // `--to` takes one item: with more, the whole list, grouped by what changed.
    if let [one] = out.items.as_slice() {
        out.command = crate::words!("tyr review --list {}", super::option_word("--to", one));
    }
    (!out.items.is_empty()).then_some(out)
}

/// The links of another project to this one's items that wait for review there.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ReviewElsewhere {
    /// The project the links are written in, by its id.
    pub project: String,
    /// Its name, when its model has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The command that lists them there: `tyr --project ID review --list` (`tyr -C DIR …`
    /// for an external this project's model marks `readonly: true`).
    pub command: crate::shell::Word,
    /// The links, each with its item in that project, as `links` gives them.
    pub links: Vec<ReviewLink>,
    /// How many there are, when `limit` left some out of `links`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<usize>,
}

impl ReviewResult {
    /// For a list, as `tyr review --list --strict` judges: no link of this project is
    /// suspect or unreviewed, neither one to review nor one under `skipped`. Links other
    /// projects write (`elsewhere`) are reviewed there and do not count.
    pub fn none_waiting(&self) -> bool {
        self.total() == 0 && self.skipped.is_empty()
    }

    /// How many links need review, those `limit` left out too.
    pub fn total(&self) -> usize {
        self.count.unwrap_or(self.links.len())
    }

    /// At most `limit` links, those in no group first: a group names its targets itself.
    fn cut(&mut self, limit: usize) {
        let mut left = limit;
        let mut cut = |links: &mut Vec<ReviewLink>, count: &mut Option<usize>| {
            if links.len() > left {
                *count = Some(links.len());
                links.sort_by_key(|l| l.group.is_some());
                links.truncate(left);
            }
            left -= links.len();
        };
        cut(&mut self.links, &mut self.count);
        for e in &mut self.elsewhere {
            cut(&mut e.links, &mut e.count);
        }
        cut(&mut self.current, &mut self.current_count);
    }
}

impl ReviewElsewhere {
    /// What waits there, in the words every front end uses ([`waiting`]).
    pub fn waiting(&self, name: &str) -> String {
        waiting(self.count.unwrap_or(self.links.len()), name)
    }
}

/// `n` links of project `name` (its id on the command line, its name in the web UI) that
/// wait for review there: `1 link from NAME waits for review there` (`N links … wait …`).
pub fn waiting(n: usize, name: &str) -> String {
    match n {
        1 => format!("1 link from {name} waits for review there"),
        n => format!("{n} links from {name} wait for review there"),
    }
}

/// A listed link as the UIs' lists group it ([`groups`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed<'a> {
    pub suspect: bool,
    /// The target's id and name (its key, else its short id).
    pub target: &'a str,
    pub name: &'a str,
    /// The target's project (none: this one), file and line.
    pub place: (Option<&'a str>, &'a str, u64),
    /// What of the target changed ([`ReviewLink::changed`]), where that is known.
    pub changed: &'a [String],
    /// It is in a group of links with the same small change ([`ReviewLink::group`]).
    pub grouped: bool,
}

/// The links to judge one by one, in both UIs, below the groups of links with the same small
/// change ([`ReviewResult::groups`], whose links are left out): a heading for each target with
/// suspect links, in the order of the targets in the project (so that it stays where it is
/// while its links are reviewed) and with what changed in the target, then the unreviewed
/// links. Each with its links, as places in `links`.
pub fn groups(links: &[Listed]) -> Vec<(String, Vec<usize>)> {
    // The links to each target, looked up: a project can have thousands of targets.
    let mut of: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, l) in links.iter().enumerate() {
        #[cfg(test)]
        crate::growth::step();
        if l.suspect && !l.grouped {
            of.entry(l.target).or_default().push(i);
        }
    }
    let mut targets: Vec<Vec<usize>> = of.into_values().collect();
    crate::sort::by_key(&mut targets, |these| (links[these[0]].place, these[0]));
    let mut out: Vec<(String, Vec<usize>)> = (targets.into_iter())
        .map(|these| {
            // Links reviewed against different versions: all that changed since any of them.
            let mut changed: Vec<&str> = Vec::new();
            for part in these.iter().flat_map(|&i| links[i].changed) {
                #[cfg(test)]
                crate::growth::step();
                if !changed.contains(&part.as_str()) {
                    changed.push(part);
                }
            }
            let what = match changed.is_empty() {
                true => String::new(),
                false => format!(": {}", changed.join(", ")),
            };
            let name = links[these[0]].name;
            (format!("{name} changed (suspect){what}"), these)
        })
        .collect();
    let never: Vec<usize> = (0..links.len()).filter(|&i| !links[i].suspect).collect();
    if !never.is_empty() {
        out.push(("Unreviewed".to_string(), never));
    }
    out
}

/// After the name of the link's own item, in the refusal of a review for its change.
const ITEM_CHANGED: &str = ", the item of the link, changed since it was read";

/// What of `item` a review of one of its links is about: its text and the fields that count, as
/// its fingerprint. Not its hash: another of its links marked or added, or a line moved, is no
/// reason to ask again.
pub fn item_read(ws: &Workspace, item: &str) -> Option<String> {
    let i = ws.resolve(item).ok()?;
    Some(crate::review::fingerprint(&ws.project().model, ws.item(i)))
}

/// Refuse a review of a link of item `i` when what was read of it, `expected`
/// ([`item_read`]), is another by now, also in its file.
fn check_item_read(ws: &Workspace, i: usize, expected: &str) -> Result<()> {
    let it = ws.item(i);
    let model = &ws.project().model;
    if crate::review::fingerprint(model, it) == expected
        && ws.check_expected(i, Some(&it.hash())).is_ok()
    {
        return Ok(());
    }
    let name = ws.summary(i).name();
    bail!(
        Conflict,
        "{}",
        crate::hint!(
            "{name}{ITEM_CHANGED}; read it again with `tyr show {}`",
            super::name_word(&name)
        )
    )
}

/// What the UIs say when `R` is refused because the target, `name`, or the link's own item
/// changed after they were shown: `None` for a refusal (of kind `kind`, `message`) with another
/// reason, said as it comes.
pub fn changed_while_read(name: &str, kind: &str, message: &str) -> Option<String> {
    if kind != crate::ErrorKind::Conflict.name() {
        return None;
    }
    let name = match message.split_once(ITEM_CHANGED) {
        Some((item, _)) => item,
        None => message
            .contains(super::CHANGED_SINCE_READ)
            .then_some(name)?,
    };
    Some(changed_shown(name))
}

/// What the UIs say then, and to the first `R` after somebody else changed the text of `name`,
/// the target or the link's own item, while it was shown.
pub fn changed_shown(name: &str) -> String {
    format!("{name} changed while you read it: look again, then R")
}

/// What the UIs say when `R` on a group of links is refused because no group has its id any
/// more: `None` for a refusal (of kind `kind`, `message`) with another reason.
pub fn group_changed(kind: &str, message: &str) -> Option<&'static str> {
    (kind == crate::ErrorKind::Conflict.name() && message.starts_with(same::NO_GROUP))
        .then_some(GROUP_REFUSED)
}

/// What they say then, and when the group changes while its question is open.
pub const GROUP_REFUSED: &str = "the group changed while you read it: look again, then R";

/// What the UIs say when a rescan changed the group that is selected.
pub const GROUP_CHANGED: &str = "the group shown changed: look again";

/// What the UIs say to the first `key` (`R`, `x`) pressed after what was selected left the
/// list by another's write: it was meant for that, not for the link that stands there now.
pub fn another_selected(key: &str) -> String {
    format!("what you had selected waits no more, another link is selected: look, then {key}")
}

/// What the UIs say once links were marked: how many of the list are left.
pub fn still_waiting(n: usize) -> String {
    match n {
        0 => "nothing left to review".into(),
        n => format!("{n} left"),
    }
}

/// What the UIs' lists say while the groups are worked out, and why they could not be.
pub const LOOKING: &str = "looking for equal changes…";
pub fn cannot_look(why: &str) -> String {
    format!("cannot look for equal changes: {why}")
}

/// What the UIs say to `R` and `x` on a group while the groups are worked out.
pub const STILL_LOOKING: &str = "still looking for equal changes: try again in a moment";

/// What the UIs say to `R` while the target's change is still read: nothing of it was shown.
pub const STILL_READING: &str = "still reading what changed: look, then R";

/// What the UIs say of a link they were pointed at, `link` as they name it, that does not
/// wait for review: reviewed meanwhile, or (`there` false) not in its item any more.
pub fn not_waiting(link: &str, there: bool) -> String {
    match there {
        true => format!("{link} no longer waits for review"),
        false => format!("{link} is no longer there"),
    }
}

/// What both UIs' Review writes over the fields and text of the target that did not change.
pub const UNCHANGED: &str = "As it is now, unchanged since the review";

/// What it says beside a field that is not part of a review ([`counts`]).
pub const NOT_COUNTED: &str = "not part of the review";

/// What Review asks of the link chosen, a `suspect` one or one never reviewed; `narrow`:
/// in few words. With something to do before that (`first`, [`ReviewLink::first`]), what.
pub fn holds(first: bool, suspect: bool, narrow: bool) -> &'static str {
    match (first, suspect, narrow) {
        (true, _, false) => "First get the version of its project that the model names",
        (true, _, true) => "Another version: see check",
        (_, true, false) => "Does it still hold?",
        (_, true, true) => "Still holds?",
        (_, false, _) => "Does it hold?",
    }
}

/// What Review asks of a group of links with the same small change; `narrow`: in few words.
pub fn all_hold(narrow: bool) -> &'static str {
    match narrow {
        false => "Does this change leave them all true?",
        true => "All still true?",
    }
}

/// What is added to what the UIs say of a group left suspect ([`ReviewGroup::stays`]) that is
/// the last of the list.
pub const NOTHING_AFTER: &str = "; nothing comes after them";

/// The heading of the `n` other links to the target, `name`: `Other links to K-7 (2)`.
pub fn others(name: &str, n: usize) -> String {
    format!("Other links to {name} ({n})")
}

/// Whether `field` of an item of type `item_type` is part of a review, as the fingerprint a
/// review writes counts it.
pub fn counts(model: &crate::model::Model, item_type: &str, field: &str) -> bool {
    crate::review::counts(model.item_type(item_type), field)
}

/// Whether the link of type `ty` written in `item` to `target` waits for review (`suspect`
/// or `unreviewed`); `None` when there is no such link.
pub fn waits(w: &World, item: ItemRef, ty: &str, target: ItemRef) -> Option<bool> {
    let mut found = None;
    for e in w.edges(item) {
        if e.outgoing && e.other == target && w.link(&e).link_type == ty {
            let waits = crate::review::edge_word(w, item, &e).is_some();
            found = Some(waits || found == Some(true));
        }
    }
    found
}

/// The hint for a model without a reviewed link type.
pub const OPT_IN: &str =
    "no link type is reviewed: add `review: true` to a link type in tyr-model.yaml";

/// A link that needs review: the item it is written in, its index there, its target, its
/// state.
#[derive(Clone)]
struct Pending {
    item: usize,
    link: usize,
    target: ItemRef,
    state: LinkReview,
    /// The target's file holds an unresolved merge conflict (only when listed).
    conflict: bool,
}

pub fn run(ws: &mut Workspace, args: &ReviewArgs) -> Result<ReviewResult> {
    if args.undo {
        return undo::run(ws, args);
    }
    if !args.marks.is_empty() {
        bail!(InvalidInput, "`marks` are taken back: with `undo` only");
    }
    let lists = args.group.is_none() && (args.list || args.items.is_empty());
    if args.group.is_some()
        && (args.list
            || !args.reviewed_version
            || args.expected.is_some()
            || args.expected_item.is_some())
    {
        bail!(
            InvalidInput,
            "`group` marks one group of a list, as it was listed: leave out `list`, `expected` and `reviewed_version`"
        );
    }
    if args.limit.is_some() && !lists {
        bail!(
            InvalidInput,
            "`limit` shortens a list of the links to review, not a review"
        );
    }
    if args.all && !lists {
        bail!(
            InvalidInput,
            "`all` lists the reviewed links too, and marks none: `tyr review --list --all`"
        );
    }
    if args.stamp && !lists {
        bail!(
            InvalidInput,
            "a stamp names the source of a list, not of a review: list the links with `tyr review --list --stamp`"
        );
    }
    let mut r = marked_or_listed(ws, args)?;
    r.suspect = (r.links.iter())
        .filter(|l| l.state == LinkReview::Suspect.word().unwrap_or_default())
        .count();
    if let Some(limit) = args.limit {
        r.cut(limit);
    }
    r.stamp = super::stamp::if_asked(ws, args.stamp)?;
    Ok(r)
}

fn marked_or_listed(ws: &mut Workspace, args: &ReviewArgs) -> Result<ReviewResult> {
    // First: an item of an external project is reviewed there, whatever this model reviews.
    let (items, named) = items(ws, args)?;
    let reviewed = ws.project().model.reviewed_types();
    if reviewed.is_empty() {
        // Listed: nothing here can wait for review, so the list is empty and says why
        // (ADR 0006); another project's links here are reviewed there, whatever this
        // model. Marking, and a `--link` type, are refused.
        let list = args.group.is_none() && (args.list || args.items.is_empty());
        if list && args.link_type.is_none() {
            let to = match &args.to {
                Some(t) => Some(ws.resolve_any(t)?),
                None => None,
            };
            return Ok(ReviewResult {
                links: Vec::new(),
                groups: Vec::new(),
                count: None,
                suspect: 0,
                skipped: Vec::new(),
                current: Vec::new(),
                current_count: None,
                reviewed: false,
                undone: false,
                to_these: None,
                findings: Vec::new(),
                elsewhere: match args.query {
                    Some(_) => Vec::new(),
                    None => elsewhere(ws, &items, to),
                },
                note: Some(OPT_IN.to_string()),
                stamp: None,
            });
        }
        bail!(NotAllowed, "{OPT_IN}");
    }
    if let Some(t) = &args.link_type {
        reviewed_type(ws, t, &reviewed)?;
    }
    // Without items nothing is marked but a group: the links are listed, as `tyr review`
    // does.
    let list = args.group.is_none() && (args.list || args.items.is_empty());
    if !list {
        ws.require_write("mark links reviewed")?;
        if args.by_assistant && args.group.is_none() {
            only_named(ws, args, &named)?;
        }
    }
    let to = match &args.to {
        Some(t) => Some(ws.resolve_any(t)?),
        None => None,
    };
    if let Some(expected) = args.expected.as_deref().filter(|e| !e.is_empty()) {
        match (to, &items[..]) {
            (Some(to), [_]) if !list => ws.check_expected_ref(to, expected)?,
            _ => bail!(
                InvalidInput,
                "`expected` is the hash of the one target that was read: name one item, and that target with `to`"
            ),
        }
    }
    if let Some(read) = args.expected_item.as_deref().filter(|e| !e.is_empty()) {
        match &items[..] {
            [i] if !list => check_item_read(ws, *i, read)?,
            _ => bail!(
                InvalidInput,
                "`expected_item` is what was read of the one item whose link is marked: name one"
            ),
        }
    }
    let (mut pending, mut skipped) = pending(ws, &items, args.link_type.as_deref(), to, list);
    let mut judged = match (list && args.reviewed_version) || args.group.is_some() {
        true => same::judged(ws, &pending)?,
        false => pending.iter().map(|_| None).collect(),
    };
    let mut groups = same::groups(ws, &pending, &judged, args);
    if let Some(id) = &args.group {
        let (group, links) = same::named(ws, &pending, groups, id, args)?;
        let held: std::collections::HashSet<usize> = links.iter().copied().collect();
        pending = (pending.into_iter().enumerate())
            .filter_map(|(k, p)| held.contains(&k).then_some(p))
            .collect();
        judged = pending.iter().map(|_| None).collect();
        // Not asked about: what a review of these items would say of their other links.
        skipped.clear();
        let all = (0..pending.len()).collect();
        groups = vec![(group, all)];
    }
    // An item named is refused, so that nobody takes its link for reviewed; of a file or a
    // directory the other links are reviewed and these are listed.
    if let Some(s) = skipped
        .iter()
        .find(|s| s.refused && named.contains(&s.item))
        && !list
    {
        let item = ws.summary(s.item).name();
        let others = match pending.iter().any(|p| p.item == s.item) {
            true => crate::hint!(
                "; its other links one at a time: `tyr review {} --to TARGET`",
                super::name_word(&item)
            ),
            false => String::new(),
        };
        let before = match s.conflict {
            true => "resolve it",
            false => "first get that version (see `external-version-differs`)",
        };
        bail!(
            Conflict,
            "{}: {before}, then judge the link {item} {} → {}{others}",
            s.reason,
            ws.item(s.item).links[s.link].link_type,
            ws.summary_ref(s.target).name()
        );
    }
    let w = ws.snapshot().world();
    let skipped: Vec<ReviewSkip> = skipped
        .into_iter()
        .map(|s| ReviewSkip {
            item: ws.summary(s.item),
            link_type: ws.item(s.item).links[s.link].link_type.clone(),
            target: ws.summary_ref(s.target),
            reason: s.reason,
            conflict: s.conflict,
            first: first(&w, s.target),
        })
        .collect();
    let mut group_of: HashMap<usize, &str> = HashMap::new();
    for (g, links) in &groups {
        group_of.extend(links.iter().map(|k| (*k, g.group.as_str())));
    }
    // Whether each target's project has a history, opened once per project, only when
    // listed.
    let mut histories: HashMap<usize, bool> = HashMap::new();
    let mut links = Vec::with_capacity(pending.len());
    for (k, (p, j)) in pending.iter().zip(&judged).enumerate() {
        crate::stop::here();
        let link = &ws.item(p.item).links[p.link];
        let reviewed_version = j.as_ref().map(|j| j.commit.clone());
        let history = list.then(|| {
            reviewed_version.is_some()
                || *histories
                    .entry(p.target.project)
                    .or_insert_with(|| super::history::vcs_of(ws, p.target).is_ok())
        });
        links.push(ReviewLink {
            item: ws.summary(p.item),
            link_type: link.link_type.clone(),
            target: ws.summary_ref(p.target),
            state: p.state.word().unwrap_or_default().to_string(),
            was: None,
            reviewed_version,
            history,
            changed: j.as_ref().map(|j| j.changed.clone()).unwrap_or_default(),
            diff: None,
            group: group_of.get(&k).map(|g| g.to_string()),
            first: list.then(|| first(&w, p.target)).flatten(),
            against: (!list).then(|| other_version(&w, p.target)).flatten(),
            mark: None,
            reviewed_in: None,
        });
    }
    let groups: Vec<ReviewGroup> = groups.into_iter().map(|(g, _)| g).collect();
    if list || pending.is_empty() {
        let current = match args.all {
            true => current(ws, &items, args, to)?,
            false => Vec::new(),
        };
        // `--link` names a link type of this model, not of the others.
        // Nor does a query find items of the others.
        let elsewhere = if list && args.link_type.is_none() && args.query.is_none() {
            elsewhere(ws, &items, to)
        } else {
            Vec::new()
        };
        // Items named one by one, not a file: whoever changed one expects its reviews here.
        let to_these = (links.is_empty()
            && to.is_none()
            && args.query.is_none()
            && args.items.len() == named.len())
        .then(|| to_these(ws, &named, args.link_type.as_deref()))
        .flatten();
        return Ok(ReviewResult {
            links,
            groups,
            count: None,
            suspect: 0,
            skipped,
            current,
            current_count: None,
            reviewed: false,
            undone: false,
            to_these,
            findings: Vec::new(),
            elsewhere,
            note: None,
            stamp: None,
        });
    }
    // Written by the item's id, which two items have.
    for p in &pending {
        if let Some(e) = ws.graph().shared_id(&ws.project().items, p.item) {
            return Err(e);
        }
    }
    // One change per item, with the fingerprints of all its links; each target's is
    // calculated once.
    let world = ws.snapshot().world();
    let mut prints: HashMap<ItemRef, String> = HashMap::new();
    let mut by_item: Vec<(usize, Vec<(usize, String)>)> = Vec::new();
    for p in &pending {
        let print = (prints.entry(p.target))
            .or_insert_with(|| fingerprint_in(&world, p.target))
            .clone();
        match by_item.last_mut().filter(|(i, _)| *i == p.item) {
            Some((_, v)) => v.push((p.link, print)),
            None => by_item.push((p.item, vec![(p.link, print)])),
        }
    }
    let marks: Vec<String> = (pending.iter())
        .filter_map(|p| prints.get(&p.target).cloned())
        .collect();
    let ids: Vec<String> = by_item
        .iter()
        .map(|(i, _)| ws.item(*i).id.clone())
        .collect();
    // Before the write, which takes the fingerprints of the reviews before.
    let seen = match args.reviewed_version && args.group.is_none() && args.query.is_none() {
        true => confirmed(ws, &pending, &named),
        false => HashMap::new(),
    };
    let before = ws.findings_around(&ids, &[])?;
    let changes = (by_item.into_iter())
        .map(|(i, values)| {
            let it = ws.item(i);
            let changes = vec![crate::edit::Change::Reviewed(values)];
            let id = it.id.clone();
            (it.path.clone(), crate::edit::ItemChanges { id, changes })
        })
        .collect();
    // When the read after the writes fails, every file is put back too.
    let after = ws.together(|ws| {
        crate::edit::change_files(&ws.project().model, changes)?;
        crate::edit::written();
        ws.refresh_written()?;
        ws.findings_around(&ids, &[])
    })?;
    let findings = super::new_findings(&before, after);
    let links = (links.into_iter().enumerate())
        .map(|(k, l)| {
            let (changed, diff) = seen.get(&k).cloned().unzip();
            ReviewLink {
                mark: marks.get(k).cloned(),
                was: Some(l.state),
                state: "reviewed".into(),
                changed: changed.unwrap_or_default(),
                diff,
                ..l
            }
        })
        .collect();
    Ok(ReviewResult {
        links,
        groups,
        count: None,
        suspect: 0,
        skipped,
        current: Vec::new(),
        current_count: None,
        reviewed: true,
        undone: false,
        to_these: None,
        findings,
        elsewhere: Vec::new(),
        note: None,
        stamp: None,
    })
}

/// Refuse a link type `t` that is none of the `reviewed` ones.
fn reviewed_type(ws: &Workspace, t: &str, reviewed: &[&str]) -> Result<()> {
    if reviewed.contains(&t) {
        return Ok(());
    }
    let known = match ws.project().model.has_link(t) {
        true => format!("'{t}' links are not reviewed"),
        false => format!("no link type '{t}'"),
    };
    bail!(
        InvalidInput,
        "{known}; the reviewed link types are {}",
        reviewed.join(", ")
    );
}

/// What marking the suspect links among `pending` that are written in the items `named` confirms,
/// by their places: the parts of the target that changed since the review before, and the
/// command that shows them. Those of a path are not looked up, which may be a whole project's;
/// where the history does not tell, there is nothing: it stops no review.
fn confirmed(
    ws: &Workspace,
    pending: &[Pending],
    named: &[usize],
) -> HashMap<usize, (Vec<String>, Word)> {
    let named: std::collections::HashSet<usize> = named.iter().copied().collect();
    let asked: Vec<usize> = (0..pending.len())
        .filter(|&k| pending[k].state == LinkReview::Suspect && named.contains(&pending[k].item))
        .collect();
    let these: Vec<Pending> = asked.iter().map(|&k| pending[k].clone()).collect();
    let found = same::judged(ws, &these).unwrap_or_default();
    (asked.into_iter().zip(found))
        .filter_map(|(k, j)| {
            let j = j?;
            // With its project: an item here can have its key too.
            let target = ws.summary_ref(pending[k].target);
            Some((
                k,
                (j.changed.clone(), diff_command(ws, &target, &j.commit.id)),
            ))
        })
        .collect()
}

/// The command that shows what changed in `item` since `commit`.
pub fn diff_command(ws: &Workspace, item: &super::ItemSummary, commit: &str) -> Word {
    let short = commit.get(..8).unwrap_or(commit);
    let mut name = item.full_name();
    // A key that is a file's name too is read as the file.
    if crate::store::exists(&ws.locate(&name)) {
        name = item.id.clone();
    }
    let name = super::command_word(&name);
    let tyr = tyr_here(ws);
    match super::ends_flags(&super::operands([&name])) {
        true => crate::words!("{} diff --base {short} -- {}", tyr, name),
        false => crate::words!("{} diff {} --base {short}", tyr, name),
    }
}

/// That the copy `target` is read from is another version than the model names, in words; `None`
/// when it is not, or that is not known.
fn other_version(w: &World, target: ItemRef) -> Option<String> {
    let named = w.other_version(target.project);
    let of = named.then(|| super::coverage::OtherVersion::of(w, target.project))?;
    super::coverage::other_version_line(of.as_slice())
}

/// What to do before a link to `target` is judged, where the copy of the target's project is
/// another version than the model names: `check` says the same, and gives no command either.
fn first(w: &World, target: ItemRef) -> Option<String> {
    let id = w.ids[target.project].filter(|_| w.other_version(target.project))?;
    Some(format!(
        "first get the version of project '{id}' that this model names (see `external-version-differs`)"
    ))
}

/// The links of `items` whose review is current, in item and then link order.
pub(in crate::api) fn current_marks(
    ws: &Workspace,
    items: impl IntoIterator<Item = usize>,
    link_type: Option<&str>,
    to: Option<ItemRef>,
) -> Vec<Mark> {
    let w = ws.snapshot().world();
    let mut marks: Vec<Mark> = Vec::new();
    for i in items {
        crate::stop::here();
        let me = ItemRef::local(i);
        let mut these: Vec<Mark> = (w.edges(me).iter())
            .filter(|e| e.outgoing && to.is_none_or(|t| t == e.other))
            .filter(|e| link_type.is_none_or(|t| t == w.link(e).link_type))
            .filter(|e| crate::review::edge_review(&w, me, e) == Some(LinkReview::Current))
            .map(|e| Mark {
                item: me,
                link: e.link,
                target: e.other,
            })
            .collect();
        these.sort_by_key(|m| m.link);
        these.dedup();
        marks.extend(these);
    }
    marks
}

/// [`current_marks`], each with the commit that recorded it.
fn current(
    ws: &Workspace,
    items: &[usize],
    args: &ReviewArgs,
    to: Option<ItemRef>,
) -> Result<Vec<ReviewLink>> {
    let w = ws.snapshot().world();
    let marks = current_marks(ws, items.iter().copied(), args.link_type.as_deref(), to);
    let found = match args.reviewed_version {
        true => recorded(ws, None, &marks)?.into_iter().map(Some).collect(),
        false => vec![None; marks.len()],
    };
    Ok((marks.iter().zip(found))
        .map(|(m, reviewed_in)| ReviewLink {
            item: ws.summary(m.item.item),
            link_type: ws.item(m.item.item).links[m.link].link_type.clone(),
            target: ws.summary_ref(m.target),
            state: "reviewed".into(),
            was: None,
            reviewed_version: None,
            history: None,
            changed: Vec::new(),
            diff: None,
            group: None,
            first: first(&w, m.target),
            against: None,
            mark: None,
            reviewed_in,
        })
        .collect())
}

/// For the suspect links among `pending` whose target's history is this project's (an
/// item of this project, or of an external one in the same repository), the commit
/// that last wrote each recorded fingerprint into the file the link is in, by file and
/// fingerprint: one search per file for all of its links. Nothing without version
/// control.
fn written(ws: &Workspace, pending: &[Pending]) -> Result<HashMap<(String, String), String>> {
    let mut out = HashMap::new();
    let Ok(vcs) = ws.vcs() else {
        return Ok(out);
    };
    let mut repository = None;
    let mut shared: HashMap<usize, bool> = HashMap::new();
    let mut by_file: std::collections::BTreeMap<&str, Vec<&str>> = Default::default();
    for p in pending.iter().filter(|p| p.state == LinkReview::Suspect) {
        let item = ws.item(p.item);
        let Some(recorded) = &item.links[p.link].reviewed else {
            continue;
        };
        let same = p.target.is_local()
            || *shared.entry(p.target.project).or_insert_with(|| {
                let home = repository.get_or_insert_with(|| vcs.repository());
                home.is_some()
                    && (super::history::vcs_of(ws, p.target).ok())
                        .is_some_and(|v| v.repository() == *home)
            });
        if same {
            by_file.entry(&item.file).or_default().push(recorded);
        }
    }
    let model = &ws.project().model;
    let kept = match (&ws.judged, by_file.is_empty()) {
        (Some(kept), false) => Some((kept, kept::AsOf::now(&*vcs, model)?)),
        _ => None,
    };
    for (file, mut texts) in by_file {
        if let Some((kept, as_of)) = &kept {
            texts.sort_unstable();
            texts.dedup();
            texts.retain(|t| {
                let known = kept.written(&model.root, as_of, file, t);
                if let Some(Some(commit)) = &known {
                    out.insert((file.to_string(), t.to_string()), commit.clone());
                }
                known.is_none()
            });
            if texts.is_empty() {
                continue;
            }
        }
        let found = vcs.last_written(file, &texts)?;
        if let Some((kept, as_of)) = &kept {
            for t in texts {
                kept.keep_written(&model.root, as_of, file, t, found.get(t).cloned());
            }
        }
        out.extend((found.into_iter()).map(|(t, commit)| ((file.to_string(), t), commit)));
    }
    Ok(out)
}

/// The links the projects the model lists write to `items` (to `to` only, when given) that wait for
/// review there, as `show` marks them, by project in the order of the projects.
fn elsewhere(ws: &Workspace, items: &[usize], to: Option<ItemRef>) -> Vec<ReviewElsewhere> {
    let snap = ws.snapshot();
    let w = snap.world();
    let mut by: Vec<(usize, Vec<ReviewLink>)> = Vec::new();
    if w.cross.incoming.is_empty() {
        return Vec::new();
    }
    let listed = crate::users::Listed::new(&w);
    let mut add = |i: usize| {
        let me = ItemRef::local(i);
        for &(other, link) in w.cross.incoming.get(&me).into_iter().flatten() {
            if other.is_local() || !listed.sees(other.project) {
                continue;
            }
            let e = crate::graph::WorldEdge {
                other,
                source: other,
                link,
                outgoing: false,
            };
            let Some(state @ ("suspect" | "unreviewed")) = crate::review::edge_word(&w, me, &e)
            else {
                continue;
            };
            let link = ReviewLink {
                item: ws.summary_ref(other),
                link_type: w.item(other).links[link].link_type.clone(),
                target: ws.summary(i),
                state: state.to_string(),
                was: None,
                reviewed_version: None,
                history: None,
                changed: Vec::new(),
                diff: None,
                group: None,
                first: None,
                against: None,
                mark: None,
                reviewed_in: None,
            };
            match by.iter_mut().find(|(p, _)| *p == other.project) {
                Some((_, v)) => v.push(link),
                None => by.push((other.project, vec![link])),
            }
        }
    };
    match to {
        Some(t) if t.is_local() && items.contains(&t.item) => add(t.item),
        Some(_) => {}
        None => items.iter().for_each(|&i| add(i)),
    }
    by.sort_by_key(|(p, _)| *p);
    by.into_iter()
        .filter_map(|(p, links)| {
            let id = w.ids[p]?;
            Some(ReviewElsewhere {
                project: id.to_string(),
                name: w.member(p)?.project.model.name.clone(),
                command: crate::words!("{} review --list", ws.tyr_in(id)),
                links,
                count: None,
            })
        })
        .collect()
}

/// Refuse to mark for an assistant what it did not name: the links below a path, those of what
/// a query finds, or all links of several items. One call would confirm them all unread, the
/// suspect ones too (ADR 0057). `named`: the items named themselves.
fn only_named(ws: &Workspace, args: &ReviewArgs, named: &[usize]) -> Result<()> {
    let path = args.items.iter().find(|a| is_path(ws, a));
    let what = match (path, &args.query) {
        (Some(p), _) => format!("`{p}` would confirm every link below it unread"),
        (None, Some(_)) => "a query would confirm the links of all it finds unread".to_string(),
        (None, None) if args.to.is_none() && named.iter().any(|i| *i != named[0]) => {
            "several items without `to` would confirm all their links unread".to_string()
        }
        _ => return Ok(()),
    };
    bail!(
        NotAllowed,
        "{what}: list them (`tyr review --list`), read both items of each, then confirm one item's \
         link (`tyr review ITEM --to TARGET`), or one `group` of the list. Only the user confirms \
         them all at once, in a terminal (`tyr review .`)"
    )
}

/// Whether `arg` of a review is a path or a glob and names no item.
fn is_path(ws: &Workspace, arg: &str) -> bool {
    arg.contains(['*', '?', '[', '{']) || crate::store::exists(&ws.locate(arg))
}

/// The local items the arguments name, each once, in project order; every item without
/// arguments. Second, those named themselves, not by a file or a directory. An item of another project is refused: it is reviewed in its own project,
/// as the hint's `tyr --project ID review …` does.
fn items(ws: &Workspace, review: &ReviewArgs) -> Result<(Vec<usize>, Vec<usize>)> {
    let args = &review.items;
    let n = ws.project().items.len();
    let found = match &review.query {
        Some(query) => {
            let query = super::list::ListArgs {
                query: Some(query.clone()),
                ..Default::default()
            };
            let mut found = vec![false; n];
            for i in super::list::found(ws, &query)? {
                found[i] = true;
            }
            found
        }
        None => vec![true; n],
    };
    if args.is_empty() {
        return Ok(((0..n).filter(|&i| found[i]).collect(), Vec::new()));
    }
    let mut keep = vec![false; n];
    let mut named = Vec::new();
    for a in args {
        if is_path(ws, a) {
            let scope = Scope::resolve(ws, std::slice::from_ref(a))?;
            for (i, it) in ws.project().items.iter().enumerate() {
                keep[i] |= scope.contains(&it.file);
            }
        } else {
            // `--link` is left out: a link type of this project's model is not the other's.
            let there = |project: &str, name: &str| {
                let to = (review.to.as_deref()).map_or(Word::default(), |t| {
                    let to = target_there(ws, t, project);
                    crate::words!(" {}", crate::shell::option("--to", &to, super::posix_name))
                });
                crate::hint!(
                    "review it there (`{} review {}{}`)",
                    ws.tyr_in(project),
                    super::name_word(name),
                    to
                )
            };
            let i = ws.resolve_own_hinted(a, "review the links of", there)?;
            keep[i] = true;
            named.push(i);
        }
    }
    named.retain(|&i| found[i]);
    Ok(((0..n).filter(|&i| keep[i] && found[i]).collect(), named))
}

/// `--to TARGET` as given here, named as project `there` names it: an item of this project
/// or of a third one as `PROJECT:KEY` (a key there may name an item of its own), one of
/// `there` by its key; as given when it names no item.
fn target_there(ws: &Workspace, target: &str, there: &str) -> String {
    let Ok(r) = ws.resolve_any(target) else {
        return target.to_string();
    };
    let s = ws.summary_ref(r);
    let name = s.key.unwrap_or(s.short_id);
    let project = if r.is_local() {
        ws.project().model.id.clone()
    } else {
        s.project
    };
    match project {
        Some(p) if p != there => format!("{p}:{name}"),
        _ => name,
    }
}

/// A link left out of review: its item, its index there, its target and why.
struct Skipped {
    item: usize,
    link: usize,
    target: ItemRef,
    reason: String,
    /// The link may be right, but must not be judged by what is here now: an item named for it
    /// is refused.
    refused: bool,
    conflict: bool,
}

/// The links of `items` that need review, in item and then link order. Links from
/// obsolete items, dangling links and links of types that are not reviewed are left out,
/// as `check` leaves them out; links that would need review but are not reviewable
/// (`review::not_reviewable`) come second, with the reason, and with them those whose
/// target's file holds an unresolved merge conflict: its fingerprint would be of a text
/// with both sides in it. So do those whose target's project is here as another version than
/// the model names, unless the target is given (`to`). A list (`list`) has both of these as
/// waiting, which they are.
fn pending(
    ws: &Workspace,
    items: &[usize],
    link_type: Option<&str>,
    to: Option<ItemRef>,
    list: bool,
) -> (Vec<Pending>, Vec<Skipped>) {
    let snap = ws.snapshot();
    let w = snap.world();
    let model = &ws.project().model;
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    let conflicts: Vec<_> = (w.members.iter())
        .map(|m| m.map(|m| m.project.open_conflicts()).unwrap_or_default())
        .collect();
    for &i in items {
        let it = ws.item(i);
        if it.obsolete {
            continue;
        }
        let mut edges: Vec<_> = w
            .edges(ItemRef::local(i))
            .into_iter()
            .filter(|e| e.outgoing)
            .collect();
        edges.sort_by_key(|e| e.link);
        edges.dedup_by_key(|e| e.link);
        for e in edges {
            let link = &it.links[e.link];
            if link_type.is_some_and(|t| t != link.link_type) || to.is_some_and(|t| t != e.other) {
                continue;
            }
            let Some(m) = w.member(e.other.project) else {
                continue;
            };
            let state = link_review(model, link, w.item(e.other), &m.project.model);
            // A fingerprint tyr cannot read is an error of `check`, which gives the command
            // that names this link: only that one confirms it.
            let unreadable = !list
                && to.is_some()
                && model.reviewed_type(&link.link_type)
                && (link.reviewed.as_deref()).is_some_and(|r| !is_fingerprint(r));
            let state = match unreadable {
                true => Some(LinkReview::Unreviewed),
                false => state,
            };
            let Some(state @ (LinkReview::Suspect | LinkReview::Unreviewed)) = state else {
                continue;
            };
            let not = crate::review::not_reviewable(ws.project(), it, link, w.item(e.other));
            let file = &w.item(e.other).file;
            let conflict = conflicts[e.other.project].get(file.as_str());
            // A review of the text of another version than the model names; one link and its
            // target typed are marked all the same (ADR 0058).
            let other_version = (!list && to.is_none() && conflict.is_none() && not.is_none())
                .then(|| other_version(&w, e.other))
                .flatten();
            if let Some(reason) = other_version {
                skipped.push(Skipped {
                    item: i,
                    link: e.link,
                    target: e.other,
                    reason,
                    refused: true,
                    conflict: false,
                });
            } else if not.is_some() || (conflict.is_some() && !list) {
                let reason = match (conflict, w.ids[e.other.project]) {
                    (None, _) => not.unwrap_or_default().to_string(),
                    (Some(line), Some(pid)) if !e.other.is_local() => format!(
                        "{file}:{line} of project '{pid}' holds an unresolved merge conflict"
                    ),
                    (Some(line), _) => {
                        format!("{file}:{line} holds an unresolved merge conflict")
                    }
                };
                skipped.push(Skipped {
                    item: i,
                    link: e.link,
                    target: e.other,
                    reason,
                    refused: conflict.is_some(),
                    conflict: conflict.is_some(),
                });
            } else {
                out.push(Pending {
                    item: i,
                    link: e.link,
                    target: e.other,
                    state,
                    conflict: conflict.is_some(),
                });
            }
        }
    }
    (out, skipped)
}

#[cfg(test)]
mod tests;
