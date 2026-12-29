//! `tyr check`: validate every item against the model.

use std::collections::BTreeMap;

use crate::Result;
use serde::{Deserialize, Serialize};

use super::Workspace;
use super::scope::Scope;
use crate::diagnostic::{Diagnostic, Severity};

pub mod shown;

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckArgs {
    /// Give a new UUIDv4 to every item that has no id, and rewrite Markdown tags in the style
    /// the model asks for (`files: tags`), then check. Not part of the `check` operation's
    /// arguments, which only reads: the `assign_ids` operation sets it.
    #[serde(skip)]
    #[schemars(skip)]
    pub fix: bool,
    /// Also apply the wording rules and fail on warnings; `notes` names the types
    /// without them.
    #[serde(default)]
    pub strict: bool,
    /// Only diagnostics in these files, directories or globs (model errors always).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Missing or wrong-version external projects are errors (for CI).
    #[serde(default)]
    pub require_externals: bool,
    /// Also report item tags in files tyr does not read.
    #[serde(default)]
    pub unscanned: bool,
    /// Counts per code with three examples each, instead of the full list.
    #[serde(default)]
    pub summary: bool,
    /// List errors only; warnings are counted.
    #[serde(default)]
    pub errors: bool,
    /// Add the versions of tyr, model and commit.
    #[serde(default)]
    pub stamp: bool,
}

/// The arguments of `assign_ids`, which is `check --fix` (for MCP and the web UI).
#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AssignIdsArgs {
    /// Only change and report these files, directories or globs (default: all).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, schemars::JsonSchema)]
pub struct Fixed {
    pub file: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub ids: Vec<String>,
    /// Items whose tags were rewritten to the model's tag style.
    #[serde(skip_serializing_if = "is_zero")]
    pub restyled: usize,
    /// The document's `<tyr-doc>` was rewritten to the model's tag style.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub restyled_doc: bool,
    /// Opening tags wrapped to the file type's `line_width`.
    #[serde(skip_serializing_if = "is_zero")]
    pub rewrapped: usize,
    /// Links whose target, written by key, was rewritten as the id.
    #[serde(skip_serializing_if = "is_zero")]
    pub targets: usize,
    /// Links whose text was rewritten as their target's key (`link_text: true`).
    #[serde(skip_serializing_if = "is_zero")]
    pub link_texts: usize,
    /// Keys written as plain text that became references (`plain_keys: fix`).
    #[serde(skip_serializing_if = "is_zero")]
    pub plain_keys: usize,
    /// Reviewed links whose fingerprint was recorded again, current before a key in their
    /// target's text became a reference (`plain_keys: fix`; ADR 0018).
    #[serde(skip_serializing_if = "is_zero")]
    pub reviewed: usize,
    /// Reviewed links whose fingerprint, of an older form and still matching its target,
    /// was written in the current form: still reviewed (ADR 0006).
    #[serde(skip_serializing_if = "is_zero")]
    pub upgraded: usize,
    /// References whose text (and target, for one written by key) was rewritten.
    #[serde(skip_serializing_if = "is_zero")]
    pub refs: usize,
    /// Queries whose text (the items they find) was rewritten.
    #[serde(skip_serializing_if = "is_zero")]
    pub queries: usize,
    /// Tables whose text (their rows) was rewritten.
    #[serde(skip_serializing_if = "is_zero")]
    pub tables: usize,
    /// The selection items (ADR 0047) whose rows these are, and what came into each or left it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub selections: Vec<SelectionChange>,
    /// Tags in documentation comments written paired instead of self-closing.
    #[serde(skip_serializing_if = "is_zero")]
    pub paired: usize,
    /// Values written under the name of a derived field, removed (ADR 0026).
    #[serde(skip_serializing_if = "is_zero")]
    pub derived: usize,
    /// Of the list of known gaps: items taken off it, whose gap is closed (ADR 0065).
    #[serde(skip_serializing_if = "is_zero")]
    pub known_gaps: usize,
}

/// What the rows written in a selection item gained and lost: the first ten items.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct SelectionChange {
    /// The selection item, by key or short id.
    pub item: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub came: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub went: Vec<String>,
    /// How many more items came or went.
    #[serde(skip_serializing_if = "is_zero")]
    pub more: usize,
    /// Rows of tables without a key column.
    #[serde(skip_serializing_if = "is_zero")]
    pub rows_came: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub rows_went: usize,
}

impl SelectionChange {
    /// `SCOPE-1: +L-5, −L-3`.
    pub fn text(&self) -> String {
        let rows = (self.rows_came, self.rows_went);
        let words = crate::query::change_words(&self.came, &self.went, rows, self.more);
        format!("{}: {words}", self.item)
    }
}

/// What came into the selections of the files in `scope` and left them since their rows were
/// written, by the selection item.
fn selection_changes(ws: &Workspace, scope: &Scope) -> BTreeMap<usize, crate::query::Changes> {
    let world = ws.snapshot().world();
    let project = ws.project();
    (project.items.iter().enumerate())
        .filter(|&(i, it)| scope.contains(&it.file) && crate::refs::in_selection(&world, Some(i)))
        .filter_map(|(i, _)| Some((i, crate::query::Changes::of(&world, i)?)))
        .collect()
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CheckResult {
    /// No errors, and with `strict` no warnings either.
    pub ok: bool,
    pub files_scanned: usize,
    pub items: usize,
    /// How many of `items` are obsolete.
    #[serde(skip_serializing_if = "is_zero")]
    pub obsolete: usize,
    pub links: usize,
    /// References (`<tyr-ref>`) in the files checked.
    #[serde(skip_serializing_if = "is_zero")]
    pub refs: usize,
    pub errors: usize,
    pub warnings: usize,
    /// With `errors`: how many warnings are counted but not listed.
    #[serde(skip_serializing_if = "is_zero")]
    pub warnings_hidden: usize,
    /// The gaps that are neither: the project's list of known gaps accepts them, each entry
    /// with its reason (ADR 0065). Left out when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_gaps: Vec<super::known_gaps::KnownGapCount>,
    /// Every diagnostic; left out with `summary`, which takes its place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diagnostics: Option<Vec<Diagnostic>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fixed: Vec<Fixed>,
    /// The paths that limited the check, project-relative, when any did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Vec<String>>,
    /// With `summary`: the diagnostics by code, severity and link rule, errors first and then
    /// most first; `diagnostics` is then left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<Vec<CodeCount>>,
    /// With suspect links and version control: where to see what lies further downstream.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// With `fix`: the files left because they may not be written, such as read-only ones.
    /// With `strict`: what it could not check, such as item types without wording rules.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// With `stamp`: which tyr, model and commit made the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::stamp::Stamp>,
}

/// How many diagnostics of one code, severity and link rule, with the first few.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CodeCount {
    pub code: crate::diagnostic::Code,
    pub severity: Severity,
    /// For a missing link: what the rule requires ("needs at least one incoming 'verifies'
    /// link from test"), so that each rule has its own count.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    pub count: usize,
    pub examples: Vec<Diagnostic>,
    /// The items the diagnostics are about, each once, by key (`PROJECT:KEY` for another
    /// project's), when there are more diagnostics than the examples: the first
    /// [`SUMMARY_KEYS`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<String>,
    /// How many more items there are than `items` names (`check` without `summary` lists
    /// them).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub items_more: usize,
}

/// How many items a code's summary names at most.
pub const SUMMARY_KEYS: usize = 20;

/// The rule a missing-link diagnostic reports, its message from "needs" on, in the same words
/// for every item it fits; and what the message says of this item alone: that a link it has
/// does not count, or "". The command that would write the link is in neither.
pub fn rule_of(d: &Diagnostic) -> Option<(String, String)> {
    use crate::diagnostic::Code;
    if !matches!(
        d.code,
        Code::MissingIncomingLink | Code::MissingOutgoingLink
    ) {
        return None;
    }
    let at = d.message.find("needs ")?;
    let message = &d.message[at..];
    let end = message.find(" (`tyr link ").unwrap_or(message.len());
    let message = &message[..end];
    let own = ["; the link", "; its link"];
    let Some(at) = own.iter().filter_map(|o| message.find(o)).min() else {
        return Some((message.to_string(), String::new()));
    };
    // Which projects are not available is said last, and of every item.
    let end = message.rfind("; it may be ").unwrap_or(message.len());
    let rule = format!("{}{}", &message[..at], &message[end..]);
    Some((rule, message[at + 2..end].to_string()))
}

