//! `tyr report`: the evidence of a baseline, or of a change, in one result (ADR 0041).
//!
//! A baseline report (no `base`) gives the stamp of the project as it is, a verdict per
//! gate, every item with its hash, a matrix per coverage rule both ways and every open
//! finding; with `since`, what changed since that version. A change report (`base`)
//! checks the base version too, read as the base wrote its files and model
//! ([`super::version::at`]), and gives what the change introduced and closed. Everything comes
//! from the operations that show each part on its own (`check`, `coverage`, `review
//! --list`, `diff`, `impact`): the report adds the base version, the matching and the
//! matrices, and decides nothing of its own. It reads files and version control and
//! nothing else: no host, no token.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::became::Became;
use super::check::CheckArgs;
use super::coverage::{Doubts, OtherVersion, RuleCoverage};
use super::diff::{DiffArgs, FieldDiff, ItemChange, ItemDiff, LinkDiff, Moved};
use super::history::outside::NAMED;
use super::history::{Given, ImpactArgs, Outside};
use super::history::{ReviewedIn, recorded};
use super::how_far::{Progress, decided_short};
use super::review::ReviewArgs;
use super::scope::Scope;
use super::stamp::{ModelStamp, Stamp};
use super::version::AtVersion;
use super::version::named::NamedVersion;
use super::{ItemSummary, Workspace};
use crate::diagnostic::{Diagnostic, Severity};
use crate::graph::ItemRef;
use crate::review::LinkReview;
use crate::scan::Project;
use crate::shell::Word;
use crate::{Result, bail};

mod change;
mod closed;
mod columns;
mod decided;
mod options;
mod same_finding;
mod weakened;
mod why;

use change::{change, only_reviewed};
use columns::Columns;
pub use decided::{DecidedChanged, DecidedNow, DecidedThen};
pub use same_finding::without_places;
use weakened::{exceptions_changed, weakened};
use why::LinkId;
pub use why::{ReviewAfter, ReviewDone, ReviewKept};

// A part of the report that can be asked for on its own (`sections`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum Section {
    Verdict,
    Items,
    Trace,
    Open,
    Events,
    Since,
    Changed,
    Impact,
    Findings,
    Gaps,
    Reviews,
    Model,
    Inputs,
}

/// One section stands for a list of one, as `super::one_or_many` reads texts.
fn one_or_more<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Section>, D::Error> {
    let names = super::one_or_many(d)?;
    (names.into_iter())
        .map(|n| serde_json::from_value(n.into()).map_err(serde::de::Error::custom))
        .collect()
}

impl Section {
    /// The sections of a baseline report (`since` only with `since`).
    pub const BASELINE: &[Section] = &[
        Section::Verdict,
        Section::Items,
        Section::Trace,
        Section::Open,
        Section::Reviews,
        Section::Events,
        Section::Since,
    ];
    /// The sections of a change report (`base`).
    pub const CHANGE: &[Section] = &[
        Section::Verdict,
        Section::Changed,
        Section::Impact,
        Section::Findings,
        Section::Gaps,
        Section::Reviews,
        Section::Model,
        Section::Inputs,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Section::Verdict => "verdict",
            Section::Items => "items",
            Section::Trace => "trace",
            Section::Open => "open",
            Section::Events => "events",
            Section::Since => "since",
            Section::Changed => "changed",
            Section::Impact => "impact",
            Section::Findings => "findings",
            Section::Gaps => "gaps",
            Section::Reviews => "reviews",
            Section::Model => "model",
            Section::Inputs => "inputs",
        }
    }

    pub fn parse(name: &str) -> std::result::Result<Section, String> {
        (Section::BASELINE.iter().chain(Section::CHANGE))
            .find(|s| s.name() == name)
            .copied()
            .ok_or_else(|| {
                let all: BTreeSet<&str> = (Section::BASELINE.iter().chain(Section::CHANGE))
                    .map(|s| s.name())
                    .collect();
                format!(
                    "unknown section '{name}'; expected one of: {}",
                    all.into_iter().collect::<Vec<_>>().join(", ")
                )
            })
    }
}

// How the Markdown marks the words of a word diff: `<del>old</del>` and `<ins>new</ins>`,
// which code hosts render, or `~~old~~` and `**new**`, Markdown only. (Not doc comments:
// the schema MCP lists stays small.)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(inline)]
pub enum DiffMarks {
    #[default]
    Html,
    Markdown,
}

impl DiffMarks {
    pub const NAMES: &[&str] = &["html", "markdown"];
}

/// Changed words of an item's text above which its word diff is not given whole.
pub const DIFF_LIMIT: usize = 300;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportArgs {
    /// Only items in these files, directories or globs.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Add the changes since this version.
    #[serde(default)]
    pub since: Option<String>,
    /// A change from this version (as in `impact`).
    #[serde(default)]
    pub base: Option<String>,
    /// The version reported on (default: working tree).
    #[serde(default)]
    pub head: Option<String>,
    /// Judge as `check` with `strict`.
    #[serde(default)]
    pub strict: bool,
    /// The manifest, verdict and counts only.
    #[serde(default)]
    pub summary: bool,
    /// At most N rows per list.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Only these sections.
    #[serde(default, deserialize_with = "one_or_more")]
    pub sections: Vec<Section>,
    /// A baseline: a field per item, gap and item of a run (`status`).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub fields: Vec<String>,
    /// `base`: word diff marks, `html` (`<del>`) or `markdown`.
    #[serde(default)]
    pub diff_marks: DiffMarks,
    /// `base`: no word diff above this many words (300).
    #[serde(default)]
    pub diff_limit: Option<usize>,
    /// Add `events` of these files (a baseline).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub events: Vec<String>,
    /// With `events`: counts per value of these fields.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub group_by: Vec<String>,
}

/// Which report: of a baseline, or of a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Baseline,
    Change,
}

/// Rows of a list, at most `limit` of them, and how many there are.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Rows<T> {
    pub count: usize,
    /// Left out with `summary`; cut to `limit`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<T>,
}

impl<T> Rows<T> {
    fn new(mut rows: Vec<T>, size: Size) -> Rows<T> {
        let count = rows.len();
        if size.summary {
            rows.clear();
        } else if let Some(l) = size.limit {
            rows.truncate(l);
        }
        Rows { count, rows }
    }

    /// How many rows were left out (`limit`), none with `summary`.
    pub fn more(&self) -> usize {
        if self.rows.is_empty() {
            0
        } else {
            self.count - self.rows.len()
        }
    }
}

/// How many files changed outside of items a change report lists without `limit`.
const FILES_LISTED: usize = 50;

/// How big the lists may be.
#[derive(Debug, Clone, Copy)]
struct Size {
    summary: bool,
    limit: Option<usize>,
}

impl Size {
    /// How many files outside of items are named: a change can have thousands, and the rest
    /// is a number.
    fn files(self) -> usize {
        match self.summary {
            true => 0,
            false => self.limit.unwrap_or(FILES_LISTED),
        }
    }
}

/// A version compared: the revision named, its commit, its model.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct VersionInfo {
    /// As given, or `working tree`.
    pub rev: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The model file and its SHA-256 at that version; absent when it does not load.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelStamp>,
    /// Each external project's commit at that version, where it is known.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub externals: Vec<ExternalVersion>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ExternalVersion {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// The version of it that this version's model names (`version:` under `externals`), and
    /// what was read of the project is against it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<NamedVersion>,
}

