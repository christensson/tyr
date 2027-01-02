//! `tyr check`: validate every item against the model.

use crate::Result;
use serde::{Deserialize, Serialize};

use super::Workspace;
use super::scope::Scope;
use crate::diagnostic::{Diagnostic, Severity};

mod fix;
pub(in crate::api) use fix::Reviews;
pub(super) mod in_code;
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
    /// Only diagnostics in these files, directories or globs (mistakes of model and known gaps always).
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
    /// Those, each with the reason it was accepted for: `R-4 (bench comes in May)`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub closed: Vec<String>,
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
    /// Without `strict`: how many findings it would add, on which the check does not fail.
    #[serde(skip_serializing_if = "is_zero")]
    pub only_strict: usize,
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
    /// With `fix`: the files left, with why: not to be written, saved meanwhile, not fixed.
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
/// project an error. Problems of the model and of the list of known gaps itself are kept whatever
/// the scope; what the list says of an item only with its file. From the
/// snapshot's check, computed once ([`Checked`]), but for the conflicts in code ([`in_code`]).
pub fn diagnostics(
    ws: &Workspace,
    scope: &Scope,
    strict: bool,
    require_externals: bool,
) -> Vec<crate::diagnostic::Diagnostic> {
    let snap = ws.snapshot();
    let model = &snap.project.model;
    let model_file = model.rel_path(&model.model_path);
    let world = snap.world();
    let mut diagnostics: Vec<Diagnostic> = (snap.checked().get(snap, strict).iter())
        .filter(|d| {
            // Of the list of known gaps, as of the model, which say what the check accepts, but
            // not what it says of items in other files.
            scope.contains(&d.file)
                || d.file == model_file
                || d.file == crate::known_gaps::FILE
                    && crate::known_gaps::told_within(&world, d, |file| scope.contains(file))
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
    let left = in_code::left(ws, scope);
    if !left.is_empty() {
        diagnostics.extend(left);
        crate::diagnostic::sort_diagnostics(&mut diagnostics);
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

pub fn run(ws: &mut Workspace, args: &CheckArgs) -> Result<CheckResult> {
    let scope = Scope::resolve(ws, &args.paths)?;
    let (fixed, mut notes) = match args.fix {
        true => fix::fix(ws, &scope)?,
        false => Default::default(),
    };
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

    if (diagnostics.iter()).any(|d| super::known_gaps::GAPS.contains(&d.code)) {
        let chosen = |r: crate::graph::ItemRef| match r.is_local() {
            true => scope.contains(&ws.item(r.item).file),
            false => scope.is_all(),
        };
        notes.extend(super::known_gaps::opened_again(ws, &chosen));
    }
    if args.strict {
        notes.extend(unworded(ws, &scope));
    }
    let events: Vec<_> = ws.project().model.events.iter().collect();
    let world = ws.snapshot().world();
    let mut selections = super::events::stale::empty(&world, &events);
    selections.extend(super::events::stale::unset(&world, &events));
    notes.extend((selections.into_iter()).filter_map(|(f, n)| scope.contains(&f).then_some(n)));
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
        // With `strict` they are among the errors.
        only_strict: match args.strict {
            true => 0,
            false => shown::count_only_strict(ws, &scope),
        },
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
        [one] => crate::hint!("{head} (`tyr trace {} --down`)", super::name_word(one)),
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
pub(crate) mod tests;
