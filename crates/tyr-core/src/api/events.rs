//! `tyr events`: what the events of a run say of the items they annotate (ADR 0044).
//!
//! Events are read only from the files given, never by the scan: a check stays the same
//! whatever logs lie on disk (ADR 0038). Each event names its target by its full id and
//! comes from the source before it, or around it; the model says what both may hold and,
//! with `outcome`, which values pass. A target fails when any of its events fails, and
//! passes when one passes and none fails; through the `outcome`'s links, an item passes
//! only when every target linking to it passed. Where the model names what makes runs different
//! (`expect_each`, ADR 0055), that holds within each run, and a target passes only when it
//! passed in every one it is in scope of. Whatever could make a pass wrong (a
//! source missing, unknown, nested or cut short, a field not as the model says, a target
//! of another type) makes the event not concluded instead.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::history::{Mark, ReviewedIn};
use super::{ItemSummary, Workspace};
use crate::api::version::AtVersion;
use crate::diagnostic::{Code, Diagnostic, Severity, sort_diagnostics};
use crate::graph::{ItemRef, World};
use crate::model::{EventType, FieldDef};
use crate::review::LinkReview;
use crate::shell::Word;
use crate::{Result, bail, err};

mod apart;
mod beside;
mod external;
pub(crate) mod open;
pub(crate) mod outdated;
pub mod results;
mod reworded;
mod runs;
pub(crate) mod scope;
mod shared;
pub(crate) mod stale;
pub mod tables;
mod through;
mod unnamed;
mod view;
mod with_results;
pub(crate) use external::judged_projects;
pub(crate) use unnamed::judged_by;
pub mod words;
mod younger;
pub use open::{EXCUSED, OpenRow, RESULTS_ABOVE, open};
use outdated::{Head, Other, Readings, Run, Versions};
use runs::Runs;
use scope::Scope;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventsArgs {
    /// The run's files or globs (`logs/*.log`).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Only events of these types.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub types: Vec<String>,
    /// Fail on warnings too, and unless all pass.
    #[serde(default)]
    pub strict: bool,
    /// In short: what does not pass and why, first; the rest counted.
    #[serde(default)]
    pub summary: bool,
    /// List only items matching this CEL query, and targets linking to them; judged as a
    /// whole.
    #[serde(default)]
    pub query: Option<String>,
    /// Counts per value of these fields (`type` too) in place of the targets and items.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub group_by: Vec<String>,
    /// Judge the project at this version (default: working tree).
    #[serde(default)]
    pub head: Option<String>,
}

/// How events judge a target, or a target an item: `pass`, `fail`, `not_concluded` (any
/// other value, or an event that cannot be relied on), `partly` (it passed in some of the
/// runs a result is expected in, and has none in others; `expect_each`, ADR 0055), `none`
/// (no event).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Fail,
    NotConcluded,
    Partly,
    None,
    Pass,
}

impl Verdict {
    pub const ALL: [Verdict; 5] = [
        Verdict::Fail,
        Verdict::NotConcluded,
        Verdict::Partly,
        Verdict::None,
        Verdict::Pass,
    ];

    /// As text output writes it.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::NotConcluded => "not concluded",
            Verdict::Partly => "partly",
            Verdict::None => "none",
        }
    }
}

/// The status of an item that targets link to (`outcome.through`), from their outcomes:
/// `fail` (one failed), `not_concluded`, `partly` (some passed, the others have no event, or
/// one is itself `partly`),
/// `none` (no target has an event), `no_link` (no target links to it), `outdated_pass`
/// (every target linking to it passed, but one of those passes is of another wording: its
/// link is suspect, or it or the item changed since the run; ADR 0054), `out_of_scope`
/// (it would be partly, none, no link or an outdated pass, and a model rule says the run is not meant to
/// judge it or every target linking to it without an event; ADR 0046), `no_link_needed`
/// (no target links to it, and an exception of the link's rule says it needs none; ADR
/// 0049), `pass` (every target linking to it passed). In that order, the worst first.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Fail,
    NotConcluded,
    Partly,
    None,
    NoLink,
    OutdatedPass,
    OutOfScope,
    NoLinkNeeded,
    Pass,
}

impl Status {
    pub const ALL: [Status; 9] = [
        Status::Fail,
        Status::NotConcluded,
        Status::Partly,
        Status::None,
        Status::NoLink,
        Status::OutdatedPass,
        Status::OutOfScope,
        Status::NoLinkNeeded,
        Status::Pass,
    ];

    /// As text output writes it.
    pub fn word(self) -> &'static str {
        match self {
            Status::Pass => "pass",
            Status::Fail => "fail",
            Status::NotConcluded => "not concluded",
            Status::Partly => "partly",
            Status::None => "none",
            Status::NoLink => "no link",
            Status::OutdatedPass => "outdated pass",
            Status::OutOfScope => "out of scope",
            Status::NoLinkNeeded => "no link needed",
        }
    }

    /// Whether `--strict` accepts it: pass, or excused by a model rule (out of scope, or
    /// no link needed).
    pub fn accepted(self) -> bool {
        matches!(
            self,
            Status::Pass | Status::OutOfScope | Status::NoLinkNeeded
        )
    }
}

/// A rule's letter as text output writes it: `a` for the first, then `b`, ….
pub fn letter(k: usize) -> String {
    match u8::try_from(k) {
        Ok(n) if n < 26 => char::from(b'a' + n).to_string(),
        _ => (k + 1).to_string(),
    }
}

/// A rule in words: "items `QUERY` in runs where `EXPRESSION`" (or "in every run"); a
/// backtick inside is written `'`, so that the code span holds.
pub fn rule_words(items: &str, sources: Option<&str>) -> String {
    let code = |t: &str| format!("`{}`", t.replace('`', "'"));
    match sources {
        Some(x) => format!("items {} in runs where {}", code(items), code(x)),
        None => format!("items {} in every run", code(items)),
    }
}

/// A file read, with the SHA-256 of its bytes.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct EventFile {
    /// Relative to the project's root when it is inside it, else as given (two files that
    /// would share a name: the whole path).
    pub file: String,
    pub sha256: String,
    pub sources: usize,
    pub events: usize,
}

/// A `<tyr-event-source>`: the run its events come from.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SourceRow {
    pub file: String,
    pub line: usize,
    #[serde(rename = "type")]
    pub source_type: String,
    /// Its fields, typed as the model says (those that are valid).
    pub fields: BTreeMap<String, Value>,
    /// The events of the section's type it holds, and the targets they annotate: a run cut
    /// short has fewer than the others.
    pub events: usize,
    pub targets: usize,
    /// It names another commit than the project's last one (`events-other-commit`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_commit: bool,
    /// What texts say of it: JSON has its fields.
    #[serde(skip)]
    pub said: with_results::Said,
}

/// A run a result is expected in: a combination of the values of the fields that an event
/// source's `expect_each` names (ADR 0055).
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RunRow {
    /// Its values in one line, as messages and `missing_in` name it: `bench-1 pro`.
    pub name: String,
    pub source_type: String,
    /// The fields' values.
    pub fields: BTreeMap<String, Value>,
    /// The fields, in the model's order.
    #[serde(skip)]
    pub by: Vec<String>,
    /// The sources read that are of it: indices into the section's `sources`; empty when no
    /// file of it was given.
    pub sources: Vec<usize>,
    /// The targets by what their events in this run say: `none` for those without one.
    pub counts: BTreeMap<Verdict, usize>,
    /// The targets without an event in it that a rule puts out of scope of it, or every item
    /// they link to.
    pub out_of_scope: usize,
}

/// An event of a target.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct EventRow {
    pub file: String,
    pub line: usize,
    /// Its source: an index into the section's `sources`; absent when none comes before it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<usize>,
    /// Its fields, typed as the model says (those that are valid).
    pub fields: BTreeMap<String, Value>,
    /// With an `outcome`: how it judges its target.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Verdict>,
    /// What texts say of its fields: those with `with_results` in the model (ADR 0073).
    #[serde(skip)]
    pub beside: String,
}

/// A target and its events.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TargetRow {
    pub item: ItemSummary,
    /// With an `outcome`: fail when an event fails, pass when one passes and none fails; where
    /// runs are expected (`runs`), when one passes in each it is in scope of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Verdict>,
    /// The expected runs, by name, that have no event of it and should.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_in: Vec<String>,
    /// When it passed, but reads otherwise now than in every run it passed in: the commits
    /// of those runs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_since: Vec<String>,
    /// When it passed: the items through a link for which that pass is outdated, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outdated_for: Vec<String>,
    pub events: Vec<EventRow>,
}