/// An item, named: its key or short id (`PROJECT:KEY` for another project's), its title.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct Named {
    pub name: String,
    pub title: String,
    pub id: String,
    /// The fields asked for that it has, as written: of an item without a link that a rule
    /// requires.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CheckVerdict {
    /// As `check` (with `strict`, `check --strict`) would exit: no errors (nor warnings).
    pub ok: bool,
    pub errors: usize,
    pub warnings: usize,
    /// Gaps the project knows and accepts for now, which are neither (ADR 0065).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub known_gaps: usize,
    /// Without `strict`: how many findings it would add.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub only_strict: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct CoverageVerdict {
    /// No item misses a link that an error-level rule requires, known gaps apart.
    pub ok: bool,
    pub rules: usize,
    /// Rules every item meets, those apart with a reason to doubt it.
    pub met: usize,
    /// Items missing a required link, over all rules.
    pub gaps: usize,
    /// How many of them the project knows and accepts for now (ADR 0065).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub known_gaps: usize,
    /// Rules with no items yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub no_items: usize,
    /// Rules whose items are all excepted: neither met nor failed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub none_needed: usize,
    /// Items that need no link by an exception (ADR 0049), over all rules.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub excepted: usize,
    /// Rules nothing of which could be checked (their projects are not available).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub not_checked: usize,
    /// Why the counts may promise too much, as `coverage` says it.
    #[serde(skip_serializing_if = "Doubts::is_empty")]
    pub doubts: Doubts,
}

/// What the change did, in counts.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ChangeVerdict {
    /// False when the base version could not be checked (its model does not load):
    /// findings and gaps are then not compared.
    pub compared: bool,
    pub findings_introduced: usize,
    pub findings_closed: usize,
    /// Findings that are gone because the gap is accepted now: not closed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub findings_accepted: usize,
    /// Findings that are gone because nothing asks for a repair any longer: not closed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub findings_no_longer_asked: usize,
    pub gaps_introduced: usize,
    pub gaps_closed: usize,
    /// Missing links that the change puts on the list of known gaps: still missing.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gaps_accepted: usize,
    /// Missing links that no rule asks for any longer: not closed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gaps_no_longer_asked: usize,
    /// Missing links that an exception excuses now: not closed.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gaps_now_excepted: usize,
    pub made_suspect: usize,
    pub reviews_done: usize,
    /// How many of them after what (`after` of `reviews`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub reviews_after: BTreeMap<ReviewAfter, usize>,
    /// Links that lost the review they had at the base.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reviews_removed: usize,
    /// Links whose review the change left though it changed the item they are written in: told,
    /// never a fault.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reviews_kept: usize,
    /// What became of the items decided at the base (`done:`), a type and field each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub decided: Vec<DecidedThen>,
    /// The first of `reviews_kept`, for text output.
    #[serde(skip)]
    pub first_kept: Vec<String>,
    /// Items whose only change is a review: under the reviews done, not the changed items.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub only_reviewed: usize,
    /// Files with items or events that changed in no item: how many in the project's folder, the
    /// first three by name; absent when none did. What it means for the items is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<Outside>,
    pub model_changed: bool,
    /// What changed then, as [`ModelChanges::what`] says it.
    #[serde(skip)]
    pub model_what: &'static str,
    pub inputs_changed: bool,
    /// External projects whose version at the base is not known: each is taken as it is now
    /// at both versions, or is not available, so nothing it changed is among what was
    /// introduced.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs_unknown: Vec<String>,
}

/// One line per gate, as the gates would judge.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Verdict {
    pub check: CheckVerdict,
    pub coverage: CoverageVerdict,
    /// With a reviewed link type: links whose target changed since their review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suspect: Option<usize>,
    /// With a reviewed link type: links with no review recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unreviewed: Option<usize>,
    /// How many items are decided, as `info` counts them; left out when no field is counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub progress: Vec<Progress>,
    /// The same in short, for text output: `sw_req 12 of 41 approved`.
    #[serde(skip)]
    pub decided: Vec<String>,
    /// In a change report.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change: Option<ChangeVerdict>,
    /// With `events`: as `events` (with `strict`, `events --strict`) would exit, and each
    /// event type's counts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<EventsVerdict>,
    /// In a baseline made without `events` though the model judges events by an `outcome`: it
    /// says nothing of results.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub events_not_given: bool,
}

/// What the events say, in counts.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct EventsVerdict {
    pub ok: bool,
    /// As `all_pass` of `events`: `ok` says so only with `strict`.
    pub all_pass: bool,
    /// What the run comes to in a word, for text output.
    #[serde(skip)]
    pub overall: super::events::Overall,
    /// The files read, and the events in them, for text output.
    #[serde(skip)]
    pub files: usize,
    #[serde(skip)]
    pub events: usize,
    /// What the run leaves open, for text output: every row stands in the section `events`.
    #[serde(skip)]
    pub open: Vec<super::events::OpenRow>,
    /// The files without an event beside others that have some, in words, for text output.
    #[serde(skip)]
    pub without_events: Option<String>,
    /// How many sources were made on another commit than the one the report is of, by what is
    /// known.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub other_commit: usize,
    /// The same in words, for text output.
    #[serde(skip)]
    pub made: Option<String>,
    /// The items that pass without a test in some run, in words, for text output.
    #[serde(skip)]
    pub untested: Vec<String>,
    pub errors: usize,
    pub warnings: usize,
    pub types: Vec<EventTypeVerdict>,
}

/// One event type's counts: its targets per outcome, and per link of `through` its items
/// per status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct EventTypeVerdict {
    #[serde(rename = "type")]
    pub event_type: String,
    pub label: String,
    pub events: usize,
    pub targets: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub outcomes: BTreeMap<super::events::Verdict, usize>,
    /// The targets without an event, but for obsolete ones and those out of scope.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub without_result: usize,
    /// How many of them have no link of `through`, so that no status shows them, for text output.
    #[serde(skip)]
    pub unlinked: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub through: BTreeMap<String, BTreeMap<super::events::Status, usize>>,
    /// Per link of `through`: how many of the items that pass do so over a link with no review
    /// recorded.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pass_unreviewed: BTreeMap<String, usize>,
    /// Per link: how many of the others that pass do so over a link younger than the run.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pass_younger: BTreeMap<String, usize>,
    /// How many of the targets that pass are outdated.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pass_outdated: usize,
}

/// An item of the inventory.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct InventoryItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Its key, else its short id, for text output (JSON has `key` and `id`).
    #[serde(skip)]
    pub name: String,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    /// The field columns asked for, as written (several values joined by `, `).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub obsolete: bool,
    pub file: String,
    pub line: usize,
    /// The item's hash (type, fields, links, text; not its place), 16 hex digits: what
    /// `impact` and `expected` compare.
    pub hash: String,
}

/// A row of a trace matrix: an item and the items at the other end of its links.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TraceRow {
    pub item: Named,
    pub linked: Vec<String>,
}

/// The trace of one coverage rule, both ways.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct RuleTrace {
    pub rule: String,
    pub sentence: String,
    #[serde(skip_serializing_if = "is_error")]
    pub severity: Severity,
    pub covered: usize,
    pub total: usize,
    /// Items without the link the rule requires.
    pub gaps: Rows<Named>,
    /// Those of `gaps` that the project knows and accepts for now, by reason (ADR 0065).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub known_gaps: Vec<KnownItems>,
    /// Projects not available in which the link of the `gaps` here may be written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub may_be_in: Vec<String>,
    /// The covered items that only tests cover which are gone or switched off.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub test_gone: Rows<Named>,
    /// The items the rule is about and does not count, since an earlier item has their id.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub copies: Rows<Named>,
    /// The projects by which the rule counts whose copy is not the version the model names.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub other_version: Vec<OtherVersion>,
    /// Items whose link goes into a project that is not available.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub unchecked: Rows<Named>,
    /// The items that do not need the link, by the rule's exceptions (ADR 0049); not in
    /// `total`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_needed: Vec<NotNeededItems>,
    /// Each covered item with the items whose links cover it.
    pub subjects: Rows<TraceRow>,
    /// Each item at the other end with the items it covers.
    pub others: Rows<TraceRow>,
}

/// The missing links of a rule that are accepted for one reason.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct KnownItems {
    pub reason: String,
    pub items: Rows<Named>,
}

/// An exception of a coverage rule with the items it excuses.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct NotNeededItems {
    /// The query of the items.
    pub items: String,
    pub reason: String,
    pub excepted: Rows<Named>,
    /// Those that have the link all the same.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub linked: Rows<Named>,
}

