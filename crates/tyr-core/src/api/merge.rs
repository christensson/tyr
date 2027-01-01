//! What a merge did not keep (ADR 0068): each item, by its id, as it was where the branches
//! went apart, on each branch and in the merge, compared part by part.
//!
//! Told is what one branch changed and the merge has as it was before, or not at all, unless
//! another branch chose that; and an item that one branch retired while the other changed it.
//! Where both changed the same part and the merge has one of the two, somebody decided that:
//! nothing is said. A place is no part: an item that moved is the same item. White space, and
//! what tyr writes itself (the text of a reference, the rows of a query), are no change.
//!
//! Told too is what it joined (`merge/joined.rs`): a yes beside a text it was not given for.
//!
//! The dangerous errors are a change called gone that is there, and one that is gone and not
//! told. So where the answer is not known (a clone without the commits) it says that, and
//! where the branches went apart at several commits only what holds against each is told.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use schemars::JsonSchema;
use serde::Serialize;

use super::check::in_code::{Committed, committed, marked, still};
use super::diff::{is_marked, short};
use super::history::{At, ScanCache, Scanned, in_project, item_lines, version};
use super::scope::Scope;
use super::{ItemSummary, Workspace, command_word, name_word};
use crate::Result;
use crate::model::Model;
use crate::scan::{Item, canonical_id};
use crate::vcs::{FileChange, FileStatus, Reads, State, Vcs};

mod joined;
pub use joined::Joined;

/// Which merge is asked about.
#[derive(Debug, Clone, Copy)]
pub enum Merge<'a> {
    /// The commit this revision names, when it is a merge.
    Commit(&'a str),
    /// The one that waits for its commit in the work tree.
    Waiting,
}

/// More branches than this are not compared: each pair of them is asked where it went apart.
const MOST_SIDES: usize = 8;

/// The most items a line of `check` names.
const NAMED: usize = 6;

/// What a merge did not keep of what the branches it joined changed, and what it joined that
/// no branch had together.
#[derive(Debug, Clone, Default, Serialize, JsonSchema)]
pub struct NotKept {
    /// The merge; absent while it waits for its commit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub merge: Option<String>,
    /// By branch: what it changed and the merge does not have.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<Side>,
    /// What every branch still had and the merge has not.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<Lost>,
    /// Obsolete or gone in the merge by one branch, though another one changed it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retired: Vec<Retired>,
    /// Decided (`done:`) or reviewed on a branch, and with another content in the merge than on
    /// any branch that has it so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub joined: Vec<Joined>,
    /// Conflicts in code that no branch had, by file and line; `check` alone asks.
    #[serde(skip)]
    #[schemars(skip)]
    in_code: Vec<(String, usize)>,
    /// Why it is not known whether the merge kept everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unknown: Option<String>,
    /// All of this in words, a line each.
    pub lines: Vec<String>,
    /// The ids of those whose key names another item now, or several: named by their id.
    #[serde(skip)]
    #[schemars(skip)]
    reused: BTreeSet<String>,
}

/// What a merge did not keep of one branch.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Side {
    /// The last commit of the branch.
    pub commit: String,
    pub items: Vec<Lost>,
    /// How a command names it.
    #[serde(skip)]
    name: String,
}

/// An item the merge does not have as a branch left it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Lost {
    /// What the branch had done: `changed`, `added` or `removed`.
    pub change: What,
    /// Of a changed item, what is not kept: `text`, a field's name, `link refines R-3`,
    /// `review of refines R-3`, `obsolete`; with `without ` before it where the branch took
    /// it out and it is back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    pub item: ItemSummary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Changed,
    Added,
    Removed,
}

impl What {
    fn word(self) -> &'static str {
        match self {
            What::Added => "added",
            What::Changed => "changed",
            What::Removed => "removed",
        }
    }
}

/// An item that is obsolete or gone in the merge though a branch changed it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Retired {
    /// Not in the merge at all; else it is obsolete there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub removed: bool,
    /// The last commits of the branches that changed it.
    pub changed_by: Vec<String>,
    pub item: ItemSummary,
    /// The version from which the first of them changed it, and that branch as a command
    /// names it.
    #[serde(skip)]
    from: Option<String>,
    #[serde(skip)]
    by: String,
}

impl NotKept {
    fn is_empty(&self) -> bool {
        self.keeps_all() && self.joined.is_empty() && self.unknown.is_none()
    }

    /// Whether nothing is gone, as far as it is known: it only joined what no branch had so.
    pub fn keeps_all(&self) -> bool {
        self.sides.is_empty()
            && self.dropped.is_empty()
            && self.retired.is_empty()
            && self.in_code.is_empty()
    }

    /// Only the items that `keep` takes; `None` when nothing is left to say.
    pub fn only(mut self, keep: impl Fn(&ItemSummary) -> bool) -> Option<NotKept> {
        self.sides
            .iter_mut()
            .for_each(|s| s.items.retain(|l| keep(&l.item)));
        self.sides.retain(|s| !s.items.is_empty());
        self.dropped.retain(|l| keep(&l.item));
        self.retired.retain(|r| keep(&r.item));
        self.joined.retain(|j| keep(&j.item));
        self.lines = self.in_words();
        (!self.is_empty()).then_some(self)
    }

    /// Only the items in `scope`.
    pub(super) fn in_scope(self, scope: &Scope) -> Option<NotKept> {
        self.only(|i| scope.contains(&i.file))
    }

    /// Only what `keep` takes of a changed item's parts.
    pub(super) fn parts(mut self, keep: impl Fn(&str) -> bool) -> Option<NotKept> {
        let lists = self.sides.iter_mut().map(|s| &mut s.items);
        for items in lists.chain([&mut self.dropped]) {
            for l in items.iter_mut() {
                l.parts.retain(|p| keep(p.trim_start_matches(WITHOUT)));
            }
            items.retain(|l| l.change != What::Changed || !l.parts.is_empty());
        }
        self.joined.retain(|j| j.kept_by(&keep));
        self.only(|_| true)
    }