/// Diagnostics as counts per code, severity and link rule, most first, keeping the first
/// three of each and the keys of the first [`SUMMARY_KEYS`] items.
fn summarise(diagnostics: Vec<Diagnostic>) -> Vec<CodeCount> {
    let mut out: Vec<CodeCount> = Vec::new();
    for d in diagnostics {
        let rule = rule_of(&d).map(|(rule, _)| rule);
        let c = match out
            .iter_mut()
            .position(|c| c.code == d.code && c.severity == d.severity && c.rule == rule)
        {
            Some(k) => &mut out[k],
            None => {
                out.push(CodeCount {
                    code: d.code,
                    severity: d.severity,
                    rule,
                    count: 0,
                    examples: Vec::new(),
                    items: Vec::new(),
                    items_more: 0,
                });
                out.last_mut().expect("pushed")
            }
        };
        c.count += 1;
        if let Some(k) = &d.item
            && !c.items.contains(k)
        {
            c.items.push(k.clone());
        }
        if c.examples.len() < 3 {
            c.examples.push(d);
        }
    }
    for c in &mut out {
        if c.count <= c.examples.len() {
            c.items.clear();
        }
        if c.items.len() > SUMMARY_KEYS {
            c.items_more = c.items.len() - SUMMARY_KEYS;
            c.items.truncate(SUMMARY_KEYS);
        }
    }
    out.sort_by_key(|c| (c.severity != Severity::Error, std::cmp::Reverse(c.count)));
    out
}

/// With `--strict`: the item types in `scope` with items but no wording rules, whose text
/// it does not check, named so that a clean check is not read as text checked.
fn unworded(ws: &Workspace, scope: &Scope) -> Option<String> {
    let p = ws.project();
    let names: Vec<String> = (p.model.items.iter())
        .filter(|t| crate::model::describe::wording(t).is_none())
        .filter(|t| {
            (p.items.iter())
                .any(|it| it.item_type == t.name && !it.obsolete && scope.contains(&it.file))
        })
        .map(|t| format!("'{}'", t.name))
        .collect();
    if names.is_empty() {
        return None;
    }
    Some(format!(
        "no wording rules for {}: --strict checks only that {} items have titles (`tyr model \
         --schema` describes required_words and the rest)",
        names.join(", "),
        if names.len() == 1 { "its" } else { "their" }
    ))
}

/// The known gaps of `ws` as the findings `check` would give without the project's list, to
/// tell in a change report which findings are gone only because they are accepted now.
pub(super) fn known_as_findings(ws: &Workspace) -> Vec<Diagnostic> {
    use crate::diagnostic::Code;
    let snap = ws.snapshot();
    let checked = snap.checked();
    if checked.known.is_empty() {
        return Vec::new();
    }
    let mut all = crate::check::check_without_list(&snap.world());
    name_items(snap, &mut all);
    let id = |d: &Diagnostic| (d.file.clone(), d.line, d.col, d.message.clone());
    let told: std::collections::HashSet<_> = checked.base.iter().map(id).collect();
    let gap = |d: &Diagnostic| {
        let codes = [
            Code::MissingField,
            Code::MissingIncomingLink,
            Code::MissingOutgoingLink,
        ];
        codes.contains(&d.code) && !told.contains(&id(d))
    };
    all.retain(gap);
    all
}

/// Name the item each diagnostic is in, so that a reader need not open the file to see it.
/// Each diagnostic is looked up among its file's items only, by bisection on their lines,
/// so that one file of many items with a diagnostic each is named in linear time.
fn name_items(snap: &super::Snapshot, diagnostics: &mut [crate::diagnostic::Diagnostic]) {
    let project = &snap.project;
    let items = &project.items;
    // Per file: its items in the order they start (a stable sort: of two on one line, the
    // order of the project), with the furthest end line so far.
    let mut by_file: std::collections::HashMap<&str, (Vec<usize>, Vec<usize>)> = Default::default();
    for (i, it) in items.iter().enumerate() {
        by_file.entry(it.file.as_str()).or_default().0.push(i);
    }
    for (order, reach) in by_file.values_mut() {
        order.sort_by_key(|&i| items[i].line);
        *reach = (order.iter())
            .scan(0, |m, &i| {
                *m = (*m).max(items[i].end_line);
                Some(*m)
            })
            .collect();
    }
    for d in diagnostics.iter_mut().filter(|d| d.item.is_none()) {
        // The innermost item holding the line; of two starting on one line, the later:
        // back from the last item starting on or before it, while one so far reaches it.
        let found = by_file.get(d.file.as_str()).and_then(|(order, reach)| {
            let starts = order.partition_point(|&i| {
                #[cfg(test)]
                crate::growth::step();
                items[i].line <= d.line
            });
            (0..starts)
                .rev()
                .take_while(|&k| {
                    #[cfg(test)]
                    crate::growth::step();
                    reach[k] >= d.line
                })
                .map(|k| &items[order[k]])
                .find(|it| d.line <= it.end_line)
        });
        if let Some(it) = found {
            let s = super::ItemSummary::new(project, it);
            // A key another item shares names neither: the short id then.
            let key = s.key.filter(|k| {
                (snap.graph.unique_values.get(k)).is_none_or(|v| v.len() < 2) || it.id.is_empty()
            });
            d.item = match (key, it.id.is_empty()) {
                (Some(k), _) => Some(k),
                (None, false) => Some(s.short_id),
                // An item without an id (written by hand): by its title.
                (None, true) if s.title.is_empty() => None,
                (None, true) if s.title.chars().count() > 40 => Some(format!(
                    "\"{}…\"",
                    s.title.chars().take(39).collect::<String>().trim_end()
                )),
                (None, true) => Some(format!("\"{}\"", s.title)),
            };
        }
    }
}

/// The check of one snapshot, computed once and shared by everything that asks for it
/// ([`super::Snapshot::checked`], ADR 0005): a write's findings before and after, the
/// server's counts, the TUI's Check, `tyr check`. Unscoped, each diagnostic named by its
/// item.
///
/// It reads only the snapshot, but for three things: the template files of the types, read
/// for the placeholder check, the documents' text, read for plain keys when the model
/// asks (`plain_keys`), and, where an item on the list of known gaps is not found, whether the
/// work tree leaves files out, all as they are when it runs. A template edited while the
/// project's files stay the same shows at the next snapshot; a rescan keeps a state for
/// plain keys only when the text is the same ([`crate::scan::Project::reads_as`]).
/// Anything else the check reads outside the snapshot would be kept here silently: keep
/// it so.
pub struct Checked {
    base: Vec<Diagnostic>,
    /// The gaps left out of `base`: known ones.
    pub(super) known: Vec<crate::known_gaps::Known>,
    /// What only `--strict` reports ([`crate::check::strict`]), computed on first use:
    /// writes, `check --strict` and the UIs ask for it.
    only_strict: std::sync::OnceLock<Vec<Diagnostic>>,
    /// With `--strict`: `base` with placeholders as errors, and `only_strict`; computed on
    /// first use (only writes and `check --strict` ask for it).
    strict: std::sync::OnceLock<Vec<Diagnostic>>,
}

impl Checked {
    pub(crate) fn new(snap: &super::Snapshot) -> Checked {
        let (mut base, known) = crate::check::check_known(&snap.world());
        name_items(snap, &mut base);
        Checked {
            base,
            known,
            only_strict: Default::default(),
            strict: Default::default(),
        }
    }

    /// What `--strict` reports beyond [`Checked::get`] without it, in the order of a report.
    fn only_strict(&self, snap: &super::Snapshot) -> &[Diagnostic] {
        self.only_strict.get_or_init(|| {
            let mut found = crate::check::strict(&snap.project);
            if !found.is_empty() {
                name_items(snap, &mut found);
                crate::diagnostic::sort_diagnostics(&mut found);
            }
            found
        })
    }

    /// The diagnostics, with the wording checks when `strict`.
    fn get(&self, snap: &super::Snapshot, strict: bool) -> &[Diagnostic] {
        if !strict {
            return &self.base;
        }
        self.strict.get_or_init(|| {
            let mut all = self.base.clone();
            for d in &mut all {
                if d.code == crate::diagnostic::Code::Placeholder {
                    d.severity = Severity::Error;
                }
            }
            all.extend_from_slice(self.only_strict(snap));
            crate::diagnostic::sort_diagnostics(&mut all);
            all
        })
    }
}