impl<T> Rows<T> {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

/// A link that waits for review.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct OpenLink {
    /// The item the link is written in.
    pub item: String,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
    /// `suspect` or `unreviewed`.
    pub state: String,
    pub reason: String,
}

/// A link whose review stands: its target is as it was reviewed.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Reviewed {
    pub item: String,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
    /// The commit that recorded the review: not who judged, or when.
    pub reviewed_in: ReviewedIn,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Open {
    /// Every finding of `check`.
    pub findings: Rows<Diagnostic>,
    /// Suspect and unreviewed links, with a reviewed link type.
    pub links: Rows<OpenLink>,
    /// The gaps the project knows and accepts for now, by what is missing and why (ADR 0065):
    /// links and required fields. They are none of the findings.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub known_gaps: Vec<OpenGaps>,
}

/// The known gaps of one entry of the list.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct OpenGaps {
    /// `incoming verifies from test`, `field acceptance`.
    pub missing: String,
    pub reason: String,
    pub items: Rows<Named>,
}

impl SinceItem {
    /// What changed in it, in words: each field, a short value with the old and the new one, then
    /// the other parts.
    pub fn words(&self) -> String {
        let modified = !matches!(self.change, Change::Added | Change::Removed);
        if self.item.item_type == crate::model::DOC_TYPE {
            return self.document.words(modified);
        }
        let fields = self.document.fields.iter();
        let fields = fields.map(|f| super::history::document::field_words(f, modified));
        let parts = self.parts.iter().filter(|p| *p != "fields").cloned();
        fields.chain(parts).collect::<Vec<_>>().join(", ")
    }
}

/// How an item changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    Added,
    Modified,
    /// Marked obsolete.
    Retired,
    Removed,
}

/// An item affected downstream of a change.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Affected {
    pub item: Named,
    pub distance: usize,
    pub link: String,
    pub via: String,
    /// `suspect` or `unreviewed` when that link waits for a review at the head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<String>,
    /// True when that link leads to an item that changed and was reviewed since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reviewed: bool,
}

/// An item's text, changed.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TextChange {
    /// Words taken out and put in.
    pub removed: usize,
    pub added: usize,
    /// The word diff, as runs of kept, removed and added words; left out above
    /// `diff_limit` changed words, with `command` instead.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Words>,
    /// The command that shows the whole diff, when `words` is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<crate::shell::Word>,
    /// The two texts, of one shown that may hold a code block: its lines are compared, which
    /// `words` does not keep.
    #[serde(skip)]
    pub texts: Option<(String, String)>,
}

/// A run of words: kept (`equal`), taken out (`delete`) or put in (`insert`), with the
/// whitespace after them.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Words {
    pub op: crate::diff::Op,
    pub text: String,
    /// As [`crate::diff::Words::within`].
    #[serde(skip)]
    pub within: bool,
}

/// An item that changed, or a document whose own fields did (type `tyr-doc`), with what
/// changed in it.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ChangedItem {
    pub change: Change,
    /// Whether it was made obsolete (`change` is `retired`), or put in force again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub became: Option<Became>,
    pub item: ItemSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Moved>,
    /// Only the way it is written changed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub formatting_only: bool,
    /// Added: made from the document's text; removed: turned back into text (as `diff`
    /// gives it; `text` is then compared with that prose).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prose: Option<super::from_text::Prose>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldDiff>,
    /// Of a document: the derived fields of its items that read a field that changed (as
    /// `diff` gives it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived: Option<super::history::Derived>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LinkDiff>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextChange>,
}

/// What a version changed in the model.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ModelChanges {
    pub changed: bool,
    /// What text output calls it: the list of known gaps alone is not the model.
    #[serde(skip)]
    pub what: &'static str,
    /// The files it says the changes of.
    #[serde(skip)]
    files: Vec<String>,
    /// What changed, one line each, as `diff` gives it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<String>,
    /// Rules made weaker, in words, and the gaps that the list of known ones accepts since:
    /// for the tool owner to read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub weakened: Vec<String>,
    /// Exceptions of link rules changed both ways, in words, with how many more and fewer
    /// items they excuse, and `out_of_scope` rules likewise: for the tool owner too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exceptions_changed: Vec<String>,
    /// What the readers of older versions said: a project the model takes definitions
    /// from, read as it is now (ADR 0048).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Changes since the last baseline.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Since {
    /// Those now obsolete first, then removed, in force again, added and modified ones.
    pub changed: Rows<SinceItem>,
    /// How many of `changed` were made obsolete, and how many put in force again.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub now_obsolete: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub in_force: usize,
    /// Items at a test function (`test_function: true` of their type) whose code below changed
    /// and that did not change themselves: said, never a problem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_code_changed: Option<Rows<Named>>,
    /// How many of `changed` have a review as their only change.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub only_reviewed: usize,
    /// Files with items or events that changed in no item; absent when none did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<Outside>,
    pub affected: Rows<Affected>,
    /// How many more items downstream changed themselves: they are in `changed`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub also_changed: usize,
    /// Upstream items with a link of their own to a changed item of another project;
    /// left out when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Rows<Affected>>,
    pub model: ModelChanges,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct SinceItem {
    pub change: Change,
    /// Whether it was made obsolete (`change` is `retired`), or put in force again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub became: Option<Became>,
    pub item: ItemSummary,
    /// What changed in it: `fields`, `links`, `text`, `file`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
    /// `fields`: those that changed in an item both versions have, but for `obsolete`, with the
    /// old and the new value where these are short. Of a document, whose own fields changed: as
    /// `impact` gives it.
    #[serde(flatten)]
    pub document: super::history::DocumentChange,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Impact {
    /// Items downstream of the changed ones, nearest first, those of the projects the
    /// model lists included (`PROJECT:KEY`).
    pub affected: Rows<Affected>,
    /// How many more items downstream changed themselves: they are among the changed items.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub also_changed: usize,
    /// Upstream items with a link of their own to a changed item of another project;
    /// left out when there is none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream: Option<Rows<Affected>>,
    /// Links suspect at the head and not at the base.
    pub made_suspect: Rows<OpenLink>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Findings {
    /// Findings of the head that the base did not have.
    pub introduced: Rows<Diagnostic>,
    /// Findings of the base that the head does not have.
    pub closed: Rows<Diagnostic>,
    /// Findings of the base that the head does not have because it accepts the gap now
    /// (ADR 0065): the link or field is still missing.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub accepted: Rows<Diagnostic>,
    /// Findings of the base that the head does not have though nothing was repaired: the
    /// model asks no longer, or the item is obsolete or removed. Not among `closed`.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub no_longer_asked: Rows<FindingNotAsked>,
    /// Findings both have.
    pub unchanged: usize,
}

/// A finding that is gone without a repair, and why.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct FindingNotAsked {
    #[serde(flatten)]
    pub finding: Diagnostic,
    /// `it is now obsolete`, `the rule is gone`.
    pub reason: String,
}

/// An item whose gap is gone without the link, and why.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct NotAsked {
    #[serde(flatten)]
    pub item: Named,
    /// `it is now obsolete`, `the rule is gone`.
    pub reason: String,
}

/// A rule's coverage before and after.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct GapChange {
    pub rule: String,
    pub sentence: String,
    /// Covered and total at the base; absent for a rule the base does not have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<[usize; 2]>,
    /// Covered and total at the head; absent for a rule the head does not have.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<[usize; 2]>,
    /// Items uncovered at the head and not at the base.
    pub introduced: Rows<Named>,
    /// With `introduced`: projects not available at the head in which the link of its items
    /// here may be written, so that no change here need have taken it away (ADR 0048).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub may_be_in: Vec<String>,
    /// Items uncovered at the base that have the link at the head.
    pub closed: Rows<Named>,
    /// Items uncovered at the base that need the link no longer: the rule is gone or asks for
    /// less, or the item is obsolete, removed or of another type. Not among `closed`.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub no_longer_asked: Rows<NotAsked>,
    /// Items that needed the link at the base, covered or not, and are excepted at the head
    /// (ADR 0049); not among `closed`.
    #[serde(skip_serializing_if = "Rows::is_empty")]
    pub now_excepted: Rows<Named>,
    /// Items without the link that are known gaps at the head and were not at the base, by
    /// reason (ADR 0065): uncovered all the same.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub now_known: Vec<KnownItems>,
    /// How many known gaps the rule had at the base and has at the head, where it had or has
    /// any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub known_gaps: Option<[usize; 2]>,
}