    /// What finds the item in a command: its key, unless that is another's now.
    fn name<'a>(&self, i: &'a ItemSummary) -> &'a str {
        match self.reused.contains(&i.id) {
            true => &i.short_id,
            false => name(i),
        }
    }

    /// The first [`NAMED`] of `items`, each once, and how many there are.
    fn named<'a>(&self, items: impl Iterator<Item = &'a ItemSummary>) -> (String, usize) {
        let mut seen = BTreeSet::new();
        let names: Vec<&str> = (items.filter(|i| seen.insert(i.id.clone())))
            .map(|i| self.name(i))
            .collect();
        let mut said = names[..names.len().min(NAMED)].join(", ");
        if names.len() > NAMED {
            said.push_str(&format!(" and {} more", names.len() - NAMED));
        }
        (said, names.len())
    }

    /// Every item named.
    pub(super) fn items(&self) -> impl Iterator<Item = &ItemSummary> {
        (self.sides.iter().flat_map(|s| &s.items))
            .chain(&self.dropped)
            .map(|l| &l.item)
            .chain(self.retired.iter().map(|r| &r.item))
            .chain(self.joined.iter().map(|j| &j.item))
    }

    /// The same in the words of the log of the one item it is about, below its merge.
    pub(super) fn for_its_log(mut self) -> NotKept {
        let m = self.merge.as_deref().map_or("", short);
        let mut lines = Vec::new();
        for s in &self.sides {
            for l in &s.items {
                let show = match l.change {
                    What::Changed => crate::hint!(
                        " ({}; `tyr diff --base {} --head {m} {}`)",
                        l.parts.join(", "),
                        name_word(&s.name),
                        command_word(self.name(&l.item))
                    ),
                    _ => String::new(),
                };
                lines.push(format!(
                    "not kept: what {} {}{show}",
                    s.name,
                    l.change.word()
                ));
            }
        }
        for l in &self.dropped {
            let parts = match l.parts.is_empty() {
                true => String::new(),
                false => format!(": {}", l.parts.join(", ")),
            };
            lines.push(format!("gone, though no branch removed it{parts}"));
        }
        for r in &self.retired {
            let show = match &r.from {
                Some(from) => crate::hint!(
                    " (`tyr diff --base {} --head {} {}`)",
                    short(from),
                    name_word(&r.by),
                    command_word(self.name(&r.item))
                ),
                None => String::new(),
            };
            let what = if r.removed { "removed" } else { "obsolete" };
            let by: Vec<&str> = r.changed_by.iter().map(|c| short(c)).collect();
            lines.push(format!("{what} here, changed by {}{show}", by.join(", ")));
        }
        lines.extend(self.joined_in_log(m));
        self.lines = lines;
        self
    }

    /// What `tyr diff --commit` says of it, a line each.
    fn in_words(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(why) = &self.unknown {
            out.push(format!(
                "Not looked at whether this merge keeps what its branches changed: {why}"
            ));
            return out;
        }
        let head =
            (self.merge.as_deref()).map_or(String::new(), |m| format!(" --head {}", short(m)));
        let diff = |base: &str, head: &str, item: &ItemSummary| {
            crate::hint!(
                "`tyr diff --base {base}{head} {}`",
                command_word(self.name(item))
            )
        };
        let row = |l: &Lost| {
            let parts = match l.parts.is_empty() {
                true => String::new(),
                false => format!(" ({})", l.parts.join(", ")),
            };
            format!("  {:<8} {}{parts}", l.change.word(), one_line(&l.item))
        };
        for s in &self.sides {
            out.push(format!("Not kept by this merge (what {} brought):", s.name));
            for l in &s.items {
                out.push(match l.change {
                    What::Changed => format!("{}  {}", row(l), diff(&s.name, &head, &l.item)),
                    _ => row(l),
                });
            }
        }
        if !self.dropped.is_empty() {
            out.push("Gone in this merge, though no branch removed it:".into());
            out.extend(self.dropped.iter().map(|l| match l.change {
                What::Changed => row(l),
                _ => format!("  {}", one_line(&l.item)),
            }));
        }
        for removed in [false, true] {
            let mut by: Option<&[String]> = None;
            for r in self.retired.iter().filter(|r| r.removed == removed) {
                if by != Some(&r.changed_by) {
                    by = Some(&r.changed_by);
                    let commits: Vec<&str> = r.changed_by.iter().map(|c| short(c)).collect();
                    let what = if removed { "Removed" } else { "Now obsolete" };
                    out.push(format!("{what} here, changed by {}:", commits.join(", ")));
                }
                let how = match &r.from {
                    Some(from) => {
                        let head = format!(" --head {}", r.by);
                        format!("  {}", diff(short(from), &head, &r.item))
                    }
                    None => String::new(),
                };
                out.push(format!("  {}{how}", one_line(&r.item)));
            }
        }
        out.extend(self.joined_rows(&head));
        out
    }

    /// What `tyr check` says of it beside its report, a line for each kind; none where it is
    /// not known.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        let (this, by) = match &self.merge {
            Some(m) => {
                let m = short(m);
                (
                    format!("the last commit, merge {m},"),
                    format!("the last commit, merge {m},"),
                )
            }
            None => ("this merge".to_string(), "this merge,".to_string()),
        };
        let shows = |bases: Vec<&str>| match &self.merge {
            Some(m) => format!("`tyr diff --commit {}` shows it", short(m)),
            None => {
                let all: Vec<String> = (bases.iter())
                    .map(|b| crate::hint!("`tyr diff --base {}`", name_word(b)))
                    .collect();
                let show = if all.len() == 1 { "shows" } else { "show" };
                format!("{} {show} it", all.join(" and "))
            }
        };
        if !self.sides.is_empty() {
            let items = self.sides.iter().flat_map(|s| &s.items).map(|l| &l.item);
            let bases = self.sides.iter().map(|s| s.name.as_str()).collect();
            out.push(format!(
                "warning: {this} does not keep what a branch changed: {}; {}",
                self.named(items).0,
                shows(bases)
            ));
        }
        if !self.dropped.is_empty() {
            out.push(format!(
                "warning: {this} lacks what no branch removed: {}; {}",
                self.named(self.dropped.iter().map(|l| &l.item)).0,
                shows(vec!["HEAD"])
            ));
        }
        let retired = |removed| self.retired.iter().filter(move |r| r.removed == removed);
        let (names, n) = self.named(retired(false).map(|r| &r.item));
        if let Some(first) = retired(false).next() {
            let (are, them) = are(n);
            let (one, it) = if n == 1 {
                ("it", "it")
            } else {
                ("one", "them")
            };
            out.push(crate::hint!(
                "warning: {names} {are} obsolete by {by} and the other branch changed {them}; \
                 bring {one} back (`tyr obsolete {} --undo`) or leave {it} so on purpose",
                command_word(self.name(&first.item)),
            ));
        }
        let (names, n) = self.named(retired(true).map(|r| &r.item));
        if let Some(first) = retired(true).next() {
            let (are, them) = are(n);
            let how = match (&self.merge, &first.from) {
                (Some(m), _) => format!("`tyr diff --commit {}` shows how", short(m)),
                (None, Some(from)) => crate::hint!(
                    "`tyr diff --base {} --head {}` shows how",
                    short(from),
                    name_word(&first.by)
                ),
                (None, None) => "look whether that is meant".into(),
            };
            out.push(format!(
                "warning: {names} {are} gone by {by} and the other branch changed {them}; {how}"
            ));
        }
        out.extend(self.joined_warnings(&by));
        out.extend(self.joined_reviews_warning(&this, shows));
        if !self.in_code.is_empty() {
            let all = &self.in_code;
            let places: Vec<String> = (all.iter().take(NAMED))
                .map(|(file, line)| format!("{file}:{line}"))
                .collect();
            let more = match all.len() > NAMED {
                true => format!(" and {} more", all.len() - NAMED),
                false => String::new(),
            };
            let (is, them) = match all.len() {
                1 => ("a conflict", "it"),
                _ => ("conflicts", "them"),
            };
            out.push(format!(
                "warning: {this} has {is} in code that no branch had: {}{more}; resolve {them}, or \
                 leave an example as it is",
                places.join(", ")
            ));
        }
        out
    }
}