impl TargetRow {
    /// Whether it passed, but for another wording of it or of an item it links to.
    pub fn outdated(&self) -> bool {
        self.outcome == Some(Verdict::Pass)
            && !(self.changed_since.is_empty() && self.outdated_for.is_empty())
    }
}

/// A target linking to an item, with its outcome.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Linking {
    /// Its key, else its short id.
    pub name: String,
    pub id: String,
    pub outcome: Verdict,
    /// The target itself: its id may be another project's too.
    #[serde(skip)]
    pub(crate) at: ItemRef,
    /// Out of scope of the run without an event, by this rule (an index into the
    /// section's `out_of_scope`): left out of the item's status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_of_scope: Option<usize>,
    /// When it has events: the expected runs, by name, that have none and should, for this
    /// item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_in: Vec<String>,
    /// Its link is suspect: the item changed since the link was reviewed, so its pass is of
    /// another wording.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suspect: bool,
    /// It passed, over a link that the model has reviewed and that has no review recorded:
    /// whether it tests the item, nobody has said. No mark beside an outdated pass.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unreviewed: bool,
    /// When it passed, but it or the item reads otherwise now than in every run it passed
    /// in: the commits of those runs, and in `changed` which of the two changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_since: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed: Vec<String>,
    /// When it passed, and reads as it did then, as the item does: the commits of the runs it
    /// passed in, where none of them has this link. Its pass counts all the same.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_since: Vec<String>,
    /// With `linked_since`: the type its link to the item had there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_as: Option<String>,
    /// Its link to the item, by its place in the target, and where its review stands; `None`
    /// for a link that is not reviewed.
    #[serde(skip)]
    pub(in crate::api) link: Option<(Mark, LinkReview)>,
    /// In a report, of a reviewed link: `reviewed`, `suspect` or `unreviewed`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// In a report, of a link whose review is current: the commit that recorded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_in: Option<ReviewedIn>,
}

impl Linking {
    /// Whether it passed, but not the present wording.
    pub fn outdated(&self) -> bool {
        self.outcome == Verdict::Pass && (self.suspect || !self.changed_since.is_empty())
    }

    /// Whether its pass counts over a link with no review recorded.
    fn passes_unreviewed(&self) -> bool {
        let review = self.link.map(|(_, review)| review);
        self.outcome == Verdict::Pass
            && self.out_of_scope.is_none()
            && !self.outdated()
            && review == Some(LinkReview::Unreviewed)
    }

    /// Whether the target is the opened project's own, where its links are reviewed.
    pub fn is_local(&self) -> bool {
        self.at.is_local()
    }
}

/// The links that the runs they pass by did not have, of every link of `through`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct LinkedSince {
    pub count: usize,
    /// The first of them, as `ITEM ← TARGET`.
    pub links: Vec<String>,
    /// The target of the first.
    #[serde(skip)]
    pub(in crate::api) target: String,
    /// The most commits that one of them names.
    #[serde(skip)]
    pub(in crate::api) runs: usize,
}

/// An item that targets link to, with its status.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StatusRow {
    pub item: ItemSummary,
    /// The item itself: its id may be another project's too.
    #[serde(skip)]
    pub(crate) at: ItemRef,
    pub status: Status,
    /// When the item itself is out of scope and its status is `out_of_scope`: by this
    /// rule (an index into the section's `out_of_scope`); absent beside any other status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_of_scope: Option<usize>,
    /// When its status is `no_link_needed`: by this exception (an index into the link's
    /// `exceptions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exception: Option<usize>,
    /// The item itself is out of scope by this rule (an index into the section's
    /// `out_of_scope`) and has a result all the same, which its status says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matched_by: Option<usize>,
    /// Targets that failed and link to it with another link than those of `outcome.through`:
    /// no part of its status.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<Beside>,
    /// When it passes: the expected runs, by name, in which a rule excuses every target that
    /// links to it, and none the item itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untested_in: Vec<String>,
    /// For each of them, the rules that excuse the targets there.
    #[serde(skip)]
    pub(in crate::api) untested_by: Vec<BTreeSet<usize>>,
    pub targets: Vec<Linking>,
    /// In a `report` with `fields`: those it has, as written.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
}

/// A failed target that links to an item with a link that gives it no status.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Beside {
    /// Its key, else its short id.
    pub name: String,
    pub id: String,
    /// The type of its link.
    pub link: String,
    pub outcome: Verdict,
}

/// The items that pass though no target was expected for them in some of the runs, of every
/// link of `through`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Untested {
    /// The runs, by name.
    pub runs: Vec<String>,
    pub count: usize,
    /// The first of the items.
    pub items: Vec<String>,
    /// Of a single item: its targets, and the rules that excuse them there.
    #[serde(skip)]
    pub(in crate::api) by: Option<(Vec<String>, BTreeSet<usize>)>,
}

impl StatusRow {
    /// Whether it passes, and one of its tests over a link with no review recorded.
    pub fn passes_unreviewed(&self) -> bool {
        self.status == Status::Pass && self.targets.iter().any(|t| t.unreviewed)
    }

    /// Whether it passes, one of its tests over a link younger than the run, and none over a
    /// link with no review recorded, which is said first.
    pub fn passes_younger(&self) -> bool {
        self.status == Status::Pass
            && !self.passes_unreviewed()
            && self.targets.iter().any(|t| !t.linked_since.is_empty())
    }

    /// The model rule that excuses the item itself: an index into the section's
    /// `out_of_scope`, or into the link's `exceptions`, as its status says.
    pub fn excused_by(&self) -> Option<usize> {
        self.out_of_scope.or(self.exception)
    }
}

/// An exception of the link's `require_incoming` (ADR 0049), with what it did in this run.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct LinkException {
    /// The query of the items that need no link.
    pub items: String,
    pub reason: String,
    /// The items no target links to whose status it made `no link needed`.
    pub count: usize,
}

/// What a `query` matches: how many, and per outcome or status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Matching<K: Ord> {
    pub count: usize,
    pub counts: BTreeMap<K, usize>,
    /// Of items: how many of those that pass do so over a link with no review recorded.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_unreviewed: usize,
    /// Of items: how many of the others that pass do so over a link younger than the run.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_younger: usize,
    /// Of targets: how many of those that pass are outdated.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_outdated: usize,
}

impl<K: Ord> Matching<K> {
    /// Of rows with these outcomes or statuses (none: of a type without an outcome).
    fn of(rows: impl Iterator<Item = Option<K>>) -> Matching<K> {
        let mut m = Matching {
            count: 0,
            counts: BTreeMap::new(),
            pass_unreviewed: 0,
            pass_younger: 0,
            pass_outdated: 0,
        };
        for k in rows {
            m.count += 1;
            if let Some(k) = k {
                *m.counts.entry(k).or_insert(0) += 1;
            }
        }
        m
    }
}

/// The items, or targets, that have the same values of the `group_by` fields.
#[derive(Debug, Clone, PartialEq, Serialize, JsonSchema)]
pub struct CountGroup<K: Ord> {
    /// The fields' values; `null` for one without a value.
    pub values: BTreeMap<String, Value>,
    pub count: usize,
    pub counts: BTreeMap<K, usize>,
}

/// The items one link of `outcome.through` reaches, worst status first.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Through {
    pub link: String,
    /// The exceptions of the link rules that ask for this link, lettered `(a)`, `(b)` in
    /// text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub exceptions: Vec<LinkException>,
    /// Projects not available in which a test of an item here with status `no link` may be
    /// (ADR 0048).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub may_be_in: Vec<String>,
    /// With `summary`, only those that do not pass (nor are excused by a model rule); with
    /// `query`, only those it matches, but for those out of scope.
    pub items: Vec<StatusRow>,
    /// Items per status, of the whole run.
    pub counts: BTreeMap<Status, usize>,
    /// How many of those that pass do so over a link with no review recorded, of the whole run.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_unreviewed: usize,
    /// How many of the others that pass do so over a link younger than the run.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_younger: usize,
    /// With `query`: the items it matches, those out of scope too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matching: Option<Matching<Status>>,
    /// With `group_by`: the items per combination of values, with `query` only of those it
    /// matches; in the model's order of values, those without a value last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<CountGroup<Status>>,
    /// One with several values of a field counts in the group of each, so the groups add
    /// up to more than there are.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub groups_overlap: bool,
    /// Items not listed, by `summary`, `query` or `group_by`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: usize,
}

