//! `tyr ref`: write a `<tyr-ref>` into an item's text or a document's text, or items, a
//! `<tyr-query>` or both into a `<tyr-list>` or a `<tyr-table>`.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::edit::{RefHost, RefPlace};
use crate::graph::ItemRef;
use crate::refs::Show;
use crate::{Result, bail};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct RefArgs {
    /// Where the reference is written: an item (id, unique id prefix or key), or a Markdown
    /// document's file for its text outside items.
    pub from: String,
    /// The items referred to, by id, key or unique id prefix; an item of an external
    /// project as `PROJECT:ITEM`. Several only with `list` or `table`; none with `query`.
    #[serde(default)]
    pub to: Vec<String>,
    /// How each reference shows its target: `key` (its key, else its short id; the
    /// default) or `key-title` (also its title).
    #[serde(default)]
    pub show: Option<String>,
    /// The text that becomes the reference: it must stand once in the text, outside tags
    /// and code, as a word of its own. Default: the target's key.
    #[serde(default)]
    pub mention: Option<String>,
    /// Add the items to the last `<tyr-list>` in `from` (a new one at the end of its text
    /// when there is none), shown there as blocks, instead of turning a mention into a
    /// reference.
    #[serde(default)]
    pub list: bool,
    /// A query (CEL, as `tyr list -q` takes it) whose items the list or table shows, kept up
    /// to date by `tyr check --fix`: a `<tyr-query>` added after the items, in the last
    /// list (implies `list`) or with `table` in a table.
    #[serde(default)]
    pub query: Option<String>,
    /// With `query`: `key` orders its items by key (numbers as numbers); `file`, the
    /// default, by file and line.
    #[serde(default)]
    pub sort: Option<String>,
    /// With `query`: keep its first N items.
    #[serde(default)]
    pub limit: Option<usize>,
    /// The hash of the item `from` (not of a file) as last read (`show`, `list` with `full`): the write is refused
    /// with a conflict if the item changed since (ADR 0022).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Add the items (and the query) to a `<tyr-table>` instead of a list: the last one in
    /// `from`, else a new one with the columns `key, title`.
    #[serde(default)]
    pub table: bool,
    /// The columns of a new table (implies `table`), as `tyr list --select` names them, or
    /// fields: `["key", "title", "status"]`.
    #[serde(default)]
    pub columns: Vec<String>,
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
    /// False when every item was in the list already.
    pub changed: bool,
}

/// A query written by `ref`.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct QueryWritten {
    /// The query, as given.
    pub q: String,
    /// How many items it finds now (at most `limit`).
    pub found: usize,
}

/// The `<tyr-query>` tag for `q`: single-quoted (CEL strings are double-quoted), with `&`,
/// `<`, `>` and `'` written as entities, which tyr decodes when it reads the attribute.
fn query_tag(
    q: &str,
    sort: Option<&str>,
    limit: Option<usize>,
    show: Option<Show>,
) -> Result<String> {
    let q = q
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;");
    let mut tag = format!("<tyr-query q='{q}'");
    if let Some(s) = sort {
        tag.push_str(&format!(" sort=\"{s}\""));
    }
    if let Some(n) = limit {
        tag.push_str(&format!(" limit=\"{n}\""));
    }
    if let Some(s) = show {
        tag.push_str(&format!(" show=\"{}\"", s.name()));
    }
    tag.push_str("/>");
    Ok(tag)
}

