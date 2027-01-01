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

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::autolink::{Found, Which};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::formats::{Views, title_as_markdown};
use crate::graph::{ItemRef, World};
use crate::model::AnchorStyle;
use crate::parse::Parsed;
use crate::scan::{Item, LineIndex, Project, Ref, RefList, RefQuery};

mod caption;
mod columns;
pub use caption::{Caption, Written, caption, likely_project, likely_projects, table_key, written};
use columns::Asks;
pub(crate) use columns::problem as column_problem;
pub use columns::{ColumnNames, Columns, columns, refused as columns_refused};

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
                        "<tyr-query> has no attribute '{other}' (it takes {}){}",
                        QUERY_ATTRIBUTES.join(", "),
                        crate::diagnostic::suggestion(other, &QUERY_ATTRIBUTES)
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

/// The anchor of each heading of `text` with its 0-based line, as renderers make them: tags
/// left out, entities decoded, backticks dropped, repeated anchors numbered (`intro`,
/// `intro-1`).
pub fn heading_anchors(text: &str, style: AnchorStyle) -> Vec<(usize, String)> {
    anchors_of(&crate::markdown::heading_lines(text), style)
}

/// A heading as [`crate::markdown::heading_lines`] gives it.
type Heading<'a> = (usize, usize, std::borrow::Cow<'a, str>);

/// [`heading_anchors`] of headings read already.
pub(crate) fn anchors_of(headings: &[Heading], style: AnchorStyle) -> Vec<(usize, String)> {
    anchors_by(headings, style, |title| title)
}

/// The anchors that tyr made before 0.2.0, whose titles left out brackets, stars and
/// underscores also where they are no markup, but in code and between two letters or digits.
pub(crate) fn earlier_anchors_of(headings: &[Heading]) -> Vec<(usize, String)> {
    anchors_by(headings, AnchorStyle::Github, |title| {
        let mut out = String::with_capacity(title.len());
        for (n, part) in title.split('`').enumerate() {
            if n % 2 == 1 {
                out.push_str(part);
                continue;
            }
            let mut rest = part;
            while let Some(at) = rest.find(['[', ']', '*', '_']) {
                let (before, marks) = rest.split_at(at);
                out.push_str(before);
                let c = marks.chars().next().expect("found");
                let after = marks.trim_start_matches(c);
                let run = &marks[..marks.len() - after.len()];
                if matches!(c, '*' | '_')
                    && before.ends_with(char::is_alphanumeric)
                    && after.starts_with(char::is_alphanumeric)
                {
                    out.push_str(run);
                }
                rest = after;
            }
            out.push_str(rest);
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    })
}

fn anchors_by(
    headings: &[Heading],
    style: AnchorStyle,
    read: impl Fn(String) -> String,
) -> Vec<(usize, String)> {
    // As github-slugger: a taken anchor gets the next free number.
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut anchors = Vec::new();
    for (line, _, heading) in headings {
        let mut plain = without_tags(heading);
        if plain.contains('&') {
            plain = crate::parse::decode_entities(&plain).into();
        }
        let mut title = read(crate::formats::clean_title(&plain));
        if title.contains('`') {
            title.retain(|c| c != '`');
        }
        let base = slug(&title, style);
        let mut anchor = base.clone();
        while seen.contains_key(&anchor) {
            let n = seen.get_mut(&base).expect("base is taken");
            *n += 1;
            anchor = format!("{base}-{n}");
        }
        seen.insert(anchor.clone(), 0);
        anchors.push((*line, anchor));
    }
    anchors
}

/// Give each item the anchor of its first heading, numbering repeated anchors in the file
/// as renderers do (`intro`, `intro-1`, `intro-2`).
pub(crate) fn set_anchors(items: &mut [Item], text: &str, style: AnchorStyle) {
    if items.is_empty() {
        return;
    }
    let mut anchors: Vec<(usize, String)> = (heading_anchors(text, style).into_iter())
        .map(|(line, a)| (line + 1, a))
        .collect();
    // Headings come in line order: an item's first is the first after its open tag's line.
    // Items do not nest: a heading is one item's at most, so it is moved, not copied.
    for it in items.iter_mut() {
        let first = anchors.partition_point(|(l, _)| {
            #[cfg(test)]
            crate::growth::step();
            *l <= it.line
        });
        it.anchor = anchors
            .get_mut(first)
            .filter(|(l, _)| *l <= it.end_line)
            .map(|(_, a)| std::mem::take(a))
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
                match l.columns {
                    Some(_) => {
                        "<tyr-table> in an ```xml tyr block, where rendered Markdown shows its \
                         rows as code; move it into the text"
                    }
                    None => {
                        "<tyr-list> in an ```xml tyr block, where rendered Markdown shows its \
                         items as code; move it into the text"
                    }
                }
                .into(),
            );
        }
        lists.push(RefList {
            columns: l.columns.as_deref().map(|c| {
                let names = c.split(',').map(str::trim).filter(|c| !c.is_empty());
                ColumnNames(names.map(str::to_string).collect())
            }),
            content: l
                .rows()
                .map(|r| content_lines(&views.data[r]))
                .unwrap_or_default(),
            indent: 0,
            fenced: false,
            file: rel.to_string(),
            line,
            col,
            end_line: idx.pos(text, l.close.start).0,
            item: l.item,
            layout: l.layout.clone(),
            hash: crate::scan::text_hash(&views.data[l.open.start..l.close.start]),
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

/// The item that reference `r`, written in project `k`, names, if it is loaded.
pub fn item_of(w: &World, k: usize, r: &Ref) -> Option<ItemRef> {
    let project = match &r.project {
        Some(id) => w.index_of(id)?,
        None => k,
    };
    let (item, _) = resolve(w.member(project)?.graph, &r.target)?;
    Some(ItemRef { project, item })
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
    if in_table(w.own().project, r) {
        // The table shows it.
        return String::new();
    }
    text_for(w, &r.file, t, r.show)
}

/// Whether reference `r` of `project` is a row of a `<tyr-table>`.
pub fn in_table(project: &Project, r: &Ref) -> bool {
    r.list.is_some_and(|l| project.lists[l].columns.is_some())
}

/// Whether a reference holds `want`: a self-closing one holds nothing.
fn holds(r: &Ref, want: &str) -> bool {
    r.content.as_deref().unwrap_or_default() == want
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
        Some(url) => format!("[{}]({url})", title_as_markdown(&label)),
        None => title_as_markdown(&label),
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

/// A field's value as text of a table shown: brackets and backslashes escaped, `<` as an entity
/// so that no tag starts in it. Its other Markdown stays the author's.
fn value_as_markdown(s: &str) -> String {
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
pub(crate) fn escape_url(s: &str) -> String {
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
/// once per snapshot (see [`crate::query::Memo`]).
pub fn query_rows(
    w: &World,
    k: usize,
    spec: &QuerySpec,
) -> std::result::Result<Vec<ItemRef>, QueryError> {
    let j = query_project(w, k, spec.project.as_deref())?;
    let m = w.member(j).expect("checked");
    let run = || {
        let with_obsolete = crate::api::list::mentions_obsolete(&spec.q);
        let candidates: Vec<usize> = (0..m.project.items.len())
            .filter(|&i| with_obsolete || !m.project.items[i].obsolete)
            .collect();
        crate::query::Query::compile(&spec.q)
            .and_then(|q| q.filter(w, j, m.graph, &candidates))
            .map_err(|e| e.message.clone())
    };
    let by_key = |found: &[usize]| {
        let keys: Vec<String> = (found.iter())
            .map(|&i| name(m.project, &m.project.items[i]))
            .collect();
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by(|&a, &b| natural_cmp(&keys[a], &keys[b]));
        order.into_iter().map(|i| found[i]).collect::<Vec<usize>>()
    };
    let sorted = spec.sort == Sort::Key;
    // Kept with the answer, sorted when asked: a list cut at its limit sorts nothing again.
    let found = match w.queries {
        None => run().map(|f| Arc::new(if sorted { by_key(&f) } else { f })),
        Some(memo) => {
            let kept = |key: &(usize, String, bool)| {
                let cache = memo.answers.lock().unwrap_or_else(|e| e.into_inner());
                cache.get(key).cloned()
            };
            let keep = |key: (usize, String, bool),
                        r: &std::result::Result<Arc<Vec<usize>>, String>| {
                let mut cache = memo.answers.lock().unwrap_or_else(|e| e.into_inner());
                cache.entry(key).or_insert_with(|| r.clone()).clone()
            };
            let plain = (j, spec.q.clone(), false);
            let found = match kept(&plain) {
                Some(r) => r,
                None => keep(plain, &run().map(Arc::new)),
            };
            match sorted {
                false => found,
                true => {
                    let key = (j, spec.q.clone(), true);
                    match kept(&key) {
                        Some(r) => r,
                        None => keep(key, &found.map(|f| Arc::new(by_key(&f)))),
                    }
                }
            }
        }
    }
    .map_err(QueryError::Invalid)?;
    let n = spec.limit.unwrap_or(usize::MAX).min(found.len());
    let rows: Vec<ItemRef> = (found[..n].iter())
        .map(|&i| ItemRef {
            project: j,
            item: i,
        })
        .collect();
    Ok(rows)
}

/// The items query `q` of project `k` lists, as [`query_rows`] finds them; refused as
/// invalid when `q` is written in an item of a selection type and calls `selected`: a
/// selection never depends on another (ADR 0047), so what it selects is not known, and no list
/// or table gets rows from it.
pub fn rows_of(w: &World, k: usize, q: &RefQuery) -> std::result::Result<Vec<ItemRef>, QueryError> {
    if let Some(m) = w.member(k)
        && let Some(t) = selection_calling_selected(m.project, q.item, &q.spec.q)
    {
        return Err(QueryError::Invalid(selection_refusal(t)));
    }
    query_rows(w, k, &q.spec)
}

/// Why query `spec`, written in project `k`, asks for what cannot be there
/// ([`crate::query::Query::refusal`]); `None` also where it cannot be told: the query does
/// not compile, or its project is not loaded.
pub fn refusal(w: &World, k: usize, spec: &QuerySpec) -> Option<String> {
    let j = query_project(w, k, spec.project.as_deref()).ok()?;
    let q = crate::query::Query::compile(&spec.q).ok()?;
    Some(q.refusal(w, j, false)?.for_document())
}

/// Why query `q` of the opened project has no answer now; `None` when it has one, be it that
/// it finds nothing. Not answered is: its attributes are not well formed, its project is not
/// listed or not available, it fails, or it asks for what cannot be there. What it finds then
/// says nothing of what it asks for, so no text is written from it (ADR 0015).
pub(crate) fn unanswered(w: &World, q: &RefQuery) -> Option<QueryError> {
    if !q.valid {
        return Some(QueryError::Invalid(
            "its attributes are not well formed".into(),
        ));
    }
    if let Err(e) = query_project(w, 0, q.spec.project.as_deref()) {
        return Some(e);
    }
    // What cannot be there says more than how the query fails by it.
    (refusal(w, 0, &q.spec).map(QueryError::Invalid)).or_else(|| rows_of(w, 0, q).err())
}

/// The first problem within `lines` of `file` for which a tag written there is not among the
/// queries and references read: one not closed, misspelt or with broken quotes. What such a
/// tag asks for is not known, so a table that holds one has no answer either.
pub(crate) fn unread_tag<'a>(
    p: &'a Project,
    file: &str,
    lines: std::ops::RangeInclusive<usize>,
) -> Option<&'a Diagnostic> {
    // One that is read, with a mistake in it, is judged by itself.
    let read = |d: &Diagnostic| {
        let at = |f: &str, line, col| f == d.file && (line, col) == (d.line, d.col);
        (p.queries.iter()).any(|q| at(&q.file, q.line, q.col))
            || (p.refs.iter()).any(|r| at(&r.file, r.line, r.col))
    };
    (p.diagnostics.iter()).find(|d| {
        d.file == file
            && lines.contains(&d.line)
            && match d.code {
                Code::UnterminatedNode
                | Code::UnterminatedItem
                | Code::NestedItem
                | Code::UnknownTag
                | Code::StrayClose => true,
                Code::MalformedTag | Code::MisplacedRef => !read(d),
                _ => false,
            }
    })
}

/// The project whose items query `q` of the opened project, which is [`unanswered`], asks for;
/// `None` where that cannot be told: its project is not listed, its attributes are not well
/// formed, or it names none, which the author may have forgotten.
pub(crate) fn asked(w: &World, q: &RefQuery) -> Option<usize> {
    let p = q.spec.project.as_deref().filter(|_| q.valid)?;
    query_project(w, 0, Some(p)).ok()
}

/// The selection type of item `item` of `project` when it is one and query `q` calls
/// `selected`, which such a query may not (ADR 0047).
pub fn selection_calling_selected<'a>(
    project: &'a Project,
    item: Option<usize>,
    q: &str,
) -> Option<&'a str> {
    let t = project.model.item_type(&project.items[item?].item_type)?;
    (t.selection && crate::query::calls_selected(q)).then_some(t.name.as_str())
}

/// Why a query in an item of selection type `ty` that calls `selected` lists nothing.
pub fn selection_refusal(ty: &str) -> String {
    format!(
        "a query in a selection item ({ty}) cannot call selected(): no selection depends on another"
    )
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
/// file). None when the text of `q` is to be empty ([`holds_rows`]).
pub fn query_lines(w: &World, q: &RefQuery, rows: &[ItemRef]) -> Vec<String> {
    if !holds_rows(w, q) {
        return Vec::new();
    }
    rows.iter()
        .map(|&t| format!("- {}", text_for(w, &q.file, t, q.spec.show)))
        .collect()
}

/// Whether the rows of query `q` stand between its tags: not when they are kept out of files
/// ([`writes_rows`]), nor in a table, which shows them. Its text is to be empty then, whatever it
/// finds.
fn holds_rows(w: &World, q: &RefQuery) -> bool {
    writes_rows(w, q.item, &q.file, q.line) && w.own().project.lists[q.list].columns.is_none()
}

/// Whether tyr writes the rows of the list or table at `line` of `file`, in item `item`: as the
/// model says for the file (`write_results`), and always those of a selection item, which are
/// what was reviewed: without them nobody sees that a selection changed (ADR 0047).
pub(crate) fn writes_rows(w: &World, item: Option<usize>, file: &str, line: usize) -> bool {
    w.own().project.model.writes_results(file)
        || in_selection(w, item)
        || in_unread(w, item, file, line)
}

/// What `tyr check --fix` writes in one query: the lines between its tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryFix {
    /// The query's place among the file's queries, in file order.
    pub nth: usize,
    /// The hash of its list as read ([`crate::scan::RefList::hash`]).
    pub was: String,
    pub lines: Vec<String>,
}

/// Whether query `q` of the opened project looks in a copy that is not the version the model
/// names: `check --fix` leaves its text, which may be that of the version, as it is.
fn of_another_version(w: &World, q: &RefQuery) -> bool {
    query_project(w, 0, q.spec.project.as_deref()).is_ok_and(|k| w.other_version(k))
}

/// Whether the text of query `q` of the opened project is left as it is written: what it
/// finds now is not what it asks for.
pub(crate) fn query_waits(w: &World, q: &RefQuery) -> bool {
    of_another_version(w, q) || left_as_written(w, q)
}

/// Whether the text of query `q` of the opened project stays, and is not stale, since what it
/// asks for is not there: it is [`unanswered`] or [`in_unread`], or, in a selection item, names a
/// key or a file that its project lacks, or another query of the item has no answer. What a
/// selection lost by that is to be seen until somebody says that it is right (ADR 0047).
pub(crate) fn left_as_written(w: &World, q: &RefQuery) -> bool {
    unanswered(w, q).is_some()
        || in_unread(w, q.item, &q.file, q.line)
        || selection_not_known(w, q.item)
        || in_selection(w, q.item)
            && !names_gone(
                w,
                q,
                &mut Present::default(),
                &crate::check::Conflicts::of(w),
            )
            .is_empty()
}

/// As [`left_as_written`], of table `li`: for one of its queries, a tag in it that is not read
/// ([`unread_tag`]), or a reference without a target or into a project not listed or not
/// available, in a selection item also one to an item that is not there.
pub(crate) fn table_left_as_written(w: &World, li: usize) -> bool {
    let own = w.own().project;
    let l = &own.lists[li];
    let selection = in_selection(w, l.item);
    let lost = |r: &Ref| match target(w, r) {
        Target::Unavailable(_) | Target::UnknownProject(_) | Target::Missing => true,
        Target::Dangling => selection,
        Target::Found { .. } => false,
    };
    in_unread(w, l.item, &l.file, l.line)
        || selection_not_known(w, l.item)
        || unread_tag(own, &l.file, l.line..=l.end_line).is_some()
        || (own.queries.iter()).any(|q| q.list == li && left_as_written(w, q))
        || (own.refs.iter()).any(|r| r.list == Some(li) && lost(r))
}

/// Whether the text of table `li` of the opened project is left as it is written, as
/// [`query_waits`].
pub(crate) fn table_waits(w: &World, li: usize) -> bool {
    table_of_another_version(w, li) || table_left_as_written(w, li)
}

/// As [`of_another_version`], of table `li`.
fn table_of_another_version(w: &World, li: usize) -> bool {
    let own = w.own().project;
    let other = |p: &Option<String>| {
        (p.as_deref().and_then(|p| w.index_of(p))).is_some_and(|k| w.other_version(k))
    };
    (own.queries.iter()).any(|q| q.list == li && of_another_version(w, q))
        || (own.refs.iter()).any(|r| r.list == Some(li) && other(&r.project))
}

/// The queries of the opened project whose text is not what they find, by file; not those
/// whose text waits ([`query_waits`]).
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
        let Ok(rows) = rows_of(w, 0, q) else {
            continue;
        };
        let lines = query_lines(w, q, &rows);
        if q.content.as_deref().unwrap_or_default() != lines.as_slice()
            && (!holds_rows(w, q) || !query_waits(w, q))
        {
            out.entry(q.file.clone()).or_default().push(QueryFix {
                nth: n,
                was: own.lists[q.list].hash.clone(),
                lines,
            });
        }
    }
    out
}