fn are(n: usize) -> (&'static str, &'static str) {
    if n == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    }
}

/// What a part is said with when a branch had taken it out.
const WITHOUT: &str = "without ";

fn name(i: &ItemSummary) -> &str {
    i.key.as_deref().unwrap_or(&i.short_id)
}

fn one_line(i: &ItemSummary) -> String {
    let key = (i.key.as_ref()).map_or(String::new(), |k| format!("{k} "));
    let obsolete = if i.obsolete { " (obsolete)" } else { "" };
    format!("{key}{} {}  {}{obsolete}", i.short_id, i.item_type, i.title)
}

/// What the last commit of the project, or the merge that waits for its commit, does not keep,
/// for `check`; `None` when neither is a merge, all is kept, or it is not known. What the
/// files have back since the commit is left out.
pub fn of_the_last(ws: &Workspace) -> Option<NotKept> {
    let project = ws.project();
    if crate::vcs::merging(&project.model) {
        // Its files hold both sides until then.
        if project.in_conflict() {
            return None;
        }
        let vcs = ws.vcs().ok()?;
        let mut look = Look::at(ws, vcs.as_ref(), Merge::Waiting, None).ok()??;
        look.of_now = true;
        return told(look.run());
    }
    of_commit(ws, &crate::vcs::last_made_on(&project.model)?)
}

/// [`of_the_last`] of the last commit, known to be `made` on these.
fn of_commit(ws: &Workspace, made: &(String, Vec<String>)) -> Option<NotKept> {
    if made.1.len() < 2 {
        return None;
    }
    let vcs = ws.vcs().ok()?;
    let mut look = Look::of(ws, vcs.as_ref(), Some(made.0.clone()), made.1.clone(), None);
    (look.beside, look.of_now) = (true, true);
    let kept = told(look.run());
    let in_code = committed(ws, vcs.as_ref(), &made.0, &made.1).unwrap_or_default();
    with_code(ws, made, kept, &in_code)
}

/// `kept`, and the conflicts in code of the commit `made`, in the files `in_code`, that are
/// still there.
fn with_code(
    ws: &Workspace,
    made: &(String, Vec<String>),
    kept: Option<NotKept>,
    in_code: &[Committed],
) -> Option<NotKept> {
    let in_code = still(ws, in_code);
    if in_code.is_empty() {
        return kept;
    }
    let mut out = kept.unwrap_or_default();
    out.merge = Some(made.0.clone());
    out.in_code = in_code;
    Some(out)
}

/// [`of_the_last`] for the project in `root`, which a caller without its workspace asks about:
/// it is read only where there is a merge to compare.
pub fn of_the_last_in(root: &std::path::Path, locations: &super::Locations) -> Vec<String> {
    let there = || -> Option<Vec<String>> {
        let model = Model::load(&crate::model::index::model_in(root).ok()??).ok()?;
        let _once = crate::vcs::once();
        if !crate::vcs::merging(&model) && crate::vcs::last_made_on(&model)?.1.len() < 2 {
            return None;
        }
        let ws = Workspace::open_in(root, super::Access::ReadOnly, locations.clone()).ok()?;
        Some(of_the_last(&ws)?.warnings())
    };
    there().unwrap_or_default()
}

/// What the user interfaces show above Check of the last merge ([`NotKept::warnings`]), asked
/// of version control again only when the state of the history is another: one question for all
/// projects of a repository, whose states are the same.
#[derive(Default)]
pub struct Watching {
    seen: Vec<Seen>,
}

struct Seen {
    state: State,
    made: Option<(String, Vec<String>)>,
    /// The projects, by their roots, of which the last commit keeps everything: whatever
    /// their files are by now.
    kept: BTreeSet<std::path::PathBuf>,
    /// Those of which it does not, or joined what no branch had together: what the files have by
    /// now is compared each time.
    told: BTreeSet<std::path::PathBuf>,
    /// By project: the files with what looks like a conflict in code, and those of them in
    /// which the last commit has one.
    in_code: HashMap<std::path::PathBuf, (Vec<String>, Vec<Committed>)>,
}

/// How many states of histories are remembered: the repositories of one server.
const STATES: usize = 8;

impl Watching {
    /// What to say of the project of `ws`, whose history was at `state` before this is asked.
    pub fn warnings(&mut self, ws: &Workspace, state: &State) -> Vec<String> {
        let model = &ws.project().model;
        if model.vcs.is_none() {
            return Vec::new();
        }
        let _once = crate::vcs::once();
        if crate::vcs::merging(model) {
            return of_the_last(ws).map_or(Vec::new(), |n| n.warnings());
        }
        // Where the repository is is not known: neither is when to ask again.
        if state.is_empty() {
            return Vec::new();
        }
        let known = self.seen.iter().position(|s| s.state == *state);
        let at = known.unwrap_or_else(|| {
            if self.seen.len() >= STATES {
                self.seen.remove(0);
            }
            self.seen.push(Seen {
                state: state.clone(),
                made: crate::vcs::last_made_on(model),
                kept: BTreeSet::new(),
                told: BTreeSet::new(),
                in_code: HashMap::new(),
            });
            self.seen.len() - 1
        });
        let seen = &mut self.seen[at];
        let Some(made) = seen.made.as_ref().filter(|m| m.1.len() > 1) else {
            return Vec::new();
        };
        let root = &model.root;
        if seen.told.contains(root) {
            return of_commit(ws, made).map_or(Vec::new(), |n| n.warnings());
        }
        let looked = marked(ws);
        let known = (seen.in_code.get(root)).is_some_and(|(files, _)| files == looked);
        if seen.kept.contains(root) && (known || looked.is_empty()) {
            let in_code = seen.in_code.get(root).map_or(&[][..], |(_, c)| c);
            return with_code(ws, made, None, in_code).map_or(Vec::new(), |n| n.warnings());
        }
        let Ok(vcs) = ws.vcs() else {
            return Vec::new();
        };
        if !known {
            let found = committed(ws, vcs.as_ref(), &made.0, &made.1).unwrap_or_default();
            (seen.in_code).insert(root.clone(), (looked.to_vec(), found));
        }
        let in_code = &seen.in_code[root].1;
        let kept = match seen.kept.contains(root) {
            true => None,
            false => {
                let found = Look::of(ws, vcs.as_ref(), Some(made.0.clone()), made.1.clone(), None);
                match told(found.run()) {
                    None => {
                        seen.kept.insert(root.clone());
                        None
                    }
                    Some(_) => {
                        seen.told.insert(root.clone());
                        return of_commit(ws, made).map_or(Vec::new(), |n| n.warnings());
                    }
                }
            }
        };
        with_code(ws, made, kept, in_code).map_or(Vec::new(), |n| n.warnings())
    }
}

