//! References and lists (ADR 0015).
//!
//! A `<tyr-ref target="…"/>` names an item in text: in an item's text, or in a document's
//! text outside items. Its content is tyr's: the target's key (else short id), with its
//! title for `show="key-title"`, as a Markdown link to where the target is written when the
//! reference is in a Markdown file. `tyr check` reports content that is no longer what tyr
//! writes, and `tyr check --fix` rewrites it. A `<tyr-list>` holds references whose items
//! the document view shows as blocks, and `<tyr-query>` children that add the items a CEL
//! query finds; tyr writes those items between the query's tags as it writes a reference's
//! text (unless the model has `write_results: false`).

use std::collections::BTreeMap;
use std::path::Path;

use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::formats::Views;
use crate::graph::{ItemRef, World};
use crate::model::AnchorStyle;
use crate::parse::Parsed;
use crate::scan::{Item, LineIndex, Project, Ref, RefList, RefQuery};

/// How a reference shows its target (`show="…"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Show {
    /// The target's key, else its short id.
    #[default]
    Key,
    /// The key (else short id), a colon and the title: `SW-12: Debounce pedal input`.
    KeyTitle,
}

impl Show {
    pub const NAMES: [&str; 2] = ["key", "key-title"];

    pub fn name(self) -> &'static str {
        match self {
            Show::Key => "key",
            Show::KeyTitle => "key-title",
        }
    }

    pub fn parse(s: &str) -> Option<Show> {
        match s.trim() {
            "key" => Some(Show::Key),
            "key-title" => Some(Show::KeyTitle),
            _ => None,
        }
    }
}

/// The order of a query's rows (`sort="…"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum Sort {
    /// As `tyr list` gives them: by file, then line.
    #[default]
    File,
    /// By key (else short id), numbers in it compared as numbers: `SW-2` before `SW-10`.
    Key,
}

impl Sort {
    pub const NAMES: [&str; 2] = ["file", "key"];

    pub fn name(self) -> &'static str {
        match self {
            Sort::File => "file",
            Sort::Key => "key",
        }
    }

    pub fn parse(s: &str) -> Option<Sort> {
        match s.trim() {
            "file" => Some(Sort::File),
            "key" => Some(Sort::Key),
            _ => None,
        }
    }
}

/// The attributes a `<tyr-query>` takes.
pub const QUERY_ATTRIBUTES: [&str; 5] = ["q", "project", "sort", "limit", "show"];

/// What a `<tyr-query>` asks for: its attributes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuerySpec {
    /// The CEL query, as `tyr list -q` takes it.
    pub q: String,
    /// The id of the project whose items it queries; `None` for the one it is written in.
    pub project: Option<String>,
    pub sort: Sort,
    pub limit: Option<usize>,
    /// How its rows read in the text tyr writes: `key-title` unless it says otherwise.
    pub show: Show,
}

impl QuerySpec {
    /// From a tag's attributes; the error says what is wrong.
    pub fn from_attrs<'a>(
        attrs: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> std::result::Result<QuerySpec, String> {
        let mut spec = QuerySpec {
            q: String::new(),
            project: None,
            sort: Sort::File,
            limit: None,
            show: Show::KeyTitle,
        };
        for (k, v) in attrs {
            let v = v.trim();
            match k {
                "q" => spec.q = v.to_string(),
                "project" => spec.project = (!v.is_empty()).then(|| v.to_string()),
                "sort" => {
                    spec.sort = Sort::parse(v).ok_or_else(|| {
                        format!(
                            "<tyr-query> has sort=\"{v}\"; it takes {}",
                            Sort::NAMES.join(" or ")
                        )
                    })?
                }
                "limit" => {
                    spec.limit =
                        Some(v.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| {
                            format!("<tyr-query> has limit=\"{v}\"; it takes a number above 0")
                        })?)
                }
                "show" => {
                    spec.show = Show::parse(v).ok_or_else(|| {
                        format!(
                            "<tyr-query> has show=\"{v}\"; it takes {}",
                            Show::NAMES.join(" or ")
                        )
                    })?
                }
                other => {
                    return Err(format!(
                        "<tyr-query> has no attribute '{other}' (it takes {})",
                        QUERY_ATTRIBUTES.join(", ")
                    ));
                }
            }
        }
        if spec.q.is_empty() {
            return Err(
                "<tyr-query> needs a q attribute: the query whose items it lists, as `tyr list -q` takes it"
                    .into(),
            );
        }
        Ok(spec)
    }
}

// ---------------------------------------------------------------------------------------------
// Anchors

/// The anchor rendered Markdown gives a heading with the plain text `text`, before the
/// number that tells repeated headings apart: lower case, characters other than letters,
/// digits, `_`, `-` and spaces dropped, each space a `-`; GitLab also makes runs of `-` one.
pub fn slug(text: &str, style: AnchorStyle) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        if c.is_alphanumeric() || c == '_' || c == '-' {
            out.extend(c.to_lowercase());
        } else if c == ' ' {
            out.push('-');
        }
    }
    if style == AnchorStyle::Gitlab {
        let mut collapsed = String::with_capacity(out.len());
        for c in out.chars() {
            if !(c == '-' && collapsed.ends_with('-')) {
                collapsed.push(c);
            }
        }
        out = collapsed;
    }
    out
}

