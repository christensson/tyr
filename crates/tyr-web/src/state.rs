//! The app's state, shared through Leptos' context: the server's hello, the route, the
//! project's items (one `list --full` per revision), the check, and the live feed.

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{Value, json};
use tyr_core::api::delta::Delta;
use tyr_core::api::point::{Answer, Place, PointRequest};
use tyr_core::api::wire::{CheckCounts, Event, Hello, Source};

use crate::api;

/// The perspectives, in the order of the header and keys 1–8.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Persp {
    #[default]
    Browse,
    Document,
    Search,
    Check,
    Review,
    Impact,
    Log,
    Model,
}

impl Persp {
    pub const ALL: [Persp; 8] = [
        Persp::Browse,
        Persp::Document,
        Persp::Search,
        Persp::Check,
        Persp::Review,
        Persp::Impact,
        Persp::Log,
        Persp::Model,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Persp::Browse => "Browse",
            Persp::Document => "Document",
            Persp::Search => "Search",
            Persp::Check => "Check",
            Persp::Review => "Review",
            Persp::Impact => "Impact",
            Persp::Log => "Log",
            Persp::Model => "Model",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Persp::Browse => "browse",
            Persp::Document => "doc",
            Persp::Search => "search",
            Persp::Check => "check",
            Persp::Review => "review",
            Persp::Impact => "impact",
            Persp::Log => "log",
            Persp::Model => "model",
        }
    }
    pub fn from_slug(s: &str) -> Option<Persp> {
        Persp::ALL.into_iter().find(|p| p.slug() == s)
    }
}

/// What a view chooses once it has loaded, for a place an agent pointed at.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// Review: this link, as written in `item`.
    Link {
        item: String,
        link_type: String,
        target: String,
    },
    /// Impact: this item's changes since `base`.
    Change { item: String, base: Option<String> },
    /// Check: only the problems in this item (by id) or file.
    Problems {
        item: Option<String>,
        file: Option<String>,
        label: String,
    },
}

/// Where a place is shown, what the view then picks, and why it is shown elsewhere when
/// this project cannot show it (no version control, no reviewed links).
pub fn place_route(
    place: &Place,
    project: &str,
    index: &Index,
    vcs: bool,
    review: bool,
) -> (Route, Option<Pick>, Option<String>) {
    let mut r = Route {
        project: project.to_string(),
        persp: Persp::Browse,
        item: None,
        file: None,
        q: None,
    };
    let name = |i: &str| index.find(i).map_or_else(|| i.to_string(), Row::name);
    let in_doc = |r: &mut Route, item: &str| {
        r.persp = Persp::Document;
        r.file = index.find(item).map(|row| row.file.clone());
    };
    match place {
        Place::Item { item, perspective } => {
            r.item = Some(name(item));
            match perspective.as_deref().and_then(Persp::from_slug) {
                Some(Persp::Document) => in_doc(&mut r, item),
                Some(p) => r.persp = p,
                None => {}
            }
            (r, None, None)
        }
        Place::Document { file, line } => {
            r.persp = Persp::Document;
            r.file = Some(file.clone());
            // The item at the line, else the last before it: the document opens there.
            r.item = line.and_then(|l| {
                index
                    .rows
                    .iter()
                    .filter(|x| x.file == *file && x.line <= l)
                    .max_by_key(|x| x.line)
                    .map(Row::name)
            });
            (r, None, None)
        }
        Place::Perspective { perspective } => {
            r.persp = Persp::from_slug(perspective).unwrap_or(Persp::Browse);
            (r, None, None)
        }
        Place::Link {
            item,
            link_type,
            target,
        } => {
            r.item = Some(name(item));
            if !review {
                let why = format!(
                    "{}: this project reviews no links (no link type has `review: true`)",
                    place.label()
                );
                return (r, None, Some(why));
            }
            r.persp = Persp::Review;
            let pick = Pick::Link {
                item: item.clone(),
                link_type: link_type.clone(),
                target: target.clone(),
            };
            (r, Some(pick), None)
        }
        Place::Change { item, base } => {
            r.item = Some(name(item));
            if !vcs {
                let why = format!(
                    "{}: Impact needs version control (`vcs: git` in tyr-model.yaml)",
                    place.label()
                );
                return (r, None, Some(why));
            }
            r.persp = Persp::Impact;
            let id = index
                .find(item)
                .map_or_else(|| item.clone(), |x| x.id.clone());
            (
                r,
                Some(Pick::Change {
                    item: id,
                    base: base.clone(),
                }),
                None,
            )
        }
        Place::Problems { item, file } => {
            r.persp = Persp::Check;
            r.item = item.as_deref().map(name);
            let id = item.as_deref().map(|i| {
                index
                    .find(i)
                    .map_or_else(|| i.to_string(), |x| x.id.clone())
            });
            let label = match (&r.item, file) {
                (Some(n), _) => n.clone(),
                (None, Some(f)) => f.clone(),
                (None, None) => String::new(),
            };
            let pick = (id.is_some() || file.is_some()).then(|| Pick::Problems {
                item: id,
                file: file.clone(),
                label,
            });
            (r, pick, None)
        }
        Place::Unknown => (
            r,
            None,
            Some("a place this version of tyr cannot show".into()),
        ),
    }
}

/// Where the app is: `/p/{project}/{perspective}[/{file}]?item=KEY`, or
/// `/p/{project}/item/{KEY}` (Browse, focused), as `tyr webui ITEM` opens it; Search
/// adds what was searched, `&q=…`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Route {
    pub project: String,
    pub persp: Persp,
    pub item: Option<String>,
    pub file: Option<String>,
    /// What Search searches for (only in Search).
    pub q: Option<String>,
}

impl Route {
    pub fn url(&self) -> String {
        let path = |p: &str| p.split('/').map(encode).collect::<Vec<_>>().join("/");
        let mut u = format!("/p/{}/{}", path(&self.project), self.persp.slug());
        if let Some(f) = &self.file {
            u.push('/');
            u.push_str(&path(f));
        }
        let mut sep = '?';
        if let Some(i) = &self.item {
            u.push(sep);
            u.push_str("item=");
            u.push_str(&encode(i));
            sep = '&';
        }
        if let Some(q) = self.q.as_ref().filter(|_| self.persp == Persp::Search) {
            u.push(sep);
            u.push_str("q=");
            u.push_str(&encode(q));
        }
        u
    }

    /// Read the browser's address; `ids` are the served projects' ids (they hold `/`).
    pub fn parse(path: &str, search: &str, ids: &[String], home: &str) -> Route {
        let mut r = Route {
            project: home.to_string(),
            persp: Persp::Browse,
            item: None,
            file: None,
            q: None,
        };
        let param = |name: &str| {
            search
                .trim_start_matches('?')
                .split('&')
                .find_map(|kv| kv.strip_prefix(name))
                .map(decode)
                .filter(|i| !i.is_empty())
        };
        r.item = param("item=");
        r.q = param("q=");
        let Some(rest) = path.strip_prefix("/p/") else {
            return r;
        };
        let rest = decode(rest);
        let mut ids: Vec<&String> = ids.iter().collect();
        ids.sort_by_key(|i| std::cmp::Reverse(i.len()));
        let Some(id) = ids
            .into_iter()
            .find(|id| rest == **id || rest.starts_with(&format!("{id}/")))
        else {
            return r;
        };
        r.project = id.clone();
        let tail = rest[id.len()..].trim_start_matches('/');
        let (head, more) = tail.split_once('/').unwrap_or((tail, ""));
        if head == "item" && !more.is_empty() {
            r.item = Some(more.to_string());
        } else if let Some(p) = Persp::from_slug(head) {
            r.persp = p;
            if p != Persp::Search {
                r.q = None;
            }
            if !more.is_empty() {
                r.file = Some(more.to_string());
            }
        }
        r
    }
}

/// Percent-decode a part of an address (`+` stays: paths and keys do not use it).
pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Percent-encode a query value.
pub fn encode(s: &str) -> String {
    let mut o = String::new();
    for &c in s.as_bytes() {
        if c.is_ascii_alphanumeric() || b"-_.~".contains(&c) {
            o.push(c as char);
        } else {
            o.push_str(&format!("%{c:02X}"));
        }
    }
    o
}

/// An item as the index keeps it: what the tree, the lists and the cards show, read with
/// `list --select` ([`INDEX_COLUMNS`]). Its text and fields come with `show`, when an item
/// is shown ([`Store::detail`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub key: Option<String>,
    pub ty: String,
    pub title: Option<String>,
    pub file: String,
    pub line: usize,
    pub end_line: Option<usize>,
    /// The `status` field, where the model has one.
    pub status: Option<String>,
    pub links: Vec<RowLink>,
    pub hash: String,
    pub obsolete: bool,
    /// Its other unique fields' values (`select`ed after the [`INDEX_COLUMNS`]): with
    /// the key, what autolinks leave as written (ADR 0031).
    pub names: Vec<String>,
}

/// An outgoing link: its type and its target's id (`project` set for another project's).
#[derive(Debug, Clone, PartialEq)]
pub struct RowLink {
    pub ty: String,
    pub target: String,
    pub project: Option<String>,
}

/// What the index reads of each item, in this order; `status` too where the model has it.
pub const INDEX_COLUMNS: [&str; 10] = [
    "id", "key", "type", "title", "file", "line", "end_line", "obsolete", "hash", "link_ids",
];

/// The `select` the index is read with: [`INDEX_COLUMNS`], and `status` when a type of
/// the model has that field (`select` refuses a field the model lacks).
pub fn index_select(model: &Value) -> Vec<String> {
    let mut c: Vec<String> = INDEX_COLUMNS.iter().map(|c| c.to_string()).collect();
    let has_status = (model["items"].as_array().into_iter().flatten())
        .flat_map(|t| t["fields"].as_array().into_iter().flatten())
        .any(|f| f["name"] == "status");
    if has_status {
        c.push("status".into());
    }
    for f in unique_fields(model) {
        if !c.contains(&f) {
            c.push(f);
        }
    }
    c
}

/// The names of the model's unique fields, each once, in the model's order. One named as
/// an index column (`status`, `title`, …) is read as that column, not as a name: such a
/// field's values are not left unlinked in the web UI (rare; the core does leave them).
pub fn unique_fields(model: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in (model["items"].as_array().into_iter().flatten())
        .flat_map(|t| t["fields"].as_array().into_iter().flatten())
        .filter(|f| f["unique"] == true)
    {
        if let Some(n) = f["name"].as_str()
            && !out.iter().any(|o| o == n)
        {
            out.push(n.to_string());
        }
    }
    out
}