/// The keys of the items of the projects asked, and the files that hold them, each read once
/// for all queries.
#[derive(Default)]
pub(crate) struct Present {
    keys: HashMap<usize, HashSet<String>>,
    files: HashMap<usize, HashSet<String>>,
}

/// What a query names that its project may lack.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Named {
    Key,
    File,
}

/// `unknown-key` for each kind of name that query `q` of the opened project needs and its
/// project lacks: a key no item has, a file no item is in. None for a query that is
/// [`unanswered`].
pub(crate) fn names_gone(
    w: &World,
    q: &RefQuery,
    present: &mut Present,
    conflicts: &crate::check::Conflicts,
) -> Vec<Diagnostic> {
    let Ok(k) = query_project(w, 0, q.spec.project.as_deref()) else {
        return Vec::new();
    };
    let Ok(query) = crate::query::Query::compile(&q.spec.q) else {
        return Vec::new();
    };
    // Its rows wait then (`left_as_written`), where there are any.
    let rows = writes_rows(w, q.item, &q.file, q.line);
    let wait = match rows && in_selection(w, q.item) && !w.other_version(k) {
        true => ". Until then its rows stay as they are written",
        false => "",
    };
    [Named::Key, Named::File]
        .into_iter()
        .filter_map(|what| gone(w, k, &q.spec, (&query, what), present, conflicts))
        .map(|m| Diagnostic {
            item: None,
            file: q.file.clone(),
            line: q.line,
            col: q.col,
            severity: Severity::Warning,
            code: Code::UnknownKey,
            message: format!("<tyr-query q='{}'>: {m}{wait}", q.spec.q),
        })
        .collect()
}

/// Whether what stands at `line` of `file` of the opened project, in item `item`, belongs to an
/// item that may be a selection and is not read as one: below a tag that is not read, or in an
/// item of a type that the model has not. What it asks is not known to be asked for a selection,
/// so its rows, the trace of what was reviewed, stay as they are written.
fn in_unread(w: &World, item: Option<usize>, file: &str, line: usize) -> bool {
    let own = w.own().project;
    let host = item.map(|i| &own.items[i]);
    // An item that starts below the tag is one of its own.
    let below = |u: &crate::scan::Unread| {
        u.file == file && u.line <= line && host.is_none_or(|it| it.line <= u.line)
    };
    own.unread.iter().any(below)
        || host.is_some_and(|it| {
            own.model.item_type(&it.item_type).is_none()
                && !crate::scan::may_be_selection(&own.model, file, Some(&it.item_type)).is_empty()
        })
}

/// Whether `item` is a selection item of which it is not known what it selects: its rows wait
/// together, so that what came and went is told of the whole of it.
fn selection_not_known(w: &World, item: Option<usize>) -> bool {
    in_selection(w, item)
        && crate::query::Selections::of(w)
            .is_ok_and(|s| s.unknown.iter().any(|u| u.item.is_some() && u.item == item))
}

/// Whether item `item` of the opened project is a selection item.
pub(crate) fn in_selection(w: &World, item: Option<usize>) -> bool {
    let own = w.own().project;
    item.and_then(|i| own.model.item_type(&own.items[i].item_type))
        .is_some_and(|t| t.selection)
}

/// The keys or files that `query`, written as `spec` in the opened project, names and no item
/// of project `k` has or is in, in words with what to do; `None` when each is there, be it an
/// obsolete item's.
fn gone(
    w: &World,
    k: usize,
    spec: &QuerySpec,
    (query, what): (&crate::query::Query, Named),
    present: &mut Present,
    conflicts: &crate::check::Conflicts,
) -> Option<String> {
    let named = match what {
        Named::Key => query.keys_named(),
        Named::File => query.files_named(),
    };
    if named.is_empty() {
        return None;
    }
    let mut lacks = |j: usize| -> Option<Vec<&str>> {
        let p = w.member(j)?.project;
        let all = match what {
            Named::Key => present.keys.entry(j).or_insert_with(|| {
                (p.items.iter())
                    .map(|it| crate::graph::key_or_short(p, it))
                    .collect()
            }),
            Named::File => (present.files.entry(j))
                .or_insert_with(|| p.items.iter().map(|it| it.file.clone()).collect()),
        };
        Some(
            named
                .iter()
                .copied()
                .filter(|n| !all.contains(*n))
                .collect(),
        )
    };
    let gone = lacks(k)?;
    let first = gone.first()?;
    let pid = spec.project.as_deref().filter(|_| k != 0);
    if let Some(hidden) = conflicts.hiding(k, pid) {
        let more = match gone.len() - 1 {
            0 => String::new(),
            n => format!(" (and {n} more)"),
        };
        return Some(format!("it names {first}{more}, {hidden}"));
    }
    const SHOWN: usize = 5;
    let mut words: Vec<String> = gone.iter().take(SHOWN).map(|g| g.to_string()).collect();
    if gone.len() > SHOWN {
        words.push(format!("{} more", gone.len() - SHOWN));
    }
    let last = words.pop().unwrap_or_default();
    let which = match words.is_empty() {
        true => last,
        false => format!("{} or {last}", words.join(", ")),
    };
    let (which, thing) = match what {
        Named::Key => (format!("has the key {which}"), "key"),
        Named::File => (format!("is in {which}"), "path"),
    };
    let present = match gone.len() {
        1 => format!(
            "Write the present {thing}, or take it out (the whole query, if it asks for nothing else)"
        ),
        _ => format!(
            "Write the present {thing}s, or take them out (the whole query, if it asks for nothing else)"
        ),
    };
    if let Some(p) = pid.filter(|_| w.other_version(k)) {
        return Some(format!(
            "no item of project '{p}' as found here {which}{}",
            crate::check::FIRST_GET_IT
        ));
    }
    if let Some(p) = pid {
        let moved = match what {
            Named::Key => ".",
            Named::File => ": was the file renamed or moved?",
        };
        return Some(format!(
            "no item of project '{p}' as found here {which}{moved} Is that copy up to \
             date (`tyr projects` shows where it is and its commit)? If it is: {}{}",
            present[..1].to_lowercase(),
            &present[1..]
        ));
    }
    // Written without the project that has them.
    for x in &w.own().project.model.externals {
        let Some(lacks) = w.index_of(&x.id).and_then(&mut lacks) else {
            continue;
        };
        if gone.iter().all(|g| !lacks.contains(g)) {
            let how = match lacks.is_empty() {
                true => format!("add project=\"{}\" to the query's tag", x.id),
                false => format!(
                    "take it out here and list it with a query of its own, with project=\"{}\"",
                    x.id
                ),
            };
            let has = match what {
                Named::Key => "does",
                Named::File => "has one there",
            };
            return Some(format!(
                "no item here {which}, but project {} {has}: {how}",
                x.id
            ));
        }
    }
    let why = match what {
        Named::Key => "the key was changed, the item deleted, or it never was there",
        Named::File => "the file was renamed or moved, holds no item any more, or never was there",
    };
    Some(format!("no item {which}: {why}. {present}"))
}