pub fn run(ws: &mut Workspace, args: &RefArgs) -> Result<RefResult> {
    ws.require_write("write references")?;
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
    if args.query.is_none() && (args.sort.is_some() || args.limit.is_some()) {
        bail!(
            InvalidInput,
            "`sort` and `limit` shape a query; give `query` too"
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
    if !args.columns.is_empty()
        && let Some(m) = crate::refs::column_problem(&ws.project().model, &columns)
    {
        bail!(InvalidInput, "{m}");
    }
    // Where: an existing file is a document, else an item of this project.
    let as_file = ws.locate(&args.from);
    let (path, rel, host_item) = if as_file.is_file() {
        let (path, rel) = super::document::rel_file(ws, &args.from)?;
        (path, rel, None)
    } else {
        let looks_like_a_file = args.from.contains('/') || args.from.ends_with(".md");
        let i = match ws.resolve_own(&args.from, "write references in") {
            Err(e) if e.kind == crate::ErrorKind::NotFound && looks_like_a_file => bail!(
                NotFound,
                "no item and no file '{}'; start a document with `tyr doc {} --add TITLE`",
                args.from,
                args.from
            ),
            r => r?,
        };
        ws.check_expected(i, args.expected.as_deref())?;
        let it = ws.item(i);
        (it.path.clone(), it.file.clone(), Some(i))
    };
    let snap = ws.snapshot();
    let w = snap.world();
    let mut targets: Vec<ItemRef> = Vec::new();
    for t in &args.to {
        let r = ws.resolve_any(t)?;
        if !targets.contains(&r) {
            targets.push(r);
        }
    }
    let given: Vec<ItemSummary> = targets.iter().map(|&t| ws.summary_ref(t)).collect();
    // A list (or table) keeps each item once: those it names or its queries find are left
    // out. The one written to is the host's last of its kind; a new table (`columns`) has
    // none yet.
    if (list || table) && columns.is_empty() {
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
    // The query, checked before anything is written.
    let query = match &args.query {
        None => None,
        Some(q) => {
            let mut attrs = vec![("q", q.as_str())];
            if let Some(s) = &args.sort {
                attrs.push(("sort", s));
            }
            let spec = crate::refs::QuerySpec::from_attrs(attrs)
                .map_err(|m| crate::err!(InvalidInput, "{m}"))?;
            let found = match crate::refs::query_rows(&w, 0, &spec) {
                Ok(rows) => rows.len(),
                Err(e) => bail!(InvalidInput, "the query fails: {}", e.message()),
            };
            let found = args.limit.map_or(found, |n| found.min(n));
            let tag = query_tag(
                q,
                args.sort.as_deref(),
                args.limit,
                args.show.as_ref().map(|_| show),
            )?;
            Some((
                tag,
                QueryWritten {
                    q: q.clone(),
                    found,
                },
            ))
        }
    };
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
        });
    }
    let mut tags: Vec<String> = targets
        .iter()
        .map(|&t| {
            let it = w.item(t);
            let project = (t.project != 0)
                .then(|| w.member(t.project).and_then(|m| m.project.model.id.clone()))
                .flatten();
            let mut tag = format!("<tyr-ref target=\"{}\"", it.id);
            if let Some(p) = project {
                tag.push_str(&format!(" project=\"{p}\""));
            }
            if show == Show::KeyTitle {
                tag.push_str(" show=\"key-title\"");
            }
            tag.push_str("/>");
            tag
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
                    "{name} has no key to find in the text; give the text that names it, `tyr ref {from} {name} --mention TEXT`, or list it: `tyr ref {from} {name} --list`",
                    name = w.item(t).short_id(),
                    from = args.from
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
    let at = crate::edit::add_refs(&model, &path, host, &tags, place).map_err(|e| {
        if e.kind == crate::ErrorKind::NotFound && mention.is_some() {
            crate::err!(
                NotFound,
                "{}; give the text that names it, `tyr ref {from} {to} --mention TEXT`, or list the item: `tyr ref {from} {to} --list`",
                e.message,
                from = args.from,
                to = args.to[0]
            )
        } else {
            e
        }
    })?;
    ws.refresh()?;
    // The references just written: they stand together from `at` on, so they are the first
    // ones there in the file's order, the order of `RefFix::nth` and of `Project::refs`.
    let text = std::fs::read_to_string(&path).unwrap_or_default();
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
            ws.refresh()?;
        }
    }
    // The query's items and the table's rows, likewise.
    if let Some(q) = written_query
        && let Some(list) = crate::refs::query_fixes(&ws.snapshot().world()).get(&rel)
    {
        let mine: Vec<_> = list.iter().filter(|f| f.nth == q).cloned().collect();
        if !mine.is_empty() {
            crate::edit::update_queries(&model, &path, &mine)?;
            ws.refresh()?;
        }
    }
    if let Some(t) = written_table
        && let Some(list) = crate::refs::table_fixes(&ws.snapshot().world()).get(&rel)
    {
        let mine: Vec<_> = list.iter().filter(|f| f.nth == t).cloned().collect();
        if !mine.is_empty() {
            crate::edit::update_tables(&model, &path, &mine)?;
            ws.refresh()?;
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
    })
}