/// `list --select` as the index reads it.
#[derive(Debug, Default, Deserialize)]
pub struct Selected {
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<Value>>,
}

impl Selected {
    /// The rows as items. `key` is the key, else the short id (no key then).
    pub fn into_rows(self) -> Vec<Row> {
        let at = |name: &str| self.columns.iter().position(|c| c == name);
        let cols: Vec<Option<usize>> = (INDEX_COLUMNS.iter())
            .chain(&["status"])
            .map(|c| at(c))
            .collect();
        let text = |r: &[Value], c: usize| -> Option<String> {
            cols[c]
                .and_then(|i| r.get(i))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        // Every other column is a unique field (see `index_select`).
        let extra: Vec<usize> = (0..self.columns.len())
            .filter(|i| !cols.contains(&Some(*i)))
            .collect();
        let num = |r: &[Value], c: usize| -> Option<usize> {
            cols[c]
                .and_then(|i| r.get(i))
                .and_then(Value::as_u64)
                .map(|n| n as usize)
        };
        (self.rows.iter())
            .map(|r| {
                let id = text(r, 0).unwrap_or_default();
                let key = text(r, 1).filter(|k| !(id.starts_with(k.as_str()) && k.len() >= 8));
                let links = (cols[9].and_then(|i| r.get(i)).and_then(Value::as_array))
                    .into_iter()
                    .flatten()
                    .filter_map(|l| {
                        let (ty, to) = l.as_str()?.split_once(' ')?;
                        let (project, target) = match to.rsplit_once(':') {
                            Some((p, t)) => (Some(p.to_string()), t.to_string()),
                            None => (None, to.to_string()),
                        };
                        Some(RowLink {
                            ty: ty.to_string(),
                            target,
                            project,
                        })
                    })
                    .collect();
                Row {
                    key,
                    ty: text(r, 2).unwrap_or_default(),
                    title: text(r, 3).filter(|t| !t.is_empty()),
                    file: text(r, 4).unwrap_or_default(),
                    line: num(r, 5).unwrap_or(0),
                    end_line: num(r, 6),
                    obsolete: (cols[7].and_then(|i| r.get(i)))
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    hash: text(r, 8).unwrap_or_default(),
                    links,
                    status: text(r, 10),
                    names: (extra.iter().filter_map(|&i| r.get(i)))
                        .filter(|v| !v.is_null())
                        .map(tyr_core::graph::value_text)
                        .collect(),
                    id,
                }
            })
            .collect()
    }
}

#[cfg(test)]
impl Row {
    /// An item for tests: in `file` at `line`, with outgoing links `(type, target id)`.
    pub fn test(id: &str, key: &str, file: &str, line: usize, links: &[(&str, &str)]) -> Row {
        Row {
            id: id.into(),
            key: Some(key.into()),
            ty: "req".into(),
            title: Some("Some title".into()),
            file: file.into(),
            line,
            end_line: None,
            status: None,
            links: (links.iter())
                .map(|(t, to)| RowLink {
                    ty: t.to_string(),
                    target: to.to_string(),
                    project: None,
                })
                .collect(),
            hash: String::new(),
            obsolete: false,
            names: Vec::new(),
        }
    }
}

/// An item's text and fields at a hash, as `show` gave them.
#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub hash: String,
    pub data: String,
    pub fields: serde_json::Map<String, Value>,
}

impl Detail {
    /// The item's id and detail from a `show` answer.
    pub fn of_show(v: &Value) -> Option<(String, Detail)> {
        Some((
            v["id"].as_str()?.to_string(),
            Detail {
                hash: v["hash"].as_str()?.to_string(),
                data: v["data"].as_str().unwrap_or("").to_string(),
                fields: v["fields"].as_object().cloned().unwrap_or_default(),
            },
        ))
    }
}

impl Row {
    /// The key, else the short id: how tyr names an item.
    pub fn name(&self) -> String {
        self.key.clone().unwrap_or_else(|| self.id[..8].to_string())
    }
    pub fn title(&self) -> String {
        self.title.clone().unwrap_or_default()
    }
}

/// A diagnostic from `check`.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Diag {
    pub file: String,
    pub line: usize,
    #[serde(default)]
    pub col: usize,
    pub severity: String,
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub item: Option<Value>,
}

impl Diag {
    /// How the diagnostic names its item: `check` gives its key, else its short id (an
    /// object, its id). Not an id: resolve it through the index ([`Index::find`]).
    pub fn item_name(&self) -> Option<String> {
        match &self.item {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(o)) => o.get("id").and_then(Value::as_str).map(str::to_string),
            _ => None,
        }
    }

    /// Whether the diagnostic is about `row`: named by its key, its id, or (an item
    /// without a key) its short id. One comparison, no look-up in the index.
    pub fn is_about(&self, row: &Row) -> bool {
        let Some(n) = self.item_name() else {
            return false;
        };
        n == row.id
            || match &row.key {
                Some(k) => n == *k,
                None => n.len() >= 8 && row.id.starts_with(&n),
            }
    }
}

/// The items the check names, by id, each with whether it has an error (else a warning
/// or gap): one look-up per diagnostic, what every row's marks, the item pane and the
/// ready-made filter Problems read. Names the index does not hold by key or id (short
/// ids) are matched as id prefixes in one pass over the items.
pub fn problem_map(idx: &Index, diags: &[Diag]) -> HashMap<String, bool> {
    let mut out: HashMap<String, bool> = HashMap::new();
    let mut short: HashMap<String, bool> = HashMap::new();
    for d in diags {
        let Some(n) = d.item_name() else { continue };
        let err = d.severity == "error";
        match idx.by_key.get(&n).or_else(|| idx.by_id.get(&n)) {
            Some(&i) => *out.entry(idx.rows[i].id.clone()).or_default() |= err,
            None if n.len() >= 8 => *short.entry(n).or_default() |= err,
            None => {}
        }
    }
    if !short.is_empty() {
        // Each short name and the item it is a prefix of: a name of two is not one item's.
        let mut found: HashMap<&str, Option<&str>> = HashMap::new();
        for r in &idx.rows {
            for k in 8..=r.id.len() {
                if let Some((n, _)) = r.id.get(..k).and_then(|p| short.get_key_value(p)) {
                    let e = found.entry(n.as_str()).or_insert(Some(r.id.as_str()));
                    if *e != Some(r.id.as_str()) {
                        *e = None;
                    }
                }
            }
        }
        for (n, id) in found {
            if let Some(id) = id {
                *out.entry(id.to_string()).or_default() |= short[n];
            }
        }
    }
    out
}

pub use tyr_core::api::activity::{Activity, By, Feed, KEPT as ACTIVITY_KEPT, ago};

/// What names an item of another served project, as autolinks need it (ADR 0031): its
/// unique fields' values and its ids, at a revision.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    pub project: String,
    pub revision: u64,
    pub values: HashSet<String>,
    pub ids: tyr_core::autolink::Ids,
}

impl Names {
    pub fn of_rows(project: &str, revision: u64, rows: &[Row]) -> Names {
        Names {
            project: project.to_string(),
            revision,
            values: (rows.iter())
                .flat_map(|r| r.key.iter().chain(&r.names))
                .cloned()
                .collect(),
            ids: tyr_core::autolink::Ids::new(rows.iter().map(|r| r.id.as_str())),
        }
    }
}

/// Whether `s` names an item of a served project, the index's or one of `others`': a
/// key or another unique value, an id or a short id ([`tyr_core::autolink::names_an_item`],
/// the rule the CLI and the TUI ask). Autolinks leave such a mention as written.
pub fn names_an_item(i: &Index, others: &[Names], s: &str) -> bool {
    tyr_core::autolink::names_an_item(
        s,
        |v| {
            i.by_key.contains_key(v)
                || i.names.contains(v)
                || others.iter().any(|o| o.values.contains(v))
        },
        std::iter::once(i.ids()).chain(others.iter().map(|o| &o.ids)),
    )
}

/// The ids of `old`'s items that `new` lacks.
pub fn gone(old: &Index, new: &Index) -> Vec<String> {
    (old.rows.iter())
        .filter(|r| !r.id.is_empty() && !new.by_id.contains_key(&r.id))
        .map(|r| r.id.clone())
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub n: u64,
    pub text: String,
    pub error: bool,
    /// Done, with something to look at (what the check now finds).
    pub warn: bool,
}

/// The project's items, indexed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub rows: Vec<Row>,
    pub by_id: HashMap<String, usize>,
    pub by_key: HashMap<String, usize>,
    /// Link types whose target is downstream (`direction: down`).
    pub down_types: HashSet<String>,
    /// The model's item types in order: the trace tree's roots come by it, then in file
    /// order, as in the TUI.
    pub types: Vec<String>,
    pub revision: u64,
    /// Every document's path, sorted: also those without items (`doc`).
    pub docs: Vec<String>,
    /// Each item's downstream items, in natural order of their names ([`Index::children`]).
    kids: Vec<Vec<usize>>,
    /// Whether an item has an item above it.
    has_up: Vec<bool>,
    /// The values of the items' other unique fields ([`Row::names`]).
    names: HashSet<String>,
    /// The items' ids sorted ([`Index::ids`]).
    ids: tyr_core::autolink::Ids,
}

impl Index {
    pub fn new(mut rows: Vec<Row>, down_types: HashSet<String>, revision: u64) -> Index {
        // In file order, as a refresh of some files leaves them too.
        rows.sort_by(|a, b| (a.file.as_str(), a.line).cmp(&(b.file.as_str(), b.line)));
        let mut by_id = HashMap::new();
        let mut by_key = HashMap::new();
        let mut names = HashSet::new();
        for (i, r) in rows.iter().enumerate() {
            by_id.insert(r.id.clone(), i);
            if let Some(k) = &r.key {
                by_key.insert(k.clone(), i);
            }
            names.extend(r.names.iter().cloned());
        }
        let mut idx = Index {
            by_id,
            by_key,
            down_types,
            types: Vec::new(),
            revision,
            docs: Vec::new(),
            kids: Vec::new(),
            has_up: Vec::new(),
            ids: tyr_core::autolink::Ids::new(rows.iter().map(|r| r.id.as_str())),
            rows,
            names,
        };
        idx.kids = idx.compute_children();
        idx.has_up = vec![false; idx.rows.len()];
        for c in idx.kids.iter().flatten() {
            idx.has_up[*c] = true;
        }
        idx
    }