/// Give each item the anchor of its first heading, numbering repeated anchors in the file
/// as renderers do (`intro`, `intro-1`, `intro-2`).
pub(crate) fn set_anchors(items: &mut [Item], text: &str, style: AnchorStyle) {
    if items.is_empty() {
        return;
    }
    // As github-slugger: a taken anchor gets the next free number.
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut anchors: Vec<(usize, String)> = Vec::new();
    for (line, _, heading) in crate::markdown::headings(text) {
        let plain = crate::parse::decode_entities(&without_tags(&heading));
        let base = slug(&crate::formats::clean_title(&plain).replace('`', ""), style);
        let mut anchor = base.clone();
        while seen.contains_key(&anchor) {
            let n = seen.get_mut(&base).expect("base is taken");
            *n += 1;
            anchor = format!("{base}-{n}");
        }
        seen.insert(anchor.clone(), 0);
        anchors.push((line + 1, anchor));
    }
    for it in items.iter_mut() {
        it.anchor = anchors
            .iter()
            .find(|(l, _)| it.line < *l && *l <= it.end_line)
            .map(|(_, a)| a.clone())
            .filter(|a| !a.is_empty());
    }
}

// ---------------------------------------------------------------------------------------------
// Scanning

/// The references, lists and queries of a parsed file, reporting a reference without a
/// target, an unknown `show`, a query's malformed attributes, and references, lists and
/// queries where they do not render.
pub(crate) fn scan_refs(
    parsed: &Parsed,
    views: &Views,
    text: &str,
    rel: &str,
    idx: &LineIndex,
    diagnostics: &mut Vec<Diagnostic>,
) -> (Vec<Ref>, Vec<RefList>, Vec<RefQuery>) {
    let mut report = |offset: usize, sev: Severity, code: Code, message: String| {
        let (line, col) = idx.pos(text, offset);
        diagnostics.push(Diagnostic {
            item: None,
            file: rel.to_string(),
            line,
            col,
            severity: sev,
            code,
            message,
        });
    };
    let mut refs = Vec::new();
    for r in &parsed.refs {
        let (line, col) = idx.pos(text, r.span.start);
        let target = r.target.as_deref().map(str::trim).unwrap_or_default();
        if target.is_empty() {
            report(
                r.span.start,
                Severity::Error,
                Code::MalformedTag,
                "<tyr-ref> needs a target attribute: the id or key of the item it names".into(),
            );
        }
        let show = match r.show.as_deref() {
            None => Show::Key,
            Some(s) => Show::parse(s).unwrap_or_else(|| {
                report(
                    r.span.start,
                    Severity::Error,
                    Code::MalformedTag,
                    format!(
                        "<tyr-ref> has show=\"{s}\"; it takes {}",
                        Show::NAMES.join(" or ")
                    ),
                );
                Show::Key
            }),
        };
        if views.in_tag_block(r.span.start) {
            report(
                r.span.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-ref> in an ```xml tyr block, where rendered Markdown shows it as code; \
                 move it into the text"
                    .into(),
            );
        } else if text[r.span.clone()].contains('\n') {
            report(
                r.span.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-ref> is written over several lines; write it on one line, where \
                 rendered Markdown shows its link"
                    .into(),
            );
        }
        refs.push(Ref {
            file: rel.to_string(),
            line,
            col,
            target: crate::scan::canonical_id(target),
            project: r
                .project
                .as_deref()
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string),
            show,
            content: r.content.clone().map(|c| text[c].to_string()),
            item: r.item,
            list: r.list,
        });
    }
    let mut lists = Vec::new();
    for l in &parsed.lists {
        let (line, col) = idx.pos(text, l.open.start);
        if views.in_tag_block(l.open.start) {
            report(
                l.open.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-list> in an ```xml tyr block, where rendered Markdown shows its items as \
                 code; move it into the text"
                    .into(),
            );
        }
        lists.push(RefList {
            file: rel.to_string(),
            line,
            col,
            end_line: idx.pos(text, l.close.start).0,
            item: l.item,
            layout: l.layout.clone(),
        });
    }
    let mut queries = Vec::new();
    for q in &parsed.queries {
        let (line, col) = idx.pos(text, q.span.start);
        let spec = QuerySpec::from_attrs(q.attrs.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        if let Err(message) = &spec {
            report(
                q.span.start,
                Severity::Error,
                Code::MalformedTag,
                message.clone(),
            );
        }
        if views.in_tag_block(q.span.start) {
            report(
                q.span.start,
                Severity::Warning,
                Code::MisplacedRef,
                "<tyr-query> in an ```xml tyr block, where rendered Markdown shows its items as \
                 code; move it into the text"
                    .into(),
            );
        }
        queries.push(RefQuery {
            file: rel.to_string(),
            line,
            col,
            valid: spec.is_ok(),
            spec: spec.unwrap_or_else(|_| QuerySpec {
                q: q.attr("q").unwrap_or_default().to_string(),
                project: None,
                sort: Sort::File,
                limit: None,
                show: Show::KeyTitle,
            }),
            content: q.content.clone().map(|c| content_lines(&views.data[c])),
            item: q.item,
            list: q.list,
        });
    }
    (refs, lists, queries)
}

/// The lines of a query's text as they are compared: trimmed, without a blockquote's `>`
/// (a row starts with `- `), without empty ones.
fn content_lines(s: &str) -> Vec<String> {
    s.lines()
        .map(|l| {
            l.trim_start_matches(|c: char| c == '>' || c.is_whitespace())
                .trim_end()
        })
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Targets

/// What a reference's target is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target<'a> {
    /// The item, and whether the reference names it by key or short id rather than by id.
    Found { item: ItemRef, by_key: bool },
    /// No item in the project has the id or key.
    Dangling,
    /// The reference names a project the model does not list under `externals`.
    UnknownProject(&'a str),
    /// The project is listed but not loaded.
    Unavailable(&'a str),
    /// The reference has no target attribute (reported when the file is read).
    Missing,
}

/// The target of a reference written in the text of project `k` (0: the opened one): a
/// bare target is an item of that project.
pub fn target_in<'a>(
    w: &World<'_>,
    k: usize,
    target: &str,
    project: Option<&'a str>,
) -> Target<'a> {
    if k == 0 || project.is_some() {
        return target_of(w, target, project);
    }
    if target.is_empty() {
        return Target::Missing;
    }
    match w.member(k).and_then(|m| resolve(m.graph, target)) {
        Some((item, by_key)) => Target::Found {
            item: ItemRef { project: k, item },
            by_key,
        },
        None => Target::Dangling,
    }
}

/// How a reference that names no item reads: its target and why, as `tyr show` words a
/// broken link (`SW-9 (missing)`, `CUS-1 (not found in project tyr/lib)`).
pub fn broken(target: &str, project: Option<&str>) -> String {
    match project {
        Some(p) => format!("{target} (not found in project {p})"),
        None => format!("{target} (missing)"),
    }
}

/// The target of reference `r` of the opened project.
pub fn target<'a>(w: &World<'a>, r: &'a Ref) -> Target<'a> {
    target_of(w, &r.target, r.project.as_deref())
}

/// The item that `target` (in `project`, for another project's) names, as a reference of
/// the opened project would.
pub fn target_of<'a>(w: &World<'_>, target: &str, project: Option<&'a str>) -> Target<'a> {
    if target.is_empty() {
        return Target::Missing;
    }
    let own = w.own();
    let k = match project {
        None => 0,
        Some(p) if own.project.model.id.as_deref() == Some(p) => 0,
        Some(p) => {
            if !own.project.model.externals.iter().any(|x| x.id == p) {
                return Target::UnknownProject(p);
            }
            match w.index_of(p) {
                Some(k) if w.member(k).is_some() => k,
                _ => return Target::Unavailable(p),
            }
        }
    };
    let m = w.member(k).expect("checked");
    match resolve(m.graph, target) {
        Some((i, by_key)) => Target::Found {
            item: ItemRef {
                project: k,
                item: i,
            },
            by_key,
        },
        None => Target::Dangling,
    }
}

/// The item a reference's target names in a project: by id, else by the value of a unique
/// field (a key) or a unique id prefix of at least 8 characters, as tyr shows short ids. The
/// flag says it is named by key or short id.
pub fn resolve(graph: &crate::graph::Graph, target: &str) -> Option<(usize, bool)> {
    if let Some(&i) = graph.by_id.get(target) {
        return Some((i, false));
    }
    if let Some([i]) = graph.unique_values.get(target).map(Vec::as_slice) {
        return Some((*i, true));
    }
    let lower = target.to_lowercase();
    if lower.len() >= 8 {
        let mut hits = graph.by_id.iter().filter(|(id, _)| id.starts_with(&lower));
        if let (Some((_, &i)), None) = (hits.next(), hits.next()) {
            return Some((i, true));
        }
    }
    None
}

/// How an item is named in a reference and in messages: its key, else its short id.
pub fn name(project: &Project, it: &Item) -> String {
    crate::graph::key_or_short(project, it)
}

/// The text tyr writes in reference `r` to `t`: the target's name (with its title for
/// `key-title`), as a Markdown link to where the target is written when `r` is in a
/// Markdown file and a link can be made.
pub fn expected(w: &World, r: &Ref, t: ItemRef) -> String {
    text_for(w, &r.file, t, r.show)
}

/// The text tyr writes for `t` in `file`: its label, as a Markdown link to where it is
/// written in a Markdown file.
fn text_for(w: &World, file: &str, t: ItemRef, show: Show) -> String {
    let label = label(w, t, show);
    let own = w.own().project;
    let markdown = own
        .model
        .file_type_for(Path::new(file))
        .is_some_and(|ft| ft.is_markdown());
    if !markdown {
        return label;
    }
    match link(w, file, t) {
        Some(url) => format!("[{}]({url})", escape_label(&label)),
        None => escape_label(&label),
    }
}

/// The address of `t`'s place, relative to the file `r` is in: the file, with the anchor of
/// its heading (Markdown) or the line of its opening tag (`#L12`). `None` for an item of an
/// external project the model gives no `path` for, whose place differs between checkouts.
fn link(w: &World, file: &str, t: ItemRef) -> Option<String> {
    let own = w.own().project;
    let m = w.member(t.project)?;
    let it = w.item(t);
    let root = if t.project == 0 {
        own.model.root.clone()
    } else {
        let pid = m.project.model.id.as_deref()?;
        let decl = own.model.externals.iter().find(|x| x.id == pid)?;
        own.model.root.join(decl.path.as_deref()?)
    };
    let target = crate::resolver::lexical(&root.join(&it.file));
    let host = crate::resolver::lexical(&own.model.root.join(file));
    let rel = crate::resolver::relative_to(&target, host.parent()?)?;
    let markdown = m
        .project
        .model
        .file_type(&it.file_type)
        .is_some_and(|ft| ft.is_markdown());
    let fragment = if markdown {
        it.anchor
            .as_ref()
            .map(|a| format!("#{a}"))
            .unwrap_or_default()
    } else {
        format!("#L{}", it.line)
    };
    Some(format!("{}{fragment}", escape_url(&rel)))
}

/// Text for a Markdown link label: brackets and backslashes escaped, `<` as an entity so that
/// no tag starts in it.
fn escape_label(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' | '[' | ']' => {
                out.push('\\');
                out.push(c);
            }
            '<' => out.push_str("&lt;"),
            _ => out.push(c),
        }
    }
    out
}