/// The diagnostics about the queries of the opened project. Adds to `unchecked` the queries
/// over each external project that is not loaded, and to `told` the selection items whose
/// changes are said.
pub fn check_queries(
    w: &World,
    out: &mut Vec<Diagnostic>,
    unchecked: &mut BTreeMap<String, usize>,
    told: &mut HashSet<usize>,
) {
    let own = w.own().project;
    let conflicts = crate::check::Conflicts::of(w);
    let mut present = Present::default();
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
        let refused = refusal(w, 0, &q.spec);
        // A query in a selection item that calls `selected` is refused (ADR 0047).
        let rows = match rows_of(w, 0, q) {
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
                    format!("<tyr-query q='{}'>: {}", q.spec.q, refused.unwrap_or(m)),
                ));
                continue;
            }
        };
        let cannot_match = refused.is_some();
        if let Some(m) = refused {
            out.push(d(
                Severity::Error,
                Code::InvalidQuery,
                format!("<tyr-query q='{}'>: {m}", q.spec.q),
            ));
        }
        let gone = match cannot_match {
            true => Vec::new(),
            false => names_gone(w, q, &mut present, &conflicts),
        };
        let waits = cannot_match
            || !gone.is_empty() && in_selection(w, q.item)
            || in_unread(w, q.item, &q.file, q.line)
            || selection_not_known(w, q.item);
        out.extend(gone);
        // `text` is the text as read, without tyr's tags: looking for one there finds
        // nothing, which the query's rows would not show.
        if q.spec.q.contains("<tyr-")
            && crate::query::Query::compile(&q.spec.q).is_ok_and(|c| c.reads("text"))
        {
            out.push(d(
                Severity::Warning,
                Code::InvalidQuery,
                format!(
                    "<tyr-query q='{}'> looks for `<tyr-` in `text`, which holds the text without tyr's tags: use `data`, the text as written",
                    q.spec.q
                ),
            ));
        }
        let holds = holds_rows(w, q);
        // The rows of what is not there: said above, and the text stays.
        if waits && holds {
            continue;
        }
        let lines = query_lines(w, q, &rows);
        let have = q.content.as_deref().unwrap_or_default();
        if have == lines.as_slice() {
            continue;
        }
        let found = match rows.len() {
            1 => "1 item".to_string(),
            n => format!("{n} items"),
        };
        let message = if own.lists[q.list].columns.is_some() {
            "<tyr-query> in a table holds text, which the table shows; `tyr check --fix` removes it"
                .to_string()
        } else if !holds {
            "<tyr-query> holds text, which the model keeps out of files (`write_results: false`); \
             `tyr check --fix` removes it"
                .to_string()
        } else if let Some(changed) = selection_changed(w, q.item, told) {
            // Also of a list without rows: one that found nothing was written so.
            changed
        } else if have.is_empty() {
            format!("<tyr-query> has no text; `tyr check --fix` writes the {found} it finds")
        } else {
            format!(
                "<tyr-query>'s text is out of date: {}; `tyr check --fix` rewrites it",
                query_difference(have, &lines)
            )
        };
        let message = match holds && of_another_version(w, q) {
            true => crate::check::first_get_it(&message),
            false => message,
        };
        out.push(d(Severity::Warning, Code::StaleQuery, message));
    }
}

// ---------------------------------------------------------------------------------------------
// Tables

/// A child of a list or table: a reference or a query, by its index in the project's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Child {
    Ref(usize),
    Query(usize),
}

/// The children of list (or table) `li` of `project`, in file order.
pub fn children(project: &Project, li: usize) -> Vec<Child> {
    let mut out: Vec<((usize, usize), Child)> = Vec::new();
    for (r, x) in project.refs.iter().enumerate() {
        if x.list == Some(li) {
            out.push(((x.line, x.col), Child::Ref(r)));
        }
    }
    for (q, x) in project.queries.iter().enumerate() {
        if x.list == li {
            out.push(((x.line, x.col), Child::Query(q)));
        }
    }
    out.sort_by_key(|(at, _)| *at);
    out.into_iter().map(|(_, c)| c).collect()
}

/// A row of a table: an item, or a reference to none, as it reads (`SW-9 (missing)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    Item(ItemRef),
    Broken(String),
}

/// The rows of table `li` of project `k`: the targets of its references and the items its
/// queries find, in file order. A query that fails adds none (`tyr check` reports it).
pub fn table_rows(w: &World, k: usize, li: usize) -> Vec<Row> {
    match w.member(k) {
        Some(m) => rows_of_children(w, k, &children(m.project, li)),
        None => Vec::new(),
    }
}

/// [`table_rows`] of the table with the children `of`.
fn rows_of_children(w: &World, k: usize, of: &[Child]) -> Vec<Row> {
    let Some(m) = w.member(k) else {
        return Vec::new();
    };
    let p = m.project;
    let mut rows = Vec::new();
    for c in of {
        match *c {
            Child::Ref(r) => {
                let x = &p.refs[r];
                match target_in(w, k, &x.target, x.project.as_deref()) {
                    Target::Found { item, .. } => rows.push(Row::Item(item)),
                    Target::Missing => {}
                    _ => rows.push(Row::Broken(broken(&x.target, x.project.as_deref()))),
                }
            }
            Child::Query(q) => {
                let x = &p.queries[q];
                if x.valid
                    && let Ok(found) = rows_of(w, k, x)
                {
                    rows.extend(found.into_iter().map(Row::Item));
                }
            }
        }
    }
    rows
}

/// For each row of [`table_rows`]: whether a `<tyr-ref>` of the table names it (written
/// in the file, and removed with the table), rather than one of its queries finding it.
pub fn table_named(w: &World, k: usize, li: usize) -> Vec<bool> {
    let Some(m) = w.member(k) else {
        return Vec::new();
    };
    let p = m.project;
    let mut named = Vec::new();
    for c in children(p, li) {
        match c {
            Child::Ref(r) => {
                let x = &p.refs[r];
                if !matches!(
                    target_in(w, k, &x.target, x.project.as_deref()),
                    Target::Missing
                ) {
                    named.push(true);
                }
            }
            Child::Query(q) => {
                let x = &p.queries[q];
                if x.valid
                    && let Ok(found) = rows_of(w, k, x)
                {
                    named.extend(found.iter().map(|_| false));
                }
            }
        }
    }
    named
}

/// How many `<tyr-ref>` list `li` of `project` holds: the references written in its file,
/// which removing it whole takes along.
pub fn written_in(project: &Project, li: usize) -> usize {
    project.refs.iter().filter(|r| r.list == Some(li)).count()
}

/// The words for removing a list or table whole (`kind`) that holds `written` references:
/// what goes with it, as the web UI's button and the TUI's prompt say it.
pub fn removal(kind: &str, written: usize) -> String {
    match written {
        0 => format!("remove the {kind}"),
        1 => format!("remove the {kind} and its 1 written reference"),
        n => format!("remove the {kind} and its {n} written references"),
    }
}

/// The `<tyr-ref>` tag for a new reference to the item `id` (of the external project
/// `project`, by its model's id), as `tyr ref` writes it: self-closing, its text written
/// by `tyr check --fix`.
pub fn ref_tag(id: &str, project: Option<&str>, show: Show) -> String {
    let mut tag = format!("<tyr-ref target=\"{id}\"");
    if let Some(p) = project {
        tag.push_str(&format!(" project=\"{p}\""));
    }
    if show == Show::KeyTitle {
        tag.push_str(" show=\"key-title\"");
    }
    tag.push_str("/>");
    tag
}

/// The `<tyr-query>` tag for `q`: single-quoted (CEL strings are double-quoted), with `&`,
/// `<`, `>` and `'` written as entities, which tyr decodes when it reads the attribute.
pub fn query_tag(q: &str, sort: Option<&str>, limit: Option<usize>, show: Option<Show>) -> String {
    query_tag_in(q, None, sort, limit, show)
}

/// [`query_tag`] for a query over the external project `project` (by its whole id).
pub fn query_tag_in(
    q: &str,
    project: Option<&str>,
    sort: Option<&str>,
    limit: Option<usize>,
    show: Option<Show>,
) -> String {
    let q = q
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\'', "&apos;");
    let mut tag = format!("<tyr-query q='{q}'");
    if let Some(p) = project {
        tag.push_str(&format!(" project=\"{p}\""));
    }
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
    tag
}

/// A child's line in a list or table, as `tyr ref` adds it: from the line end `nl`, with
/// the line's `prefix` (a comment's marker, a blockquote's `>`). A query stands on its own
/// line, after a blank one in a list (so that it does not continue the item before it); a
/// reference in a list is a list item; in a table, children are plain lines. `first`:
/// right after the list's opening tag or a query, where a blank line makes what follows
/// read as a list (after a tag line, Markdown reads on as HTML).
pub fn child_line(tag: &str, prefix: &str, nl: &str, table: bool, first: bool) -> String {
    let blank = prefix.trim_end();
    if table {
        format!("{nl}{prefix}{tag}")
    } else if tag.starts_with("<tyr-query") {
        format!("{nl}{blank}{nl}{prefix}{tag}")
    } else if first {
        format!("{nl}{blank}{nl}{prefix}- {tag}")
    } else {
        format!("{nl}{prefix}- {tag}")
    }
}

/// A new list or table as `tyr ref` writes it, and the web editor at its caret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewBlock {
    /// From the opening tag's line (its `prefix` first) to the closing tag, without a
    /// line end before or after.
    pub text: String,
    /// The offset in `text` of the first child's tag.
    pub first: Option<usize>,
}

/// A new `<tyr-list>`, or with `table` (its columns) a `<tyr-table>`, holding the
/// children `tags` ([`ref_tag`], [`query_tag`]), each line starting with `prefix` and
/// ending with `nl`. Its references' text and its rows are written by `tyr check --fix`.
pub fn new_block(tags: &[String], table: Option<&str>, prefix: &str, nl: &str) -> NewBlock {
    let blank = prefix.trim_end();
    let mut text = match table {
        Some(columns) => format!("{prefix}<tyr-table columns=\"{columns}\">"),
        None => format!("{prefix}<tyr-list>"),
    };
    let mut first = None;
    let mut prev_query = true;
    for t in tags {
        let line = child_line(t, prefix, nl, table.is_some(), prev_query);
        prev_query = t.starts_with("<tyr-query");
        first.get_or_insert(text.len() + line.len() - t.len());
        text.push_str(&line);
    }
    if table.is_some() {
        text.push_str(&format!("{nl}{prefix}</tyr-table>"));
    } else {
        text.push_str(&format!("{nl}{blank}{nl}{prefix}</tyr-list>"));
    }
    NewBlock { text, first }
}

/// What is said of a table that names no columns.
pub(crate) const NO_COLUMNS: &str =
    "<tyr-table> needs columns, as `tyr list --select` names them: columns=\"key, title, status\"";