fn told(found: Result<Option<NotKept>>) -> Option<NotKept> {
    found.ok().flatten().filter(|n| n.unknown.is_none())
}

/// What `merge` does not keep of the project's items; `None` when it is no merge, and when it
/// keeps all. `only`: of the item with this id alone.
pub fn not_kept(
    ws: &Workspace,
    vcs: &dyn Vcs,
    merge: Merge,
    only: Option<&str>,
) -> Result<Option<NotKept>> {
    match Look::at(ws, vcs, merge, only)? {
        Some(look) => look.run(),
        None => Ok(None),
    }
}

/// One part of an item, for comparing it alone.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Type,
    Text,
    Obsolete,
    Field(String),
    /// One of the values of a field that takes several.
    Value(String, String),
    /// By type, target and project.
    Link(String, String, Option<String>),
    /// The review such a link records.
    Review(String, String, Option<String>),
}

impl Part {
    /// Whether a change of it calls for a review of what links to the item, or is one of its
    /// own links.
    fn counts(&self, model: &Model, item_type: &str) -> bool {
        match self {
            Part::Type | Part::Text | Part::Link(..) => true,
            Part::Field(f) | Part::Value(f, _) => {
                crate::review::counts(model.item_type(item_type), f)
            }
            Part::Obsolete | Part::Review(..) => false,
        }
    }
}

/// The parts of an item, those it has.
type Parts = BTreeMap<Part, String>;

fn parts_of(model: &Model, it: &Item) -> Parts {
    let mut parts = Parts::new();
    parts.insert(Part::Type, it.item_type.clone());
    if it.obsolete {
        parts.insert(Part::Obsolete, String::new());
    }
    let text = crate::decided::text(it);
    if !text.is_empty() {
        parts.insert(Part::Text, text);
    }
    let def = model.item_type(&it.item_type);
    for f in &it.raw_fields {
        if matches!(f.name.as_str(), "id" | "type" | "obsolete") || f.value.trim().is_empty() {
            continue;
        }
        let def = def.and_then(|d| d.field(&f.name));
        if let Some(def) = def.filter(|d| d.multiple)
            && let Ok(values) = def.values(&f.value)
        {
            for v in values {
                parts.insert(Part::Value(f.name.clone(), v), String::new());
            }
            continue;
        }
        let value = crate::decided::value(def, &f.value);
        let had = parts.entry(Part::Field(f.name.clone())).or_default();
        if !had.is_empty() {
            had.push_str(", ");
        }
        had.push_str(&value);
    }
    for l in &it.links {
        let key = || {
            (
                l.link_type.clone(),
                canonical_id(&l.target),
                l.project.clone(),
            )
        };
        let (a, b, c) = key();
        parts.insert(Part::Link(a, b, c), String::new());
        if is_marked(l) {
            let (a, b, c) = key();
            parts.insert(
                Part::Review(a, b, c),
                l.reviewed.clone().unwrap_or_default(),
            );
        }
    }
    parts
}

/// What a version holds at a path.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Content {
    Nothing,
    /// By the handle of its content.
    Kept(String),
    /// The file in the work tree.
    Disk,
}

/// An item in one version: its file's scan and its place in it.
type Copy = (Rc<Scanned>, usize);

/// The merge asked about. Versions are numbered: 0 the merge, then each branch, then the
/// commits they went apart at.
struct Look<'a> {
    ws: &'a Workspace,
    vcs: &'a dyn Vcs,
    merge: Option<String>,
    sides: Vec<String>,
    /// Only this item.
    only: Option<&'a str>,
    /// Leave out what the files have back since the commit.
    beside: bool,
    /// Leave out the reviews that do not stand in the files: the check names those.
    of_now: bool,
    /// The commits where two branches went apart, by the branches' numbers.
    bases: HashMap<(usize, usize), Vec<usize>>,
    /// Where two went apart at two commits, the one that these came from.
    before: HashMap<(usize, usize), usize>,
    /// Of the item judged, for such two: its number among the versions as both commits together
    /// have it.
    together: HashMap<(usize, usize), usize>,
    revs: Vec<String>,
    cache: ScanCache,
    /// By id, the copies of an item in each version.
    items: BTreeMap<String, Vec<Vec<Copy>>>,
}

/// The project's items as the work tree has them, each file read by itself as a version of it
/// is: a project's scan names what references point to otherwise.
#[derive(Default)]
struct Files {
    by_id: Option<HashMap<String, BTreeSet<String>>>,
    read: HashMap<String, Option<Rc<Scanned>>>,
}

impl Files {
    fn get(&mut self, ws: &Workspace, vcs: &dyn Vcs, id: &str) -> Vec<Copy> {
        let project = ws.project();
        let by_id = self.by_id.get_or_insert_with(|| {
            let mut by_id: HashMap<String, BTreeSet<String>> = HashMap::new();
            for it in &project.items {
                (by_id.entry(it.id.clone()).or_default()).insert(it.file.clone());
            }
            by_id
        });
        let mut found = Vec::new();
        for file in by_id.get(id).into_iter().flatten() {
            let scanned = self.read.entry(file.clone()).or_insert_with(|| {
                let mut cache = ScanCache::default();
                let at = At::WorkingTree;
                version(&project.model, vcs, &mut cache, None, at, file)
                    .ok()
                    .flatten()
            });
            if let Some(s) = scanned {
                let of = s.items.iter().enumerate().filter(|(_, it)| it.id == id);
                found.extend(of.map(|(k, _)| (s.clone(), k)));
            }
        }
        found
    }
}

