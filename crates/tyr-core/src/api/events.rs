//! `tyr events`: what the events of a run say of the items they annotate (ADR 0044).
//!
//! Events are read only from the files given, never by the scan: a check stays the same
//! whatever logs lie on disk (ADR 0038). Each event names its target by its full id and
//! comes from the source before it, or around it; the model says what both may hold and,
//! with `outcome`, which values pass. A target fails when any of its events fails, and
//! passes when one passes and none fails; through the `outcome`'s links, an item passes
//! only when every target linking to it passed. Whatever could make a pass wrong (a
//! source missing, unknown, nested or cut short, a field not as the model says, a target
//! of another type) makes the event not concluded instead.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ItemSummary, Workspace};
use crate::diagnostic::{Code, Diagnostic, Severity, sort_diagnostics};
use crate::graph::{ItemRef, World};
use crate::model::{EventType, FieldDef};
use crate::{Result, bail, err};

mod external;
pub(crate) mod scope;
mod stale;
mod view;
use scope::Scope;

#[derive(Debug, Clone, Default, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EventsArgs {
    /// The run's files or globs (`logs/*.log`).
    #[serde(default)]
    pub paths: Vec<String>,
    /// Only events of these types.
    #[serde(default)]
    pub types: Vec<String>,
    /// Fail on warnings too, and unless all pass.
    #[serde(default)]
    pub strict: bool,
    /// The counts, and only the targets and items that do not pass.
    #[serde(default)]
    pub summary: bool,
    /// Show only items matching this CEL query, and targets linking to them; `ok` and
    /// `counts` stay the whole run's.
    #[serde(default)]
    pub query: Option<String>,
    /// Counts per value of these fields (`type` too) in place of the targets and items.
    #[serde(default)]
    pub group_by: Vec<String>,
}

/// How events judge a target, or a target an item: `pass`, `fail`, `not_concluded` (any
/// other value, or an event that cannot be relied on), `none` (no event).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    Fail,
    NotConcluded,
    None,
    Pass,
}

impl Verdict {
    /// As text output writes it.
    pub fn word(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Fail => "fail",
            Verdict::NotConcluded => "not concluded",
            Verdict::None => "none",
        }
    }
}

/// The status of an item that targets link to (`outcome.through`), from their outcomes:
/// `fail` (one failed), `not_concluded`, `partly` (some passed, the others have no event),
/// `none` (no target has an event), `no_link` (no target links to it), `out_of_scope`
/// (it would be partly, none or no link, and a model rule says the run is not meant to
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
    OutOfScope,
    NoLinkNeeded,
    Pass,
}

impl Status {
    pub const ALL: [Status; 8] = [
        Status::Fail,
        Status::NotConcluded,
        Status::Partly,
        Status::None,
        Status::NoLink,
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
    /// Relative to the project's root when it is inside it, else as found.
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
}

/// A target and its events.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct TargetRow {
    pub item: ItemSummary,
    /// With an `outcome`: fail when an event fails, pass when one passes and none fails.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<Verdict>,
    pub events: Vec<EventRow>,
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
}

/// An item that targets link to, with its status.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct StatusRow {
    pub item: ItemSummary,
    pub status: Status,
    /// When the item itself is out of scope and its status is `out_of_scope`: by this
    /// rule (an index into the section's `out_of_scope`); absent beside any other status.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_of_scope: Option<usize>,
    /// When its status is `no_link_needed`: by this exception (an index into the link's
    /// `exceptions`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exception: Option<usize>,
    pub targets: Vec<Linking>,
}

impl StatusRow {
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
}