/// What is wrong with the columns of a new table that asks the projects `asked` (`None`: the one
/// it is written in), if anything: none given, or one that is neither a built-in name nor a field
/// (`is_field`) of any of them. For the web UI's form, which has no [`World`] and asks before it
/// inserts them, by the rule of [`columns::judge`].
pub fn column_problem_with(
    columns: &[String],
    asked: &[Option<&str>],
    is_field: impl Fn(&str) -> bool,
) -> Option<String> {
    if columns.is_empty() {
        return Some(NO_COLUMNS.to_string());
    }
    columns
        .iter()
        .find(|c| !crate::api::list::TABLE_COLUMNS.contains(&c.as_str()) && !is_field(c))
        .map(|c| {
            let asked: Vec<&str> = asked.iter().map(|p| p.unwrap_or("this project")).collect();
            format!(
                "<tyr-table> has column '{c}', which is no field of {} nor one of {}",
                asked.join(" or "),
                crate::api::list::TABLE_COLUMNS.join(", ")
            )
        })
}

/// A column's heading in `model`'s project: a field's `label`, else its name in the
/// model's `display.names` style (ADR 0037; the default reads `latency_ms` "Latency ms").
/// Without `display.names` or `display.words` in the model, a heading without a label is what tyr wrote
/// before (`heading`), so that no table already written goes stale; so is a name the
/// style leaves as written (`doc.x`, style `off`).
pub(crate) fn heading_in(model: &crate::model::Model, column: &str) -> String {
    if let Some(l) = model.column_label(column) {
        return l.to_string();
    }
    match model.column_name(column) {
        std::borrow::Cow::Owned(shown) if model.names_set => shown,
        _ => heading(column),
    }
}

/// A column's heading without a model: its name with a capital first letter, `_` as a
/// space.
pub fn heading(column: &str) -> String {
    let mut c = column.replace('_', " ");
    if let Some(f) = c.get(..1) {
        let up = f.to_uppercase();
        c.replace_range(..1, &up);
    }
    c
}

/// The value of `column` for `t`, as one line of text: the names `tyr list --select` takes
/// (`key` is the key, else the short id), else a field's value.
pub fn cell(w: &World, t: ItemRef, column: &str) -> String {
    let it = w.item(t);
    let m = w.member(t.project).expect("a found item");
    let refer = |r: ItemRef| {
        let n = name(w.member(r.project).expect("loaded").project, w.item(r));
        match w.member(r.project).and_then(|m| m.project.model.id.clone()) {
            Some(p) if r.project != t.project => format!("{p}:{n}"),
            _ => n,
        }
    };
    let v = match column {
        "key" => name(m.project, it),
        "id" => it.id.clone(),
        "short_id" => it.short_id().to_string(),
        "type" => it.item_type.clone(),
        "title" => it.title.clone(),
        "file" => it.file.clone(),
        "line" => it.line.to_string(),
        "text" => without_tags(&it.data).into_owned(),
        "obsolete" => if it.obsolete { "yes" } else { "no" }.to_string(),
        "links" | "linked_from" => {
            let out = column == "links";
            // A link into it counts from a project the model lists alone (SW-PROJ-15).
            let listed = crate::users::Listed::new(w);
            w.edges(t)
                .into_iter()
                .filter(|e| e.outgoing == out && (out || listed.sees(e.other.project)))
                .map(|e| format!("{} {}", w.link(&e).link_type, refer(e.other)))
                .collect::<Vec<_>>()
                .join(", ")
        }
        f => {
            let v = (it.fields.get(f))
                .map(crate::graph::value_text)
                .unwrap_or_default();
            // A value of several lines is cut to a cell's length (ADR 0027).
            if v.contains('\n') {
                let flat = v.split_whitespace().collect::<Vec<_>>().join(" ");
                return match flat.char_indices().nth(LONG_CELL) {
                    Some((at, _)) => format!("{}…", flat[..at].trim_end()),
                    None => flat,
                };
            }
            v
        }
    };
    v.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The characters a value of several lines keeps in a table's cell.
pub const LONG_CELL: usize = 80;

/// The cells of `rows` for `columns`: plain text, a broken reference in the first column.
pub fn table_cells(w: &World, columns: &[String], rows: &[Row]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|r| match r {
            Row::Item(t) => columns.iter().map(|c| cell(w, *t, c)).collect(),
            Row::Broken(b) => {
                let mut v = vec![String::new(); columns.len()];
                if let Some(first) = v.first_mut() {
                    *first = b.clone();
                }
                v
            }
        })
        .collect()
}

/// The lines tyr writes as the text of table `l` of the opened project, for its columns and
/// rows. In a Markdown file: a pipe table,
/// its `key` column a link to each item. In a source comment (ASCII): a grid of columns
/// two spaces apart under a row of dashes when it fits in `width` after the rows' prefix,
/// else one record per row (`Heading: value`, values aligned and wrapped, `---` between
/// records). None when `write_results` is false for the file, or the columns are invalid.
pub(crate) fn table_lines(w: &World, l: &RefList, of: &Columns, rows: &[Row]) -> Vec<String> {
    let own = w.own().project;
    let columns = of.names.as_slice();
    if !writes_rows(w, l.item, &l.file, l.line) || columns.is_empty() {
        return Vec::new();
    }
    let ft = own.model.file_type_for(Path::new(&l.file));
    let markdown = ft.is_some_and(|f| f.is_markdown());
    let width = ft
        .and_then(|f| f.line_width)
        .unwrap_or(crate::model::TABLE_WIDTH);
    let mut cells = table_cells(w, columns, rows);
    let headings = &of.headings;
    if markdown {
        for (row, r) in cells.iter_mut().zip(rows) {
            for (c, v) in row.iter_mut().enumerate() {
                *v = match columns[c].as_str() {
                    "title" => title_as_markdown(v),
                    _ => v.replace('\\', "\\\\").replace('<', "&lt;"),
                }
                .replace('|', "\\|");
                if let (Row::Item(t), "key") = (r, columns[c].as_str()) {
                    *v = text_for(w, &l.file, *t, Show::Key).replace('|', "\\|");
                }
            }
        }
        // (A table of its own items alone keeps every byte it had.)
        let escaped = headings.iter().map(|h| h.replace('|', "\\|")).collect();
        let headings = if of.own { headings } else { &escaped };
        return grid(headings, &cells, true);
    }
    // A tag in a value (a title quoting `<tyr-ref>`) is text, not a tag, in a comment too.
    for v in cells.iter_mut().flatten() {
        if v.contains("<tyr-") || v.contains("</tyr-") {
            *v = v
                .replace("<tyr-", "&lt;tyr-")
                .replace("</tyr-", "&lt;/tyr-");
        }
    }
    let lines = grid(headings, &cells, false);
    let longest = lines.iter().map(|x| x.chars().count()).max().unwrap_or(0);
    let lines = if l.indent + longest <= width {
        lines
    } else {
        records(headings, &cells, width.saturating_sub(l.indent))
    };
    if !l.fenced {
        return lines;
    }
    // Rendered documentation would run the rows together (and take the grid's dashes for
    // a heading underline): a text fence keeps them as written.
    let mut fenced = vec![String::new(), "```text".to_string()];
    fenced.extend(lines);
    fenced.extend(["```".to_string(), String::new()]);
    fenced
}

/// Rows as a grid: in Markdown a pipe table, else columns two spaces apart.
pub fn grid(headings: &[String], cells: &[Vec<String>], markdown: bool) -> Vec<String> {
    let n = headings.len();
    let widths: Vec<usize> = (0..n)
        .map(|c| {
            cells
                .iter()
                .map(|r| r[c].chars().count())
                .chain([headings[c].chars().count(), if markdown { 3 } else { 1 }])
                .max()
                .unwrap_or(1)
        })
        .collect();
    let pad = |s: &str, w: usize| format!("{s}{}", " ".repeat(w - s.chars().count()));
    let line = |vals: &[String]| -> String {
        let padded: Vec<String> = vals.iter().zip(&widths).map(|(v, w)| pad(v, *w)).collect();
        if markdown {
            format!("| {} |", padded.join(" | "))
        } else {
            padded.join("  ").trim_end().to_string()
        }
    };
    let rule: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
    let mut out = vec![line(headings)];
    out.push(if markdown {
        format!("| {} |", rule.join(" | "))
    } else {
        rule.join("  ")
    });
    out.extend(cells.iter().map(|r| line(r)));
    out
}

/// Rows as records, one `Heading: value` line per column, the values aligned after the
/// longest heading and wrapped to `width`, `---` between records.
fn records(headings: &[String], cells: &[Vec<String>], width: usize) -> Vec<String> {
    let label = headings
        .iter()
        .map(|h| h.chars().count())
        .max()
        .unwrap_or(0)
        + 2;
    let room = width.saturating_sub(label).max(20);
    let mut out = Vec::new();
    for (k, row) in cells.iter().enumerate() {
        if k > 0 {
            out.push("---".to_string());
        }
        for (h, v) in headings.iter().zip(row) {
            let head = format!("{h}:");
            let wrapped = wrap(v, room);
            let mut first = true;
            for part in wrapped {
                let lead = if first {
                    format!("{head}{}", " ".repeat(label - head.chars().count()))
                } else {
                    " ".repeat(label)
                };
                first = false;
                out.push(format!("{lead}{part}").trim_end().to_string());
            }
        }
    }
    out
}

/// `text` in lines of at most `width` characters, broken at spaces (a longer word alone on
/// its lines, cut). At least one line.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        let mut word = word.to_string();
        loop {
            let n = cur.chars().count();
            let wn = word.chars().count();
            if n == 0 && wn > width {
                let cut: String = word.chars().take(width).collect();
                word = word.chars().skip(width).collect();
                lines.push(cut);
                continue;
            }
            if n > 0 && n + 1 + wn > width {
                lines.push(std::mem::take(&mut cur));
                continue;
            }
            if n > 0 {
                cur.push(' ');
            }
            cur.push_str(&word);
            break;
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Lines as they are compared with a table's text: as the scan reads that text
/// ([`content_lines`]), so that a row starting with `>` compares equal too.
pub(crate) fn compared(lines: &[String]) -> Vec<String> {
    content_lines(&lines.join("\n"))
}

/// What `tyr check --fix` writes in one table: the lines of its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableFix {
    /// The table's place among the file's lists and tables, in file order.
    pub nth: usize,
    /// Its hash as read ([`crate::scan::RefList::hash`]).
    pub was: String,
    pub lines: Vec<String>,
}

/// The tables of the opened project whose text is not their rows as tyr writes them, by
/// file; not those whose text waits ([`table_waits`]).
pub fn table_fixes(w: &World) -> BTreeMap<String, Vec<TableFix>> {
    let own = w.own().project;
    let mut out: BTreeMap<String, Vec<TableFix>> = BTreeMap::new();
    let mut nth = 0;
    let mut file = "";
    for ((li, l), of) in (own.lists.iter().enumerate()).zip(columns::all_children(own)) {
        if l.file != file {
            file = &l.file;
            nth = 0;
        }
        let n = nth;
        nth += 1;
        let (columns, ..) = columns::columns_of(w, 0, li, &of);
        if columns.names.is_empty() {
            continue;
        }
        let lines = table_lines(w, l, &columns, &rows_of_children(w, 0, &of));
        if compared(&lines) != l.content
            && (!writes_rows(w, l.item, &l.file, l.line) || !table_waits(w, li))
        {
            out.entry(l.file.clone()).or_default().push(TableFix {
                nth: n,
                was: l.hash.clone(),
                lines,
            });
        }
    }
    out
}

/// Whether table `li` of the opened project holds the text tyr writes for it; none is written
/// where a column is wrong.
pub fn table_current(w: &World, li: usize) -> bool {
    let own = w.own().project;
    let of = children(own, li);
    let (columns, ..) = columns::columns_of(w, 0, li, &of);
    let lines = || table_lines(w, &own.lists[li], &columns, &rows_of_children(w, 0, &of));
    columns.names.is_empty() || compared(&lines()) == own.lists[li].content
}

/// How the finding of a selection item whose selection changed starts.
const SELECTION_CHANGED: &str = "its selection changed since it was written";

/// Whether the message of a finding says that the selection of an item changed.
pub(crate) fn says_selection_changed(message: &str) -> bool {
    message.contains(SELECTION_CHANGED)
}