/// An external project whose version the change moved.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Input {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// Its items added, changed, retired or removed.
    pub changed: Rows<InputItem>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct InputItem {
    pub change: Change,
    /// Whether it was made obsolete (`change` is `retired`), or put in force again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub became: Option<Became>,
    pub item: Named,
    /// What here must answer it: a link it now needs, links made suspect.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answer: Vec<String>,
}

#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct ReportResult {
    pub mode: Mode,
    /// The project it is of: the model's `name`, else its `id`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Which tyr, model and commit made the report (the stamp of `--stamp`).
    pub manifest: Stamp,
    /// The options it was made with that change what it says, as on the command line: all but
    /// the `paths` (`scope`) and a baseline's `head`, whose commit the manifest names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// The version compared with: `base`, or `since`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<VersionInfo>,
    /// In a change report: the changed version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<VersionInfo>,
    /// The paths the report was limited to, project-relative.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scope: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verdict: Option<Verdict>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub items: Option<Rows<InventoryItem>>,
    /// With `items`, for text output: how many are decided, a line per field counted
    /// (`progress` of the verdict).
    #[serde(skip)]
    pub decided: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<Vec<RuleTrace>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open: Option<Open>,
    /// With `events`: what they say, a section per event type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub events: Option<super::events::EventsResult>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<Since>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed: Option<Rows<ChangedItem>>,
    /// With `changed`: the items decided at the base that are not the same, or not so decided,
    /// now; those still decided first, for another content than was agreed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_changed: Option<Rows<DecidedChanged>>,
    /// Items at a test function (`test_function: true` of their type) whose code below changed
    /// and that did not change themselves: said, never a problem.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_code_changed: Option<Rows<Named>>,
    /// With `changed`: the verdict's `outside` with more files by name: 50, or `limit`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside: Option<Outside>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impact: Option<Impact>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub findings: Option<Findings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gaps: Option<Vec<GapChange>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviews: Option<Rows<ReviewDone>>,
    /// With `reviews`: the links whose review stands from before the base, of an item that
    /// changed since in what counts in a review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviews_kept: Option<Rows<ReviewKept>>,
    /// Of a baseline, with a reviewed link type: every link whose review stands, each with the
    /// commit that recorded it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<Rows<Reviewed>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<ModelChanges>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inputs: Option<Vec<Input>>,
    /// With `changed`, for text output: the verdict's `only_reviewed`.
    #[serde(skip)]
    pub only_reviewed: usize,
    /// With `inputs`, for text output: the verdict's `inputs_unknown`, each with whether
    /// the project is available.
    #[serde(skip)]
    pub inputs_unknown: Vec<(String, bool)>,
    /// What could not be read as asked, and how the report took it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// For the page: the names that two items have, here or in the version compared with.
    #[serde(skip)]
    pub shared_names: BTreeSet<String>,
    /// The fields asked for, for the text output's columns.
    #[serde(skip)]
    pub columns: Vec<String>,
    /// How the text output marks word diffs.
    #[serde(skip)]
    pub marks: DiffMarks,
    /// With `summary`.
    #[serde(skip)]
    pub summary: bool,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn is_error(s: &Severity) -> bool {
    *s == Severity::Error
}

pub fn report(ws: &Workspace, args: &ReportArgs) -> Result<ReportResult> {
    if args.since.is_some() && args.base.is_some() {
        bail!(
            InvalidInput,
            "give --since for a baseline or --base for a change, not both"
        );
    }
    if args.limit == Some(0) {
        bail!(
            InvalidInput,
            "--limit takes 1 or more rows; for the counts only, give --summary"
        );
    }
    let mode = match args.base {
        Some(_) => Mode::Change,
        None => Mode::Baseline,
    };
    let (own, other) = match mode {
        Mode::Baseline => (Section::BASELINE, "a change report (--base)"),
        Mode::Change => (Section::CHANGE, "a baseline report (no --base)"),
    };
    for s in &args.sections {
        if !own.contains(s) {
            bail!(InvalidInput, "the section '{}' is of {other}", s.name());
        }
    }
    if !args.events.is_empty() && mode == Mode::Change {
        bail!(
            InvalidInput,
            "--events adds a run's results to a baseline report: to see them beside what changed, \
             give --since REV instead of --base REV"
        );
    }
    // What would change nothing is not taken, nor put on record as an option of the report.
    if mode == Mode::Change && !args.fields.is_empty() {
        bail!(
            InvalidInput,
            "--field adds columns to the lists of a baseline report; a change report gives each \
             field that changed: leave it out, or give --since REV instead of --base REV"
        );
    }
    if mode == Mode::Baseline
        && (args.diff_limit.is_some() || args.diff_marks != DiffMarks::default())
    {
        bail!(
            InvalidInput,
            "--diff-limit and --diff-marks are for the word diffs of a change report: give \
             --base REV, or leave them out"
        );
    }
    if args.sections.contains(&Section::Events) && args.events.is_empty() {
        bail!(
            InvalidInput,
            "the section 'events' needs --events: the files of the run"
        );
    }
    if !args.group_by.is_empty() {
        if args.events.is_empty() {
            bail!(
                InvalidInput,
                "group_by counts the results of a run: give its files with --events"
            );
        }
        if !args.sections.is_empty() && !args.sections.contains(&Section::Events) {
            bail!(
                InvalidInput,
                "group_by adds a table to the section 'events': ask for that section too"
            );
        }
    }
    if args.sections.contains(&Section::Since) && args.since.is_none() {
        bail!(
            InvalidInput,
            "the section 'since' needs --since: the version of the last baseline"
        );
    }
    // A baseline of another version than the working tree: that version's workspace.
    let at = match (&args.head, mode) {
        (Some(rev), Mode::Baseline) => Some(AtVersion::read(ws, rev)?),
        _ => None,
    };
    let head = match (&args.head, mode) {
        (Some(rev), Mode::Change) => Some(change::Head::read(ws, rev)?),
        _ => None,
    };
    let now = ws;
    let ws = (at.as_ref().map(|a| &a.ws))
        .or(head.as_ref().map(|h| &h.ws))
        .unwrap_or(ws);
    let unknown_fields = columns::check(ws, args)?;
    refuse_left_out(ws, &args.paths, &args.events, "report")?;
    let scope = Scope::resolve(ws, &args.paths)?;
    let size = Size {
        summary: args.summary,
        limit: args.limit,
    };
    let mut r = ReportResult {
        mode,
        project: project_name(ws),
        manifest: match (&at, &head) {
            (Some(a), _) => a.stamp(&BTreeSet::new())?,
            (_, Some(h)) => h.stamp()?,
            _ => super::stamp::stamp(ws)?,
        },
        options: options::given(ws, args),
        base: None,
        head: None,
        scope: scope.labels().to_vec(),
        verdict: None,
        items: None,
        decided: Vec::new(),
        trace: None,
        open: None,
        events: None,
        since: None,
        changed: None,
        test_code_changed: None,
        outside: None,
        impact: None,
        findings: None,
        gaps: None,
        reviews: None,
        reviews_kept: None,
        decided_changed: None,
        reviewed: None,
        model: None,
        inputs: None,
        only_reviewed: 0,
        inputs_unknown: Vec::new(),
        notes: (at.as_ref()).map_or(Vec::new(), |a| a.notes(&BTreeSet::new())),
        shared_names: BTreeSet::new(),
        columns: args.fields.clone(),
        marks: args.diff_marks,
        summary: args.summary,
    };
    r.notes.extend(unknown_fields);
    // Asked before each section: a long report ends there when nobody waits for it.
    let wants = |s: Section| {
        crate::stop::here();
        args.sections.is_empty() || args.sections.contains(&s)
    };
    match mode {
        Mode::Baseline => baseline((ws, at.as_ref()), args, &scope, size, &wants, &mut r)?,
        Mode::Change => change(now, head, args, &scope, size, &wants, &mut r)?,
    }
    Ok(r)
}