/// A relative path as a Markdown link destination: characters that end or break it
/// percent-encoded.
fn escape_url(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            ' ' => out.push_str("%20"),
            '(' => out.push_str("%28"),
            ')' => out.push_str("%29"),
            '<' => out.push_str("%3C"),
            '>' => out.push_str("%3E"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            c if c.is_ascii_control() => out.push_str(&format!("%{:02X}", c as u32)),
            _ => out.push(c),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Queries

/// Why a query lists nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryError {
    /// The query does not compile, or fails on every item: the message says why.
    Invalid(String),
    /// It names a project the model does not list under `externals`.
    UnknownProject(String),
    /// The project is listed but not loaded.
    Unavailable(String),
}

impl QueryError {
    /// How a front end tells it, as `tyr check` words it.
    pub fn message(&self) -> String {
        match self {
            QueryError::Invalid(m) => m.clone(),
            QueryError::UnknownProject(p) => {
                format!("project '{p}' is not listed under externals in the model")
            }
            QueryError::Unavailable(p) => format!("project {p} is not available"),
        }
    }
}

/// The project a query written in project `k` runs over.
fn query_project(
    w: &World,
    k: usize,
    project: Option<&str>,
) -> std::result::Result<usize, QueryError> {
    let Some(p) = project else { return Ok(k) };
    let host = w
        .member(k)
        .ok_or_else(|| QueryError::Unavailable(p.to_string()))?;
    if host.project.model.id.as_deref() == Some(p) {
        return Ok(k);
    }
    if !host.project.model.externals.iter().any(|x| x.id == p) {
        return Err(QueryError::UnknownProject(p.to_string()));
    }
    match w.index_of(p) {
        Some(j) if w.member(j).is_some() => Ok(j),
        _ => Err(QueryError::Unavailable(p.to_string())),
    }
}

/// The items query `spec`, written in project `k` (0: the opened one), lists: in project
/// order (by file, then line), or by key with `sort="key"`, cut at its limit. Obsolete
/// items are left out unless the query uses `obsolete`, as in `tyr list`. Each query runs
/// once per snapshot (see [`crate::graph::Graph::queries`]).
pub fn query_rows(
    w: &World,
    k: usize,
    spec: &QuerySpec,
) -> std::result::Result<Vec<ItemRef>, QueryError> {
    let j = query_project(w, k, spec.project.as_deref())?;
    let m = w.member(j).expect("checked");
    let found = {
        let mut cache = m.graph.queries.lock().unwrap_or_else(|e| e.into_inner());
        match cache.get(&spec.q) {
            Some(r) => r.clone(),
            None => {
                let with_obsolete = crate::api::list::mentions_obsolete(&spec.q);
                let candidates: Vec<usize> = (0..m.project.items.len())
                    .filter(|&i| with_obsolete || !m.project.items[i].obsolete)
                    .collect();
                let r = crate::query::Query::compile(&spec.q)
                    .and_then(|q| q.filter(w, j, m.graph, &candidates))
                    .map_err(|e| e.message.clone());
                cache.insert(spec.q.clone(), r.clone());
                r
            }
        }
    }
    .map_err(QueryError::Invalid)?;
    let mut rows: Vec<ItemRef> = found
        .into_iter()
        .map(|i| ItemRef {
            project: j,
            item: i,
        })
        .collect();
    if spec.sort == Sort::Key {
        let keys: Vec<String> = rows.iter().map(|r| name(m.project, w.item(*r))).collect();
        let mut order: Vec<usize> = (0..rows.len()).collect();
        order.sort_by(|&a, &b| natural_cmp(&keys[a], &keys[b]));
        rows = order.into_iter().map(|i| rows[i]).collect();
    }
    if let Some(n) = spec.limit {
        rows.truncate(n);
    }
    Ok(rows)
}

/// `a` and `b` compared with the digits in them read as numbers: `SW-2` before `SW-10`.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let dx = x.len() - x.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let dy = y.len() - y.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if dx > 0 && dy > 0 {
            let (nx, rx) = x.split_at(dx);
            let (ny, ry) = y.split_at(dy);
            let (tx, ty) = (nx.trim_start_matches('0'), ny.trim_start_matches('0'));
            let o = tx.len().cmp(&ty.len()).then_with(|| tx.cmp(ty));
            if o != std::cmp::Ordering::Equal {
                return o;
            }
            (x, y) = (rx, ry);
            continue;
        }
        let (Some(cx), Some(cy)) = (x.chars().next(), y.chars().next()) else {
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        if cx != cy {
            return cx.cmp(&cy);
        }
        (x, y) = (&x[cx.len_utf8()..], &y[cy.len_utf8()..]);
    }
}

