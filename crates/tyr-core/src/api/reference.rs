//! `tyr ref`: write a `<tyr-ref>` into an item's text or a document's text, or items, a
//! `<tyr-query>` or both into a `<tyr-list>` or a `<tyr-table>`.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::edit::{RefHost, RefPlace, SectionTo, Side};
use crate::graph::ItemRef;
use crate::refs::Show;
use crate::{Result, bail};

mod all;
pub use all::AllWritten;

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RefArgs {
    /// An item, or a Markdown file for its text outside items.
    pub from: String,
    /// The items referred to (`PROJECT:ITEM` in another project).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub to: Vec<String>,
    /// `key` (default) or `key-title`: what each reference shows.
    #[serde(default)]
    pub show: Option<String>,
    /// The word that becomes the reference (default: `to`'s key).
    #[serde(default)]
    pub mention: Option<String>,
    /// Add the items to the last `<tyr-list>` in `from` (new at its end if none).
    #[serde(default)]
    pub list: bool,
    /// A CEL query whose items the list or `table` shows.
    #[serde(default)]
    pub query: Option<String>,
    /// With `query`: `key` or `file` (default) order.
    #[serde(default)]
    pub sort: Option<String>,
    /// With `query`: its first N items.
    #[serde(default)]
    pub limit: Option<usize>,
    /// With `query`: the external to query (default: this project).
    #[serde(default)]
    pub query_project: Option<String>,
    /// `from`'s `hash`: refused if it changed since.
    // Of a document, with `remove` and `line`: the `list_hash` of what is on that line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Like `list`, with a `<tyr-table>` (new one: `key, title`).
    #[serde(default)]
    pub table: bool,
    /// A new table's columns (implies `table`), as `list` `select` names them, or fields of its
    /// items' projects.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub columns: Vec<String>,
    /// A new list or table in a document: before this item or heading (default: at the end).
    #[serde(default)]
    pub before: Option<String>,
    /// Like `before`: after this item, or at the end of this heading's section.
    #[serde(default)]
    pub after: Option<String>,
    /// Remove references to `to` (with `line`: only in that list or table); `line` alone:
    /// that whole list or table.
    #[serde(default)]
    pub remove: bool,
    /// With `remove`: a line of the list or table (`doc` gives it). Else: the first such
    /// heading from there on.
    #[serde(default)]
    pub line: Option<usize>,
    /// Every item key typed in `from` (a file: in its items too) becomes a reference.
    #[serde(default)]
    pub all: bool,
    /// With `all`: write nothing, only say what it would do.
    #[serde(default)]
    pub check: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RefResult {
    /// The file written, project-relative, and the line of the first reference written.
    pub file: String,
    pub line: usize,
    /// The item the references are written in; left out for a document's text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<ItemSummary>,
    /// The items referred to, in order; those a list already named are left out, unless it
    /// named them all (`changed` false).
    pub to: Vec<ItemSummary>,
    /// Whether they were added to a list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub list: bool,
    /// Whether they were added to a table.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub table: bool,
    /// The query written, and how many items it finds now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<QueryWritten>,
    /// False when every item was in the list already, or with `all` no key stood there.
    pub changed: bool,
    /// Only looked at, as `check` asked: nothing was written.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    /// With `all`: what became references, and what was left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub all: Option<AllWritten>,
    /// With `remove`: how many references were removed, and how many lists and tables
    /// went whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed: Option<RefsRemoved>,
    /// `from` is decided as before (`done:`), with another text now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<super::still_decided::StillDecided>,
    /// What the write changed in the check: problems of `from` (the item, or the
    /// document) that are new, and text out of date.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// What `ref` with `remove` took out.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RefsRemoved {
    /// References removed (those of a list or table removed whole included).
    pub refs: usize,
    /// Lists and tables removed whole.
    pub lists: usize,
    /// With `line`: the list or table there, by its tag, line and query (`<tyr-table>`
    /// at line 12 (query `type == "sw_req"`)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<String>,
}

/// A query written by `ref`.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct QueryWritten {
    /// The query, as given.
    pub q: String,
    /// How many items it finds now (at most `limit`).
    pub found: usize,
    /// In a selection item that a rule reads: the items it leaves out for want of a value,
    /// though it reads as if it found them, as `check` notes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What `check` will note of the query `spec` in item `host`: [`QueryWritten::note`].
fn unset(ws: &Workspace, host: Option<usize>, spec: &crate::refs::QuerySpec) -> Option<String> {
    let snap = ws.snapshot();
    let w = snap.world();
    let host = host.filter(|&i| crate::refs::in_selection(&w, Some(i)))?;
    let k = match spec.project.as_deref() {
        Some(id) => w.index_of(id)?,
        None => 0,
    };
    super::events::stale::unset_by(&w, &ws.item(host).item_type, k, &spec.q)
}

/// How many items the query `q` over the external project `project` (else this one) finds for a
/// list in item `host` (in a document: None), or why it is refused there, as [`run`] refuses it
/// before it writes.
pub fn query_finds(
    ws: &Workspace,
    host: Option<usize>,
    project: Option<&str>,
    q: &str,
) -> Result<usize> {
    let project = project.unwrap_or_default();
    let spec = crate::refs::QuerySpec::from_attrs(vec![("q", q), ("project", project)])
        .map_err(|m| crate::err!(InvalidInput, "{m}"))?;
    finds(ws, host, q, &spec)
}

fn finds(
    ws: &Workspace,
    host: Option<usize>,
    q: &str,
    spec: &crate::refs::QuerySpec,
) -> Result<usize> {
    // In a selection item it may not call `selected` (ADR 0047).
    if let Some(t) = crate::refs::selection_calling_selected(ws.project(), host, q) {
        bail!(
            InvalidInput,
            "the query fails: {}",
            crate::refs::selection_refusal(t)
        );
    }
    let snap = ws.snapshot();
    let w = snap.world();
    // Nor ask for what cannot be there: `tyr check` would report it at once.
    if let Some(m) = crate::refs::refusal(&w, 0, spec) {
        bail!(InvalidInput, "the query fails: {m}");
    }
    match crate::refs::query_rows(&w, 0, spec) {
        Ok(rows) => Ok(rows.len()),
        Err(e) => bail!(InvalidInput, "the query fails: {}", e.message()),
    }
}

pub fn run(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    if args.all {
        return all::run(ws, args);
    }
    if args.check {
        bail!(InvalidInput, "`check` goes with `all`");
    }
    ws.require_write("write references")?;
    // The references, then what a list, query or table of them shows: all of it or none.
    ws.together(|ws| run_all(ws, args))
}

fn run_all(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    let (host, host_file) = host_of(ws, args)?;
    let before = findings_of(ws, host.as_deref(), &host_file)?;
    let was = (host.as_ref()).and_then(|id| Some(ws.item(ws.resolve(id).ok()?).clone()));
    let mut out = if args.remove {
        remove(ws, args)?
    } else {
        if args.line.is_some() && args.before.is_none() && args.after.is_none() {
            bail!(
                InvalidInput,
                "`line` goes with `remove` (the list or table to remove), or with a heading as `before` or `after`"
            );
        }
        write(ws, args)?
    };
    crate::edit::written();
    if out.changed {
        out.findings = super::new_findings(&before, findings_of(ws, host.as_deref(), &host_file)?);
        out.still = super::still_decided::of(ws, &was, &[]);
    }
    Ok(out)
}

/// The item `from` names (its id), or none for a document, and the file.
fn host_of(ws: &Workspace, args: &RefArgs) -> Result<(Option<String>, String)> {
    if crate::store::is_file(&ws.locate(&args.from)) {
        let (_, rel) = super::document::rel_file(ws, &args.from)?;
        return Ok((None, rel));
    }
    match ws.resolve_own(&args.from, "write references in") {
        Ok(i) => Ok((Some(ws.item(i).id.clone()), ws.item(i).file.clone())),
        // `write` and `remove` say why.
        Err(_) => Ok((None, String::new())),
    }
}

/// What the check says about the item `id`, else about the document `file`.
fn findings_of(ws: &Workspace, id: Option<&str>, file: &str) -> Result<Vec<String>> {
    match id {
        Some(id) => ws.findings(&[id], true, true),
        None if file.is_empty() => Ok(Vec::new()),
        None => super::set::doc_findings(ws, file),
    }
}

/// The line on which the list or table with this `hash`, shown on `line` of the document `rel`
/// (at `path`), stands now, as the file holds it: that line, or where the only one that reads so
/// moved to. Refused when it was changed, and when several read so elsewhere: which of them was
/// shown on that line is not known any more.
fn line_now(
    ws: &Workspace,
    path: &std::path::Path,
    rel: &str,
    line: usize,
    hash: &str,
) -> Result<usize> {
    let text = crate::scan::read_text(path)?;
    let file = text.and_then(|t| crate::scan::scan_text(&ws.project().model, path, rel, &t));
    let lists = file.map(|f| f.lists).unwrap_or_default();
    let same: Vec<_> = lists
        .iter()
        .filter(|l| l.item.is_none() && l.hash == hash)
        .collect();
    if same.iter().any(|l| (l.line..=l.end_line).contains(&line)) {
        return Ok(line);
    }
    match same[..] {
        [l] => Ok(l.line),
        [] => bail!(
            Conflict,
            "the list or table on line {line} of {rel} was changed meanwhile: nothing written"
        ),
        _ => bail!(
            Conflict,
            "{}",
            crate::hint!(
                "the list or table on line {line} of {rel} moved, and {} there read the same: nothing written, since it is not known which was meant (`tyr ref {} --remove --line N` removes the one on line N)",
                same.len(),
                super::command_word(rel)
            )
        ),
    }
}

/// `ref` with `remove`: the references to `to` (with `line`, in that list or table only),
/// or the list or table on `line`.
fn remove(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    let mut args = std::borrow::Cow::Borrowed(args);
    if args.to.is_empty() && args.line.is_none() {
        bail!(
            InvalidInput,
            "say what to remove: the items referred to (`tyr ref FROM --remove TO`) or a list or table by its line (`tyr ref FROM --remove --line N`)"
        );
    }
    if args.query.is_some()
        || args.list
        || args.table
        || !args.columns.is_empty()
        || args.mention.is_some()
        || args.show.is_some()
        || args.before.is_some()
        || args.after.is_some()
    {
        bail!(
            InvalidInput,
            "`remove` takes `to` or `line` only; write a reference without `remove`"
        );
    }
    let as_file = ws.locate(&args.from);
    let (path, rel, host_item) = if crate::store::is_file(&as_file) {
        let (path, rel) = super::document::rel_file(ws, &args.from)?;
        if let Some(hash) = args.expected.as_deref().filter(|h| !h.is_empty()) {
            let Some(line) = args.line else {
                bail!(
                    InvalidInput,
                    "`expected` is the `list_hash` of one list or table of {rel}: say on which `line` it is"
                );
            };
            let line = line_now(ws, &path, &rel, line, hash)?;
            args.to_mut().line = Some(line);
        }
        (path, rel, None)
    } else {
        let i = ws.resolve_own(&args.from, "remove references from")?;
        ws.check_expected(i, args.expected.as_deref())?;
        let it = ws.item(i);
        (it.path.clone(), it.file.clone(), Some(i))
    };
    let mut targets: Vec<(String, Option<String>)> = Vec::new();
    let mut to = Vec::new();
    for t in &args.to {
        let r = match ws.resolve_named(t) {
            Ok(r) => r,
            // A target no item has (a dangling reference): taken as written, when a
            // reference in `from` names it so.
            Err(e) => {
                let canon = crate::scan::canonical_id(t);
                let p = ws.project();
                let written = p.refs.iter().find(|r| {
                    r.file == rel && r.item == host_item && (r.target == canon || r.target == *t)
                });
                let Some(written) = written else {
                    return Err(e);
                };
                targets.push((written.target.clone(), None));
                to.push(ItemSummary::missing(
                    &written.target,
                    written.project.clone(),
                ));
                continue;
            }
        };
        let snap = ws.snapshot();
        let w = snap.world();
        let m = w.member(r.project).expect("a resolved item");
        targets.push((
            w.item(r).id.clone(),
            crate::graph::item_key(m.project, w.item(r)),
        ));
        to.push(ws.summary_ref(r));
    }
    let host_id = host_item.map(|i| ws.item(i).id.clone());
    let host = match &host_id {
        Some(id) => RefHost::Item(id),
        None => RefHost::Document,
    };
    // The list or table `line` names, said in the answer: which one was touched.
    let block = args.line.and_then(|n| {
        let p = ws.project();
        let (li, l) = p
            .lists
            .iter()
            .enumerate()
            .filter(|(_, l)| l.file == rel && l.line <= n && n <= l.end_line)
            .max_by_key(|(_, l)| l.line)?;
        let tag = if l.columns.is_some() {
            "<tyr-table>"
        } else {
            "<tyr-list>"
        };
        let query = p
            .queries
            .iter()
            .find(|q| q.list == li)
            .map(|q| format!(" (query `{}`)", q.spec.q))
            .unwrap_or_default();
        Some(format!("{tag} at line {}{query}", l.line))
    });
    let what = match (args.line, targets.is_empty()) {
        (Some(n), true) => crate::edit::RefRemove::Block(n),
        (line, _) => crate::edit::RefRemove::Targets(&targets, line),
    };
    let model = ws.project().model.clone();
    let removed = crate::edit::remove_refs(&model, &path, host, what).map_err(|e| {
        if e.kind == crate::ErrorKind::NotFound && !args.to.is_empty() && args.line.is_none() {
            crate::err!(
                NotFound,
                "{}",
                crate::hint!(
                    "{} has no reference to {} (`tyr show {}` lists what refers to it)",
                    args.from,
                    args.to.join(", "),
                    super::name_word(&args.to[0])
                )
            )
        } else {
            e
        }
    })?;
    ws.refresh_written()?;
    // A table that lost a row: its rows written again.
    if let Some(list) = crate::refs::table_fixes(&ws.snapshot().world()).get(&rel) {
        let mine: Vec<_> = list
            .iter()
            .filter(|f| {
                let l = &ws
                    .project()
                    .lists
                    .iter()
                    .filter(|l| l.file == rel)
                    .nth(f.nth);
                l.is_some_and(|l| l.item == host_item)
            })
            .cloned()
            .collect();
        if !mine.is_empty() {
            crate::edit::update_tables(&model, &path, &mine)?;
            ws.refresh_written()?;
        }
    }
    Ok(RefResult {
        file: rel,
        line: removed.line,
        from: host_item.map(|i| ws.summary(i)),
        to,
        list: false,
        table: false,
        query: None,
        changed: true,
        checked: false,
        all: None,
        removed: Some(RefsRemoved {
            refs: removed.refs,
            lists: removed.blocks,
            block,
        }),
        still: None,
        findings: Vec::new(),
    })
}

/// The place `from` names, asked for its `expected`: the file, its project-relative path and,
/// unless it is a document, the item.
fn place_of(ws: &Workspace, args: &RefArgs) -> Result<(std::path::PathBuf, String, Option<usize>)> {
    // Where: an existing file is a document, else an item of this project.
    let as_file = ws.locate(&args.from);
    Ok(if crate::store::is_file(&as_file) {
        let (path, rel) = super::document::rel_file(ws, &args.from)?;
        ws.expected_of_document(&rel, args.expected.as_deref())?;
        (path, rel, None)
    } else {
        let looks_like_a_file = args.from.contains('/') || args.from.ends_with(".md");
        let i = match ws.resolve_own(&args.from, "write references in") {
            Err(e) if e.kind == crate::ErrorKind::NotFound && looks_like_a_file => bail!(
                NotFound,
                "{}",
                crate::hint!(
                    "no item and no file '{}'; start a document with `tyr doc {} --add TITLE`",
                    args.from,
                    super::name_word(&args.from)
                )
            ),
            r => r?,
        };
        ws.check_expected(i, args.expected.as_deref())?;
        let it = ws.item(i);
        (it.path.clone(), it.file.clone(), Some(i))
    })
}

/// `ref` without `remove`: write references, a list or a table.
fn write(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    let show = match args.show.as_deref() {
        None => Show::Key,
        Some(s) => Show::parse(s).ok_or_else(|| {
            crate::err!(
                InvalidInput,
                "unknown show '{s}' (use one of: {})",
                Show::NAMES.join(", ")
            )
        })?,
    };
    let table = args.table || !args.columns.is_empty();
    let list = args.list || (args.query.is_some() && !table);
    if args.to.is_empty() && args.query.is_none() {
        bail!(InvalidInput, "give the item to refer to, or a query");
    }
    if args.list && table {
        bail!(
            InvalidInput,
            "give `list` to add to a list or `table` (or `columns`) to add to a table, not both"
        );
    }
    if args.mention.is_some() && (list || table) {
        bail!(
            InvalidInput,
            "give `mention` to turn a mention into a reference, or add to a list or table, not both"
        );
    }
    if !list && !table && args.to.len() > 1 {
        bail!(
            InvalidInput,
            "a mention becomes one reference; give one item, or `list` to list several"
        );
    }
    if args.query.is_none()
        && (args.sort.is_some() || args.limit.is_some() || args.query_project.is_some())
    {
        bail!(
            InvalidInput,
            "`sort`, `limit` and `query_project` shape a query; give `query` too"
        );
    }
    if let Some(s) = &args.sort
        && !["file", "key"].contains(&s.as_str())
    {
        bail!(InvalidInput, "unknown sort '{s}' (use file or key)");
    }
    if args.limit == Some(0) {
        bail!(InvalidInput, "`limit` takes a number above 0");
    }
    let columns: Vec<String> = args
        .columns
        .iter()
        .flat_map(|c| c.split(','))
        .map(|c| c.trim().to_string())
        .filter(|c| !c.is_empty())
        .collect();
    if !args.columns.is_empty() && columns.is_empty() {
        bail!(InvalidInput, "{}", crate::refs::NO_COLUMNS);
    }
    let (path, rel, host_item) = place_of(ws, args)?;
    // Where a new list or table goes in a document.
    let placement = match (&args.before, &args.after) {
        (Some(_), Some(_)) => bail!(InvalidInput, "give `before` or `after`, not both"),
        (None, None) => SectionTo::End,
        _ if host_item.is_some() => bail!(
            InvalidInput,
            "`before` and `after` place a list or table in a document (`from` a file); in an item it goes at the end of its text"
        ),
        _ if !(list || table) => bail!(
            InvalidInput,
            "`before` and `after` place a new list or table (`list`, `query` or `columns`); a mention becomes a reference where it stands"
        ),
        (Some(r), None) | (None, Some(r)) => {
            let after = args.after.is_some();
            match ws.resolve_own(r, "place a list next to") {
                Ok(_) if args.line.is_some() => bail!(
                    InvalidInput,
                    "`line` tells equal headings apart, and '{r}' is an item"
                ),
                Ok(i) if ws.item(i).path == path => SectionTo::Item {
                    id: ws.item(i).id.clone(),
                    after,
                },
                Ok(i) => bail!(
                    InvalidInput,
                    "item {} is in {}, not in {rel}",
                    crate::refs::name(ws.project(), ws.item(i)),
                    ws.item(i).file
                ),
                Err(_) => SectionTo::Heading {
                    text: r.clone(),
                    side: if after { Side::After } else { Side::Before },
                    line: args.line,
                },
            }
        }
    };
    let snap = ws.snapshot();
    let w = snap.world();
    let mut targets: Vec<ItemRef> = Vec::new();
    for t in &args.to {
        let r = ws.resolve_target(t)?;
        if !targets.contains(&r) {
            targets.push(r);
        }
    }
    let given: Vec<ItemSummary> = targets.iter().map(|&t| ws.summary_ref(t)).collect();
    // A list (or table) keeps each item once: those it names or its queries find are left
    // out. The one written to is the host's last of its kind; a new table (`columns`) has
    // none yet.
    if (list || table) && columns.is_empty() && placement == SectionTo::End {
        let p = ws.project();
        let into = p
            .lists
            .iter()
            .rposition(|l| l.file == rel && l.item == host_item && l.columns.is_some() == table);
        if let Some(li) = into {
            let listed: Vec<ItemRef> = crate::refs::table_rows(&w, 0, li)
                .into_iter()
                .filter_map(|r| match r {
                    crate::refs::Row::Item(t) => Some(t),
                    crate::refs::Row::Broken(_) => None,
                })
                .collect();
            targets.retain(|t| !listed.contains(t));
        }
    }
    let summaries: Vec<ItemSummary> = targets.iter().map(|&t| ws.summary_ref(t)).collect();
    let from = host_item.map(|i| ws.summary(i));
    let mut query_project = None;
    // The query, checked before anything is written.
    let query = match &args.query {
        None => None,
        Some(q) => {
            let mut attrs = vec![("q", q.as_str())];
            if let Some(s) = &args.sort {
                attrs.push(("sort", s));
            }
            // The project it queries, by its whole id: an external of this one.
            let project = match args.query_project.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(name) => {
                    let known = || {
                        (ws.project().model.externals.iter())
                            .map(|x| x.id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    match ws.project_index(name)? {
                        Some(0) => None,
                        Some(k)
                            if ws
                                .project()
                                .model
                                .externals
                                .iter()
                                .any(|x| Some(x.id.as_str()) == w.ids[k]) =>
                        {
                            w.ids[k].map(str::to_string)
                        }
                        _ => bail!(
                            NotFound,
                            "query_project: '{name}' is no external project of this one ({}); `tyr projects` lists them",
                            match known() {
                                k if k.is_empty() => "it lists none".to_string(),
                                k => format!("externals: {k}"),
                            }
                        ),
                    }
                }
            };
            if let Some(p) = &project {
                attrs.push(("project", p));
            }
            let spec = crate::refs::QuerySpec::from_attrs(attrs)
                .map_err(|m| crate::err!(InvalidInput, "{m}"))?;
            query_project = Some(project.clone());
            let found = finds(ws, host_item, q, &spec)?;
            let found = args.limit.map_or(found, |n| found.min(n));
            let tag = crate::refs::query_tag_in(
                q,
                project.as_deref(),
                args.sort.as_deref(),
                args.limit,
                args.show.as_ref().map(|_| show),
            );
            Some((
                tag,
                QueryWritten {
                    q: q.clone(),
                    found,
                    note: unset(ws, host_item, &spec),
                },
            ))
        }
    };
    // A new table's columns, by the projects it will ask.
    if !columns.is_empty() {
        let named = targets
            .iter()
            .map(|t| w.ids[t.project].filter(|_| t.project != 0));
        let asked: Vec<Option<&str>> = named
            .chain(query_project.iter().map(Option::as_deref))
            .collect();
        if let Some(m) = crate::refs::columns_refused(&w, &asked, &columns) {
            bail!(InvalidInput, "{m}");
        }
    }
    if targets.is_empty() && query.is_none() {
        return Ok(RefResult {
            file: rel,
            line: 0,
            from,
            to: given,
            list,
            table,
            query: None,
            changed: false,
            checked: false,
            all: None,
            removed: None,
            still: None,
            findings: Vec::new(),
        });
    }
    let mut tags: Vec<String> = targets
        .iter()
        .map(|&t| {
            let it = w.item(t);
            let project = (t.project != 0)
                .then(|| w.member(t.project).and_then(|m| m.project.model.id.clone()))
                .flatten();
            crate::refs::ref_tag(&it.id, project.as_deref(), show)
        })
        .collect();
    if let Some((tag, _)) = &query {
        tags.push(tag.clone());
    }
    let mention = match (&args.mention, list || table) {
        (_, true) => None,
        (Some(m), false) => Some(m.clone()),
        (None, false) => {
            let t = targets[0];
            let m = w.member(t.project).expect("a resolved item");
            match crate::graph::item_key(m.project, w.item(t)) {
                Some(k) => Some(k),
                None => bail!(
                    InvalidInput,
                    "{}",
                    crate::hint!(
                        "{name} has no key to find in the text; give the text that names it, `tyr ref {from} {name} --mention TEXT`, or list it: `tyr ref {from} {name} --list`",
                        name = w.item(t).short_id(),
                        from = super::name_word(&args.from)
                    )
                ),
            }
        }
    };
    let host_id = host_item.map(|i| ws.item(i).id.clone());
    let host = match &host_id {
        Some(id) => RefHost::Item(id),
        None => RefHost::Document,
    };
    let joined = columns.join(", ");
    let place = match &mention {
        Some(m) => RefPlace::Mention(m),
        None if table => RefPlace::Table((!columns.is_empty()).then_some(joined.as_str())),
        None => RefPlace::List,
    };
    let model = ws.project().model.clone();
    let at = crate::edit::add_refs(&model, &path, host, &tags, place, &placement).map_err(|e| {
        if e.kind == crate::ErrorKind::NotFound && mention.is_some() {
            crate::err!(
                NotFound,
                "{}",
                crate::hint!(
                    "{message}; give the text that names it, `tyr ref {from} {to} --mention TEXT`, or list the item: `tyr ref {from} {to} --list`",
                    message = e.message,
                    from = super::name_word(&args.from),
                    to = super::name_word(&args.to[0])
                )
            )
        } else {
            e
        }
    })?;
    ws.refresh_written()?;
    // The references just written: they stand together from `at` on, so they are the first
    // ones there in the file's order, the order of `RefFix::nth` and of `Project::refs`.
    let text = crate::store::read_string(&path).unwrap_or_default();
    let scan = crate::scan::scan_text(&model, &path, &rel, &text);
    let written: Vec<usize> = scan
        .as_ref()
        .map(|s| {
            s.raw_refs
                .iter()
                .enumerate()
                .filter(|(_, r)| r.open.start >= at)
                .map(|(k, _)| k)
                .take(targets.len())
                .collect()
        })
        .unwrap_or_default();
    // The query written, and the table it went into, by their place in the file.
    let written_query = scan.as_ref().and_then(|s| {
        query.as_ref()?;
        s.raw_queries.iter().position(|q| q.open.start >= at)
    });
    let written_table = scan.as_ref().and_then(|s| {
        s.raw_lists
            .iter()
            .position(|l| l.columns.is_some() && l.open.start < at && at < l.close.start)
    });
    let line = match (written.first(), written_query) {
        (Some(&r), _) => ws
            .project()
            .refs
            .iter()
            .filter(|x| x.file == rel)
            .nth(r)
            .map_or(0, |r| r.line),
        (None, Some(q)) => ws
            .project()
            .queries
            .iter()
            .filter(|x| x.file == rel)
            .nth(q)
            .map_or(0, |q| q.line),
        (None, None) => 0,
    };
    // Their text, as `tyr check --fix` writes it; other references are left as they are.
    let fixes = crate::refs::fixes(&ws.snapshot().world());
    if let Some(list) = fixes.get(&rel) {
        let mine: Vec<crate::refs::RefFix> = list
            .iter()
            .filter(|f| written.contains(&f.nth))
            .cloned()
            .collect();
        if !mine.is_empty() {
            crate::edit::update_refs(&model, &path, &mine)?;
            ws.refresh_written()?;
        }
    }
    // The query's items and the table's rows, likewise.
    if let Some(q) = written_query
        && let Some(list) = crate::refs::query_fixes(&ws.snapshot().world()).get(&rel)
    {
        let mine: Vec<_> = list.iter().filter(|f| f.nth == q).cloned().collect();
        if !mine.is_empty() {
            crate::edit::update_queries(&model, &path, &mine)?;
            ws.refresh_written()?;
        }
    }
    if let Some(t) = written_table
        && let Some(list) = crate::refs::table_fixes(&ws.snapshot().world()).get(&rel)
    {
        let mine: Vec<_> = list.iter().filter(|f| f.nth == t).cloned().collect();
        if !mine.is_empty() {
            crate::edit::update_tables(&model, &path, &mine)?;
            ws.refresh_written()?;
        }
    }
    Ok(RefResult {
        file: rel,
        line,
        from,
        to: summaries,
        list,
        table,
        query: query.map(|(_, q)| q),
        changed: true,
        checked: false,
        all: None,
        removed: None,
        still: None,
        findings: Vec::new(),
    })
}
