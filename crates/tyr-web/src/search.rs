//! The Search perspective: a search box (words for titles, keys, text and fields, or a CEL query, told
//! apart by `tyr_core::query::classify`), the matches in a list with columns of one's
//! choice and several chosen at once, and below it the chosen items, read as Document
//! shows them. Words are matched here, in the index the app already holds, as they are
//! typed (titles and keys; the server adds the items whose text or text fields hold them,
//! after those, each found in fields alone saying which, once typing rests); a query is run by the server on Enter, a page at a time (`list` with `offset`
//! and `limit`). The list draws only the rows in view. Only what is shown is read: the
//! added columns for the rows in view, the text and the placed values for the items read.

use std::collections::{HashMap, HashSet};

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::query::{QueryMode, classify, returns_to, search_words, words_match};
use tyr_core::query_builder::{self as qb, Catalog};
use wasm_bindgen::JsCast;

use crate::api;
use crate::icons::{Icon, icon};
use crate::latest::Latest;
use crate::pictures::{Images, Source};

mod columns;
use crate::shell::{empty_state, follow_refs, marks, selecting};
use crate::state::{OwnId, Persp, Row, TypeOf, save, saved, store};
use crate::views::{Laid, laid_body, laid_line};

/// A row's height in the list, in pixels (the CSS gives it too: `.sgrid-row`).
pub const ROW_H: f64 = 30.0;
/// How many matches of a query are read at a time.
pub const PAGE: usize = 200;
/// How many chosen items are read at first; the rest on asking.
pub const READ_MAX: usize = 50;
/// Rows drawn beyond those in view, above and below.
const OVERSCAN: usize = 20;
/// How long typing rests before the chosen items no longer matched are dropped (ms).
const PRUNE_MS: i32 = 700;
/// How long typing rests before the server is asked which items' text holds the words.
const TEXT_MS: i32 = 200;
/// The next page is read when the rows in view come this near the end of those read.
const NEAR_END: usize = 50;
/// The columns the index has: shown without reading anything.
const LOCAL_COLUMNS: [&str; 5] = ["type", "status", "file", "line", "obsolete"];
/// The properties offered as columns besides the model's fields.
const BUILT_IN_COLUMNS: [&str; 7] = [
    "type",
    "status",
    "file",
    "line",
    "links",
    "linked_from",
    "obsolete",
];

/// An item's hash and the values of the added columns read at it.
pub type Values = (String, HashMap<String, Value>);

/// An item as Search reads it, at its hash: one `list` gives them for all the items read.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    pub hash: String,
    pub laid: Value,
    pub text: String,
}

/// The matches of what was searched last.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Results {
    /// How it was read: words or a query; `None` before anything is searched.
    pub mode: Option<QueryMode>,
    /// What was searched.
    pub query: String,
    /// The matches read so far, in project order.
    pub ids: Vec<String>,
    /// How many match in all.
    pub total: usize,
    /// Of the items words found in fields alone: those fields.
    pub found_in: HashMap<String, Vec<String>>,
    /// Where else the words were found, when nothing here has them.
    pub elsewhere: Vec<String>,
    pub error: Option<String>,
    /// A read is on its way.
    pub loading: bool,
}

impl Results {
    /// Whether to ask again: the matches are `old`, or a read, a first one too, has no
    /// answer yet, which may have been dropped since another project was shown as it came.
    fn asked_again(&self, old: bool) -> bool {
        self.loading || (old && self.mode.is_some())
    }

    pub fn complete(&self) -> bool {
        self.ids.len() >= self.total
    }

    /// What stands in place of the matches when there are none, a title and a line; `None`
    /// while there are some or the answer is awaited. Why a query was refused comes before
    /// "No items match": it was not run.
    pub fn no_rows(&self) -> Option<(&'static str, String)> {
        if !self.ids.is_empty() {
            return None;
        }
        if let Some(e) = &self.error {
            return Some(("No matches to show", e.clone()));
        }
        match self.mode {
            None => Some((
                "Search for items",
                "Type words from titles, keys, text or fields, or a query such as type == \"…\" and press Enter. b builds a query.".into(),
            )),
            Some(_) if self.loading => None,
            Some(_) => {
                let mut hint = "Try fewer words, or another query.".to_string();
                for e in &self.elsewhere {
                    hint.push(' ');
                    hint.push_str(e);
                    hint.push('.');
                }
                Some(("No items match", hint))
            }
        }
    }

    /// How many of `ids` (`None`: of all matches) words found in fields alone.
    pub fn in_fields(&self, ids: Option<&[String]>) -> usize {
        match ids {
            None => self.found_in.len(),
            Some(ids) => (ids.iter())
                .filter(|i| self.found_in.contains_key(*i))
                .count(),
        }
    }
}

/// Search's state, kept while the app is open: going to another perspective and back
/// finds the search, the matches and the items chosen as they were.
#[derive(Clone, Copy)]
pub struct SearchState {
    /// What is typed.
    pub text: RwSignal<String>,
    /// Words or a query, as the user chose against `classify` (until the box is
    /// emptied).
    pub forced: RwSignal<Option<QueryMode>>,
    pub results: RwSignal<Results>,
    /// The items chosen, by id.
    pub selected: RwSignal<HashSet<String>>,
    /// The row the keys move from, and the one Shift extends from.
    pub cursor: RwSignal<Option<usize>>,
    pub anchor: RwSignal<Option<usize>>,
    /// The columns added after Key and Title.
    pub columns: RwSignal<Vec<String>>,
    /// What the matches are sorted by (`list`'s `sort`) and whether descending; kept in
    /// the address.
    pub sort: RwSignal<Option<(String, bool)>>,
    /// The widths of Key and the added columns, by name, where changed; kept per project.
    pub widths: RwSignal<HashMap<String, f64>>,
    /// The added column whose heading is dragged, and where it would land: before or
    /// after (true) that column.
    drag: StoredValue<Option<usize>>,
    drop: RwSignal<Option<(usize, bool)>>,
    /// The added columns' values, by id, at the item's hash.
    pub values: RwSignal<HashMap<String, Values>>,
    /// The items read: the values their layouts place and their text, by id, at the
    /// item's hash.
    pub laid: RwSignal<HashMap<String, Read>>,
    /// Every chosen item is read, not only the first [`READ_MAX`].
    pub show_all: RwSignal<bool>,
    pub builder: RwSignal<bool>,
    pub help: RwSignal<bool>,
    pub columns_menu: RwSignal<bool>,
    /// The rows in view: the first and the last but one.
    pub view: RwSignal<(usize, usize)>,
    /// The search on its way: its matches, or the next page of them.
    asks: StoredValue<Latest>,
    /// Whether the chosen items still match a query not read whole.
    keeps: StoredValue<Latest>,
    /// Every match of a query not read whole, to choose them.
    every: StoredValue<Latest>,
    /// The index revision the matches were found at.
    ran_at: StoredValue<u64>,
    /// What is being read (`v:` values, `l:` placed values, by id).
    asking: StoredValue<HashSet<String>>,
    /// Pruning the chosen items waits for typing to rest.
    pruning: StoredValue<u64>,
    /// Bumped when something changed while it was read ([`Asked::outdated`]).
    read_again: RwSignal<u64>,
    /// Chosen items a narrower search let go, with the search they were last kept by:
    /// chosen again when the box returns to it ([`returns_to`]).
    let_go: StoredValue<HashMap<String, String>>,
    /// The search the chosen items were last kept by.
    kept_at: StoredValue<String>,
    /// The form that changes the chosen items together.
    pub change: crate::change::Change,
    /// The project the choice belongs to.
    project: StoredValue<String>,
}

impl SearchState {
    pub fn new() -> SearchState {
        SearchState {
            text: RwSignal::new(String::new()),
            forced: RwSignal::new(None),
            results: RwSignal::new(Results::default()),
            selected: RwSignal::new(HashSet::new()),
            cursor: RwSignal::new(None),
            anchor: RwSignal::new(None),
            columns: RwSignal::new(Vec::new()),
            sort: RwSignal::new(None),
            widths: RwSignal::new(HashMap::new()),
            drag: StoredValue::new(None),
            drop: RwSignal::new(None),
            values: RwSignal::new(HashMap::new()),
            laid: RwSignal::new(HashMap::new()),
            pruning: StoredValue::new(0),
            read_again: RwSignal::new(0),
            let_go: StoredValue::new(HashMap::new()),
            kept_at: StoredValue::new(String::new()),
            change: crate::change::Change::new(),
            project: StoredValue::new(String::new()),
            show_all: RwSignal::new(false),
            builder: RwSignal::new(false),
            help: RwSignal::new(false),
            columns_menu: RwSignal::new(false),
            view: RwSignal::new((0, 0)),
            asks: StoredValue::new(Latest::default()),
            keeps: StoredValue::new(Latest::default()),
            every: StoredValue::new(Latest::default()),
            ran_at: StoredValue::new(0),
            asking: StoredValue::new(HashSet::new()),
        }
    }
}

/// How `text` is read, the user's choice winning over [`classify`].
pub fn mode_of(text: &str, forced: Option<QueryMode>) -> QueryMode {
    match classify(text) {
        QueryMode::Empty => QueryMode::Empty,
        m => forced.unwrap_or(m),
    }
}

/// The items of `rows` (not obsolete) whose title or key holds every word of `text`, in
/// the index's order.
pub fn word_matches(rows: &[Row], text: &str) -> Vec<String> {
    let words = search_words(text);
    rows.iter()
        .filter(|r| !r.obsolete && words_match(&words, r.key.as_deref(), &r.title()))
        .map(|r| r.id.clone())
        .collect()
}

/// A query matching only these items.
pub fn id_query(ids: &[String]) -> String {
    let list: Vec<String> = ids.iter().map(|i| format!("{i:?}")).collect();
    format!("id in [{}]", list.join(", "))
}

/// The selection after a click on row `i` of `ids`: alone; with Ctrl (or Cmd) added or
/// taken away; with Shift the rows from the anchor to it. Gives the selection and the
/// anchor.
/// The items let go to choose again for a search: those it returns to whose items it
/// matches.
pub fn restored(
    let_go: &HashMap<String, String>,
    now: &str,
    query: bool,
    matching: &HashSet<String>,
) -> Vec<String> {
    let mut v: Vec<String> = let_go
        .iter()
        .filter(|(id, then)| matching.contains(*id) && returns_to(now, then, query))
        .map(|(id, _)| id.clone())
        .collect();
    crate::sort::plain(&mut v);
    v
}

/// The items a search for the words `asked` finds, by the server's `answer` (None when
/// the request failed), while the box searches the words `now` (None when it holds a
/// query): the chosen items not among them may be let go. None, so that nothing is let
/// go and the matches stay, when the request failed or the box no longer searches
/// `asked`.
pub fn kept_by_words(
    asked: &str,
    now: Option<&str>,
    answer: Option<&[String]>,
) -> Option<HashSet<String>> {
    if now != Some(asked) {
        return None;
    }
    answer.map(|ids| ids.iter().cloned().collect())
}

/// What the box searches as words now; None when it holds a query or nothing.
fn words_now() -> Option<String> {
    let st = state();
    let text = st.text.get_untracked();
    (mode_of(&text, st.forced.get_untracked()) == QueryMode::Text).then_some(text)
}

/// Choose again the items let go that this search returns to.
fn restore(matching: &HashSet<String>, query: bool) {
    let st = state();
    let now = st.text.get_untracked();
    let back = st.let_go.with_value(|l| restored(l, &now, query, matching));
    if back.is_empty() {
        return;
    }
    st.let_go.update_value(|l| {
        for id in &back {
            l.remove(id);
        }
    });
    st.selected.update(|sel| sel.extend(back));
}

/// The chosen items' ids in the order of the matches (those not drawn yet last).
pub fn chosen_in_order() -> Vec<String> {
    let st = state();
    st.selected.with_untracked(|sel| {
        st.results.with_untracked(|r| {
            let mut out: Vec<String> = (r.ids.iter())
                .filter(|i| sel.contains(*i))
                .cloned()
                .collect();
            let drawn: HashSet<&String> = r.ids.iter().collect();
            let mut rest: Vec<String> = (sel.iter())
                .filter(|i| !drawn.contains(i))
                .cloned()
                .collect();
            crate::sort::plain(&mut rest);
            out.extend(rest);
            out
        })
    })
}

/// [`chosen_in_order`] for all of them: where a query's matches are not read whole, the
/// server gives the order of those not listed yet.
pub fn chosen_whole(then: impl FnOnce(Vec<String>) + 'static) {
    let st = state();
    let (query, whole) = st
        .results
        .with_untracked(|r| (r.query.clone(), r.complete()));
    if whole {
        return then(chosen_in_order());
    }
    let project = store().project();
    let a = json!({"query": &query, "select": ["id"], "sort": sort_json()});
    spawn_local(async move {
        let r = api::read(&project, "list", a).await;
        if store().project() != project {
            return;
        }
        let ids = r.map(|v| ids_of(&v)).unwrap_or_default();
        let mut out = chosen_in_order();
        // The order of the matches shown; without it, as they are.
        if st.results.with_untracked(|r| r.query == query) {
            let at: HashMap<&String, usize> = ids.iter().enumerate().map(|(k, i)| (i, k)).collect();
            crate::sort::by_key(&mut out, |i| at.get(i).copied().unwrap_or(usize::MAX));
        }
        then(out);
    });
}