/// The lines tyr writes between the tags of query `q` of the opened project for its rows:
/// `- ` and the row as a reference in that file reads it (a Markdown link in a Markdown
/// file). None when the model has `write_results: false`.
pub fn query_lines(w: &World, q: &RefQuery, rows: &[ItemRef]) -> Vec<String> {
    if !w.own().project.model.write_results {
        return Vec::new();
    }
    rows.iter()
        .map(|&t| format!("- {}", text_for(w, &q.file, t, q.spec.show)))
        .collect()
}

/// What `tyr check --fix` writes in one query: the lines between its tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryFix {
    /// The query's place among the file's queries, in file order.
    pub nth: usize,
    pub lines: Vec<String>,
}

/// The queries of the opened project whose text is not what they find, by file.
pub fn query_fixes(w: &World) -> BTreeMap<String, Vec<QueryFix>> {
    let own = w.own().project;
    let mut out: BTreeMap<String, Vec<QueryFix>> = BTreeMap::new();
    let mut nth = 0;
    let mut file = "";
    for q in &own.queries {
        if q.file != file {
            file = &q.file;
            nth = 0;
        }
        let n = nth;
        nth += 1;
        if !q.valid {
            continue;
        }
        let Ok(rows) = query_rows(w, 0, &q.spec) else {
            continue;
        };
        let lines = query_lines(w, q, &rows);
        if q.content.as_deref().unwrap_or_default() != lines.as_slice() {
            out.entry(q.file.clone())
                .or_default()
                .push(QueryFix { nth: n, lines });
        }
    }
    out
}