/// What a stale text in `item` says when that is a selection item which selects something else
/// than is written: once for the item, whose changes are found over all its lists and tables.
fn selection_changed(w: &World, item: Option<usize>, told: &mut HashSet<usize>) -> Option<String> {
    let item = item.filter(|&i| in_selection(w, Some(i)) && told.insert(i))?;
    let changes = crate::query::Changes::of(w, item)?;
    Some(format!(
        "{SELECTION_CHANGED} ({}); review it, then `tyr check --fix`",
        changes.words()
    ))
}

/// The diagnostics about the tables of the opened project: a column that no project it asks has,
/// text not what tyr writes. Leaves out the changes of the selection items `told` already. Adds
/// to `unchecked` the columns that cannot be judged without each project that is not loaded.
pub fn check_tables(
    w: &World,
    out: &mut Vec<Diagnostic>,
    unchecked: &mut BTreeMap<String, usize>,
    told: &mut HashSet<usize>,
) {
    let own = w.own().project;
    for ((li, l), of) in (own.lists.iter().enumerate()).zip(columns::all_children(own)) {
        let (columns, judged, asks) = columns::columns_of(w, 0, li, &of);
        if judged.open > 0 {
            for p in asks.away {
                *unchecked.entry(p).or_insert(0) += judged.open;
            }
        }
        if let Some(message) = judged.wrong {
            out.push(Diagnostic {
                item: None,
                file: l.file.clone(),
                line: l.line,
                col: l.col,
                severity: Severity::Error,
                code: Code::MalformedTag,
                message,
            });
        }
        if columns.names.is_empty() {
            continue;
        }
        // As `table_current`, the rows found once.
        let rows = rows_of_children(w, 0, &of);
        if compared(&table_lines(w, l, &columns, &rows)) == l.content {
            continue;
        }
        let writes = writes_rows(w, l.item, &l.file, l.line);
        // The query, the reference or the missing project is reported, and the text stays.
        if writes && table_left_as_written(w, li) {
            continue;
        }
        let n = match rows.len() {
            1 => "1 row".to_string(),
            n => format!("{n} rows"),
        };
        let message = if !writes {
            "<tyr-table> holds text, which the model keeps out of files (`write_results: false`); \
             `tyr check --fix` removes it"
                .to_string()
        } else if l.content.is_empty() {
            format!("<tyr-table> has no text; `tyr check --fix` writes its {n}")
        } else if let Some(changed) = selection_changed(w, l.item, told) {
            changed
        } else {
            format!(
                "<tyr-table>'s text is out of date: its {n} {} not written as they are now; \
                 `tyr check --fix` rewrites all text after its last child",
                if rows.len() == 1 { "is" } else { "are" }
            )
        };
        let message = match writes && table_of_another_version(w, li) {
            true => crate::check::first_get_it(&message),
            false => message,
        };
        out.push(Diagnostic {
            item: None,
            file: l.file.clone(),
            line: l.line,
            col: l.col,
            severity: Severity::Warning,
            code: Code::StaleTable,
            message,
        });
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

/// [`display`] for text of project `k`, whose bare targets are that project's items; the
/// project's autolinks shown as links too (ADR 0031), every rule: a document's prose.
pub fn display_in(w: &World, k: usize, text: &str) -> String {
    display_with(w, k, text, Which::All, None)
}

/// The text of item `r` as a reader sees it: [`display_in`] with the autolinks its type
/// names.
pub fn display_item(w: &World, r: ItemRef) -> String {
    let it = w.item(r);
    let t = (w.member(r.project)).and_then(|m| m.project.model.item_type(&it.item_type));
    let which = t.map_or(Which::All, |t| t.autolinks_here());
    let selection = t.filter(|t| t.selection).map(|t| t.name.as_str());
    display_with(w, r.project, &it.data, which, selection)
}

/// A `markdown` field's value of item `r` as a reader sees it: with the autolinks that
/// apply to the field (ADR 0031). Other fields' values are not Markdown: see
/// [`field_autolinks`].
pub fn display_field(w: &World, r: ItemRef, field: &str, value: &str) -> String {
    match field_which(w, r, field) {
        Some(which) => autolinked(w, r.project, value, which).into_owned(),
        None => value.to_string(),
    }
}

/// The autolinks in a `text` field's value of item `r`, for a front end that shows the
/// value as plain text with links in it: none unless the field names rules.
pub fn field_autolinks(w: &World, r: ItemRef, field: &str, value: &str) -> Vec<Found> {
    match (field_which(w, r, field), w.member(r.project)) {
        (Some(which), Some(m)) => {
            m.project
                .model
                .autolinks
                .find(value, which, &known_key(w, r.project))
        }
        _ => Vec::new(),
    }
}

/// The autolinks in item `r`'s text and in its long fields' values, in that order, for
/// a front end that offers them to open.
pub fn item_autolinks(w: &World, r: ItemRef) -> Vec<Found> {
    let Some(m) = w.member(r.project) else {
        return Vec::new();
    };
    let model = &m.project.model;
    if model.autolinks.is_empty() {
        return Vec::new();
    }
    let it = w.item(r);
    let Some(t) = model.item_type(&it.item_type) else {
        return Vec::new();
    };
    let is_key = known_key(w, r.project);
    let mut out = model.autolinks.find(&it.data, t.autolinks_here(), &is_key);
    for f in t.fields.iter().filter(|f| f.kind.is_long()) {
        if let Some(v) = it.fields.get(&f.name).and_then(|v| v.as_str()) {
            out.extend(model.autolinks.find(v, f.autolinks_here(), &is_key));
        }
    }
    out
}

/// Which autolinks apply to a long field of `r`'s type; `None` for no such field.
fn field_which<'w>(w: &World<'w>, r: ItemRef, field: &str) -> Option<Which<'w>> {
    let m = w.member(r.project)?;
    let f = m
        .project
        .model
        .item_type(&w.item(r).item_type)?
        .field(field)?;
    f.kind.is_long().then(|| f.autolinks_here())
}

/// `text` of project `k` with its model's autolinks `which` names written as Markdown
/// links.
fn autolinked<'a>(w: &World, k: usize, text: &'a str, which: Which) -> Cow<'a, str> {
    match w.member(k) {
        Some(m) if !m.project.model.autolinks.is_empty() => {
            m.project
                .model
                .autolinks
                .apply(text, which, &known_key(w, k))
        }
        _ => Cow::Borrowed(text),
    }
}

/// Whether `s` in a text of project `k` names an item of that project or of one its model
/// lists: a key (a unique field's value), an id or a unique short id
/// ([`crate::autolink::names_an_item`]). Such a mention is the item's, not another tool's.
fn known_key<'a>(w: &'a World, k: usize) -> impl Fn(&str) -> bool + 'a {
    let listed = crate::users::Listed::of(w, k);
    let seen: Vec<_> = (0..w.members.len())
        .filter(|&j| listed.sees(j))
        .filter_map(|j| w.member(j))
        .collect();
    move |s: &str| {
        let members = || seen.iter();
        crate::autolink::names_an_item(
            s,
            |v| members().any(|m| m.graph.unique_values.contains_key(v)),
            members().map(|m| m.graph.sorted_ids()),
        )
    }
}

/// `selection`: the type of the selection item the text is of, whose queries may not
/// call `selected` (ADR 0047).
fn display_with(w: &World, k: usize, text: &str, which: Which, selection: Option<&str>) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?(/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    // Autolinks first, on the text as written: they leave tyr's tags alone.
    let text = &*autolinked(w, k, text, which);
    if !text.contains("<tyr-") {
        return text.to_string();
    }
    let text = &*display_tables(w, k, text, selection);
    let text = &*display_queries(w, k, text, selection);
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
                title_as_markdown(&label(w, item, show)),
                address(w, item)
            ),
            _ if target.is_empty() => String::new(),
            _ => title_as_markdown(&broken(&target, project.as_deref())),
        }
    });
    without_tags(&out).into_owned()
}

/// `text` with each `<tyr-table>` (tags, children and the text tyr wrote) made a pipe table
/// of its rows as they are now, the `key` column a `[KEY](tyr:…)` link. A query that fails
/// adds no rows: its reason stands below the table, or in its place when it has no row.
fn display_tables<'a>(
    w: &World,
    k: usize,
    text: &'a str,
    selection: Option<&str>,
) -> std::borrow::Cow<'a, str> {
    if !text.contains("<tyr-table") {
        return std::borrow::Cow::Borrowed(text);
    }
    outside_code(text, &TABLE, |text, c| {
        let attrs_of = |node: &str| {
            crate::parse::attr_spans(node, 0..node.len())
                .map(|(a, _)| a)
                .unwrap_or_default()
        };
        let open = format!(
            "<tyr-table{}>",
            &text[c.get(1).expect("attributes").range()]
        );
        let columns: Vec<String> = attrs_of(&open)
            .iter()
            .find(|a| a.name == "columns")
            .map(|a| {
                a.value
                    .split(',')
                    .map(|c| c.trim().to_string())
                    .filter(|c| !c.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        if columns.is_empty() {
            return String::new();
        }
        let body = c.get(3).map_or("", |b| &text[b.range()]);
        let mut rows = Vec::new();
        let mut failed: Vec<String> = Vec::new();
        let (mut asked, mut named) = (Vec::new(), 0);
        // The projects it asks, whose names stand above the columns.
        let mut projects: Vec<Option<String>> = Vec::new();
        let mut unclear = false;
        for m in CHILD.captures_iter(body) {
            let node = m.get(0).expect("whole").as_str();
            let open_end = node.find('>').map_or(node.len(), |p| p + 1);
            let attrs = attrs_of(&node[..open_end]);
            if &m[1] == "ref" {
                let get = |n: &str| {
                    attrs
                        .iter()
                        .find(|a| a.name == n)
                        .map(|a| a.value.trim().to_string())
                };
                let target = crate::scan::canonical_id(&get("target").unwrap_or_default());
                let project = get("project").filter(|p| !p.is_empty());
                projects.push(project.clone());
                named += usize::from(!target.is_empty());
                unclear |= target.is_empty();
                match target_in(w, k, &target, project.as_deref()) {
                    Target::Found { item, .. } => rows.push(Row::Item(item)),
                    _ if target.is_empty() => {}
                    _ => rows.push(Row::Broken(broken(&target, project.as_deref()))),
                }
            } else {
                let spec = QuerySpec::from_attrs(
                    attrs.iter().map(|a| (a.name.as_str(), a.value.as_str())),
                );
                let found = (spec.clone().map_err(QueryError::Invalid))
                    .and_then(|spec| shown_rows(w, k, &spec, selection));
                projects.extend(spec.as_ref().ok().map(|s| s.project.clone()));
                unclear |= spec.is_err();
                asked.push(match spec {
                    Ok(spec) => caption::Asked::new(w, k, spec, found.clone()),
                    Err(_) => caption::Asked::malformed(),
                });
                match found {
                    Ok(found) => rows.extend(found.into_iter().map(Row::Item)),
                    Err(e) => {
                        let why = query_failed(&e);
                        if !failed.contains(&why) {
                            failed.push(why);
                        }
                    }
                }
            }
        }
        // A tag among its children that is not read; its rows follow them.
        let unread = (CHILD.replace_all(body, "").lines().map(str::trim))
            .find(|l| !l.is_empty())
            .is_some_and(|l| l.starts_with("<tyr-"));
        let mut asks = Asks::of(w, k, projects.iter().map(Option::as_deref));
        asks.unclear |= unclear || unread;
        if columns::judge(w, k, &asks, &columns).wrong.is_some() {
            return "*A table without valid columns (see `tyr check`).*".into();
        }
        // A paragraph each: what its queries ask and find above it, why not below.
        let above = Caption::new(&asked, named, unread).map(|c| as_plain(&c.line(CAPTION)));
        let failed = failed.join("\n\n");
        if rows.is_empty() {
            let above = above.unwrap_or_else(|| "*No item matches the table.*".into());
            return match failed.is_empty() {
                true => above,
                false => format!("{above}\n\n{failed}"),
            };
        }
        let above = above.map_or(String::new(), |a| format!("\n{a}\n"));
        let mut cells = table_cells(w, &columns, &rows);
        for (row, r) in cells.iter_mut().zip(&rows) {
            for (c, v) in row.iter_mut().enumerate() {
                *v = match columns[c].as_str() {
                    "title" => title_as_markdown(v),
                    _ => value_as_markdown(v),
                }
                .replace('|', "\\|");
                if let (Row::Item(t), "key") = (r, columns[c].as_str()) {
                    *v = format!(
                        "[{}]({})",
                        title_as_markdown(&cell(w, *t, "key")),
                        address(w, *t)
                    )
                    .replace('|', "\\|");
                }
            }
        }
        let headings: Vec<String> = (columns::headings(w, &asks, &columns).into_iter())
            .map(|h| h.replace('|', "\\|"))
            .collect();
        let table = grid(&headings, &cells, true).join("\n");
        match failed.is_empty() {
            true => format!("{above}\n{table}\n"),
            false => format!("{above}\n{table}\n\n{failed}\n"),
        }
    })
}

/// Why a query shown in text lists nothing, as a reader sees it: the reason without the
/// lines that point into the query, its characters no Markdown.
fn query_failed(e: &QueryError) -> String {
    let why = e.message();
    let why = why.lines().next().unwrap_or_default().trim_end();
    format!("(query: {})", as_plain(why))
}

/// How many characters the line above a table in an item's text has at most: what is asked
/// is cut to that.
const CAPTION: usize = 100;

/// `text` as Markdown that reads as it is written.
fn as_plain(text: &str) -> String {
    let mut out = String::new();
    let mut before = ' ';
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        // An `_` within a word is no emphasis, and a tag must not start here.
        let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric());
        let plain = c == '_' && word(Some(before)) && word(rest.peek().copied());
        match c {
            '<' if rest.clone().take(4).eq("tyr-".chars()) => out.push_str("&lt;"),
            '\\' | '[' | ']' | '*' | '_' | '`' | '~' | '$' | '<' if !plain => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
        before = c;
    }
    out
}

/// `text` with each `<tyr-query>` (tags and the text tyr wrote) made the items it finds
/// now, one `- [label](tyr:…)` line each, as [`display_in`] shows references.
fn display_queries<'a>(
    w: &World,
    k: usize,
    text: &'a str,
    selection: Option<&str>,
) -> std::borrow::Cow<'a, str> {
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
            .and_then(|spec| Ok((shown_rows(w, k, &spec, selection)?, spec.show)));
        match rows {
            Ok((rows, _)) if rows.is_empty() => "*No item matches the query.*".to_string(),
            Ok((rows, show)) => rows
                .iter()
                .map(|&t| {
                    format!(
                        "- [{}]({})",
                        title_as_markdown(&label(w, t, show)),
                        address(w, t)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n"),
            Err(e) => query_failed(&e),
        }
    })
}

