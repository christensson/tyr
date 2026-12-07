//! The app's state, shared through Leptos' context: the server's hello, the route, the
//! project's items (one `list --full` per revision), the check, and the live feed.

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde::Deserialize;
use serde_json::{Value, json};
use tyr_core::api::point::{Answer, Place, PointRequest};
use tyr_core::api::wire::{CheckCounts, Event, Hello, Source};

use crate::api;

/// The perspectives, in the order of the header and keys 1–6.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Persp {
    Browse,
    Document,
    Check,
    Review,
    Impact,
    Log,
    Model,
}

impl Persp {
    pub const ALL: [Persp; 7] = [
        Persp::Browse,
        Persp::Document,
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
/// `/p/{project}/item/{KEY}` (Browse, focused), as `tyr webui ITEM` opens it.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    pub project: String,
    pub persp: Persp,
    pub item: Option<String>,
    pub file: Option<String>,
}

impl Route {
    pub fn url(&self) -> String {
        let path = |p: &str| p.split('/').map(encode).collect::<Vec<_>>().join("/");
        let mut u = format!("/p/{}/{}", path(&self.project), self.persp.slug());
        if let Some(f) = &self.file {
            u.push('/');
            u.push_str(&path(f));
        }
        if let Some(i) = &self.item {
            u.push_str("?item=");
            u.push_str(&encode(i));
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
        };
        r.item = search
            .trim_start_matches('?')
            .split('&')
            .find_map(|kv| kv.strip_prefix("item="))
            .map(decode)
            .filter(|i| !i.is_empty());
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

/// An item as `list --full` gives it.
#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Row {
    pub id: String,
    #[serde(default)]
    pub key: Option<String>,
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub title: Option<String>,
    pub file: String,
    pub line: usize,
    #[serde(default)]
    pub end_line: Option<usize>,
    #[serde(default)]
    pub fields: serde_json::Map<String, Value>,
    #[serde(default)]
    pub data: String,
    #[serde(default)]
    pub links: Vec<RowLink>,
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub obsolete: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct RowLink {
    #[serde(rename = "type")]
    pub ty: String,
    pub target: String,
    #[serde(default)]
    pub key: Option<String>,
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
    pub fn item_id(&self) -> Option<String> {
        match &self.item {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(o)) => o.get("id").and_then(Value::as_str).map(str::to_string),
            _ => None,
        }
    }
}

/// A change the feed shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    pub n: u64,
    pub time: String,
    pub source: Source,
    pub actor: String,
    pub project: String,
    /// Added items by id: named once the project has been read again.
    pub added: Vec<String>,
    /// Changed and removed items, named when the change came, and the files.
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    pub files: Vec<String>,
    pub items: Vec<String>,
}

impl Activity {
    /// What it did, naming added items by key where the index knows them.
    pub fn summary(&self, index: &Index) -> String {
        let added: Vec<String> = self
            .added
            .iter()
            .map(|id| {
                index
                    .find(id)
                    .map_or_else(|| "a new item".to_string(), Row::name)
            })
            .collect();
        describe(&added, &self.changed, &self.removed, &self.files)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub n: u64,
    pub text: String,
    pub error: bool,
}

/// The project's items, indexed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub rows: Vec<Row>,
    pub by_id: HashMap<String, usize>,
    pub by_key: HashMap<String, usize>,
    /// Link types whose target is downstream (`direction: down`).
    pub down_types: HashSet<String>,
    pub revision: u64,
    /// Every document's path, sorted: also those without items (`doc`).
    pub docs: Vec<String>,
}

impl Index {
    pub fn new(rows: Vec<Row>, down_types: HashSet<String>, revision: u64) -> Index {
        let mut by_id = HashMap::new();
        let mut by_key = HashMap::new();
        for (i, r) in rows.iter().enumerate() {
            by_id.insert(r.id.clone(), i);
            if let Some(k) = &r.key {
                by_key.insert(k.clone(), i);
            }
        }
        Index {
            rows,
            by_id,
            by_key,
            down_types,
            revision,
            docs: Vec::new(),
        }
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
    pub fn children(&self) -> Vec<Vec<usize>> {
        let mut ch = vec![Vec::new(); self.rows.len()];
        for (i, r) in self.rows.iter().enumerate() {
            for l in &r.links {
                let Some(&t) = self.by_id.get(&l.target) else {
                    continue;
                };
                if self.down_types.contains(&l.ty) {
                    ch[i].push(t);
                } else {
                    ch[t].push(i);
                }
            }
        }
        for c in &mut ch {
            c.sort_by(|a, b| natural(&self.rows[*a].name(), &self.rows[*b].name()));
            c.dedup();
        }
        ch
    }
}

/// Compare names with numbers in order: SW-2 before SW-10.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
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
    parts(a).cmp(&parts(b))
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
    pub diags: RwSignal<Vec<Diag>>,
    pub counts: RwSignal<CheckCounts>,
    pub review_count: RwSignal<usize>,
    pub live: RwSignal<bool>,
    pub activity: RwSignal<Vec<Activity>>,
    /// Ids changed by others since the user last looked, for a mark.
    pub fresh: RwSignal<HashSet<String>>,
    pub toasts: RwSignal<Vec<Toast>>,
    pub theme: RwSignal<String>,
    pub palette: RwSignal<bool>,
    pub help: RwSignal<bool>,
    pub feed: RwSignal<bool>,
    pub nav_files: RwSignal<bool>,
    pub filter: RwSignal<String>,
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
    /// The panes beside the perspective: their widths, and whether they are open.
    pub panes: crate::panes::Panes,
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

pub fn saved(key: &str) -> Option<String> {
    storage()?.get_item(key).ok()?
}

pub fn save(key: &str, value: &str) {
    if let Some(s) = storage() {
        let _ = s.set_item(key, value);
    }
}

/// What a change did, in the feed's words: "added SW-3; changed SW-1, SW-2".
pub fn describe(
    added: &[String],
    changed: &[String],
    removed: &[String],
    files: &[String],
) -> String {
    let mut parts = Vec::new();
    for (verb, names) in [("added", added), ("changed", changed), ("removed", removed)] {
        if !names.is_empty() {
            parts.push(format!("{verb} {}", names.join(", ")));
        }
    }
    if parts.is_empty() {
        parts.push(format!("changed {}", files.join(", ")));
    }
    parts.join("; ")
}

pub fn now() -> String {
    let d = js_sys::Date::new_0();
    format!("{:02}:{:02}", d.get_hours(), d.get_minutes())
}

impl Store {
    pub fn new() -> Store {
        let theme = saved("tyr-theme").unwrap_or_else(|| "auto".into());
        Store {
            hello: RwSignal::new(None),
            fatal: RwSignal::new(None),
            route: RwSignal::new(Route {
                project: "_".into(),
                persp: Persp::Browse,
                item: None,
                file: None,
            }),
            rev: RwSignal::new(0),
            vcs_rev: RwSignal::new(0),
            shown: RwSignal::new(None),
            index: RwSignal::new(Index::default()),
            model: RwSignal::new(Value::Null),
            diags: RwSignal::new(Vec::new()),
            counts: RwSignal::new(CheckCounts::default()),
            review_count: RwSignal::new(0),
            live: RwSignal::new(false),
            activity: RwSignal::new(Vec::new()),
            fresh: RwSignal::new(HashSet::new()),
            toasts: RwSignal::new(Vec::new()),
            theme: RwSignal::new(theme),
            palette: RwSignal::new(false),
            help: RwSignal::new(false),
            feed: RwSignal::new(false),
            nav_files: RwSignal::new(saved("tyr-nav").as_deref() == Some("files")),
            filter: RwSignal::new(String::new()),
            show_obsolete: RwSignal::new(false),
            requests: RwSignal::new(Vec::new()),
            requests_open: RwSignal::new(false),
            touring: RwSignal::new(None),
            pick: RwSignal::new(None),
            find: crate::find::FindState::new(),
            panes: crate::panes::Panes::load(),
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

    /// The served project the route names.
    pub fn served(&self) -> Option<tyr_core::api::wire::ServedProject> {
        let p = self.route.with(|r| r.project.clone());
        self.hello.with(|h| {
            h.as_ref()
                .and_then(|h| h.projects.iter().find(|s| s.id == p).cloned())
        })
    }

    pub fn toast(&self, text: impl Into<String>, error: bool) {
        let n = self.next();
        let text = text.into();
        self.toasts.update(|t| t.push(Toast { n, text, error }));
        let toasts = self.toasts;
        let close = wasm_bindgen::closure::Closure::once_into_js(move || {
            toasts.update(|t| t.retain(|x| x.n != n));
        });
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(
                close.unchecked_ref(),
                if error { 9000 } else { 5000 },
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

    fn seen(&self, item: &str) {
        self.fresh.update(|f| {
            if let Some(row) = self.index.with_untracked(|i| i.find(item).cloned()) {
                f.remove(&row.id);
            }
        });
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
        self.go(r);
    }

    /// The model file was written here: read the model again with the project.
    pub fn model_changed(&self) {
        self.model_for.set_value(String::new());
        self.reload();
    }

    /// Load what every view uses: the items, the model, the check. Called on start, on a
    /// change and on switching projects.
    pub fn reload(&self) {
        let s = *self;
        let project = self.project();
        spawn_local(async move {
            if s.model_for.get_value() != project
                && let Ok(m) = api::read(&project, "model", json!({})).await
            {
                s.model.set(m);
                s.model_for.set_value(project.clone());
            }
            let down: HashSet<String> = s.model.with_untracked(|m| {
                m["links"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter(|l| l["direction"] == "down")
                            .filter_map(|l| l["name"].as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            });
            match api::op(&project, "list", json!({"full": true, "obsolete": true})).await {
                // An answer for another project (switched meanwhile), or older than the
                // one shown (reloads overlap when changes come in a burst), is dropped.
                Ok((_, rev))
                    if s.project() != project || rev < s.index.with_untracked(|i| i.revision) =>
                {
                    return;
                }
                Ok((v, rev)) => {
                    let rows: Vec<Row> =
                        serde_json::from_value(v["items"].clone()).unwrap_or_default();
                    let mut idx = Index::new(rows, down, rev);
                    // Every document, also one without items (the tree by files lists
                    // it), read at the same revision; else for now only the items' files
                    // (a newer reload is on its way).
                    idx.docs = match api::op(&project, "doc", json!({})).await {
                        Ok((d, r)) if r == rev => (d["documents"].as_array())
                            .map(|a| {
                                (a.iter())
                                    .filter_map(|d| d["file"].as_str().map(str::to_string))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        _ => Vec::new(),
                    };
                    // Switched to another project, or overtaken, meanwhile.
                    if s.project() != project || rev < s.index.with_untracked(|i| i.revision) {
                        return;
                    }
                    s.index.set(idx);
                    s.rev.set(rev);
                }
                Err(e) => s.toast(e.message, true),
            }
            if let Ok(c) = api::read(&project, "check", json!({})).await
                && s.project() == project
            {
                let d: Vec<Diag> =
                    serde_json::from_value(c["diagnostics"].clone()).unwrap_or_default();
                let errors = d.iter().filter(|x| x.severity == "error").count();
                s.counts.set(CheckCounts {
                    errors,
                    warnings: d.len() - errors,
                });
                s.diags.set(d);
            }
            if s.served().is_some_and(|p| p.review)
                && let Ok(r) = api::read(&project, "review", json!({"list": true})).await
            {
                s.review_count
                    .set(r["links"].as_array().map_or(0, Vec::len));
            }
        });
    }

    pub fn on_event(&self, e: Event) {
        match e {
            Event::Hello(h) => {
                let new_instance = self
                    .hello
                    .with_untracked(|o| o.as_ref().is_some_and(|o| o.instance != h.instance));
                let mut requests = h.requests.clone();
                requests.sort_by_key(|r| std::cmp::Reverse(r.asked));
                self.requests.set(requests);
                self.hello.set(Some(h));
                if new_instance {
                    self.reload();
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
                let names = |ids: &[String]| -> Vec<String> {
                    self.index.with_untracked(|i| {
                        ids.iter()
                            .map(|id| {
                                i.find(id)
                                    .map_or_else(|| id[..8.min(id.len())].to_string(), Row::name)
                            })
                            .collect()
                    })
                };
                let changed = names(&items.changed);
                let removed = names(&items.removed);
                let n = self.next();
                let mut all = items.added.clone();
                all.extend(items.changed.iter().cloned());
                self.activity.update(|a| {
                    a.insert(
                        0,
                        Activity {
                            n,
                            time: now(),
                            source,
                            actor: actor.clone(),
                            project: project.clone(),
                            added: items.added.clone(),
                            changed: changed.clone(),
                            removed: removed.clone(),
                            files: files.clone(),
                            items: all.clone(),
                        },
                    );
                    a.truncate(100);
                });
                if mine {
                    if source != Source::Web {
                        self.fresh.update(|f| f.extend(all.iter().cloned()));
                        let who = match source {
                            Source::Mcp => "An agent (MCP)",
                            Source::Disk => "A change on disk",
                            Source::Web => "You",
                        };
                        let summary = self.activity.with_untracked(|a| {
                            self.index.with_untracked(|i| {
                                a.first().map(|x| x.summary(i)).unwrap_or_default()
                            })
                        });
                        self.toast(format!("{who}: {summary}"), false);
                    }
                    self.counts.set(check);
                    if revision > self.rev.get_untracked() {
                        self.reload();
                    }
                }
                self.hello.update(|h| {
                    if let Some(h) = h
                        && let Some(p) = h.projects.iter_mut().find(|p| p.id == project)
                    {
                        p.revision = revision;
                    }
                });
            }
            // Another project's history may be in this one's log (an external project of
            // this one, in its own repository): any history read again.
            Event::Vcs { .. } => self.vcs_rev.update(|v| *v += 1),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, key: &str, links: &[(&str, &str)]) -> Row {
        Row {
            id: id.into(),
            key: Some(key.into()),
            ty: "t".into(),
            title: None,
            file: "a.md".into(),
            line: 1,
            end_line: None,
            fields: Default::default(),
            data: String::new(),
            links: links
                .iter()
                .map(|(t, to)| RowLink {
                    ty: t.to_string(),
                    target: to.to_string(),
                    key: None,
                })
                .collect(),
            hash: String::new(),
            obsolete: false,
        }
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
    /// down` link reaches, in natural order (SW-2 before SW-10).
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
        assert_eq!(names(&ch[0]), ["SW-2", "SW-10"]);
        assert_eq!(names(&ch[3]), ["SW-2"]);
        assert_eq!(names(&idx.up(&idx.rows[2])), ["SYS-1", "NOTE-1"]);
        assert!(idx.up(&idx.rows[0]).is_empty());
        assert_eq!(idx.find("SW-10").map(Row::name).as_deref(), Some("SW-10"));
    }

    /// <tyr-item id="5c2e8f14-7a3b-4d96-b0e2-1f9a6c4d8e02" type="unittest">
    /// A change from the event stream is told as the items it added, changed and
    /// removed, by key, else as the files it changed.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn changes_are_told_by_key() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            describe(&s(&["SW-3"]), &s(&["SW-1", "SW-2"]), &[], &s(&["a.md"])),
            "added SW-3; changed SW-1, SW-2"
        );
        assert_eq!(describe(&[], &[], &[], &s(&["a.md"])), "changed a.md");
    }
}