/// No item chosen, and none let go to come back.
pub fn clear_choice() {
    let st = state();
    st.every.with_value(Latest::forget);
    st.selected.set(HashSet::new());
    st.let_go.update_value(HashMap::clear);
}

pub fn click(
    selected: &HashSet<String>,
    ids: &[String],
    i: usize,
    anchor: Option<usize>,
    toggle: bool,
    range: bool,
) -> (HashSet<String>, Option<usize>) {
    let Some(id) = ids.get(i) else {
        return (selected.clone(), anchor);
    };
    if range && let Some(a) = anchor.filter(|&a| a < ids.len()) {
        let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
        let mut sel: HashSet<String> = if toggle {
            selected.clone()
        } else {
            HashSet::new()
        };
        sel.extend(ids[lo..=hi].iter().cloned());
        return (sel, Some(a));
    }
    if toggle {
        let mut sel = selected.clone();
        if !sel.remove(id) {
            sel.insert(id.clone());
        }
        return (sel, Some(i));
    }
    (HashSet::from([id.clone()]), Some(i))
}

/// The chosen items in the order of the matches; chosen items not among the matches read
/// so far come after, in the index's order.
pub fn reading_order(
    ids: &[String],
    selected: &HashSet<String>,
    index_order: &HashMap<String, usize>,
) -> Vec<String> {
    let mut out: Vec<String> = ids
        .iter()
        .filter(|i| selected.contains(*i))
        .cloned()
        .collect();
    let shown: HashSet<&String> = out.iter().collect();
    let mut rest: Vec<&String> = selected.iter().filter(|i| !shown.contains(i)).collect();
    crate::sort::by_key(&mut rest, |i| {
        index_order.get(*i).copied().unwrap_or(usize::MAX)
    });
    let rest: Vec<String> = rest.into_iter().cloned().collect();
    out.extend(rest);
    out
}

/// The rows to draw of `n`, for a list scrolled to `top` showing `height` pixels.
pub fn visible(top: f64, height: f64, n: usize) -> (usize, usize) {
    let first = (top / ROW_H).floor().max(0.0) as usize;
    let last = ((top + height) / ROW_H).ceil().max(0.0) as usize + 1;
    (
        first.saturating_sub(OVERSCAN).min(n),
        (last + OVERSCAN).min(n),
    )
}

/// The value a column shows for an item: from the index, else as read.
fn column_value(row: &Row, col: &str, read: Option<&HashMap<String, Value>>) -> Option<Value> {
    match col {
        "type" => Some(Value::from(row.ty.clone())),
        "status" => row.listed_status().map(Value::from),
        "file" => Some(Value::from(row.file.clone())),
        "line" => Some(Value::from(row.line)),
        "obsolete" => Some(Value::from(row.obsolete)),
        c => read.and_then(|m| m.get(c)).cloned(),
    }
}

fn state() -> SearchState {
    store().search
}

/// The query now, for the address.
pub fn current_query() -> Option<String> {
    let t = state().text.get_untracked();
    (!t.trim().is_empty()).then_some(t)
}

/// The sort now, for the address (`-NAME` descending).
pub fn current_sort() -> Option<String> {
    state()
        .sort
        .with_untracked(|o| o.as_ref().map(columns::sort_arg))
}

/// The `sort` argument of `list` for the sort now.
fn sort_json() -> Value {
    json!(current_sort().into_iter().collect::<Vec<_>>())
}

/// Sort the matches by heading `name` as a click does ([`columns::next_sort`]), and
/// search again.
fn sort_by(name: &str) {
    let st = state();
    st.sort
        .update(|o| *o = columns::next_sort(o.as_ref(), name));
    run();
}

/// The matches in the list's order again.
fn unsort() {
    state().sort.set(None);
    run();
}

const RECENT_KEY: &str = "tyr-search-recent";
const COLUMNS_KEY: &str = "tyr-search-cols";
const WIDTHS_KEY: &str = "tyr-search-widths";

