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
use crate::vcs::Commit;
use crate::{Result, bail};

pub mod card;
pub(in crate::api) mod kept;
pub mod narrow;
mod same;
pub mod shown;
pub mod when;
pub use same::{GroupTarget, ONE_BY_ONE, ONLY_SMALL, ReviewGroup, tyr_here};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewArgs {
    /// Items whose links to mark; to list, paths too (`.`: all).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Only links of this reviewed type.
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
    /// Mark this one of a list's `groups`, narrowed as the list was; refused if it changed.
    #[serde(default)]
    pub group: Option<String>,
    /// Only links written in items this CEL query finds.
    #[serde(default)]
    pub query: Option<String>,
    /// List instead of marking.
    #[serde(default)]
    pub list: bool,
    /// List the reviewed links too, each with its review's commit.
    #[serde(default)]
    pub all: bool,
    /// At most this many links listed, `groups` whole; `count` has all.
    #[serde(default)]
    pub limit: Option<usize>,
    /// False: no history read, for no `reviewed_version`.
    #[serde(default = "yes")]
    pub reviewed_version: bool,
    /// With a list: the versions of tyr, model and commit.
    #[serde(default)]
    pub stamp: bool,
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
    /// Where the link stands after this run: `suspect` or `unreviewed` when listed,
    /// `reviewed` once marked.
    pub state: String,
    /// Once marked: where the link stood before, `suspect` or `unreviewed`.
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
    pub diff: Option<String>,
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
    pub command: String,
}

fn none(n: &usize) -> bool {
    *n == 0
}