impl<K: Ord> Matching<K> {
    /// Beside the count of those that pass.
    pub fn doubts(&self) -> words::Doubts {
        words::Doubts {
            unreviewed: self.pass_unreviewed,
            younger: self.pass_younger,
        }
    }
}

impl Through {
    pub(crate) fn doubts(&self) -> words::Doubts {
        words::Doubts {
            unreviewed: self.pass_unreviewed,
            younger: self.pass_younger,
        }
    }
}

/// The model's `outcome` of an event type.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct OutcomeRule {
    pub field: String,
    pub pass: Vec<String>,
    pub fail: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<String>,
}

/// A rule of the model's `out_of_scope` (ADR 0046), with what it did in this run.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ScopeRule {
    /// The query of the items a run is not meant to judge.
    pub items: String,
    /// The expression over a source's fields; absent: every source.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sources: Option<String>,
    pub reason: String,
    /// The sources read that it holds for: indices into the section's `sources`.
    pub applies_to: Vec<usize>,
    /// The expected runs without a file that it holds for, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub absent_runs: Vec<String>,
    /// The items it puts out of scope in this run, of every project judged: its targets
    /// without an event, and the items whose status it made `out of scope` (a target
    /// with an event is judged, and not counted). Where runs are expected, also the targets
    /// it excuses from a result in one of them.
    pub items_out: usize,
    /// The items through a link that it matches and whose status says their result all the same.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub judged: usize,
    /// A warning (`event-out-of-scope`) names it.
    #[serde(skip)]
    pub warned: bool,
}

/// The targets a run has no event of, though it is meant to judge them.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct WithoutResult {
    pub count: usize,
    /// Those of them without a link of `outcome.through`, whatever other links they have, so that
    /// no status shows that they are missing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unlinked: Vec<ItemSummary>,
}

/// The events of one type, under its label.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TypeSection {
    #[serde(rename = "type")]
    pub event_type: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<OutcomeRule>,
    /// The model's rules of what a run is not meant to judge, lettered `(a)`, `(b)` in
    /// text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub out_of_scope: Vec<ScopeRule>,
    /// The sources its events come from; with `out_of_scope` rules, after them every other
    /// source read that the type accepts (a run without its events still expects them), and
    /// so with expected `runs`.
    pub sources: Vec<SourceRow>,
    /// The runs a result is expected in, one for each combination the model names
    /// (`expect_each`); of the whole run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub runs: Vec<RunRow>,
    /// Each target with its events, worst outcome first; with `summary`, only those that
    /// do not pass (none of a type without an outcome); with `query`, only those it matches
    /// and those linking to an item it matches.
    pub targets: Vec<TargetRow>,
    /// With `query`: the targets it matches or that link to an item it matches.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matching: Option<Matching<Verdict>>,
    /// With `group_by`: the targets of a type without `through`, per combination of
    /// values, with `query` only of those it matches; in the model's order of values, those without a value last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<CountGroup<Verdict>>,
    /// One with several values of a field counts in the group of each, so the groups add
    /// up to more than there are.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub groups_overlap: bool,
    /// Targets not listed, by `summary`, `query` or `group_by`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: usize,
    /// Through each link of `outcome.through`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub through: Vec<Through>,
    /// Events of this type read, with a target or not.
    pub events: usize,
    /// Targets per outcome, of the whole run, with an `outcome`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub counts: BTreeMap<Verdict, usize>,
    /// How many of the targets that pass are outdated, of the whole run: they or an item they
    /// link to read otherwise now, or that link is suspect. Each counts once.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_outdated: usize,
    /// With an `outcome`: the targets without an event in the whole run, but for obsolete
    /// ones and those out of scope; absent when there are none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_result: Option<WithoutResult>,
    /// The items that pass without a target expected for them in some of the `runs`, with
    /// `query` only those it matches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub untested: Vec<Untested>,
    /// The links younger than the run that items pass over, with `query` only of the items it
    /// matches.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_since: Option<LinkedSince>,
}

impl TypeSection {
    /// Whether every outcome and status of the run is pass (or excused by a model rule),
    /// shown or not, with at least one target (a type without an outcome has none: its
    /// events are only listed). Where the model names the runs a result is expected in, a
    /// target without any is missing in all of them, also one without a link of `through`.
    pub fn all_pass(&self) -> bool {
        self.target_count() > 0
            && passes(&self.counts)
            && (self.runs.is_empty() || self.without_result.is_none())
            && self.through.iter().all(|t| accepts(&t.counts))
    }
}

fn passes(targets: &BTreeMap<Verdict, usize>) -> bool {
    targets.keys().all(|v| *v == Verdict::Pass)
}

fn accepts(items: &BTreeMap<Status, usize>) -> bool {
    items.keys().all(|s| s.accepted())
}

impl TypeSection {
    /// Its targets, those not listed counted.
    pub fn target_count(&self) -> usize {
        self.targets.len() + self.left_out
    }

    /// Only what does not pass: `summary`.
    fn summarized(&mut self) {
        let before = self.targets.len();
        match self.outcome {
            Some(_) => (self.targets).retain(|t| t.outcome != Some(Verdict::Pass)),
            None => self.targets.clear(),
        }
        self.left_out += before - self.targets.len();
        for x in &mut self.through {
            let before = x.items.len();
            x.items.retain(|i| !i.status.accepted());
            x.left_out += before - x.items.len();
        }
    }
}

impl Through {
    /// Its items, those not listed counted.
    pub fn item_count(&self) -> usize {
        self.items.len() + self.left_out
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Why a `query` could not be answered for items of a project.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct QueryProblem {
    /// The project's id; absent for the opened one when it has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    pub error: String,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct EventsResult {
    /// With `head`: the version judged, its commit and model, and each external project's
    /// commit there, absent where it is not known and the project was taken as it is now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<super::report::VersionInfo>,
    /// Only the items this query matches are listed, and the targets linking to them:
    /// `matching` counts them, `ok` and every `counts` are of the whole run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// The projects the query failed over, for some items at least: those do not match, but
    /// not because the query says so.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub query_problems: Vec<QueryProblem>,
    /// The fields the `groups` are of.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub group_by: Vec<String>,
    pub files: Vec<EventFile>,
    /// One section per event type with events (or asked for, or with a result expected in each
    /// of its runs), in the model's order.
    pub types: Vec<TypeSection>,
    pub diagnostics: Vec<Diagnostic>,
    /// What cannot be known of the run, such as whether an item changed since: why no
    /// version is compared, and uncommitted changes; and a selection the rules read that finds
    /// nothing. No warnings: `strict` accepts them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    pub errors: usize,
    pub warnings: usize,
    /// As the exit status says: no error; with `strict`, no warning either, and every
    /// outcome and status pass, shown or not.
    pub ok: bool,
    /// Whether there are results and every outcome and status is pass, shown or not:
    /// `ok` says so only with `strict`.
    pub all_pass: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
    /// Asked with `summary`: what the run leaves open, for text output (every row stands in the
    /// fields above).
    #[serde(skip)]
    pub open: Option<Vec<OpenRow>>,
    /// Whether the runs were made on the commit judged, for text output (each source has its
    /// `other_commit`).
    #[serde(skip)]
    pub(crate) made: Made,
    /// Every target of a wrong type is of this other project, whose model judges them: what to
    /// ask instead, for text output.
    #[serde(skip)]
    pub whose_run: Option<String>,
    /// The commit of the opened project that every source was made on, where that is another than
    /// the one judged at and the run can be judged there: what a UI offers. No part of the report.
    #[serde(skip)]
    #[schemars(skip)]
    pub made_on: Option<String>,
}

/// How many of a run's sources were made on another commit of the opened project than the one
/// judged, by what is known: a commit that is not found here, or is another project's, is not
/// counted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Made {
    pub(crate) elsewhere: usize,
    pub(crate) sources: usize,
    /// Those that name one that is not known here, or is another project's.
    pub(crate) unknown: usize,
    /// Every result is of such a source, so that none was made on the commit judged.
    pub(crate) none_here: bool,
}

/// What a run comes to, the worst first: `tyr events` and `tyr report --events` say it with
/// the same word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Overall {
    /// The exit status is 1: an error, or with `strict` a warning or something not pass.
    Failed,
    /// The files hold no event.
    NoEvents,
    /// Some outcome or status is not pass, which fails only with `strict`.
    NotAllPass,
    Ok,
}