/// The items a query shown in text lists, as [`rows_of`] finds them for the text of a
/// selection item of type `selection`.
fn shown_rows(
    w: &World,
    k: usize,
    spec: &QuerySpec,
    selection: Option<&str>,
) -> std::result::Result<Vec<ItemRef>, QueryError> {
    match selection {
        Some(t) if crate::query::calls_selected(&spec.q) => {
            Err(QueryError::Invalid(selection_refusal(t)))
        }
        _ => query_rows(w, k, spec),
    }
}

/// The queries of the opened project that list item `t`, in file order.
pub fn listing_queries<'a>(w: &World<'a>, t: ItemRef) -> Vec<&'a RefQuery> {
    w.own()
        .project
        .queries
        .iter()
        .filter(|q| q.valid && rows_of(w, 0, q).is_ok_and(|rows| rows.contains(&t)))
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
    /// The target as read.
    pub was: String,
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
        // Whose id does not stand for it: left whole, for what it names is all that says which
        // item is meant.
        if !crate::linktext::sound(w, item) {
            continue;
        }
        let content = expected(w, r, item);
        if !w.other_version(item.project) && (by_key || !holds(r, &content)) {
            out.entry(r.file.clone()).or_default().push(RefFix {
                was: r.target.clone(),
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
    /// Not checked: no target attribute, an unknown project, or one not available, or an item
    /// of this project whose id another one has or which is no UUID.
    Unchecked,
}

/// The state of reference `r` of the opened project.
pub fn state(w: &World, r: &Ref) -> State {
    match target(w, r) {
        Target::Found { item, .. }
            if item.is_local() && crate::linktext::unsettled(w, item).is_some() =>
        {
            State::Unchecked
        }
        Target::Found { by_key: true, .. } => State::Stale,
        Target::Found { item, .. } => {
            if holds(r, &expected(w, r, item)) {
                State::Current
            } else {
                State::Stale
            }
        }
        Target::Dangling => State::Dangling,
        Target::Missing | Target::UnknownProject(_) | Target::Unavailable(_) => State::Unchecked,
    }
}

/// What to write in the tag of a `target` (beside `project`, when it has one) that names its
/// project as a command does, `PROJECT:ITEM`: a tag has an attribute of its own for the project.
/// `None` for any other target. Whether the item is there is said only where it was found, by
/// its id then.
pub(crate) fn project_in_target(w: &World, target: &str, project: Option<&str>) -> Option<String> {
    let (named, item) = target.rsplit_once(':')?;
    let (named, item) = (named.trim(), item.trim());
    if item.is_empty() {
        return None;
    }
    let own = w.own().project.model.id.as_deref();
    let listed = w
        .own()
        .project
        .model
        .externals
        .iter()
        .map(|x| x.id.as_str());
    let all: Vec<&str> = own.into_iter().chain(listed).collect();
    let id = match all.iter().find(|id| **id == named) {
        Some(id) => *id,
        // By its last part, as a command takes it, where one project ends so.
        None => {
            let mut ends = (all.iter()).filter(|id| id.rsplit('/').next() == Some(named));
            match (ends.next(), ends.next()) {
                (Some(id), None) => *id,
                _ => return None,
            }
        }
    };
    if project.is_some_and(|p| p != id) {
        return None;
    }
    let of = (own != Some(id)).then_some(id);
    let (item, but) = match target_of(w, item, of) {
        Target::Found { item, .. } => (w.item(item).id.clone(), String::new()),
        Target::Dangling => (
            item.to_string(),
            format!("; no item {item} is found there, so look for the one meant first"),
        ),
        _ => (item.to_string(), String::new()),
    };
    Some(match of {
        Some(p) => format!(
            "a tag names the project in an attribute of its own: write target=\"{item}\" \
             project=\"{p}\"{but}"
        ),
        None => format!(
            "a tag names an item of its own project without the project: write \
             target=\"{item}\"{but}"
        ),
    })
}

/// `dangling-ref`: the target as written, the text it reads (the key it meant, often),
/// and the command that removes it from where it is written.
fn dangling_message(w: &World, conflicts: &crate::check::Conflicts, r: &Ref) -> String {
    let own = w.own();
    let reads = match r.content.as_deref().map(str::trim) {
        Some(c) if !c.is_empty() && c != r.target => format!(" (it reads \"{c}\")"),
        _ => String::new(),
    };
    let from = match r.item {
        Some(i) => crate::graph::unique_name(own.project, own.graph, &own.project.items[i]),
        None => r.file.clone(),
    };
    let from = crate::api::name_word(&from);
    if let Some(write) = project_in_target(w, &r.target, r.project.as_deref()) {
        return format!("reference to {}{reads}: {write}", r.target);
    }
    match &r.project {
        Some(p) => {
            let hidden = w.index_of(p).and_then(|k| conflicts.hiding(k, Some(p)));
            if let Some(hidden) = hidden {
                return format!("reference to {}{reads}, {hidden}", r.target);
            }
            if w.index_of(p).is_some_and(|k| w.other_version(k)) {
                return format!(
                    "reference to {}{reads}, which is not in project '{p}' as found here{}",
                    r.target,
                    crate::check::FIRST_GET_IT
                );
            }
            return crate::hint!(
                "reference to {}{reads}, which is not in project '{p}' as found here. Is that \
                 copy up to date (`tyr projects` shows where it is and its commit)? If it is, point the \
                 reference at the item meant, or remove it (`tyr ref {} --remove {}`)",
                r.target,
                from,
                crate::api::name_word(&r.target)
            );
        }
        None => {
            // Written without the project that has it.
            let has: Vec<&str> = (own.project.model.externals.iter())
                .map(|x| x.id.as_str())
                .filter(|p| matches!(target_of(w, &r.target, Some(p)), Target::Found { .. }))
                .collect();
            if let [first, ..] = has.as_slice() {
                return format!(
                    "reference to {}{reads}, which this project does not have but {} does: \
                     add project=\"{first}\" to its tag",
                    r.target,
                    has.join(" and "),
                );
            }
        }
    }
    if let Some(hidden) = conflicts.hiding(0, None) {
        return format!("reference to {}{reads}, {hidden}", r.target);
    }
    crate::hint!(
        "reference to {}{reads}, which no item here has: bring the item back if it was lost, \
         point the reference at the item meant, or remove it (`tyr ref {} --remove {}`)",
        r.target,
        from,
        crate::api::name_word(&r.target)
    )
}

/// Where a query's text (`have`) differs from what the query gives (`want`), line by line
/// (1 the first line of its text): the first line that differs, missing or left over, and
/// how many more do. The lines both start and end with are left out first, so that one
/// item more or less is one line.
fn query_difference(have: &[String], want: &[String]) -> String {
    let start = (have.iter().zip(want)).take_while(|(h, w)| h == w).count();
    let end = (have[start..].iter().rev().zip(want[start..].iter().rev()))
        .take_while(|(h, w)| h == w)
        .count();
    let (h, w) = (
        &have[start..have.len() - end],
        &want[start..want.len() - end],
    );
    let differ = (0..h.len().max(w.len()))
        .filter(|&k| h.get(k) != w.get(k))
        .count();
    let n = start + 1;
    let first = match (h.first(), w.first()) {
        (Some(h), Some(w)) => format!("its line {n} reads \"{h}\" where the query gives \"{w}\""),
        (None, Some(w)) => format!("its line {n} is missing: the query gives \"{w}\""),
        (Some(h), None) => format!("its line {n} \"{h}\" is left over"),
        (None, None) => return "its lines differ only in how they are written".into(),
    };
    match differ.saturating_sub(1) {
        0 => first,
        1 => format!("{first} (and 1 more line)"),
        more => format!("{first} (and {more} more lines)"),
    }
}

/// The diagnostics about the references of the opened project. Adds to `unchecked` the
/// references into each external project that is not loaded.
pub fn check(w: &World, out: &mut Vec<Diagnostic>, unchecked: &mut BTreeMap<String, usize>) {
    let own = w.own().project;
    let conflicts = crate::check::Conflicts::of(w);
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
                    dangling_message(w, &conflicts, r),
                ));
                continue;
            }
            Target::Found { item, by_key } => (item, by_key),
        };
        let m = w.member(item.project).expect("a found target");
        let it = w.item(item);
        let mut shown = crate::graph::unique_name(m.project, m.graph, it);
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
        let first = crate::linktext::unsettled(w, item);
        if first.is_some() && item.is_local() {
            // `duplicate-id` or `invalid-id` is the cause, and says what to do.
            continue;
        }
        let fix = |does: &str| match &first {
            Some(first) => first.clone(),
            // In another project: nothing here gives it one.
            None if it.id.is_empty() && !item.is_local() => {
                "it has no id yet: `tyr check --fix` there gives it one, then `tyr check --fix` \
                 here writes it"
                    .to_string()
            }
            None => format!("`tyr check --fix` {does}"),
        };
        let want = expected(w, r, item);
        let message = if by_key {
            Some(format!(
                "reference names {shown} by {}; {}",
                if r.target.len() >= 8 && it.id.starts_with(&r.target.to_lowercase()) {
                    "short id"
                } else {
                    "key"
                },
                fix("writes its id")
            ))
        } else if holds(r, &want) {
            None
        } else if want.is_empty() {
            Some(format!(
                "reference to {shown} in a table holds text, which the table shows; \
                 {}",
                fix("removes it")
            ))
        } else {
            match r.content.as_deref() {
                None => Some(format!(
                    "reference to {shown} has no text; {}",
                    fix("writes it")
                )),
                Some(c) if c.trim().is_empty() => Some(format!(
                    "reference to {shown} has no text; {}",
                    fix("writes it")
                )),
                Some(c) if c != want => Some(format!(
                    "reference to {shown} is out of date: it reads \"{c}\" where tyr \
                         writes \"{want}\"; {}",
                    fix("rewrites it")
                )),
                Some(_) => None,
            }
        };
        if let Some(message) = message {
            let message = match w.other_version(item.project) {
                true => crate::check::first_get_it(&message),
                false => message,
            };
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

/// A `<tyr-table>` node: its attributes (1), and its body (3) unless self-closing.
static TABLE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#"(?s)<tyr-table\b((?:[^>"']|"[^"]*"|'[^']*')*?)(/>|>(.*?)</tyr-table>)"#)
        .expect("valid regex")
});