fn recent() -> Vec<String> {
    saved(RECENT_KEY)
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

fn remember_search(q: &str) {
    let mut r = recent();
    r.retain(|x| x != q);
    r.insert(0, q.to_string());
    r.truncate(10);
    save(RECENT_KEY, &serde_json::to_string(&r).unwrap_or_default());
}

fn columns_key() -> String {
    format!("{COLUMNS_KEY}:{}", store().project())
}

fn widths_key() -> String {
    format!("{WIDTHS_KEY}:{}", store().project())
}

/// Set the added columns and keep them.
fn set_columns(cols: Vec<String>) {
    columns::keep_columns(&columns_key(), &cols);
    state().columns.set(cols);
}

/// Search what is typed: words at once, here; a query by the server (`full` also when it
/// is the same query again).
pub fn run() {
    let s = store();
    let st = state();
    let text = st.text.get_untracked();
    let mode = mode_of(&text, st.forced.get_untracked());
    st.ran_at.set_value(s.index.with_untracked(|i| i.revision));
    // Another project: nothing chosen there yet.
    if st.project.with_value(|p| *p != s.project()) {
        st.project.set_value(s.project());
        clear_choice();
    }
    // What was asked for the search before counts no more, nor what its answer has let go
    // of a moment later.
    for asked in [st.asks, st.keeps, st.every] {
        asked.with_value(Latest::forget);
    }
    st.pruning.update_value(|t| *t += 1);
    // The address keeps what was searched, so that reloading or going back finds it.
    if s.route.with_untracked(|r| r.persp == Persp::Search) {
        let mut r = s.route.get_untracked();
        r.q = (!text.trim().is_empty()).then(|| text.clone());
        r.sort = current_sort();
        s.go_replace(r);
    }
    match mode {
        QueryMode::Empty => {
            st.results.set(Results::default());
            later(PRUNE_MS, st.pruning, || {
                if state().text.with_untracked(|t| t.trim().is_empty()) {
                    prune(&HashSet::new());
                }
            });
        }
        QueryMode::Text => {
            let t0 = api::perf::now();
            let mut ids = s.index.with_untracked(|i| word_matches(&i.rows, &text));
            // In the sort's order at once when the index holds its values.
            if let Some(by) = st.sort.get_untracked() {
                let statuses = s
                    .model
                    .with_untracked(|m| columns::enum_values(m, "status"));
                s.index.with_untracked(|i| {
                    let row = |id: &str| i.by_id.get(id).map(|&k| &i.rows[k]);
                    columns::presort(&mut ids, row, &by, &statuses)
                });
            }
            api::perf::since("search words matched", t0);
            let set: HashSet<String> = ids.iter().cloned().collect();
            restore(&set, false);
            st.results.set(Results {
                mode: Some(QueryMode::Text),
                query: text.clone(),
                total: ids.len(),
                ids,
                // Until the server says which items' text or fields hold the words.
                loading: true,
                ..Results::default()
            });
            st.cursor.set(untrack(focused_row));
            api::perf::painted("search words drawn", t0);
            // The items whose text or fields hold the words too, after those, asked of the
            // server once typing rests (the index holds neither). The chosen items no longer found
            // are let go only after its answer, by all the words find; not when the
            // request fails or the box has changed meanwhile.
            let a = json!({"search": &text, "select": ["id", "tyr-found-in"], "sort": sort_json()});
            let then = move |answer: Result<Value, api::ApiError>| {
                st.results.update(|r| r.loading = false);
                let (found_in, elsewhere) = match &answer {
                    Ok(v) => (found_in(v), elsewhere(v)),
                    Err(_) => Default::default(),
                };
                let (answer, failed) = match answer {
                    Ok(v) => (Some(ids_of(&v)), None),
                    Err(e) => (None, Some(e.message)),
                };
                let Some(all) = kept_by_words(&text, words_now().as_deref(), answer.as_deref())
                else {
                    // The matches are those of titles and keys only: said so.
                    if let Some(e) = failed
                        && words_now().as_deref() == Some(text.as_str())
                    {
                        st.results.update(|r| {
                            r.error = Some(format!(
                                "Titles and keys only: text and fields could not be searched ({e})"
                            ))
                        });
                    }
                    return;
                };
                restore(&all, false);
                let ids = answer.unwrap_or_default();
                st.results.update(|r| {
                    r.total = ids.len();
                    r.ids = ids.clone();
                    r.found_in = found_in;
                    r.elsewhere = elsewhere;
                });
                st.cursor.set(untrack(focused_row));
                // Kept chosen while typing: dropped only when the words rest.
                let project = store().project();
                later(PRUNE_MS - TEXT_MS, st.pruning, move || {
                    if store().project() != project {
                        return;
                    }
                    if let Some(found) = kept_by_words(&text, words_now().as_deref(), Some(&ids)) {
                        prune(&found);
                    }
                });
            };
            (st.asks).with_value(|asks| asks.read(TEXT_MS, "list", Some(a), then));
        }
        QueryMode::Cel => {
            // Checked here first: a query that does not parse is not sent.
            if let Err(e) = tyr_core::query::check_syntax(&text) {
                st.results.update(|r| {
                    r.error = Some(e.to_string());
                    r.loading = false;
                });
                return;
            }
            remember_search(&text);
            let loaded = st.results.with_untracked(|r| {
                (r.mode == Some(QueryMode::Cel) && r.query == text).then_some(r.ids.len())
            });
            st.results.update(|r| {
                r.loading = true;
                r.error = None;
            });
            let t0 = api::perf::now();
            // The same query again (after a change): as many rows as were read.
            let limit = loaded.unwrap_or(0).max(PAGE);
            let a = json!({"query": &text, "select": ["id"], "limit": limit, "sort": sort_json()});
            let then = move |answer: Result<Value, api::ApiError>| {
                api::perf::since("search query answered", t0);
                match answer {
                    Ok(v) => {
                        let ids = ids_of(&v);
                        let total = v["count"].as_u64().map_or(ids.len(), |n| n as usize);
                        let complete = ids.len() >= total;
                        st.results.set(Results {
                            mode: Some(QueryMode::Cel),
                            query: text.clone(),
                            ids: ids.clone(),
                            total,
                            ..Results::default()
                        });
                        api::perf::painted("search query drawn", t0);
                        if complete {
                            let set: HashSet<String> = ids.into_iter().collect();
                            restore(&set, true);
                            prune(&set);
                        } else {
                            // The rows are others now, whatever stays chosen.
                            st.cursor.set(untrack(focused_row));
                            keep_by_query(&text);
                        }
                    }
                    Err(e) => st.results.update(|r| {
                        r.error = Some(e.message);
                        r.loading = false;
                    }),
                }
            };
            st.asks
                .with_value(|asks| asks.read(0, "list", Some(a), then));
        }
    }
}

fn ids_of(v: &Value) -> Vec<String> {
    (v["rows"].as_array().into_iter().flatten())
        .filter_map(|r| r[0].as_str().map(str::to_string))
        .collect()
}

/// The fields that alone hold a word, of each item so found.
fn found_in(v: &Value) -> HashMap<String, Vec<String>> {
    let names = |v: &Value| -> Vec<String> {
        (v.as_array().into_iter().flatten())
            .filter_map(|f| f.as_str().map(str::to_string))
            .collect()
    };
    (v["rows"].as_array().into_iter().flatten())
        .filter_map(|r| Some((r[0].as_str()?.to_string(), names(&r[1]))))
        .filter(|(_, fields)| !fields.is_empty())
        .collect()
}

/// What an answer says of the projects that have the words, when nothing here does.
fn elsewhere(v: &Value) -> Vec<String> {
    (v["elsewhere"].as_array().into_iter().flatten())
        .map(|e| {
            let count = e["count"].as_u64().unwrap_or(0) as usize;
            let project = e["project"].as_str().unwrap_or_default();
            tyr_core::api::list::elsewhere_said(project, count, e["more"] == true)
        })
        .collect()
}

/// After a query not read whole: the items let go that it returns to and still finds are
/// chosen again, and the chosen ones it does not find are let go, asked of the server.
fn keep_by_query(query: &str) {
    let st = state();
    let mut asked: Vec<String> = st.let_go.with_value(|l| {
        (l.iter().filter(|(_, then)| returns_to(query, then, true)))
            .map(|(id, _)| id.clone())
            .collect()
    });
    let chosen = st.selected.get_untracked();
    asked.extend(chosen.iter().cloned());
    if asked.is_empty() {
        return;
    }
    let q = format!("({query}) && {}", id_query(&asked));
    let a = json!({"query": q, "select": ["id"]});
    st.keeps.with_value(|keeps| {
        keeps.read(0, "list", Some(a), move |answer| {
            let v = match answer {
                Ok(v) => v,
                Err(e) => {
                    return st.results.update(|r| {
                        r.error = Some(format!(
                            "Every chosen item is still chosen: which of them match could not be read ({})",
                            e.message
                        ))
                    });
                }
            };
            let found: HashSet<String> = ids_of(&v).into_iter().collect();
            restore(&found, true);
            let now = st.selected.get_untracked();
            prune(&still_chosen(&now, &chosen, found));
        })
    });
}

/// What stays chosen of `now`, where the items `asked` about were chosen when a query was
/// asked which of them it finds (`found`): a row chosen since is one of its matches.
fn still_chosen(
    now: &HashSet<String>,
    asked: &HashSet<String>,
    found: HashSet<String>,
) -> HashSet<String> {
    let since = now.difference(asked).cloned();
    since.chain(found).collect()
}

/// The chosen items that match are kept chosen, the others are not; the focus moves to
/// the first item still chosen when its own is no longer.
fn prune(matching: &HashSet<String>) {
    let s = store();
    let st = state();
    let before: HashSet<String> = st.selected.get_untracked();
    let after: HashSet<String> = before.intersection(matching).cloned().collect();
    if after.len() != before.len() {
        // Remembered with the search they were kept by, to come back with it.
        let then = st.kept_at.get_value();
        st.let_go.update_value(|l| {
            for id in before.difference(&after) {
                l.insert(id.clone(), then.clone());
            }
        });
        st.selected.set(after.clone());
    }
    st.kept_at.set_value(st.text.get_untracked());
    let focus = untrack(focused_id);
    let ids = st.results.with_untracked(|r| r.ids.clone());
    if let Some(f) = focus
        && before.contains(&f)
        && !after.contains(&f)
        && let Some(first) = s
            .index
            .with_untracked(|i| reading_order(&ids, &after, &i.by_id))
            .first()
        && s.route.with_untracked(|r| r.persp == Persp::Search)
    {
        s.follow_row(first);
    }
    st.cursor.set(untrack(focused_row));
}

/// The id of the focused item, tracked: the address names it by key, id or prefix, which only
/// the items tell once they are read.
fn focused_id() -> Option<String> {
    let s = store();
    let name = s.route.with(|r| r.item.clone())?;
    s.index.with(|i| i.find(&name).map(|r| r.id.clone()))
}

/// The focused item's row among the matches read.
fn focused_row() -> Option<usize> {
    let id = focused_id()?;
    (state().results).with(|r| r.ids.iter().position(|i| *i == id))
}

/// The row the keys move from: the focused item's when another item came into focus, also
/// from outside the list, or when they have none; else where they are. The focused item's
/// row is there only once both the matches and the items are read.
fn cursor_from(now: Option<usize>, focused: Option<usize>, another: bool) -> Option<usize> {
    match another {
        true => focused.or(now),
        false => now.or(focused),
    }
}

/// Read the next page of a query's matches.
fn more() {
    let st = state();
    let (query, offset, go) = st.results.with_untracked(|r| {
        (
            r.query.clone(),
            r.ids.len(),
            r.mode == Some(QueryMode::Cel) && !r.loading && !r.complete(),
        )
    });
    if !go {
        return;
    }
    st.results.update(|r| r.loading = true);
    let a = json!({"query": query, "select": ["id"], "offset": offset, "limit": PAGE, "sort": sort_json()});
    st.asks.with_value(|asks| {
        asks.read(0, "list", Some(a), move |answer| {
            st.results.update(|r| {
                r.loading = false;
                match answer {
                    Ok(v) => {
                        let have: HashSet<String> = r.ids.iter().cloned().collect();
                        r.ids
                            .extend(ids_of(&v).into_iter().filter(|i| !have.contains(i)));
                        if let Some(n) = v["count"].as_u64() {
                            r.total = n as usize;
                        }
                    }
                    Err(e) => r.error = Some(e.message),
                }
            });
        })
    });
}

/// Choose every match: a query not read whole asks the server for all of its ids.
fn select_all() {
    let st = state();
    let (ids, query, complete) = st
        .results
        .with_untracked(|r| (r.ids.clone(), r.query.clone(), r.complete()));
    if complete {
        st.selected.set(ids.into_iter().collect());
        return;
    }
    let a = json!({"query": query, "select": ["id"]});
    st.every.with_value(|every| {
        every.read(0, "list", Some(a), move |answer| {
            if let Ok(v) = answer {
                st.selected.set(ids_of(&v).into_iter().collect());
            }
        })
    });
}

/// Choose row `i` as a click with these keys does, focusing its item when it is chosen.
fn choose(i: usize, toggle: bool, range: bool) {
    let s = store();
    let st = state();
    let ids = st.results.with_untracked(|r| r.ids.clone());
    let Some(id) = ids.get(i).cloned() else {
        return;
    };
    let (sel, anchor) = st
        .selected
        .with_untracked(|sel| click(sel, &ids, i, st.anchor.get_untracked(), toggle, range));
    let chosen = sel.contains(&id);
    // Chosen after every match was asked for: this is what is meant now.
    st.every.with_value(Latest::forget);
    // One row alone (a click, ↑ ↓) is a new choice: what was let go stays let go.
    if !toggle && !range {
        st.let_go.update_value(HashMap::clear);
    }
    st.kept_at
        .set_value(st.results.with_untracked(|r| r.query.clone()));
    st.selected.set(sel);
    st.anchor.set(anchor);
    st.cursor.set(Some(i));
    if chosen {
        s.focus_row(&id);
    }
}

/// Search's keys, when nothing is typed into: ↑ ↓ (j k) the next row alone, Shift
/// extends, Space adds or takes away, Ctrl+A all, f the search box, b the builder.
/// Whether the key was Search's.
pub fn key(e: &web_sys::KeyboardEvent) -> bool {
    let st = state();
    let k = e.key();
    if (e.ctrl_key() || e.meta_key()) && k.eq_ignore_ascii_case("a") {
        // Elsewhere (the reading view, the item pane) the browser selects text.
        if !on_grid() || st.results.with_untracked(|r| r.mode.is_none()) {
            return false;
        }
        e.prevent_default();
        select_all();
        return true;
    }
    if e.ctrl_key() || e.meta_key() || e.alt_key() {
        return false;
    }
    let n = st.results.with_untracked(|r| r.ids.len());
    match k.as_str() {
        "j" | "k" | "ArrowDown" | "ArrowUp" => {
            if n == 0 {
                return false;
            }
            e.prevent_default();
            let down = k == "j" || k == "ArrowDown";
            let next = match st.cursor.get_untracked() {
                Some(c) if down => (c + 1).min(n - 1),
                Some(c) => c.saturating_sub(1),
                None => 0,
            };
            choose(next, false, e.shift_key());
            reveal(next);
            if next + NEAR_END >= n {
                more();
            }
            true
        }
        "*" => {
            if !on_grid() || st.results.with_untracked(|r| r.mode.is_none()) {
                return false;
            }
            e.prevent_default();
            if st
                .results
                .with_untracked(|r| r.complete() && !r.ids.is_empty())
                && st.selected.with_untracked(|sel| sel.len())
                    >= st.results.with_untracked(|r| r.total)
            {
                clear_choice();
            } else {
                select_all();
            }
            true
        }
        "Escape" => {
            // In the matches, Esc lets every chosen item go.
            if !on_grid() || st.selected.with_untracked(HashSet::is_empty) {
                return false;
            }
            e.prevent_default();
            clear_choice();
            true
        }
        " " | "m" => {
            // Space on a button presses it.
            if !on_grid() {
                return false;
            }
            let Some(c) = st.cursor.get_untracked() else {
                return false;
            };
            e.prevent_default();
            choose(c, true, false);
            true
        }
        "f" => {
            e.prevent_default();
            focus_box();
            true
        }
        "b" => {
            // Its first field has the keyboard at once: the letter is not for it.
            e.prevent_default();
            st.help.set(false);
            st.builder.update(|b| *b = !*b);
            true
        }
        _ => false,
    }
}

/// Whether the keys go to the rows: nothing has the focus, or the rows have it, or an item
/// read below them has it itself, as after an edit there.
fn on_grid() -> bool {
    let item = || crate::keyboard::at().is_some_and(|e| e.matches(".doc-item") == Ok(true));
    crate::keyboard::nowhere() || crate::keyboard::is_in("#search-results") || item()
}

fn focus_box() {
    crate::keyboard::now(&["#search-input"]);
}

/// Scroll the list so that row `i` is in view.
fn reveal(i: usize) {
    let Some(el) = web_sys::window()
        .and_then(|w| w.document())
        .and_then(|d| d.get_element_by_id("search-results"))
    else {
        return;
    };
    // Below the list's header row.
    let head = ROW_H;
    let top = f64::from(el.scroll_top());
    let h = f64::from(el.client_height()) - head;
    let y = i as f64 * ROW_H;
    if y < top {
        el.set_scroll_top(y as i32);
    } else if y + ROW_H > top + h {
        el.set_scroll_top((y + ROW_H - h) as i32);
    }
}

/// Run `f` after `ms` milliseconds unless `token` changed meanwhile.
fn later(ms: i32, token: StoredValue<u64>, f: impl FnOnce() + 'static) {
    token.update_value(|t| *t += 1);
    let mine = token.get_value();
    let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
        if token.try_get_value() == Some(mine) {
            f();
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), ms);
    }
}

/// The perspective.
pub fn search() -> AnyView {
    let s = store();
    let st = state();
    // The columns kept for this project, and their widths (of the model's names).
    st.columns.set(
        saved(&columns_key())
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default(),
    );
    st.widths
        .set(columns::parse_widths(saved(&widths_key()).as_deref(), None));
    // Once the model is there, only its names keep a width.
    crate::effects::effect(move || {
        if s.model
            .with(|m| m["items"].as_array().is_none_or(|a| a.is_empty()))
        {
            return;
        }
        let mut known = untrack(columns_offered);
        known.push("key".into());
        if st
            .widths
            .with_untracked(|w| w.keys().any(|k| !known.contains(k)))
        {
            st.widths.update(|w| w.retain(|k, _| known.contains(k)));
            st.widths
                .with_untracked(|w| columns::keep_widths(&widths_key(), w));
        }
    });
    // What the address searches for and sorts by, when it differs (a reload, going back).
    let from_address = s.route.with_untracked(|r| r.q.clone()).unwrap_or_default();
    let sort_address = s
        .route
        .with_untracked(|r| r.sort.as_deref().and_then(columns::parse_sort));
    let sort_differs = sort_address != st.sort.get_untracked();
    if sort_differs {
        st.sort.set(sort_address);
    }
    if from_address != st.text.get_untracked() {
        st.text.set(from_address);
        st.forced.set(None);
        run();
    } else {
        let old = sort_differs || st.ran_at.get_value() != s.index.with_untracked(|i| i.revision);
        if st.results.with_untracked(|r| r.asked_again(old)) {
            run();
        }
    }
    // A change of the project finds the matches again.
    Effect::new(move |prev: Option<u64>| {
        let rev = s.index.with(|i| i.revision);
        if prev.is_some_and(|p| p != rev)
            && st.results.with_untracked(|r| r.asked_again(true))
            && st.ran_at.get_value() != rev
        {
            run();
        }
        rev
    });
    // The address searching for something else (back and forward).
    // Only a change of the address's query counts: choosing a row rewrites the address
    // with the query last run, which must not undo what is being typed.
    let address_q = crate::effects::memo(move || s.route.with(|r| (r.q.clone(), r.sort.clone())));
    Effect::new(move |prev: Option<(Option<String>, Option<String>)>| {
        let (q, sort) = address_q.get();
        let wanted = q.clone().unwrap_or_default();
        let sort_wanted = sort.as_deref().and_then(columns::parse_sort);
        let here = s.route.with_untracked(|r| r.persp == Persp::Search);
        let new_text = wanted != st.text.get_untracked();
        let new_sort = sort_wanted != st.sort.get_untracked();
        if prev.is_some_and(|p| p != (q.clone(), sort.clone())) && here && (new_text || new_sort) {
            if new_text {
                st.text.set(wanted);
                st.forced.set(None);
            }
            st.sort.set(sort_wanted);
            run();
        }
        (q, sort)
    });
    // The reading view follows the focused item.
    let focused = crate::effects::memo(move || s.route.with(|r| r.item.clone()));
    crate::effects::effect(move || {
        let Some(item) = focused.get() else {
            return;
        };
        let id = s
            .index
            .with_untracked(|i| i.find(&item).map(|r| r.id.clone()));
        if let Some(id) = id
            && st.selected.with_untracked(|sel| sel.contains(&id))
        {
            let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
                if let Some(el) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id(&format!("read-{id}")))
                {
                    let o = web_sys::ScrollIntoViewOptions::new();
                    o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    el.scroll_into_view_with_scroll_into_view_options(&o);
                }
            });
            if let Some(w) = web_sys::window() {
                let _ = w.request_animation_frame(cb.unchecked_ref());
            }
        }
    });
    // The keys go on from the focused item, whichever comes last: the matches or the items.
    let last = StoredValue::new(None::<String>);
    crate::effects::effect(move || {
        let (id, focused) = (focused_id(), focused_row());
        let another = last.with_value(|l| *l != id);
        last.set_value(id);
        let now = st.cursor.get_untracked();
        let to = cursor_from(now, focused, another);
        if to != now {
            st.cursor.set(to);
        }
    });
    fill_values();
    fill_laid();
    fill_images();
    let asked = s.route.with_untracked(|r| r.q.clone());
    if starts_in_box(&st.text.get_untracked(), asked.as_deref()) {
        crate::keyboard::to(&["#search-input"]);
    }
    // The builder and the help close by a key, a button or the query applied: the keyboard to
    // the button that opens them.
    for (open, key) in [(st.builder, "builder"), (st.help, "search-help")] {
        Effect::new(move |was: Option<bool>| {
            let open = open.get();
            if was == Some(true) && !open {
                crate::keyboard::after(&[&crate::keyboard::opener(key)]);
            }
            open
        });
    }
    view! {
        <div class="search-view">
            <div class="search-top">
                {search_bar()}
                {part(move || st.builder.get().then(builder))}
                {part(move || st.help.get().then(help_panel))}
            </div>
            {crate::change::view()}
            <div class="search-split">
                {grid()}
                <crate::panes::ShareSplitter which=crate::panes::Share::Search/>
                {reading()}
            </div>
        </div>
    }
    .into_any()
}