impl Overall {
    /// As text output writes it.
    pub fn word(self) -> &'static str {
        match self {
            Overall::Failed => "failed",
            Overall::NoEvents => "no events",
            Overall::NotAllPass => "not all pass",
            Overall::Ok => "ok",
        }
    }
}

impl EventsResult {
    /// The events in the files, of whatever type.
    pub fn event_count(&self) -> usize {
        self.files.iter().map(|f| f.events).sum()
    }

    /// The files that hold no event of any type, when others do: a run that stopped at once
    /// leaves such a file, and nothing else says so.
    pub fn without_events(&self) -> Option<String> {
        let names: Vec<String> = (self.files.iter())
            .filter(|f| f.events == 0)
            .map(|f| f.file.clone())
            .collect();
        (!names.is_empty() && names.len() < self.files.len()).then(|| {
            format!(
                "no event in {} of {} files: {}",
                names.len(),
                self.files.len(),
                words::first_names(&names)
            )
        })
    }

    /// What the whole run comes to.
    pub fn overall(&self) -> Overall {
        match (self.ok, self.event_count(), self.all_pass) {
            (false, _, _) => Overall::Failed,
            (true, 0, _) => Overall::NoEvents,
            (true, _, false) => Overall::NotAllPass,
            (true, _, true) => Overall::Ok,
        }
    }

    /// Without the lists of targets and items.
    pub(crate) fn only_counts(&mut self) {
        for t in &mut self.types {
            t.left_out += std::mem::take(&mut t.targets).len();
            for x in &mut t.through {
                x.left_out += std::mem::take(&mut x.items).len();
            }
        }
    }

    /// With a `query`: whether something it matches passes and nothing it matches does
    /// not, whatever the rest of the run does.
    pub fn matching_pass(&self) -> bool {
        let targets = || self.types.iter().filter_map(|t| t.matching.as_ref());
        let items = || {
            (self.types.iter())
                .flat_map(|t| t.through.iter())
                .filter_map(|x| x.matching.as_ref())
        };
        targets().all(|m| passes(&m.counts))
            && items().all(|m| accepts(&m.counts))
            && (targets().any(|m| m.counts.contains_key(&Verdict::Pass))
                || items().any(|m| m.counts.contains_key(&Status::Pass)))
    }
}

pub fn run(ws: &Workspace, args: &EventsArgs) -> Result<EventsResult> {
    if args.summary && !args.group_by.is_empty() {
        bail!(
            InvalidInput,
            "group_by gives only counts already: leave out summary"
        );
    }
    let at = at_version(ws, args)?;
    let ws = at.as_ref().map_or(ws, |a| &a.ws);
    let mut result = judge_at(ws, at.as_ref(), args, &mut Versions::default())?;
    if !args.group_by.is_empty() {
        result.only_counts();
    }
    if result.query.is_some() {
        view::leave_out_of_scope(&mut result);
    }
    if args.summary {
        result.open = Some(open(ws, &result));
        result.types.iter_mut().for_each(TypeSection::summarized);
    }
    Ok(result)
}

/// The version `args` asks to judge in place of the working tree.
pub(crate) fn at_version(ws: &Workspace, args: &EventsArgs) -> Result<Option<AtVersion>> {
    (args.head.as_deref())
        .map(|rev| AtVersion::read(ws, rev))
        .transpose()
}

/// The run judged, with its groups and with `query` only what it matches, with the items already
/// read at other commits, and those read now added to `versions`; `summary` is not read, and
/// every row is listed.
#[cfg(test)]
pub(crate) fn judge_with(
    ws: &Workspace,
    args: &EventsArgs,
    versions: &mut Versions,
) -> Result<EventsResult> {
    let at = at_version(ws, args)?;
    let ws = at.as_ref().map_or(ws, |a| &a.ws);
    judge_at(ws, at.as_ref(), args, versions)
}

/// [`judge_with`], for a version read already: `ws` is its workspace.
pub(crate) fn judge_at(
    ws: &Workspace,
    at: Option<&AtVersion>,
    args: &EventsArgs,
    versions: &mut Versions,
) -> Result<EventsResult> {
    let whose = match args.head.is_some() {
        true => Whose::Named,
        false => Whose::Last,
    };
    judge_as(ws, at, args, versions, whose)
}

/// The run judged for a report, on the version `at` or on the project as it is.
pub(crate) fn judge_for_report(
    ws: &Workspace,
    at: Option<&AtVersion>,
    args: &EventsArgs,
) -> Result<EventsResult> {
    judge_as(ws, at, args, &mut Versions::default(), Whose::Report)
}