    /// The index after a change: the items `removed` and every item of `files` left out,
    /// `rows` (the items of those files now) put in.
    pub fn apply(
        &self,
        removed: &[String],
        files: &[String],
        rows: Vec<Row>,
        revision: u64,
    ) -> Index {
        let removed: HashSet<&str> = removed.iter().map(String::as_str).collect();
        let files: HashSet<&str> = files.iter().map(String::as_str).collect();
        let kept = (self.rows.iter())
            .filter(|r| !removed.contains(r.id.as_str()) && !files.contains(r.file.as_str()))
            .cloned();
        let mut idx = Index::new(
            kept.chain(rows).collect(),
            self.down_types.clone(),
            revision,
        );
        idx.docs = self.docs.clone();
        idx.types = self.types.clone();
        idx
    }

    /// The items' ids, sorted: an id or a short id in text is the item's (autolinks).
    pub fn ids(&self) -> &tyr_core::autolink::Ids {
        &self.ids
    }

    /// Every document's path, sorted: the documents read with the index, and the files
    /// of its items.
    pub fn files(&self) -> Vec<String> {
        let mut f: Vec<String> = (self.rows.iter().map(|r| r.file.clone()))
            .chain(self.docs.iter().cloned())
            .collect();
        f.sort();
        f.dedup();
        f
    }

    /// The item to show once `id` is gone: the one before it in its file, else the one
    /// after, named by key where it has one.
    pub fn beside(&self, id: &str) -> Option<String> {
        let at = *self.by_id.get(id)?;
        let file = &self.rows[at].file;
        let same = |r: &&Row| &r.file == file && !r.obsolete;
        let before = self.rows[..at].iter().rev().find(same);
        let r = before.or_else(|| self.rows[at + 1..].iter().find(same))?;
        Some(
            r.key
                .clone()
                .filter(|k| !k.is_empty())
                .unwrap_or_else(|| r.id.clone()),
        )
    }

    /// An item by key, id or unique id prefix (≥ 8).
    pub fn find(&self, name: &str) -> Option<&Row> {
        if let Some(&i) = self.by_key.get(name).or_else(|| self.by_id.get(name)) {
            return Some(&self.rows[i]);
        }
        if name.len() >= 8 {
            let mut m = self.rows.iter().filter(|r| r.id.starts_with(name));
            if let (Some(r), None) = (m.next(), m.next()) {
                return Some(r);
            }
        }
        None
    }

    /// The items one link above (upstream) `row`.
    #[cfg(test)]
    pub fn up(&self, row: &Row) -> Vec<usize> {
        let mut v: Vec<usize> = row
            .links
            .iter()
            .filter(|l| !self.down_types.contains(&l.ty))
            .filter_map(|l| self.by_id.get(&l.target).copied())
            .collect();
        for (i, r) in self.rows.iter().enumerate() {
            if r.links
                .iter()
                .any(|l| l.target == row.id && self.down_types.contains(&l.ty))
            {
                v.push(i);
            }
        }
        v.dedup();
        v
    }

    /// Each item's downstream items, by index.
    pub fn children(&self) -> &[Vec<usize>] {
        &self.kids
    }

    /// Whether item `i` has nothing above it: a root of the trace tree.
    pub fn is_root(&self, i: usize) -> bool {
        !self.has_up.get(i).copied().unwrap_or(false)
    }

    /// Each item's children in the trace tree, by link type and then in file order (the
    /// rows' order), as the TUI shows them.
    fn compute_children(&self) -> Vec<Vec<usize>> {
        let mut ch: Vec<Vec<(&str, usize)>> = vec![Vec::new(); self.rows.len()];
        for (i, r) in self.rows.iter().enumerate() {
            for l in &r.links {
                let Some(&t) = self.by_id.get(&l.target) else {
                    continue;
                };
                if self.down_types.contains(&l.ty) {
                    ch[i].push((&l.ty, t));
                } else {
                    ch[t].push((&l.ty, i));
                }
            }
        }
        ch.into_iter()
            .map(|mut c| {
                c.sort();
                let mut seen = HashSet::new();
                c.into_iter()
                    .map(|(_, k)| k)
                    .filter(|k| seen.insert(*k))
                    .collect()
            })
            .collect()
    }
}

/// A name as [`natural`] compares it.
pub type NaturalKey = Vec<(String, u64)>;

/// The key [`natural`] compares names by: computed once, for sorting many.
pub fn natural_key(s: &str) -> NaturalKey {
    fn parts(s: &str) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        let mut text = String::new();
        let mut num = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                num.push(c);
            } else {
                if !num.is_empty() {
                    out.push((std::mem::take(&mut text), num.parse().unwrap_or(0)));
                    num.clear();
                }
                text.push(c);
            }
        }
        out.push((text, num.parse().unwrap_or(0)));
        out
    }
    parts(s)
}

/// Compare names with numbers in order: SW-2 before SW-10.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    natural_key(a).cmp(&natural_key(b))
}

/// How far a read the user waits for has come: until it is done, a view says it is
/// reading or that it failed, never that nothing was found.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Wait {
    /// Not read yet, or being read.
    #[default]
    Reading,
    Done,
    Failed(String),
}

#[derive(Clone, Copy)]
pub struct Store {
    pub hello: RwSignal<Option<Hello>>,
    pub fatal: RwSignal<Option<String>>,
    pub route: RwSignal<Route>,
    /// The current project's revision as last seen.
    pub rev: RwSignal<u64>,
    /// Bumped when the version control's state changes.
    pub vcs_rev: RwSignal<u64>,
    /// What `show` gave for the focused item, as the item pane read it: Browse takes
    /// the links to other projects from it, without reading it again.
    pub shown: RwSignal<Option<Value>>,
    pub index: RwSignal<Index>,
    pub model: RwSignal<Value>,
    /// The model's autolinks, read from it with it (ADR 0031): what reading views show
    /// as links, never the editors.
    pub autolinks: StoredValue<Option<std::sync::Arc<tyr_core::autolink::ModelLinks>>>,
    /// The names of the other served projects' items, which autolinks leave as written
    /// too ([`Store::read_others`]).
    pub others: StoredValue<Vec<Names>>,
    /// The projects whose names are being read, so that a burst of changes reads each once.
    /// Whether another read was asked for meanwhile.
    pub others_reading: StoredValue<HashMap<String, bool>>,
    /// Bumped when names of other projects come: reading views draw again with them.
    pub others_rev: RwSignal<u64>,
    pub diags: RwSignal<Vec<Diag>>,
    /// The items `diags` names, by id, and whether each has an error ([`problem_map`]):
    /// built once per check or index, read by every row's marks.
    pub problems: Memo<HashMap<String, bool>>,
    pub counts: RwSignal<CheckCounts>,
    pub review_count: RwSignal<usize>,
    pub live: RwSignal<bool>,
    /// The changes since the page opened, and the items changed by others since the
    /// user last looked (marked ●).
    pub activity: RwSignal<Feed>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub theme: RwSignal<String>,
    pub palette: RwSignal<bool>,
    /// The palette offers only the pinned items (`'`, "Go to pinned").
    pub palette_pins: RwSignal<bool>,
    /// The user's pinned items in the project they are of (ADR 0032): read with `pins`
    /// after hello and on a switch of projects, replaced when the server says they
    /// changed.
    pub pins: RwSignal<crate::pins::Pinned>,
    pub help: RwSignal<bool>,
    pub feed: RwSignal<bool>,
    pub nav_files: RwSignal<bool>,
    pub filter: RwSignal<String>,
    /// A ready-made filter of the tree in place of `filter`: which, and the items it kept
    /// when chosen (a set: no query to run).
    pub tree_set: RwSignal<Option<(crate::tree::Quick, std::collections::HashSet<String>)>>,
    pub show_obsolete: RwSignal<bool>,
    /// Requests from agents to point the user at places, newest first, as the server
    /// last sent them (answered ones too).
    pub requests: RwSignal<Vec<PointRequest>>,
    /// The ⚑ list is open: the requests put off show too.
    pub requests_open: RwSignal<bool>,
    /// The request being gone through: its card is folded to a bar.
    pub touring: RwSignal<Option<String>>,
    /// What the view should choose once it has loaded, for a place gone to.
    pub pick: RwSignal<Option<Pick>>,
    /// The find bar (Ctrl+F in Browse and Document).
    pub find: crate::find::FindState,
    /// What Search searched for, its matches and the items chosen.
    pub search: crate::search::SearchState,
    /// Diffs side by side (`Some(true)`), inline, or by width (`None`): kept.
    pub diff_side: RwSignal<Option<bool>>,
    /// The diff shown last was wide enough to show side by side.
    pub diff_wide: RwSignal<bool>,
    /// A diff's text as rich text (`true`, at first) or as Markdown: kept.
    pub diff_rich: RwSignal<bool>,
    /// A field of several lines edited in the main pane: the item's id and the field's name
    /// (ADR 0027). Browse, Document and Search show the editor where the item is.
    pub field_edit: RwSignal<Option<(String, String)>>,
    /// An item whose text is edited in the main pane, by id. Browse, Document and Search
    /// show the editor where the item is.
    pub text_edit: RwSignal<Option<String>>,
    /// The panes beside the perspective: their widths, and whether they are open.
    pub panes: crate::panes::Panes,
    /// Items' text and fields, by id, as `show` last gave them ([`Store::detail`]).
    pub details: RwSignal<HashMap<String, Detail>>,
    /// The ids whose `show` is on its way.
    asking: StoredValue<HashSet<String>>,
    /// The links to review, as `review --list` last gave them (None: not read yet).
    pub review: RwSignal<Option<Result<Value, api::ApiError>>>,
    /// What is to be read again, and whether a read is on its way.
    queue: StoredValue<Queue>,
    /// The last read of the whole project: the tree, while empty, says so.
    pub reading: RwSignal<Wait>,
    /// The check (`counts`, `diags`) and the project it is of: until it is done the check
    /// chip and Check say it is checking, or that it failed.
    pub checked: RwSignal<(String, Wait)>,
    /// The latest check asked for: an older answer coming later is dropped.
    check_asked: StoredValue<u64>,
    /// The project the index holds.
    index_of: StoredValue<String>,
    /// Documents read lately, newest last ([`Store::doc_cached`]).
    docs: StoredValue<Vec<CachedDoc>, LocalStorage>,
    /// Raised for a document (by [`doc_key`]) when a change concerns it: the Document
    /// view reads it again then, not on every change.
    pub doc_versions: RwSignal<HashMap<String, u64>>,
    seq: StoredValue<u64>,
    model_for: StoredValue<String>,
}