/// The project a report is of: the model's `name`, else its `id`.
fn project_name(ws: &Workspace) -> Option<String> {
    let model = &ws.project().model;
    ([&model.name, &model.id].into_iter().flatten())
        .find(|name| !name.trim().is_empty())
        .cloned()
}

/// The names that two items have: of the `projects`, one in its versions, and of what `diff`
/// says that an item was named before, or is named at the end of a link: up to
/// the working tree that name is today's, which another item can have at the base.
fn shared_names(projects: &[&Project], diff: &[ItemDiff]) -> BTreeSet<String> {
    let mut ids: HashMap<String, &str> = HashMap::new();
    let mut shared = BTreeSet::new();
    let now = (projects.iter()).flat_map(|p| {
        (p.items.iter()).map(move |i| (crate::graph::key_or_short(p, i), i.id.as_str()))
    });
    let linked = (diff.iter().flat_map(|d| &d.links)).filter_map(|l| l.item.as_ref());
    let told = diff.iter().map(|d| &d.item).chain(linked);
    for (name, id) in now.chain(told.map(|i| (i.full_name(), i.id.as_str()))) {
        if *ids.entry(name.clone()).or_insert(id) != id {
            shared.insert(name);
        }
    }
    // The older value of a key, of an item of this project.
    let is_key = |d: &ItemDiff, field: &str| {
        let of = (projects.iter()).filter_map(|p| p.model.item_type(&d.item.item_type));
        of.flat_map(|t| t.field(field))
            .any(|f| f.unique || f.name == "key")
    };
    for d in diff.iter().filter(|d| d.item.project.is_none()) {
        let keys = d.fields.iter().filter(|f| is_key(d, &f.name));
        for old in keys.filter_map(|f| f.old.as_ref()) {
            if ids.get(old).is_some_and(|id| *id != d.item.id) {
                shared.insert(old.clone());
            }
        }
    }
    shared
}

/// Refuse a result file among the `paths` that `tyr COMMAND` is limited to beside the files
/// of `events`: a shell put it there, from a pattern that was not quoted.
pub fn refuse_left_out(
    ws: &Workspace,
    paths: &[String],
    events: &[String],
    command: &str,
) -> Result<()> {
    if !events.is_empty()
        && let Some(left) = left_out_result(ws, paths)
    {
        bail!(InvalidInput, "{}", take_as_events(events, left, command));
    }
    Ok(())
}

/// Of the paths a report with `events` is limited to, a file that holds no item: one that a
/// shell made of an unquoted pattern after `--events`, which would be left out of the
/// results and, as the only place reported on, leave out every item too. A directory or a
/// pattern is a scope, whatever is there; so is a file of a type tyr reads items in, such as
/// an overview, that holds no event, beside a path with items.
fn left_out_result<'a>(ws: &Workspace, paths: &'a [String]) -> Option<&'a str> {
    let bases = ws.bases();
    let paths: Vec<&str> = (paths.iter().map(|p| p.trim()))
        .filter(|p| !p.is_empty())
        .collect();
    // Outside the project no file holds an item of it.
    let holds_items = |p: &str| {
        Scope::resolve(ws, &[p.to_string()])
            .is_ok_and(|s| ws.project().items.iter().any(|it| s.contains(&it.file)))
    };
    let model = &ws.project().model;
    let a_document = |f: &std::path::Path| {
        (model.file_type_for(f))
            .is_some_and(|t| model.scanned_file_types().iter().any(|s| s.name == t.name))
            && crate::store::read(f)
                .is_ok_and(|b| !b.windows(b"<tyr-event".len()).any(|w| w == b"<tyr-event"))
    };
    let some_items = paths.iter().any(|p| holds_items(p));
    paths.into_iter().find(|p| {
        (bases.iter().map(|b| b.join(p)))
            .find(|f| crate::store::exists(f))
            .is_some_and(|f| crate::store::is_file(&f) && !(some_items && a_document(&f)))
            && !holds_items(p)
    })
}

/// The refusal of `left`, a file without items given beside the files of `events`, with the
/// commands that read them all.
fn take_as_events(events: &[String], left: &str, name: &str) -> String {
    let command = |files: &[&str]| -> Word {
        let all: Vec<Word> = (files.iter())
            .map(|f| super::option_word("--events", f))
            .collect();
        crate::words!("tyr {name} {}", Word::all(&all))
    };
    let mut files: Vec<&str> = events.iter().map(String::as_str).collect();
    // The shell put its files after the last `--events`.
    let first = files.last().copied().unwrap_or_default();
    // The pattern a shell may have made both of: one directory, one extension.
    let parts = |p: &str| {
        let (dir, name) = p.split_at(p.rfind(['/', '\\']).map_or(0, |i| i + 1));
        let ext = name.rfind('.').map(|i| name[i..].to_string())?;
        Some((dir.to_string(), ext))
    };
    let pattern = match (parts(first), parts(left)) {
        (Some(a), Some(b)) if a == b => {
            let all = format!("{}*{}", a.0, a.1);
            let before = &files[..files.len() - 1];
            crate::hint!(
                "give the pattern in quotes (`{}`), or ",
                command(&[before, &[all.as_str()]].concat())
            )
        }
        _ => String::new(),
    };
    files.push(left);
    crate::hint!(
        "{left} holds no item to {}. To read it as events too, {pattern}give each file \
         by itself (`{}`)",
        match name {
            "report" => "report on",
            "info" => "count",
            _ => "show",
        },
        command(&files)
    )
}

/// What a version's check, coverage and links to review are.
struct State {
    findings: Vec<Diagnostic>,
    check: CheckVerdict,
    rules: Vec<RuleCoverage>,
    doubts: Doubts,
    /// Suspect and unreviewed links, when the model reviews a link type.
    links: Option<Vec<(LinkId, OpenLink)>>,
    progress: Vec<Progress>,
    decided: Vec<String>,
}

fn state(ws: &Workspace, args: &ReportArgs) -> Result<State> {
    let mut w = ws.clone();
    let checked = super::check::run(
        &mut w,
        &CheckArgs {
            strict: args.strict,
            paths: args.paths.clone(),
            ..Default::default()
        },
    )?;
    let scope = Scope::resolve(ws, &args.paths)?;
    let rules = super::coverage::rules(ws, &scope, &[], &[], true);
    let progress = super::how_far::progress(ws.project(), &scope);
    let links = if ws.project().model.reviewed_types().is_empty() {
        None
    } else {
        let listed = super::review::run(
            &mut w,
            &ReviewArgs {
                list: true,
                reviewed_version: false,
                ..Default::default()
            },
        )?;
        let mut links: Vec<(LinkId, OpenLink)> = (listed.links.iter())
            .filter(|l| scope.contains(&l.item.file))
            .map(|l| {
                let target = match &l.target.project {
                    Some(p) => format!("{p}:{}", l.target.name()),
                    None => l.target.name(),
                };
                let reason = match l.state.as_str() {
                    "suspect" => "its target changed since the review",
                    _ => "no review recorded",
                };
                let id = (
                    l.item.id.clone(),
                    l.link_type.clone(),
                    format!(
                        "{}:{}",
                        l.target.project.as_deref().unwrap_or(""),
                        l.target.id
                    ),
                );
                (
                    id,
                    OpenLink {
                        item: l.item.name(),
                        link_type: l.link_type.clone(),
                        target,
                        state: l.state.clone(),
                        reason: reason.to_string(),
                    },
                )
            })
            .collect();
        links.sort_by(|a, b| a.1.cmp(&b.1));
        Some(links)
    };
    Ok(State {
        check: CheckVerdict {
            ok: checked.ok,
            errors: checked.errors,
            warnings: checked.warnings,
            known_gaps: checked.known_gaps.iter().map(|g| g.count).sum(),
            only_strict: checked.only_strict,
            strict: args.strict,
        },
        findings: checked.diagnostics.unwrap_or_default(),
        doubts: Doubts::of(ws, &rules),
        rules,
        links,
        decided: decided_short(&ws.project().model, &progress),
        progress,
    })
}