/// The diagnostics about the queries of the opened project. Adds to `unchecked` the queries
/// over each external project that is not loaded.
pub fn check_queries(
    w: &World,
    out: &mut Vec<Diagnostic>,
    unchecked: &mut BTreeMap<String, usize>,
) {
    let own = w.own().project;
    for q in own.queries.iter().filter(|q| q.valid) {
        let d = |sev, code, message| Diagnostic {
            item: None,
            file: q.file.clone(),
            line: q.line,
            col: q.col,
            severity: sev,
            code,
            message,
        };
        let rows = match query_rows(w, 0, &q.spec) {
            Ok(rows) => rows,
            Err(QueryError::Unavailable(p)) => {
                *unchecked.entry(p).or_insert(0) += 1;
                continue;
            }
            Err(QueryError::UnknownProject(p)) => {
                out.push(d(
                    Severity::Error,
                    Code::UnknownProject,
                    format!(
                        "query names project '{p}', which the model does not list under externals"
                    ),
                ));
                continue;
            }
            Err(QueryError::Invalid(m)) => {
                out.push(d(
                    Severity::Error,
                    Code::InvalidQuery,
                    format!("<tyr-query q='{}'>: {m}", q.spec.q),
                ));
                continue;
            }
        };
        let lines = query_lines(w, q, &rows);
        let have = q.content.as_deref().unwrap_or_default();
        if have == lines.as_slice() {
            continue;
        }
        let found = match rows.len() {
            1 => "1 item".to_string(),
            n => format!("{n} items"),
        };
        let message = if !own.model.write_results {
            "<tyr-query> holds text, which the model keeps out of files (`write_results: false`); \
             `tyr check --fix` removes it"
                .to_string()
        } else if have.is_empty() {
            format!("<tyr-query> has no text; `tyr check --fix` writes the {found} it finds")
        } else {
            format!(
                "<tyr-query>'s text is out of date: it lists {} where the query finds {found} \
                 as they are now; `tyr check --fix` rewrites it",
                match have.len() {
                    1 => "1 line".to_string(),
                    n => format!("{n} lines"),
                }
            )
        };
        out.push(d(Severity::Warning, Code::StaleQuery, message));
    }
}

// ---------------------------------------------------------------------------------------------
// Showing

/// The address a shown reference links to: `tyr:` and the item's id, with its project
/// before a colon for another project's item (`tyr:tyr/lib:1234…`). Front ends go to the
/// item when it is followed.
pub fn address(w: &World, t: ItemRef) -> String {
    let id = &w.item(t).id;
    match w.member(t.project).and_then(|m| m.project.model.id.clone()) {
        Some(p) if t.project != 0 => format!("tyr:{p}:{id}"),
        _ => format!("tyr:{id}"),
    }
}

/// The label a reference shows for `t`: its name, with its title for `key-title`.
pub fn label(w: &World, t: ItemRef, show: Show) -> String {
    let m = w.member(t.project).expect("a found target");
    let it = w.item(t);
    let name = name(m.project, it);
    match show {
        Show::KeyTitle if !it.title.is_empty() => format!("{name}: {}", it.title),
        _ => name,
    }
}

/// Text as a reader should see it: each reference made a Markdown link to the item it
/// names as it is now (`[SW-12: Title](tyr:…)`, whatever text it holds), a reference to an
/// item that does not exist shown as its target and `(missing)`, and list tags left out.
/// Front ends render the result as Markdown.
pub fn display(w: &World, text: &str) -> String {
    display_in(w, 0, text)
}

/// [`display`] for text of project `k`, whose bare targets are that project's items.
pub fn display_in(w: &World, k: usize, text: &str) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?(/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    if !text.contains("<tyr-") {
        return text.to_string();
    }
    let text = &*display_queries(w, k, text);
    let out = outside_code(text, &RE, |text, c| {
        let whole = c.get(0).expect("whole match");
        let node = &text[whole.range()];
        // The opening tag: the whole node when self-closing, else up to its `>`.
        let end = c.get(1).expect("end").len();
        let open_end = if end == 2 && node.ends_with("/>") {
            node.len()
        } else {
            node.len() - end + 1
        };
        let attrs = crate::parse::attr_spans(node, 0..open_end)
            .map(|(a, _)| a)
            .unwrap_or_default();
        let get = |k: &str| {
            attrs
                .iter()
                .find(|a| a.name == k)
                .map(|a| a.value.trim().to_string())
        };
        let target = crate::scan::canonical_id(&get("target").unwrap_or_default());
        let project = get("project").filter(|p| !p.is_empty());
        let show = get("show")
            .and_then(|s| Show::parse(&s))
            .unwrap_or_default();
        match target_in(w, k, &target, project.as_deref()) {
            Target::Found { item, .. } => format!(
                "[{}]({})",
                escape_label(&label(w, item, show)),
                address(w, item)
            ),
            _ if target.is_empty() => String::new(),
            _ => escape_label(&broken(&target, project.as_deref())),
        }
    });
    without_tags(&out).into_owned()
}