thread_local! {
    /// The app's store, for code that runs outside a component (a callback after an
    /// answer, say), where the context is not there.
    static STORE: std::cell::Cell<Option<Store>> = const { std::cell::Cell::new(None) };
}

/// Make `s` the store [`store`] gives outside components.
pub fn set_store(s: Store) {
    STORE.with(|c| c.set(Some(s)));
}

#[track_caller]
pub fn store() -> Store {
    use_context::<Store>()
        .or_else(|| STORE.with(std::cell::Cell::get))
        .expect("the store is set when the app starts")
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// Where the choice of inline or side-by-side diffs is kept.
pub const DIFF_SIDE_KEY: &str = "tyr-diff-side";

/// Where the choice of a diff's text as rich text or as Markdown is kept.
pub const DIFF_TEXT_KEY: &str = "tyr-diff-text";

pub fn saved(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn save(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

/// What the store is to read again ([`Store::reload`], [`Store::changed`]).
#[derive(Default)]
struct Queue {
    full: bool,
    /// Each change's project and what it touched.
    changes: Vec<(String, Change)>,
    busy: bool,
}

/// A change as its event told it.
#[derive(Clone)]
pub struct Change {
    pub revision: u64,
    /// The items it touched, and the files whose items did.
    pub delta: Delta,
    /// Every file it wrote, prose alone too.
    pub files: Vec<String>,
}

/// Whether `changes`, sorted, follow `base` one revision after another.
pub fn consecutive(base: u64, changes: &[Change]) -> bool {
    changes
        .iter()
        .enumerate()
        .all(|(k, c)| c.revision == base + 1 + k as u64)
}

/// `doc` without a file: every document.
#[derive(Debug, Default, Deserialize)]
pub struct DocList {
    #[serde(default)]
    pub documents: Vec<DocEntry>,
}

#[derive(Debug, Default, Deserialize)]
pub struct DocEntry {
    pub file: String,
}

impl DocList {
    pub fn files(self) -> Vec<String> {
        self.documents.into_iter().map(|d| d.file).collect()
    }
}

/// A document as `doc` gave it, kept to be shown again without reading it again.
struct CachedDoc {
    project: String,
    file: String,
    value: Value,
    revision: u64,
}

/// The key of a document in [`Store::doc_versions`].
pub fn doc_key(project: &str, file: &str) -> String {
    format!("{project}\u{0}{file}")
}

/// Whether a change touching `files` (any items at all when `items`) concerns a document
/// read as `v` at `file`: its own file changed, or it lists or tabulates items (a query
/// may find others now).
pub fn concerns(v: &Value, file: &str, files: &[String], items: bool) -> bool {
    files.iter().any(|f| f == file)
        || (items
            && (v["parts"].as_array().into_iter().flatten()).any(|p| {
                p["listed"].as_bool().unwrap_or(false)
                    || p.get("table").is_some_and(|t| !t.is_null())
            }))
}

/// `check` as the store keeps it.
#[derive(Debug, Default, Deserialize)]
struct Checked {
    #[serde(default)]
    diagnostics: Vec<Diag>,
}

impl Store {
    pub fn new() -> Store {
        let theme = saved("tyr-theme").unwrap_or_else(|| "auto".into());
        let index = RwSignal::new(Index::default());
        let diags = RwSignal::new(Vec::new());
        let problems = Memo::new(move |_| index.with(|i| diags.with(|d| problem_map(i, d))));
        Store {
            hello: RwSignal::new(None),
            fatal: RwSignal::new(None),
            route: RwSignal::new(Route {
                project: "_".into(),
                persp: Persp::Browse,
                item: None,
                file: None,
                q: None,
            }),
            rev: RwSignal::new(0),
            vcs_rev: RwSignal::new(0),
            shown: RwSignal::new(None),
            index,
            model: RwSignal::new(Value::Null),
            autolinks: StoredValue::new(None),
            others: StoredValue::new(Vec::new()),
            others_reading: StoredValue::new(HashMap::new()),
            others_rev: RwSignal::new(0),
            diags,
            problems,
            counts: RwSignal::new(CheckCounts::default()),
            review_count: RwSignal::new(0),
            live: RwSignal::new(false),
            activity: RwSignal::new(Feed::default()),
            toasts: RwSignal::new(Vec::new()),
            theme: RwSignal::new(theme),
            palette: RwSignal::new(false),
            palette_pins: RwSignal::new(false),
            pins: RwSignal::new(crate::pins::Pinned::default()),
            help: RwSignal::new(false),
            feed: RwSignal::new(false),
            nav_files: RwSignal::new(saved("tyr-nav").as_deref() == Some("files")),
            filter: RwSignal::new(String::new()),
            tree_set: RwSignal::new(None),
            show_obsolete: RwSignal::new(false),
            requests: RwSignal::new(Vec::new()),
            requests_open: RwSignal::new(false),
            touring: RwSignal::new(None),
            pick: RwSignal::new(None),
            find: crate::find::FindState::new(),
            search: crate::search::SearchState::new(),
            diff_side: RwSignal::new(match saved(DIFF_SIDE_KEY).as_deref() {
                Some("side") => Some(true),
                Some("inline") => Some(false),
                _ => None,
            }),
            diff_wide: RwSignal::new(false),
            diff_rich: RwSignal::new(saved(DIFF_TEXT_KEY).as_deref() != Some("markdown")),
            field_edit: RwSignal::new(None),
            text_edit: RwSignal::new(None),
            panes: crate::panes::Panes::load(),
            details: RwSignal::new(HashMap::new()),
            asking: StoredValue::new(HashSet::new()),
            review: RwSignal::new(None),
            queue: StoredValue::new(Queue::default()),
            reading: RwSignal::new(Wait::Done),
            checked: RwSignal::new((String::new(), Wait::Reading)),
            check_asked: StoredValue::new(0),
            index_of: StoredValue::new(String::new()),
            docs: StoredValue::new_local(Vec::new()),
            doc_versions: RwSignal::new(HashMap::new()),
            seq: StoredValue::new(0),
            model_for: StoredValue::new(String::new()),
        }
    }

    fn next(&self) -> u64 {
        self.seq.update_value(|s| *s += 1);
        self.seq.get_value()
    }

    pub fn project(&self) -> String {
        self.route.with_untracked(|r| r.project.clone())
    }

    /// Whether the index holds the project shown (not yet, after a switch).
    pub fn index_here(&self) -> bool {
        self.index_of.with_value(|p| *p == self.project())
    }

    /// How far the check of the project shown has come (tracked: wrap it in a `Memo`,
    /// it reads the route).
    pub fn check_wait(&self) -> Wait {
        let p = self.route.with(|r| r.project.clone());
        self.checked
            .with(|(of, w)| if *of == p { w.clone() } else { Wait::Reading })
    }

    /// The served project the route names.
    pub fn served(&self) -> Option<tyr_core::api::wire::ServedProject> {
        let p = self.route.with(|r| r.project.clone());
        self.hello.with(|h| {
            h.as_ref()
                .and_then(|h| h.projects.iter().find(|s| s.id == p).cloned())
        })
    }

    pub fn toast(&self, text: impl Into<String>, error: bool) {
        self.notice(text.into(), error, false);
    }

    /// A write done, with what the check now finds about it: a warning, not an error.
    pub fn toast_warn(&self, text: impl Into<String>) {
        self.notice(text.into(), false, true);
    }

    fn notice(&self, text: String, error: bool, warn: bool) {
        let n = self.next();
        self.toasts.update(|t| {
            t.push(Toast {
                n,
                text,
                error,
                warn,
            })
        });
        let toasts = self.toasts;
        let close = wasm_bindgen::closure::Closure::once_into_js(move || {
            toasts.update(|t| t.retain(|x| x.n != n));
        });
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                close.unchecked_ref(),
                if error || warn { 9000 } else { 5000 },
            );
        }
    }

    /// Go somewhere, adding to the browser's history.
    pub fn go(&self, r: Route) {
        if self.route.with_untracked(|cur| *cur == r) {
            return;
        }
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&r.url()));
        }
        self.route.set(r);
    }

    /// The ids of the projects served, which a link may go to.
    pub fn served_ids(&self) -> Vec<String> {
        self.hello.with_untracked(|h| {
            h.as_ref()
                .map(|h| h.projects.iter().map(|p| p.id.clone()).collect())
                .unwrap_or_default()
        })
    }

    /// Go somewhere in place of where the browser's history is: choosing rows one after
    /// another leaves one entry, not one per row.
    pub fn go_replace(&self, r: Route) {
        if self.route.with_untracked(|cur| *cur == r) {
            return;
        }
        if let Some(h) = web_sys::window().and_then(|w| w.history().ok()) {
            let _ = h.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&r.url()));
        }
        self.route.set(r);
    }

    /// Where focusing `item` goes: this perspective (Document follows the item's file).
    pub fn focus_route(&self, item: &str) -> Route {
        let mut r = self.route.get_untracked();
        let (key, file) = self.index.with_untracked(|i| {
            i.find(item)
                .map_or((None, None), |x| (x.key.clone(), Some(x.file.clone())))
        });
        // Named by key where it has one, as people read addresses.
        r.item = Some(key.unwrap_or_else(|| item.to_string()));
        if r.persp == Persp::Document
            && let Some(f) = file
        {
            r.file = Some(f);
        }
        r
    }

    /// Focus an item, staying in the perspective (Document follows the item's file).
    pub fn focus(&self, item: &str) {
        self.seen(item);
        self.go(self.focus_route(item));
    }

    /// Focus no item (the one focused is gone).
    pub fn clear_focus(&self) {
        let mut r = self.route.get_untracked();
        r.item = None;
        self.go_replace(r);
    }

    /// Focus the item of a row chosen in a list (Review, Impact, Check): in place of the
    /// browser's history entry, so that going through rows leaves one entry.
    pub fn focus_row(&self, item: &str) {
        self.seen(item);
        self.go_replace(self.focus_route(item));
    }

    /// Focus the item of a row a list chose on its own: its mark of a change stays, as
    /// the user has not looked at it.
    pub fn follow_row(&self, item: &str) {
        self.go_replace(self.focus_route(item));
    }

    /// Open activity row `n`: it is seen, and its first item, if any, is focused.
    pub fn open_activity(&self, n: u64) {
        let Some((seen, first)) = self.activity.with_untracked(|f| {
            (f.rows.iter().find(|a| a.n == n)).map(|a| (a.seen, a.items.first().cloned()))
        }) else {
            return;
        };
        if !seen
            || first
                .as_ref()
                .is_some_and(|i| self.activity.with_untracked(|f| f.is_fresh(i)))
        {
            self.activity.update(|f| {
                f.open(n);
            });
        }
        if let Some(i) = first {
            self.focus(&i);
        }
    }

    /// Mark every change seen: the items' marks and the activity's rows.
    pub fn mark_all_seen(&self) {
        let any = self
            .activity
            .with_untracked(|f| !f.fresh.is_empty() || f.rows.iter().any(|a| !a.seen));
        if any {
            self.activity.update(Feed::mark_all_seen);
        }
    }

    fn seen(&self, item: &str) {
        if let Some(id) = self
            .index
            .with_untracked(|i| i.find(item).map(|r| r.id.clone()))
            && self.activity.with_untracked(|f| f.is_fresh(&id))
        {
            self.activity.update(|f| {
                f.looked_at(&id);
            });
        }
    }

    pub fn persp(&self, p: Persp) {
        let mut r = self.route.get_untracked();
        r.persp = p;
        if p == Persp::Document && r.file.is_none() {
            r.file = r.item.as_ref().and_then(|i| {
                self.index
                    .with_untracked(|x| x.find(i).map(|r| r.file.clone()))
            });
        }
        if p != Persp::Document {
            r.file = None;
        }
        r.q = if p == Persp::Search {
            crate::search::current_query()
        } else {
            None
        };
        self.go(r);
    }

    /// The text and fields of item `id` (key, id or prefix) as the index has it now, at
    /// its hash; None while they are read (with `show`, once). The focused item's come
    /// with the item pane's answer ([`Store::remember`]), not read twice.
    pub fn detail(&self, id: &str) -> Option<Detail> {
        let (id, hash) = self
            .index
            .with(|i| i.find(id).map(|r| (r.id.clone(), r.hash.clone())))?;
        let have = self
            .details
            .with(|d| d.get(&id).filter(|d| d.hash == hash).cloned());
        if have.is_none() {
            self.ask_detail(id);
        }
        have
    }

    fn ask_detail(&self, id: String) {
        let focused = self.route.with_untracked(|r| r.item.clone()).and_then(|i| {
            self.index
                .with_untracked(|x| x.find(&i).map(|r| r.id.clone()))
        });
        if focused.as_deref() == Some(id.as_str()) || self.asking.with_value(|a| a.contains(&id)) {
            return;
        }
        self.asking.update_value(|a| {
            a.insert(id.clone());
        });
        let (s, project) = (*self, self.project());
        spawn_local(async move {
            if let Ok(v) = api::read(&project, "show", json!({"item": id})).await
                && s.project() == project
            {
                s.remember(&v);
            }
            s.asking.update_value(|a| {
                a.remove(&id);
            });
        });
    }

    /// Keep what `show` gave for an item, for [`Store::detail`].
    pub fn remember(&self, v: &Value) {
        if let Some((id, d)) = Detail::of_show(v) {
            self.details.update(|m| {
                // A bound: those shown long ago are read again if shown again.
                if m.len() >= 500 {
                    m.clear();
                }
                m.insert(id, d);
            });
        }
    }

    /// The model file was written here: read the model again with the project.
    pub fn model_changed(&self) {
        self.model_for.set_value(String::new());
        self.reload();
    }

    /// Read again what every view uses: the items, the documents, the model, the check.
    /// Called on start, on switching projects and when a change cannot be followed by
    /// its delta. Requests coalesce: one read at a time, then one for all that came.
    pub fn reload(&self) {
        self.queue.update_value(|q| q.full = true);
        self.pump();
        crate::pins::read(self.project());
    }

    /// A change of the current project at `revision`: the items and files it touched
    /// are read again, else the whole project ([`Store::reload`]).
    pub fn changed(&self, change: Change) {
        let p = self.project();
        self.queue.update_value(|q| q.changes.push((p, change)));
        self.pump();
    }

    /// A write of this window succeeded: its change comes as an event, read by its
    /// delta; without the event stream, read the project again.
    pub fn written(&self) {
        if !self.live.get_untracked() {
            self.reload();
        }
    }

    fn pump(&self) {
        if self.queue.with_value(|q| q.busy) {
            return;
        }
        self.queue.update_value(|q| q.busy = true);
        let s = *self;
        spawn_local(async move {
            loop {
                let (full, changes) = s
                    .queue
                    .try_update_value(|q| {
                        (std::mem::take(&mut q.full), std::mem::take(&mut q.changes))
                    })
                    .unwrap_or_default();
                if !full && changes.is_empty() {
                    break;
                }
                let project = s.project();
                if full {
                    s.reading.set(Wait::Reading);
                    s.read_all(&project).await;
                    // A failure stays said until the next read.
                    s.reading.update(|w| {
                        if *w == Wait::Reading {
                            *w = Wait::Done;
                        }
                    });
                    // What came before the revision read is in it.
                    let rev = s.index.with_untracked(|i| i.revision);
                    s.queue.update_value(|q| {
                        q.changes.extend(
                            (changes.into_iter())
                                .filter(|(p, c)| *p == project && c.revision > rev),
                        )
                    });
                } else if !s
                    .read_changes(
                        &project,
                        (changes.into_iter())
                            .filter(|(p, _)| *p == project)
                            .map(|(_, c)| c)
                            .collect(),
                    )
                    .await
                {
                    s.queue.update_value(|q| q.full = true);
                }
            }
            s.queue.update_value(|q| q.busy = false);
        });
    }

    /// The model, if not read for this project yet, and the link types going down.
    async fn model_for(&self, project: &str) -> HashSet<String> {
        if self.model_for.get_value() != project
            && let Ok(m) = api::read(project, "model", json!({})).await
        {
            // What the model turns on (Review, Impact and Log), as the hello said it at
            // the start: a model changed since may have turned it on or off.
            let (review, vcs) = flags_of(&m);
            let stale = self.hello.with_untracked(|h| {
                (h.as_ref().into_iter().flat_map(|h| &h.projects))
                    .any(|p| p.id == project && (p.review, p.vcs) != (review, vcs))
            });
            if stale {
                self.hello.update(|h| {
                    if let Some(p) =
                        (h.iter_mut().flat_map(|h| &mut h.projects)).find(|p| p.id == project)
                    {
                        p.review = review;
                        p.vcs = vcs;
                    }
                });
            }
            self.autolinks.set_value(
                tyr_core::autolink::ModelLinks::from_model_json(&m).map(std::sync::Arc::new),
            );
            self.model.set(m);
            self.model_for.set_value(project.to_string());
        }
        self.model.with_untracked(|m| {
            (m["links"].as_array().into_iter().flatten())
                .filter(|l| l["direction"] == "down")
                .filter_map(|l| l["name"].as_str().map(str::to_string))
                .collect()
        })
    }

    /// Whether `s` names an item of any served project ([`names_an_item`]).
    pub fn names_an_item(&self, i: &Index, s: &str) -> bool {
        self.others.with_value(|o| names_an_item(i, o, s))
    }

    /// Track the other projects' names, for a reading view that skips them.
    pub fn track_others(&self) {
        self.others_rev.track();
    }

    /// Read again the names of the other served projects' items whose revision is not
    /// the one read: one `model` and one `list` each, only where autolinks are shown.
    fn read_others(&self) {
        if self.autolinks.with_value(Option::is_none) {
            return;
        }
        let here = self.project();
        let wanted: Vec<(String, u64)> = self.hello.with_untracked(|h| {
            (h.iter().flat_map(|h| &h.projects))
                .filter(|p| p.id != here && p.unavailable.is_none())
                .map(|p| (p.id.clone(), p.revision))
                .collect()
        });
        self.others.update_value(|o| {
            o.retain(|n| wanted.iter().any(|(p, _)| *p == n.project));
        });
        for (project, revision) in wanted {
            let known = self.others.with_value(|o| {
                o.iter()
                    .any(|n| n.project == project && n.revision >= revision)
            });
            if known {
                continue;
            }
            // One read at a time per project; one asked for during it comes after it.
            let started = (self.others_reading)
                .try_update_value(|r| match r.get_mut(&project) {
                    Some(again) => {
                        *again = true;
                        false
                    }
                    None => {
                        r.insert(project.clone(), false);
                        true
                    }
                })
                .unwrap_or(false);
            if !started {
                continue;
            }
            let s = *self;
            spawn_local(async move {
                let read = async {
                    let m = api::read(&project, "model", json!({})).await.ok()?;
                    let mut select = vec!["id".to_string(), "key".to_string()];
                    select.extend(unique_fields(&m).into_iter().filter(|f| f != "key"));
                    let (rows, rev) = api::op_as::<Selected>(
                        &project,
                        "list",
                        json!({"select": select, "obsolete": true}),
                    )
                    .await
                    .ok()?;
                    Some(Names::of_rows(&project, rev, &rows.into_rows()))
                };
                let names = read.await;
                let again = (s.others_reading)
                    .try_update_value(|r| r.remove(&project))
                    .flatten()
                    .unwrap_or(false);
                if let Some(names) = names {
                    let rev = names.revision;
                    let mut stored = false;
                    s.others.update_value(|o| {
                        if o.iter().all(|n| n.project != project || n.revision < rev) {
                            o.retain(|n| n.project != project);
                            o.push(names);
                            stored = true;
                        }
                    });
                    if stored {
                        s.others_rev.update(|n| *n += 1);
                    }
                }
                if again {
                    s.read_others();
                }
            });
        }
    }

    /// Read the whole project.
    async fn read_all(&self, project: &str) {
        let s = *self;
        let t0 = api::perf::now();
        // Another project's links to review are not to be matched with this one's address.
        if s.index_of.get_value() != project && s.review.with_untracked(Option::is_some) {
            s.review.set(None);
        }
        let down = s.model_for(project).await;
        let select = s.model.with_untracked(index_select);
        let (list, docs) = api::join(
            api::op_as::<Selected>(project, "list", json!({"select": select, "obsolete": true})),
            api::op_as::<DocList>(project, "doc", json!({})),
        )
        .await;
        let (rows, rev) = match list {
            Ok(l) => l,
            Err(e) => {
                // The model may have changed unseen (a field asked for gone): read it again.
                s.model_for.set_value(String::new());
                if s.project() == project {
                    // Nor is the check read: both say why.
                    let why = format!("The items could not be read: {}", e.message);
                    s.reading.set(Wait::Failed(why.clone()));
                    s.checked.set((project.to_string(), Wait::Failed(why)));
                }
                s.toast(e.message, true);
                return;
            }
        };
        // Switched to another project meanwhile, or overtaken (revisions count per
        // project).
        let same = s.index_of.get_value() == project;
        if s.project() != project || (same && rev < s.index.with_untracked(|i| i.revision)) {
            return;
        }
        let t1 = api::perf::now();
        let mut idx = Index::new(rows.into_rows(), down, rev);
        idx.types = s.model.with_untracked(|m| {
            (m["items"].as_array().into_iter().flatten())
                .filter_map(|t| t["name"].as_str().map(str::to_string))
                .collect()
        });
        // Every document, also one without items (the tree by files lists it), read at
        // the same revision; else for now only the items' files (a change is on its way).
        idx.docs = match docs {
            Ok((d, r)) if r == rev => d.files(),
            _ => Vec::new(),
        };
        // Items gone meanwhile (a revision missed) keep no mark, nor do the items of the
        // project shown before (another project's ids are not in this one's index).
        {
            let lost = s.index.with_untracked(|old| gone(old, &idx));
            if !lost.is_empty()
                && s.activity
                    .with_untracked(|f| lost.iter().any(|g| f.is_fresh(g)))
            {
                s.activity.update(|f| {
                    f.forget(&lost);
                });
            }
        }
        // Whose it is, then the index: an effect it wakes finds both in place, whenever
        // it runs.
        s.index_of.set_value(project.to_string());
        s.index.set(idx);
        s.read_others();
        // An item named by id before the index was in (a row chosen on entering a list):
        // by key, as people read addresses.
        let named = s.route.with_untracked(|r| r.item.clone());
        if let Some(k) = named.and_then(|n| {
            s.index.with_untracked(|i| {
                let r = &i.rows[*i.by_id.get(&n)?];
                r.key.clone().filter(|k| *k != n)
            })
        }) {
            let mut r = s.route.get_untracked();
            r.item = Some(k);
            s.go_replace(r);
        }
        // Documents read before this revision may have changed unseen.
        s.docs_forget(project, |c| c.revision >= rev);
        // Views keyed on it read again only when it moved.
        if s.rev.get_untracked() != rev {
            s.rev.set(rev);
        }
        api::perf::since("index built", t1);
        api::perf::painted("items read and shown", t0);
        s.read_check(project);
    }

    /// Follow `changes` (each with its revision) by their deltas: false when they cannot
    /// be (a revision missed), and the whole project is to be read.
    async fn read_changes(&self, project: &str, mut changes: Vec<Change>) -> bool {
        let s = *self;
        let t0 = api::perf::now();
        let base = s.index.with_untracked(|i| i.revision);
        changes.sort_by_key(|c| c.revision);
        changes.retain(|c| c.revision > base);
        let Some(last) = changes.last().map(|c| c.revision) else {
            return true;
        };
        if base == 0 || s.index_of.get_value() != project || !consecutive(base, &changes) {
            return false;
        }
        // With the items, not after them: one round trip less before Review shows the
        // list as the server has it. Its rows may name an item the index does not hold
        // yet; what matches a row to an item waits for the index (`Focus::Pending`, a
        // link an agent pointed at). Reading the whole project reads them after its
        // items instead, so that a first list never names items it lacks. Should the
        // items' read fail, the whole project is read, and the check with it again.
        s.read_check(project);
        let mut files: Vec<String> = (changes.iter())
            .flat_map(|c| c.delta.files.clone())
            .collect();
        files.sort();
        files.dedup();
        // Documents also change by their prose alone, which moves no item.
        let mut written: Vec<String> = changes.iter().flat_map(|c| c.files.clone()).collect();
        written.extend(files.iter().cloned());
        written.sort();
        written.dedup();
        let removed: Vec<String> = (changes.iter())
            .flat_map(|c| c.delta.removed.clone())
            .collect();
        if !files.is_empty() || !removed.is_empty() {
            let select = s.model.with_untracked(index_select);
            let query = format!(
                "file in {}",
                serde_json::to_string(&files).unwrap_or_default()
            );
            let (list, docs) = api::join(
                api::op_as::<Selected>(
                    project,
                    "list",
                    json!({"select": select, "obsolete": true, "query": query}),
                ),
                api::op_as::<DocList>(project, "doc", json!({})),
            )
            .await;
            let Ok((rows, _)) = list else { return false };
            if s.project() != project {
                return true;
            }
            let mut idx = s
                .index
                .with_untracked(|i| i.apply(&removed, &files, rows.into_rows(), last));
            if let Ok((d, _)) = docs {
                idx.docs = d.files();
            }
            s.index.set(idx);
        } else {
            s.index.update(|i| i.revision = last);
        }
        let items = changes.iter().any(|c| {
            let d = &c.delta;
            !(d.added.is_empty() && d.changed.is_empty() && d.removed.is_empty())
        });
        s.docs_forget(project, |c| {
            c.revision >= last || !concerns(&c.value, &c.file, &written, items)
        });
        // The open document read again also when it is not kept (its read failed, or
        // it was being read when the change came).
        if let Some(f) = s.route.with_untracked(|r| r.file.clone())
            && written.contains(&f)
        {
            s.doc_versions
                .update(|v| *v.entry(doc_key(project, &f)).or_default() += 1);
        }
        s.rev.set(last);
        api::perf::painted("change read and shown", t0);
        true
    }

    /// A document read before and not changed since.
    pub fn doc_cached(&self, project: &str, file: &str) -> Option<Value> {
        self.docs.with_value(|d| {
            (d.iter())
                .find(|c| c.project == project && c.file == file)
                .map(|c| c.value.clone())
        })
    }

    /// Keep a document read at `revision`, for [`Store::doc_cached`]; the eight read last.
    pub fn doc_keep(&self, project: &str, file: &str, value: Value, revision: u64) {
        self.docs.update_value(|d| {
            d.retain(|c| !(c.project == project && c.file == file));
            d.push(CachedDoc {
                project: project.to_string(),
                file: file.to_string(),
                value,
                revision,
            });
            if d.len() > 8 {
                d.remove(0);
            }
        });
    }

    /// Forget the documents of `project` that `keep` refuses, and raise their versions.
    fn docs_forget(&self, project: &str, keep: impl Fn(&CachedDoc) -> bool) {
        let mut gone = Vec::new();
        self.docs.update_value(|d| {
            d.retain(|c| {
                let k = c.project != project || keep(c);
                if !k {
                    gone.push(doc_key(&c.project, &c.file));
                }
                k
            })
        });
        if !gone.is_empty() {
            self.doc_versions.update(|v| {
                for g in gone {
                    *v.entry(g).or_default() += 1;
                }
            });
        }
    }

    /// Read the check (and the links to review) again, the latest answer kept.
    fn read_check(&self, project: &str) {
        let s = *self;
        let n = s.next();
        s.check_asked.set_value(n);
        let p = project.to_string();
        spawn_local(async move {
            let answer = api::op_as::<Checked>(&p, "check", json!({})).await;
            if s.project() != p || s.check_asked.get_value() != n {
                return;
            }
            let c = match answer {
                Ok((c, _)) => c,
                Err(e) => {
                    let why = format!("The check could not be read: {}", e.message);
                    s.checked.set((p, Wait::Failed(why)));
                    return;
                }
            };
            let errors = c
                .diagnostics
                .iter()
                .filter(|x| x.severity == "error")
                .count();
            s.counts.set(CheckCounts {
                errors,
                warnings: c.diagnostics.len() - errors,
            });
            s.diags.set(c.diagnostics);
            s.checked.set((p, Wait::Done));
        });
        if s.served().is_some_and(|p| p.review) {
            let p = project.to_string();
            spawn_local(async move {
                let r = api::read(&p, "review", json!({"list": true})).await;
                if s.project() == p && s.check_asked.get_value() == n {
                    if let Ok(v) = &r {
                        s.review_count
                            .set(v["links"].as_array().map_or(0, Vec::len));
                    }
                    s.review.set(Some(r));
                }
            });
        }
    }

    pub fn on_event(&self, e: Event) {
        match e {
            Event::Hello(h) => {
                let new_instance = self
                    .hello
                    .with_untracked(|o| o.as_ref().is_some_and(|o| o.instance != h.instance));
                let mut requests = h.requests.clone();
                requests.sort_by_key(|r| std::cmp::Reverse(r.asked));
                // A revision missed while the stream was away is read whole.
                let p = self.project();
                let missed = self.index_of.get_value() == p
                    && h.projects.iter().any(|x| {
                        x.id == p && x.revision != self.index.with_untracked(|i| i.revision)
                    });
                self.requests.set(requests);
                self.hello.set(Some(h));
                if new_instance || missed {
                    self.reload();
                } else {
                    // Another project changed while the stream was away.
                    self.read_others();
                }
            }
            Event::Changed {
                project,
                revision,
                source,
                actor,
                files,
                items,
                check,
            } => {
                let mine = project == self.project();
                let row = self.index.with_untracked(|i| {
                    let name = |id: &str| {
                        i.find(id)
                            .map_or_else(|| id[..8.min(id.len())].to_string(), Row::name)
                    };
                    let at = (js_sys::Date::now() / 1000.0) as u64;
                    Activity::from_delta(at, source.into(), &actor, &project, &items, &files, name)
                });
                let shown = self.project();
                // Older rows are settled, this one's items marked (another's change to this
                // project), and removed items lose their mark, whoever removed them.
                self.activity.update(|f| {
                    f.record(row, &shown);
                    f.forget(&items.removed);
                });
                if mine {
                    if source != Source::Web {
                        let summary = self.activity.with_untracked(|f| {
                            self.index.with_untracked(|i| {
                                (f.rows.first())
                                    .map(|a| a.summary(|id| i.find(id).map(Row::name)))
                                    .unwrap_or_default()
                            })
                        });
                        self.toast(format!("{}: {summary}", By::from(source).who()), false);
                    }
                    self.counts.set(check);
                    if files.iter().any(|f| f == "tyr-model.yaml") {
                        // Its types and fields decide what the index asks for.
                        self.model_changed();
                    } else {
                        self.changed(Change {
                            revision,
                            delta: items,
                            files: files.clone(),
                        });
                    }
                }
                self.hello.update(|h| {
                    if let Some(h) = h
                        && let Some(p) = h.projects.iter_mut().find(|p| p.id == project)
                    {
                        p.revision = revision;
                    }
                });
                if !mine {
                    // Its names, for the autolinks shown here.
                    self.read_others();
                }
            }
            // Another project's history may be in this one's log (an external project of
            // this one, in its own repository): any history read again.
            Event::Vcs { .. } => self.vcs_rev.update(|v| *v += 1),
            // A write of this server waits for another writer: a notice, in every window of
            // the project, that goes after a while.
            Event::Waiting { project, message } => {
                if project == self.project() {
                    self.toast_warn(crate::views::sentence(&message));
                }
            }
            // The pins changed: in another window, the terminal UI or by `tyr pin`.
            Event::Pins { project, list } => {
                if project == self.project() {
                    crate::pins::set(project, list);
                }
            }
            Event::Point(r) => {
                if !r.answer.waiting()
                    && self
                        .touring
                        .with_untracked(|t| t.as_deref() == Some(&r.request))
                {
                    self.touring.set(None);
                }
                self.requests
                    .update(|v| match v.iter_mut().find(|x| x.request == r.request) {
                        Some(x) => *x = r,
                        None => v.insert(0, r),
                    });
            }
        }
    }

    /// Answer request `id`: `later`, `dismissed` or `done`.
    pub fn answer(&self, id: &str, answer: &'static str) {
        self.requests.update(|v| {
            if let Some(x) = v.iter_mut().find(|x| x.request == id) {
                x.answer = match answer {
                    "later" => Answer::Later,
                    "done" => Answer::Done,
                    _ => Answer::Dismissed,
                };
            }
        });
        if self.touring.with_untracked(|t| t.as_deref() == Some(id)) {
            self.touring.set(None);
        }
        let body = serde_json::json!({"request": id, "answer": answer});
        spawn_local(async move { api::answer(body).await });
    }

    /// Go to place `k` of request `r`: there, the view picks what it names; the place is
    /// marked seen, here and in every window.
    pub fn go_place(&self, r: &PointRequest, k: usize) {
        let Some(t) = r.targets.get(k) else {
            return;
        };
        let served = self.hello.with_untracked(|h| {
            h.as_ref()
                .and_then(|h| h.projects.iter().find(|p| p.id == r.project).cloned())
        });
        let (vcs, review) = served
            .as_ref()
            .map_or((false, false), |p| (p.vcs, p.review));
        // The index is the shown project's: another project's places are named as given.
        let here = self.project() == r.project;
        let (route, pick, note) = self.index.with_untracked(|i| {
            if here {
                place_route(&t.place, &r.project, i, vcs, review)
            } else {
                place_route(&t.place, &r.project, &Index::default(), vcs, review)
            }
        });
        self.requests.update(|v| {
            if let Some(m) = v
                .iter_mut()
                .find(|x| x.request == r.request)
                .and_then(|x| x.marks.get_mut(k))
            {
                m.seen = true;
            }
        });
        self.touring.set(Some(r.request.clone()));
        self.pick.set(pick);
        if let Some(n) = note {
            self.toast(n, false);
        }
        self.go(route);
        crate::shell::scroll_to_focus();
        let body = serde_json::json!({"request": r.request, "seen": k});
        spawn_local(async move { api::answer(body).await });
    }

    pub fn apply_theme(&self) {
        let t = self.theme.get();
        save("tyr-theme", &t);
        if let Some(el) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
        {
            let _ = el.set_attribute("data-theme", &t);
        }
    }
}