fn coverage_verdict(rules: &[RuleCoverage], doubts: &Doubts) -> CoverageVerdict {
    CoverageVerdict {
        ok: !rules
            .iter()
            .any(|r| r.severity == Severity::Error && r.known() < r.missing()),
        rules: rules.len(),
        met: rules
            .iter()
            .filter(|r| r.total > 0 && r.covered == r.total && r.doubt_lines().is_empty())
            .count(),
        gaps: rules.iter().map(|r| r.total - r.covered).sum(),
        known_gaps: rules.iter().map(RuleCoverage::known).sum(),
        no_items: rules.iter().filter(|r| r.no_items()).count(),
        none_needed: rules.iter().filter(|r| r.none_needed()).count(),
        excepted: rules.iter().map(RuleCoverage::excepted).sum(),
        not_checked: rules.iter().filter(|r| r.not_checked()).count(),
        doubts: doubts.clone(),
    }
}

fn verdict(s: &State) -> Verdict {
    let count = |state: &str| {
        (s.links.as_ref()).map(|l| l.iter().filter(|(_, l)| l.state == state).count())
    };
    Verdict {
        check: s.check.clone(),
        coverage: coverage_verdict(&s.rules, &s.doubts),
        suspect: count("suspect"),
        unreviewed: count("unreviewed"),
        progress: s.progress.clone(),
        decided: s.decided.clone(),
        change: None,
        events: None,
        events_not_given: false,
    }
}

/// The counts of each event type of a run: the only place that makes them, for the report's
/// verdict and for `tyr info` (`how_far.rs`).
pub(crate) fn event_type_verdicts(e: &super::events::EventsResult) -> Vec<EventTypeVerdict> {
    (e.types.iter())
        .map(|t| EventTypeVerdict {
            event_type: t.event_type.clone(),
            label: t.label.clone(),
            events: t.events,
            targets: t.targets.len(),
            outcomes: t.counts.clone(),
            without_result: t.without_result.as_ref().map_or(0, |w| w.count),
            unlinked: t.without_result.as_ref().map_or(0, |w| w.unlinked.len()),
            through: (t.through.iter())
                .map(|x| (x.link.clone(), x.counts.clone()))
                .collect(),
            pass_unreviewed: (t.through.iter())
                .filter(|x| x.pass_unreviewed > 0)
                .map(|x| (x.link.clone(), x.pass_unreviewed))
                .collect(),
            pass_younger: (t.through.iter())
                .filter(|x| x.pass_younger > 0)
                .map(|x| (x.link.clone(), x.pass_younger))
                .collect(),
            pass_outdated: t.pass_outdated,
        })
        .collect()
}

/// The counts of what the events say.
fn events_verdict(ws: &Workspace, e: &super::events::EventsResult) -> EventsVerdict {
    EventsVerdict {
        open: super::events::open(ws, e),
        without_events: e.without_events(),
        other_commit: e.made.elsewhere,
        made: super::events::words::made_for_report(&e.made),
        untested: (e.types.iter())
            .flat_map(super::events::words::untested_lines)
            .collect(),
        ok: e.ok,
        all_pass: e.all_pass,
        overall: e.overall(),
        files: e.files.len(),
        events: e.event_count(),
        errors: e.errors,
        warnings: e.warnings,
        types: event_type_verdicts(e),
    }
}

/// An item of the workspace's world, named.
fn named(ws: &Workspace, r: ItemRef) -> Named {
    let s = ws.summary_ref(r);
    let name = match &s.project {
        Some(p) => format!("{p}:{}", s.name()),
        None => s.name(),
    };
    Named {
        name,
        title: s.title,
        id: s.id,
        fields: BTreeMap::new(),
    }
}

fn named_summary(s: &ItemSummary) -> Named {
    Named {
        name: match &s.project {
            Some(p) => format!("{p}:{}", s.name()),
            None => s.name(),
        },
        title: s.title.clone(),
        id: s.id.clone(),
        fields: BTreeMap::new(),
    }
}

/// Say of each target of `e` where the review of its link to the item stands, and of a current
/// one which commit recorded it: what an audit asks.
fn reviews_recorded(
    ws: &Workspace,
    at: Option<&AtVersion>,
    e: &mut super::events::EventsResult,
) -> Result<()> {
    let mut current = Vec::new();
    let mut marks = Vec::new();
    let targets = (e.types.iter_mut())
        .flat_map(|t| &mut t.through)
        .flat_map(|x| &mut x.items)
        .flat_map(|i| &mut i.targets);
    for l in targets {
        let Some((mark, review)) = l.link else {
            continue;
        };
        l.review = Some(review.word().unwrap_or("reviewed").to_string());
        if review == LinkReview::Current {
            marks.push(mark);
            current.push(l);
        }
    }
    for (l, found) in current.into_iter().zip(recorded(ws, at, &marks)?) {
        l.reviewed_in = Some(found);
    }
    Ok(())
}

/// Every link of the items in `scope` whose review stands, by item; the commits only of those
/// shown, all from one reading of the history.
fn reviewed(
    ws: &Workspace,
    at: Option<&AtVersion>,
    scope: &Scope,
    size: Size,
) -> Result<Rows<Reviewed>> {
    let items = &ws.project().items;
    let these = (0..items.len()).filter(|&i| scope.contains(&items[i].file));
    let mut links: Vec<_> = (super::review::current_marks(ws, these, None, None).into_iter())
        .map(|m| {
            let ty = ws.item_ref(m.item).links[m.link].link_type.clone();
            let name = |i| ws.summary_ref(i).full_name();
            ((name(m.item), ty, name(m.target)), m)
        })
        .collect();
    links.sort_by(|(a, _), (b, _)| a.cmp(b));
    let Rows { count, rows } = Rows::new(links, size);
    let marks: Vec<_> = rows.iter().map(|(_, m)| *m).collect();
    let rows = (rows.into_iter().zip(recorded(ws, at, &marks)?))
        .map(|(((item, link_type, target), _), reviewed_in)| Reviewed {
            item,
            link_type,
            target,
            reviewed_in,
        })
        .collect();
    Ok(Rows { count, rows })
}