/// `text` with each `<tyr-query>` (tags and the text tyr wrote) made the items it finds
/// now, one `- [label](tyr:…)` line each, as [`display_in`] shows references.
fn display_queries<'a>(w: &World, k: usize, text: &'a str) -> std::borrow::Cow<'a, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-query\b((?:[^>"']|"[^"]*"|'[^']*')*?)(/>|>.*?</tyr-query>)"#)
            .expect("valid regex")
    });
    if !text.contains("<tyr-query") {
        return std::borrow::Cow::Borrowed(text);
    }
    outside_code(text, &RE, |text, c| {
        let whole = c.get(0).expect("whole match");
        let node = &text[whole.range()];
        let open_end = if c.get(2).expect("end").as_str() == "/>" {
            node.len()
        } else {
            c.get(1).expect("attributes").end() - whole.start() + 1
        };
        let attrs = crate::parse::attr_spans(node, 0..open_end)
            .map(|(a, _)| a)
            .unwrap_or_default();
        let spec = QuerySpec::from_attrs(attrs.iter().map(|a| (a.name.as_str(), a.value.as_str())));
        let rows = spec
            .map_err(QueryError::Invalid)
            .and_then(|spec| Ok((query_rows(w, k, &spec)?, spec.show)));
        match rows {
            Ok((rows, _)) if rows.is_empty() => "*No item matches the query.*".to_string(),
            Ok((rows, show)) => rows
                .iter()
                .map(|&t| {
                    format!(
                        "- [{}]({})",
                        escape_label(&label(w, t, show)),
                        address(w, t)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Err(e) => escape_label(&format!("(query: {})", e.message())),
        }
    })
}

/// The queries of the opened project that list item `t`, in file order.
pub fn listing_queries<'a>(w: &World<'a>, t: ItemRef) -> Vec<&'a RefQuery> {
    w.own()
        .project
        .queries
        .iter()
        .filter(|q| q.valid && query_rows(w, 0, &q.spec).is_ok_and(|rows| rows.contains(&t)))
        .collect()
}

/// The references written in item `i` of the opened project, in order.
pub fn refs_in(project: &Project, i: usize) -> Vec<&Ref> {
    project.refs.iter().filter(|r| r.item == Some(i)).collect()
}

/// The references of the opened project to item `t`, in file order.
pub fn referrers<'a>(w: &World<'a>, t: ItemRef) -> Vec<&'a Ref> {
    w.own()
        .project
        .refs
        .iter()
        .filter(|r| matches!(target(w, r), Target::Found { item, .. } if item == t))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Checking and fixing

/// What `tyr check --fix` changes in one reference: its target attribute (for one written
/// by key) and its content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefFix {
    /// The reference's place among the file's references, in file order.
    pub nth: usize,
    /// The id to write as `target`, when the reference names its target by key or short id.
    pub target: Option<String>,
    pub content: String,
}

/// The stale references of the opened project, by file, with what to write.
pub fn fixes(w: &World) -> BTreeMap<String, Vec<RefFix>> {
    let own = w.own().project;
    let mut out: BTreeMap<String, Vec<RefFix>> = BTreeMap::new();
    let mut nth = 0;
    let mut file = "";
    for r in &own.refs {
        if r.file != file {
            file = &r.file;
            nth = 0;
        }
        let n = nth;
        nth += 1;
        let Target::Found { item, by_key } = target(w, r) else {
            continue;
        };
        let content = expected(w, r, item);
        if by_key || r.content.as_deref() != Some(content.as_str()) {
            out.entry(r.file.clone()).or_default().push(RefFix {
                nth: n,
                target: by_key.then(|| w.item(item).id.clone()),
                content,
            });
        }
    }
    out
}

/// Whether a reference is current, as `tyr check` sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Current,
    /// `stale-ref`: its text is empty or out of date, or it names its target by key or
    /// short id.
    Stale,
    /// `dangling-ref`: no item has the target.
    Dangling,
    /// Not checked: no target attribute, an unknown project, or one not available.
    Unchecked,
}

/// The state of reference `r` of the opened project.
pub fn state(w: &World, r: &Ref) -> State {
    match target(w, r) {
        Target::Found { by_key: true, .. } => State::Stale,
        Target::Found { item, .. } => {
            if r.content.as_deref() == Some(expected(w, r, item).as_str()) {
                State::Current
            } else {
                State::Stale
            }
        }
        Target::Dangling => State::Dangling,
        Target::Missing | Target::UnknownProject(_) | Target::Unavailable(_) => State::Unchecked,
    }
}