/// The search box, how it is read, the count, the builder, the help.
fn search_bar() -> AnyView {
    let st = state();
    let typed = StoredValue::new(0u64);
    let mode = crate::effects::memo(move || st.text.with(|t| mode_of(t, st.forced.get())));
    // A query that does not parse, said while typing (by the parser alone: the
    // interpreter stays out of the app).
    let syntax = crate::effects::memo(move || {
        if mode.get() != QueryMode::Cel {
            return None;
        }
        st.text.with(|t| {
            tyr_core::query::check_syntax(t)
                .err()
                .map(|e| e.to_string())
        })
    });
    // The query typed is not the one shown.
    let pending = crate::effects::memo(move || {
        mode.get() == QueryMode::Cel
            && st
                .results
                .with(|r| r.query != st.text.get() || r.mode != Some(QueryMode::Cel))
    });
    let type_in = move |v: String| {
        if v.trim().is_empty() {
            st.forced.set(None);
        }
        st.text.set(v);
        // Words are matched as typed; a query waits for Enter.
        if mode.get_untracked() != QueryMode::Cel {
            later(80, typed, run);
        }
    };
    let on_input = move |ev: web_sys::Event| type_in(event_target_value(&ev));
    let on_key = move |ev: web_sys::KeyboardEvent| match ev.key().as_str() {
        "Enter" => {
            ev.prevent_default();
            run();
            let t = st.text.get_untracked();
            if mode.get_untracked() == QueryMode::Text && !t.trim().is_empty() {
                remember_search(&t);
            }
        }
        "ArrowDown" => {
            ev.prevent_default();
            if st.results.with_untracked(|r| !r.ids.is_empty()) {
                let c = st.cursor.get_untracked().unwrap_or(0);
                choose(c, false, false);
                crate::keyboard::now(&["#search-results"]);
            }
        }
        // Its words go first, as a change of them; then the box is left.
        "Escape" if st.text.with_untracked(|t| !t.is_empty()) => {
            ev.prevent_default();
            type_in(String::new());
        }
        "Escape" => {
            crate::keyboard::now(&["#search-results", "#main"]);
        }
        _ => {}
    };
    let flip = move |_| {
        let m = mode.get_untracked();
        st.forced.set(Some(if m == QueryMode::Cel {
            QueryMode::Text
        } else {
            QueryMode::Cel
        }));
        if mode.get_untracked() == QueryMode::Text {
            run();
        }
    };
    view! {
        <div class="search-bar">
            <div class="search-box">
                {icon(Icon::Search)}
                <input id="search-input" type="search" autocomplete="off" spellcheck="false"
                    list="search-recent"
                    placeholder="Words from titles, keys, text or fields, or a query: type == \"…\" (Enter runs it)"
                    aria-label="Search: words or a query"
                    aria-describedby="search-said"
                    prop:value=move || st.text.get()
                    on:input=on_input on:keydown=on_key/>
                <datalist id="search-recent">
                    {part(move || { let _ = st.results.with(|r| r.query.clone()); recent() }.into_iter().map(|q| view! { <option value=q></option> }).collect_view())}
                </datalist>
                <button class="mode-chip" class:cel=move || mode.get() == QueryMode::Cel on:click=flip
                    disabled=move || mode.get() == QueryMode::Empty
                    title="Read as words or as a query: click to switch">
                    {part(move || match mode.get() {
                        QueryMode::Cel => "CEL",
                        _ => "Words",
                    })}
                </button>
            </div>
            {part(move || (mode.get() == QueryMode::Cel).then(|| view! {
                <button class="primary sm" on:click=move |_| run() disabled=move || syntax.with(Option::is_some)
                    title="Run the query (Enter)">{icon(Icon::Run)}"Run"</button>
            }))}
            <button class="sm" data-opens="builder" on:click=move |_| { st.help.set(false); st.builder.update(|b| *b = !*b); }
                aria-expanded=move || st.builder.get().to_string()
                title="Build a query from conditions (b)">{icon(Icon::Build)}"Build"</button>
            <button class="icon sm" data-opens="search-help" on:click=move |_| { st.builder.set(false); st.help.update(|h| *h = !*h); }
                aria-expanded=move || st.help.get().to_string()
                aria-label="Help on searching" title="Help on words and queries">{icon(Icon::Help)}</button>
            <span class="search-said" id="search-said" role="status">
                {part(move || {
                    if let Some(e) = syntax.get() {
                        return view! { <span class="error-text">{crate::shell::said(&e)}</span> }.into_any();
                    }
                    let r = st.results.get();
                    if let Some(e) = r.error {
                        return view! { <span class="error-text">{crate::shell::said(&e)}</span> }.into_any();
                    }
                    if pending.get() {
                        return view! { <span class="muted">"Press Enter to run the query"</span> }.into_any();
                    }
                    match r.mode {
                        None => view! { <span class="muted">""</span> }.into_any(),
                        Some(_) => {
                            let n = r.total;
                            let chosen = st.selected.with(HashSet::len);
                            let what = if n == 1 { "1 item".to_string() } else { format!("{n} items") };
                            let what = what + &tyr_core::query::in_fields_only(r.in_fields(None));
                            let clear = (chosen > 0).then(|| view! {
                                <button class="sm ghost clear-choice" on:click=|_| clear_choice()
                                    title="Clear the selection (Esc in the matches)">{icon(Icon::ListX)}"Clear selection"</button>
                                <button class="sm ghost pin-chosen" on:click=|_| crate::pins::pin_all(store().project(), chosen_in_order())
                                    title="Pin the chosen items, in the order of the matches">{icon(Icon::Pin)}"Pin chosen"</button>
                                {(chosen > 1 && crate::edit::writable()).then(|| view! {
                                    <button class="sm ghost change-chosen" on:click=|_| crate::change::open_chosen()
                                        title="Set a field of all the chosen items, those not in view too">{icon(Icon::Pencil)}{format!("Change {chosen} items…")}</button>
                                })}
                            });
                            let chosen = (chosen > 0).then(|| format!(" · {chosen} chosen"));
                            // The sort, also of a column not shown, with the way back.
                            let sorted = st.sort.get().map(|(n, d)| {
                                let arrow = if d { "↓" } else { "↑" };
                                let how = if d { "descending" } else { "ascending" };
                                let name = match n.as_str() {
                                    "key" => "Key".to_string(),
                                    "title" => "Title".to_string(),
                                    n => crate::words::column_text(n),
                                };
                                view! {
                                    <span class="sorted-by" title=format!("Sorted by {name}, {how}")>
                                        " · sorted by "{name.clone()}" "<span aria-hidden="true">{arrow}</span>
                                        <span class="vh">{how}</span>
                                    </span>
                                    <button class="icon xs ghost" aria-label="Back to the list's order"
                                        title="Back to the list's order" on:click=|_| unsort()>{icon(Icon::X)}</button>
                                }
                            });
                            view! { <span class="muted">{what}{chosen}{sorted}{r.loading.then(|| view! { <span class="loading">"\u{a0}·"{crate::icons::spinner()}"reading…"</span> })}</span>{clear} }.into_any()
                        }
                    }
                })}
            </span>
        </div>
    }
    .into_any()
}

/// The matches: a header with the columns, and the rows in view.
fn grid() -> AnyView {
    let s = store();
    let st = state();
    columns::listen_to_headings();
    let top = RwSignal::new(0.0f64);
    let height = RwSignal::new(400.0f64);
    let scroller: NodeRef<leptos::html::Div> = NodeRef::new();
    let measure = move || {
        if let Some(el) = scroller.get_untracked() {
            top.set(f64::from(el.scroll_top()));
            height.set(f64::from(el.client_height()));
        }
    };
    // Measured again when the window, the share or the matches change.
    crate::effects::effect(move || {
        let _ = (
            s.panes.win.get(),
            s.panes.search_share.get(),
            st.results.with(|r| r.ids.len()),
        );
        let cb = wasm_bindgen::closure::Closure::once_into_js(measure);
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(cb.unchecked_ref());
        }
    });
    // The columns menu is fixed to the window beside its button: the matches scroll, and
    // would cut it.
    let add_button = NodeRef::<leptos::html::Button>::new();
    let menu = NodeRef::<leptos::html::Div>::new();
    let menu_at = RwSignal::new(String::new());
    let place = MenuPlace {
        open: st.columns_menu,
        columns: st.columns,
        button: add_button,
        menu,
        scroller,
        at: menu_at,
        turn: StoredValue::new(0),
    };
    crate::effects::effect(move || {
        if st.columns_menu.get() {
            menu_at.set("visibility: hidden".into());
            place.turn.update_value(|t| *t += 1);
            let from = scroller.get_untracked().map_or(0, |g| g.scroll_left());
            let n = st.columns.with_untracked(Vec::len);
            place_columns_menu(place, place.turn.get_value(), (from, n));
        }
    });
    // The palette, the help or the feed opening over the view closes it.
    crate::effects::effect(move || {
        if s.palette.get() || s.help.get() || s.feed.get() {
            st.columns_menu.set(false);
        }
    });
    // A press outside the menu and its button closes it.
    let h = window_event_listener(leptos::ev::pointerdown, move |ev| {
        let inside = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|e| e.closest(".sgrid-menu, .sgrid-add").ok().flatten())
            .is_some();
        if !inside && st.columns_menu.get_untracked() {
            st.columns_menu.set(false);
        }
    });
    on_cleanup(move || {
        h.remove();
        st.columns_menu.try_set(false);
    });
    let range = crate::effects::memo(move || {
        let n = st.results.with(|r| r.ids.len());
        visible(top.get(), height.get() - ROW_H, n)
    });
    crate::effects::effect(move || {
        let (a, b) = range.get();
        st.view.set((a, b));
        let n = st.results.with_untracked(|r| r.ids.len());
        if n > 0 && b + NEAR_END >= n {
            more();
        }
    });
    let template = move || {
        st.columns.with(|c| {
            st.widths.with(|w| {
                format!(
                    "--cols: {}; --grid-min: {}px",
                    columns::grid_template(c, w),
                    columns::grid_min(c, w)
                )
            })
        })
    };
    let all_state = move || {
        let (n, total) = st.results.with(|r| (r.ids.len(), r.total));
        let chosen = st.selected.with(HashSet::len);
        let _ = n;
        (chosen > 0 && chosen >= total, chosen > 0 && chosen < total)
    };
    let focus = crate::effects::memo(focused_id);
    // Redrawn only when the rows' shape changes, not each time a page arrives.
    let shape = crate::effects::memo(move || {
        st.results
            .with(|r| (r.no_rows(), r.ids.is_empty() && r.loading))
    });
    view! {
        <div class="sgrid" id="search-results" tabindex="0" node_ref=scroller role="group"
            aria-label="Matches"
            aria-activedescendant=move || st.cursor.get().map(|c| format!("srow-{c}"))
            style=move || format!("--share: {}%; {}", s.panes.search_share.get(), template())
            on:scroll=move |_| measure()>
            <div class="sgrid-head" role="presentation">
                <span class="sgrid-check">
                    <input type="checkbox" aria-label="Choose every match"
                        title="Choose every match (Ctrl+A); again: none"
                        prop:checked=move || all_state().0 prop:indeterminate=move || all_state().1
                        on:click=move |ev| {
                            ev.stop_propagation();
                            if all_state().0 { clear_choice() } else { select_all() }
                        }/>
                </span>
                <span class="sgrid-col">
                    {sort_heading("key".into(), "Key".into(), None, false)}
                    {columns::col_edge("key".into(), 2, st.widths)}
                </span>
                <span class="sgrid-col">{sort_heading("title".into(), "Title".into(), None, false)}</span>
                {part(move || st.columns.get().into_iter().enumerate().map(|(k, c)| {
                    let c2 = c.clone();
                    let line = move |after: bool| move || st.drop.with(|d| *d == Some((k, after)));
                    // Dragged and dropped on through `columns::head_event`.
                    view! {
                        <span class="sgrid-col" class:drop-before=line(false) class:drop-after=line(true)
                            data-k=k.to_string()>
                            {sort_heading(c.clone(), crate::words::column_text(&c), Some(c.clone()), true)}
                            <button class="icon xs ghost" aria-label=format!("Remove the column {c}") title=format!("Remove the column {c}")
                                on:click=move |_| {
                                    let mut cs = st.columns.get_untracked();
                                    cs.retain(|x| *x != c2);
                                    set_columns(cs);
                                }>{icon(Icon::X)}</button>
                            {columns::col_edge(c.clone(), 4 + k, st.widths)}
                        </span>
                    }
                }).collect_view())}
                <span class="sgrid-add">
                    <button class="icon xs ghost" aria-label="Add a column" title="Add a column"
                        node_ref=add_button aria-expanded=move || st.columns_menu.get().to_string()
                        on:click=move |_| st.columns_menu.update(|m| *m = !*m)>{icon(Icon::Columns)}</button>
                </span>
            </div>
            {part(move || {
                let (note, waiting) = shape.get();
                if let Some((what, hint)) = note {
                    return empty_state(Icon::Search, what, hint).into_any();
                }
                // Nothing in titles or keys yet: the text may still hold the words.
                if waiting {
                    return view! { <p class="muted pad">{crate::shell::loading("Searching…")}</p> }.into_any();
                }
                view! {
                    <div class="sgrid-rows" role="listbox" aria-multiselectable="true"
                        aria-label="Matches"
                        style=move || format!("height: {}px", st.results.with(|r| r.ids.len()) as f64 * ROW_H)>
                        {part(move || {
                            let (a, b) = range.get();
                            let ids = st.results.with(|r| r.ids[a.min(r.ids.len())..b.min(r.ids.len())].to_vec());
                            ids.into_iter().enumerate().map(|(k, id)| grid_row(a + k, id, focus)).collect_view()
                        })}
                    </div>
                }.into_any()
            })}
        </div>
        // After the matches, not in them: next after its button for Tab, cut by no pane.
        {part(move || st.columns_menu.get().then(|| columns_menu(menu, menu_at)))}
    }
    .into_any()
}