fn judge_as(
    ws: &Workspace,
    at: Option<&AtVersion>,
    args: &EventsArgs,
    versions: &mut Versions,
    whose: Whose,
) -> Result<EventsResult> {
    let model = &ws.project().model;
    if let (true, Some(a)) = (model.events.is_empty(), at) {
        bail!(
            InvalidInput,
            "the model at {} defines no event types: this run cannot be judged at that version",
            a.info.rev
        );
    }
    if model.events.is_empty() {
        bail!(
            InvalidInput,
            "the model defines no event types: add `event_sources:` and `events:` to tyr-model.yaml (`tyr model --schema` describes them)"
        );
    }
    for t in &args.types {
        if model.event_type(t).is_none() {
            bail!(
                InvalidInput,
                "unknown event type '{t}' (the model defines: {})",
                (model.events.iter())
                    .map(|e| e.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    let query = (args.query.as_deref())
        .filter(|q| !q.trim().is_empty())
        .map(|q| view::compile(ws, &args.types, q))
        .transpose()?;
    view::check_group_by(ws, &args.types, &args.group_by)?;
    let paths = files(ws, &args.paths)?;
    let labels = labels(ws, &paths);
    let mut judged = Judged::new(ws, args, at, whose);
    for ((path, _), (label, inside)) in paths.iter().zip(labels) {
        if inside {
            judged.inside.insert(label.clone());
        }
        judged.file(path, label)?;
    }
    let mut result = judged.finish(versions);
    result.whose_run = result.whose_run.map(|id| {
        let files: Vec<Word> = (args.paths.iter())
            .map(|p| super::command_word(p.trim()))
            .collect();
        crate::hint!(
            "the targets of a wrong type are all of {id}, so this may be a run of that project: `tyr events {}{} --project {id}`",
            Word::all(&files),
            if args.strict { " --strict" } else { "" },
        )
    });
    // What is wrong with the selections its rules read (ADR 0047).
    let shown: Vec<&EventType> = (result.types.iter())
        .filter_map(|t| model.event_type(&t.event_type))
        .collect();
    let world = ws.snapshot().world();
    result.diagnostics.extend(stale::selections(&world, &shown));
    let empty = stale::empty(&world, &shown).into_iter();
    result.notes.extend(empty.map(|(_, note)| note));
    // A rule that asks for what cannot be, or names a key that is gone: `check` says it too.
    result.diagnostics.extend(
        (scope::problems(&world, shown.iter().copied()).into_iter())
            .map(|(s, code, p)| crate::check::model_diag(model, s, code, p)),
    );
    sort_diagnostics(&mut result.diagnostics);
    result.errors = (result.diagnostics.iter())
        .filter(|d| d.severity == Severity::Error)
        .count();
    result.warnings = result.diagnostics.len() - result.errors;
    result.strict = args.strict;
    result.all_pass = !result.types.is_empty() && result.types.iter().all(TypeSection::all_pass);
    result.ok = result.errors == 0 && (!args.strict || result.warnings == 0 && result.all_pass);
    // Only what is shown, from here on.
    if let Some(q) = &query {
        view::filter(ws, q, &mut result)?;
    }
    if !args.group_by.is_empty() {
        view::group(ws, &args.group_by, &mut result);
    }
    Ok(result)
}

/// The files `paths` name, in order, each once: a file under the first of the
/// workspace's directories where it is, or every file a glob matches there, sorted; with its
/// name as given, below the directory a glob names.
fn files(ws: &Workspace, paths: &[String]) -> Result<Vec<(PathBuf, String)>> {
    if paths.iter().all(|p| p.trim().is_empty()) {
        bail!(
            InvalidInput,
            "give the run's files: `tyr events PATH…` (globs allowed, such as build/logs/*.log)"
        );
    }
    let bases = ws.bases();
    let mut out: Vec<(PathBuf, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |p: PathBuf, given: String, out: &mut Vec<(PathBuf, String)>| {
        let key = crate::store::canonical(&p).unwrap_or_else(|_| p.clone());
        if seen.insert(key) {
            out.push((p, as_given(&given)));
        }
    };
    for raw in paths.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let raw = &plain(Path::new(raw));
        if let Some(dir) = glob_dir(&bases, raw) {
            let base = (bases.iter())
                .find(|b| crate::store::is_dir(&b.join(dir)))
                .unwrap_or(&bases[0]);
            // Matched below that directory: a `[` in the name of the project's folder is no
            // pattern.
            let from = base.join(dir);
            let rest = Path::new(&raw[dir.len()..]);
            let glob = globset::GlobBuilder::new(&slashed(rest))
                .literal_separator(true)
                .build()
                .map_err(|e| err!(InvalidInput, "invalid pattern '{raw}': {e}"))?
                .compile_matcher();
            let mut found = Vec::new();
            walk(&from, &mut found);
            // (`*/../../x` is above the directory: nothing is found, rather than another file.)
            found.retain(|f| {
                !climbs(rest)
                    && (f.strip_prefix(&from)).is_ok_and(|below| glob.is_match(slashed(below)))
            });
            found.sort();
            if found.is_empty() {
                bail!(NotFound, "no file matches '{raw}'");
            }
            for f in found {
                let below = f.strip_prefix(&from).unwrap_or(&f);
                let given = format!("{dir}{}", below.to_string_lossy());
                add(f, given, &mut out);
            }
            continue;
        }
        let Some(p) = (bases.iter())
            .map(|b| b.join(raw))
            .find(|p| crate::store::exists(p))
        else {
            bail!(NotFound, "no such file: {raw}");
        };
        if crate::store::is_dir(&p) {
            bail!(
                InvalidInput,
                "{raw} is a directory: give its files, or a glob such as {}/*.log",
                raw.trim_end_matches(['/', '\\'])
            );
        }
        add(p, raw.to_string(), &mut out);
    }
    Ok(out)
}

/// `path` as text, on Windows without the `\\?\` that `canonicalize` puts before it, where it
/// means the same without.
pub(super) fn plain(path: &Path) -> String {
    match cfg!(windows) {
        true => crate::store::shown_dir(path),
        false => path.to_string_lossy().into_owned(),
    }
}

/// [`plain`], with `/` between its parts; not where `\\?\` stays, after which `/` separates
/// nothing.
pub(super) fn shown(path: &Path) -> String {
    let path = plain(path);
    match cfg!(windows) && !path.starts_with(r"\\?\") {
        true => path.replace('\\', "/"),
        false => path,
    }
}

/// The directory a glob names before its first wildcard, as written: `build/logs/`. `None`
/// for a path that is no glob; the `?` of a `\\?\` that stays on Windows, as before a network
/// path, makes none, and neither does a `[` in the name of a folder that one of `bases` is in or
/// below: an absolute glob names it, as the folder is called.
pub(super) fn glob_dir<'a>(bases: &[&Path], raw: &'a str) -> Option<&'a str> {
    let sep = |c: char| c == '/' || (cfg!(windows) && c == '\\');
    let wild = |from: usize| Some(from + raw[from..].find(['*', '?', '[', '{'])?);
    let mut at = wild(match cfg!(windows) && raw.starts_with(r"\\?\") {
        true => 4,
        false => 0,
    })?;
    let real: Vec<PathBuf> = (bases.iter())
        .filter_map(|b| crate::store::canonical(b).ok())
        .collect();
    // The end of the part with the wildcard, while that is such a folder.
    while let Some(end) = raw[at..].find(sep).map(|i| at + i) {
        let folder = (bases.iter())
            .filter_map(|b| crate::store::canonical(&b.join(&raw[..end])).ok())
            .any(|p| real.iter().any(|b| b.starts_with(&p)));
        if !folder {
            break;
        }
        at = wild(end)?;
    }
    Some(&raw[..raw[..at].rfind(sep).map_or(0, |i| i + 1)])
}

/// Whether `..` in the relative path `path` leads out of the directory it is below.
fn climbs(path: &Path) -> bool {
    let mut depth = 0;
    path.components().any(|c| {
        match c {
            std::path::Component::ParentDir => depth -= 1,
            std::path::Component::Normal(_) => depth += 1,
            _ => {}
        }
        depth < 0
    })
}

/// A path as it was given, with `/` between its parts and no `./` before it.
pub(super) fn as_given(raw: &str) -> String {
    let path = shown(Path::new(raw));
    let mut rest = path.as_str();
    while let Some(r) = rest.strip_prefix("./") {
        rest = r.trim_start_matches('/');
    }
    rest.to_string()
}

/// The names of the files `paths` in results: relative to the project's root when inside it,
/// else as given, since where a build machine keeps its files says nothing in an archived
/// report. Two files never share a name: one outside the project whose name another has keeps
/// its whole path. With whether each is inside.
fn labels(ws: &Workspace, paths: &[(PathBuf, String)]) -> Vec<(String, bool)> {
    let real = |p: &Path| crate::store::canonical(p).unwrap_or_else(|_| p.to_path_buf());
    let root = real(&ws.project().model.root);
    let named: Vec<(String, Option<String>)> = (paths.iter())
        .map(|(path, given)| {
            let path = real(path);
            match path.strip_prefix(&root) {
                Ok(rel) => (slashed(rel), None),
                Err(_) => (given.clone(), Some(shown(&path))),
            }
        })
        .collect();
    let mut taken: HashMap<&str, usize> = HashMap::new();
    for (name, _) in &named {
        *taken.entry(name).or_default() += 1;
    }
    (named.iter())
        .map(|(name, whole)| match whole {
            Some(whole) if taken[name.as_str()] > 1 => (whole.clone(), false),
            whole => (name.clone(), whole.is_none()),
        })
        .collect()
}

/// `p` with `/` between its parts and `.` and `..` resolved lexically.
pub(super) fn slashed(p: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut root = String::new();
    for c in p.components() {
        match c {
            std::path::Component::Prefix(x) => root.push_str(&x.as_os_str().to_string_lossy()),
            std::path::Component::RootDir => root.push('/'),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                parts.pop();
            }
            std::path::Component::Normal(s) => parts.push(s.to_string_lossy().into_owned()),
        }
    }
    root + &parts.join("/")
}

/// Every file below `dir`, its links not followed into directories.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = crate::store::list_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, out),
            Ok(_) if crate::store::is_file(&p) => out.push(p),
            _ => {}
        }
    }
}

/// An event read, with what the model makes of it.
struct Ev {
    file: String,
    line: usize,
    event_type: usize,
    target: ItemRef,
    fields: BTreeMap<String, Value>,
    /// Its source: an index into `Judged::sources`.
    source: Option<usize>,
    outcome: Option<Verdict>,
}

/// A source read: its row, and whether its events can be relied on.
struct Src {
    row: SourceRow,
    sound: bool,
    run: Run,
    col: usize,
}

/// An event whose target no item has the id of.
struct Missing {
    /// What was reported of it: an index into `Judged::diagnostics`.
    diagnostic: usize,
    /// Its source: an index into `Judged::sources`.
    source: usize,
    /// The id as items hold theirs.
    id: String,
}

/// How the words name the commit a run is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Whose {
    /// The project's last one.
    Last,
    /// That of the version the run itself is asked at (`--head`), by its name.
    Named,
    /// The one a report is of: the same words of a version as in a checkout of it (ADR 0059),
    /// where it need not be the last of the project.
    Report,
}

/// The events of the files read so far.
struct Judged<'a> {
    ws: &'a Workspace,
    /// The version judged, whose workspace `ws` is; none for the working tree.
    at: Option<&'a AtVersion>,
    whose: Whose,
    /// The files as they were given.
    paths: &'a [String],
    /// The event types asked for; all when empty.
    asked: &'a [String],
    world: World<'a>,
    /// The projects the model lists, which may hold a target.
    listed: crate::users::Listed<'a>,
    files: Vec<EventFile>,
    /// Those of them inside the project, relative to its root.
    inside: BTreeSet<String>,
    /// The files that hold a source or an event, as the file system names them.
    results: BTreeSet<PathBuf>,
    /// What tells their texts apart ([`apart::text_id`]).
    result_texts: BTreeSet<String>,
    /// What is worth saying of the versions, in words.
    versions_told: Vec<String>,
    /// [`EventsResult::made_on`].
    made_on: Option<String>,
    sources: Vec<Src>,
    events: Vec<Ev>,
    /// Events read per type, with a target or not.
    read: Vec<usize>,
    diagnostics: Vec<Diagnostic>,
    /// The targets that no item has the id of, in runs whose commit may still hold it.
    missing: Vec<Missing>,
    /// The targets of a type their event's type does not list.
    wrong_type: BTreeSet<ItemRef>,
    /// The last commit of each project asked for, by its index in the world, or why it has
    /// none.
    heads: HashMap<usize, std::result::Result<Head, String>>,
    /// The other commits the sources name, each once.
    others: Vec<Other>,
    readings: Readings,
}