/// The diagnostics about the references of the opened project. Adds to `unchecked` the
/// references into each external project that is not loaded.
pub fn check(w: &World, out: &mut Vec<Diagnostic>, unchecked: &mut BTreeMap<String, usize>) {
    let own = w.own().project;
    for r in &own.refs {
        let d = |sev, code, message| Diagnostic {
            item: None,
            file: r.file.clone(),
            line: r.line,
            col: r.col,
            severity: sev,
            code,
            message,
        };
        let (item, by_key) = match target(w, r) {
            Target::Missing => continue,
            Target::Unavailable(p) => {
                *unchecked.entry(p.to_string()).or_insert(0) += 1;
                continue;
            }
            Target::UnknownProject(p) => {
                out.push(d(
                    Severity::Error,
                    Code::UnknownProject,
                    format!(
                        "reference names project '{p}', which the model does not list under \
                         externals"
                    ),
                ));
                continue;
            }
            Target::Dangling => {
                out.push(d(
                    Severity::Error,
                    Code::DanglingRef,
                    match &r.project {
                        Some(p) => format!(
                            "reference to {} in project '{p}', which does not exist there",
                            r.target
                        ),
                        None => format!("reference to {}, which does not exist", r.target),
                    },
                ));
                continue;
            }
            Target::Found { item, by_key } => (item, by_key),
        };
        let m = w.member(item.project).expect("a found target");
        let it = w.item(item);
        let mut shown = name(m.project, it);
        if item.project != 0
            && let Some(p) = m.project.model.id.as_deref()
        {
            shown = format!("{p}:{shown}");
        }
        let in_obsolete = r.item.is_some_and(|i| own.items[i].obsolete);
        if it.obsolete && !in_obsolete {
            out.push(d(
                Severity::Warning,
                Code::RefToObsolete,
                format!("reference to {shown}, which is obsolete"),
            ));
        }
        let want = expected(w, r, item);
        let message = if by_key {
            Some(format!(
                "reference names {shown} by {}; `tyr check --fix` writes its id",
                if r.target.len() >= 8 && it.id.starts_with(&r.target.to_lowercase()) {
                    "short id"
                } else {
                    "key"
                }
            ))
        } else {
            match r.content.as_deref() {
                None => Some(format!(
                    "reference to {shown} has no text; `tyr check --fix` writes it"
                )),
                Some(c) if c.trim().is_empty() => Some(format!(
                    "reference to {shown} has no text; `tyr check --fix` writes it"
                )),
                Some(c) if c != want => Some(format!(
                    "reference to {shown} is out of date: it reads \"{c}\" where tyr \
                         writes \"{want}\"; `tyr check --fix` rewrites it"
                )),
                Some(_) => None,
            }
        };
        if let Some(message) = message {
            out.push(d(Severity::Warning, Code::StaleRef, message));
        }
    }
}

/// `text` with each match of `re` that is not in code replaced by `f(text, captures)`. The
/// regex runs on the text with its code blanked, so the captures' ranges index `text`.
fn outside_code<'a>(
    text: &'a str,
    re: &regex::Regex,
    f: impl Fn(&str, &regex::Captures) -> String,
) -> std::borrow::Cow<'a, str> {
    let blanked = crate::formats::code_blanked(text);
    let mut out = String::new();
    let mut last = 0;
    for c in re.captures_iter(&blanked) {
        let m = c.get(0).expect("whole match");
        out.push_str(&text[last..m.start()]);
        out.push_str(&f(text, &c));
        last = m.end();
    }
    if last == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    out.push_str(&text[last..]);
    std::borrow::Cow::Owned(out)
}

/// Text with its reference and list tags removed and their content kept: what titles are
/// taken from.
pub fn without_tags(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"</?tyr-(?:ref|list|query)\b(?:[^>"']|"[^"]*"|'[^']*')*>"#)
            .expect("valid regex")
    });
    if !data.contains("<tyr-ref") && !data.contains("<tyr-list") && !data.contains("<tyr-query") {
        return std::borrow::Cow::Borrowed(data);
    }
    outside_code(data, &RE, |_, _| String::new())
}

/// Text with every reference and query left out, tags and content: what stays the same when
/// `tyr check --fix` rewrites references.
pub fn without_refs(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?s)<tyr-(ref|query)\b(?:[^>"']|"[^"]*"|'[^']*')*?(?:/>|>.*?</tyr-(?:ref|query)>)"#,
        )
        .expect("valid regex")
    });
    if !data.contains("<tyr-ref") && !data.contains("<tyr-query") {
        return std::borrow::Cow::Borrowed(data);
    }
    outside_code(data, &RE, |_, _| String::new())
}