/// A heading of the matches, a button sorting them by `name` ([`sort_by`]): `shown`,
/// the written name as its tooltip, and the direction it sorts in; its label says what a
/// click does.
fn sort_heading(name: String, shown: String, written: Option<String>, drag: bool) -> AnyView {
    let st = state();
    let n = name.clone();
    let dir = crate::effects::memo(move || {
        st.sort
            .with(|o| o.as_ref().filter(|(x, _)| *x == n).map(|(_, d)| *d))
    });
    let label = {
        let shown = shown.clone();
        let unsorted = !columns::sortable(&name);
        move || match dir.get() {
            None if unsorted => format!("{shown} (the matches do not sort by links)"),
            None => format!("Sort by {shown}"),
            Some(false) => format!("{shown}, sorted ascending: sort descending"),
            Some(true) => format!("{shown}, sorted descending: back to the list's order"),
        }
    };
    // The written name first where it reads apart (ADR 0037).
    let written = written.filter(|w| tyr_core::display::reads_apart(w, &shown));
    let tip = {
        let label = label.clone();
        move || match &written {
            Some(w) => format!("{w}. {}", label()),
            None => label(),
        }
    };
    let sortable = columns::sortable(&name);
    view! {
        <button class="sgrid-sort" class:sorted=move || dir.get().is_some()
            aria-label=label title=tip aria-disabled=(!sortable).then_some("true")
            on:click=move |_| if sortable { sort_by(&name) }
            // An added column moves by dragging its name (or the columns menu's buttons).
            draggable=drag.then_some("true")>
            <span class="sgrid-col-name">{shown}</span>
            {part(move || dir.get().map(|d| icon(if d { Icon::ArrowDown } else { Icon::ArrowUp })))}
        </button>
    }
    .into_any()
}

/// Where Search's columns menu goes, as a style fixed to the window: under its button
/// (its top, right and bottom edges), or above it when less than 200 px is left below
/// and more above, its right edge at the button's but within the window (`vw` × `vh`); as tall as
/// that room allows, at most 320 px.
fn columns_menu_at(
    (top, right, bottom): (f64, f64, f64),
    width: f64,
    (vw, vh): (f64, f64),
) -> String {
    let (below, above) = (vh - bottom - 8.0, top - 8.0);
    let up = below < 200.0 && above > below;
    let tall = (if up { above } else { below }).clamp(80.0, 320.0);
    let left = (right - width).min(vw - width - 4.0).max(4.0);
    let side = if up {
        format!("bottom: {:.0}px", vh - top + 2.0)
    } else {
        format!("top: {:.0}px", bottom + 2.0)
    };
    format!("{side}; left: {left:.0}px; max-height: {tall:.0}px")
}

/// Close the columns menu (Esc); the focus in it goes back to its button.
pub fn close_columns_menu() {
    let inside = crate::keyboard::is_in(".sgrid-menu");
    state().columns_menu.set(false);
    if inside {
        crate::keyboard::now(&[".sgrid-add button"]);
    }
}

/// What [`place_columns_menu`] keeps the columns menu beside.
#[derive(Clone, Copy)]
struct MenuPlace {
    open: RwSignal<bool>,
    columns: RwSignal<Vec<String>>,
    button: NodeRef<leptos::html::Button>,
    menu: NodeRef<leptos::html::Div>,
    scroller: NodeRef<leptos::html::Div>,
    at: RwSignal<String>,
    /// Counts the openings: a loop of an earlier one ends.
    turn: StoredValue<u32>,
}

/// While the columns menu is open, keeps it beside its button ([`columns_menu_at`]),
/// looked at each frame, since the window or a pane may change, and within the matches'
/// view (a column added may push the button out of it). The matches scrolled sideways
/// from where they were (`from`) close it, unless a column added or taken away
/// (`n` of them before) moved them.
fn place_columns_menu(p: MenuPlace, turn: u32, (from, n): (i32, usize)) {
    request_animation_frame(move || {
        // Closed, opened again, or the view gone: the loop ends.
        if !p.open.try_get_untracked().unwrap_or(false) || p.turn.try_get_value() != Some(turn) {
            return;
        }
        let (Some(Some(b)), Some(Some(g)), Some(w)) = (
            p.button.try_get_untracked(),
            p.scroller.try_get_untracked(),
            web_sys::window(),
        ) else {
            return;
        };
        let Some(Some(m)) = p.menu.try_get_untracked() else {
            // Not drawn yet.
            return place_columns_menu(p, turn, (from, n));
        };
        let now = p.columns.try_with_untracked(Vec::len).unwrap_or(n);
        let from = if now == n { from } else { g.scroll_left() };
        if g.scroll_left() != from {
            p.open.set(false);
            return;
        }
        let (r, view) = (b.get_bounding_client_rect(), g.get_bounding_client_rect());
        let num = |v: Result<wasm_bindgen::JsValue, _>| v.ok().and_then(|h| h.as_f64());
        let window = (
            num(w.inner_width()).unwrap_or(1e6),
            num(w.inner_height()).unwrap_or(1e6),
        );
        let width = m.get_bounding_client_rect().width();
        let right = r.right().min(view.right()).max(view.left() + width);
        let style = columns_menu_at((r.top(), right, r.bottom()), width, window);
        if p.at.try_get_untracked().is_some_and(|s| s != style) {
            p.at.try_set(style);
        }
        place_columns_menu(p, turn, (from, now));
    });
}

/// One row of the matches.
fn grid_row(i: usize, id: String, focus: Memo<Option<String>>) -> AnyView {
    let s = store();
    let st = state();
    let Some(row) = s.index.with_untracked(|x| x.find(&id).cloned()) else {
        return view! { <div class="sgrid-row" style=format!("top: {}px", i as f64 * ROW_H)><span></span><span class="muted">"…"</span></div> }.into_any();
    };
    let (id2, id3, id4) = (id.clone(), id.clone(), id.clone());
    let chosen = crate::effects::memo(move || st.selected.with(|sel| sel.contains(&id2)));
    let focused = move || focus.with(|f| f.as_ref() == Some(&id3));
    let name = row.name();
    let title = row.title();
    let cols = {
        let row = row.clone();
        move || {
            let read = st.values.with(|v| v.get(&id4).map(|(_, m)| m.clone()));
            st.columns
                .get()
                .into_iter()
                .map(|c| {
                    // A fixed value as the model shows it, written as its tooltip (ADR 0037).
                    let v = column_value(&row, &c, read.as_ref());
                    let text = v.as_ref().map(crate::edit::value_text).unwrap_or_default();
                    let shown = v
                        .as_ref()
                        .map(|v| crate::words::value_text(&TypeOf::own(&row.ty), &c, v))
                        .unwrap_or_default();
                    view! { <span class="sgrid-cell" title=text>{shown}</span> }
                })
                .collect_view()
        }
    };
    let label = format!("Choose {name}");
    // The words are in these fields alone, which no column may show.
    let found_in = (st.results)
        .with_untracked(|r| r.found_in.get(&id).cloned())
        .map(|fields| {
            let names: Vec<String> = (fields.iter())
                .map(|f| crate::words::name_text(&TypeOf::own(&row.ty), f))
                .collect();
            let said = format!("in {}", names.join(", "));
            view! { <span class="found-in muted" title=said.clone()>{said.clone()}</span> }
        });
    view! {
        <div class="sgrid-row" role="option" id=format!("srow-{i}")
            aria-selected=move || chosen.get().to_string()
            aria-setsize=move || st.results.with(|r| r.total).to_string()
            aria-posinset=(i + 1).to_string()
            class:chosen=move || chosen.get() class:focused=focused
            class:cursor=move || st.cursor.get() == Some(i)
            class:obsolete=row.obsolete
            style=format!("top: {}px", i as f64 * ROW_H)
            // Shift chooses a range: not a text selection.
            on:mousedown=move |ev: web_sys::MouseEvent| if ev.shift_key() { ev.prevent_default() }
            on:click=move |ev: web_sys::MouseEvent| {
                if selecting() {
                    choose(i, ev.ctrl_key() || ev.meta_key(), ev.shift_key());
                }
            }>
            <span class="sgrid-check">
                <input type="checkbox" aria-label=label tabindex="-1" aria-hidden="true"
                    prop:checked=move || chosen.get()
                    on:click=move |ev: web_sys::MouseEvent| { ev.stop_propagation(); choose(i, true, ev.shift_key()); }/>
            </span>
            <span class="key" title=name.clone()>{name.clone()}{marks(&id)}</span>
            <span class="sgrid-title"><span title=title.clone()>{title.clone()}</span>{found_in}</span>
            {cols}
        </div>
    }
    .into_any()
}

/// Whether Search, opened, has the keyboard in its box, as the TUI's: nothing is searched yet,
/// by its `text` or the address's. Else the matches have the keys.
fn starts_in_box(text: &str, address: Option<&str>) -> bool {
    text.trim().is_empty() && address.is_none_or(|q| q.trim().is_empty())
}