impl<'a> Judged<'a> {
    fn new(
        ws: &'a Workspace,
        args: &'a EventsArgs,
        at: Option<&'a AtVersion>,
        whose: Whose,
    ) -> Judged<'a> {
        let world = ws.snapshot().world();
        Judged {
            ws,
            at,
            whose,
            paths: &args.paths,
            asked: &args.types,
            listed: crate::users::Listed::new(&world),
            world,
            files: Vec::new(),
            inside: BTreeSet::new(),
            results: BTreeSet::new(),
            result_texts: BTreeSet::new(),
            versions_told: Vec::new(),
            made_on: None,
            sources: Vec::new(),
            events: Vec::new(),
            read: vec![0; ws.project().model.events.len()],
            diagnostics: Vec::new(),
            missing: Vec::new(),
            wrong_type: BTreeSet::new(),
            heads: HashMap::new(),
            others: Vec::new(),
            readings: Readings::default(),
        }
    }

    fn diagnostic(
        &mut self,
        (file, line, col): (&str, usize, usize),
        severity: Severity,
        code: Code,
        message: String,
        item: Option<String>,
    ) {
        self.diagnostics.push(Diagnostic {
            file: file.to_string(),
            line,
            col,
            severity,
            code,
            message,
            item,
        });
    }

    /// Read the file at `path`, `label` in results.
    fn file(&mut self, path: &Path, label: String) -> Result<()> {
        let bytes = crate::store::read(path)
            .map_err(|e| err!(Io, "cannot read {}: {e}", path.display()))?;
        if !crate::store::is_file(path) {
            // A pipe: the tests ran while it was read, and a commit may have landed meanwhile.
            crate::vcs::forget();
        }
        let sha256 = crate::model::sha256_hex(&bytes);
        // UTF-16 without a byte order mark is valid UTF-8 of every other byte NUL, in which no
        // tag is found: a run that failed would look like one without events.
        let nul = memchr::memchr(0, &bytes);
        let text = std::str::from_utf8(&bytes).ok().filter(|_| nul.is_none());
        let Some(text) = text else {
            let utf16 = bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff");
            let what = match (utf16, nul) {
                (true, _) => "is UTF-16, not UTF-8".to_string(),
                (false, Some(at)) => format!(
                    "holds a NUL byte (byte {}), so it is UTF-16 or damaged",
                    at + 1
                ),
                (false, None) => "is not valid UTF-8".to_string(),
            };
            self.diagnostic(
                (&label, 1, 1),
                Severity::Error,
                Code::NotUtf8,
                format!("the file {what}: its events are not read; save it as UTF-8"),
                None,
            );
            self.files.push(EventFile {
                file: label,
                sha256,
                sources: 0,
                events: 0,
            });
            return Ok(());
        };
        let read = crate::events::read(text, crate::events::is_xml(path, text));
        for i in &read.issues {
            let severity = Severity::Error;
            self.diagnostic(
                (&label, i.line, i.col),
                severity,
                i.code,
                i.message.clone(),
                None,
            );
        }
        let first = self.sources.len();
        for s in &read.sources {
            let sound = self.source(&label, s);
            self.sources.push(sound);
        }
        for (k, e) in read.events.iter().enumerate() {
            let broken = read.in_broken_source(k);
            self.event(&label, e, e.source.map(|s| first + s), broken);
        }
        if !(read.sources.is_empty() && read.events.is_empty()) {
            self.results.extend(crate::store::canonical(path));
            self.result_texts.insert(match text.contains("\r\n") {
                true => apart::text_id(text),
                false => sha256.clone(),
            });
        }
        self.files.push(EventFile {
            file: label,
            sha256,
            sources: read.sources.len(),
            events: read.events.len(),
        });
        Ok(())
    }

    /// A source as the model takes it.
    fn source(&mut self, file: &str, s: &crate::events::Source) -> Src {
        let ws = self.ws;
        let model = &ws.project().model;
        let at = (file, s.line, s.col);
        let ty = s.attrs.iter().find(|a| a.0 == "type").map(|a| a.1.trim());
        let mut row = SourceRow {
            file: file.to_string(),
            line: s.line,
            source_type: ty.unwrap_or_default().to_string(),
            fields: BTreeMap::new(),
            events: 0,
            targets: 0,
            other_commit: false,
            said: with_results::Said::of_tag(&s.attrs),
        };
        let mut run = Run::NoCommit;
        let mut sound = !s.nested && (!s.wrapping || s.closed);
        let def = match ty {
            None | Some("") => {
                self.diagnostic(
                    at,
                    Severity::Error,
                    Code::MalformedTag,
                    "a <tyr-event-source> needs a type: <tyr-event-source type=\"…\" …>".into(),
                    None,
                );
                return Src {
                    row,
                    sound: false,
                    run,
                    col: s.col,
                };
            }
            Some(t) => match model.event_source(t) {
                Some(d) => d,
                None => {
                    let known: Vec<&str> = model
                        .event_sources
                        .iter()
                        .map(|e| e.name.as_str())
                        .collect();
                    self.diagnostic(
                        at,
                        Severity::Error,
                        Code::EventUnknownSource,
                        format!(
                            "unknown event source type '{t}' (the model defines: {}){}",
                            if known.is_empty() {
                                "none".to_string()
                            } else {
                                known.join(", ")
                            },
                            crate::diagnostic::suggestion(t, &known)
                        ),
                        None,
                    );
                    return Src {
                        row,
                        sound: false,
                        run,
                        col: s.col,
                    };
                }
            },
        };
        let what = format!("{SOURCE} {}", def.name);
        let (fields, ok) = typed_fields(&def.fields, &s.attrs, &["type"], &what, at, self);
        sound &= ok;
        row.fields = fields;
        if let Some(c) = &def.commit
            && let Some(v) = row
                .fields
                .get(c)
                .and_then(Value::as_str)
                .map(str::to_string)
            && let Some(k) = external::commit_project(&self.world, model, &def.name)
        {
            run = self.run_of(k, c, &v, at);
            row.other_commit = matches!(run, Run::Other(_));
        }
        Src {
            row,
            sound,
            run,
            col: s.col,
        }
    }

    /// An event as the model takes it.
    fn event(&mut self, file: &str, e: &crate::events::Event, source: Option<usize>, broken: bool) {
        let ws = self.ws;
        let model = &ws.project().model;
        let at = (file, e.line, e.col);
        let attr = |n: &str| e.attrs.iter().find(|a| a.0 == n).map(|a| a.1.trim());
        let src_type = source.map(|s| self.sources[s].row.source_type.clone());
        let src_def = src_type.as_deref().and_then(|t| model.event_source(t));
        // Its type: its own, else its source's default.
        let ty = match attr("type") {
            Some(t) if !t.is_empty() => t.to_string(),
            _ => match src_def.and_then(|d| d.default_event.clone()) {
                Some(d) => d,
                None => {
                    // An unknown source, or none, is reported already.
                    if let Some(d) = src_def {
                        self.diagnostic(
                            at,
                            Severity::Error,
                            Code::EventNoType,
                            format!(
                                "the event names no type, and event source {} has no default_event: give type=\"…\"",
                                d.name
                            ),
                            None,
                        );
                    } else if source.is_none() {
                        // `event-no-source` said it; the type cannot be known either.
                    } else {
                        self.diagnostic(
                            at,
                            Severity::Error,
                            Code::EventNoType,
                            "the event names no type, and its source's type is unknown: give type=\"…\"".into(),
                            None,
                        );
                    }
                    return;
                }
            },
        };
        let Some(k) = model.events.iter().position(|d| d.name == ty) else {
            let known: Vec<&str> = model.events.iter().map(|d| d.name.as_str()).collect();
            self.diagnostic(
                at,
                Severity::Error,
                Code::EventUnknownType,
                format!(
                    "unknown event type '{ty}' (the model defines: {}){}",
                    known.join(", "),
                    crate::diagnostic::suggestion(&ty, &known)
                ),
                None,
            );
            return;
        };
        let def: &EventType = &model.events[k];
        // Events of other types than those asked for are left out, and their problems.
        if !self.asked.is_empty() && !self.asked.contains(&def.name) {
            return;
        }
        self.read[k] += 1;
        let mut sound = !broken && source.is_some_and(|s| self.sources[s].sound);
        if let Some(t) = &src_type
            && src_def.is_some()
            && !def.from_source(t)
        {
            sound = false;
            self.diagnostic(
                at,
                Severity::Error,
                Code::EventWrongSource,
                format!(
                    "events {} come from {}, not from event source {t}",
                    def.name,
                    def.sources.join(", ")
                ),
                None,
            );
        }
        let target = match attr("target") {
            None | Some("") => {
                self.diagnostic(
                    at,
                    Severity::Error,
                    Code::MalformedTag,
                    "an event needs a target: <tyr-event target=\"ITEM ID\" …/>".into(),
                    None,
                );
                return;
            }
            Some(t) => t.to_string(),
        };
        let Some(r) = self.find(&target) else {
            let whole = uuid::Uuid::parse_str(&target).is_ok() && target.len() == 36;
            let why = if whole {
                format!("no item has the id {target}: deleted, or mistyped")
            } else {
                format!(
                    "'{target}' is not an item's full id: an event names its target by the full id, which stays the same"
                )
            };
            if whole && let Some(source) = source {
                let diagnostic = self.diagnostics.len();
                self.missing.push(Missing {
                    diagnostic,
                    source,
                    id: crate::scan::canonical_id(&target),
                });
            }
            self.diagnostic(at, Severity::Error, Code::EventTargetMissing, why, None);
            return;
        };
        let item = self.world.item(r);
        let name = self.name(r);
        let item_type = self.world.type_name(r, 0);
        if !def.targets_type(&item_type) {
            sound = false;
            self.wrong_type.insert(r);
            self.diagnostic(
                at,
                Severity::Error,
                Code::EventTargetType,
                format!(
                    "events {} annotate {}, not {item_type}",
                    def.name,
                    def.targets.join(", ")
                ),
                Some(name.clone()),
            );
        }
        if item.obsolete {
            self.diagnostic(
                at,
                Severity::Warning,
                Code::EventTargetObsolete,
                "the target is obsolete: listed, and it judges no item through its links".into(),
                Some(name.clone()),
            );
        }
        // `copies` tells it.
        sound &= !self.is_shared(r);
        let what = format!("event {}", def.name);
        let (fields, ok) =
            typed_fields(&def.fields, &e.attrs, &["type", "target"], &what, at, self);
        sound &= ok;
        let outcome = def.outcome.as_ref().map(|o| {
            let value = attr(&o.field).unwrap_or_default();
            let v = if !fields.contains_key(&o.field) {
                Verdict::NotConcluded
            } else if o.fail.iter().any(|f| f == value) {
                Verdict::Fail
            } else if o.pass.iter().any(|p| p == value) {
                Verdict::Pass
            } else {
                Verdict::NotConcluded
            };
            // An event that cannot be relied on passes nothing; a failure stands.
            if v == Verdict::Pass && !sound {
                Verdict::NotConcluded
            } else {
                v
            }
        });
        self.events.push(Ev {
            file: file.to_string(),
            line: e.line,
            event_type: k,
            target: r,
            fields,
            source,
            outcome,
        });
    }

    /// The item with the full id `id`, in this project or one its model lists: no event type
    /// has targets in another.
    fn find(&self, id: &str) -> Option<ItemRef> {
        if uuid::Uuid::parse_str(id).is_err() || id.len() != 36 {
            return None;
        }
        let id = id.to_ascii_lowercase();
        let known = (0..self.world.members.len()).filter(|&k| self.listed.sees(k));
        known.into_iter().find_map(|k| {
            let m = self.world.member(k)?;
            let &i = m.graph.by_id.get(&id)?;
            Some(ItemRef {
                project: k,
                item: i,
            })
        })
    }

    /// An item's name: its key, else its short id; with its project's id when external.
    fn name(&self, r: ItemRef) -> String {
        let s = self.ws.summary_ref(r);
        match &s.project {
            Some(p) => format!("{p}:{}", s.name()),
            None => s.name(),
        }
    }

    /// The result, with a section per event type that has events, is in `asked` or expects a
    /// result in each of its runs.
    fn finish(mut self, versions: &mut Versions) -> EventsResult {
        self.read_others(versions);
        self.name_deleted();
        let asked = self.asked;
        let ws = self.ws;
        let model = &ws.project().model;
        let mut types = Vec::new();
        for (k, def) in model.events.iter().enumerate() {
            let named = asked.contains(&def.name);
            // Runs a result is expected in are missing, too, when no file has any.
            let read = self.read[k] > 0 || Runs::expected_of(model, def);
            if !named && (!asked.is_empty() || !read) {
                continue;
            }
            let (section, found) = self.section(k, def);
            types.push(section);
            self.diagnostics.extend(found);
        }
        let judged = judged_by(&self.world, &types);
        let unnamed = self.unnamed(&types, &judged);
        self.diagnostics.extend(unnamed);
        let differ = self.other_versions(&types, &judged);
        self.diagnostics.extend(differ);
        let not_read = self.not_read(&types, &judged);
        self.diagnostics.extend(not_read);
        let unavailable = self.unavailable(&types, &judged);
        self.diagnostics.extend(unavailable);
        let copies = self.copies(&types);
        self.diagnostics.extend(copies);
        sort_diagnostics(&mut self.diagnostics);
        // Of a type without an outcome no pass is judged.
        let mut notes = std::mem::take(&mut self.versions_told);
        notes.extend(self.named().iter().flat_map(|a| a.not_here(&judged)));
        notes.extend(self.of_no_run());
        notes.extend(self.unknowns(&types));
        let whose_run = self.whose_run();
        EventsResult {
            made: self.made(),
            head: self.named().map(|a| a.info(&judged)),
            query: None,
            query_problems: Vec::new(),
            group_by: Vec::new(),
            files: std::mem::take(&mut self.files),
            types,
            diagnostics: std::mem::take(&mut self.diagnostics),
            notes,
            errors: 0,
            warnings: 0,
            all_pass: false,
            ok: false,
            strict: false,
            open: None,
            whose_run,
            made_on: std::mem::take(&mut self.made_on),
        }
    }

    /// The one other project that all targets of a wrong type are of, by its id, when its own
    /// model judges events of them: the files are of a run of that project.
    fn whose_run(&self) -> Option<String> {
        let first = self.wrong_type.first()?;
        let k = first.project;
        let member = self.world.member(k).filter(|_| !first.is_local())?;
        let judged = |r: &ItemRef| {
            let ty = &member.project.items[r.item].item_type;
            (member.project.model.events.iter()).any(|e| e.targets_type(ty))
        };
        (self.wrong_type.iter())
            .all(|r| r.project == k && judged(r))
            .then(|| self.world.ids[k].map(str::to_string))?
    }

    /// The section of event type `def`, the `k`th, and what is found of its rules in this run:
    /// what `check` cannot tell of them, and results they put out of scope.
    fn section(&self, k: usize, def: &EventType) -> (TypeSection, Vec<Diagnostic>) {
        let mine: Vec<&Ev> = self.events.iter().filter(|e| e.event_type == k).collect();
        // Its sources, numbered in the order first used.
        let mut sources: Vec<SourceRow> = Vec::new();
        let mut index: HashMap<usize, usize> = HashMap::new();
        for e in &mine {
            if let Some(s) = e.source
                && !index.contains_key(&s)
            {
                index.insert(s, sources.len());
                sources.push(self.sources[s].row.clone());
            }
        }
        // With rules, or runs a result is expected in, every source read that the type
        // accepts: a run without its events still expects them (ADR 0046).
        let model = &self.ws.project().model;
        if !def.out_of_scope.is_empty() || Runs::expected_of(model, def) {
            for (s, src) in self.sources.iter().enumerate() {
                let t = &src.row.source_type;
                if !index.contains_key(&s) && model.event_source(t).is_some() && def.from_source(t)
                {
                    index.insert(s, sources.len());
                    sources.push(src.row.clone());
                }
            }
        }
        let mut runs = Runs::new(model, def, &sources, &index);
        with_results::name_sources(model, &runs.rows, &mut sources);
        let mut scope = match def.out_of_scope.is_empty() {
            true => Scope::none(),
            false => {
                let read: Vec<(usize, &SourceRow)> = (sources.iter().enumerate())
                    .filter(|(_, r)| model.event_source(&r.source_type).is_some())
                    .filter(|(_, r)| def.from_source(&r.source_type))
                    .collect();
                Scope::new(&self.world, model, def, &read, &runs.rows)
            }
        };
        // A rule refused for its steps excuses nothing, so it warns of no result either.
        let mut found: Vec<Diagnostic> = std::mem::take(&mut scope.problems)
            .into_iter()
            .map(|p| crate::check::model_diag(model, Severity::Error, Code::InvalidQuery, p))
            .collect();
        let mut by_target: BTreeMap<ItemRef, Vec<&Ev>> = BTreeMap::new();
        for e in &mine {
            by_target.entry(e.target).or_default().push(e);
        }
        for (s, &row) in &index {
            let of = || mine.iter().filter(|e| e.source == Some(*s));
            sources[row].events = of().count();
            let targets: BTreeSet<ItemRef> = of().map(|e| e.target).collect();
            sources[row].targets = targets.len();
        }
        let links = def.outcome.as_ref().map_or(&[][..], |o| &o.through);
        let vias: Vec<external::Via> = (links.iter())
            .map(|l| external::Via::new(&self.world, model, def, l))
            .collect();
        // With where a result is missing. Nothing is expected of an obsolete target.
        let expected = |r: ItemRef, ev: &[&Ev]| match self.world.item(r).obsolete {
            true => (runs::verdict_of(ev), runs::InRuns::default()),
            false => runs.judge(&scope, r, &self.judged_items(r, &vias), ev),
        };
        let judged: HashMap<ItemRef, (Verdict, runs::InRuns)> = match def.outcome {
            None => HashMap::new(),
            Some(_) => (by_target.iter())
                .map(|(r, ev)| (*r, expected(*r, ev)))
                .collect(),
        };
        let outcomes: HashMap<ItemRef, Option<Verdict>> = (by_target.keys())
            .map(|r| (*r, judged.get(r).map(|j| j.0)))
            .collect();
        let mut targets: Vec<TargetRow> = (by_target.iter())
            .map(|(r, ev)| TargetRow {
                item: self.ws.summary_ref(*r),
                outcome: outcomes[r],
                missing_in: (judged.get(r)).map_or(Vec::new(), |j| runs.names(&j.1.missing)),
                changed_since: match judged.get(r) {
                    Some((Verdict::Pass, i)) => {
                        self.since_in(&runs, &i.needed, *r, None, ev).commits
                    }
                    _ => Vec::new(),
                },
                outdated_for: Vec::new(),
                events: (ev.iter())
                    .map(|e| EventRow {
                        file: e.file.clone(),
                        line: e.line,
                        source: e.source.map(|s| index[&s]),
                        fields: e.fields.clone(),
                        outcome: e.outcome,
                        beside: {
                            let by = def.outcome.as_ref().map(|o| o.field.as_str());
                            with_results::event_words(&def.fields, &e.fields, by)
                        },
                    })
                    .collect(),
            })
            .collect();
        targets.sort_by(|a, b| {
            (a.outcome, a.item.name(), &a.item.id).cmp(&(b.outcome, b.item.name(), &b.item.id))
        });
        let mut counts = BTreeMap::new();
        for t in &targets {
            if let Some(o) = t.outcome {
                *counts.entry(o).or_insert(0) += 1;
            }
        }
        let mut through = match &def.outcome {
            None => Vec::new(),
            Some(o) => (o.through.iter())
                .map(|link| self.through(def, link, &outcomes, &by_target, (&scope, &runs)))
                .collect(),
        };
        outdated::name_items(self.ws, &mut targets, &through);
        runs.name_untested(&mut through, &by_target, &scope);
        self.name_beside(&mut through, &outcomes, &vias);
        let without_result = (def.outcome.as_ref())
            .and_then(|_| self.without_result(def, &vias, &outcomes, (&scope, &runs)));
        let in_runs = self.count_runs(def, &mut runs, &by_target, &vias, &scope);
        found.extend(self.out_of_their_scope(def, &by_target, &index, &mut scope));
        let targets_outdated = targets.iter().filter(|t| t.outdated()).count();
        let section = TypeSection {
            untested: beside::untested(&runs.rows, &through),
            linked_since: younger::linked_since(&through),
            event_type: def.name.clone(),
            label: def.label.clone(),
            outcome: def.outcome.as_ref().map(|o| OutcomeRule {
                field: o.field.clone(),
                pass: o.pass.clone(),
                fail: o.fail.clone(),
                through: o.through.clone(),
            }),
            out_of_scope: {
                let judged: std::collections::HashSet<ItemRef> = outcomes.keys().copied().collect();
                let statuses: Vec<(String, usize)> = (through.iter())
                    .flat_map(|t| t.items.iter())
                    .filter_map(|i| i.out_of_scope.map(|r| (i.item.id.clone(), r)))
                    .collect();
                scope.count(&self.world, def, &judged, &statuses, &in_runs);
                scope.count_judged(&through);
                scope.rules
            },
            sources,
            runs: runs.rows,
            targets,
            matching: None,
            groups: Vec::new(),
            groups_overlap: false,
            left_out: 0,
            through,
            events: self.read[k],
            counts,
            pass_outdated: targets_outdated,
            without_result,
        };
        (section, found)
    }
}