/// The text of an item for its review fingerprint: each reference made `<tyr-ref/>`, its
/// attributes and content left out, so that a change in its target's title or place, or
/// the id `tyr check --fix` writes for a key, does not make links to the item suspect. The
/// fingerprint counts what each reference names through [`Item::ref_targets`].
pub fn without_contents(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?\s*(?:/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    static QUERY: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"(?s)<tyr-query\b((?:[^>"']|"[^"]*"|'[^']*')*?)\s*(?:/>|>.*?</tyr-query>)"#,
        )
        .expect("valid regex")
    });
    let data = if data.contains("<tyr-query") {
        // A query counts by what it asks, not by the items it found when tyr wrote them.
        outside_code(data, &QUERY, |text, c| {
            let attrs = c.get(1).expect("attributes").range();
            format!("<tyr-query{}/>", &text[attrs])
        })
    } else {
        std::borrow::Cow::Borrowed(data)
    };
    if !data.contains("<tyr-ref") {
        return data;
    }
    match outside_code(&data, &RE, |_, _| "<tyr-ref/>".to_string()) {
        std::borrow::Cow::Borrowed(_) => data,
        std::borrow::Cow::Owned(s) => std::borrow::Cow::Owned(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="69839314-c1bf-44b3-820e-ed06d53acdf0" type="unittest">
    /// Anchors are named as GitHub and GitLab name them, and repeated headings in a file are
    /// numbered; an item takes the anchor of its first heading.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"/>
    /// </tyr-item>
    #[test]
    fn anchors() {
        assert_eq!(
            slug("Brake on pedal press", AnchorStyle::Github),
            "brake-on-pedal-press"
        );
        assert_eq!(
            slug("A - B: `c_d` (é)!", AnchorStyle::Github),
            "a---b-c_d-é"
        );
        assert_eq!(slug("A - B: `c_d` (é)!", AnchorStyle::Gitlab), "a-b-c_d-é");
        let text = "# Intro\n\n<tyr-item id=\"1\" type=\"r\">\n\n## Intro\n\nText.\n\n</tyr-item>\n\n## **Intro**\n\n<tyr-item id=\"2\" type=\"r\">\nNo heading.\n</tyr-item>\n\n<tyr-item id=\"3\" type=\"r\">\n\n### Intro\n\n</tyr-item>\n";
        let model = crate::model::Model::from_str(
            "items:\n  - name: r\n",
            Path::new("/p"),
            Path::new("/p/tyr-model.yaml"),
        )
        .unwrap();
        let fs = crate::scan::scan_text(&model, Path::new("/p/a.md"), "a.md", text).unwrap();
        let anchors: Vec<_> = fs.items.iter().map(|i| i.anchor.as_deref()).collect();
        assert_eq!(anchors, [Some("intro-1"), None, Some("intro-3")]);
        // A taken anchor gets the next free number, and a reference in a heading counts by
        // its text, as GitHub renders it.
        let text = "# Intro-1\n\n# Intro\n\n<tyr-item id=\"1\" type=\"r\">\n\n# Intro\n\n</tyr-item>\n\n<tyr-item id=\"2\" type=\"r\">\n\n# Uses <tyr-ref target=\"x\">[X-1 &lt;b&gt;](a.md)</tyr-ref> here\n\n</tyr-item>\n";
        let fs = crate::scan::scan_text(&model, Path::new("/p/a.md"), "a.md", text).unwrap();
        let anchors: Vec<_> = fs.items.iter().map(|i| i.anchor.as_deref()).collect();
        assert_eq!(anchors, [Some("intro-2"), Some("uses-x-1-b-here")]);
        assert_eq!(escape_url("a b/100%(1).md"), "a%20b/100%25%281%29.md");
    }

    /// <tyr-item id="bb795ab9-0cc2-4e67-bce5-f2b70bebba44" type="unittest">
    /// A query's attributes are read with their defaults (`key-title`, file order) and
    /// malformed ones refused with what they take; keys sort with numbers as numbers; a
    /// query counts in the fingerprint by its attributes, not its text; title text leaves
    /// out query tags.
    /// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"/>
    /// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"/>
    /// </tyr-item>
    #[test]
    fn query_attributes_and_text() {
        let spec = QuerySpec::from_attrs([("q", "type == \"r\""), ("limit", "3")]).unwrap();
        assert_eq!(spec.show, Show::KeyTitle);
        assert_eq!(spec.sort, Sort::File);
        assert_eq!(spec.limit, Some(3));
        let err = |a: &[(&str, &str)]| QuerySpec::from_attrs(a.iter().copied()).unwrap_err();
        assert!(err(&[]).contains("needs a q attribute"));
        assert!(err(&[("q", "true"), ("sort", "x")]).contains("it takes file or key"));
        assert!(err(&[("q", "true"), ("limit", "-1")]).contains("a number above 0"));
        assert!(err(&[("q", "true"), ("show", "all")]).contains("key or key-title"));
        assert!(err(&[("q", "true"), ("where", "x")]).contains("no attribute 'where'"));

        let mut keys = vec!["SW-10", "SW-2", "SW-1", "A-1", "SW-02a"];
        keys.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(keys, ["A-1", "SW-1", "SW-2", "SW-02a", "SW-10"]);

        let a =
            "x\n<tyr-list>\n<tyr-query q='true'>\n\n- [A-1](a.md)\n\n</tyr-query>\n</tyr-list>\n";
        let b = "x\n<tyr-list>\n<tyr-query q='true'/>\n</tyr-list>\n";
        assert_eq!(without_contents(a), without_contents(b));
        assert_ne!(
            without_contents(b),
            without_contents(&b.replace("true", "false"))
        );
        assert_eq!(without_tags(b), "x\n\n\n\n");
        assert_eq!(without_refs(a), "x\n<tyr-list>\n\n</tyr-list>\n");
    }

    /// <tyr-item id="158e24bf-5290-49eb-bb6f-a942f5d15b90" type="unittest">
    /// A reference's attributes and text are left out of the text the fingerprint reads,
    /// self-closing or not, and titles are read without reference and list tags.
    /// <tyr-link type="verifies" target="28f2a3ec-ce79-43b6-b5aa-28db3fde576d"/>
    /// </tyr-item>
    #[test]
    fn text_without_references() {
        let a = "As <tyr-ref target=\"x\" show=\"key\">[X-1](a.md)</tyr-ref> says.";
        let b = "As <tyr-ref target=\"x\" show=\"key\" /> says.";
        assert_eq!(without_contents(a), without_contents(b));
        // What a reference names is counted apart (`Item::ref_targets`), resolved.
        assert_eq!(without_contents(a), "As <tyr-ref/> says.");
        assert_eq!(without_tags(a), "As [X-1](a.md) says.");
        assert_eq!(
            without_tags("<tyr-list>\n- <tyr-ref target=\"x\"/>\n</tyr-list>"),
            "\n- \n"
        );
        assert_eq!(without_refs(a), "As  says.");
    }
}