/// What an item is in one version, read for comparing.
struct Read {
    copies: Vec<Parts>,
}

impl Read {
    fn there(&self) -> bool {
        !self.copies.is_empty()
    }

    fn has(&self, part: &Part, value: Option<&String>) -> bool {
        match self.copies.is_empty() {
            true => value.is_none(),
            false => self.copies.iter().any(|c| c.get(part) == value),
        }
    }

    /// Its value there, where its copies agree; the outer `None` where they do not.
    fn one(&self, part: &Part) -> Option<Option<&String>> {
        let mut all = self.copies.iter().map(|c| c.get(part));
        let first = all.next()?;
        all.all(|v| v == first).then_some(first)
    }

    fn has_same(&self, other: &Read, part: &Part) -> bool {
        self.there() && other.there() && self.one(part) == other.one(part)
    }

    fn obsolete(&self) -> bool {
        self.there() && self.copies.iter().all(|c| c.contains_key(&Part::Obsolete))
    }
}

/// An item as `a` and `b` have it together, both made from `then`: each part as the one that
/// changed it has it. `None` where both changed the same, or it stands twice.
fn both(then: &Read, a: &Read, b: &Read) -> Option<Read> {
    if [then, a, b].iter().any(|r| r.copies.len() > 1) {
        return None;
    }
    let one = |t: Option<&Parts>, a: Option<&Parts>, b: Option<&Parts>| match (t, a, b) {
        (_, a, b) if a == b => Some(a.cloned()),
        (t, a, b) if a == t => Some(b.cloned()),
        (t, a, b) if b == t => Some(a.cloned()),
        (t, Some(a), Some(b)) => {
            let none = Parts::new();
            let t = t.unwrap_or(&none);
            let mut out = Parts::new();
            for k in a.keys().chain(b.keys()).chain(t.keys()) {
                let (t, a, b) = (t.get(k), a.get(k), b.get(k));
                let v = match () {
                    () if a == b || b == t => a,
                    () if a == t => b,
                    () => return None,
                };
                if let Some(v) = v {
                    out.insert(k.clone(), v.clone());
                }
            }
            Some(Some(out))
        }
        _ => None,
    };
    let copies = one(then.copies.first(), a.copies.first(), b.copies.first())?;
    Some(Read {
        copies: copies.into_iter().collect(),
    })
}

/// What became of one item, by the numbers of the branches.
#[derive(Default)]
struct Judged {
    lost: Vec<(usize, What, Vec<Part>)>,
    dropped: Option<(What, Vec<Part>)>,
    /// Who changed it, and whether it is gone.
    retired: Option<(bool, Vec<usize>)>,
    joined: Vec<joined::Yes>,
}