impl<K: Ord> Matching<K> {
    /// Of rows with these outcomes or statuses (none: of a type without an outcome).
    fn of(rows: impl Iterator<Item = Option<K>>) -> Matching<K> {
        let mut m = Matching {
            count: 0,
            counts: BTreeMap::new(),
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
    /// The items it puts out of scope in this run, of every project judged: its targets
    /// without an event, and the items whose status it made `out of scope` (a target
    /// with an event is judged, and not counted).
    pub items_out: usize,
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
    /// source read that the type accepts (a run without its events still expects them).
    pub sources: Vec<SourceRow>,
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
}

impl TypeSection {
    /// Whether every outcome and status of the run is pass (or excused by a model rule),
    /// shown or not, with at least one target (a type without an outcome has none: its
    /// events are only listed).
    pub fn all_pass(&self) -> bool {
        self.target_count() > 0
            && passes(&self.counts)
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
    /// One section per event type with events (or asked for), in the model's order.
    pub types: Vec<TypeSection>,
    pub diagnostics: Vec<Diagnostic>,
    pub errors: usize,
    pub warnings: usize,
    /// As the exit status says: no error; with `strict`, no warning either, and every
    /// outcome and status pass, shown or not.
    pub ok: bool,
    /// Whether there are results and every outcome and status is pass, shown or not:
    /// `ok` says so only with `strict`.
    #[serde(skip)]
    pub all_pass: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub strict: bool,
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
    let mut result = judge(ws, args)?;
    if !args.group_by.is_empty() {
        result.only_counts();
    }
    if result.query.is_some() {
        view::leave_out_of_scope(&mut result);
    }
    if args.summary {
        result.types.iter_mut().for_each(TypeSection::summarized);
    }
    Ok(result)
}

/// The run judged, with its groups and with `query` only what it matches; `summary` is not
/// read, and every row is listed.
pub(crate) fn judge(ws: &Workspace, args: &EventsArgs) -> Result<EventsResult> {
    let model = &ws.project().model;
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
    let mut judged = Judged::new(ws, &args.types);
    for path in &paths {
        judged.file(path)?;
    }
    let mut result = judged.finish();
    // A selection its rules read, out of date (ADR 0047).
    let shown: Vec<&EventType> = (result.types.iter())
        .filter_map(|t| model.event_type(&t.event_type))
        .collect();
    let world = ws.snapshot().world();
    result
        .diagnostics
        .extend(stale::stale_selections(&world, &shown));
    // A rule with a typo over another project's items: `check` says it too.
    result.diagnostics.extend(
        (scope::problems(&world, shown.iter().copied()).into_iter())
            .map(|(s, p)| crate::check::model_diag(model, s, Code::InvalidQuery, p)),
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
/// workspace's directories where it is, or every file a glob matches there, sorted.
pub(crate) fn files(ws: &Workspace, paths: &[String]) -> Result<Vec<PathBuf>> {
    if paths.iter().all(|p| p.trim().is_empty()) {
        bail!(
            InvalidInput,
            "give the run's files: `tyr events PATH…` (globs allowed, such as build/logs/*.log)"
        );
    }
    let bases = ws.bases();
    let mut out: Vec<PathBuf> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut add = |p: PathBuf, out: &mut Vec<PathBuf>| {
        let key = crate::store::canonical(&p).unwrap_or_else(|_| p.clone());
        if seen.insert(key) {
            out.push(p);
        }
    };
    for raw in paths.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
        if raw.contains(['*', '?', '[', '{']) {
            let fixed = &raw[..raw.find(['*', '?', '[', '{']).unwrap_or(raw.len())];
            let dir = &fixed[..fixed.rfind(['/', '\\']).map_or(0, |i| i + 1)];
            let base = (bases.iter())
                .find(|b| crate::store::is_dir(&b.join(dir)))
                .unwrap_or(&bases[0]);
            let pattern = slashed(&base.join(raw));
            let glob = globset::GlobBuilder::new(&pattern)
                .literal_separator(true)
                .build()
                .map_err(|e| err!(InvalidInput, "invalid pattern '{raw}': {e}"))?
                .compile_matcher();
            let mut found = Vec::new();
            walk(&base.join(dir), &mut found);
            found.retain(|f| glob.is_match(slashed(f)));
            found.sort();
            if found.is_empty() {
                bail!(NotFound, "no file matches '{raw}'");
            }
            for f in found {
                add(f, &mut out);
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
        add(p, &mut out);
    }
    Ok(out)
}

/// `p` with `/` between its parts and `.` and `..` resolved lexically.
fn slashed(p: &Path) -> String {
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
}

/// The events of the files read so far.
struct Judged<'a> {
    ws: &'a Workspace,
    /// The event types asked for; all when empty.
    asked: &'a [String],
    world: World<'a>,
    files: Vec<EventFile>,
    sources: Vec<Src>,
    events: Vec<Ev>,
    /// Events read per type, with a target or not.
    read: Vec<usize>,
    diagnostics: Vec<Diagnostic>,
    /// The last commit of each project asked for, by its index in the world; `None`:
    /// no version control.
    commits: HashMap<usize, Option<String>>,
}

impl<'a> Judged<'a> {
    fn new(ws: &'a Workspace, asked: &'a [String]) -> Judged<'a> {
        Judged {
            ws,
            asked,
            world: ws.snapshot().world(),
            files: Vec::new(),
            sources: Vec::new(),
            events: Vec::new(),
            read: vec![0; ws.project().model.events.len()],
            diagnostics: Vec::new(),
            commits: HashMap::new(),
        }
    }

    /// The file's name in results: relative to the project's root when inside it.
    fn label(&self, path: &Path) -> String {
        let root = &self.ws.project().model.root;
        let real = crate::store::canonical(path).unwrap_or_else(|_| path.to_path_buf());
        let root = crate::store::canonical(root).unwrap_or_else(|_| root.clone());
        match real.strip_prefix(&root) {
            Ok(rel) => slashed(rel),
            Err(_) => slashed(&real),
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

    /// The last commit of project `k` of the world (0: the opened one), when it has
    /// version control that can be read; an external's as `tyr report`'s stamp reads it.
    fn commit(&mut self, k: usize) -> Option<String> {
        let ws = self.ws;
        let world = &self.world;
        (self.commits.entry(k))
            .or_insert_with(|| {
                let vcs = match k {
                    0 => ws.vcs().ok(),
                    _ => {
                        let own = ws.project().model.vcs.or(ws.home_vcs);
                        let model = &world.member(k)?.project.model;
                        if model.vcs.is_none() && own.is_none() {
                            return None;
                        }
                        crate::vcs::open_in(own, model).ok().flatten()
                    }
                };
                vcs?.revision().ok()?.commit
            })
            .clone()
    }

    /// Read the file at `path`.
    fn file(&mut self, path: &Path) -> Result<()> {
        let bytes = crate::store::read(path)
            .map_err(|e| err!(Io, "cannot read {}: {e}", path.display()))?;
        let label = self.label(path);
        let sha256 = crate::model::sha256_hex(&bytes);
        let Ok(text) = std::str::from_utf8(&bytes) else {
            self.diagnostic(
                (&label, 1, 1),
                Severity::Error,
                Code::NotUtf8,
                "the file is not valid UTF-8: its events are not read; save it as UTF-8".into(),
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
        // XML by its name or its first character (`.trx`, `.junit`, …): its comments are
        // skipped, so that an event commented out never counts.
        let xml = (path.extension()).is_some_and(|e| e.eq_ignore_ascii_case("xml"))
            || text
                .trim_start_matches('\u{feff}')
                .trim_start()
                .starts_with('<');
        let read = crate::events::read(text, xml);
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
        };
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
                return Src { row, sound: false };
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
                    return Src { row, sound: false };
                }
            },
        };
        let what = format!("event source {}", def.name);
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
            && let Some(head) = self.commit(k)
            && !same_commit(&v, &head)
        {
            let short = &head[..head.len().min(12)];
            let whose = match k {
                0 => format!("the project's last commit {short}"),
                _ => format!(
                    "the last commit {short} of {}",
                    self.world.ids[k].unwrap_or_default()
                ),
            };
            self.diagnostic(
                at,
                Severity::Warning,
                Code::EventsOtherCommit,
                format!(
                    "field '{c}' names commit '{v}', not {whose}: these events were made on another version"
                ),
                None,
            );
        }
        Src { row, sound }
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
            let why = if uuid::Uuid::parse_str(&target).is_ok() && target.len() == 36 {
                format!("no item has the id {target}: deleted, or mistyped")
            } else {
                format!(
                    "'{target}' is not an item's full id: an event names its target by the full id, which stays the same"
                )
            };
            self.diagnostic(at, Severity::Error, Code::EventTargetMissing, why, None);
            return;
        };
        let item = self.world.item(r);
        let name = self.name(r);
        let item_type = self.world.type_name(r, 0);
        if !def.targets_type(&item_type) {
            sound = false;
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

    /// The item with the full id `id`, in this project or a loaded external one.
    fn find(&self, id: &str) -> Option<ItemRef> {
        if uuid::Uuid::parse_str(id).is_err() || id.len() != 36 {
            return None;
        }
        let id = id.to_ascii_lowercase();
        (0..self.world.members.len()).find_map(|k| {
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

    /// The result, with a section per event type that has events or is in `asked`.
    fn finish(mut self) -> EventsResult {
        let asked = self.asked;
        let ws = self.ws;
        let model = &ws.project().model;
        let mut types = Vec::new();
        let mut refused = Vec::new();
        for (k, def) in model.events.iter().enumerate() {
            let named = asked.contains(&def.name);
            if !named && (!asked.is_empty() || self.read[k] == 0) {
                continue;
            }
            types.push(self.section(k, def, &mut refused));
        }
        self.diagnostics.extend(
            (refused.into_iter())
                .map(|p| crate::check::model_diag(model, Severity::Error, Code::InvalidQuery, p)),
        );
        sort_diagnostics(&mut self.diagnostics);
        EventsResult {
            query: None,
            query_problems: Vec::new(),
            group_by: Vec::new(),
            files: std::mem::take(&mut self.files),
            types,
            diagnostics: std::mem::take(&mut self.diagnostics),
            errors: 0,
            warnings: 0,
            all_pass: false,
            ok: false,
            strict: false,
        }
    }

    /// The section of event type `def`, the `k`th; what `check` cannot tell of its rules goes
    /// to `refused`.
    fn section(&self, k: usize, def: &EventType, refused: &mut Vec<String>) -> TypeSection {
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
        // With rules, every source read that the type accepts: a run without its events
        // still expects them (ADR 0046).
        let model = &self.ws.project().model;
        let mut scope = match def.out_of_scope.is_empty() {
            true => Scope::none(),
            false => {
                for (s, src) in self.sources.iter().enumerate() {
                    let t = &src.row.source_type;
                    if !index.contains_key(&s)
                        && model.event_source(t).is_some()
                        && def.from_source(t)
                    {
                        index.insert(s, sources.len());
                        sources.push(src.row.clone());
                    }
                }
                let read: Vec<(usize, &SourceRow)> = (sources.iter().enumerate())
                    .filter(|(_, r)| model.event_source(&r.source_type).is_some())
                    .filter(|(_, r)| def.from_source(&r.source_type))
                    .collect();
                Scope::new(&self.world, model, def, &read)
            }
        };
        refused.append(&mut scope.problems);
        let mut by_target: BTreeMap<ItemRef, Vec<&Ev>> = BTreeMap::new();
        for e in &mine {
            by_target.entry(e.target).or_default().push(e);
        }
        let judge = |events: &[&Ev]| -> Option<Verdict> {
            def.outcome.as_ref()?;
            let o: Vec<Verdict> = events.iter().filter_map(|e| e.outcome).collect();
            Some(if o.contains(&Verdict::Fail) {
                Verdict::Fail
            } else if o.contains(&Verdict::Pass) {
                Verdict::Pass
            } else {
                Verdict::NotConcluded
            })
        };
        let outcomes: HashMap<ItemRef, Option<Verdict>> =
            (by_target.iter()).map(|(r, ev)| (*r, judge(ev))).collect();
        let mut targets: Vec<TargetRow> = (by_target.iter())
            .map(|(r, ev)| TargetRow {
                item: self.ws.summary_ref(*r),
                outcome: outcomes[r],
                events: (ev.iter())
                    .map(|e| EventRow {
                        file: e.file.clone(),
                        line: e.line,
                        source: e.source.map(|s| index[&s]),
                        fields: e.fields.clone(),
                        outcome: e.outcome,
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
        let through = match &def.outcome {
            None => Vec::new(),
            Some(o) => (o.through.iter())
                .map(|link| self.through(def, link, &outcomes, &scope))
                .collect(),
        };
        TypeSection {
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
                scope.count(&self.world, def, &judged, &statuses);
                scope.rules
            },
            sources,
            targets,
            matching: None,
            groups: Vec::new(),
            groups_overlap: false,
            left_out: 0,
            through,
            events: self.read[k],
            counts,
        }
    }

    /// The status of each item the targets of `def` link to with `link`, and of each item
    /// of a type such links may reach that none does.
    fn through(
        &self,
        def: &EventType,
        link: &str,
        outcomes: &HashMap<ItemRef, Option<Verdict>>,
        scope: &Scope,
    ) -> Through {
        let w = &self.world;
        let ws = self.ws;
        // The link, and the types it may reach from a target, by the rules of the model
        // it is of: this one, or for `PROJECT:LINK` that project's (ADR 0047).
        let via = external::Via::new(w, &ws.project().model, def, link);
        let mut linking: BTreeMap<ItemRef, Vec<ItemRef>> = BTreeMap::new();
        for (k, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            for (i, it) in m.project.items.iter().enumerate() {
                let r = ItemRef {
                    project: k,
                    item: i,
                };
                if it.obsolete || m.graph.is_copy(i) || !def.targets_type(&w.type_name(r, 0)) {
                    continue;
                }
                for e in w.edges(r).iter().filter(|e| e.outgoing) {
                    if via.meets(r, &w.link(e).link_type) && !w.item(e.other).obsolete {
                        let list = linking.entry(e.other).or_default();
                        if !list.contains(&r) {
                            list.push(r);
                        }
                    }
                }
            }
        }
        for (k, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            for (i, it) in m.project.items.iter().enumerate() {
                let r = ItemRef {
                    project: k,
                    item: i,
                };
                if via.reaches(&w.type_name(r, 0)) && !it.obsolete && !m.graph.is_copy(i) {
                    linking.entry(r).or_default();
                }
            }
        }
        // Those that need no link by the rules of the model the link is of (ADR 0049).
        let without: Vec<ItemRef> = (linking.iter())
            .filter(|(_, from)| from.is_empty())
            .map(|(&x, _)| x)
            .collect();
        let excepted = match via.project.unwrap_or(Some(0)) {
            Some(k) => crate::exceptions::Incoming::new(w, k, &via.name, &without),
            None => Default::default(),
        };
        // An item here that no target links to, but a test of a project that uses this one
        // does (ADR 0048): linked, as coverage has it, and without a result in this run.
        let users = crate::users::Users::new(w);
        let model = &ws.project().model;
        let counts = |name: &str, from: &str, to: &str| {
            name == via.name
                && def.targets_type(from)
                && (model.links.iter())
                    .any(|l| l.name == name && l.allows_from(from) && l.allows_to(to))
        };
        let elsewhere = |x: ItemRef| match via.project.is_none() && x.is_local() {
            true => users.linking(x.item, &counts),
            false => Vec::new(),
        };
        let mut items: Vec<StatusRow> = (linking.into_iter())
            .map(|(x, from)| {
                let mut targets: Vec<Linking> = (from.iter())
                    .map(|&t| Linking {
                        name: self.name(t),
                        id: w.item(t).id.clone(),
                        at: t,
                        outcome: outcomes.get(&t).copied().flatten().unwrap_or(Verdict::None),
                        // Out of scope without an event: left out of the status.
                        out_of_scope: match outcomes.contains_key(&t) {
                            true => None,
                            false => scope.rule(t),
                        },
                    })
                    .collect();
                targets.sort_by(|a, b| (a.outcome, &a.name).cmp(&(b.outcome, &b.name)));
                let judged: Vec<&Linking> = targets
                    .iter()
                    .filter(|t| t.out_of_scope.is_none())
                    .collect();
                let has = |v: Verdict| judged.iter().any(|t| t.outcome == v);
                let status = if judged.is_empty() {
                    Status::NoLink
                } else if has(Verdict::Fail) {
                    Status::Fail
                } else if judged.iter().all(|t| t.outcome == Verdict::Pass) {
                    Status::Pass
                } else if has(Verdict::NotConcluded) {
                    Status::NotConcluded
                } else if has(Verdict::Pass) {
                    Status::Partly
                } else {
                    Status::None
                };
                // Out of scope only where nothing was judged to pass or fail (ADR 0046).
                let own = scope.rule(x);
                let excused = own.is_some() || (!targets.is_empty() && judged.is_empty());
                // An exception holds in every run, so it is said before the run's rules.
                let exception = excepted.of(x).filter(|_| status == Status::NoLink);
                let status = match status {
                    Status::NoLink if exception.is_some() => Status::NoLinkNeeded,
                    Status::Partly | Status::None | Status::NoLink if excused => Status::OutOfScope,
                    s => s,
                };
                let status = match status {
                    Status::NoLink => {
                        targets.extend(elsewhere(x).into_iter().map(|t| Linking {
                            name: self.name(t),
                            id: w.item(t).id.clone(),
                            at: t,
                            outcome: Verdict::None,
                            out_of_scope: None,
                        }));
                        match targets.is_empty() {
                            true => Status::NoLink,
                            false => Status::None,
                        }
                    }
                    s => s,
                };
                StatusRow {
                    item: self.ws.summary_ref(x),
                    status,
                    // Only where the rule changed the status: a fail stays a fail.
                    out_of_scope: own.filter(|_| status == Status::OutOfScope),
                    exception,
                    targets,
                }
            })
            .collect();
        let without = |r: &StatusRow| r.item.project.is_none() && r.status == Status::NoLink;
        let may_be_in = match via.project.is_none() && items.iter().any(without) {
            true => users.unknown.iter().map(|p| p.to_string()).collect(),
            false => Vec::new(),
        };
        items.sort_by(|a, b| {
            (a.status, a.item.name(), &a.item.id).cmp(&(b.status, b.item.name(), &b.item.id))
        });
        let mut counts = BTreeMap::new();
        for i in &items {
            *counts.entry(i.status).or_insert(0) += 1;
        }
        let exceptions = (excepted.exceptions.iter().enumerate())
            .map(|(k, e)| LinkException {
                items: e.items.clone(),
                reason: e.reason.clone(),
                count: items.iter().filter(|i| i.exception == Some(k)).count(),
            })
            .collect();
        Through {
            link: link.to_string(),
            exceptions,
            may_be_in,
            items,
            counts,
            matching: None,
            groups: Vec::new(),
            groups_overlap: false,
            left_out: 0,
        }
    }
}

/// Whether the commit written `written` (whole, or at least 7 of its first characters)
/// is `head`.
fn same_commit(written: &str, head: &str) -> bool {
    let w = written.trim().to_ascii_lowercase();
    w.len() >= 7 && head.to_ascii_lowercase().starts_with(&w)
}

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
                out.diagnostic(
                    at,
                    Severity::Error,
                    Code::InvalidFieldValue,
                    format!("field '{name}' of {what}: {why}"),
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
mod tests {
    use super::*;
    use crate::api::Access;

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: test\n  - name: req\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
        "field_types:\n  - {name: verdict, type: enum, values: [passed, failed, skipped]}\n",
        "event_sources:\n  - name: run\n    default_event: result\n",
        "    fields: [{name: commit, type: string, role: commit}]\n",
        "events:\n  - name: result\n    label: Results\n    targets: test\n",
        "    fields: [{name: status, type: verdict}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
    );

    /// The id of item `n`.
    fn id(n: u8) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// A project of tests and requirements: `tests` are (number, the requirements it
    /// verifies, obsolete), `reqs` the requirements' numbers.
    fn project(dir: &Path, tests: &[(u8, &[u8], bool)], reqs: &[u8]) {
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        let mut text = String::new();
        for r in reqs {
            text += &format!(
                "<tyr-item id=\"{}\" type=\"req\">\nR{r}\n</tyr-item>\n\n",
                id(*r)
            );
        }
        for (t, to, obsolete) in tests {
            let links: String = (to.iter())
                .map(|r| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(*r)))
                .collect();
            let o = if *obsolete { " obsolete=\"true\"" } else { "" };
            text += &format!(
                "<tyr-item id=\"{}\" type=\"test\"{o}>\nT{t}\n{links}</tyr-item>\n\n",
                id(*t)
            );
        }
        std::fs::write(dir.join("r.md"), text).unwrap();
    }

    fn event(t: u8, status: &str) -> String {
        format!("<tyr-event target=\"{}\" status=\"{status}\"/>\n", id(t))
    }

    fn run_on(dir: &Path, args: EventsArgs) -> EventsResult {
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        run(&ws, &args).unwrap()
    }

    /// <tyr-item id="4d8e2f6a-1c3b-4a5e-9f7d-2b6c8e1a3d59" type="unittest">
    /// A target fails when one event fails among passes, passes when one passes beside one
    /// not concluded, and is not concluded with only other values or with its pass in a
    /// source never closed; through `verifies`, a requirement fails when a test failed,
    /// passes only when every test passed, is partly passed when another test has no
    /// event, not concluded, none, or has no link, and an obsolete test that failed
    /// judges nothing; worst first, with counts; `--strict` fails unless all pass;
    /// `summary` keeps the counts and the verdict and lists only what does not pass.
    /// <tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"></tyr-link>
    /// <tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"></tyr-link>
    /// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
    /// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn outcomes_and_statuses() {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        project(
            &dir,
            &[
                (0x11, &[0x01], false),
                (0x12, &[0x02, 0x03], false),
                (0x13, &[0x04], false),
                (0x14, &[0x03, 0x05], false),
                (0x15, &[0x02], true),
                (0x16, &[0x07], false),
            ],
            &[0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07],
        );
        let log = [
            "<tyr-event-source type=\"run\"/>\n".to_string(),
            event(0x11, "passed"),
            event(0x11, "failed"),
            event(0x11, "passed"),
            event(0x12, "skipped"),
            event(0x12, "passed"),
            event(0x13, "skipped"),
            event(0x15, "failed"),
            "<tyr-event-source type=\"run\">\n".to_string(),
            event(0x16, "passed"),
        ]
        .concat();
        std::fs::write(dir.join("run.log"), log).unwrap();
        let r = run_on(
            &dir,
            EventsArgs {
                paths: vec!["run.log".into()],
                ..Default::default()
            },
        );
        let t = &r.types[0];
        assert_eq!((t.label.as_str(), t.events), ("Results", 8));
        let targets: Vec<(String, Option<Verdict>)> = (t.targets.iter())
            .map(|x| (x.item.title.clone(), x.outcome))
            .collect();
        let v = |s: &str, o: Verdict| (s.to_string(), Some(o));
        assert_eq!(
            targets,
            [
                v("T17", Verdict::Fail),
                v("T21", Verdict::Fail),
                v("T19", Verdict::NotConcluded),
                v("T22", Verdict::NotConcluded),
                v("T18", Verdict::Pass),
            ]
        );
        let through = &t.through[0];
        let statuses: Vec<(String, Status)> = (through.items.iter())
            .map(|x| (x.item.title.clone(), x.status))
            .collect();
        let s = |n: &str, st: Status| (n.to_string(), st);
        assert_eq!(
            statuses,
            [
                s("R1", Status::Fail),
                s("R4", Status::NotConcluded),
                s("R7", Status::NotConcluded),
                s("R3", Status::Partly),
                s("R5", Status::None),
                s("R6", Status::NoLink),
                s("R2", Status::Pass),
            ]
        );
        assert_eq!(through.counts[&Status::NotConcluded], 2);
        let codes: Vec<Code> = r.diagnostics.iter().map(|d| d.code).collect();
        assert_eq!(
            codes,
            [Code::EventTargetObsolete, Code::EventSourceUnclosed]
        );
        assert!(!r.ok, "an unclosed source is an error");
        // With `summary`: the same counts and verdict, only what does not pass listed.
        let summed = run_on(
            &dir,
            EventsArgs {
                paths: vec!["run.log".into()],
                summary: true,
                ..Default::default()
            },
        );
        let s = &summed.types[0];
        assert_eq!((s.targets.len(), s.left_out, s.target_count()), (4, 1, 5));
        let x = &s.through[0];
        assert_eq!((x.items.len(), x.left_out, x.item_count()), (6, 1, 7));
        assert!(x.items.iter().all(|i| i.status != Status::Pass));
        assert_eq!((&s.counts, &x.counts), (&t.counts, &through.counts));
        assert_eq!(summed.ok, r.ok);
        // Only the passes: ok, and with --strict not, since a status is not pass.
        std::fs::write(
            dir.join("pass.log"),
            [
                "<tyr-event-source type=\"run\"/>\n".to_string(),
                event(0x12, "passed"),
            ]
            .concat(),
        )
        .unwrap();
        let args = |strict: bool| EventsArgs {
            paths: vec!["pass.log".into()],
            strict,
            ..Default::default()
        };
        assert!(run_on(&dir, args(false)).ok);
        assert!(!run_on(&dir, args(true)).ok);
    }

    /// <tyr-item id="7b3f9d2c-5e1a-4c8b-a6d4-0f2e9c7b1a38" type="unittest">
    /// The files are named by path or glob from the current directory, each once, with
    /// its SHA-256; a glob matching nothing, a missing file and a directory are refused,
    /// as are no paths, an unknown `--type` and a model without event types; `--type`
    /// leaves out other types' events with their problems.
    /// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn files_and_types() {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        project(&dir, &[(0x11, &[0x01], false)], &[0x01]);
        std::fs::create_dir(dir.join("logs")).unwrap();
        let one = [
            "<tyr-event-source type=\"run\"/>\n".to_string(),
            event(0x11, "passed"),
        ]
        .concat();
        std::fs::write(dir.join("logs/a.log"), &one).unwrap();
        std::fs::write(dir.join("logs/b.log"), "no events\n").unwrap();
        std::fs::write(
            dir.join("logs/c.txt"),
            "<tyr-event-source type=\"run\"/>\n<tyr-event type=\"other\"/>\n",
        )
        .unwrap();
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let paths = |p: &[&str]| EventsArgs {
            paths: p.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        };
        let r = run(&ws, &paths(&["logs/*.log", "logs/a.log"])).unwrap();
        let files: Vec<&str> = r.files.iter().map(|f| f.file.as_str()).collect();
        assert_eq!(files, ["logs/a.log", "logs/b.log"]);
        assert_eq!(r.files[0].sha256, crate::model::sha256_hex(one.as_bytes()));
        let err = |a: EventsArgs| run(&ws, &a).unwrap_err().to_string();
        assert!(err(paths(&["logs/*.xml"])).contains("no file matches 'logs/*.xml'"));
        assert!(err(paths(&["nope.log"])).contains("no such file: nope.log"));
        assert!(err(paths(&["logs"])).contains("logs is a directory"));
        assert!(err(paths(&[])).contains("give the run's files"));
        let mut typed = paths(&["logs/a.log"]);
        typed.types = vec!["nope".into()];
        assert!(err(typed).contains("unknown event type 'nope'"));
        let all = run(&ws, &paths(&["logs/c.txt"])).unwrap();
        assert_eq!(all.diagnostics.len(), 1, "{:?}", all.diagnostics);
        let mut only = paths(&["logs/c.txt"]);
        only.types = vec!["result".into()];
        // An event of an unknown type may be one of those asked for, misspelt: kept.
        assert_eq!(run(&ws, &only).unwrap().diagnostics.len(), 1);
        std::fs::write(dir.join("tyr-model.yaml"), "items:\n  - name: test\n").unwrap();
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        assert!(
            run(&ws, &paths(&["logs/a.log"]))
                .unwrap_err()
                .to_string()
                .contains("the model defines no event types")
        );
    }

    /// <tyr-item id="2e6a4c8f-9d1b-4f3e-b7a5-6c0d8e2f4b17" type="unittest">
    /// With `vcs: git`, a source whose `role: commit` field names another commit than the
    /// project's last one is an `events-other-commit` warning, at least seven characters
    /// of the commit naming it; without version control the commit is only shown. (A
    /// case cannot hold a repository: this test pins the code.)
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn other_commit() {
        use crate::vcs::testing::{git, has_git};
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        project(&dir, &[(0x11, &[0x01], false)], &[0x01]);
        let log = |commit: &str| {
            [
                format!("<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n"),
                event(0x11, "passed"),
            ]
            .concat()
        };
        std::fs::write(dir.join("run.log"), log("0000000")).unwrap();
        let args = || EventsArgs {
            paths: vec!["run.log".into()],
            ..Default::default()
        };
        assert!(run_on(&dir, args()).diagnostics.is_empty(), "no vcs");
        let model = format!("vcs: git\n{MODEL}");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        git(&dir, &["init", "-q"]);
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-qm", "base"]);
        let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_string();
        let r = run_on(&dir, args());
        let codes: Vec<(Code, Severity)> =
            r.diagnostics.iter().map(|d| (d.code, d.severity)).collect();
        assert_eq!(codes, [(Code::EventsOtherCommit, Severity::Warning)]);
        assert!(r.ok && r.types[0].targets[0].outcome == Some(Verdict::Pass));
        for same in [&head[..7], &head[..], &head.to_uppercase()[..12]] {
            std::fs::write(dir.join("run.log"), log(same)).unwrap();
            assert!(run_on(&dir, args()).diagnostics.is_empty(), "{same}");
        }
        std::fs::write(dir.join("run.log"), log(&head[..6])).unwrap();
        assert_eq!(
            run_on(&dir, args()).diagnostics.len(),
            1,
            "too short to name it"
        );
    }

    /// <tyr-item id="c7bea6e0-4f47-477e-95e2-c99a4b01be50" type="unittest">
    /// A file that starts with `<` is read as XML whatever its name, so an event
    /// commented out in a `.trx` never counts; `--strict` passes an event type without an
    /// outcome that has events (it shows no outcome to fail), and fails it without them;
    /// with `summary` its targets are only counted.
    /// <tyr-link type="verifies" target="1fcbed7c-968e-4e8d-92be-cb7409a2aa8d"></tyr-link>
    /// <tyr-link type="verifies" target="27cbc78d-7c38-43b9-a4b2-535445d01cd7"></tyr-link>
    /// <tyr-link type="verifies" target="c44b2a0b-1b50-41bf-84ab-7183ffd6b9b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn xml_by_content_and_strict_without_outcome() {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        project(
            &dir,
            &[(0x11, &[0x01], false), (0x12, &[0x01], false)],
            &[0x01],
        );
        let model =
            MODEL.to_string() + "  - name: finding\n    sources: [run]\n    targets: [req]\n";
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let trx = [
            "\u{feff}<?xml version=\"1.0\"?>\n<TestRun>\n".to_string(),
            "<tyr-event-source type=\"run\">\n".into(),
            event(0x11, "passed"),
            format!("<!-- {} -->\n", event(0x12, "passed").trim()),
            "</tyr-event-source>\n</TestRun>\n".into(),
        ]
        .concat();
        std::fs::write(dir.join("run.trx"), trx).unwrap();
        let args = |paths: &[&str], types: &[&str], strict: bool| EventsArgs {
            paths: paths.iter().map(|p| p.to_string()).collect(),
            types: types.iter().map(|t| t.to_string()).collect(),
            strict,
            summary: false,
            ..Default::default()
        };
        let r = run_on(&dir, args(&["run.trx"], &[], false));
        let t = &r.types[0];
        assert_eq!(
            (t.events, t.targets.len()),
            (1, 1),
            "the comment's event is skipped"
        );
        let rows = &t.through[0].items;
        assert_eq!(rows[0].status, Status::Partly);
        let log = [
            "<tyr-event-source type=\"run\"/>\n".to_string(),
            format!("<tyr-event type=\"finding\" target=\"{}\"/>\n", id(0x01)),
        ]
        .concat();
        std::fs::write(dir.join("find.log"), log).unwrap();
        assert!(run_on(&dir, args(&["find.log"], &["finding"], true)).ok);
        // `summary` lists no target of a type without an outcome: they only count.
        let summed = run_on(
            &dir,
            EventsArgs {
                summary: true,
                ..args(&["find.log"], &["finding"], true)
            },
        );
        let t = &summed.types[0];
        assert_eq!((t.targets.len(), t.left_out), (0, 1));
        assert!(summed.ok && t.all_pass());
        assert!(
            !run_on(&dir, args(&["run.trx"], &["finding"], true)).ok,
            "no events"
        );
    }
}