/// The columns one may add: the properties, then the model's fields.
fn columns_offered() -> Vec<String> {
    let s = store();
    let mut out: Vec<String> = BUILT_IN_COLUMNS.iter().map(|c| c.to_string()).collect();
    let has_status = s.model.with_untracked(|m| {
        (m["items"].as_array().into_iter().flatten())
            .flat_map(|t| t["fields"].as_array().into_iter().flatten())
            .any(|f| f["name"] == "status")
    });
    if !has_status {
        out.retain(|c| c != "status");
    }
    let fields = s.model.with_untracked(|m| {
        (m["items"].as_array().into_iter().flatten())
            .flat_map(|t| t["fields"].as_array().into_iter().flatten())
            .filter_map(|f| f["name"].as_str().map(str::to_string))
            .collect::<Vec<_>>()
    });
    for f in fields {
        if f != "key" && !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// The columns menu: the columns shown, in their order, each with buttons moving it left
/// or right, then those not shown; a tick adds a column at the end.
fn columns_menu(menu: NodeRef<leptos::html::Div>, at: RwSignal<String>) -> AnyView {
    let st = state();
    let offered = columns_offered();
    view! {
        <div class="menu sgrid-menu" role="menu" node_ref=menu style=move || at.get()
            on:click=|ev| ev.stop_propagation()>
            {part(move || {
                let cols = st.columns.get();
                let n = cols.len();
                let rest: Vec<String> = offered.iter().filter(|c| !cols.contains(c)).cloned().collect();
                let sep = (n > 0 && !rest.is_empty()).then(|| view! { <hr class="sgrid-menu-sep"/> });
                let shown = cols.into_iter().enumerate().map(|(i, c)| column_choice(c, Some((i, n)))).collect_view();
                let others = rest.into_iter().map(|c| column_choice(c, None)).collect_view();
                view! { {shown}{sep}{others} }
            })}
        </div>
    }
    .into_any()
}

/// One column of the columns menu, ticked when shown (the `i`th of `n`), with buttons
/// moving it; the focus stays on what was pressed as the menu is drawn again.
fn column_choice(c: String, at: Option<(usize, usize)>) -> AnyView {
    let st = state();
    let shown = crate::words::column_text(&c);
    let pick = format!("colpick-{c}");
    let movers = at.map(|(i, n)| {
        let mv = move |by: isize, id: String, other: String| {
            if let Some(v) = columns::moved(&st.columns.get_untracked(), i, by) {
                set_columns(v);
                refocus(id, Some(other));
            }
        };
        let (l, r) = (format!("colmove-{c}-l"), format!("colmove-{c}-r"));
        let (l2, r2, l3, r3) = (l.clone(), r.clone(), l.clone(), r.clone());
        let (left, right) = (format!("Move {shown} left"), format!("Move {shown} right"));
        view! {
            <button class="icon xs ghost" role="menuitem" id=l disabled=i == 0
                aria-label=left.clone() title=left on:click=move |_| mv(-1, l2.clone(), r2.clone())>{icon(Icon::ArrowUp)}</button>
            <button class="icon xs ghost" role="menuitem" id=r disabled=i + 1 == n
                aria-label=right.clone() title=right on:click=move |_| mv(1, r3.clone(), l3.clone())>{icon(Icon::ArrowDown)}</button>
        }
    });
    let c2 = c.clone();
    let pick2 = pick.clone();
    view! {
        <div class="sgrid-choice" role="none">
            <label class="check" role="menuitemcheckbox" aria-checked=at.is_some().to_string()>
                <input type="checkbox" id=pick prop:checked=at.is_some()
                    on:change=move |ev| {
                        let on = event_target_checked(&ev);
                        let mut cs = st.columns.get_untracked();
                        cs.retain(|x| *x != c2);
                        if on {
                            cs.push(c2.clone());
                        }
                        set_columns(cs);
                        refocus(pick2.clone(), None);
                    }/>
                {crate::words::column_label(&c)}
            </label>
            {movers}
        </div>
    }
    .into_any()
}

/// After the columns menu is drawn again, the focus on element `id`, or on `other` when
/// that one is disabled.
fn refocus(id: String, other: Option<String>) {
    let by_id = |i: &str| format!("[id=\"{i}\"]");
    let (id, other) = (by_id(&id), other.as_deref().map(by_id));
    let sels = std::iter::once(id.as_str()).chain(other.as_deref());
    crate::keyboard::to(&sels.collect::<Vec<_>>());
}

/// Whether an item is to be read: the index has it (`now`, its hash), and what is `kept` of
/// it is not of that hash. One that is gone lacks nothing: no answer would hold it.
fn lacks(now: Option<&String>, kept: Option<&String>) -> bool {
    now.is_some() && now != kept
}

/// What was asked for: the items at the hashes the index had, and the columns.
struct Asked {
    project: String,
    hashes: HashMap<String, Option<String>>,
    cols: Vec<String>,
}

impl Asked {
    fn now(ids: &[String], cols: &[String]) -> Asked {
        Asked {
            project: store().project(),
            hashes: ids.iter().map(|id| (id.clone(), hash_now(id))).collect(),
            cols: cols.to_vec(),
        }
    }

    /// Whether what was asked for changed since: these items were skipped meanwhile, being
    /// on their way. An answer newer than the index is no reason to ask again: the index
    /// follows, and asking until it has would never rest.
    fn outdated(
        &self,
        project: &str,
        cols: &[String],
        now: impl Fn(&str) -> Option<String>,
    ) -> bool {
        self.project != project
            || cols.iter().any(|c| !self.cols.contains(c))
            || (self.hashes.iter()).any(|(id, asked)| lacks(now(id).as_ref(), asked.as_ref()))
    }

    /// Once answered: looks again at what is to be read, if anything changed.
    fn look_again(&self) {
        let st = state();
        let cols: Vec<String> = match self.cols.is_empty() {
            true => Vec::new(),
            false => st.columns.with_untracked(|c| read_columns(c)),
        };
        if self.outdated(&store().project(), &cols, hash_now) {
            st.read_again.update(|n| *n += 1);
        }
    }
}

/// Item `id`'s hash as the index has it.
fn hash_now(id: &str) -> Option<String> {
    (store().index).with_untracked(|i| i.find(id).map(|r| r.hash.clone()))
}

/// Those of `columns` the index does not hold.
fn read_columns(columns: &[String]) -> Vec<String> {
    (columns.iter())
        .filter(|c| !LOCAL_COLUMNS.contains(&c.as_str()))
        .cloned()
        .collect()
}

/// Read the added columns' values for the rows in view that lack them, a moment after
/// the list stops moving.
fn fill_values() {
    let s = store();
    let st = state();
    let token = StoredValue::new(0u64);
    crate::effects::effect(move || {
        st.read_again.track();
        let (a, b) = st.view.get();
        let cols = st.columns.with(|c| read_columns(c));
        if cols.is_empty() {
            return;
        }
        let ids: Vec<String> = st
            .results
            .with(|r| r.ids[a.min(r.ids.len())..b.min(r.ids.len())].to_vec());
        let hashes: HashMap<String, String> = s.index.with(|i| {
            ids.iter()
                .filter_map(|id| i.find(id).map(|r| (id.clone(), r.hash.clone())))
                .collect()
        });
        let missing: Vec<String> = st.values.with_untracked(|v| {
            ids.iter()
                .filter(|id| {
                    let kept = v
                        .get(*id)
                        .filter(|(_, m)| cols.iter().all(|c| m.contains_key(c)));
                    !st.asking.with_value(|a| a.contains(&format!("v:{id}")))
                        && lacks(hashes.get(*id), kept.map(|(h, _)| h))
                })
                .cloned()
                .collect()
        });
        if missing.is_empty() {
            return;
        }
        later(100, token, move || {
            let project = s.project();
            let asked = Asked::now(&missing, &cols);
            st.asking.update_value(|a| {
                a.extend(missing.iter().map(|i| format!("v:{i}")));
            });
            spawn_local(async move {
                let mut select = vec!["id".to_string(), "hash".to_string()];
                select.extend(cols.iter().cloned());
                let a = json!({"query": id_query(&missing), "select": select, "obsolete": true});
                let answer = api::read(&project, "list", a).await;
                st.asking.update_value(|a| {
                    for i in &missing {
                        a.remove(&format!("v:{i}"));
                    }
                });
                asked.look_again();
                if let Ok(v) = answer {
                    let names: Vec<String> = (v["columns"].as_array().into_iter().flatten())
                        .filter_map(|c| c.as_str().map(str::to_string))
                        .collect();
                    st.values.update(|vals| {
                        if vals.len() > 5000 {
                            vals.clear();
                            // The other rows in view lost theirs.
                            st.read_again.update(|n| *n += 1);
                        }
                        for r in v["rows"].as_array().into_iter().flatten() {
                            let Some(id) = r[0].as_str() else { continue };
                            let hash = r[1].as_str().unwrap_or("").to_string();
                            let m: HashMap<String, Value> =
                                (names.iter().zip(r.as_array().into_iter().flatten()))
                                    .skip(2)
                                    .map(|(n, x)| (n.clone(), x.clone()))
                                    .collect();
                            vals.insert(id.to_string(), (hash, m));
                        }
                    });
                }
            });
        });
    });
}

/// The chosen items to read, in the order of the matches.
fn to_read() -> Memo<Vec<String>> {
    crate::effects::memo(read_now)
}

fn read_now() -> Vec<String> {
    let st = state();
    let sel = st.selected.get();
    store()
        .index
        .with(|i| st.results.with(|r| reading_order(&r.ids, &sel, &i.by_id)))
}

/// Read the placed values of the items read that lack them.
fn fill_laid() {
    let s = store();
    let st = state();
    let read = to_read();
    crate::effects::effect(move || {
        st.read_again.track();
        let all = st.show_all.get();
        let ids: Vec<String> = read
            .get()
            .into_iter()
            .take(if all { usize::MAX } else { READ_MAX })
            .collect();
        let missing: Vec<String> = s.index.with(|i| {
            st.laid.with_untracked(|l| {
                ids.iter()
                    .filter(|id| {
                        !st.asking.with_value(|a| a.contains(&format!("l:{id}")))
                            && lacks(i.find(id).map(|r| &r.hash), l.get(*id).map(|r| &r.hash))
                    })
                    .cloned()
                    .collect()
            })
        });
        if missing.is_empty() {
            return;
        }
        let project = s.project();
        let asked = Asked::now(&missing, &[]);
        st.asking.update_value(|a| {
            a.extend(missing.iter().map(|i| format!("l:{i}")));
        });
        spawn_local(async move {
            let a = json!({"query": id_query(&missing), "select": ["id", "hash", "laid", "text"], "obsolete": true});
            let answer = api::read(&project, "list", a).await;
            if let Ok(v) = &answer {
                let mut asked = Images::default();
                for r in v["rows"].as_array().into_iter().flatten() {
                    let from = r[0].as_str().and_then(Source::of_item);
                    asked.add(from.clone(), &r[2]);
                    asked.add(from, &r[3]);
                }
                asked.answered().await;
            }
            st.asking.update_value(|a| {
                for i in &missing {
                    a.remove(&format!("l:{i}"));
                }
            });
            asked.look_again();
            if let Ok(v) = answer {
                st.laid.update(|l| {
                    if l.len() > 2000 {
                        l.clear();
                        // The other items read lost theirs.
                        st.read_again.update(|n| *n += 1);
                    }
                    for r in v["rows"].as_array().into_iter().flatten() {
                        if let Some(id) = r[0].as_str() {
                            l.insert(
                                id.to_string(),
                                Read {
                                    hash: r[1].as_str().unwrap_or("").to_string(),
                                    laid: r[2].clone(),
                                    text: r[3].as_str().unwrap_or("").to_string(),
                                },
                            );
                        }
                    }
                });
            }
        });
    });
}

/// Ask again for the images of items whose text is kept, when they are chosen again or stand in
/// another file now: neither changes their hash, by which [`fill_laid`] reads. The images
/// of a text it reads it asks for itself.
fn fill_images() {
    let s = store();
    let st = state();
    let read = to_read();
    let files = crate::effects::memo(move || {
        let ids = shown_ids(&read.get(), st.show_all.get());
        s.index.with(|i| {
            (ids.into_iter())
                .filter_map(|id| i.find(&id).map(|r| r.file.clone()).map(|f| (id, f)))
                .collect::<Vec<(String, String)>>()
        })
    });
    let before = StoredValue::new(Vec::new());
    crate::effects::effect(move || {
        let now = files.get();
        let mut asked = Images::default();
        let project = s.project();
        st.laid.with_untracked(|l| {
            for (id, file) in before.with_value(|b| come(b, &now)) {
                if let Some(r) = l.get(&id) {
                    let from = Some(Source::new(&project, &file));
                    asked.add(from.clone(), &r.laid);
                    asked.add(from, &Value::String(r.text.clone()));
                }
            }
        });
        before.set_value(now);
        spawn_local(asked.answered());
    });
}

/// The items of `now`, each with its file, that were not in that file `before`.
fn come(before: &[(String, String)], now: &[(String, String)]) -> Vec<(String, String)> {
    let had: HashSet<&(String, String)> = before.iter().collect();
    (now.iter()).filter(|i| !had.contains(i)).cloned().collect()
}

/// The chosen items read below the matches, in their order: the first [`READ_MAX`] until
/// all are asked for.
fn shown_ids(read: &[String], all: bool) -> Vec<String> {
    read.iter()
        .take(if all { usize::MAX } else { READ_MAX })
        .cloned()
        .collect()
}

/// Whether Search reads item `id` below the matches (an editor can open there); followed.
/// `None`: not among those read, while others may be on their way.
pub fn reads(id: &str) -> Option<bool> {
    let st = state();
    let is = (shown_ids(&read_now(), st.show_all.get()).iter()).any(|r| r == id);
    let asked = !st.text.with(|t| t.trim().is_empty());
    let unread = st
        .results
        .with(|r| r.loading || (asked && r.mode.is_none()));
    (is || !unread).then_some(is)
}

/// The chosen items, read as Document shows them. Each is kept by its id while it stays
/// chosen, so that an editor open on one outlives other items chosen or let go.
fn reading() -> AnyView {
    let s = store();
    let st = state();
    let read = to_read();
    let focus = crate::effects::memo(focused_id);
    let shown = crate::effects::memo(move || read.with(|r| shown_ids(r, st.show_all.get())));
    // An editor on an item no longer read here closes (its draft is kept): it does not
    // open again on its own when the item is chosen again. Not while leaving Search.
    crate::effects::effect(move || {
        let ids = shown.get();
        if s.route.with_untracked(|r| r.persp != Persp::Search) {
            return;
        }
        let gone = |id: &String| !ids.contains(id);
        if s.text_edit.with_untracked(|e| e.as_ref().is_some_and(gone)) {
            s.text_edit.set(None);
        }
        if s.field_edit
            .with_untracked(|e| e.as_ref().is_some_and(|(i, _)| gone(i)))
        {
            s.field_edit.set(None);
        }
    });
    let none = move || read.with(Vec::is_empty);
    view! {
        <section class="search-read" aria-label="The chosen items">
            {part(move || none().then(|| empty_state(Icon::Search, "Nothing chosen", "Choose rows above to read them here: a click one alone, Ctrl or Space adds, Shift a range.")))}
            <div class="doc search-doc" class:hidden=none on:click=follow_refs>
                <For each=move || shown.get() key=|id| id.clone() children=move |id| read_item(id, focus)/>
            </div>
            {part(move || {
                let n = read.with(Vec::len);
                let rest = n - shown.with(Vec::len);
                (rest > 0).then(|| view! {
                    <div class="pad"><button class="sm" on:click=move |_| st.show_all.set(true)>{format!("Show all {n} (the first {READ_MAX} are shown)")}</button></div>
                })
            })}
        </section>
    }
    .into_any()
}

/// An item read in Search: its key, marks and placed values in the margin and around its
/// text, as in Document; a click focuses it. Its text and fields are edited in place, as
/// in Document, the editor kept while the project changes.
fn read_item(id: String, focus: Memo<Option<String>>) -> AnyView {
    let s = store();
    let st = state();
    let Some(row) = s.index.with_untracked(|i| i.find(&id).cloned()) else {
        return ().into_any();
    };
    let (id3, id4) = (id.clone(), id.clone());
    // Read with the others (`fill_laid`), not one `show` each.
    let read = crate::effects::memo(move || {
        let hash = s.index.with(|i| i.find(&id3).map(|r| r.hash.clone()));
        st.laid.with(|l| {
            l.get(&id3)
                .filter(|r| Some(&r.hash) == hash.as_ref())
                .cloned()
        })
    });
    let laid = crate::effects::memo(move || read.with(|r| r.as_ref().map(|r| r.laid.clone())));
    let name = row.name();
    let tip = format!("{name} · {} · {}:{}", row.ty, row.file, row.line);
    let ty = TypeOf::own(&row.ty);
    let (ty2, ty3) = (ty.clone(), ty.clone());
    let obsolete = row.obsolete;
    let n2 = name.clone();
    let own = OwnId::of_row(&row);
    let (own2, own3, id7) = (own.clone(), own.clone(), id.clone());
    let ed = crate::edit::InPlace::new(Some(own.clone()), true);
    // Known once the server's hello has come, which may be after the item is drawn.
    let can_write = crate::effects::memo(crate::edit::writable);
    let n3 = name.clone();
    let edit_button = move || {
        can_write.get().then(|| {
            let id7 = id7.clone();
            ed.button(
                n3.clone(),
                Signal::derive(move || focus.get().as_deref() == Some(id7.as_str())),
            )
        })
    };
    view! {
        <div class="doc-item" id=format!("read-{id}") class:focused=move || focus.get().as_deref() == Some(id4.as_str())
            class:obsolete=obsolete
            on:click=move |ev| {
                let on_link = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                    .is_some_and(|e| e.closest("a, button, [data-item], .doc-item-body.editing").ok().flatten().is_some());
                if !on_link && selecting() { crate::shell::focus_in_place(&n2) }
            }>
            {part(move || laid.get().and_then(|v| laid_line(&Laid::from(&v).before, &ty, "before", Some(&own2), Source::of_item(own2.as_str()).as_ref())))}
            <div class="margin">
                <span class="key" title=tip>{part(move || match laid.get() {
                    Some(v) => {
                        let label = Laid::from(&v).typed(&ty2).left_text();
                        if label.is_empty() { name.clone() } else { label }
                    }
                    None => name.clone(),
                })}</span>
                {marks(&id)}
                {part(edit_button)}
            </div>
            // While an editor is open the item's reading is not followed: the editor
            // follows changes itself (its banner), and is not built again.
            {part(move || ed.editor().unwrap_or_else(|| match read.get() {
                Some(r) => {
                    let from = Source::of_item(own3.as_str());
                    let html = crate::shell::markdown_read(&r.text, false, crate::shell::Read::Item(own3.as_str()), from.as_ref());
                    laid_body(html, &Laid::from(&r.laid).typed(&ty3), obsolete, Some(&own3), from.as_ref())
                }
                None => view! { <div class="doc-item-body">{crate::shell::loading_block("Loading…")}</div> }.into_any(),
            }))}
        </div>
    }
    .into_any()
}

/// The builder (`crate::builder`), opened on the box's text; Apply writes its query into
/// the box and runs it.
fn builder() -> AnyView {
    let st = state();
    crate::builder::panel(
        st.text.get_untracked(),
        move || st.builder.set(false),
        move |cel| {
            st.text.set(cel);
            st.forced.set(None);
            st.builder.set(false);
            run();
        },
    )
}

/// The help on words and queries, its examples put into the box on a click.
fn help_panel() -> AnyView {
    let s = store();
    let st = state();
    let sections = qb::help(
        &s.model
            .with_untracked(|m| Catalog::from_model_json(m, false)),
    );
    view! {
        <div class="search-panel search-help" role="dialog" aria-label="Help on searching"
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                if ev.key() == "Escape" { ev.stop_propagation(); st.help.set(false); }
            }>
            <div class="panel-head">
                <h3>"Searching"</h3>
                <button class="icon sm ghost" aria-label="Close" title="Close (Esc)" on:click=move |_| st.help.set(false)>{icon(Icon::X)}</button>
            </div>
            <div class="help-sections">
                {sections.into_iter().map(|sec| {
                    let examples = sec.title == "Examples" || sec.title == "Words or a query";
                    view! {
                        <section>
                            <h4>{sec.title}</h4>
                            <dl class="keys">
                                {sec.lines.into_iter().map(|(t, m)| {
                                    let t2 = t.clone();
                                    let term = if examples && !t.contains('…') {
                                        view! { <button class="link mono" title="Search for this" on:click=move |_| {
                                            st.text.set(t2.clone()); st.forced.set(None); run();
                                        }>{t.clone()}</button> }.into_any()
                                    } else {
                                        view! { <code>{t.clone()}</code> }.into_any()
                                    };
                                    view! { <dt>{term}</dt><dd>{m}</dd> }
                                }).collect_view()}
                            </dl>
                        </section>
                    }
                }).collect_view()}
            </div>
            <p class="muted">"Keys: f the search box, ↑ ↓ (j k) the next row alone, Shift+↑ ↓ more rows, Space adds or takes a row away, Ctrl+A every match, b the builder."</p>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        let mut a = Row::test("aaaaaaaa-1", "SW-1", "a.md", 1, &[]);
        a.title = Some("Brake latency".into());
        let mut b = Row::test("bbbbbbbb-2", "SW-2", "a.md", 9, &[]);
        b.title = Some("Brake light".into());
        let mut c = Row::test("cccccccc-3", "SYS-1", "b.md", 1, &[]);
        c.title = Some("Pedal".into());
        let mut d = Row::test("dddddddd-4", "SW-3", "b.md", 5, &[]);
        d.title = Some("Brake old".into());
        d.obsolete = true;
        vec![a, b, c, d]
    }

    /// <tyr-item id="bbc25396-ca0b-49b0-bbea-5638ccaadf7a" type="unittest">
    /// Search opened with nothing searched starts in its box; with words or a query there, or
    /// in the address, the matches have the keys.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn search_starts_in_its_box() {
        assert!(starts_in_box("", None));
        assert!(starts_in_box(" ", Some("")));
        assert!(!starts_in_box("brake", None));
        assert!(!starts_in_box("", Some("type == \"need\"")));
        let code = include_str!("search.rs");
        let view = &code[code.find("pub fn search() -> AnyView").unwrap()..];
        assert!(view[..view.find("search_bar()").unwrap()].contains("if starts_in_box("));
    }

    /// <tyr-item id="1c52624e-dab5-4877-8ace-7f5a17b062e4" type="unittest">
    /// A query the server refuses is shown with why in place of the matches, never as "No
    /// items match", also after a search that found nothing and before any; the matches of
    /// the search before stay when there are some.
    /// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_refused_query_is_no_empty_answer() {
        let why = "'ASIL B' is no value of safety: use 'asil_b' (shown as ASIL B)";
        for mode in [None, Some(QueryMode::Cel), Some(QueryMode::Text)] {
            let mut r = Results {
                mode,
                ..Results::default()
            };
            let before = r.no_rows().unwrap();
            assert_eq!(before.0 == "No items match", mode.is_some());
            r.error = Some(why.into());
            assert_eq!(r.no_rows(), Some(("No matches to show", why.to_string())));
            r.ids.push("a".into());
            assert_eq!(r.no_rows(), None);
        }
        let waiting = Results {
            mode: Some(QueryMode::Text),
            loading: true,
            ..Results::default()
        };
        assert_eq!(waiting.no_rows(), None);
    }

    /// <tyr-item id="32a7fd7d-9229-45ed-8a57-a856a38d8d0f" type="unittest">
    /// Items a narrower search let go come back when the box returns to the search that
    /// had them: the same text, or words each part of its words (deleted back, or still
    /// being typed); a query only as the same text; never an item the search does not find.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn let_go_items_come_back() {
        assert!(returns_to("brake light", "brake light", false));
        assert!(returns_to("Brake", "brake light", false));
        assert!(returns_to("brake lig", "brake light", false));
        assert!(!returns_to("brake output", "brake light", false));
        assert!(!returns_to("", "brake light", false));
        assert!(returns_to("type == \"a\"", "type  ==  \"a\"", true));
        assert!(!returns_to("type", "type == \"a\"", true));
        let let_go: HashMap<String, String> = [
            ("a".to_string(), "brake light".to_string()),
            ("b".to_string(), "brake light".to_string()),
            ("c".to_string(), "pedal".to_string()),
        ]
        .into_iter()
        .collect();
        let matching: HashSet<String> = ["a", "c"].into_iter().map(String::from).collect();
        assert_eq!(restored(&let_go, "brake", false, &matching), ["a"]);
        assert!(restored(&let_go, "sensor", false, &matching).is_empty());
    }

    /// <tyr-item id="3404de15-1ec7-4a07-90d2-b9046561fc8b" type="unittest">
    /// The chosen items words do not find are let go only by the server's answer for the
    /// words the box still searches: by all it finds, through the text too; never when the
    /// request failed, the words changed meanwhile or the box was switched to a query.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_let_go_only_after_the_answer() {
        let found = vec!["a".to_string(), "t".to_string()];
        let kept = kept_by_words("brake", Some("brake"), Some(&found)).unwrap();
        assert!(kept.contains("a") && kept.contains("t") && kept.len() == 2);
        assert_eq!(kept_by_words("brake", Some("brake"), None), None);
        assert_eq!(kept_by_words("brake", Some("brake l"), Some(&found)), None);
        assert_eq!(kept_by_words("brake", None, Some(&found)), None);
    }

    /// <tyr-item id="af76e964-d4bf-4bc9-a77b-2c73cefd200d" type="unittest">
    /// What a later search, a row chosen or the selection cleared makes old no longer decides
    /// what is chosen: each search forgets what was asked for the one before, a choice forgets
    /// "every match", and the answer of which chosen items a query still finds lets go only of
    /// those it was asked about.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_old_answer_chooses_nothing() {
        let set = |ids: &[&str]| -> HashSet<String> { ids.iter().map(|i| i.to_string()).collect() };
        // b is found no more; c was chosen after the question.
        let kept = still_chosen(&set(&["a", "b", "c"]), &set(&["a", "b"]), set(&["a"]));
        assert_eq!(kept, set(&["a", "c"]));

        let code = include_str!("search.rs");
        let f = |name: &str| {
            let f = &code[code.find(name).unwrap()..];
            &f[..f.find("\n}\n").unwrap()]
        };
        assert!(f("pub fn run() {").contains("for asked in [st.asks, st.keeps, st.every] {"));
        // One dropped while another project was shown is asked for again, also when it was
        // the first query, which has no matches yet to be old.
        let opened = f("pub fn search() -> AnyView {");
        assert!(opened.contains(".asked_again(old)") && opened.contains(".asked_again(true)"));
        let reads = |mode, loading| Results {
            mode,
            loading,
            ..Results::default()
        };
        assert!(reads(None, true).asked_again(false));
        assert!(!reads(None, false).asked_again(true));
        assert!(reads(Some(QueryMode::Cel), false).asked_again(true));
        assert!(!reads(Some(QueryMode::Cel), false).asked_again(false));
        for choice in ["pub fn clear_choice() {", "fn choose("] {
            assert!(
                f(choice).contains("st.every.with_value(Latest::forget);"),
                "{choice}"
            );
        }
    }

    /// <tyr-item id="805d3aeb-bdb4-4fe8-9d9e-1a814a381499" type="unittest">
    /// Items words found in fields alone keep which, by id, and are counted, all or among some;
    /// where nothing here has the words, the line under "No items match" names the projects that
    /// have them. The form that changes several items says how many of them are such.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn matches_in_fields_are_told() {
        let v = json!({"rows": [["a", []], ["b", ["acceptance"]], ["c", ["source", "note"]]]});
        let mut r = Results {
            mode: Some(QueryMode::Text),
            ids: ids_of(&v),
            total: 3,
            found_in: found_in(&v),
            ..Results::default()
        };
        assert_eq!(r.found_in["c"], ["source", "note"]);
        assert_eq!(
            (r.in_fields(None), r.found_in.contains_key("a")),
            (2, false)
        );
        assert_eq!(r.in_fields(Some(&["a".to_string(), "b".to_string()])), 1);
        assert!(elsewhere(&v).is_empty());

        r.ids.clear();
        r.elsewhere = elsewhere(&json!({"elsewhere": [
            {"project": "probe-kit", "count": 1},
            {"project": "big", "count": 100, "more": true},
        ]}));
        assert_eq!(
            r.no_rows().unwrap().1,
            "Try fewer words, or another query. probe-kit has 1 item with these words. \
             big has more than 100 items with these words."
        );
        let form = include_str!("change.rs");
        assert!(form.contains("r.in_fields(Some(&ids))"));
    }

    /// <tyr-item id="3c1e7a9b-58d2-4f60-9b14-6e2a0c8d5f31" type="unittest">
    /// Search reads words as it is typed and a query on Enter; words match titles and keys
    /// in the index, every word, obsolete items left out; the matches the list draws are
    /// those in view, with some beyond.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_match_in_the_index() {
        let r = rows();
        assert_eq!(word_matches(&r, "brake"), ["aaaaaaaa-1", "bbbbbbbb-2"]);
        assert_eq!(word_matches(&r, "BRAKE lat"), ["aaaaaaaa-1"]);
        assert_eq!(word_matches(&r, "sys-1"), ["cccccccc-3"]);
        assert_eq!(word_matches(&r, "old"), Vec::<String>::new());
        assert_eq!(mode_of("brake", None), QueryMode::Text);
        assert_eq!(mode_of("type == \"x\"", None), QueryMode::Cel);
        assert_eq!(mode_of("brake", Some(QueryMode::Cel)), QueryMode::Cel);
        assert_eq!(mode_of("  ", Some(QueryMode::Cel)), QueryMode::Empty);
        assert_eq!(visible(0.0, 300.0, 1000), (0, 31));
        assert_eq!(visible(3000.0, 300.0, 1000), (80, 131));
        assert_eq!(visible(0.0, 300.0, 5), (0, 5));
        assert_eq!(id_query(&["a".into(), "b".into()]), r#"id in ["a", "b"]"#);
    }

    /// <tyr-item id="7a4d2e9c-1b68-4f35-a0c7-5d9e3b2f8a14" type="unittest">
    /// A click chooses a row alone, Ctrl adds or takes it away, Shift chooses the range
    /// from the anchor; the chosen items are read in the order of the matches, those not
    /// among them after, in the index's order.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_are_chosen_as_in_a_file_manager() {
        let ids: Vec<String> = ["a", "b", "c", "d", "e"].map(String::from).to_vec();
        let none = HashSet::new();
        let (s1, a1) = click(&none, &ids, 1, None, false, false);
        assert_eq!(s1, HashSet::from(["b".to_string()]));
        assert_eq!(a1, Some(1));
        let (s2, a2) = click(&s1, &ids, 3, a1, true, false);
        assert_eq!(s2.len(), 2);
        assert_eq!(a2, Some(3));
        let (s3, _) = click(&s2, &ids, 3, a2, true, false);
        assert_eq!(s3, HashSet::from(["b".to_string()]));
        let (s4, a4) = click(&s1, &ids, 4, a1, false, true);
        assert_eq!(s4.len(), 4, "b to e");
        assert_eq!(a4, Some(1));
        let (s5, _) = click(&s4, &ids, 0, Some(1), false, false);
        assert_eq!(s5, HashSet::from(["a".to_string()]));
        let order: HashMap<String, usize> = [("x", 0), ("e", 5), ("y", 1)]
            .map(|(k, v)| (k.to_string(), v))
            .into_iter()
            .collect();
        let sel: HashSet<String> = ["e", "b", "y", "x"].map(String::from).into_iter().collect();
        assert_eq!(reading_order(&ids, &sel, &order), ["b", "e", "x", "y"]);
    }

    /// <tyr-item id="e2b7c4d1-9a35-4f86-b0e2-4c7d1f8a6e93" type="unittest">
    /// The builder offers, for every field of a model, comparisons it can tell apart by
    /// their labels, and the help it shows names the model's fields; its panels float over
    /// the matches rather than squeezing them.
    /// <tyr-link type="verifies" target="4c7b272e-8e63-428a-b8c7-128e7b2c13c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_builder_offers_what_the_model_has() {
        let model = json!({"items": [{"name": "req", "fields": [
            {"name": "key", "type": "pattern", "required": true},
            {"name": "asil", "type": "enum", "values": ["A", "B"]},
            {"name": "tags", "type": "enum", "values": ["x"], "multiple": true},
        ]}], "links": [{"name": "refines"}]});
        let cat = Catalog::from_model_json(&model, false);
        let labels: Vec<&str> = crate::builder::ops_all()
            .iter()
            .map(|o| o.label())
            .collect();
        let mut unique = labels.clone();
        crate::sort::plain(&mut unique);
        unique.dedup();
        assert_eq!(
            unique.len(),
            labels.len(),
            "labels tell the comparisons apart"
        );
        for f in &cat.fields {
            for op in qb::ops_for(f) {
                assert!(crate::builder::ops_all().contains(&op), "{op:?}");
            }
        }
        let help = qb::help(&cat);
        assert!(
            help.iter()
                .any(|s| s.lines.iter().any(|(t, _)| t == "asil"))
        );
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".search-panel").contains("position: absolute"));
        assert!(rule(".sgrid").contains("var(--share, 35%)"));
        assert!(rule(".search-read").contains("overflow: auto"));
    }

    /// <tyr-item id="a6d3f8e2-47b1-4c95-8e0a-2f9c6b1d7e54" type="unittest">
    /// Search's address keeps what is searched beside the focused item, read back as
    /// written; other perspectives leave it out.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_address_keeps_the_search() {
        use crate::state::Route;
        let ids = vec!["tyr/brake".to_string()];
        let r = Route::parse(
            "/p/tyr/brake/search",
            "?item=SW-1&q=type%20%3D%3D%20%22a%22",
            &ids,
            "x",
        );
        assert_eq!(r.persp, Persp::Search);
        assert_eq!(r.q.as_deref(), Some("type == \"a\""));
        assert_eq!(r.item.as_deref(), Some("SW-1"));
        let url = r.url();
        let (path, query) = url.split_at(url.find('?').unwrap());
        assert_eq!(Route::parse(path, query, &ids, "x"), r);
        let other = Route {
            persp: Persp::Check,
            ..r.clone()
        };
        assert!(!other.url().contains("q="), "{}", other.url());
        let no_q = Route::parse("/p/tyr/brake/check", "?q=x", &ids, "x");
        assert_eq!(no_q.q, None);
    }

    /// <tyr-item id="19418756-e81a-4d81-8ca0-1293c7bf63a9" type="unittest">
    /// Search's columns menu is fixed to the window over every pane, drawn after the
    /// matches rather than in them, so that their scrolling never cuts it: under its
    /// button with their right edges lined up, above it when less than 200 px is left
    /// below and more above,
    /// within the window, and as tall as the room allows.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn columns_menu_floats_beside_its_button() {
        // Room below: under the button, its right edge at the button's.
        assert_eq!(
            columns_menu_at((100.0, 900.0, 120.0), 200.0, (1440.0, 900.0)),
            "top: 122px; left: 700px; max-height: 320px"
        );
        // Little room below: above it, as tall as the room there.
        assert_eq!(
            columns_menu_at((700.0, 900.0, 720.0), 200.0, (1440.0, 800.0)),
            "bottom: 102px; left: 700px; max-height: 320px"
        );
        assert_eq!(
            columns_menu_at((100.0, 900.0, 120.0), 200.0, (1440.0, 300.0)),
            "top: 122px; left: 700px; max-height: 172px"
        );
        // Within the window on both sides.
        assert_eq!(
            columns_menu_at((100.0, 120.0, 120.0), 200.0, (700.0, 900.0)),
            "top: 122px; left: 4px; max-height: 320px"
        );
        assert_eq!(
            columns_menu_at((100.0, 800.0, 120.0), 200.0, (700.0, 900.0)),
            "top: 122px; left: 496px; max-height: 320px"
        );
        let css = include_str!("../static/tyr.css");
        let rule = css
            .lines()
            .find(|l| l.starts_with(".sgrid-menu {"))
            .expect(".sgrid-menu in tyr.css");
        assert!(rule.contains("position: fixed; z-index: 30;"), "{rule}");
        let grid = include_str!("search.rs");
        let menu = grid.find("columns_menu(menu, menu_at)").unwrap();
        let end = grid[..menu].rfind("</div>").unwrap();
        assert!(
            grid[end..menu].lines().count() <= 3,
            "the menu is drawn right after the matches' scroller"
        );
    }

    /// <tyr-item id="1a118711-4e5f-4838-b204-bb69a8bae460" type="unittest">
    /// What Search reads is read again when an item or the columns changed while it was read,
    /// or when the cache let it go, not for an answer newer than the index, nor for an item that
    /// is gone: asking would never end.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_changed_while_it_was_read_is_read_again() {
        let s = |x: &str| x.to_string();
        let asked = Asked {
            project: s("p"),
            hashes: [(s("a"), Some(s("1"))), (s("b"), Some(s("1")))].into(),
            cols: vec![s("asil")],
        };
        let outdated = |project: &str, cols: &[&str], a: Option<&str>| {
            let cols: Vec<String> = cols.iter().map(|c| s(c)).collect();
            asked.outdated(project, &cols, |id| match id {
                "a" => a.map(s),
                _ => Some(s("1")),
            })
        };
        // The index is as it was, whatever the answer holds.
        assert!(!outdated("p", &["asil"], Some("1")));
        // Changed, gone, a column more, a column less, another project.
        assert!(outdated("p", &["asil"], Some("2")));
        assert!(!outdated("p", &["asil"], None));
        assert!(outdated("p", &["asil", "owner"], Some("1")));
        assert!(!outdated("p", &[], Some("1")));
        assert!(outdated("q", &["asil"], Some("1")));

        let (one, two) = (s("1"), s("2"));
        assert!(lacks(Some(&one), None) && lacks(Some(&one), Some(&two)));
        assert!(!lacks(Some(&one), Some(&one)));
        assert!(!lacks(None, None) && !lacks(None, Some(&one)));
        // Both reads look again after their answer, also one that failed.
        let code = include_str!("search.rs");
        for reads in ["fn fill_values() {", "fn fill_laid() {"] {
            let f = &code[code.find(reads).unwrap()..];
            let at = |x: &str| f.find(x).unwrap_or_else(|| panic!("{reads} {x}"));
            assert!(at("st.read_again.track();") < at("Asked::now("));
            assert!(at("a.remove(") < at("asked.look_again();"));
            assert!(at("asked.look_again();") < at("if let Ok(v) = answer {"));
            // What a full cache let go is read again too.
            let full = &f[at(".clear();")..];
            let after = &full[..full.find('}').unwrap()];
            assert!(after.contains("st.read_again.update("), "{reads}");
        }
    }

    /// <tyr-item id="8f7b333b-6673-4ff0-a0e7-763fc9796907" type="unittest">
    /// The keys go on from the focused item once both the matches and the items are read, in either
    /// order, unless they were moved meanwhile, and from another one that comes into focus; every answer to a search, one of more matches than a
    /// page too, sets them there.
    /// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_keys_start_at_the_focused_item() {
        // The matches first, then the items; then a page more.
        let mut at = None;
        for focused in [None, Some(3), Some(3)] {
            at = cursor_from(at, focused, false);
        }
        assert_eq!(at, Some(3));
        // Moved by the keys, or a row let go: they stay. Another item focused: they follow.
        assert_eq!(cursor_from(Some(5), Some(3), false), Some(5));
        assert_eq!(cursor_from(Some(5), Some(3), true), Some(3));
        // One that is not among the matches.
        assert_eq!(cursor_from(Some(5), None, true), Some(5));
        let code = include_str!("search.rs");
        let code = &code[..code.find("mod tests").unwrap()];
        // Words, their answer and a query's; what is let go; and what comes later.
        assert_eq!(
            code.matches("st.cursor.set(untrack(focused_row));").count(),
            4
        );
        assert!(code.contains("cursor_from(now, focused, another)"));
    }

    /// <tyr-item id="1436ae70-b343-4c8f-a2d1-e8a723b9f227" type="unittest">
    /// The images of an item whose text Search keeps are asked for again when it is chosen
    /// again and when its file is another, not when others come beside it.
    /// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn images_are_asked_for_again_when_an_item_comes_or_moves() {
        let of = |all: &[(&str, &str)]| -> Vec<(String, String)> {
            (all.iter())
                .map(|(id, f)| (id.to_string(), f.to_string()))
                .collect()
        };
        let a = of(&[("a", "x.md")]);
        let both = of(&[("a", "x.md"), ("b", "x.md")]);
        assert_eq!(come(&a, &both), of(&[("b", "x.md")]));
        assert!(come(&both, &a).is_empty());
        assert_eq!(come(&[], &a), a, "chosen again");
        let moved = of(&[("a", "sub/x.md"), ("b", "x.md")]);
        assert_eq!(come(&both, &moved), of(&[("a", "sub/x.md")]));
    }
}