impl<'a> Look<'a> {
    fn of(
        ws: &'a Workspace,
        vcs: &'a dyn Vcs,
        merge: Option<String>,
        sides: Vec<String>,
        only: Option<&'a str>,
    ) -> Look<'a> {
        Look {
            ws,
            vcs,
            merge,
            revs: Vec::new(),
            sides,
            only,
            beside: false,
            of_now: false,
            bases: HashMap::new(),
            before: HashMap::new(),
            together: HashMap::new(),
            cache: ScanCache::default(),
            items: BTreeMap::new(),
        }
    }

    /// The look at `merge`; `None` when it is none.
    fn at(
        ws: &'a Workspace,
        vcs: &'a dyn Vcs,
        merge: Merge,
        only: Option<&'a str>,
    ) -> Result<Option<Look<'a>>> {
        let (id, sides) = match merge {
            Merge::Commit(rev) => {
                let (id, on) = vcs.made_on(rev)?;
                (Some(id), on)
            }
            Merge::Waiting => (None, vcs.joining()?.unwrap_or_default()),
        };
        Ok((sides.len() > 1).then(|| Look::of(ws, vcs, id, sides, only)))
    }

    /// How a command names branch `i` (from 1): while the merge waits, by the names git has for
    /// it.
    fn side_name(&self, i: usize) -> String {
        match (&self.merge, i) {
            (None, 1) => "HEAD".into(),
            // Of several, it names the first alone.
            (None, 2) if self.sides.len() == 2 => "MERGE_HEAD".into(),
            _ => short(&self.sides[i - 1]).to_string(),
        }
    }

    fn unknown(&self, why: &str) -> NotKept {
        let mut n = NotKept {
            merge: self.merge.clone(),
            unknown: Some(why.to_string()),
            ..NotKept::default()
        };
        n.lines = n.in_words();
        n
    }

    fn run(mut self) -> Result<Option<NotKept>> {
        let n = self.sides.len();
        if n > MOST_SIDES {
            let why = format!("it joins {n} branches, more than {MOST_SIDES}");
            return Ok(Some(self.unknown(&why)));
        }
        self.revs = std::iter::once(self.merge.clone().unwrap_or_default())
            .chain(self.sides.iter().cloned())
            .collect();
        for i in 1..=n {
            for j in i + 1..=n {
                let Some(found) = self.vcs.common(&self.revs[i], &self.revs[j])? else {
                    return Ok(Some(self.unknown(
                        "this clone lacks commits that are needed for it (`git fetch --unshallow`)",
                    )));
                };
                let mut at = Vec::new();
                for rev in found {
                    let known = self.revs.iter().skip(1).position(|r| *r == rev);
                    at.push(known.map_or(self.revs.len(), |k| k + 1));
                    if known.is_none() {
                        self.revs.push(rev);
                    }
                }
                if let &[a, b] = at.as_slice()
                    && let Some(of) = self.vcs.common(&self.revs[a], &self.revs[b])?
                    && let [first] = of.as_slice()
                {
                    let known = self.revs.iter().skip(1).position(|r| r == first);
                    self.before
                        .insert((i, j), known.map_or(self.revs.len(), |k| k + 1));
                    if known.is_none() {
                        self.revs.push(first.clone());
                    }
                }
                self.bases.insert((i, j), at.clone());
                self.bases.insert((j, i), at);
            }
        }
        self.read()?;
        Ok(self.judged())
    }

    /// Read the items of the files that may hold a loss. A file that only one branch changed,
    /// and which the merge has as that branch does, holds none.
    fn read(&mut self) -> Result<()> {
        let project = self.ws.project();
        let model = &project.model;
        let reads = Reads::new(model, &project.known_files);
        // Each version against the merge: what does not differ is as in the merge.
        let mut differ: Vec<HashMap<String, FileChange>> = vec![HashMap::new()];
        for v in 1..self.revs.len() {
            crate::stop::here();
            let found = match &self.merge {
                Some(m) => self.vcs.differing(&self.revs[v], Some(m), &reads)?,
                None => self.vcs.changed(&self.revs[v], None, &reads)?,
            };
            let found = (found.into_iter()).filter(|c| in_project(model, &c.path));
            differ.push(found.map(|c| (c.path.clone(), c)).collect());
        }
        let waits = self.merge.is_none();
        let held = |path: &str| -> Vec<Content> {
            let known = differ.iter().find_map(|d| d.get(path));
            let content = |handle: &Option<String>, there: bool| match (handle, there) {
                (_, false) => Content::Nothing,
                (Some(h), true) => Content::Kept(h.clone()),
                (None, true) => Content::Disk,
            };
            let now = match known {
                // Left out of the work tree: as git would put it there.
                Some(c) if c.status == FileStatus::LeftOut => content(&c.new, c.new.is_some()),
                Some(c) if waits && c.status != FileStatus::Deleted => Content::Disk,
                Some(c) => content(&c.new, c.status != FileStatus::Deleted),
                None => Content::Nothing,
            };
            (differ.iter().enumerate())
                .map(|(v, d)| match d.get(path) {
                    Some(c) if v > 0 => {
                        content(&c.old, c.status != FileStatus::Added && c.old.is_some())
                    }
                    _ => now.clone(),
                })
                .collect()
        };
        let paths: BTreeSet<&String> = differ.iter().flat_map(HashMap::keys).collect();
        let n = self.sides.len();
        let began: BTreeSet<usize> = self.bases.values().flatten().copied().collect();
        let from_nothing = self.bases.values().any(Vec::is_empty);
        let settled = |c: &[Content]| {
            let unchanged = |j: usize| {
                began.iter().all(|b| c[*b] == c[j]) && (!from_nothing || c[j] == Content::Nothing)
            };
            (1..=n).any(|i| c[i] == c[0] && (1..=n).all(|j| j == i || unchanged(j)))
        };
        let (mut later, mut now) = (Vec::new(), Vec::new());
        for p in paths {
            let c = held(p);
            match settled(&c) {
                true => later.push((p.clone(), c)),
                false => now.push((p.clone(), c)),
            }
        }
        for (path, contents) in &now {
            self.read_file(path, contents, None)?;
        }
        // An item that some version has in none of these may be in one of the files left out: it
        // was moved. Not one that is only new on the branches that have it, as in the merge.
        let missing: BTreeSet<String> = (self.items.iter())
            .filter(|(_, at)| {
                let mut having = at[1..=n].iter().filter(|s| !s.is_empty()).peekable();
                let new = having.peek().is_some()
                    && at[n + 1..].iter().all(Vec::is_empty)
                    && !began.iter().any(|b| *b <= n && !at[*b].is_empty())
                    && having.all(|s| same(s, &at[0]));
                at.iter().any(Vec::is_empty) && !new
            })
            .map(|(id, _)| id.clone())
            .collect();
        if !missing.is_empty() {
            for (path, contents) in &later {
                self.read_file(path, contents, Some(&missing))?;
            }
        }
        Ok(())
    }

    /// The items of the versions `contents` of the file `path`, of `ids` alone when given.
    fn read_file(
        &mut self,
        path: &str,
        contents: &[Content],
        ids: Option<&BTreeSet<String>>,
    ) -> Result<()> {
        crate::stop::here();
        let model = &self.ws.project().model;
        let starts: Option<Vec<String>> = (self.only.map(|o| vec![o.to_string()]))
            .or_else(|| ids.map(|ids| ids.iter().cloned().collect()))
            // A few are looked for in the text first.
            .filter(|ids| ids.len() <= 16)
            .map(|ids| {
                (ids.iter())
                    .map(|id| id.chars().take(8).collect::<String>())
                    .flat_map(|s| [s.to_ascii_uppercase(), s])
                    .collect()
            });
        for (v, content) in contents.iter().enumerate() {
            let (handle, at) = match content {
                Content::Nothing => continue,
                Content::Kept(h) => (Some(h.as_str()), At::Nowhere),
                Content::Disk => (None, At::WorkingTree),
            };
            if let (Some(starts), Some(h)) = (&starts, handle) {
                let text = self.vcs.read_content(h)?.unwrap_or_default();
                if !starts.iter().any(|s| text.contains(s.as_str())) {
                    continue;
                }
            }
            let Some(s) = version(model, self.vcs, &mut self.cache, handle, at, path)? else {
                continue;
            };
            for (k, it) in s.items.iter().enumerate() {
                if ids.is_some_and(|ids| !ids.contains(&it.id))
                    || self.only.is_some_and(|o| o != it.id)
                {
                    continue;
                }
                let at = (self.items.entry(it.id.clone()))
                    .or_insert_with(|| vec![Vec::new(); contents.len()]);
                at[v].push((s.clone(), k));
            }
        }
        Ok(())
    }

    fn judged(mut self) -> Option<NotKept> {
        let project = self.ws.project();
        let model = &project.model;
        let n = self.sides.len();
        let mut out = NotKept {
            merge: self.merge.clone(),
            ..NotKept::default()
        };
        let mut sides: Vec<Vec<Lost>> = vec![Vec::new(); n + 1];
        let mut files = Files::default();
        let read = |copies: &[Copy]| Read {
            copies: copies
                .iter()
                .map(|(s, k)| parts_of(model, &s.items[*k]))
                .collect(),
        };
        for (id, at) in std::mem::take(&mut self.items) {
            crate::stop::here();
            // As in the merge on every branch: nothing to tell.
            if at[1..=n].iter().all(|s| !s.is_empty() && same(s, &at[0])) {
                continue;
            }
            let mut versions: Vec<Read> = at.iter().map(|c| read(c)).collect();
            let mut texts: Vec<Option<&str>> = (at.iter())
                .map(|c| c.first().map(|(s, k)| s.items[*k].data.as_str()))
                .collect();
            self.together.clear();
            for (pair, before) in &self.before {
                let of = &self.bases[pair];
                if let Some(both) = both(&versions[*before], &versions[of[0]], &versions[of[1]]) {
                    let text = |v: &&usize| versions[**v].has_same(&both, &Part::Text);
                    texts.push(of.iter().find(text).and_then(|v| texts[*v]));
                    self.together.insert(*pair, versions.len());
                    versions.push(both);
                }
            }
            let mut found = self.judge(&versions, &texts);
            if self.beside && !found.is_empty() {
                let now = files.get(self.ws, self.vcs, &id);
                match now.is_empty() {
                    // Taken out since the merge: nothing of it is missed.
                    true if !at[0].is_empty() => continue,
                    true => {}
                    // As the files have it now: what is lost there too.
                    false => {
                        let was = std::mem::replace(&mut versions[0], read(&now));
                        found.and(&self.judge(&versions, &texts), &versions[0]);
                        self.still_joined(&mut found.joined, &was, &versions[0]);
                    }
                }
            }
            if found.is_empty() {
                continue;
            }
            let item = |v: usize| at[v].first().map(|(s, k)| &s.items[*k]);
            let shown = |v: usize| {
                let it = item(0).or(item(v)).or_else(|| (0..at.len()).find_map(item));
                ItemSummary::new(project, it.expect("it is in one version"))
            };
            let words = |parts: &[Part], v: usize| -> Vec<String> {
                let had = |p: &Part| versions_have(&at, v, model, p);
                parts.iter().map(|p| self.words(p, had(p))).collect()
            };
            for (i, change, parts) in &found.lost {
                sides[*i].push(Lost {
                    change: *change,
                    parts: words(parts, *i),
                    item: shown(*i),
                });
            }
            if let Some((change, parts)) = &found.dropped {
                out.dropped.push(Lost {
                    change: *change,
                    parts: words(parts, 1),
                    item: shown(1),
                });
            }
            if let Some((removed, by)) = &found.retired {
                let from = (1..=n)
                    .filter(|j| *j != by[0])
                    .find_map(|j| self.bases[&(by[0], j)].first())
                    .map(|b| self.revs[*b].clone());
                out.retired.push(Retired {
                    removed: *removed,
                    changed_by: by.iter().map(|i| self.revs[*i].clone()).collect(),
                    item: shown(by[0]),
                    from,
                    by: self.side_name(by[0]),
                });
            }
            if !found.joined.is_empty() {
                let yes = std::mem::take(&mut found.joined);
                out.joined.extend(self.tell_joined(yes, &at, &shown(0)));
            }
        }
        let place = |i: &ItemSummary| (i.file.clone(), i.line);
        for (i, mut items) in sides.into_iter().enumerate().filter(|(_, l)| !l.is_empty()) {
            items.sort_by_key(|l| (l.change, place(&l.item)));
            out.sides.push(Side {
                commit: self.revs[i].clone(),
                name: self.side_name(i),
                items,
            });
        }
        out.dropped.sort_by_key(|l| (l.change, place(&l.item)));
        out.retired
            .sort_by_key(|r| (r.removed, r.changed_by.clone(), place(&r.item)));
        out.joined.sort_by_key(|j| (place(&j.item), j.order()));
        let another = |i: &&ItemSummary| {
            (i.key.as_deref()).is_some_and(|k| match self.ws.resolve(k) {
                Ok(now) => self.ws.item(now).id != i.id,
                Err(e) => e.kind != crate::ErrorKind::NotFound,
            })
        };
        out.reused = (out.items().filter(another).map(|i| i.id.clone())).collect();
        out.lines = out.in_words();
        (!out.is_empty()).then_some(out)
    }

    /// A part as people name it; `had`: the branch had it, else it had taken it out.
    fn words(&self, part: &Part, had: bool) -> String {
        let target = |to: &str, project: &Option<String>| self.target(to, project);
        let words = match part {
            Part::Type => "type".into(),
            Part::Text => "text".into(),
            Part::Obsolete => "obsolete".into(),
            Part::Field(f) => f.clone(),
            Part::Value(f, v) => format!("{f} {v}"),
            Part::Link(t, to, p) => format!("link {t} {}", target(to, p)),
            Part::Review(t, to, p) => format!("review of {t} {}", target(to, p)),
        };
        match had {
            true => words,
            false => format!("{WITHOUT}{words}"),
        }
    }

    /// What a link points to, as messages name it.
    fn target(&self, target: &str, project: &Option<String>) -> String {
        let full = match project {
            Some(p) => format!("{p}:{target}"),
            None => target.to_string(),
        };
        match self.ws.resolve_any(&full) {
            Ok(r) => name(&self.ws.summary_ref(r)).to_string(),
            Err(_) => crate::scan::short_id(target).to_string(),
        }
    }

    /// The commits two branches went apart at; `None` for a start without anything.
    fn starts(&self, i: usize, j: usize) -> Vec<Option<usize>> {
        if let Some(both) = self.together.get(&(i.min(j), i.max(j))) {
            return vec![Some(*both)];
        }
        match self.bases[&(i, j)].as_slice() {
            [] => vec![None],
            all => all.iter().map(|b| Some(*b)).collect(),
        }
    }

    /// What became of an item that has these `versions`.
    fn judge(&self, versions: &[Read], texts: &[Option<&str>]) -> Judged {
        let n = self.sides.len();
        let model = &self.ws.project().model;
        let mut out = Judged::default();
        let there = |v: usize| versions[v].there();
        let was = |b: Option<usize>| b.is_some_and(there);
        let others = |i: usize| (1..=n).filter(move |j| *j != i);
        // Whether branch `i` changed a part, one that `counts`, since it left `j`.
        let changed = |i: usize, j: usize, counts: &dyn Fn(&Part) -> bool| {
            self.starts(i, j).into_iter().all(|b| {
                let Some(b) = b.filter(|b| there(*b)) else {
                    return false;
                };
                let (now, then) = (&versions[i], &versions[b]);
                let keys = (now.copies.iter().chain(&then.copies)).flat_map(BTreeMap::keys);
                (keys.filter(|k| counts(k))).any(|k| now.one(k).is_some_and(|v| !then.has(k, v)))
            })
        };

        // Obsolete or gone in the merge by one branch, changed by another.
        let gone = !there(0);
        if gone || versions[0].obsolete() {
            let retired = |i: usize, j: usize| {
                let left = if gone {
                    !there(i)
                } else {
                    versions[i].obsolete()
                };
                left && (self.starts(i, j).into_iter())
                    .all(|b| was(b) && !b.is_some_and(|b| versions[b].obsolete()))
            };
            let item_type =
                |i: usize| (versions[i].copies.first()).and_then(|c| c.get(&Part::Type));
            let by: Vec<usize> = (1..=n)
                .filter(|&i| there(i) && !versions[i].obsolete())
                .filter(|&i| {
                    let ty = item_type(i).cloned().unwrap_or_default();
                    others(i).any(|j| retired(j, i) && changed(i, j, &|p| p.counts(model, &ty)))
                })
                .collect();
            if !by.is_empty() {
                out.retired = Some((gone, by));
            }
        }
        if gone {
            let removed = (1..=n).any(|j| {
                !there(j) && others(j).any(|i| there(i) && self.starts(i, j).into_iter().all(was))
            });
            if removed {
                return out;
            }
            if (1..=n).all(there) {
                out.dropped = Some((What::Removed, Vec::new()));
                return out;
            }
            for i in (1..=n).filter(|i| there(*i)) {
                let added = |j: usize| !there(j) && !self.starts(i, j).into_iter().any(was);
                if others(i).any(added) {
                    out.lost.push((i, What::Added, Vec::new()));
                }
            }
            return out;
        }

        // Removed on a branch and there again, though no other branch changed it.
        for i in (1..=n).filter(|i| !there(*i)) {
            let mut with = others(i).filter(|j| there(*j)).peekable();
            if with.peek().is_some()
                && with.all(|j| {
                    self.starts(i, j).into_iter().all(was)
                        && !changed(j, i, &|p| !matches!(p, Part::Review(..)))
                })
            {
                out.lost.push((i, What::Removed, Vec::new()));
            }
        }

        let keys: BTreeSet<&Part> = (versions.iter())
            .flat_map(|v| v.copies.iter().flat_map(BTreeMap::keys))
            .collect();
        let mut lost: BTreeMap<usize, Vec<Part>> = BTreeMap::new();
        let mut dropped = Vec::new();
        for key in keys {
            if let Part::Review(t, to, p) = key {
                // Of a link that is gone, the link is told.
                let link = Part::Link(t.clone(), to.clone(), p.clone());
                if !(versions[0].copies.iter()).any(|c| c.contains_key(&link)) {
                    continue;
                }
            }
            let mut told = false;
            for i in (1..=n).filter(|i| there(*i)) {
                if self.part_lost(versions, texts, key, i) {
                    lost.entry(i).or_default().push(key.clone());
                    told = true;
                }
            }
            // Every branch has it, and the merge has not.
            let has = |i: usize| (versions[i].one(key)).is_some_and(|v| v.is_some());
            if !told
                && (1..=n).all(has)
                && (versions[0].copies.iter()).all(|c| !c.contains_key(key))
            {
                dropped.push(key.clone());
            }
        }
        out.lost
            .extend(lost.into_iter().map(|(i, p)| (i, What::Changed, p)));
        if !dropped.is_empty() {
            out.dropped = Some((What::Changed, dropped));
        }
        out.joined = self.joined(versions);
        out
    }

    /// Whether the merge lacks what branch `i` made of `key`: it has it as at the start, or
    /// not at all, and that is no other branch's doing.
    fn part_lost(&self, versions: &[Read], texts: &[Option<&str>], key: &Part, i: usize) -> bool {
        let merge = &versions[0];
        let Some(mine) = versions[i].one(key) else {
            // It stands twice there, and differs: nobody knows which is meant.
            return false;
        };
        if merge.has(key, mine) {
            return false;
        }
        // The same review in the form that `check --fix` writes now.
        let old_form = |v: Option<&String>| v.is_some_and(|v| crate::review::is_old_form(v));
        if matches!(key, Part::Review(..)) && (merge.copies.iter()).any(|c| old_form(c.get(key))) {
            return false;
        }
        let (mut lost, mut chosen) = (false, false);
        for j in (1..=self.sides.len()).filter(|j| *j != i) {
            let theirs = &versions[j];
            let mut always = true;
            for b in self.starts(i, j) {
                let none = Read { copies: Vec::new() };
                let then = b.map_or(&none, |b| &versions[b]);
                let changed = !then.has(key, mine);
                let as_then = (merge.copies.iter())
                    .all(|c| c.get(key).is_none() || then.has(key, c.get(key)));
                always &= changed && as_then;
                chosen |= (theirs.copies.iter().map(|c| c.get(key)))
                    .any(|v| !then.has(key, v) && merge.has(key, v));
            }
            lost |= always;
        }
        if chosen && *key == Part::Text {
            return self.other_lines(versions, texts, i);
        }
        lost && !chosen
    }

    /// Both branches changed the text and the merge has the other's: whether branch `i` changed
    /// other lines of it, so that nobody had to choose.
    fn other_lines(&self, versions: &[Read], texts: &[Option<&str>], i: usize) -> bool {
        if self.sides.len() != 2 {
            return false;
        }
        let j = 3 - i;
        let &[Some(b)] = self.starts(i, j).as_slice() else {
            return false;
        };
        let one = |v: usize| {
            (versions[v].copies.len() == 1)
                .then_some(texts[v])
                .flatten()
        };
        let (Some(then), Some(mine), Some(theirs)) = (one(b), one(i), one(j)) else {
            return false;
        };
        let text = |s: &str| crate::decided::squash(&crate::refs::without_contents(s));
        crate::diff::merge(then, mine, theirs).is_ok_and(|m| text(&m.text) != text(theirs))
    }
}