/// The baseline of `ws`, or of the version `at`, whose workspace `ws` is.
fn baseline(
    (ws, at): (&Workspace, Option<&AtVersion>),
    args: &ReportArgs,
    scope: &Scope,
    size: Size,
    wants: &dyn Fn(Section) -> bool,
    r: &mut ReportResult,
) -> Result<()> {
    r.shared_names = shared_names(&[ws.project()], &[]);
    let s = state(ws, args)?;
    let columns = Columns {
        ws,
        fields: &args.fields,
    };
    let events = (!args.events.is_empty())
        .then(|| {
            super::events::judge_for_report(
                ws,
                at,
                &super::events::EventsArgs {
                    paths: args.events.clone(),
                    types: Vec::new(),
                    strict: args.strict,
                    summary: false,
                    // A report is of the whole run (ADR 0050).
                    query: None,
                    group_by: args.group_by.clone(),
                    // The manifest names the version, as that of a checkout of it does.
                    head: None,
                },
            )
        })
        .transpose()?;
    if let Some(e) = &events {
        // A project may be judged by that the model does not list, as what a listed one links to.
        let judged = super::events::judged_by(&ws.snapshot().world(), &e.types);
        if (judged.iter()).any(|id| r.manifest.externals.iter().all(|x| x.id != *id)) {
            match at {
                Some(a) => {
                    r.manifest = a.stamp(&judged)?;
                    r.notes = a.notes(&judged);
                }
                None => r.manifest = super::stamp::stamp_with(ws, &judged)?,
            }
        }
        r.manifest.event_files = (e.files.iter())
            .map(|f| super::stamp::FileStamp {
                file: f.file.clone(),
                sha256: f.sha256.clone(),
            })
            .collect();
    }
    if wants(Section::Verdict) {
        let mut v = verdict(&s);
        v.events = events.as_ref().map(|e| events_verdict(ws, e));
        let judges = || (ws.project().model.events.iter()).any(|e| e.outcome.is_some());
        v.events_not_given = args.events.is_empty() && judges();
        r.verdict = Some(v);
    }
    if wants(Section::Events) {
        r.events = match size.summary {
            false => events
                .map(|mut e| {
                    columns.of_run(&mut e);
                    reviews_recorded(ws, at, &mut e).map(|()| e)
                })
                .transpose()?,
            // The table is counts: kept, without the lists.
            true => (events.filter(|_| !args.group_by.is_empty())).map(|mut e| {
                e.only_counts();
                e
            }),
        };
    }
    if wants(Section::Items) {
        r.items = Some(Rows::new(inventory(ws, args, scope), size));
        r.decided = super::how_far::decided(&ws.project().model, &s.progress)
            .iter()
            .map(super::how_far::Row::text)
            .collect();
    }
    if wants(Section::Trace) {
        r.trace = Some(trace(columns, scope, size));
    }
    if wants(Section::Open) {
        r.open = Some(Open {
            findings: Rows::new(s.findings.clone(), size),
            links: Rows::new(
                s.links.iter().flatten().map(|(_, l)| l.clone()).collect(),
                size,
            ),
            known_gaps: (super::known_gaps::by_entry(ws, scope).into_iter())
                .map(|g| {
                    let mut items: Vec<Named> = g.items.iter().map(|s| columns.named(s)).collect();
                    items.sort();
                    OpenGaps {
                        missing: g.missing,
                        reason: g.reason,
                        items: Rows::new(items, size),
                    }
                })
                .collect(),
        });
    }
    if wants(Section::Reviews) && !ws.project().model.reviewed_types().is_empty() {
        r.reviewed = Some(reviewed(ws, at, scope, size)?);
    }
    if let Some(since) = &args.since
        && wants(Section::Since)
    {
        // Both versions are read from the project as it is now.
        let now = at.map_or(ws, |a| a.now());
        let head = at.map(|a| a.commit().to_string());
        let vcs = now.vcs()?;
        let commit = vcs.show(since)?.commit.id;
        let model = &now.project().model;
        let base_model = model_at(&*vcs, model, since)?;
        let model_changes = model_changes(ws, &*vcs, model, since, head.as_deref(), &base_model)?;
        let given = Given {
            before: None,
            now: at.map(|_| &**ws.snapshot()),
        };
        let d = super::diff::diff_given(
            now,
            &DiffArgs {
                base: Some(since.clone()),
                head: head.clone(),
                paths: args.paths.clone(),
                context: Some(0),
                test_code: test_types(ws),
                outside: Some((NAMED, model_changes.files.clone())),
                ..Default::default()
            },
            ws,
            given,
        )?;
        let impact = super::history::impact_given(
            now,
            &ImpactArgs {
                base: Some(since.clone()),
                head: head.clone(),
                paths: args.paths.clone(),
            },
            ws,
        )?;
        r.shared_names = shared_names(&[ws.project()], &d.items);
        let only_reviewed = d.items.iter().filter(|i| only_reviewed(i)).count();
        let documents = (impact.changed.iter()).filter(|c| c.is_document());
        let documents: Vec<_> = documents.collect();
        let mut changed: Vec<SinceItem> = (d.items.iter())
            .filter_map(|i| {
                let change = change_of(i)?;
                let parts = super::diff::parts(i);
                let same = |c: &&super::history::ChangedItem| {
                    let of = |i: &ItemSummary| (i.id.clone(), i.file.clone(), i.project.clone());
                    of(&c.item) == of(&i.item)
                };
                (change != Change::Modified || !parts.is_empty() || i.formatting_only).then(|| {
                    SinceItem {
                        change,
                        became: i.became,
                        item: i.item.clone(),
                        parts,
                        document: match (documents.iter().copied().find(same), i.change) {
                            (Some(c), _) => c.document.clone(),
                            (None, ItemChange::Modified) => super::history::DocumentChange {
                                fields: super::became::changes(i),
                                ..Default::default()
                            },
                            _ => Default::default(),
                        },
                    }
                })
            })
            .collect();
        changed.sort_by_key(|c| order(c.change, c.became));
        let became = |b| changed.iter().filter(|c| c.became == Some(b)).count();
        let (now_obsolete, in_force) = (became(Became::NowObsolete), became(Became::InForce));
        r.notes.extend(d.notes.iter().cloned());
        r.notes.extend(impact.notes.iter().cloned());
        r.notes.sort();
        r.notes.dedup();
        crate::model::shared::said_once(&mut r.notes);
        r.base = Some(VersionInfo {
            rev: since.clone(),
            commit: Some(commit),
            model: base_model.as_ref().ok().map(model_stamp),
            externals: Vec::new(),
        });
        r.since = Some(Since {
            changed: Rows::new(changed, size),
            test_code_changed: test_code_changed(&d, size),
            now_obsolete,
            in_force,
            only_reviewed,
            affected: Rows::new(affected(&impact.affected), size),
            also_changed: impact.also_changed,
            upstream: upstream(&impact, size),
            outside: d.outside.clone(),
            model: model_changes,
        });
    }
    Ok(())
}

/// The item types whose items stand at a test function, by the model of `ws`.
pub(super) fn test_types(ws: &Workspace) -> BTreeSet<String> {
    (ws.project().model.items.iter())
        .filter(|t| t.test_function)
        .map(|t| t.name.clone())
        .collect()
}

/// The tests whose code changed and whose item did not; `None` without one.
fn test_code_changed(d: &super::diff::DiffResult, size: Size) -> Option<Rows<Named>> {
    let mut all: Vec<Named> = d.test_code.iter().map(named_summary).collect();
    all.sort();
    (!all.is_empty()).then(|| Rows::new(all, size))
}

fn model_stamp(m: &crate::model::Model) -> ModelStamp {
    ModelStamp {
        file: m.rel_path(&m.model_path),
        sha256: m.sha256.clone(),
    }
}

/// The model as version `rev` has it, or why it does not load there.
fn model_at(
    vcs: &dyn crate::vcs::Vcs,
    model: &crate::model::Model,
    rev: &str,
) -> Result<std::result::Result<crate::model::Model, String>> {
    let rel = model.rel_path(&model.model_path);
    Ok(match vcs.read_at(Some(rev), &rel)? {
        None => Err(format!("{rev} has no {rel}")),
        Some(t) => crate::model::Model::from_str_at(&t, &model.root, &model.model_path, vcs, rev)
            .map_err(|e| e.message),
    })
}