use wasm_bindgen::JsCast;

/// What a model (as the `model` operation gives it) turns on, as the server's hello says
/// it: Review (a link type with `review: true`) and Impact and Log (`vcs:`).
pub fn flags_of(model: &Value) -> (bool, bool) {
    let review = (model["links"].as_array().into_iter().flatten()).any(|l| l["review"] == true);
    let vcs = model["vcs"].as_str().is_some_and(|v| v != "none");
    (review, vcs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, key: &str, links: &[(&str, &str)]) -> Row {
        let mut r = Row::test(id, key, "a.md", 1, links);
        r.ty = "t".into();
        r.title = None;
        r
    }

    fn diag(item: &str, severity: &str) -> Diag {
        Diag {
            file: "a.md".into(),
            line: 1,
            col: 1,
            severity: severity.into(),
            code: "link-to-obsolete".into(),
            message: String::new(),
            item: Some(Value::String(item.into())),
        }
    }

    /// <tyr-item id="4f1572cb-ceaf-4c90-9e2d-6ab71220b2e0" type="unittest">
    /// The check names an item by its key (else its short id), not its id: the marks of
    /// the tree, Pinned, Current and the item pane find it so, by id, an error winning
    /// over a warning of the same item; a name of no item marks nothing.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marks_find_items_named_by_key() {
        let idx = Index::new(
            vec![
                row("aaaaaaaa-1111", "SW-1", &[]),
                row("bbbbbbbb-2222", "SW-2", &[]),
            ],
            Default::default(),
            1,
        );
        let d = [
            diag("SW-2", "warning"),
            diag("SW-2", "error"),
            diag("SW-1", "warning"),
            diag("SW-9", "error"),
        ];
        let p = problem_map(&idx, &d);
        assert_eq!(p.len(), 2);
        assert_eq!(p.get("bbbbbbbb-2222"), Some(&true));
        assert_eq!(p.get("aaaaaaaa-1111"), Some(&false));
        assert!(d[0].is_about(&idx.rows[1]));
        assert!(!d[0].is_about(&idx.rows[0]));
    }

    /// <tyr-item id="17bf87a0-652a-4e8a-9e0e-e694631c3374" type="unittest">
    /// An item without a key is named by its short id, a unique prefix of its id: the
    /// marks find it by that prefix; a prefix of two items marks neither.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn problems_map_resolves_short_ids() {
        let mut a = row("0123abcd-1111-2222", "", &[]);
        a.key = None;
        let mut b = row("0123abcd-1112-3333", "", &[]);
        b.key = None;
        let idx = Index::new(vec![a, b], Default::default(), 1);
        let d = [diag("0123abcd-1111", "warning"), diag("0123abcd", "error")];
        let p = problem_map(&idx, &d);
        assert_eq!(p.len(), 1);
        assert_eq!(p.get("0123abcd-1111-2222"), Some(&false));
        assert!(d[0].is_about(&idx.rows[0]));
        assert!(!d[0].is_about(&idx.rows[1]));
    }

    /// <tyr-item id="5b0a57ee-c468-4148-aa37-b76a0bdaf504" type="unittest">
    /// The model read again says what it turns on: Review with a `review: true` link type,
    /// Impact and Log with version control.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_model_turns_perspectives_on() {
        let m = serde_json::json!({"vcs": "none", "links": [{"name": "refines"}]});
        assert_eq!(flags_of(&m), (false, false));
        let m = serde_json::json!({"vcs": "git", "links": [{"name": "a"}, {"name": "b", "review": true}]});
        assert_eq!(flags_of(&m), (true, true));
    }

    /// <tyr-item id="37861156-42c8-4098-a703-1c6ac87438c2" type="unittest">
    /// An item deleted in the web UI gives the focus to the item before it in its file,
    /// else the one after, else to none.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_deleted_item_leaves_the_focus_beside_it() {
        let mut b = row("bbbbbbbb-2222", "SW-2", &[]);
        b.file = "b.md".into();
        let idx = Index::new(
            vec![
                row("aaaaaaaa-1111", "SW-1", &[]),
                b,
                row("cccccccc-3333", "", &[]),
            ],
            Default::default(),
            1,
        );
        assert_eq!(idx.beside("cccccccc-3333").as_deref(), Some("SW-1"));
        assert_eq!(
            idx.beside("aaaaaaaa-1111").as_deref(),
            Some("cccccccc-3333")
        );
        assert_eq!(idx.beside("bbbbbbbb-2222"), None);
    }

    /// <tyr-item id="0df23686-dfb6-478c-ae19-81bebe6f4944" type="unittest">
    /// Going to a place of an agent's request: an item in Browse (or Document, in its
    /// file), a file at the item holding its line, a link chosen in Review, an item's
    /// changes in Impact, the problems of a file in Check; a link without a reviewed link
    /// type and a change without version control show the item in Browse and say why.
    /// <tyr-link type="verifies" target="1272fa10-0145-45ed-927c-01ffd8ca78a4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_go_to_their_views() {
        let mut b = row("bbbbbbbb-2222", "SW-2", &[("refines", "aaaaaaaa-1111")]);
        b.file = "b.md".into();
        b.line = 10;
        let mut c = row("cccccccc-3333", "SW-3", &[]);
        c.file = "b.md".into();
        c.line = 30;
        let idx = Index::new(
            vec![row("aaaaaaaa-1111", "SYS-1", &[]), b, c],
            Default::default(),
            1,
        );
        let go = |p: Place, vcs, review| place_route(&p, "_", &idx, vcs, review);
        let (r, pick, note) = go(
            Place::Item {
                item: "bbbbbbbb".into(),
                perspective: Some("doc".into()),
            },
            true,
            true,
        );
        assert_eq!(
            (r.persp, r.item.as_deref(), r.file.as_deref()),
            (Persp::Document, Some("SW-2"), Some("b.md"))
        );
        assert!(pick.is_none() && note.is_none());
        let (r, _, _) = go(
            Place::Document {
                file: "b.md".into(),
                line: Some(31),
            },
            true,
            true,
        );
        assert_eq!(
            (r.persp, r.item.as_deref()),
            (Persp::Document, Some("SW-3"))
        );
        let (r, _, _) = go(
            Place::Document {
                file: "b.md".into(),
                line: Some(20),
            },
            true,
            true,
        );
        assert_eq!(r.item.as_deref(), Some("SW-2"));
        let link = Place::Link {
            item: "SW-2".into(),
            link_type: "refines".into(),
            target: "SYS-1".into(),
        };
        let (r, pick, _) = go(link.clone(), true, true);
        assert_eq!(r.persp, Persp::Review);
        assert!(matches!(pick, Some(Pick::Link { .. })));
        let (r, pick, note) = go(link, true, false);
        assert_eq!((r.persp, r.item.as_deref()), (Persp::Browse, Some("SW-2")));
        assert!(pick.is_none() && note.unwrap().contains("review: true"));
        let change = Place::Change {
            item: "SW-3".into(),
            base: Some("main".into()),
        };
        let (r, pick, _) = go(change.clone(), true, true);
        assert_eq!(r.persp, Persp::Impact);
        assert_eq!(
            pick,
            Some(Pick::Change {
                item: "cccccccc-3333".into(),
                base: Some("main".into())
            })
        );
        let (r, _, note) = go(change, false, true);
        assert_eq!(r.persp, Persp::Browse);
        assert!(note.unwrap().contains("vcs: git"));
        let (r, pick, _) = go(
            Place::Problems {
                item: None,
                file: Some("b.md".into()),
            },
            true,
            true,
        );
        assert_eq!(r.persp, Persp::Check);
        assert_eq!(
            pick,
            Some(Pick::Problems {
                item: None,
                file: Some("b.md".into()),
                label: "b.md".into()
            })
        );
        let (_, _, note) = go(Place::Unknown, true, true);
        assert!(note.is_some());
    }

    /// <tyr-item id="0b6f3a51-9d2e-4c47-8e15-6a3c2f7d9e01" type="unittest">
    /// Every view has its own address: an address names the project (whose id holds `/`),
    /// the perspective, a document's file and the focused item, and is read back the
    /// same; `item/KEY` (as `tyr webui KEY` opens it) is Browse on the item. The trace
    /// tree puts an item under the item it refines and above one that a `direction:
    /// down` link reaches, by link type and then in file order (SW-10 before SW-2 when
    /// the file has it so).
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn addresses_and_the_trace_tree() {
        let ids = vec!["tyr/brake".to_string(), "tyr/brake-customer".to_string()];
        let r = Route::parse(
            "/p/tyr/brake-customer/doc/req/a%20b.md",
            "?item=SW-1",
            &ids,
            "tyr/brake",
        );
        assert_eq!(r.project, "tyr/brake-customer");
        assert_eq!(r.persp, Persp::Document);
        assert_eq!(r.file.as_deref(), Some("req/a b.md"));
        assert_eq!(r.item.as_deref(), Some("SW-1"));
        let back = r.url();
        let (path, search) = back.split_once('?').unwrap();
        assert_eq!(
            Route::parse(path, search, &ids, "x"),
            Route {
                file: Some("req/a b.md".into()),
                ..r
            }
        );
        let i = Route::parse("/p/tyr/brake/item/SW-9", "", &ids, "x");
        assert_eq!(
            (i.persp, i.item.as_deref(), i.project.as_str()),
            (Persp::Browse, Some("SW-9"), "tyr/brake")
        );
        assert_eq!(
            Route::parse("/", "", &ids, "tyr/brake").project,
            "tyr/brake"
        );

        let idx = Index::new(
            vec![
                row("s1", "SYS-1", &[]),
                row("w10", "SW-10", &[("refines", "s1")]),
                row("w2", "SW-2", &[("refines", "s1")]),
                row("n", "NOTE-1", &[("relates", "w2")]),
            ],
            ["relates".to_string()].into_iter().collect(),
            1,
        );
        let ch = idx.children();
        let names = |v: &[usize]| v.iter().map(|&i| idx.rows[i].name()).collect::<Vec<_>>();
        // In file order, as the TUI and `tyr list` give them: not sorted by name.
        assert_eq!(names(&ch[0]), ["SW-10", "SW-2"]);
        assert_eq!(names(&ch[3]), ["SW-2"]);
        assert_eq!(names(&idx.up(&idx.rows[2])), ["SYS-1", "NOTE-1"]);
        assert!(idx.up(&idx.rows[0]).is_empty());
        // The roots, kept with the index, are the items with nothing above them.
        for i in 0..idx.rows.len() {
            assert_eq!(idx.is_root(i), idx.up(&idx.rows[i]).is_empty(), "{i}");
        }
        assert_eq!(idx.find("SW-10").map(Row::name).as_deref(), Some("SW-10"));
    }

    /// <tyr-item id="55364596-8e24-4ce5-b5e8-7490c4e668e0" type="unittest">
    /// The index reads `list --select` rows (a key that is the short id is no key, links
    /// as `type ID` with another project's before `:`), asks for `status` only where the
    /// model has it, and follows a change: the removed items and every item of the files
    /// named left out, those files' items now put in, the roots found again; a change that
    /// skips a revision is not followed.
    /// <tyr-link type="verifies" target="8633f4ef-283a-49ea-aa8e-af513237c834"></tyr-link>
    /// </tyr-item>
    #[test]
    fn index_reads_rows_and_follows_changes() {
        let sel: Selected = serde_json::from_value(json!({
            "columns": ["id", "key", "type", "title", "file", "line", "end_line", "obsolete", "hash", "link_ids", "status"],
            "rows": [
                ["aaaaaaaa-1111", "SYS-1", "sys", "Top", "a.md", 3, 5, false, "h1", [], "approved"],
                ["bbbbbbbb-2222", "bbbbbbbb", "sw", "", "b.md", 1, 2, true, "h2",
                    ["refines aaaaaaaa-1111", "complies_with regs/lib:cccccccc-3333"], null],
            ],
        }))
        .unwrap();
        let rows = sel.into_rows();
        assert_eq!(rows[0].key.as_deref(), Some("SYS-1"));
        assert_eq!(rows[0].status.as_deref(), Some("approved"));
        assert_eq!((rows[0].line, rows[0].end_line), (3, Some(5)));
        assert_eq!(rows[1].key, None);
        assert_eq!(rows[1].title, None);
        assert!(rows[1].obsolete);
        assert_eq!(rows[1].hash, "h2");
        assert_eq!(
            rows[1].links,
            [
                RowLink {
                    ty: "refines".into(),
                    target: "aaaaaaaa-1111".into(),
                    project: None
                },
                RowLink {
                    ty: "complies_with".into(),
                    target: "cccccccc-3333".into(),
                    project: Some("regs/lib".into())
                },
            ]
        );
        let without = json!({"items": [{"name": "sw", "fields": [{"name": "asil"}]}]});
        assert!(!index_select(&without).contains(&"status".to_string()));
        let with = json!({"items": [{"name": "sw", "fields": [{"name": "status"}]}]});
        assert_eq!(
            index_select(&with).last().map(String::as_str),
            Some("status")
        );

        let mut idx = Index::new(rows, Default::default(), 4);
        idx.docs = vec!["a.md".into(), "b.md".into()];
        assert!(!idx.is_root(1) && idx.is_root(0));
        // b.md now holds a new item, without the link; SYS-1 was removed.
        let new = Row::test(
            "dddddddd-4444",
            "SW-2",
            "b.md",
            7,
            &[("refines", "aaaaaaaa-1111")],
        );
        let next = idx.apply(&["aaaaaaaa-1111".into()], &["b.md".into()], vec![new], 5);
        let names: Vec<String> = next.rows.iter().map(Row::name).collect();
        assert_eq!(names, ["SW-2"]);
        assert_eq!(next.revision, 5);
        assert_eq!(next.docs, idx.docs);
        assert!(next.is_root(0), "its target is gone");
        let d = Delta::default();
        let c = |revision| Change {
            revision,
            delta: d.clone(),
            files: Vec::new(),
        };
        assert!(consecutive(4, &[c(5), c(6)]));
        assert!(!consecutive(4, &[c(6)]));
        assert!(!consecutive(4, &[c(5), c(7)]));
    }

    /// <tyr-item id="072f5a20-c698-4376-9653-32d52d11c9d8" type="unittest">
    /// A document is read again when a change names its file, or touches items while it
    /// lists or tabulates some; a document of its own items only stays as read when other
    /// files change.
    /// <tyr-link type="verifies" target="3e4e7733-905e-47d0-85b7-97109207041d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn documents_are_read_again_when_a_change_concerns_them() {
        let own =
            json!({"parts": [{"line": 1, "text": "# A"}, {"line": 3, "item": {"item": "SW-1"}}]});
        let lists = json!({"parts": [{"line": 3, "item": {"item": "SW-9"}, "listed": true}]});
        let table = json!({"parts": [{"line": 3, "table": {"columns": ["key"], "rows": []}}]});
        let other = ["b.md".to_string()];
        assert!(concerns(&own, "a.md", &["a.md".to_string()], false));
        assert!(!concerns(&own, "a.md", &other, true));
        assert!(concerns(&lists, "a.md", &other, true));
        assert!(
            !concerns(&lists, "a.md", &other, false),
            "only a document changed"
        );
        assert!(concerns(&table, "a.md", &other, true));
    }

    /// <tyr-item id="f0119c3f-64a9-4ec4-909f-2a41a9877ad6" type="unittest">
    /// Removed items lose their mark of a change: those a change names, and those a
    /// project read again no longer has.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn removed_items_lose_their_mark() {
        let mut feed = Feed::default();
        feed.fresh.extend(["a".to_string(), "b".to_string()]);
        assert!(feed.forget(&["a".to_string(), "x".to_string()]));
        assert_eq!(feed.fresh, ["b".to_string()].into());
        assert!(!feed.forget(&["x".to_string()]));
        let old = Index::new(
            vec![
                row("a", "SW-1", &[]),
                row("b", "SW-2", &[]),
                row("c", "", &[]),
            ],
            Default::default(),
            1,
        );
        let new = Index::new(vec![row("c", "", &[])], Default::default(), 2);
        assert_eq!(gone(&old, &new), ["a", "b"]);
        assert!(feed.forget(&gone(&old, &new)));
        assert!(feed.fresh.is_empty());
    }
}