/// What `check` reports in `scope` without fixing anything (also the TUI's Check):
/// `strict` adds the wording checks, `require_externals` makes an unavailable external
/// project an error. Problems of the model are kept whatever the scope. From the
/// snapshot's check, computed once ([`Checked`]).
pub fn diagnostics(
    ws: &Workspace,
    scope: &Scope,
    strict: bool,
    require_externals: bool,
) -> Vec<crate::diagnostic::Diagnostic> {
    let snap = ws.snapshot();
    let model = &snap.project.model;
    let model_file = model.rel_path(&model.model_path);
    let mut diagnostics: Vec<Diagnostic> = (snap.checked().get(snap, strict).iter())
        .filter(|d| {
            // Of the list of known gaps, as of the model: it says what the check accepts.
            scope.contains(&d.file) || d.file == model_file || d.file == crate::known_gaps::FILE
        })
        .cloned()
        .collect();
    if require_externals {
        for d in &mut diagnostics {
            if is_external(d.code) {
                d.severity = Severity::Error;
            }
        }
    }
    if let Some(d) = no_items(&snap.project, scope) {
        diagnostics.push(d);
        crate::diagnostic::sort_diagnostics(&mut diagnostics);
    }
    diagnostics
}

/// Whether `code` says that another project is not the one to check against:
/// `require_externals` makes it an error.
fn is_external(code: crate::diagnostic::Code) -> bool {
    use crate::diagnostic::Code;
    matches!(
        code,
        Code::ExternalUnavailable | Code::ExternalVersionDiffers
    )
}

/// `no-items`: a warning at the model file when `scope` holds no item, so that a check
/// over nothing does not pass a `--strict` gate (ADR 0038).
fn no_items(project: &crate::scan::Project, scope: &Scope) -> Option<Diagnostic> {
    if project.items.iter().any(|it| scope.contains(&it.file)) {
        return None;
    }
    let model = &project.model;
    let message = if scope.is_all() {
        let n = project.files_scanned;
        format!(
            "no item to check in this project ({n} file{} of a scanned type read): see `tyr info`",
            if n == 1 { "" } else { "s" }
        )
    } else {
        format!(
            "no item to check in {}: no file there holds one; see `tyr info`",
            scope.labels().join(", ")
        )
    };
    Some(Diagnostic {
        item: None,
        file: model.rel_path(&model.model_path),
        line: 1,
        col: 1,
        severity: Severity::Warning,
        code: crate::diagnostic::Code::NoItems,
        message,
    })
}

/// What `--unscanned` finds in the whole project: an `unscanned-tag` error for each file
/// the scan skips that holds `<tyr-item`, walked and read from disk on every call (not
/// part of the snapshot's check, [`Checked`]).
pub fn unscanned(ws: &Workspace) -> Vec<Diagnostic> {
    crate::scan::unscanned_tags(&ws.project().model)
}

/// `diagnostics` with those of `found` ([`unscanned`]) in `scope`, in file order.
pub fn add_unscanned(scope: &Scope, found: &[Diagnostic], diagnostics: &mut Vec<Diagnostic>) {
    let before = diagnostics.len();
    diagnostics.extend(found.iter().filter(|d| scope.contains(&d.file)).cloned());
    if diagnostics.len() > before {
        crate::diagnostic::sort_diagnostics(diagnostics);
    }
}

/// The files with an unresolved merge conflict.
fn in_conflict(p: &crate::scan::Project) -> std::collections::HashSet<String> {
    p.open_conflicts().into_keys().map(String::from).collect()
}

/// The files that `--fix` leaves as they are while it repairs the others.
struct Left {
    /// Those with a merge conflict, which the check still reports.
    conflicts: std::collections::HashSet<String>,
    /// Those that may not be written ([`crate::edit::writable`]), or not without changing
    /// their code, by file, with why.
    refused: BTreeMap<String, String>,
}

impl Left {
    /// What a fix `done` to the file `rel` made; nothing where the file is left.
    fn unless<T: Default>(&mut self, ws: &Workspace, rel: &str, done: Result<T>) -> Result<T> {
        use crate::ErrorKind;
        match done {
            Err(e) if e.kind == ErrorKind::Conflict && self.conflicts.contains(rel) => {
                Ok(T::default())
            }
            Err(e) if e.kind == ErrorKind::NotAllowed => {
                if !self.refuses(ws, rel) {
                    self.refused.insert(rel.to_string(), e.message);
                }
                Ok(T::default())
            }
            done => done,
        }
    }

    /// Whether the file `rel` may not be written, which is then kept to be told.
    fn refuses(&mut self, ws: &Workspace, rel: &str) -> bool {
        let model = &ws.project().model;
        let Err(why) = crate::edit::writable(model, &model.root.join(rel)) else {
            return false;
        };
        self.refused.insert(rel.to_string(), why.to_string());
        true
    }

    /// What the check's notes say of the files that may not be written.
    fn notes(self) -> impl Iterator<Item = String> {
        (self.refused.into_values()).map(|why| format!("not fixed: {why}"))
    }
}

/// The items that the fixes written by an item's id leave: another item has the id, or it
/// is in a blockquote or its file has a merge conflict, where edits are refused.
fn left_alone(ws: &Workspace) -> std::collections::HashSet<usize> {
    let p = ws.project();
    let conflicts = in_conflict(p);
    let quoted: std::collections::HashSet<(&str, usize)> = (p.diagnostics.iter())
        .filter(|d| d.code == crate::diagnostic::Code::ItemInQuote)
        .map(|d| (d.file.as_str(), d.line))
        .collect();
    let copies = ws.graph().copies.iter();
    let ids: std::collections::HashSet<&str> = copies.map(|&i| p.items[i].id.as_str()).collect();
    (p.items.iter().enumerate())
        .filter(|(_, it)| {
            ids.contains(it.id.as_str())
                || quoted.contains(&(it.file.as_str(), it.line))
                || conflicts.contains(&it.file)
        })
        .map(|(i, _)| i)
        .collect()
}

/// The reviewed links between items of this project that are current: (source id, index
/// of the link among its links, target id).
fn current_links(ws: &Workspace) -> Vec<(String, usize, String)> {
    let (project, left) = (ws.project(), left_alone(ws));
    let by_id: std::collections::HashMap<&str, &crate::scan::Item> = (project.items.iter())
        .map(|it| (it.id.as_str(), it))
        .collect();
    let mut out = Vec::new();
    for (i, it) in project.items.iter().enumerate() {
        if left.contains(&i) {
            continue;
        }
        for (k, l) in it.links.iter().enumerate() {
            let Some(target) = by_id.get(l.target.as_str()).filter(|_| l.project.is_none()) else {
                continue;
            };
            let review = crate::review::link_review(&project.model, l, target, &project.model);
            if review == Some(crate::review::LinkReview::Current) {
                out.push((it.id.clone(), k, target.id.clone()));
            }
        }
    }
    out
}

/// Record again the fingerprint of each link of `current` (as [`current_links`] gave them
/// before the fixes) whose target is one of `hosts` and that the fixes made suspect: what
/// changed in the target's text is a key that became a reference to the same item. The
/// link sources may lie outside the paths the check was given. Returns the files written,
/// with how many links in each.
fn keep_reviewed(
    ws: &mut Workspace,
    current: &[(String, usize, String)],
    hosts: &std::collections::HashSet<String>,
    left: &mut Left,
) -> Result<Vec<(String, usize)>> {
    let project = ws.project();
    let index = |id: &str| project.items.iter().position(|it| it.id == id);
    let world = ws.snapshot().world();
    let mut by_item: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
    for (src, k, target) in current.iter().filter(|(_, _, t)| hosts.contains(t)) {
        let (Some(s), Some(t)) = (index(src), index(target)) else {
            continue;
        };
        let Some(l) = project.items[s].links.get(*k) else {
            continue;
        };
        let review =
            crate::review::link_review(&project.model, l, &project.items[t], &project.model);
        if review == Some(crate::review::LinkReview::Suspect) {
            let value = crate::review::fingerprint_in(&world, crate::graph::ItemRef::local(t));
            by_item.entry(s).or_default().push((*k, value));
        }
    }
    if by_item.is_empty() {
        return Ok(Vec::new());
    }
    let files = write_reviewed(ws, by_item, left)?;
    ws.refresh_written()?;
    Ok(files)
}