/// Whether the commit written `written` (whole, or at least 7 of its first characters)
/// is `head`.
fn same_commit(written: &str, head: &str) -> bool {
    let w = written.trim().to_ascii_lowercase();
    w.len() >= 7 && head.to_ascii_lowercase().starts_with(&w)
}

/// How messages name a source, before its type.
const SOURCE: &str = "event source";

/// The attributes of a tag as the fields `defs`, those in `skip` aside, typed; each
/// unknown, invalid or missing one reported at `at`. Whether all were as the model says.
fn typed_fields(
    defs: &[FieldDef],
    attrs: &[(String, String)],
    skip: &[&str],
    what: &str,
    at: (&str, usize, usize),
    out: &mut Judged,
) -> (BTreeMap<String, Value>, bool) {
    let mut fields = BTreeMap::new();
    let mut ok = true;
    for (name, value) in attrs.iter().filter(|a| !skip.contains(&a.0.as_str())) {
        let Some(d) = defs.iter().find(|d| d.name == *name) else {
            let known: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
            out.diagnostic(
                at,
                Severity::Error,
                Code::UnknownField,
                if known.is_empty() {
                    format!("{what} has no fields, but '{name}' is given")
                } else {
                    format!(
                        "unknown field '{name}' for {what} (known: {}){}",
                        known.join(", "),
                        crate::diagnostic::suggestion(name, &known)
                    )
                },
                None,
            );
            ok = false;
            continue;
        };
        if value.trim().is_empty() {
            continue;
        }
        match d.parse(value) {
            Ok(v) => {
                fields.insert(name.clone(), v);
            }
            Err(why) => {
                // A run records what it was: a version the model lists no more is no slip.
                let why = match what.starts_with(SOURCE) {
                    true => crate::diagnostic::without_suggestion(&why),
                    false => &why,
                };
                out.diagnostic(
                    at,
                    Severity::Error,
                    Code::InvalidFieldValue,
                    format!("field '{name}' of {what}: {why}{}", d.whose_type()),
                    None,
                );
                ok = false;
            }
        }
    }
    for d in defs.iter().filter(|d| d.required) {
        if !fields.contains_key(&d.name) && !attrs.iter().any(|a| a.0 == d.name) {
            out.diagnostic(
                at,
                Severity::Error,
                Code::MissingField,
                format!(
                    "required field '{}' ({}) of {what} is missing",
                    d.name,
                    d.kind.describe()
                ),
                None,
            );
            ok = false;
        } else if !fields.contains_key(&d.name)
            && attrs.iter().any(|a| a.0 == d.name && a.1.trim().is_empty())
        {
            out.diagnostic(
                at,
                Severity::Error,
                Code::MissingField,
                format!(
                    "required field '{}' ({}) of {what} is empty",
                    d.name,
                    d.kind.describe()
                ),
                None,
            );
            ok = false;
        }
    }
    (fields, ok)
}

#[cfg(test)]
mod tests;