/// A reference or query node, in a table's body.
static CHILD: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r#"(?s)<tyr-(ref|query)\b(?:[^>"']|"[^"]*"|'[^']*')*?(?:/>|>.*?</tyr-(?:ref|query)>)"#,
    )
    .expect("valid regex")
});

/// Each table in `text` made its attributes and its children, without the text tyr wrote.
fn tables_without_text(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains("<tyr-table") {
        return std::borrow::Cow::Borrowed(text);
    }
    outside_code(text, &TABLE, |text, c| {
        let attrs = &text[c.get(1).expect("attributes").range()];
        let body = c.get(3).map_or("", |b| &text[b.range()]);
        let kids: String = CHILD.find_iter(body).map(|m| m.as_str()).collect();
        format!("<tyr-table{attrs}>{kids}</tyr-table>")
    })
}

/// Text with its reference and list tags removed and their content kept: what titles are
/// taken from.
pub fn without_tags(data: &str) -> std::borrow::Cow<'_, str> {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"</?tyr-(?:ref|list|query|table)\b(?:[^>"']|"[^"]*"|'[^']*')*>"#)
            .expect("valid regex")
    });
    if !data.contains("<tyr-") {
        return std::borrow::Cow::Borrowed(data);
    }
    // A table's text is rows tyr wrote, not the item's words.
    let data = tables_without_text(data);
    match outside_code(&data, &RE, |_, _| String::new()) {
        std::borrow::Cow::Borrowed(_) => data,
        std::borrow::Cow::Owned(s) => std::borrow::Cow::Owned(s),
    }
}

/// Text as a reader sees it, for the CEL `text`: [`without_tags`], and each Markdown link
/// as its label (`[SW-1](sw.md#latency)` reads `SW-1`), outside code.
pub fn as_read(data: &str) -> std::borrow::Cow<'_, str> {
    static LINK: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\[([^\]\n]*)\]\([^)\s]*(?:\s+"[^"\n]*")?\)"#).expect("valid regex")
    });
    let data = without_tags(data);
    if !data.contains("](") {
        return data;
    }
    match outside_code(&data, &LINK, |t, c| {
        t[c.get(1).expect("label").range()].to_string()
    }) {
        std::borrow::Cow::Borrowed(_) => data,
        std::borrow::Cow::Owned(s) => std::borrow::Cow::Owned(s),
    }
}

/// Text with every reference, query and table left out, tags and content: what stays the
/// same when `tyr check --fix` rewrites references.
pub fn without_refs(data: &str) -> std::borrow::Cow<'_, str> {
    let data = if data.contains("<tyr-table") {
        outside_code(data, &TABLE, |_, _| String::new())
    } else {
        std::borrow::Cow::Borrowed(data)
    };
    match without_refs_only(&data) {
        std::borrow::Cow::Borrowed(_) => data,
        std::borrow::Cow::Owned(s) => std::borrow::Cow::Owned(s),
    }
}

fn without_refs_only(data: &str) -> std::borrow::Cow<'_, str> {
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
    // A table counts by its columns and children, not the rows tyr wrote.
    let data = tables_without_text(data);
    let data = if data.contains("<tyr-query") {
        // A query counts by what it asks, not by the items it found when tyr wrote them.
        std::borrow::Cow::Owned(
            outside_code(&data, &QUERY, |text, c| {
                let attrs = c.get(1).expect("attributes").range();
                format!("<tyr-query{}/>", &text[attrs])
            })
            .into_owned(),
        )
    } else {
        data
    };
    if !data.contains("<tyr-ref") {
        return data;
    }
    match outside_code(&data, &RE, |_, _| "<tyr-ref/>".to_string()) {
        std::borrow::Cow::Borrowed(_) => data,
        std::borrow::Cow::Owned(s) => std::borrow::Cow::Owned(s),
    }
}