/// The model's changes from `base` to `head` (default: the working tree), whatever paths
/// the report is limited to, with the rules made weaker; `at` is the project at the head.
fn model_changes(
    at: &Workspace,
    vcs: &dyn crate::vcs::Vcs,
    model: &crate::model::Model,
    base: &str,
    head: Option<&str>,
    base_model: &std::result::Result<crate::model::Model, String>,
) -> Result<ModelChanges> {
    let rel = model.rel_path(&model.model_path);
    let old = vcs.read_at(Some(base), &rel)?;
    let new = match head {
        Some(h) => vcs.read_at(Some(h), &rel)?,
        None => crate::store::read_utf8(&model.model_path).ok().flatten(),
    };
    let head_model = match (head, &new) {
        (Some(h), Some(t)) => {
            crate::model::Model::from_str_at(t, &model.root, &model.model_path, vcs, h).ok()
        }
        (Some(_), None) => None,
        (None, _) => Some(model.clone()),
    };
    // The definitions taken from other projects may differ where the file does not
    // (ADR 0048).
    let taken = |m: Option<&crate::model::Model>| m.map(|m| m.taken.clone()).unwrap_or_default();
    let taken_lines = crate::model::shared::taken_changes(
        &taken(base_model.as_ref().ok()),
        &taken(head_model.as_ref()),
    );
    // What the readers said: a project read as it is now, not at the version.
    let mut notes: Vec<String> = Vec::new();
    for m in [base_model.as_ref().ok(), head_model.as_ref()]
        .into_iter()
        .flatten()
    {
        for n in &m.taken_notes {
            if !notes.contains(n) {
                notes.push(n.clone());
            }
        }
    }
    // The list of known gaps likewise (ADR 0065).
    let lists = [
        &crate::known_gaps::KnownGaps::at(model, vcs, base)?,
        &*at.project().model.known_gaps,
    ];
    let (known_lines, accepted) = weakened::known_gaps_changed(lists, at);
    if old == new && taken_lines.is_empty() && known_lines.is_empty() {
        return Ok(ModelChanges {
            changed: false,
            what: "",
            files: Vec::new(),
            lines: Vec::new(),
            weakened: Vec::new(),
            exceptions_changed: Vec::new(),
            notes,
        });
    }
    let list = (!known_lines.is_empty()).then(|| crate::known_gaps::FILE.to_string());
    let what = match old == new && taken_lines.is_empty() {
        true => "known gaps changed",
        false => "the model changed",
    };
    let file = (old != new).then(|| model.rel_path(&model.model_path));
    let mut lines = crate::model::model_changes(old.as_deref(), new.as_deref());
    lines.extend(taken_lines);
    lines.extend(known_lines);
    let mut weaker = match (base_model, &head_model) {
        (Ok(m), Some(h)) => weakened(m, h),
        _ => Vec::new(),
    };
    weaker.extend(accepted);
    Ok(ModelChanges {
        changed: true,
        what,
        files: file.into_iter().chain(list).collect(),
        lines,
        notes,
        weakened: weaker,
        exceptions_changed: match (base_model, &head_model) {
            (Ok(m), Some(h)) => exceptions_changed(m, h, &at.snapshot().world()),
            _ => Vec::new(),
        },
    })
}

/// How an item or a document changed, as the report names it; `None` for one unchanged.
fn change_of(d: &ItemDiff) -> Option<Change> {
    Some(match d.change {
        ItemChange::Added => Change::Added,
        ItemChange::Removed => Change::Removed,
        ItemChange::Unchanged => return None,
        ItemChange::Modified => modified(d.became),
    })
}

/// How an item of both versions changed, by what became of it.
fn modified(became: Option<Became>) -> Change {
    match became {
        Some(Became::NowObsolete) => Change::Retired,
        _ => Change::Modified,
    }
}

/// The place of a changed item among the others: what no longer counts first.
fn order(change: Change, became: Option<Became>) -> usize {
    match (change, became) {
        (Change::Retired, _) => 0,
        (Change::Removed, _) => 1,
        (_, Some(_)) => 2,
        (Change::Added, _) => 3,
        (Change::Modified, _) => 4,
    }
}

/// `impact`'s upstream items, when it has any.
fn upstream(impact: &super::history::ImpactResult, size: Size) -> Option<Rows<Affected>> {
    (!impact.upstream.is_empty()).then(|| Rows::new(affected(&impact.upstream), size))
}

fn affected(list: &[super::history::AffectedItem]) -> Vec<Affected> {
    (list.iter())
        .map(|a| Affected {
            item: named_summary(&a.item),
            distance: a.distance,
            link: a.link.clone(),
            via: a.via.clone(),
            review: a.review.clone(),
            reviewed: a.reviewed,
        })
        .collect()
}

/// The items in `scope`, by file and line.
fn inventory(ws: &Workspace, args: &ReportArgs, scope: &Scope) -> Vec<InventoryItem> {
    let project = ws.project();
    let columns: Vec<String> = if args.fields.is_empty() {
        let has_status = (project.model.items.iter()).any(|t| t.field("status").is_some());
        if has_status {
            vec!["status".to_string()]
        } else {
            Vec::new()
        }
    } else {
        args.fields.clone()
    };
    let mut out: Vec<InventoryItem> = (project.items.iter())
        .filter(|it| scope.contains(&it.file))
        .map(|it| InventoryItem {
            id: it.id.clone(),
            key: crate::graph::item_key(project, it),
            name: crate::graph::key_or_short(project, it),
            item_type: it.item_type.clone(),
            title: it.title.clone(),
            fields: (columns.iter())
                .filter_map(|c| Some((c.clone(), value_text(it.fields.get(c)?))))
                .collect(),
            obsolete: it.obsolete,
            file: it.file.clone(),
            line: it.line,
            hash: it.hash(),
        })
        .collect();
    out.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line)));
    out
}

/// A field's value as written: several joined by `, `.
pub(super) fn value_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(a) => (a.iter()).map(value_text).collect::<Vec<_>>().join(", "),
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// The known gaps of a rule by reason, named.
fn known_items(columns: Columns, c: &RuleCoverage, size: Size) -> Vec<KnownItems> {
    (c.known_gaps.iter())
        .map(|g| {
            let mut items: Vec<Named> = g.items.iter().map(|s| columns.named(s)).collect();
            items.sort();
            KnownItems {
                reason: g.reason.clone(),
                items: Rows::new(items, size),
            }
        })
        .collect()
}

/// A matrix per coverage rule, in the model's order, both ways, the gaps first.
fn trace(columns: Columns, scope: &Scope, size: Size) -> Vec<RuleTrace> {
    let ws = columns.ws;
    let shown = super::coverage::rules(ws, scope, &[], &[], true);
    let p = ws.project();
    let keep = |i: usize| scope.contains(&p.items[i].file);
    let world = ws.snapshot().world();
    let raw = crate::check::coverage_with(&world, &keep, scope.is_all(), true);
    let sorted = |mut v: Vec<Named>| {
        v.sort();
        v
    };
    (shown.into_iter().zip(raw))
        .map(|(c, raw)| {
            let mut subjects: Vec<TraceRow> = Vec::new();
            let mut others: BTreeMap<Named, BTreeSet<String>> = BTreeMap::new();
            for (s, by) in &raw.covering {
                let subject = named(ws, *s);
                let mut linked: Vec<String> = by.iter().map(|&o| named(ws, o).name).collect();
                linked.sort();
                for &o in by {
                    others
                        .entry(named(ws, o))
                        .or_default()
                        .insert(subject.name.clone());
                }
                subjects.push(TraceRow {
                    item: subject,
                    linked,
                });
            }
            subjects.sort_by(|a, b| a.item.cmp(&b.item));
            let others: Vec<TraceRow> = (others.into_iter())
                .map(|(item, s)| TraceRow {
                    item,
                    linked: s.into_iter().collect(),
                })
                .collect();
            RuleTrace {
                rule: c.rule.clone(),
                sentence: c.sentence.clone(),
                severity: c.severity,
                covered: c.covered,
                total: c.total,
                gaps: Rows::new(
                    sorted(c.uncovered.iter().map(|s| columns.named(s)).collect()),
                    size,
                ),
                known_gaps: known_items(columns, &c, size),
                may_be_in: c.may_be_in.clone(),
                test_gone: Rows::new(
                    sorted(raw.test_gone.iter().map(|&r| named(ws, r)).collect()),
                    size,
                ),
                copies: Rows::new(
                    sorted(raw.copies.iter().map(|&r| named(ws, r)).collect()),
                    size,
                ),
                other_version: c.other_version.clone(),
                unchecked: Rows::new(
                    sorted(
                        raw.unchecked
                            .iter()
                            .map(|&i| named(ws, ItemRef::local(i)))
                            .collect(),
                    ),
                    size,
                ),
                not_needed: (raw.not_needed.iter())
                    .map(|n| {
                        let rows = |v: &[ItemRef]| {
                            Rows::new(sorted(v.iter().map(|&r| named(ws, r)).collect()), size)
                        };
                        NotNeededItems {
                            items: n.exception.items.clone(),
                            reason: n.exception.reason.clone(),
                            excepted: rows(&n.subjects),
                            linked: rows(&n.linked),
                        }
                    })
                    .collect(),
                subjects: Rows::new(subjects, size),
                others: Rows::new(others, size),
            }
        })
        .collect()
}