impl Judged {
    fn is_empty(&self) -> bool {
        self.lost.is_empty()
            && self.dropped.is_none()
            && self.retired.is_none()
            && self.joined.is_empty()
    }

    /// Keep what `now`, the item as the files have it (`read`), lacks too.
    fn and(&mut self, now: &Judged, read: &Read) {
        let has = |parts: &[Part], p: &Part| parts.contains(p);
        self.lost.retain_mut(|(i, what, parts)| {
            let same = now.lost.iter().find(|(j, w, _)| j == i && w == what);
            match what {
                // It is back.
                What::Added => false,
                What::Removed => read.there(),
                What::Changed => {
                    parts.retain(|p| same.is_some_and(|(.., now)| has(now, p)));
                    !parts.is_empty()
                }
            }
        });
        self.dropped = self.dropped.take().and_then(|(what, mut parts)| {
            if what != What::Changed {
                return None;
            }
            parts.retain(|p| read.copies.iter().all(|c| !c.contains_key(p)));
            (!parts.is_empty()).then_some((what, parts))
        });
        self.retired = (self.retired.take()).filter(|(gone, _)| !gone && read.obsolete());
    }
}

/// Whether the copies `a` of an item read as those of the merge, `m`.
fn same(a: &[Copy], m: &[Copy]) -> bool {
    match (a, m) {
        ([(a, i)], [(m, k)]) => {
            Rc::ptr_eq(a, m) && i == k
                || item_lines(a, &a.items[*i]).eq(item_lines(m, &m.items[*k]))
        }
        _ => false,
    }
}

/// Whether an item had `part` in version `v`.
fn versions_have(at: &[Vec<Copy>], v: usize, model: &Model, part: &Part) -> bool {
    (at[v].iter()).any(|(s, k)| parts_of(model, &s.items[*k]).contains_key(part))
}

#[cfg(test)]
mod tests;