/// Write the fingerprints `by_item` (item → its links and their values), each file once,
/// but for the files that `left` keeps.
/// Returns the files written, with how many links in each.
fn write_reviewed(
    ws: &Workspace,
    mut by_item: BTreeMap<usize, Vec<(usize, String)>>,
    left: &mut Left,
) -> Result<Vec<(String, usize)>> {
    let project = ws.project();
    by_item.retain(|&i, _| !left.refuses(ws, &project.items[i].file));
    let mut changes: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for (i, values) in by_item {
        let it = &project.items[i];
        let item = crate::edit::ItemChanges {
            id: it.id.clone(),
            changes: vec![crate::edit::Change::Reviewed(values)],
        };
        (changes.entry(&it.file).or_default()).push((it.path.clone(), item));
    }
    let mut files: Vec<(String, usize)> = Vec::new();
    for (file, changes) in changes {
        let written = crate::edit::change_files(&project.model, changes);
        let done = left.unless(ws, file, written.map(|w| w.done))?;
        let n = done.iter().flatten().sum::<usize>();
        if n > 0 {
            files.push((file.to_string(), n));
        }
    }
    Ok(files)
}

pub fn run(ws: &mut Workspace, args: &CheckArgs) -> Result<CheckResult> {
    let scope = Scope::resolve(ws, &args.paths)?;
    let mut fixed = Vec::new();
    let mut left = Left {
        conflicts: Default::default(),
        refused: BTreeMap::new(),
    };
    let mut unfit = None;
    if args.fix {
        ws.require_write("assign ids")?;
        // Each file on its own: one that fails leaves those before it written.
        let _change = crate::edit::change();
        left.conflicts = in_conflict(ws.project());
        let mut files: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
        for i in crate::check::items_without_id(ws.project()) {
            let it = ws.item(i);
            if scope.contains(&it.file) {
                files.insert(it.file.clone(), it.path.clone());
            }
        }
        for (rel, path) in files {
            let ids = left.unless(
                ws,
                &rel,
                crate::edit::assign_ids(&ws.project().model, &path),
            )?;
            if !ids.is_empty() {
                fixed.push(Fixed {
                    file: rel,
                    ids,
                    ..Fixed::default()
                });
            }
        }
        // Values written under a derived field's name: computed, never written.
        // By file: its path, and each item's id (none for the document) and field name.
        type Written = (std::path::PathBuf, Vec<(Option<String>, String)>);
        let mut written: BTreeMap<String, Written> = BTreeMap::new();
        {
            let (project, alone) = (ws.project(), left_alone(ws));
            let model = &project.model;
            for (i, it) in project.items.iter().enumerate() {
                let Some(def) = model.item_type(&it.item_type) else {
                    continue;
                };
                for f in &it.raw_fields {
                    if scope.contains(&it.file)
                        && !it.id.is_empty()
                        && !alone.contains(&i)
                        && def.field(&f.name).is_some_and(|d| d.derive.is_some())
                    {
                        (written.entry(it.file.clone()))
                            .or_insert_with(|| (it.path.clone(), Vec::new()))
                            .1
                            .push((Some(it.id.clone()), f.name.clone()));
                    }
                }
            }
            for doc in &project.docs {
                for f in &doc.raw_fields {
                    if scope.contains(&doc.key)
                        && (model.documents.field(&f.name)).is_some_and(|d| d.derive.is_some())
                    {
                        (written.entry(doc.key.clone()))
                            .or_insert_with(|| (model.root.join(&doc.key), Vec::new()))
                            .1
                            .push((None, f.name.clone()));
                    }
                }
            }
        }
        if !written.is_empty() {
            for (rel, (path, list)) in written {
                let model = &ws.project().model;
                let mut n = 0;
                for (id, name) in &list {
                    let done = match id {
                        Some(id) => left.unless(
                            ws,
                            &rel,
                            crate::edit::set_field(model, &path, id, name, None, false),
                        )?,
                        None => left.unless(
                            ws,
                            &rel,
                            crate::edit::set_doc_field(model, &path, name, None),
                        )?,
                    };
                    n += usize::from(done);
                }
                if n > 0 {
                    match fixed.iter_mut().find(|f| f.file == rel) {
                        Some(f) => f.derived = n,
                        None => fixed.push(Fixed {
                            file: rel,
                            derived: n,
                            ..Fixed::default()
                        }),
                    }
                }
            }
            ws.refresh_written()?;
        }
        let project = ws.project();
        let mut restyle: BTreeMap<String, std::path::PathBuf> = (project.items.iter())
            .filter(|it| {
                scope.contains(&it.file) && crate::check::wrong_tag_style(project, it).is_some()
            })
            .map(|it| (it.file.clone(), it.path.clone()))
            .collect();
        // Files whose `<tyr-doc>` alone is in the other style.
        for d in &project.docs {
            if scope.contains(&d.key) && crate::check::wrong_doc_tag_style(project, d).is_some() {
                restyle.insert(d.key.clone(), project.model.root.join(&d.key));
            }
        }
        for (rel, path) in restyle {
            let r = left.unless(
                ws,
                &rel,
                crate::edit::convert_tags(&ws.project().model, &path),
            )?;
            if r.items == 0 && !r.doc {
                continue;
            }
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => {
                    f.restyled = r.items;
                    f.restyled_doc = r.doc;
                }
                None => fixed.push(Fixed {
                    file: rel,
                    restyled: r.items,
                    restyled_doc: r.doc,
                    ..Fixed::default()
                }),
            }
        }
        if !fixed.is_empty() {
            ws.refresh_written()?;
        }
        // Long opening tags, after restyling, which may have moved them into tag blocks.
        let long: std::collections::BTreeSet<String> = ws
            .project()
            .diagnostics
            .iter()
            .filter(|d| d.code == crate::diagnostic::Code::LongTag && scope.contains(&d.file))
            .map(|d| d.file.clone())
            .collect();
        let mut rewrapped_any = false;
        for rel in long {
            let path = ws.project().model.root.join(&rel);
            let n = left.unless(
                ws,
                &rel,
                crate::edit::wrap_long_tags(&ws.project().model, &path),
            )?;
            if n == 0 {
                continue;
            }
            rewrapped_any = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.rewrapped = n,
                None => fixed.push(Fixed {
                    file: rel,
                    rewrapped: n,
                    ..Fixed::default()
                }),
            }
        }
        if rewrapped_any {
            ws.refresh_written()?;
        }
        // Links written by key, and link text: the items are in their final place.
        let stale = crate::linktext::fixes(&ws.snapshot().world());
        let mut rewrote = false;
        for (rel, list) in stale {
            if !scope.contains(&rel) {
                continue;
            }
            let path = ws.project().model.root.join(&rel);
            let targets = list.iter().filter(|f| f.target.is_some()).count();
            let texts = list.iter().filter(|f| f.text.is_some()).count();
            if left.unless(
                ws,
                &rel,
                crate::edit::update_links(&ws.project().model, &path, &list),
            )? == 0
            {
                continue;
            }
            rewrote = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => {
                    f.targets = targets;
                    f.link_texts = texts;
                }
                None => fixed.push(Fixed {
                    file: rel,
                    targets,
                    link_texts: texts,
                    ..Fixed::default()
                }),
            }
        }
        if rewrote {
            ws.refresh_written()?;
        }
        // Keys written as plain text become references by key, which the reference fix
        // below completes. The reviewed links that were current stay so: a reviewer saw
        // the same text.
        let mut keep_current = Vec::new();
        let mut hosts = std::collections::HashSet::new();
        if ws.project().model.plain_keys == Some(crate::model::PlainKeys::Fix) {
            keep_current = current_links(ws);
            let index = crate::check::key_index(ws.project());
            let keys: std::collections::HashMap<&str, &str> = (index.iter())
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            let files: Vec<String> = (ws.project().documents())
                .filter(|f| scope.contains(f))
                .map(str::to_string)
                .collect();
            let mut wrote = false;
            for rel in files {
                let path = ws.project().model.root.join(&rel);
                let found = left.unless(
                    ws,
                    &rel,
                    crate::edit::fix_plain_keys(&ws.project().model, &path, &keys),
                )?;
                let n = found.len();
                if n == 0 {
                    continue;
                }
                hosts.extend(found.into_iter().filter_map(|p| p.host));
                wrote = true;
                match fixed.iter_mut().find(|f| f.file == rel) {
                    Some(f) => f.plain_keys = n,
                    None => fixed.push(Fixed {
                        file: rel,
                        plain_keys: n,
                        ..Fixed::default()
                    }),
                }
            }
            if wrote {
                ws.refresh_written()?;
            }
        }
        // References last: the items they name are now in their final place.
        let stale = crate::refs::fixes(&ws.snapshot().world());
        let mut rewrote = false;
        for (rel, list) in stale {
            if !scope.contains(&rel) {
                continue;
            }
            let path = ws.project().model.root.join(&rel);
            let n = left.unless(
                ws,
                &rel,
                crate::edit::update_refs(&ws.project().model, &path, &list),
            )?;
            if n == 0 {
                continue;
            }
            rewrote = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.refs = n,
                None => fixed.push(Fixed {
                    file: rel,
                    refs: n,
                    ..Fixed::default()
                }),
            }
        }
        if rewrote {
            ws.refresh_written()?;
        }
        if !hosts.is_empty() {
            for (rel, n) in keep_reviewed(ws, &keep_current, &hosts, &mut left)? {
                match fixed.iter_mut().find(|f| f.file == rel) {
                    Some(f) => f.reviewed = n,
                    None => fixed.push(Fixed {
                        file: rel,
                        reviewed: n,
                        ..Fixed::default()
                    }),
                }
            }
        }
        // What the rows of the selections say until now, which is what somebody reviewed.
        let reviewed = selection_changes(ws, &scope);
        // Queries after the references: the titles they show are final.
        let stale = crate::refs::query_fixes(&ws.snapshot().world());
        let mut rewrote = false;
        for (rel, list) in stale {
            if !scope.contains(&rel) {
                continue;
            }
            let path = ws.project().model.root.join(&rel);
            let n = left.unless(
                ws,
                &rel,
                crate::edit::update_queries(&ws.project().model, &path, &list),
            )?;
            if n == 0 {
                continue;
            }
            rewrote = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.queries = n,
                None => fixed.push(Fixed {
                    file: rel,
                    queries: n,
                    ..Fixed::default()
                }),
            }
        }
        if rewrote {
            ws.refresh_written()?;
        }
        let stale = crate::refs::table_fixes(&ws.snapshot().world());
        let mut rewrote = false;
        for (rel, list) in stale {
            if !scope.contains(&rel) {
                continue;
            }
            let path = ws.project().model.root.join(&rel);
            let n = left.unless(
                ws,
                &rel,
                crate::edit::update_tables(&ws.project().model, &path, &list),
            )?;
            if n == 0 {
                continue;
            }
            rewrote = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.tables = n,
                None => fixed.push(Fixed {
                    file: rel,
                    tables: n,
                    ..Fixed::default()
                }),
            }
        }
        if rewrote {
            ws.refresh_written()?;
        }
        // Of the selections, what is written now that was not: a text that waits stays.
        if !reviewed.is_empty() {
            let mut left = selection_changes(ws, &scope);
            for (i, before) in reviewed {
                let changes = before.without(&left.remove(&i).unwrap_or_default());
                let it = ws.item(i);
                let Some(f) = fixed.iter_mut().find(|f| f.file == it.file) else {
                    continue;
                };
                if changes.is_empty() {
                    continue;
                }
                let (came, went, more) = changes.named();
                f.selections.push(SelectionChange {
                    item: crate::graph::key_or_short(ws.project(), it),
                    came: came.to_vec(),
                    went: went.to_vec(),
                    more,
                    rows_came: changes.rows_came,
                    rows_went: changes.rows_went,
                });
            }
        }
        // Fingerprints of an older form that still match: the same review, written in the
        // current form, once the targets' text is final.
        let mut by_item: BTreeMap<usize, Vec<(usize, String)>> = BTreeMap::new();
        {
            let world = ws.snapshot().world();
            let keep = |it: &crate::scan::Item| scope.contains(&it.file);
            let alone = left_alone(ws);
            let upgrades = crate::review::upgrades(&world, &keep);
            for (i, k, value) in upgrades.into_iter().filter(|u| !alone.contains(&u.0)) {
                by_item.entry(i).or_default().push((k, value));
            }
        }
        if !by_item.is_empty() {
            for (rel, n) in write_reviewed(ws, by_item, &mut left)? {
                match fixed.iter_mut().find(|f| f.file == rel) {
                    Some(f) => f.upgraded += n,
                    None => fixed.push(Fixed {
                        file: rel,
                        upgraded: n,
                        ..Fixed::default()
                    }),
                }
            }
            ws.refresh_written()?;
        }
        // Self-closing tags in documentation comments, last: every other fix writes its
        // own tags paired already.
        let unpaired: std::collections::BTreeSet<String> = ws
            .project()
            .diagnostics
            .iter()
            .filter(|d| {
                d.code == crate::diagnostic::Code::SelfClosingTag && scope.contains(&d.file)
            })
            .map(|d| d.file.clone())
            .collect();
        let mut paired_any = false;
        for rel in unpaired {
            let path = ws.project().model.root.join(&rel);
            let n = left.unless(ws, &rel, crate::edit::pair_tags(&ws.project().model, &path))?;
            if n == 0 {
                continue;
            }
            paired_any = true;
            match fixed.iter_mut().find(|f| f.file == rel) {
                Some(f) => f.paired = n,
                None => fixed.push(Fixed {
                    file: rel,
                    paired: n,
                    ..Fixed::default()
                }),
            }
        }
        if paired_any {
            ws.refresh_written()?;
        }
        // The list of known gaps at the very end: what the fixes before it wrote closed gaps.
        let file = crate::known_gaps::FILE;
        if scope.contains(file)
            && let Some((n, now)) = crate::known_gaps::without_closed(&ws.snapshot().world())
        {
            let model = ws.project().model.clone();
            match (now, model.known_gaps.text.as_deref()) {
                (Some(now), Some(was)) => {
                    let was = crate::edit::Was::Text(was.as_bytes());
                    let write = crate::edit::write_known_gaps(&model, was, now.as_bytes());
                    if left.unless(ws, file, write.map(|()| true))? {
                        fixed.push(Fixed {
                            file: file.to_string(),
                            known_gaps: n,
                            ..Fixed::default()
                        });
                        ws.refresh_written()?;
                    }
                }
                _ => unfit = Some(n),
            }
        }
    }
    let mut diagnostics = diagnostics(ws, &scope, args.strict, args.require_externals);
    if args.unscanned {
        add_unscanned(&scope, &unscanned(ws), &mut diagnostics);
    }
    let errors = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .count();
    let warnings = diagnostics.len() - errors;
    let hint = (!args.errors).then(|| suspect_hint(&diagnostics)).flatten();
    let mut notes: Vec<String> = left.notes().collect();
    notes.extend(unfit.map(|n| {
        format!(
            "{}: {n} closed gap{} not taken out: the file is not written with each item on a line \
             of its own (`- ID`); take them out by hand",
            crate::known_gaps::FILE,
            if n == 1 { "" } else { "s" }
        )
    }));
    if args.strict {
        notes.extend(unworded(ws, &scope));
    }
    let events: Vec<_> = ws.project().model.events.iter().collect();
    let empty = super::events::stale::empty(&ws.snapshot().world(), &events);
    notes.extend((empty.into_iter()).filter_map(|(f, n)| scope.contains(&f).then_some(n)));
    let hidden = if args.errors { warnings } else { 0 };
    if hidden > 0 {
        diagnostics.retain(|d| d.severity == Severity::Error);
    }
    let (diagnostics, summary) = if args.summary {
        (None, Some(summarise(diagnostics)))
    } else {
        (Some(diagnostics), None)
    };
    let stamp = super::stamp::if_asked(ws, args.stamp)?;
    Ok(CheckResult {
        ok: errors == 0 && !(args.strict && warnings > 0),
        files_scanned: ws.project().files_scanned,
        items: ws
            .project()
            .items
            .iter()
            .filter(|i| scope.contains(&i.file))
            .count(),
        obsolete: (ws.project().items.iter())
            .filter(|i| i.obsolete && scope.contains(&i.file))
            .count(),
        links: ws
            .project()
            .items
            .iter()
            .filter(|i| scope.contains(&i.file))
            .map(|i| i.links.len())
            .sum(),
        refs: ws
            .project()
            .refs
            .iter()
            .filter(|r| scope.contains(&r.file))
            .count(),
        errors,
        warnings,
        warnings_hidden: hidden,
        known_gaps: super::known_gaps::counts(ws, &scope),
        diagnostics,
        summary,
        fixed,
        scope: (!scope.is_all()).then(|| scope.labels().to_vec()),
        hint,
        notes,
        stamp,
    })
}
/// What `check` adds when links are suspect: a suspect link shows the first step down from
/// a change, and the items linking to the item holding it may need a look too, named with
/// the command that lists them. Shared by `tyr check` and the terminal UI's Check view.
pub fn suspect_hint(diagnostics: &[Diagnostic]) -> Option<String> {
    let suspect: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|d| d.code == crate::diagnostic::Code::SuspectLink)
        .collect();
    let mut items: Vec<&str> = suspect.iter().filter_map(|d| d.item.as_deref()).collect();
    items.sort_unstable();
    items.dedup();
    let head = match suspect.len() {
        0 => return None,
        1 => "1 suspect link: items further down may need a look too".to_string(),
        n => format!("{n} suspect links: items further down may need a look too"),
    };
    Some(match items.as_slice() {
        [] => head,
        [one] => format!("{head} (`tyr trace {one} --down`)"),
        [first @ .., last] if first.len() < 3 => {
            format!(
                "{head} (`tyr trace KEY --down` for {}, {last})",
                first.join(", ")
            )
        }
        many => format!(
            "{head} (`tyr trace KEY --down`, for {} and {} more)",
            many[..3].join(", "),
            many.len() - 3
        ),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::api::Access;

    /// <tyr-item id="65f30c51-216d-46a6-8824-14bbfd078673" type="unittest">
    /// The hint after suspect links names up to three items whose trace to look at, and of
    /// more the first three and how many there are besides.
    /// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn suspect_hint_names_three_items() {
        let hint = |n: usize| {
            let all: Vec<Diagnostic> = (1..=n)
                .map(|i| Diagnostic {
                    item: Some(format!("SW-{i}")),
                    file: "a.md".into(),
                    line: i,
                    col: 1,
                    severity: Severity::Warning,
                    code: crate::diagnostic::Code::SuspectLink,
                    message: String::new(),
                })
                .collect();
            let text = suspect_hint(&all).unwrap_or_default();
            text.split_once(" (").map_or("", |(_, t)| t).to_string()
        };
        assert_eq!(hint(0), "");
        assert_eq!(hint(1), "`tyr trace SW-1 --down`)");
        assert_eq!(hint(2), "`tyr trace KEY --down` for SW-1, SW-2)");
        assert_eq!(hint(3), "`tyr trace KEY --down` for SW-1, SW-2, SW-3)");
        assert_eq!(
            hint(5),
            "`tyr trace KEY --down`, for SW-1, SW-2, SW-3 and 2 more)"
        );
    }

    /// `name_items` as it was: each diagnostic looked up among every item.
    fn name_items_quadratic(ws: &Workspace, diagnostics: &mut [Diagnostic]) {
        let items = &ws.project().items;
        for d in diagnostics.iter_mut().filter(|d| d.item.is_none()) {
            let found = items
                .iter()
                .enumerate()
                .filter(|(_, it)| it.file == d.file && it.line <= d.line && d.line <= it.end_line)
                .max_by_key(|(_, it)| it.line);
            if let Some((i, it)) = found {
                let s = ws.summary(i);
                let key = s.key.filter(|k| {
                    (ws.graph().unique_values.get(k)).is_none_or(|v| v.len() < 2)
                        || it.id.is_empty()
                });
                d.item = match (key, it.id.is_empty()) {
                    (Some(k), _) => Some(k),
                    (None, false) => Some(s.short_id),
                    (None, true) if s.title.is_empty() => None,
                    (None, true) if s.title.chars().count() > 40 => Some(format!(
                        "\"{}…\"",
                        s.title.chars().take(39).collect::<String>().trim_end()
                    )),
                    (None, true) => Some(format!("\"{}\"", s.title)),
                };
            }
        }
    }

    /// <tyr-item id="2888e084-f45a-473c-b2f5-8066e6dcb6bf" type="unittest">
    /// A diagnostic is named by the item it is in, looked up among its file's items only
    /// (by bisection on their lines), as it was named by a look among all items: on every
    /// line of a file with two items starting on one line (the later named), an item read
    /// into one missing its closing tag, and an item without an id, and on every line of
    /// the brake example.
    /// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_are_named_as_before() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        let text = concat!(
            "# A\n\n",
            "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\">One.</tyr-item> ",
            "<tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"req\">Two.</tyr-item>\n\n",
            "<tyr-item id=\"44444444-4444-4444-8444-444444444444\" type=\"req\">\n",
            "Outer, not closed.\n\n",
            "<tyr-item id=\"33333333-3333-4333-8333-333333333333\" type=\"req\">\n",
            "Inner <tyr-ref target=\"nope\"/>.\n",
            "</tyr-item>\n\n",
            "<tyr-item type=\"req\">\n### Untitled one\n</tyr-item>\n",
        );
        std::fs::write(d.path().join("a.md"), text).unwrap();
        std::fs::write(d.path().join("b.md"), text.replace("1111", "5555")).unwrap();
        let brake = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake");
        for root in [d.path(), brake.as_path()] {
            let ws = Workspace::open(root, Access::ReadOnly).unwrap();
            let p = ws.project();
            let mut diags = crate::check::check(&ws.snapshot().world());
            for f in p.documents() {
                let lines = std::fs::read_to_string(p.model.root.join(f))
                    .unwrap()
                    .lines()
                    .count();
                for line in 0..=lines + 1 {
                    diags.push(Diagnostic {
                        file: f.to_string(),
                        line,
                        col: 1,
                        severity: Severity::Warning,
                        code: crate::diagnostic::Code::Placeholder,
                        message: String::new(),
                        item: None,
                    });
                }
            }
            let mut old = diags.clone();
            name_items_quadratic(&ws, &mut old);
            name_items(ws.snapshot(), &mut diags);
            let names = |v: &[Diagnostic]| -> Vec<(String, usize, Option<String>)> {
                v.iter()
                    .map(|d| (d.file.clone(), d.line, d.item.clone()))
                    .collect()
            };
            assert_eq!(names(&diags), names(&old));
            if root == d.path() {
                // The tie: the later of the two items on line 3.
                let at = |l: usize| diags.iter().find(|d| d.file == "a.md" && d.line == l);
                assert_eq!(at(3).unwrap().item.as_deref(), Some("22222222"));
                // The item missing its closing tag holds the next one.
                assert_eq!(at(9).unwrap().item.as_deref(), Some("44444444"));
                assert_eq!(at(14).unwrap().item.as_deref(), Some("\"Untitled one\""));
            }
        }
    }

    /// <tyr-item id="b9999d34-133f-44cf-82ef-fce6c48eca65" type="unittest">
    /// Naming the item of a diagnostic on every item of one file of 8,000 items takes less
    /// than 64 times the steps and allocations of one of 500 (quadratic: 256 times): each
    /// is found by bisection, not by a look at every item of the file.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn naming_items_grows_linearly() {
        let setup = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
            let text: String = (0..n)
                .map(|k| format!("<tyr-item id=\"{k:08x}-1111-4111-8111-111111111111\" type=\"req\">\nItem {k}.\n</tyr-item>\n\n"))
                .collect();
            std::fs::write(d.path().join("a.md"), text).unwrap();
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let diags: Vec<Diagnostic> = (ws.project().items.iter())
                .map(|it| Diagnostic {
                    file: "a.md".into(),
                    line: it.line + 1,
                    col: 1,
                    severity: Severity::Warning,
                    code: crate::diagnostic::Code::Placeholder,
                    message: String::new(),
                    item: None,
                })
                .collect();
            assert_eq!(diags.len(), n);
            (d, ws, diags)
        };
        let (small, large) = (setup(500), setup(8000));
        let name = |(_, ws, diags): &(tempfile::TempDir, Workspace, Vec<Diagnostic>)| {
            let mut diags = diags.clone();
            name_items(ws.snapshot(), &mut diags);
            assert!(diags.iter().all(|d| d.item.is_some()));
        };
        let g = crate::growth::growth(500, || name(&small), || name(&large));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }

    /// `diagnostics` as it was, without the snapshot's check: a check of its own each call.
    fn diagnostics_fresh(
        ws: &Workspace,
        scope: &Scope,
        strict: bool,
        require_externals: bool,
    ) -> Vec<Diagnostic> {
        let mut diagnostics = crate::check::check(&ws.snapshot().world());
        if require_externals {
            for d in &mut diagnostics {
                if is_external(d.code) {
                    d.severity = Severity::Error;
                }
            }
        }
        if strict {
            for d in &mut diagnostics {
                if d.code == crate::diagnostic::Code::Placeholder {
                    d.severity = Severity::Error;
                }
            }
            diagnostics.extend(crate::check::strict(ws.project()));
            crate::diagnostic::sort_diagnostics(&mut diagnostics);
        }
        let model = &ws.project().model;
        let model_file = model.rel_path(&model.model_path);
        diagnostics.retain(|d| scope.contains(&d.file) || d.file == model_file);
        name_items_quadratic(ws, &mut diagnostics);
        diagnostics.extend(no_items(ws.project(), scope));
        crate::diagnostic::sort_diagnostics(&mut diagnostics);
        diagnostics
    }

    /// Every flag pair and three scopes (all, one file, one directory) of `ws`, compared
    /// with a check of a fresh workspace of its own; how many diagnostics in all.
    pub(crate) fn assert_as_fresh(ws: &Workspace, what: &str) -> usize {
        let root = ws.project().model.root.clone();
        let fresh = Workspace::open_with(&root, Access::ReadOnly, ws.locations().clone()).unwrap();
        let file = ws.project().documents().find(|f| f.contains('/'));
        let mut scopes = vec![Vec::new()];
        if let Some(f) = file {
            scopes.push(vec![f.to_string()]);
            scopes.push(vec![f.rsplit_once('/').unwrap().0.to_string()]);
        }
        for paths in &scopes {
            let scope = Scope::resolve(ws, paths).unwrap();
            for (strict, ext) in [(false, false), (true, false), (false, true), (true, true)] {
                assert_eq!(
                    diagnostics(ws, &scope, strict, ext),
                    diagnostics_fresh(&fresh, &scope, strict, ext),
                    "{what}: {paths:?} strict {strict} require_externals {ext}"
                );
            }
        }
        diagnostics(ws, &Scope::resolve(ws, &[]).unwrap(), true, true).len()
    }

    /// The brake example edited into problems of every kind its model allows.
    pub(crate) fn broken_brake() -> (tempfile::TempDir, std::path::PathBuf) {
        let (d, root) = crate::disk::tests::brake();
        let sys = root.join("requirements/system/brake.md");
        let t = std::fs::read_to_string(&sys).unwrap();
        // A reviewed target's text changed: the links to it are suspect.
        let t = t.replacen("apply the brakes when", "apply the brakes at once when", 1);
        std::fs::write(&sys, t).unwrap();
        let sw = root.join("requirements/software/brake-sw.md");
        let t = std::fs::read_to_string(&sw).unwrap();
        std::fs::write(
            &sw,
            t.replacen("status=\"", "latency_ms=\"-3\" status=\"", 1),
        )
        .unwrap();
        let broken = concat!(
            "# Broken\n\n",
            "<tyr-item type=\"sys_req\" asil=\"D\">\n\n### No id\n\nTODO: describe the sys_req.\n\n",
            "<tyr-field name=\"key\">SYS-BRK-1</tyr-field>\n</tyr-item>\n\n",
            "<tyr-item id=\"not-a-uuid\" type=\"sys_req\" asil=\"X\" color=\"red\">\n\n",
            "### Bad\n\nIt names <tyr-ref target=\"SYS-NOPE-9\"/> and ",
            "<tyr-ref target=\"SYS-BRK-2\">old text</tyr-ref>, and SYS-BRK-2 plainly.\n\n",
            "<tyr-link type=\"refines\" target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n",
            "<tyr-link type=\"bogus\" target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n",
            "<tyr-link type=\"satisfies\" target=\"00000000-0000-4000-8000-000000000000\"/>\n",
            "<tyr-link type=\"relates\" target=\"SYS-BRK-2\"/>\n",
            "</tyr-item>\n\n",
            "<tyr-item id=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\" type=\"sys_req\" asil=\"A\">\n\n",
            "### Twice\n\n<tyr-field name=\"key\">SYS-BRK-90</tyr-field>\n</tyr-item>\n\n",
            "<tyr-item id=\"37e0304a-51db-4cfa-80bf-0c1ce641942a\" type=\"ghost\">\n\n",
            "### Ghost\n\n<tyr-link type=\"relates\" target=\"de14b8ba-a924-47ee-80e1-5624fe985f2a\"/>\n",
            "</tyr-item>\n\n",
            "<tyr-item id=\"de14b8ba-a924-47ee-80e1-5624fe985f2a\" type=\"note\" obsolete=\"maybe\">\n\n",
            "### Loop\n\n<tyr-link type=\"relates\" target=\"de14b8ba-a924-47ee-80e1-5624fe985f2a\"/>\n",
            "</tyr-item>\n\n",
            "<tyr-list>\n<tyr-query q='type == \"sys_req\"' sort=\"key\"/>\n</tyr-list>\n\n",
            "<tyr-table columns=\"key, title\">\n<tyr-query q='type == \"sw_req\"'/>\n</tyr-table>\n\n",
            "<tyr-list>\n<tyr-query q='bogus_var == 1'/>\n</tyr-list>\n",
        );
        std::fs::write(root.join("requirements/system/broken.md"), broken).unwrap();
        (d, root)
    }

    /// <tyr-item id="37e0304a-51db-4cfa-80bf-0c1ce641942a" type="unittest">
    /// One snapshot is checked once: a write's findings before and after, a document's
    /// findings, those around an item, `check` with any options and `diagnostics` with each
    /// scope and option all read the snapshot's check, a clone of the workspace too; a new
    /// snapshot is checked again.
    /// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_snapshot_is_checked_once() {
        let (_d, root) = broken_brake();
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap();
        let root = ws.project().model.root.clone();
        let runs = || crate::check::runs(&root);
        let before = runs();
        let id = ws.project().items[0].id.clone();
        ws.findings(&[&id], true, true).unwrap();
        ws.findings(&[&id], false, false).unwrap();
        let (ids, files) = ws.neighbours(0);
        ws.findings_around(&ids, &files).unwrap();
        crate::api::set::doc_findings(&ws, "requirements/system/brake.md").unwrap();
        for strict in [false, true] {
            for paths in [vec![], vec!["requirements/system".to_string()]] {
                let args = CheckArgs {
                    strict,
                    paths,
                    require_externals: strict,
                    ..CheckArgs::default()
                };
                run(&mut ws.clone(), &args).unwrap();
            }
        }
        for paths in [vec![], vec!["requirements".to_string()]] {
            let scope = Scope::resolve(&ws, &paths).unwrap();
            for (strict, ext) in [(false, false), (true, false), (false, true), (true, true)] {
                diagnostics(&ws.clone(), &scope, strict, ext);
            }
        }
        assert_eq!(runs() - before, 1);
        ws.refresh().unwrap();
        ws.findings(&[&id], true, true).unwrap();
        crate::api::set::doc_findings(&ws, "requirements/system/brake.md").unwrap();
        assert_eq!(runs() - before, 2);
    }

    /// <tyr-item id="de14b8ba-a924-47ee-80e1-5624fe985f2a" type="unittest">
    /// The check a snapshot keeps gives what a check of a fresh workspace gives, field by
    /// field, with and without the wording checks and required externals, over the whole
    /// project, one file and one directory: for each example, the repository itself and
    /// the brake example edited into problems of many kinds.
    /// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_kept_check_is_a_fresh_one() {
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for p in [
            "examples/brake",
            "examples/tractor",
            "examples/markdown",
            ".",
        ] {
            let ws = Workspace::open(&top.join(p), Access::ReadOnly).unwrap();
            assert_as_fresh(&ws, p);
        }
        let (_d, root) = broken_brake();
        let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
        let n = assert_as_fresh(&ws, "broken brake");
        let diags = diagnostics(&ws, &Scope::resolve(&ws, &[]).unwrap(), true, true);
        let mut codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
        codes.sort();
        codes.dedup();
        assert!(n >= 30 && codes.len() >= 20, "{n} diagnostics: {codes:?}");
    }

    /// <tyr-item id="58a5b75d-ef21-45ce-b5a9-7c0e07e49cc2" type="unittest">
    /// The same files give byte-identical `check`, `coverage` and `info` reports (timings
    /// apart), with the walk on one thread and on eight, three times each: the examples
    /// and three cases of `validation/cases`.
    /// <tyr-link type="verifies" target="0403e48c-a1ae-4bfe-bdfe-5a4568555461"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_same_files_give_the_same_report() {
        let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cases = crate::api::cases::cases_dir();
        let projects = [
            (top.join("examples/brake"), vec![]),
            (top.join("examples/tractor"), vec![]),
            (top.join("examples/markdown"), vec![]),
            (cases.join("not-utf8"), vec![]),
            (cases.join("wording"), vec!["--strict".to_string()]),
            (cases.join("coverage-external-subject"), vec![]),
        ];
        for (dir, args) in &projects {
            let mut reports = Vec::new();
            for threads in [1, 8, 1, 8, 1, 8] {
                crate::store::WALK_THREADS.set(threads);
                let r = crate::api::cases::report(dir, args);
                reports.push((threads, serde_json::to_string(&r).unwrap()));
            }
            crate::store::WALK_THREADS.set(0);
            for (threads, r) in &reports[1..] {
                assert!(
                    *r == reports[0].1,
                    "{} on {threads} threads differs:\n{r}\n{}",
                    dir.display(),
                    reports[0].1
                );
            }
        }
    }

    /// <tyr-item id="7a3e5c91-4d2b-4f68-9b1e-0c6f8a2d4e57" type="unittest">
    /// A link into an external project that a selection item selects from, to an item no
    /// selection item selects, is a `link-outside-selection` warning naming the link type,
    /// the target, the selection items and their type; a link to a selected item, into an
    /// external no selection selects from, from an obsolete item, and into an unavailable
    /// external is not.
    /// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn link_outside_selection() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let id = |n: u8| format!("{n:08x}-0000-4000-8000-0000000000d0");
        let item = |n: u8, ty: &str, attrs: &str, body: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"{ty}\"{attrs}>\nX{n}\n{body}</tyr-item>\n\n",
                id(n)
            )
        };
        for (p, pid, ty) in [("ext", "demo/ext", "req"), ("lib", "demo/lib", "rule")] {
            std::fs::create_dir_all(top.join(p)).unwrap();
            std::fs::write(
                top.join(p).join("tyr-model.yaml"),
                format!("id: {pid}\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: {ty}\n    fields: [{{name: key, type: string, unique: true}}]\n"),
            )
            .unwrap();
        }
        let (ext, lib) = (top.join("ext"), top.join("lib"));
        std::fs::write(
            ext.join("e.md"),
            item(1, "req", " key=\"PRD-1\"", "") + &item(2, "req", " key=\"PRD-2\"", ""),
        )
        .unwrap();
        std::fs::write(lib.join("l.md"), item(3, "rule", " key=\"L-1\"", "")).unwrap();
        let dir = top.join("main");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("tyr-model.yaml"),
            concat!(
                "id: demo/main\n",
                "files:\n  - {name: markdown, tags: hidden}\n",
                "externals:\n  - {id: demo/ext, path: ../ext, readonly: true}\n",
                "  - {id: demo/lib, path: ../lib, readonly: true}\n",
                "  - {id: demo/gone, path: ../gone, readonly: true}\n",
                "items:\n  - name: need\n    fields: [{name: key, type: string, unique: true}]\n",
                "  - name: scope\n    selection: true\n    fields: [{name: key, type: string, unique: true}]\n",
                "links:\n  - {name: allocates, from: need, to: ['demo/ext:req', 'demo/lib:rule', 'demo/gone:*']}\n",
            ),
        )
        .unwrap();
        let link = |p: &str, n: u8| {
            format!(
                "<tyr-link type=\"allocates\" project=\"{p}\" target=\"{}\"/>\n",
                id(n)
            )
        };
        let text = [
            item(
                0x10,
                "scope",
                " key=\"SCOPE-1\"",
                &format!(
                    "<tyr-list>\n<tyr-ref project=\"demo/ext\" target=\"{}\"/>\n</tyr-list>\n",
                    id(1)
                ),
            ),
            item(0x11, "need", " key=\"N-1\"", &link("demo/ext", 1)),
            item(0x12, "need", " key=\"N-2\"", &link("demo/ext", 2)),
            item(
                0x13,
                "need",
                " key=\"N-3\" obsolete=\"true\"",
                &link("demo/ext", 2),
            ),
            item(0x14, "need", " key=\"N-4\"", &link("demo/lib", 3)),
            item(0x15, "need", " key=\"N-5\"", &link("demo/gone", 9)),
        ]
        .concat();
        std::fs::write(dir.join("m.md"), text).unwrap();
        let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let r = run(&mut ws, &CheckArgs::default()).unwrap();
        let found: Vec<(Option<&str>, &str)> = (r.diagnostics.iter().flatten())
            .filter(|d| d.code == crate::diagnostic::Code::LinkOutsideSelection)
            .map(|d| (d.item.as_deref(), d.message.as_str()))
            .collect();
        assert_eq!(
            found,
            [(
                Some("N-2"),
                "link 'allocates' to demo/ext:PRD-2, which no selection of this project includes (selections from demo/ext: SCOPE-1); select it in a `scope` item, or link to an item they select"
            )]
        );
        assert!(
            (r.diagnostics.iter().flatten())
                .any(|d| d.code == crate::diagnostic::Code::ExternalUnavailable),
            "demo/gone is not available"
        );
    }

    /// <tyr-item id="5b8e1d74-a2c6-4f39-8d05-7c1f3e9b6a42" type="unittest">
    /// What the selections are about is worked out once for a check: with 16 times as many links
    /// into a product and as many selected items, and with 16 more listed projects that no
    /// selection asks, the work grows as the links do.
    /// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_into_a_selection_grow_with_the_links() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let id = |k: usize, n: usize| format!("{k:04x}{n:04x}-0000-4000-8000-0000000000d1");
        let make = |n: usize, others: usize| {
            let top = top.join(n.to_string());
            let mut externals = String::new();
            for k in 0..=others {
                let dir = top.join(format!("p{k}"));
                std::fs::create_dir_all(&dir).unwrap();
                let model = format!(
                    "id: demo/p{k}\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n"
                );
                std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
                let items: String = (0..n)
                    .map(|i| {
                        format!(
                            "<tyr-item id=\"{}\" type=\"req\">\nR{i}\n</tyr-item>\n\n",
                            id(k, i)
                        )
                    })
                    .collect();
                std::fs::write(dir.join("r.md"), items).unwrap();
                externals += &format!("  - {{id: demo/p{k}, path: ../p{k}, readonly: true}}\n");
            }
            let dir = top.join("main");
            std::fs::create_dir_all(&dir).unwrap();
            let model = format!(
                "id: demo/main\nfiles:\n  - {{name: markdown, tags: hidden}}\nexternals:\n{externals}items:\n  - name: need\n  - {{name: scope, selection: true}}\nlinks:\n  - {{name: allocates, from: need, to: 'demo/p0:req'}}\n"
            );
            std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
            let mut text = format!(
                "<tyr-item id=\"{}\" type=\"scope\">\nPart\n\n<tyr-list>\n<tyr-query project=\"demo/p0\" q='title != \"R0\"'/>\n</tyr-list>\n</tyr-item>\n\n",
                id(0xfffe, 0)
            );
            for i in 0..n {
                text += &format!(
                    "<tyr-item id=\"{}\" type=\"need\">\nN{i}\n<tyr-link type=\"allocates\" project=\"demo/p0\" target=\"{}\"/>\n</tyr-item>\n\n",
                    id(0xffff, i),
                    id(0, i)
                );
            }
            std::fs::write(dir.join("m.md"), text).unwrap();
            Workspace::open(&dir, Access::ReadOnly).unwrap()
        };
        let (small, large) = (make(20, 1), make(320, 16));
        let check = |ws: &Workspace| {
            let found = crate::check::check_known(&ws.snapshot().world()).0;
            let outside = crate::diagnostic::Code::LinkOutsideSelection;
            assert_eq!(found.iter().filter(|d| d.code == outside).count(), 1);
        };
        let g = crate::growth::growth(19, || check(&small), || check(&large));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