/// The text of an item for its review as it would read with each reference to an item of
/// `keys` (key → id) typed as that item's key: the same before and after `check --fix` writes
/// plain keys as references, and only then.
pub(crate) fn as_plain_keys(
    data: &str,
    keys: &std::collections::HashMap<String, String>,
) -> String {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?s)<tyr-ref\s+target="([^"]*)"\s*(?:/>|>.*?</tyr-ref>)"#)
            .expect("valid regex")
    });
    let by_id: std::collections::HashMap<&str, &str> = (keys.iter())
        .map(|(k, id)| (id.as_str(), k.as_str()))
        .collect();
    let text = outside_code(data, &RE, |text, c| {
        let target = &c[1];
        match by_id.get(target) {
            Some(key) => key.to_string(),
            None if keys.contains_key(target) => target.to_string(),
            None => text[c.get(0).expect("a match").range()].to_string(),
        }
    });
    without_contents(&text).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="54456c6c-7cc3-4b52-b8ff-58c7f646bf46" type="unittest">
    /// Text as readers see it shows autolinks beside references: an item's text with its
    /// type's rules, a `markdown` field with the field's, a `text` field only when it names
    /// rules, a document's prose with all; an external item takes its own project's rules,
    /// not the home project's; a key tyr knows stays as written; the item's text and fields
    /// as written are unchanged.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn autolinks_as_readers_see_them() {
        let d = tempfile::tempdir().unwrap();
        let (home, other) = (d.path().join("home"), d.path().join("other"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(
            home.join("tyr-model.yaml"),
            concat!(
                "id: t/home\nexternals:\n  - {id: t/other, path: ../other}\n",
                "autolinks:\n",
                "  - {name: bug, match: 'BUG-(\\d+)', url: 'https://issues.example.com/BUG-$1'}\n",
                "  - {name: wiki, match: 'WIKI-(\\d+)', url: 'https://wiki.example.com/$1'}\n",
                "items:\n  - name: r\n    autolinks: [bug]\n    fields:\n",
                "      - {name: key, type: string, unique: true}\n",
                "      - {name: why, type: markdown, autolinks: [wiki]}\n",
                "      - {name: notes, type: text}\n",
                "      - {name: log, type: text, autolinks: [bug]}\n",
            ),
        )
        .unwrap();
        std::fs::write(
            home.join("a.md"),
            concat!(
                "Prose: BUG-1 and WIKI-2.\n\n",
                "<tyr-item id=\"00000000-0000-4000-8000-000000000001\" type=\"r\" key=\"BUG-9\">\n",
                "Text: BUG-1, WIKI-2, BUG-9 and <tyr-ref target=\"00000000-0000-4000-8000-000000000001\"/>.\n",
                "<tyr-field name=\"why\">Why: BUG-1, WIKI-2.</tyr-field>\n",
                "<tyr-field name=\"notes\">Notes: BUG-1.</tyr-field>\n",
                "<tyr-field name=\"log\">Log: BUG-1.</tyr-field>\n",
                "</tyr-item>\n",
            ),
        )
        .unwrap();
        std::fs::write(
            other.join("tyr-model.yaml"),
            concat!(
                "id: t/other\n",
                "autolinks:\n",
                "  - {name: cr, match: 'CR-(\\d+)', url: 'https://cr.example.com/$1'}\n",
                "items:\n  - name: c\n",
            ),
        )
        .unwrap();
        std::fs::write(
            other.join("c.md"),
            "<tyr-item id=\"00000000-0000-4000-8000-000000000002\" type=\"c\">\nOther: CR-3 and BUG-1.\n</tyr-item>\n",
        )
        .unwrap();
        let snap = crate::api::Snapshot::load(&home).unwrap();
        let w = snap.world();
        let own = ItemRef::local(0);
        let bug = "[BUG-1](https://issues.example.com/BUG-1)";
        assert_eq!(
            display_item(&w, own),
            format!(
                "Text: {bug}, WIKI-2, BUG-9 and [BUG-9](tyr:00000000-0000-4000-8000-000000000001)."
            )
        );
        assert_eq!(
            display_field(&w, own, "why", "Why: BUG-1, WIKI-2."),
            "Why: BUG-1, [WIKI-2](https://wiki.example.com/2)."
        );
        assert_eq!(field_autolinks(&w, own, "notes", "Notes: BUG-1."), []);
        let log = field_autolinks(&w, own, "log", "Log: BUG-1.");
        assert_eq!(
            (log[0].range.clone(), log[0].url.as_str()),
            (5..10, "https://issues.example.com/BUG-1")
        );
        assert_eq!(
            item_autolinks(&w, own)
                .iter()
                .map(|f| f.url.as_str())
                .collect::<Vec<_>>(),
            [
                "https://issues.example.com/BUG-1",
                "https://wiki.example.com/2",
                "https://issues.example.com/BUG-1",
            ]
        );
        assert_eq!(
            display_in(&w, 0, "Prose: BUG-1 and WIKI-2."),
            format!("Prose: {bug} and [WIKI-2](https://wiki.example.com/2).")
        );
        // An external item: its own project's rules, not this one's.
        let k = w.index_of("t/other").unwrap();
        let ext = ItemRef {
            project: k,
            item: 0,
        };
        assert_eq!(
            display_item(&w, ext),
            "Other: [CR-3](https://cr.example.com/3) and BUG-1."
        );
        // As written, everywhere else.
        let it = w.item(own);
        assert!(it.data.starts_with("Text: BUG-1, WIKI-2"), "{}", it.data);
        assert_eq!(it.fields["why"], "Why: BUG-1, WIKI-2.");
    }

    /// <tyr-item id="665e1d2a-46c4-4019-8cf1-bc4ae96a68a6" type="unittest">
    /// Text as a reader sees it shows why a query of a table fails, any failure and each
    /// once: below the rows its other children give, or in the table's place when it has
    /// none. Above stands the line of what its queries ask and find, which says "nothing
    /// found" only of queries that have an answer: not of a value that cannot be there, nor
    /// beside a tag that is not read.
    /// <tyr-link type="verifies" target="a9821e23-943c-4fd0-ab15-6e4960161bff"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_table_shows_why_its_query_fails() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: r\n    fields:\n      - {name: key, type: string, unique: true}\n",
        )
        .unwrap();
        std::fs::write(
            d.path().join("a.md"),
            "<tyr-item id=\"00000000-0000-4000-8000-000000000001\" type=\"r\" key=\"R-1\">\nA.\n</tyr-item>\n",
        )
        .unwrap();
        let snap = crate::api::Snapshot::load(d.path()).unwrap();
        let w = snap.world();
        let table = |children: &str| {
            display_in(
                &w,
                0,
                &format!("<tyr-table columns=\"key\">\n{children}\n</tyr-table>"),
            )
        };
        let named = "<tyr-ref target=\"00000000-0000-4000-8000-000000000001\"/>";
        let unknown = "<tyr-query q='type == \"r\"' project=\"t/x\"/>";
        let why = "(query: project 't/x' is not listed under externals in the model)";
        let row = "| [R-1](tyr:00000000-0000-4000-8000-000000000001) |";
        let s = table(&format!("{named}\n{unknown}\n{unknown}"));
        assert!(s.contains(row), "{s}");
        assert!(s.trim_end().ends_with(&format!(" |\n\n{why}")), "{s}");
        assert_eq!(s.matches(why).count(), 1, "{s}");
        let line = "not known · t/x where type == \"r\"";
        assert_eq!(table(unknown).trim(), format!("{line}\n\n{why}"));
        assert!(
            table(&format!("{named}\n{unknown}"))
                .contains(&format!("{line} · and 1 row by reference\n"))
        );
        let s = table(&format!("{unknown}\n<tyr-query q='type =='/>"));
        assert_eq!(s.matches("(query: ").count(), 2, "{s}");
        // The reason's first line, as plain text: no emphasis, entity or lost character.
        assert!(s.contains("\\<input>:1:8") && !s.contains("| type"), "{s}");
        let e = QueryError::Invalid("a *b* _c_ d_e `f` <tyr-ref/>\n | g".into());
        assert_eq!(
            query_failed(&e),
            "(query: a \\*b\\* \\_c\\_ d_e \\`f\\` &lt;tyr-ref/>)"
        );
        assert_eq!(
            table("<tyr-query q='type == \"r\" && key == \"x_\"'/>").trim(),
            "nothing found · where type == \"r\" && key == \"x\\_\""
        );
        // What cannot be there is not found to be nothing.
        let s = table("<tyr-query q='type == \"x\"'/>");
        assert!(s.contains("not known: ") && !s.contains("nothing"), "{s}");
        // Nor what a tag asks that is not read; one in a row is a row's.
        let s = table("<tyr-query q='type == \"r\"'/>\n<tyr-qury q='true'/>\n\n| a |");
        assert!(s.contains("1 item, the rest not known: a tag"), "{s}");
        let s = table("<tyr-query q='type == \"r\"'/>\n\n| Key |\n<tyr-x");
        assert!(s.contains("\n1 item · where"), "{s}");
        // Without a query, no line.
        assert!(!table(named).contains("item"));
        assert_eq!(table("").trim(), "*No item matches the table.*");
    }

    /// <tyr-item id="673d0796-825e-4cec-aedc-982980bf61fa" type="unittest">
    /// Autolinks leave what names an item of the project or one it lists as written: a key, another
    /// unique field's value, a value a match lies inside (`#12` in `PR-#12`), a short id, of
    /// this project and of an external one; a longer match that holds a key as a part is
    /// linked.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn autolinks_skip_names_of_items() {
        let d = tempfile::tempdir().unwrap();
        let (home, other) = (d.path().join("home"), d.path().join("other"));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(
            home.join("tyr-model.yaml"),
            concat!(
                "id: t/home\nexternals:\n  - {id: t/other, path: ../other}\n",
                "autolinks:\n",
                "  - {name: long, match: '\\d+-[A-Z]+-\\d+', url: 'https://wiki.example.com/id/$0'}\n",
                "  - {name: any, match: '[A-Z]+-\\d+', url: 'https://issues.example.com/browse/$0'}\n",
                "  - {name: hash, match: '\\b[0-9a-f]{8}\\b', url: 'https://wiki.example.com/c/$0'}\n",
                "  - {name: pr, match: '#\\d+', url: 'https://issues.example.com/pull/$0'}\n",
                "items:\n  - name: r\n    fields:\n",
                "      - {name: key, type: string, unique: true}\n",
                "      - {name: alias, type: string, unique: true}\n",
            ),
        )
        .unwrap();
        std::fs::write(
            home.join("a.md"),
            concat!(
                "<tyr-item id=\"3f2a9c1d-5b7e-4c0a-9d1e-2b3c4d5e6f70\" type=\"r\" key=\"SW-REF-24\" alias=\"OLD-7\">\nA.\n</tyr-item>\n\n",
                "<tyr-item id=\"9b8c7d6e-0000-4000-8000-000000000002\" type=\"r\" key=\"AB-12\" alias=\"PR-#12\">\nB.\n</tyr-item>\n",
            ),
        )
        .unwrap();
        std::fs::write(
            other.join("tyr-model.yaml"),
            "id: t/other\nitems:\n  - name: c\n    fields:\n      - {name: key, type: string, unique: true}\n",
        )
        .unwrap();
        std::fs::write(
            other.join("c.md"),
            "<tyr-item id=\"e5e5e5e5-0000-4000-8000-000000000003\" type=\"c\" key=\"REG-5\">\nC.\n</tyr-item>\n",
        )
        .unwrap();
        let snap = crate::api::Snapshot::load(&home).unwrap();
        let w = snap.world();
        assert_eq!(
            display_in(
                &w,
                0,
                "SW-REF-24, REF-24, OLD-7, REG-5, 3f2a9c1d, e5e5e5e5, PR-#12; 42-AB-12, BUG-1, 0badcafe, #12."
            ),
            concat!(
                "SW-REF-24, [REF-24](https://issues.example.com/browse/REF-24), OLD-7, REG-5, ",
                "3f2a9c1d, e5e5e5e5, PR-#12; [42-AB-12](https://wiki.example.com/id/42-AB-12), ",
                "[BUG-1](https://issues.example.com/browse/BUG-1), ",
                "[0badcafe](https://wiki.example.com/c/0badcafe), ",
                "[#12](https://issues.example.com/pull/%2312)."
            )
        );
    }

    /// <tyr-item id="69839314-c1bf-44b3-820e-ed06d53acdf0" type="unittest">
    /// Anchors are named as GitHub and GitLab name them, and repeated headings in a file are
    /// numbered; an item takes the anchor of its first heading.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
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

    /// <tyr-item id="309c12bd-7ce7-4815-86dc-bf12cd622323" type="unittest">
    /// Removing a list or table whole names the written references it takes along, and a
    /// table's rows say which of them a reference names.
    /// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_removal_names_the_written_references() {
        assert_eq!(removal("list", 0), "remove the list");
        assert_eq!(
            removal("table", 1),
            "remove the table and its 1 written reference"
        );
        assert_eq!(
            removal("table", 3),
            "remove the table and its 3 written references"
        );
    }

    /// <tyr-item id="5d5e8d18-3b1a-4e0c-bab1-63284843c20a" type="unittest">
    /// A stale query's text against what the query gives: the first line that differs,
    /// missing or left over, and how many more do, the lines both start and end with left
    /// out.
    /// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn query_differences() {
        let l = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            query_difference(&l(&["- A", "- B"]), &l(&["- A", "- C"])),
            "its line 2 reads \"- B\" where the query gives \"- C\""
        );
        assert_eq!(
            query_difference(&l(&["- X", "- B", "- Y"]), &l(&["- A", "- B", "- C"])),
            "its line 1 reads \"- X\" where the query gives \"- A\" (and 1 more line)"
        );
        assert_eq!(
            query_difference(&l(&["- A"]), &l(&["- A", "- B"])),
            "its line 2 is missing: the query gives \"- B\""
        );
        assert_eq!(
            query_difference(&l(&["- A", "- B", "- C"]), &l(&["- A"])),
            "its line 2 \"- B\" is left over (and 1 more line)"
        );
        // One item more at the top is one line missing, not every line changed.
        assert_eq!(
            query_difference(&l(&["- B", "- C"]), &l(&["- A", "- B", "- C"])),
            "its line 1 is missing: the query gives \"- A\""
        );
    }

    /// <tyr-item id="0c4e7a2d-91b3-4f5a-8d6e-2b7c9a1f3e58" type="unittest">
    /// A table's rows as a grid (pipe table in Markdown, columns two spaces apart in a
    /// comment) and as records (values aligned after the longest heading, wrapped there,
    /// `---` between records); headings from column names; a table counts in the
    /// fingerprint by its columns and children, not its rows, and titles leave it out.
    /// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
    /// </tyr-item>
    #[test]
    fn table_grids_and_records() {
        let h = vec![heading("key"), heading("linked_from")];
        assert_eq!(h, ["Key", "Linked from"]);
        let cells = vec![
            vec!["A-1".to_string(), "x".to_string()],
            vec!["A-10".to_string(), "a longer value".to_string()],
        ];
        assert_eq!(
            grid(&h, &cells, false),
            [
                "Key   Linked from",
                "----  --------------",
                "A-1   x",
                "A-10  a longer value"
            ]
        );
        assert_eq!(
            grid(&h, &cells, true)[..2],
            ["| Key  | Linked from    |", "| ---- | -------------- |"]
        );
        let long = vec![
            "A-1".to_string(),
            "one two three four five six seven eight nine ten eleven".to_string(),
        ];
        let r = records(&h, &[long, cells[0].clone()], 40);
        assert_eq!(
            r,
            [
                "Key:         A-1",
                "Linked from: one two three four five six",
                "             seven eight nine ten eleven",
                "---",
                "Key:         A-1",
                "Linked from: x",
            ]
        );
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 4), [""]);

        let a =
            "x\n<tyr-table columns=\"key\">\n<tyr-query q='true'/>\nKey\n---\nA-1\n</tyr-table>\n";
        let b =
            "x\n<tyr-table columns=\"key\">\n<tyr-query q='true'/>\nKey\n---\nA-2\n</tyr-table>\n";
        assert_eq!(without_contents(a), without_contents(b));
        let c = a.replace("columns=\"key\"", "columns=\"key, title\"");
        assert_ne!(without_contents(a), without_contents(&c));
        assert_eq!(without_tags(a), "x\n\n");
        assert_eq!(without_refs(a), "x\n\n");
    }

    /// <tyr-item id="bb795ab9-0cc2-4e67-bce5-f2b70bebba44" type="unittest">
    /// A query's attributes are read with their defaults (`key-title`, file order) and
    /// malformed ones refused with what they take; keys sort with numbers as numbers; a
    /// query counts in the fingerprint by its attributes, not its text; title text leaves
    /// out query tags.
    /// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
    /// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"></tyr-link>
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
    /// <tyr-link type="verifies" target="28f2a3ec-ce79-43b6-b5aa-28db3fde576d"></tyr-link>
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

    /// <tyr-item id="c6c8487b-e97c-43b7-b484-907e9c80fde7" type="unittest">
    /// A new list's and table's text, written in one place for `ref` and the web editor:
    /// references as list items, a query after a blank line, a table's children as plain
    /// lines, and a comment's prefix and CRLF on every line, as `ref` wrote them before.
    /// <tyr-link type="verifies" target="f13a314b-93b1-4286-b32b-731d138e0626"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_blocks_as_ref_writes_them() {
        let tags = [
            ref_tag("a1", None, Show::Key),
            ref_tag("b2", Some("regs"), Show::KeyTitle),
            query_tag("type == 'x' && a < b", Some("key"), Some(5), None),
        ];
        assert_eq!(
            tags[1],
            "<tyr-ref target=\"b2\" project=\"regs\" show=\"key-title\"/>"
        );
        assert_eq!(
            tags[2],
            "<tyr-query q='type == &apos;x&apos; &amp;&amp; a &lt; b' sort=\"key\" limit=\"5\"/>"
        );
        let list = new_block(&tags, None, "", "\n");
        assert_eq!(
            list.text,
            concat!(
                "<tyr-list>\n",
                "\n",
                "- <tyr-ref target=\"a1\"/>\n",
                "- <tyr-ref target=\"b2\" project=\"regs\" show=\"key-title\"/>\n",
                "\n",
                "<tyr-query q='type == &apos;x&apos; &amp;&amp; a &lt; b' sort=\"key\" limit=\"5\"/>\n",
                "\n",
                "</tyr-list>"
            )
        );
        assert_eq!(list.first, Some("<tyr-list>\n\n- ".len()));
        let table = new_block(&tags[..1], Some("key, title, status"), "// ", "\r\n");
        assert_eq!(
            table.text,
            concat!(
                "// <tyr-table columns=\"key, title, status\">\r\n",
                "// <tyr-ref target=\"a1\"/>\r\n",
                "// </tyr-table>"
            )
        );
        let commented = new_block(&tags[2..], None, "// ", "\r\n");
        assert_eq!(
            commented.text,
            concat!(
                "// <tyr-list>\r\n",
                "//\r\n",
                "// <tyr-query q='type == &apos;x&apos; &amp;&amp; a &lt; b' sort=\"key\" limit=\"5\"/>\r\n",
                "//\r\n",
                "// </tyr-list>"
            )
        );
        assert_eq!(new_block(&[], None, "", "\n").first, None);
        assert_eq!(
            column_problem_with(&["key".into(), "asil".into()], &[None], |c| c == "asil"),
            None
        );
        assert!(
            column_problem_with(&["size".into()], &[Some("t/platform"), None], |_| false)
                .is_some_and(
                    |m| m.contains("'size', which is no field of t/platform or this project nor")
                )
        );
    }
}