impl ToThese {
    /// `nothing to review in R-1's own links; 2 links to it are suspect
    /// (`tyr review --list --to R-1`)`.
    pub fn words(&self) -> String {
        match self.items.as_slice() {
            [one] => format!(
                "nothing to review in {one}'s own links; {} (`{}`)",
                self.waiting(),
                self.command
            ),
            many => format!(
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
        command: "tyr review --list".to_string(),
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
        out.command = format!("tyr review --list --to {}", super::command_word(one));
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
    pub command: String,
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
        "{name}{ITEM_CHANGED}; read it again with `tyr show {name}`"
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
    Some(format!(
        "{name} changed while you read it: look again, then R"
    ))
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
    if let Some(t) = &args.link_type
        && !reviewed.contains(&t.as_str())
    {
        let known = if ws.project().model.has_link(t) {
            format!("'{t}' links are not reviewed")
        } else {
            format!("no link type '{t}'")
        };
        bail!(
            InvalidInput,
            "{known}; the reviewed link types are {}",
            reviewed.join(", ")
        );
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
            true => format!("; its other links one at a time: `tyr review {item} --to TARGET`"),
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
        to_these: None,
        findings,
        elsewhere: Vec::new(),
        note: None,
        stamp: None,
    })
}

/// What marking the suspect links among `pending` that are written in the items `named` confirms,
/// by their places: the parts of the target that changed since the review before, and the
/// command that shows them. Those of a path are not looked up, which may be a whole project's;
/// where the history does not tell, there is nothing: it stops no review.
fn confirmed(
    ws: &Workspace,
    pending: &[Pending],
    named: &[usize],
) -> HashMap<usize, (Vec<String>, String)> {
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
pub fn diff_command(ws: &Workspace, item: &super::ItemSummary, commit: &str) -> String {
    let short = commit.get(..8).unwrap_or(commit);
    let mut name = item.full_name();
    // A key that is a file's name too is read as the file.
    if crate::store::exists(&ws.locate(&name)) {
        name = item.id.clone();
    }
    let name = super::command_word(&name);
    let tyr = tyr_here(ws);
    match super::operands(&[&name]).starts_with("-- ") {
        true => format!("{tyr} diff --base {short} -- {name}"),
        false => format!("{tyr} diff {name} --base {short}"),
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
                command: format!("tyr {}review --list", ws.tyr_in(id)),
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
                let to = (review.to.as_deref()).map_or(String::new(), |t| {
                    format!(" --to {}", target_there(ws, t, project))
                });
                format!(
                    "review it there (`tyr {}review {name}{to}`)",
                    ws.tyr_in(project)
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
mod tests {
    use super::*;
    use crate::api::Access;
    use std::path::Path;

    /// Run git in `dir` without the user's configuration.
    fn git(dir: &Path, args: &[&str]) {
        let ok = crate::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    }

    const MODEL: &str = "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - name: refines\n    from: req\n    to: req\n    review: true\n";

    fn id(n: usize) -> String {
        format!("{n:08x}-1111-4111-8111-111111111111")
    }

    /// Item `n` with `text` and links to `targets`.
    fn item(n: usize, text: &str, targets: &[usize]) -> String {
        let links: String = targets
            .iter()
            .map(|t| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(*t)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\n{text}\n\n{links}</tyr-item>\n\n",
            id(n)
        )
    }

    /// The listed links' targets and the summaries of their reviewed versions.
    fn listed(dir: &Path) -> Vec<(String, String)> {
        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = ReviewArgs {
            list: true,
            ..Default::default()
        };
        let r = run(&mut ws, &args).unwrap();
        r.links
            .iter()
            .map(|l| {
                assert_eq!(l.state, "suspect", "{l:?}");
                let v = l.reviewed_version.as_ref().map(|c| c.summary.clone());
                (l.target.key.clone().unwrap(), v.unwrap_or_default())
            })
            .collect()
    }

    /// <tyr-item id="e0184aa2-4757-41c9-8184-769aa663b8c5" type="unittest">
    /// A link is marked only for its target as it was read: with `expected`, the hash `show`
    /// gave, a target changed since is refused as a conflict naming it, also one of another
    /// project, a snapshot behind the file included, and no file changes; with the hash it has
    /// now the link is marked. With what was read of the link's own item too, a change of its text
    /// is refused naming it, and another of its links marked is not. `expected` without `to`, with several items or with a list is
    /// refused.
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marked_only_as_read() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        let model = MODEL.replace("vcs: git\n", "");
        let more = "  - name: satisfies\n    from: req\n    to: ext:creq\n    review: true\n\
                    externals:\n  - id: ext\n    path: ../ext\n";
        std::fs::write(
            home.join("tyr-model.yaml"),
            format!("id: home\n{model}{more}"),
        )
        .unwrap();
        let ext_model = model.split("links:").next().unwrap().replace("req", "creq");
        std::fs::write(ext.join("tyr-model.yaml"), format!("id: ext\n{ext_model}")).unwrap();
        let there = |text: &str| {
            let it = item(9, text, &[]).replace("type=\"req\"", "type=\"creq\"");
            std::fs::write(ext.join("e.md"), it).unwrap();
        };
        let targets = |text: &str| {
            std::fs::write(
                home.join("t.md"),
                item(2, text, &[]) + &item(3, "Other.", &[]),
            )
            .unwrap()
        };
        there("Within 5 s.");
        targets("Within 6 s.");
        let sat = format!(
            "<tyr-link type=\"satisfies\" project=\"ext\" target=\"{}\"/>\n</tyr-item>",
            id(9)
        );
        let source = item(1, "Source.", &[2, 3]).replace("</tyr-item>", &sat);
        std::fs::write(home.join("s.md"), &source).unwrap();
        let source_now = || std::fs::read_to_string(home.join("s.md")).unwrap();

        let open = || Workspace::open(&home, Access::ReadWrite).unwrap();
        let hash = |name: &str| {
            let ws = open();
            ws.item_ref(ws.resolve_any(name).unwrap()).hash()
        };
        let args = |to: &str, expected: &str| ReviewArgs {
            items: vec!["R-1".into()],
            to: Some(to.into()),
            expected: Some(expected.into()),
            ..Default::default()
        };
        for (name, said) in [("R-2", "R-2"), ("ext:R-9", "ext:R-9")] {
            let read = hash(name);
            let mut behind = open();
            match name {
                "R-2" => targets("Within 60 s, or never."),
                _ => there("Within 50 s, or never."),
            }
            for ws in [&mut open(), &mut behind] {
                let e = run(ws, &args(name, &read)).unwrap_err();
                assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
                let start = format!("{said} changed since it was read (its hash is ");
                assert!(e.message.starts_with(&start), "{e}");
                let end = format!("read it again with `tyr show {said}`");
                assert!(e.message.ends_with(&end), "{e}");
                let ui = changed_while_read("R-2", e.kind.name(), &e.message);
                assert_eq!(
                    ui.as_deref(),
                    Some("R-2 changed while you read it: look again, then R")
                );
            }
            assert_eq!(source_now(), source);
        }
        // What was not read is not confirmed by a snapshot behind the file either: read as
        // the file is now, with the snapshot of before.
        let mut behind = open();
        targets("Within 7 s.");
        let e = run(&mut behind, &args("R-2", &hash("R-2"))).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
        assert_eq!(source_now(), source);

        // Of both ends, as a UI reads them at once: the item's text, not its other links. A
        // workspace that has not read the change yet does not mark it either.
        let shown = |to: &str| {
            let j = card::judged(&open(), "R-1", "refines", to).unwrap();
            ReviewArgs {
                expected_item: Some(j.item_read),
                ..args(to, &j.hash)
            }
        };
        let read = shown("R-2");
        let mut behind = open();
        let reworded = source.replace("Source.", "Another source.");
        std::fs::write(home.join("s.md"), &reworded).unwrap();
        for ws in [&mut open(), &mut behind] {
            let e = run(ws, &read).unwrap_err();
            let ui = changed_while_read("R-2", e.kind.name(), &e.message);
            assert_eq!(
                ui.as_deref(),
                Some("R-1 changed while you read it: look again, then R"),
                "{e}"
            );
            assert_eq!(source_now(), reworded);
        }
        let two = ReviewArgs {
            items: vec!["R-1".into(), "R-2".into()],
            expected: None,
            ..read.clone()
        };
        let e = run(&mut open(), &two).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{e}");
        std::fs::write(home.join("s.md"), &source).unwrap();

        let args = |to: &str, hash: &str| ReviewArgs {
            expected: Some(hash.into()),
            to: Some(to.into()),
            ..read.clone()
        };
        for name in ["R-2", "ext:R-9"] {
            let r = run(&mut open(), &args(name, &hash(name))).unwrap();
            assert_eq!((r.links.len(), r.reviewed), (1, true));
        }
        let left = open();
        let w = left.snapshot().world();
        let at = |n: &str| left.resolve_any(n).unwrap();
        let state = |ty: &str, to: &str| waits(&w, at("R-1"), ty, at(to));
        assert_eq!(state("refines", "R-2"), Some(false));
        assert_eq!(state("satisfies", "ext:R-9"), Some(false));
        assert_eq!(state("refines", "R-3"), Some(true));
        assert_eq!(state("satisfies", "R-3"), None);

        // One target read, one link marked.
        let h = hash("R-3");
        for bad in [
            ReviewArgs {
                to: None,
                ..args("R-3", &h)
            },
            ReviewArgs {
                items: vec!["R-1".into(), "R-2".into()],
                ..args("R-3", &h)
            },
            ReviewArgs {
                list: true,
                ..args("R-3", &h)
            },
        ] {
            let e = run(&mut open(), &bad).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{e}");
            assert!(e.message.contains("with `to`"), "{e}");
        }
        // Another refusal is said as it comes.
        assert_eq!(
            changed_while_read("R-2", "conflict", "a.md changed meanwhile"),
            None
        );
        assert_eq!(
            changed_while_read("R-2", "io", "R-2 changed since it was read (its hash is x"),
            None
        );
    }

    /// <tyr-item id="a71d14de-0fa1-4886-b881-b92dbc07a03e" type="unittest">
    /// A listed link says whether its target's history can be read (a marked one does
    /// not), and the reason its target is shown as it is now follows: no version control
    /// for a target of another project that is in no repository; the reviewed version
    /// not among the commits for a target at home, with version control, reviewed before
    /// it was committed.
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reason_follows_the_targets_history() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        let model = format!(
            "id: home\n{MODEL}  - name: satisfies\n    from: req\n    to: ext:creq\n    review: true\n\
             externals:\n  - id: ext\n    path: ../ext\n"
        );
        std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(
            ext.join("tyr-model.yaml"),
            "id: ext\nitems:\n  - name: creq\n    fields:\n      - {name: key, type: string, unique: true}\n",
        )
        .unwrap();
        let ext_item = |text: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"creq\" key=\"E-1\">\n\n{text}\n\n</tyr-item>\n",
                id(9)
            )
        };
        let home_items = |text: &str| {
            let sat = format!(
                "<tyr-link type=\"satisfies\" project=\"ext\" target=\"{}\"/>\n",
                id(9)
            );
            format!(
                "{}{}<tyr-item id=\"{}\" type=\"req\" key=\"R-3\">\n\nOuter.\n\n{sat}</tyr-item>\n",
                item(1, "Source.", &[2]),
                item(2, text, &[]),
                id(3)
            )
        };
        std::fs::write(ext.join("e.md"), ext_item("First.")).unwrap();
        std::fs::write(home.join("a.md"), home_items("First.")).unwrap();
        // Reviewed before anything was committed, then both targets changed.
        let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        let marked = run(&mut ws, &all).unwrap();
        assert_eq!(marked.links.len(), 2, "{marked:?}");
        // Marking does not open any history.
        assert!(marked.links.iter().all(|l| l.history.is_none()));
        let reviewed = std::fs::read_to_string(home.join("a.md")).unwrap();
        std::fs::write(home.join("a.md"), reviewed.replace("First.", "Second.")).unwrap();
        std::fs::write(ext.join("e.md"), ext_item("Second.")).unwrap();
        git(&home, &["init", "-q"]);
        git(&home, &["add", "-A"]);
        git(&home, &["commit", "-qm", "First"]);

        let mut ws = Workspace::open(&home, Access::ReadOnly).unwrap();
        let list = ReviewArgs {
            list: true,
            ..Default::default()
        };
        let r = run(&mut ws, &list).unwrap();
        let link = |key: &str| {
            r.links
                .iter()
                .find(|l| l.target.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("{key} in {:?}", r.links))
        };
        let (at_home, outside) = (link("R-2"), link("E-1"));
        assert_eq!(
            (at_home.state.as_str(), outside.state.as_str()),
            ("suspect", "suspect")
        );
        assert!(at_home.reviewed_version.is_none() && outside.reviewed_version.is_none());
        assert_eq!(
            (at_home.history, outside.history),
            (Some(true), Some(false))
        );
        assert_eq!(at_home.no_diff_reason(), Some(NOT_IN_HISTORY));
        assert_eq!(outside.no_diff_reason(), Some(NO_VCS));
        let json = serde_json::to_value(outside).unwrap();
        assert_eq!(json["history"], false, "{json}");
        assert_eq!(no_diff_reason("unreviewed", false, true), Some(NEVER));
        assert_eq!(no_diff_reason("suspect", true, false), None);
    }

    /// <tyr-item id="b62bd059-6eeb-418d-9bb5-ac87d5a53f4b" type="unittest">
    /// Listing suspect links reads only the target's file at the commit that wrote their
    /// fingerprints, each version once for all the targets in it, even when the target's
    /// last change touched twenty files; a target whose file was renamed since is looked
    /// for from the last commit and followed to its old name.
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// </tyr-item>
    #[test]
    fn listing_reads_each_commit_once() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        // Targets 1–3 in a.md, 4–5 in b.md, their sources in s.md; 18 other files.
        let write = |word: &str| {
            let file = |items: &[usize]| -> String {
                items
                    .iter()
                    .map(|&n| item(n, &format!("Req {n} {word}."), &[]))
                    .collect()
            };
            std::fs::write(dir.join("a.md"), file(&[1, 2, 3])).unwrap();
            std::fs::write(dir.join("b.md"), file(&[4, 5])).unwrap();
            for n in 0..18 {
                std::fs::write(dir.join(format!("f{n}.md")), file(&[100 + n])).unwrap();
            }
        };
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        write("first");
        let sources: String = (1..=5).map(|t| item(10 + t, "Source.", &[t])).collect();
        std::fs::write(dir.join("s.md"), sources).unwrap();
        git(dir, &["init", "-q"]);
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "First"]);
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &all).unwrap().links.len(), 5);
        git(dir, &["commit", "-qam", "Reviewed"]);
        // One commit changes the 20 item files, the 5 targets among them.
        write("second");
        git(dir, &["commit", "-qam", "Second"]);

        let want: Vec<(String, String)> = (1..=5)
            .map(|t| (format!("R-{t}"), "First".to_string()))
            .collect();
        let _ = crate::api::history::take_parsed();
        assert_eq!(listed(dir), want);
        // Each target file at Reviewed, which wrote the fingerprints (First's version
        // of it), once: nothing else.
        let mut parsed = crate::api::history::take_parsed();
        parsed.sort();
        assert_eq!(parsed, ["a.md", "b.md"]);

        // Renamed: the targets in it are followed to the old name, found in the commit that
        // renamed it; every version is still read once.
        git(dir, &["mv", "b.md", "z.md"]);
        git(dir, &["commit", "-qm", "Rename"]);
        assert_eq!(listed(dir), want);
        let mut parsed = crate::api::history::take_parsed();
        parsed.sort();
        // b.md as it was reviewed and as it was renamed, which z.md still is.
        assert_eq!(parsed, ["a.md", "b.md", "b.md", "z.md"]);
    }

    /// <tyr-item id="27fecab0-6f12-4a62-bf17-cf58e0f360f4" type="unittest">
    /// Listing suspect links finds each reviewed version from the commit that wrote the
    /// fingerprints: one search for all the fingerprints of a file, and the target's
    /// history read from there (its last change at or before it, also when that commit
    /// changed it); a link whose fingerprint no commit wrote is looked up from the last
    /// commit, however many changes back. The commits of a file are listed once per start,
    /// for all the targets in it, and what is not committed yet is asked of git once.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn listing_starts_at_the_review_commit() {
        use crate::vcs::testing::{commit_all, git, has_git};
        if !has_git() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        git(dir, &["init", "-q"]);
        let targets = |t: [&str; 4]| -> (String, String) {
            let text = (t.iter().enumerate())
                .map(|(n, x)| item(n + 1, x, &[]))
                .collect();
            ("t.md".to_string(), text)
        };
        // R-1 has two links in s.md; R-4's link is in s2.md, never committed.
        let sources = item(11, "One.", &[1]) + &item(12, "Two.", &[1]);
        let sources = sources + &item(13, "Three.", &[2]) + &item(14, "Four.", &[3]);
        let mut commits = vec![(
            "First".to_string(),
            vec![
                ("tyr-model.yaml".to_string(), MODEL.to_string()),
                targets(["V1.", "A.", "X1.", "W0."]),
                ("s.md".to_string(), sources),
            ],
        )];
        for k in 2..=37 {
            let v = format!("V{k}.");
            commits.push((
                format!("Change {k}"),
                vec![targets([&v, "A.", "X1.", "W0."])],
            ));
        }
        commit_all(dir, &commits);
        std::fs::write(dir.join("s2.md"), item(15, "Five.", &[4])).unwrap();
        // R-2 changed and reviewed in one commit.
        std::fs::write(dir.join("t.md"), targets(["V37.", "B.", "X1.", "W0."]).1).unwrap();
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &all).unwrap().links.len(), 5);
        git(dir, &["commit", "-qam", "Review"]);
        let review = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        // Since: R-1 three changes, R-2 one, R-4 six hundred.
        let mut commits = Vec::new();
        for k in 38..=40 {
            let v = format!("V{k}.");
            commits.push((
                format!("Change {k}"),
                vec![targets([&v, "B.", "X1.", "W0."])],
            ));
        }
        commits.push(("B2".into(), vec![targets(["V40.", "B2.", "X1.", "W0."])]));
        for k in 1..=600 {
            let w = format!("W{k}.");
            commits.push((format!("W{k}"), vec![targets(["V40.", "B2.", "X1.", &w])]));
        }
        commit_all(dir, &commits);
        // R-3: changed, its link reviewed without committing it, then changed again.
        let now = |x: &str| targets(["V40.", "B2.", x, "W600."]).1;
        std::fs::write(dir.join("t.md"), now("X2.")).unwrap();
        git(dir, &["commit", "-qam", "X2"]);
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let one = ReviewArgs {
            items: vec!["R-14".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &one).unwrap().links.len(), 1);
        std::fs::write(dir.join("t.md"), now("X3.")).unwrap();
        git(dir, &["commit", "-qm", "X3", "--", "t.md"]);

        let _ = crate::vcs::take_runs();
        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let list = ReviewArgs {
            list: true,
            ..Default::default()
        };
        let r = run(&mut ws, &list).unwrap();
        let got: Vec<(String, String, String)> = (r.links.iter())
            .map(|l| {
                assert_eq!(l.state, "suspect", "{l:?}");
                let v = l.reviewed_version.as_ref().map(|c| c.summary.clone());
                let key = |s: &ItemSummary| s.key.clone().unwrap();
                (key(&l.item), key(&l.target), v.unwrap_or_default())
            })
            .collect();
        let want = [
            ("R-11", "R-1", "Change 37"),
            ("R-12", "R-1", "Change 37"),
            ("R-13", "R-2", "Review"),
            ("R-14", "R-3", "X2"),
            ("R-15", "R-4", "First"),
        ]
        .map(|(a, b, c)| (a.to_string(), b.to_string(), c.to_string()));
        assert_eq!(got, want);
        let runs = crate::vcs::take_runs();
        let has = |r: &Vec<String>, a: &str| r.iter().any(|x| x.starts_with(a));
        // s.md: Review wrote three of its four, the fourth is in no commit; s2.md in none.
        assert_eq!(runs.iter().filter(|r| has(r, "-S")).count(), 3);
        // The commits of t.md from Review, for R-1 (both its links) and R-2, and from the
        // last commit, for R-3 and R-4; then all that First changed, which made R-4.
        let lists: Vec<(&str, &str)> = (runs.iter())
            .filter(|r| has(r, "--raw"))
            .map(|r| (r[1].as_str(), r.last().unwrap().as_str()))
            .collect();
        let head = git(dir, &["rev-parse", "HEAD"]).trim().to_string();
        let first = git(dir, &["rev-list", "--max-parents=0", "HEAD"]);
        assert_eq!(
            lists,
            [
                (&*review, "./t.md"),
                (&*head, "./t.md"),
                (first.trim(), ".")
            ]
        );
        // Not committed yet in another file: what git says of that is read once too.
        std::fs::rename(dir.join("t.md"), dir.join("u.md")).unwrap();
        let _ = crate::vcs::take_runs();
        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let r = run(&mut ws, &list).unwrap();
        let versions: Vec<String> = (r.links.iter())
            .filter_map(|l| Some(l.reviewed_version.as_ref()?.summary.clone()))
            .collect();
        assert_eq!(versions, want.map(|(_, _, v)| v));
        let runs = crate::vcs::take_runs();
        assert_eq!(runs.iter().filter(|r| r[0] == "diff").count(), 1);
    }

    /// A project for the models of then and now: two requirements and two links to each,
    /// reviewed in commit "Reviewed", which `later` commits follow.
    struct Then {
        tmp: tempfile::TempDir,
        /// The project's directory in the repository, with a `/` at its end.
        at: &'static str,
    }

    impl Then {
        /// `models` are the files of the models, `first` what the requirements are at first,
        /// `reviewed` in the commit of the review.
        fn new(at: &'static str, models: &[(&str, &str)], first: &str, reviewed: &str) -> Then {
            use crate::vcs::testing::{commit_all, git};
            let tmp = tempfile::tempdir().unwrap();
            let t = Then { tmp, at };
            let source = |n: usize| item(n, "Tests it.", &[1, 2]).replace("\"req\"", "\"test\"");
            let mut files = t.files(models, Some(first));
            files.push((format!("{at}s.md"), source(11) + &source(12)));
            git(t.dir(), &["init", "-q"]);
            commit_all(t.dir(), &[("First".into(), files)]);
            if reviewed != first {
                commit_all(t.dir(), &[("Changed".into(), t.files(&[], Some(reviewed)))]);
            }
            let mut ws = Workspace::open(&t.dir().join(at), Access::ReadWrite).unwrap();
            let all = ReviewArgs {
                items: vec![".".into()],
                ..Default::default()
            };
            assert_eq!(run(&mut ws, &all).unwrap().links.len(), 4);
            git(t.dir(), &["commit", "-qam", "Reviewed"]);
            t
        }

        fn dir(&self) -> &Path {
            self.tmp.path()
        }

        /// The models and the requirements, both as `tag` says, to commit.
        fn files(&self, models: &[(&str, &str)], tag: Option<&str>) -> Vec<(String, String)> {
            let models = models.iter().map(|(f, m)| (f.to_string(), m.to_string()));
            let reqs = tag.map(|tag| {
                let one = |n| {
                    format!(
                        "<tyr-item id=\"{}\" {tag}>\nIt holds.\n</tyr-item>\n\n",
                        id(n)
                    )
                };
                (format!("{}t.md", self.at), one(1) + &one(2))
            });
            models.chain(reqs).collect()
        }

        fn commit(&self, summary: &str, models: &[(&str, &str)], tag: Option<&str>) {
            let commit = (summary.to_string(), self.files(models, tag));
            crate::vcs::testing::commit_all(self.dir(), &[commit]);
        }

        /// The version each suspect link was reviewed against (`-`: why there is none), and
        /// the commits whose model was parsed.
        fn found(&self) -> (Vec<String>, Vec<String>) {
            let mut ws = Workspace::open(&self.dir().join(self.at), Access::ReadOnly).unwrap();
            let list = ReviewArgs {
                list: true,
                ..Default::default()
            };
            crate::api::history::take_models();
            let links = run(&mut ws, &list).unwrap().links;
            let of = |l: &ReviewLink| match &l.reviewed_version {
                Some(c) => c.summary.clone(),
                None => format!("- {}", l.no_diff_reason().unwrap()),
            };
            let models = (crate::api::history::take_models().iter())
                .map(|c| crate::vcs::testing::git(self.dir(), &["log", "-1", "--format=%s", c]))
                .map(|s| s.trim().to_string())
                .collect();
            (links.iter().map(of).collect(), models)
        }
    }

    /// The model of [`Then`]'s projects: `req` with its `fields`, and what tests it.
    fn model_of(req: &str, fields: &str) -> String {
        format!(
            "vcs: git\nitems:\n  - name: {req}\n    fields:\n{fields}  - name: test\n    fields:\n      - {{name: key, type: string, unique: true}}\nlinks:\n  - {{name: refines, from: test, to: {req}, review: true}}\n"
        )
    }

    /// <tyr-item id="11655700-83c9-4ee6-a512-f5704023bd01" type="unittest">
    /// A suspect link's reviewed version is found though the model changed since what makes
    /// the fingerprint: a value of a field with several values renamed; a number field
    /// renamed; an item type renamed that has a field with `suspect: false`; a field that
    /// counts only since; and a field given several values in a commit that left the item as it
    /// was, the review after it. The version named is the target's last change before the
    /// review, and each earlier model is parsed once for all the links.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reviewed_version_by_its_own_model() {
        if !crate::vcs::testing::has_git() {
            return;
        }
        let on = |values: &str| {
            format!(
                "      - {{name: on, type: {{type: enum, values: [{values}]}}, multiple: true}}\n"
            )
        };
        let int = |name: &str| format!("      - {{name: {name}, type: int}}\n");
        let status = "      - {name: status, type: string, suspect: false}\n";
        let cases = [
            (
                "a value",
                model_of("req", &on("high, low")),
                r#"type="req" on="high, low""#,
                model_of("req", &on("essential, low")),
                r#"type="req" on="essential, low""#,
            ),
            (
                "a field",
                model_of("req", &int("limit")),
                r#"type="req" limit="5""#,
                model_of("req", &int("most")),
                r#"type="req" most="5""#,
            ),
            (
                "a type",
                model_of("req", status),
                r#"type="req" status="draft""#,
                model_of("sw_req", status),
                r#"type="sw_req" status="draft""#,
            ),
            (
                "what counts",
                model_of("req", status),
                r#"type="req" status="draft""#,
                model_of("req", &status.replace(", suspect: false", "")),
                r#"type="req" status="draft""#,
            ),
        ];
        for (name, then, was, now, is) in &cases {
            let t = Then::new("", &[("tyr-model.yaml", then)], &was.replace('5', "4"), was);
            let wanted = match was.contains('5') {
                true => "Changed",
                false => "First",
            };
            t.commit("Renamed", &[("tyr-model.yaml", now)], Some(is));
            let (found, models) = t.found();
            assert_eq!(found, [wanted; 4], "{name}");
            assert_eq!(models.len(), 1, "{name}: {models:?}");
            // Another model since, which is not asked for to find the version.
            let more = format!("{now}  - {{name: relates}}\n");
            t.commit(
                "More",
                &[("tyr-model.yaml", &more)],
                Some(&is.replace("5", "6")),
            );
            let (found, models) = t.found();
            assert_eq!(found, [wanted; 4], "{name}");
            // When a name alone changed, every model is asked whether it had both names.
            let read: &[&str] = match *name {
                "a value" | "a type" => &["Reviewed", "Renamed"],
                _ => &["Reviewed"],
            };
            assert_eq!(models, read, "{name}");
            // The links in a file no commit has: the walk begins at the last commit and
            // passes "Renamed" on its way, if that changed the items; its model and that
            // of then are read once each.
            std::fs::rename(t.dir().join("s.md"), t.dir().join("s2.md")).unwrap();
            let (found, models) = t.found();
            assert_eq!(found, [wanted; 4], "{name}");
            let read = &["Renamed", wanted][usize::from(was == is)..];
            assert_eq!(models, read, "{name}");
        }

        // The model alone changed before the review: the model of the review tells.
        let one = "      - {name: on, type: string}\n";
        let t = Then::new(
            "",
            &[("tyr-model.yaml", &model_of("req", one))],
            r#"type="req" on="high, low""#,
            r#"type="req" on="high, low""#,
        );
        t.commit(
            "Several",
            &[("tyr-model.yaml", &model_of("req", &on("high, low")))],
            None,
        );
        let mut ws = Workspace::open(t.dir(), Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &all).unwrap().links.len(), 4);
        crate::vcs::testing::git(t.dir(), &["commit", "-qam", "Again"]);
        let now = model_of("req", &on("essential, low"));
        t.commit(
            "Renamed",
            &[("tyr-model.yaml", &now)],
            Some(r#"type="req" on="essential, low""#),
        );
        assert_eq!(t.found().0, ["First"; 4]);
    }

    /// <tyr-item id="eb6a4210-8457-41d7-8c26-9361491e2950" type="unittest">
    /// The version is found by a model that neither the target's commit nor the last one
    /// has, also when the links moved to another file since, so that the commit of their
    /// review is not known; and by the model of a commit where its file had the other name.
    /// Each model is parsed once.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reviewed_version_by_a_model_in_between() {
        use crate::vcs::testing::git;
        if !crate::vcs::testing::has_git() {
            return;
        }
        let on = |values: &str| {
            let on = format!(
                "      - {{name: on, type: {{type: enum, values: [{values}]}}, multiple: true}}\n"
            );
            model_of("req", &on)
        };
        let one = model_of("req", "      - {name: on, type: string}\n");
        let (then, now) = (on("high, low"), on("essential, low"));
        let (was, is) = (
            r#"type="req" on="high, low""#,
            r#"type="req" on="essential, low""#,
        );
        let t = Then::new("", &[("tyr-model.yaml", &one)], was, was);
        t.commit("Several", &[("tyr-model.yaml", &then)], None);
        let mut ws = Workspace::open(t.dir(), Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        assert_eq!(run(&mut ws, &all).unwrap().links.len(), 4);
        git(t.dir(), &["commit", "-qam", "Again"]);
        t.commit("Renamed", &[("tyr-model.yaml", &now)], Some(is));
        git(t.dir(), &["mv", "s.md", "s2.md"]);
        git(t.dir(), &["commit", "-qm", "Moved"]);
        let (found, models) = t.found();
        assert_eq!(found, ["First"; 4]);
        assert_eq!(models, ["First", "Several"]);

        // The model's file renamed with the value.
        let t = Then::new("", &[(".tyr-model.yaml", &then)], was, was);
        git(t.dir(), &["mv", ".tyr-model.yaml", "tyr-model.yaml"]);
        git(t.dir(), &["commit", "-qm", "Moved"]);
        t.commit("Renamed", &[("tyr-model.yaml", &now)], Some(is));
        assert_eq!(t.found().0, ["First"; 4]);
    }

    /// <tyr-item id="e010fe81-faa0-4ea2-8b95-677fbd8800dd" type="unittest">
    /// Where the model of a commit does not load, the versions before it are still found,
    /// and a link reviewed with that model says that its version was not found and that the
    /// model of that time may be why, never that it is not among the commits.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_model_of_then_that_does_not_load() {
        use crate::vcs::testing::git;
        if !crate::vcs::testing::has_git() {
            return;
        }
        let on = |values: &str| {
            let on = format!(
                "      - {{name: on, type: {{type: enum, values: [{values}]}}, multiple: true}}\n"
            );
            model_of("req", &on)
        };
        let (then, now) = (on("high, low"), on("essential, low"));
        let (was, is) = (
            r#"type="req" on="high, low""#,
            r#"type="req" on="essential, low""#,
        );
        let t = Then::new("", &[("tyr-model.yaml", &then)], was, was);
        t.commit(
            "Broken",
            &[("tyr-model.yaml", "items: [")],
            Some(&was.replace("high, ", "")),
        );
        t.commit("Renamed", &[("tyr-model.yaml", &now)], Some(is));
        assert_eq!(t.found().0, ["First"; 4]);

        // The same history with a model at the review that does not load.
        git(t.dir(), &["checkout", "-q", "--orphan", "other", "main~2"]);
        std::fs::write(t.dir().join("tyr-model.yaml"), "items: [").unwrap();
        git(t.dir(), &["commit", "-qam", "Unread"]);
        std::fs::write(t.dir().join("tyr-model.yaml"), &now).unwrap();
        let reqs = t.files(&[], Some(is)).remove(0);
        std::fs::write(t.dir().join(reqs.0), reqs.1).unwrap();
        git(t.dir(), &["commit", "-qam", "Renamed"]);
        let (found, _) = t.found();
        assert_eq!(found, vec![format!("- {NOT_IN_HISTORY}"); 4]);
        assert!(NOT_IN_HISTORY.contains("the model of that time not found"));
    }

    /// <tyr-item id="090048f3-e6f1-4ab6-ba3b-222b0ae147f9" type="unittest">
    /// A value renamed in a definition that another project gives, in the same repository,
    /// is read as that project had it at the commit, though the project's own model file
    /// never changed: the reviewed version is found, and the model is parsed once for each
    /// state of what it takes, not once for each commit.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reviewed_version_by_definitions_taken_then() {
        if !crate::vcs::testing::has_git() {
            return;
        }
        let lib = |values: &str| {
            format!(
                "id: tyr/lib\nfield_types:\n  - {{name: level, type: enum, values: [{values}]}}\n"
            )
        };
        let own = "id: tyr/home\n".to_string()
            + &model_of("req", "      - {name: on, type: level, multiple: true}\n")
            + "externals:\n  - {id: tyr/lib, path: ../lib, uses: {field_types: [level]}}\n";
        let was = r#"type="req" on="high, low""#;
        let models: [(&str, &str); 2] = [
            ("home/tyr-model.yaml", &own),
            ("lib/tyr-model.yaml", &lib("high, low")),
        ];
        let t = Then::new("home/", &models, was, was);
        let now = lib("essential, low");
        let is = was.replace("high", "essential");
        for n in 0..4 {
            let other = was.replace("low", ["low, low", "low"][n % 2]);
            t.commit(&format!("Then {n}"), &[], Some(&other));
        }
        t.commit("Renamed", &[("lib/tyr-model.yaml", &now)], Some(&is));
        // In a file no commit has, so that the walk begins at the last commit.
        let s = t.dir().join("home/s.md");
        std::fs::rename(&s, t.dir().join("home/s2.md")).unwrap();
        let (found, models) = t.found();
        assert_eq!(found, ["Then 3"; 4]);
        assert_eq!(models, ["Renamed", "Then 3"]);
        std::fs::rename(t.dir().join("home/s2.md"), &s).unwrap();
        assert_eq!(t.found().0, ["First"; 4]);
    }

    /// <tyr-item id="6a7ef424-6f14-452e-8afb-84bad2d7503d" type="unittest">
    /// Listing with `reviewed_version: false` gives no suspect link its reviewed version
    /// and runs no `git log`, though it still says that the target's history can be read;
    /// the same link listed alone, with its version, names it.
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// </tyr-item>
    #[test]
    fn listing_without_versions_reads_no_history() {
        use crate::vcs::testing::{commit_all, git, has_git};
        if !has_git() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        git(dir, &["init", "-q"]);
        let files = |target: &str| {
            vec![
                ("tyr-model.yaml".to_string(), MODEL.to_string()),
                ("t.md".to_string(), item(1, target, &[])),
            ]
        };
        let mut first = files("First.");
        first.push((
            "s.md".into(),
            item(11, "Source.", &[1]) + &item(12, "Other.", &[1]),
        ));
        commit_all(dir, &[("First".into(), first)]);
        let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        run(&mut ws, &all).unwrap();
        git(dir, &["commit", "-qam", "Review"]);
        commit_all(dir, &[("Second".into(), files("Second."))]);

        let mut ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let _ = crate::vcs::take_runs();
        let bare = ReviewArgs {
            list: true,
            reviewed_version: false,
            ..Default::default()
        };
        let r = run(&mut ws, &bare).unwrap();
        assert_eq!(r.links.len(), 2);
        for l in &r.links {
            assert_eq!(l.state, "suspect");
            assert!(
                l.reviewed_version.is_none() && l.history == Some(true),
                "{l:?}"
            );
            assert_eq!(l.no_diff_reason(), Some(NOT_IN_HISTORY));
        }
        let runs = crate::vcs::take_runs();
        assert!(!runs.iter().any(|r| r[0] == "log"), "{runs:?}");
        let one = ReviewArgs {
            list: true,
            items: vec!["R-12".into()],
            to: Some("R-1".into()),
            link_type: Some("refines".into()),
            ..Default::default()
        };
        let r = run(&mut ws, &one).unwrap();
        let [l] = r.links.as_slice() else {
            panic!("{r:?}")
        };
        assert_eq!(l.reviewed_version.as_ref().unwrap().summary, "First");
    }

    /// <tyr-item id="062a90b9-d574-41f7-b0f7-1ec18d5eb073" type="unittest">
    /// When an item cannot be marked after another one was (here: gone from its file
    /// since the workspace read it), every file the review wrote is put back as it was,
    /// byte for byte, in the same file and across files, the error says that nothing
    /// was changed, and the workspace shows the links as they were.
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_failed_item_puts_the_files_back() {
        // `gone`: the file and item that another program removes after the workspace
        // read the files; the items before it are written first.
        for (files, gone) in [
            (vec![("a.md", vec![1, 2])], ("a.md", 2)),
            (vec![("a.md", vec![1]), ("b.md", vec![2])], ("b.md", 2)),
        ] {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path();
            std::fs::write(dir.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
            std::fs::write(dir.join("t.md"), item(9, "Target.", &[])).unwrap();
            let text = |items: &[usize]| -> String {
                (items.iter().map(|&n| item(n, "Source.", &[9]))).collect()
            };
            for (f, items) in &files {
                std::fs::write(dir.join(f), text(items)).unwrap();
            }
            let mut ws = Workspace::open(dir, Access::ReadWrite).unwrap();
            let (f, n) = gone;
            let left = text(&[1, 2]).replace(&item(n, "Source.", &[9]), "");
            let left = if f == "a.md" { left } else { String::new() };
            std::fs::write(dir.join(f), &left).unwrap();
            let before: Vec<Vec<u8>> = (files.iter())
                .map(|(f, _)| std::fs::read(dir.join(f)).unwrap())
                .collect();
            let args = ReviewArgs {
                items: vec![".".into()],
                ..Default::default()
            };
            let e = run(&mut ws, &args).unwrap_err();
            assert!(e.message.ends_with("; nothing was changed"), "{e}");
            for ((f, _), was) in files.iter().zip(&before) {
                assert_eq!(&std::fs::read(dir.join(f)).unwrap(), was, "{f}");
            }
            // The workspace reads the files as they are: item 1 still unreviewed.
            let one = ws.resolve("R-1").unwrap();
            assert!(ws.item(one).links[0].reviewed.is_none(), "{files:?}");
        }
    }

    /// <tyr-item id="1da5dc2f-84b4-49c9-afa0-4a2715418169" type="unittest">
    /// A suspect link written in an external project is reviewed there: a write's findings
    /// in the opened project name it with `tyr --project ID review ITEM --to HOME:TARGET`,
    /// and reviewing it from here is refused with that exact command, its `--to` named as
    /// the external names it, also when the external has a key of its own alike; for an
    /// external this model marks `readonly: true`, both give `tyr -C DIR review …` instead.
    /// <tyr-link type="verifies" target="16d03173-d21a-4723-abe2-a1e78acc641a"></tyr-link>
    /// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_externals_link_is_reviewed_there() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        let model = format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n");
        std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(
            ext.join("tyr-model.yaml"),
            "id: ext\nitems:\n  - name: creq\n    fields:\n      - {name: key, type: string, unique: true}\n\
             links:\n  - name: satisfies\n    from: creq\n    to: home:req\n    review: true\n\
             externals:\n  - id: home\n    path: ../home\n",
        )
        .unwrap();
        std::fs::write(home.join("a.md"), item(1, "First.", &[])).unwrap();
        let sat = format!(
            "<tyr-link type=\"satisfies\" project=\"home\" target=\"{}\"/>\n",
            id(1)
        );
        let e1 = format!(
            "<tyr-item id=\"{}\" type=\"creq\" key=\"E-1\">\n\nOuter.\n\n{sat}</tyr-item>\n",
            id(9)
        );
        // A key of the external's own that is also one here: the hints name home's.
        let same = format!(
            "<tyr-item id=\"{}\" type=\"creq\" key=\"R-1\">\n\nSame key.\n\n</tyr-item>\n",
            id(8)
        );
        std::fs::write(ext.join("e.md"), e1 + &same).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        let marked = run(&mut Workspace::open(&ext, Access::ReadWrite).unwrap(), &all).unwrap();
        assert_eq!(marked.links.len(), 1, "{marked:?}");
        std::fs::write(home.join("a.md"), item(1, "Second.", &[])).unwrap();

        let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
        let findings = ws.findings(&[&id(1)], true, false).unwrap();
        assert!(
            findings.contains(
                &"warning[suspect-link]: the link from ext:E-1 to R-1 is suspect now \
                  (`tyr --project ext review E-1 --to home:R-1` once it is checked)"
                    .to_string()
            ),
            "{findings:?}"
        );
        let here = ReviewArgs {
            items: vec!["E-1".into()],
            to: Some("R-1".into()),
            link_type: Some("refines".into()),
            ..Default::default()
        };
        let e = run(&mut ws, &here).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
        assert_eq!(
            e.message,
            "cannot review the links of E-1: it belongs to project 'ext'; review it there \
             (`tyr --project ext review E-1 --to home:R-1`)"
        );
        // The command given works there; `--to R-1` alone would name the external's own.
        let mut there = ReviewArgs {
            items: vec!["E-1".into()],
            to: Some("R-1".into()),
            ..Default::default()
        };
        let mut ext_ws = Workspace::open(&ext, Access::ReadWrite).unwrap();
        assert!(run(&mut ext_ws, &there).unwrap().links.is_empty());
        there.to = Some("home:R-1".into());
        let r = run(&mut ext_ws, &there).unwrap();
        assert_eq!(r.links.len(), 1, "{r:?}");

        // Marked `readonly: true` here: the hints run it in its own directory, where
        // `--project` would refuse the review.
        let model = format!(
            "id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n    readonly: true\n"
        );
        std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(home.join("a.md"), item(1, "Third.", &[])).unwrap();
        let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
        let dir = (ws.snapshot().external("ext").unwrap().location.clone())
            .unwrap()
            .path;
        let own = crate::api::projects::in_own_directory(&dir, "");
        assert_eq!(ws.tyr_in("ext"), format!("{} ", &own["tyr ".len()..]));
        let findings = ws.findings(&[&id(1)], true, false).unwrap();
        assert!(
            findings.contains(&format!(
                "warning[suspect-link]: the link from ext:E-1 to R-1 is suspect now \
                 (`{own} review E-1 --to home:R-1` once it is checked)"
            )),
            "{findings:?}"
        );
        let e = run(&mut ws, &here).unwrap_err();
        assert!(
            e.message
                .ends_with(&format!("(`{own} review E-1 --to home:R-1`)")),
            "{e}"
        );
    }

    /// <tyr-item id="45625371-b479-4b62-b38d-3b0dd8909243" type="unittest">
    /// Listing the links to review counts, per external project, the suspect and
    /// unreviewed links it writes to this project's items, with the command that lists
    /// them there, apart from this project's links; an obsolete source is left out, `--to`
    /// narrows them, `--link` and marking leave them out; a model that reviews no link type
    /// of its own still lists them.
    /// <tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_externals_links_here_are_counted() {
        let tmp = tempfile::tempdir().unwrap();
        let (home, ext) = (tmp.path().join("home"), tmp.path().join("ext"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        let model = format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n");
        std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(
            ext.join("tyr-model.yaml"),
            "id: ext\nname: Outer\nitems:\n  - name: creq\n    fields:\n      - {name: key, type: string, unique: true}\n\
             links:\n  - name: satisfies\n    from: creq\n    to: home:req\n    review: true\n\
             externals:\n  - id: home\n    path: ../home\n",
        )
        .unwrap();
        std::fs::write(
            home.join("a.md"),
            item(1, "First.", &[]) + &item(2, "Two.", &[1]),
        )
        .unwrap();
        let creq = |n: usize, key: &str, target: usize, extra: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"creq\" key=\"{key}\"{extra}>\n\nOuter.\n\n\
                 <tyr-link type=\"satisfies\" project=\"home\" target=\"{}\"/>\n</tyr-item>\n\n",
                id(n),
                id(target)
            )
        };
        let reviewed = creq(9, "E-1", 1, "") + &creq(7, "E-3", 1, " obsolete=\"true\"");
        std::fs::write(ext.join("e.md"), &reviewed).unwrap();
        let all = ReviewArgs {
            items: vec![".".into()],
            ..Default::default()
        };
        run(&mut Workspace::open(&ext, Access::ReadWrite).unwrap(), &all).unwrap();
        // E-2's link is unreviewed; R-1 changes, so E-1's is suspect.
        let marked = std::fs::read_to_string(ext.join("e.md")).unwrap();
        std::fs::write(ext.join("e.md"), marked + &creq(8, "E-2", 2, "")).unwrap();
        std::fs::write(
            home.join("a.md"),
            item(1, "Changed.", &[]) + &item(2, "Two.", &[1]),
        )
        .unwrap();

        let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
        let list = ReviewArgs {
            list: true,
            ..Default::default()
        };
        let r = run(&mut ws, &list).unwrap();
        let here: Vec<_> = r
            .links
            .iter()
            .map(|l| l.item.key.clone().unwrap())
            .collect();
        assert_eq!(here, ["R-2"], "{r:?}");
        let [e] = r.elsewhere.as_slice() else {
            panic!("{r:?}")
        };
        assert_eq!(
            (e.project.as_str(), e.name.as_deref(), e.command.as_str()),
            ("ext", Some("Outer"), "tyr --project ext review --list")
        );
        let links: Vec<_> = (e.links.iter())
            .map(|l| {
                let item = l.item.key.clone().unwrap();
                let target = l.target.key.clone().unwrap();
                (item, l.link_type.as_str(), target, l.state.as_str())
            })
            .collect();
        assert_eq!(
            links,
            [
                ("E-1".to_string(), "satisfies", "R-1".to_string(), "suspect"),
                (
                    "E-2".to_string(),
                    "satisfies",
                    "R-2".to_string(),
                    "unreviewed"
                ),
            ]
        );
        assert_eq!(e.links[0].item.project.as_deref(), Some("ext"));
        assert_eq!(e.waiting("ext"), "2 links from ext wait for review there");
        let to = ReviewArgs {
            to: Some("R-1".into()),
            ..list.clone()
        };
        let r = run(&mut ws, &to).unwrap();
        assert_eq!(r.elsewhere[0].links.len(), 1, "{r:?}");
        assert_eq!(
            r.elsewhere[0].waiting("ext"),
            "1 link from ext waits for review there"
        );
        let typed = ReviewArgs {
            link_type: Some("refines".into()),
            ..list.clone()
        };
        assert!(run(&mut ws, &typed).unwrap().elsewhere.is_empty());
        let r = run(&mut ws, &all).unwrap();
        assert!(r.reviewed && r.elsewhere.is_empty(), "{r:?}");

        // A model that reviews no link type of its own lists them still, with the note;
        // marking refuses.
        let model = format!("id: home\n{MODEL}externals:\n  - id: ext\n    path: ../ext\n");
        let model = model.replace("review: true", "review: false");
        std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
        let mut ws = Workspace::open(&home, Access::ReadWrite).unwrap();
        let r = run(&mut ws, &list).unwrap();
        assert!(
            r.links.is_empty() && r.elsewhere[0].links.len() == 2,
            "{r:?}"
        );
        assert_eq!(r.note.as_deref(), Some(OPT_IN));
        let e = run(&mut ws, &all).unwrap_err();
        assert_eq!(e.message, OPT_IN);
    }

    /// <tyr-item id="c4957993-288e-4177-831a-76d9f2c41a79" type="unittest">
    /// The links to review are grouped for both UIs: a group for each target with suspect links,
    /// in the order of the targets in the project whatever the order of the links, then the
    /// unreviewed ones, of the same targets too; no links, no group. A heading says what
    /// changed, of links reviewed against different versions all of it, and a link of a group
    /// with the same small change is under none.
    /// <tyr-link type="verifies" target="ca1100c3-fefb-489c-86b8-abb2cfbe543e"></tyr-link>
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_are_grouped_by_what_changed() {
        let l = |suspect, target, line| Listed {
            suspect,
            target,
            name: target,
            place: (None, "a.md", line),
            changed: &[],
            grouped: false,
        };
        let links = [
            l(true, "R-2", 9),
            l(false, "R-1", 3),
            l(true, "R-1", 3),
            l(true, "R-2", 9),
        ];
        let head = |t: &str| format!("{t} changed (suspect)");
        assert_eq!(
            groups(&links),
            [
                (head("R-1"), vec![2]),
                (head("R-2"), vec![0, 3]),
                ("Unreviewed".to_string(), vec![1])
            ]
        );
        assert!(groups(&[]).is_empty());

        // What changed since any of the versions reviewed, and nothing of a group's links.
        let (text, both) = (["text".to_string()], ["grade".to_string(), "text".into()]);
        let with = |changed, grouped| Listed {
            changed,
            grouped,
            ..l(true, "R-2", 9)
        };
        let links = [with(&text, false), with(&both, false), with(&text, true)];
        let head = head("R-2") + ": text, grade";
        assert_eq!(groups(&links), [(head, vec![0, 1])]);
        assert!(groups(&[with(&text, true)]).is_empty());
    }

    /// <tyr-item id="563f404c-4dec-4d1e-b367-93285187dcf7" type="unittest">
    /// Laying out the links to review, as opening a group in the terminal UI and every list read
    /// in the browser do, takes work in proportion to their number: with a target each, all to
    /// one target, or half of them in groups with the same small change.
    /// <tyr-link type="verifies" target="a83a9c4c-fe7d-4504-b564-0512f58c5bb7"></tyr-link>
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_are_laid_out_in_linear_time() {
        let text = ["text".to_string()];
        for (shape, targets, every) in [("a target each", 0, 0), ("one", 1, 0), ("half", 0, 2)] {
            let lay = |n: usize| {
                let ids: Vec<String> = (0..n)
                    .map(|i| format!("R-{}", if targets == 0 { i } else { i % targets }))
                    .collect();
                let links: Vec<Listed> = (ids.iter().enumerate())
                    .map(|(i, id)| Listed {
                        suspect: true,
                        target: id,
                        name: id,
                        place: (None, "a.md", i as u64),
                        changed: &text,
                        grouped: every > 0 && i % every == 0,
                    })
                    .collect();
                assert!(!groups(&links).is_empty());
            };
            let g = crate::growth::growth(1000, || lay(1000), || lay(16_000));
            assert!(g.ratio() < crate::growth::LIMIT, "{shape}: {g}");
        }
    }

    /// <tyr-item id="56dccb93-5409-45bd-85a3-eed45a78574c" type="unittest">
    /// Which fields a review counts, for the UIs to say: those of the fingerprint, so not
    /// one marked `suspect: false` nor a derived one, but a field the model does not
    /// have.
    /// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn counted_fields() {
        let d = tempfile::tempdir().unwrap();
        let model = concat!(
            "items:\n  - name: req\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "      - {name: status, type: string, suspect: false}\n",
            "      - {name: long, type: bool, derive: 'size(fields.key) > 9'}\n",
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let p = crate::scan::Project::load(d.path()).unwrap();
        let of = |f| counts(&p.model, "req", f);
        assert!(of("key") && of("unknown") && !of("status") && !of("long"));
        assert_eq!(others("K-7", 2), "Other links to K-7 (2)");
    }
}
