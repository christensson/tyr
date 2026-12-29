//! The user's pinned items (ADR 0032): the list the store keeps, the section above the
//! tree that shows it, and `p`, which pins or unpins the focused item. The list is the
//! core's (`pins`, `pin`, `unpin`), kept in the user's state directory, not here: every
//! window and the terminal UI show the same one.

use std::cell::{Cell, RefCell};

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use tyr_core::api::pins::{Pin, PinResult, PinsResult};
use wasm_bindgen::JsCast;

use crate::icons::{Icon, icon};
use crate::latest::{Latest, Question};
use crate::panes::{Pane, Share};
use crate::state::{Index, Persp, Route, Wait, saved, store};

/// The pins of a project as the core last gave them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pinned {
    /// The project they are of: another project's are not shown.
    pub project: String,
    pub pins: Vec<Pin>,
    /// Why the list may be incomplete or will not change, or that it is long.
    pub note: Option<String>,
}

/// Where a pin is.
#[derive(Debug, Clone, PartialEq)]
pub enum At {
    /// An item of this project.
    Here,
    /// A document of this project, by its path.
    Doc,
    /// An item of another project, by its id.
    Other(String),
    /// A document of another project, by its path.
    OtherDoc(String),
    /// No longer in the project: named as it was when last pinned.
    Gone,
    /// In another project that is not available now.
    Unavailable,
}

/// A pin as a row shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PinRow {
    /// What names it to `pin` and `unpin`: the id (`PROJECT:ID` for another project's
    /// item), a document's path.
    pub reference: String,
    /// Its name shown: the key (else the short id), `PROJECT:KEY`, a document's path.
    pub name: String,
    /// What an address names it by: the key, else the id.
    pub item: String,
    pub id: String,
    pub title: String,
    pub ty: String,
    pub status: Option<String>,
    pub file: String,
    pub line: usize,
    pub obsolete: bool,
    pub at: At,
}

impl PinRow {
    /// What names it to `unpin`: the whole id (one no longer there too), a document's
    /// path (`PROJECT:path` another project's).
    pub fn unpin_ref(&self) -> String {
        if self.ty == tyr_core::model::DOC_TYPE {
            return self.reference.clone();
        }
        match self.at {
            At::Doc => self.file.clone(),
            // A document no longer there: by its path, as kept.
            At::Gone if self.reference == self.file && !self.file.is_empty() => self.file.clone(),
            _ => self.id.clone(),
        }
    }

    /// Its tooltip: the title, then the type, status and place.
    pub fn tooltip(&self) -> String {
        let place = match self.line {
            0 => self.file.clone(),
            n => format!("{}:{n}", self.file),
        };
        let about: Vec<&str> = [self.ty.as_str(), self.status.as_deref().unwrap_or("")]
            .into_iter()
            .chain([place.as_str()])
            .filter(|s| !s.is_empty())
            .collect();
        match self.at {
            At::Gone => format!("{}: no longer in the project; × unpins it", self.name),
            At::Unavailable => format!("{}: its project is not available now", self.name),
            _ => format!("{}\n{}", self.title, about.join(" · ")),
        }
    }
}

/// The pins as rows: this project's items named and titled as the index has them (the
/// core's words are of when the pins were read); an item the index lacks, once it holds
/// the project (`loaded`), is gone.
pub fn rows(pins: &[Pin], index: &Index, loaded: bool) -> Vec<PinRow> {
    pins.iter()
        .map(|p| {
            let s = &p.item;
            let own = (s.key.clone())
                .or_else(|| (!s.short_id.is_empty()).then(|| s.short_id.clone()))
                .unwrap_or_else(|| s.id.chars().take(8).collect());
            let mut row = PinRow {
                reference: s.id.clone(),
                name: own.clone(),
                item: s.key.clone().unwrap_or_else(|| s.id.clone()),
                id: s.id.clone(),
                title: s.title.clone(),
                ty: s.item_type.clone(),
                status: None,
                file: s.file.clone(),
                line: s.line,
                obsolete: s.obsolete,
                at: At::Here,
            };
            if p.doc {
                row.reference = p.name();
                row.name = p.name();
                row.item = s.file.clone();
                row.ty = tyr_core::model::DOC_TYPE.into();
                row.at = match (&s.project, p.gone, p.unavailable) {
                    (_, _, true) => At::Unavailable,
                    (_, true, _) => At::Gone,
                    (Some(project), ..) => At::OtherDoc(project.clone()),
                    (None, ..) => At::Doc,
                };
                return row;
            }
            if let Some(project) = &s.project {
                row.reference = format!("{project}:{}", s.id);
                row.name = format!("{project}:{own}");
                row.at = match (p.gone, p.unavailable) {
                    (_, true) => At::Unavailable,
                    (true, _) => At::Gone,
                    _ => At::Other(project.clone()),
                };
                return row;
            }
            match index.find(&s.id).filter(|r| r.id == s.id) {
                Some(r) => {
                    row.name = r.name();
                    row.item = r.key.clone().unwrap_or_else(|| r.id.clone());
                    row.title = r.title();
                    row.ty = r.ty.clone();
                    row.status = r.status.clone();
                    row.file = r.file.clone();
                    row.line = r.line;
                    row.obsolete = r.obsolete;
                }
                None if loaded || p.gone => row.at = At::Gone,
                None => {}
            }
            row
        })
        .collect()
}

/// Where a pin dragged from `from` lands, as the place in the list `pin`'s `at` counts
/// from 0, dropped before (or `after`) the row at `over`; `None` when it stays.
pub fn drop_at(from: usize, over: usize, after: bool) -> Option<usize> {
    let to = over + usize::from(after);
    // Its own place is taken out first: those after it move up one.
    let to = if from < to { to - 1 } else { to };
    (to != from).then_some(to)
}

/// The rows of the project shown (tracked).
fn shown() -> Vec<PinRow> {
    let s = store();
    let project = s.route.with(|r| r.project.clone());
    let loaded = s.reading.with(|w| *w == Wait::Done) && s.index_here();
    s.pins.with(|p| {
        if p.project != project {
            return Vec::new();
        }
        s.index.with(|i| rows(&p.pins, i, loaded))
    })
}

/// The pin rows now (tracked), for the palette and the rail.
pub fn current() -> Vec<PinRow> {
    shown()
}

/// Which list of pins is the newest: the server's when they change, a write's answer or
/// one that was read.
#[derive(Default)]
struct Order {
    /// The lists read.
    reads: Latest,
    /// The writes made.
    writes: Cell<u64>,
    /// The project last read.
    of: RefCell<String>,
}

impl Order {
    /// A write begins: its number, for [`Order::answered`].
    fn writes(&self) -> u64 {
        self.writes.set(self.writes.get() + 1);
        self.writes.get()
    }

    /// Whether the list that write `n` answered is the newest: an answer overtaken by a later
    /// write (J J quickly) would put back an order already left. A list asked for before is
    /// then outdated.
    fn answered(&self, n: u64) -> bool {
        let newest = self.writes.get() == n;
        if newest {
            self.reads.forget();
        }
        newest
    }

    /// The pins of `project` are read. Another project's than before: what the server sent
    /// for it meanwhile was not kept, so the answer to a write made there earlier is older.
    fn reads(&self, project: &str) {
        if *self.of.borrow() != project {
            self.of.replace(project.to_string());
            self.writes();
        }
    }

    /// The server sent a list, as it does after every change and in their order: a list on
    /// its way is of before, or the server sends it too.
    fn told(&self) {
        self.reads.forget();
        self.writes();
    }
}

thread_local! {
    static ORDER: Order = Order::default();
}

/// Read the pins of the project shown.
pub fn read() {
    let project = store().project();
    ORDER.with(|o| o.reads(&project));
    let of = project.clone();
    let question =
        Question::new(
            async move { crate::api::op_as::<PinsResult>(&project, "pins", json!({})).await },
        );
    let reads = ORDER.with(|o| o.reads.clone());
    reads.ask(0, question, move |r| {
        if let Ok((list, _)) = r {
            set(of, list);
        }
    });
}

/// The server says that the pins of the project shown changed.
pub fn told(project: String, list: PinsResult) {
    ORDER.with(Order::told);
    set(project, list);
}

/// Keep `list` as the pins of `project`, when it is the one shown.
fn set(project: String, list: PinsResult) {
    let s = store();
    if s.project() != project {
        return;
    }
    let new = Pinned {
        project,
        pins: list.pins,
        note: list.note,
    };
    if s.pins.with_untracked(|p| *p != new) {
        s.pins.set(new);
    }
}

/// A pin's place, for its link and a click: this project's item (as a tree row goes
/// there), a document in Document, another project's item in its project; none for a
/// pin not there.
pub fn route(r: &PinRow) -> Option<Route> {
    let s = store();
    match &r.at {
        At::Here => Some(s.focus_route(&r.item)),
        At::Doc => {
            let mut to = s.route.get_untracked();
            to.persp = Persp::Document;
            to.file = Some(r.file.clone());
            // Its first item, as the palette's documents.
            let first = s.index.with_untracked(|i| {
                (i.rows.iter())
                    .filter(|x| x.file == r.file)
                    .min_by_key(|x| x.line)
                    .map(crate::state::Row::name)
            });
            to.item = first.or(to.item);
            Some(to)
        }
        At::Other(p) => (s.served_ids().contains(p)).then(|| crate::shell::other_route(p, &r.item)),
        // Another project's document: in Document there.
        At::OtherDoc(p) => (s.served_ids().contains(p)).then(|| {
            let mut to = crate::shell::other_route(p, &r.item);
            to.persp = Persp::Document;
            to.item = None;
            to.file = Some(r.file.clone());
            to
        }),
        At::Gone | At::Unavailable => None,
    }
}

/// Go to a pin, as a click on its tree row goes to its item: the view shows it, and the
/// tree and lists scroll to it.
pub fn go(r: &PinRow) {
    let s = store();
    match (&r.at, route(r)) {
        (At::Here, _) => {
            s.focus(&r.item);
            crate::shell::scroll_to_focus();
        }
        (_, Some(to)) => {
            s.go(to);
            crate::shell::scroll_to_focus();
        }
        (At::Other(_) | At::OtherDoc(_), None) => {
            s.toast(format!("{}: its project is not served here", r.name), false)
        }
        (At::Unavailable, _) => s.toast(
            format!("{}: its project is not available now", r.name),
            false,
        ),
        _ => s.toast(
            format!("{} is no longer in the project: × unpins it", r.name),
            false,
        ),
    }
}

/// Names in a notice: up to three, else how many.
fn names(v: &[String]) -> String {
    match v.len() {
        0..=3 => v.join(", "),
        n => format!("{n} items"),
    }
}

/// What a write's notice says: what changed, how many are pinned, and the core's note.
/// `op` is `pin` or `unpin`; `moved` a pin moved in the list.
pub fn said(r: &PinResult, op: &str, moved: bool) -> String {
    let n = r.list.pins.len();
    let mut what = Vec::new();
    if !r.pinned.is_empty() {
        let verb = if moved { "Moved" } else { "Pinned" };
        what.push(format!("{verb} {}", names(&r.pinned)));
    }
    if !r.unpinned.is_empty() {
        what.push(format!("Unpinned {}", names(&r.unpinned)));
    }
    if !r.unchanged.is_empty() {
        let left = if op == "pin" {
            "already pinned"
        } else {
            "not pinned"
        };
        what.push(format!("{left} {}", names(&r.unchanged)));
    }
    let mut what = what.join("; ");
    if let Some(c) = what.get(..1) {
        what = c.to_uppercase() + &what[1..];
    }
    match &r.list.note {
        Some(note) => format!("{what} ({n} pinned): {note}"),
        None => format!("{what} ({n} pinned)"),
    }
}

/// Run `pin` or `unpin` with `args` in the project shown; see [`write_in`].
pub fn write(op: &'static str, args: serde_json::Value, moved: bool) {
    write_in(store().project(), op, args, moved);
}

/// Run `pin` or `unpin` with `args` in `project`; the list is kept as the answer gives it
/// (when it is the project shown), and a notice says what changed (none for a move,
/// which the list shows).
pub fn write_in(project: String, op: &'static str, args: serde_json::Value, moved: bool) {
    let s = store();
    let n = ORDER.with(Order::writes);
    spawn_local(async move {
        match crate::api::op_as::<PinResult>(&project, op, args).await {
            Ok((r, _)) => {
                let text = said(&r, op, moved);
                let note = r.list.note.is_some();
                // Another project's list, which is not shown, outdates none read here.
                if s.project() == project && ORDER.with(|o| o.answered(n)) {
                    set(project, r.list);
                }
                if !moved || note {
                    s.toast(text, false);
                }
            }
            Err(e) => {
                s.toast(e.message, true);
                // What is shown may be ahead of the file: read it again.
                read();
            }
        }
    });
}

/// Move pin `from` to place `to` (from 0): at once here, then by `pin` with `at`.
pub fn move_to(from: usize, to: usize) {
    let s = store();
    let Some(row) = shown_untracked().get(from).cloned() else {
        return;
    };
    if matches!(row.at, At::Gone | At::Unavailable) {
        s.toast(
            format!("{} cannot be moved: it is not here now", row.name),
            false,
        );
        return;
    }
    let reference = row.reference;
    s.pins.update(|p| {
        if from < p.pins.len() {
            let x = p.pins.remove(from);
            let to = to.min(p.pins.len());
            p.pins.insert(to, x);
        }
    });
    write("pin", json!({"items": [reference], "at": to + 1}), true);
}

fn shown_untracked() -> Vec<PinRow> {
    untrack(shown)
}

/// What `p` pins or unpins: the focused item, else in Document the document shown; its
/// reference, its name and whether it is pinned.
fn target() -> Option<(String, String, bool)> {
    let s = store();
    let (item, persp, file) = s
        .route
        .with_untracked(|r| (r.item.clone(), r.persp, r.file.clone()));
    let pins = shown_untracked();
    if let Some(i) = item {
        let own = (s.index).with_untracked(|x| x.find(&i).map(|r| (r.id.clone(), r.name())));
        // Another project's, by whichever name: the pin of an item here with its id is not its.
        let there = || {
            let [p, key, id] = untrack(|| crate::shell::of_another(&i))?;
            Some((format!("{p}:{id}"), key))
        };
        if let Some((id, name)) = own.or_else(there) {
            let pinned = pins.iter().any(|p| p.reference == id);
            return Some((id, name, pinned));
        }
        let pinned = pins.iter().any(|p| by_id(p, &i));
        return Some((i.clone(), i, pinned));
    }
    let f = file.filter(|_| persp == Persp::Document)?;
    let pinned = pins.iter().any(|p| p.at == At::Doc && p.file == f);
    Some((f.clone(), f, pinned))
}

/// Whether the pin `p` is of the item `id`: of this project or of another shown here (an
/// external project's item in the Log), by its id, or by `PROJECT:ID` of that one alone. Only
/// for a name that is no item's of this project, which may have that id too.
fn by_id(p: &PinRow, id: &str) -> bool {
    p.ty != tyr_core::model::DOC_TYPE && !id.is_empty() && (p.id == id || p.reference == id)
}

/// Whether item `id` (`PROJECT:ID` another project's; or, for a document, the file `doc`) is
/// pinned (tracked).
pub fn is_pinned(id: &str, doc: Option<&str>) -> bool {
    shown().iter().any(|p| match doc {
        Some(f) => p.at == At::Doc && p.file == f,
        None => p.reference == id,
    })
}

/// The item pane's toggle: pin item `id` (named as for [`is_pinned`]; a document by its path, `doc`), or unpin it.
pub fn toggle(id: &str, doc: Option<&str>) {
    let pinned = untrack(|| is_pinned(id, doc));
    let reference = doc.unwrap_or(id);
    let op = if pinned { "unpin" } else { "pin" };
    write(op, json!({ "items": [reference] }), false);
}

/// Pin `items` (ids, keys, documents' paths) of `project` in their order: Search's chosen
/// items, a request's places.
pub fn pin_all(project: String, items: Vec<String>) {
    if items.is_empty() {
        store().toast("Nothing here names an item or a document to pin", false);
        return;
    }
    write_in(project, "pin", json!({ "items": items }), false);
}

/// "Read together in Search": the pinned items of this project as a query, every one
/// chosen, read one under the other.
pub fn read_together() {
    let s = store();
    let all = shown_untracked();
    let ids: Vec<String> = (all.iter())
        .filter(|p| p.at == At::Here)
        .map(|p| p.id.clone())
        .collect();
    if ids.is_empty() {
        s.toast("No pinned item of this project to read", false);
        return;
    }
    // Documents and other projects' items are not in this project's Search.
    let left = all.len() - ids.len();
    if left > 0 {
        s.toast(
            format!(
                "{} left out: documents, other projects' items and those no longer here",
                crate::shell::counted(left, "pin", "pins")
            ),
            false,
        );
    }
    let q = crate::search::id_query(&ids);
    let st = s.search;
    st.text.set(q.clone());
    st.forced.set(None);
    let mut r = s.route.get_untracked();
    r.persp = Persp::Search;
    r.q = Some(q);
    s.go(r);
    crate::search::run();
    st.selected.set(ids.into_iter().collect());
}

/// `p`: pin the focused item (in Document without one, the document), or unpin it.
pub fn toggle_focused() {
    match target() {
        Some((reference, _, true)) => write("unpin", json!({"items": [reference]}), false),
        Some((reference, _, false)) => write("pin", json!({"items": [reference]}), false),
        None => store().toast(
            "Nothing to pin here: focus an item, or open a document",
            false,
        ),
    }
}

/// Whether the keys are on a pinned row.
fn keys_in_list() -> bool {
    crate::keyboard::is_in(".pins-list")
}

/// Focus the link of the pin `reference` once the rows are drawn again.
fn focus_row(reference: String) {
    let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
        let Ok(Some(list)) = web_sys::window()
            .and_then(|w| w.document())
            .map_or(Ok(None), |d| d.query_selector(".pins-list"))
        else {
            return;
        };
        let Ok(links) = list.query_selector_all("a[data-pin]") else {
            return;
        };
        for i in 0..links.length() {
            if let Some(e) = links
                .item(i)
                .and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
                && e.get_attribute("data-pin").as_deref() == Some(reference.as_str())
            {
                if !e.matches(":focus").unwrap_or(false) {
                    crate::keyboard::give(&e);
                }
                return;
            }
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(cb.unchecked_ref(), 0);
    }
}

/// The closed navigator's rail: a pin with the count, which opens the navigator as a
/// drawer, where the pins are.
pub fn rail_count() -> AnyView {
    let s = store();
    let n = crate::effects::memo(move || shown().len());
    part(move || {
        let n = n.get();
        (n > 0).then(|| {
            let label = crate::shell::counted(n, "pinned item", "pinned items");
            view! {
                <button class="rail-pins" title=format!("{label}: open the tree") aria-label=format!("{label}: open the tree")
                    on:click=move |_| {
                        s.panes.drawer.set(Some(Pane::Nav));
                        focus_row_or_head();
                    }>
                    {icon(Icon::Pin)}<span class="rail-count">{n}</span>
                </button>
            }
        })
    })
}

/// The keyboard to the pins' tab stop, once drawn, else to their head.
fn focus_row_or_head() {
    crate::keyboard::to(&[".pins-list a[tabindex=\"0\"]", ".pins-toggle"]);
}

/// Whether the section is unfolded: kept in `tyr-open-pins`.
const OPEN_KEY: &str = "tyr-open-pins";

/// The pinned items at the top of the navigator, above the tree; absent while none is
/// pinned. Its header folds it (kept) and has a menu; its rows go where a tree row goes,
/// move by their grip or `J` `K`, and unpin with × or Delete. A separator under it sets
/// the most of the navigator's height it takes.
#[component]
pub fn PinnedSection() -> impl IntoView {
    let s = store();
    let rows = crate::effects::memo(shown);
    let any = crate::effects::memo(move || rows.with(|r| !r.is_empty()));
    let open = RwSignal::new(saved(OPEN_KEY).as_deref() != Some("0"));
    let menu = RwSignal::new(false);
    let asking = RwSignal::new(false);
    // The keyboard's row (the tab stop), else the focused item's, else the first.
    let cursor = RwSignal::new(None::<String>);
    let drag = StoredValue::new(None::<usize>);
    let drop = RwSignal::new(None::<(usize, bool)>);
    let focus_id = crate::effects::memo(move || {
        s.route
            .with(|r| r.item.clone())
            .and_then(|i| s.index.with(|x| x.find(&i).map(|r| r.id.clone())))
    });
    let fold = move |_| {
        open.update(|o| *o = !*o);
        crate::state::save(OPEN_KEY, if open.get_untracked() { "1" } else { "0" });
    };
    let close_menu = move || {
        menu.set(false);
        asking.set(false);
    };
    // A press outside closes the menu (a click does not focus a button everywhere).
    let h = window_event_listener(leptos::ev::pointerdown, move |ev| {
        if menu.get_untracked()
            && ev
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_none_or(|e| e.closest(".pins-menu-at").ok().flatten().is_none())
        {
            close_menu();
        }
    });
    std::mem::forget(h);
    let menu_view = move || {
        menu.get().then(|| {
            let n = rows.with(Vec::len);
            view! {
                <div class="pins-menu" role="menu" aria-label="Pinned items">
                    {part(move || if asking.get() {
                        view! {
                            <p class="pins-ask">{format!("Unpin all {n}?")}</p>
                            <div class="pins-ask-row">
                                <button class="sm danger" role="menuitem" on:click=move |_| { close_menu(); write("unpin", json!({"all": true}), false); }>"Unpin all"</button>
                                <button class="sm pins-cancel" role="menuitem" on:click=move |_| asking.set(false)>"Cancel"</button>
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <button class="ghost sm" role="menuitem" on:click=move |_| { close_menu(); read_together(); }>{icon(Icon::Search)}"Read together in Search"</button>
                            <button class="ghost sm" role="menuitem" on:click=move |_| { asking.set(true); crate::keyboard::to(&[".pins-cancel"]); }>{icon(Icon::Unpin)}"Unpin all…"</button>
                        }.into_any()
                    })}
                </div>
            }
        })
    };
    let row_view = move |k: usize, r: PinRow, n: usize, tab: bool, focused: bool| {
        let r2 = r.clone();
        let r3 = r.clone();
        let unpin_ref = r.unpin_ref();
        let reference = r.reference.clone();
        let reference2 = r.reference.clone();
        let has_href = route(&r).is_some();
        let href = route(&r).map(|t| t.url());
        let gone = matches!(r.at, At::Gone | At::Unavailable);
        let why = match r.at {
            At::Gone => Some("— no longer in the project"),
            At::Unavailable => Some("— its project is not available"),
            _ => None,
        };
        let line = move |after: bool| move || drop.with(|d| *d == Some((k, after)));
        let marks = (r.at == At::Here).then(|| crate::shell::marks(&r.id));
        let name = r.name.clone();
        let unpin_label = format!("Unpin {name}");
        view! {
            <li class="row pin" class:focused=focused class:obsolete=r.obsolete class:gone=gone
                class:drop-before=line(false) class:drop-after=line(true)
                on:dragover=move |ev: web_sys::DragEvent| {
                    let Some(from) = drag.get_value() else { return };
                    let after = ev.current_target()
                        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                        .map(|e| { let b = e.get_bounding_client_rect(); f64::from(ev.client_y()) > b.top() + b.height() / 2.0 })
                        .unwrap_or(false);
                    if drop_at(from, k, after).is_some() {
                        ev.prevent_default();
                        if drop.with_untracked(|d| *d != Some((k, after))) { drop.set(Some((k, after))); }
                    } else if drop.with_untracked(Option::is_some) {
                        drop.set(None);
                    }
                }
                on:drop=move |ev: web_sys::DragEvent| {
                    ev.prevent_default();
                    let (Some(from), Some((over, after))) = (drag.get_value(), drop.get_untracked()) else { return };
                    drag.set_value(None);
                    drop.set(None);
                    if let Some(to) = drop_at(from, over, after) { move_to(from, to); }
                }>
                <span class="pin-grip" draggable=(!gone).then_some("true") title="Drag to move (or J K)" aria-hidden="true"
                    on:dragstart=move |ev: web_sys::DragEvent| {
                        if let Some(dt) = ev.data_transfer() {
                            let _ = dt.set_data("text/plain", "tyr-pin");
                            dt.set_effect_allowed("move");
                        }
                        drag.set_value(Some(k));
                    }
                    on:dragend=move |_| { drag.set_value(None); drop.set(None); }>
                    {icon(Icon::Grip)}
                </span>
                <a class="pin-link" href=href data-pin=reference.clone() tabindex=if tab { "0" } else { "-1" }
                    title=r.tooltip()
                    on:focus=move |_| cursor.set(Some(reference2.clone()))
                    on:click=move |ev: web_sys::MouseEvent| {
                        if crate::shell::opens_elsewhere(&ev) && !gone { return; }
                        ev.prevent_default();
                        go(&r2);
                    }
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        let key = ev.key();
                        let step = |to: usize| {
                            if let Some(x) = untrack(move || rows.with(|rs| rs.get(to).map(|x| x.reference.clone()))) { focus_row(x); }
                        };
                        match key.as_str() {
                            "ArrowDown" | "j" => step((k + 1).min(n - 1)),
                            "ArrowUp" | "k" => step(k.saturating_sub(1)),
                            "Home" => step(0),
                            "End" => step(n - 1),
                            "J" if k + 1 < n => move_to(k, k + 1),
                            "K" if k > 0 => move_to(k, k - 1),
                            "J" | "K" => {}
                            // As in the terminal UI's list: p or Delete unpins the row.
                            "Delete" | "Backspace" | "p" => {
                                // The next row (else the one before) keeps the keys.
                                let next = untrack(move || rows.with(|rs| rs.get(k + 1).or_else(|| k.checked_sub(1).and_then(|p| rs.get(p))).map(|x| x.reference.clone())));
                                cursor.set(next);
                                write("unpin", json!({"items": [r3.unpin_ref()]}), false);
                            }
                            // A row with no address: Enter says why it goes nowhere.
                            "Enter" if !has_href => go(&r3),
                            _ => return,
                        }
                        ev.prevent_default();
                        ev.stop_propagation();
                    }>
                    {matches!(r.at, At::Doc | At::OtherDoc(_)).then(|| icon(Icon::File))}
                    {if matches!(r.at, At::Doc | At::OtherDoc(_)) {
                        view! { <span class="title path"><bdi>{r.name.clone()}</bdi></span> }.into_any()
                    } else {
                        view! {
                            <span class="key">{r.name.clone()}</span>
                            <span class="title">{why.map_or_else(|| r.title.clone(), str::to_string)}</span>
                        }.into_any()
                    }}
                    {marks}
                </a>
                <button class="x icon xs" title=unpin_label.clone() aria-label=unpin_label
                    on:click=move |ev| { ev.stop_propagation(); write("unpin", json!({"items": [unpin_ref.clone()]}), false); }>
                    {icon(Icon::X)}
                </button>
            </li>
        }
    };
    move || {
        any.get().then(|| view! {
            <section class="pins" id="pins" aria-label="Pinned items" class:folded=move || !open.get()>
                <div class="pins-head">
                    <button class="pins-toggle" aria-expanded=move || open.get().to_string() aria-controls="pins-list"
                        title=move || if open.get() { "Fold the pinned items" } else { "Unfold the pinned items" }
                        on:click=fold>
                        {part(move || icon(if open.get() { Icon::ChevronDown } else { Icon::ChevronRight }))}
                        <span>"Pinned"</span>
                        <span class="pins-count">{part(move || rows.with(Vec::len))}</span>
                    </button>
                    <div class="pins-menu-at"
                        on:focusout=move |ev: web_sys::FocusEvent| {
                            let inside = ev.related_target()
                                .and_then(|t| t.dyn_into::<web_sys::Node>().ok())
                                .zip(ev.current_target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()))
                                .is_some_and(|(t, me)| me.contains(Some(&t)));
                            if !inside { close_menu(); }
                        }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            if ev.key() == "Escape" && menu.get_untracked() {
                                ev.stop_propagation();
                                close_menu();
                            }
                        }>
                        <button class="icon sm ghost" aria-haspopup="menu" aria-expanded=move || menu.get().to_string()
                            title="More for the pinned items" aria-label="More for the pinned items"
                            on:click=move |_| { let m = !menu.get_untracked(); close_menu(); menu.set(m); if m { crate::keyboard::to(&[".pins-menu button"]); } }>
                            {icon(Icon::Ellipsis)}
                        </button>
                        {part(menu_view)}
                    </div>
                </div>
                <Show when=move || open.get()>
                    <ul class="pins-list" id="pins-list" aria-label="Pinned items">
                        {part(move || {
                            let all = rows.get();
                            let n = all.len();
                            let f = focus_id.get();
                            let cur = cursor.get();
                            // Drawn again with the keys on a row: they stay on the tab stop.
                            let refocus = keys_in_list();
                            // The tab stop: the keyboard's row, else the focused item's, else the first.
                            let tab = cur.as_ref().and_then(|c| all.iter().position(|r| r.reference == *c))
                                .or_else(|| all.iter().position(|r| r.at == At::Here && Some(&r.id) == f.as_ref()))
                                .unwrap_or(0);
                            if refocus && let Some(t) = all.get(tab) { focus_row(t.reference.clone()); }
                            all.into_iter().enumerate().map(|(k, r)| {
                                let focused = r.at == At::Here && Some(&r.id) == f.as_ref();
                                row_view(k, r, n, k == tab, focused)
                            }).collect_view()
                        })}
                    </ul>
                </Show>
            </section>
            {part(move || open.get().then(|| view! { <crate::panes::ShareSplitter which=Share::Pins/> }))}
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Row;
    use tyr_core::api::ItemSummary;

    fn pin(id: &str, key: &str, project: Option<&str>) -> Pin {
        Pin {
            item: ItemSummary {
                id: id.into(),
                short_id: id[..8].into(),
                key: Some(key.into()),
                item_type: "req".into(),
                title: format!("{key} as pinned"),
                file: "old.md".into(),
                line: 3,
                end_line: 0,
                obsolete: false,
                project: project.map(str::to_string),
            },
            doc: false,
            gone: false,
            unavailable: false,
        }
    }

    /// <tyr-item id="6b8f2c4e-3d71-4a9e-b5f0-8e2d1c7a9b34" type="unittest">
    /// A pinned item of the project takes its key, title and place from the index; one the
    /// index lacks once it holds the project is gone; another project's item is named
    /// PROJECT:KEY and pinned by PROJECT:ID; a document by its path.
    /// <tyr-link type="verifies" target="44c909e4-ecc2-4993-b474-429a81e5337d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pins_are_named_as_the_index_has_them() {
        let a = "aaaaaaaa-0000-4000-8000-000000000001";
        let b = "bbbbbbbb-0000-4000-8000-000000000002";
        let c = "cccccccc-0000-4000-8000-000000000003";
        let mut renamed = Row::test(a, "SW-9", "new.md", 7, &[]);
        renamed.title = Some("Now so".into());
        renamed.status = Some("draft".into());
        let index = Index::new(vec![renamed], Default::default(), 1);
        let mut doc = pin(c, "x", None);
        doc.doc = true;
        doc.item.key = None;
        doc.item.file = "docs/guide.md".into();
        let pins = [
            pin(a, "SW-1", None),
            pin(b, "SW-2", None),
            pin(c, "REG-1", Some("regs")),
            doc,
        ];
        let r = rows(&pins, &index, true);
        assert_eq!(
            (r[0].name.as_str(), r[0].title.as_str()),
            ("SW-9", "Now so")
        );
        assert_eq!(
            (r[0].file.as_str(), r[0].line, r[0].at.clone()),
            ("new.md", 7, At::Here)
        );
        assert_eq!(r[0].tooltip(), "Now so\nreq · draft · new.md:7");
        assert_eq!((r[0].reference.as_str(), r[0].item.as_str()), (a, "SW-9"));
        assert_eq!((r[1].name.as_str(), r[1].at.clone()), ("SW-2", At::Gone));
        assert!(r[1].tooltip().contains("no longer in the project"));
        // Until the index holds the project, the core's words stand.
        assert_eq!(rows(&pins, &index, false)[1].at, At::Here);
        assert_eq!(r[2].name, "regs:REG-1");
        assert_eq!(r[2].reference, format!("regs:{c}"));
        assert_eq!(r[2].at, At::Other("regs".into()));
        assert_eq!(
            (r[3].name.as_str(), r[3].reference.as_str()),
            ("docs/guide.md", "docs/guide.md")
        );
        assert_eq!(r[3].at, At::Doc);
        let mut off = pins[2].clone();
        off.unavailable = true;
        assert_eq!(rows(&[off], &index, true)[0].at, At::Unavailable);
    }

    /// <tyr-item id="1dc07113-bf03-4d96-9899-11b88e1b84a9" type="unittest">
    /// Another project's document is named and unpinned as PROJECT:path and goes to that
    /// project; another project's item shown here (the Log's item pane) counts as pinned
    /// by its id, a document by id never.
    /// <tyr-link type="verifies" target="44c909e4-ecc2-4993-b474-429a81e5337d"></tyr-link>
    /// <tyr-link type="verifies" target="4024fe83-ca04-46b5-977c-e57a6d4ba31e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn other_projects_pins_are_found() {
        let c = "cccccccc-0000-4000-8000-000000000003";
        let index = Index::new(vec![], Default::default(), 1);
        let mut doc = pin("requirements/customer.md", "x", Some("tyr/cus"));
        doc.doc = true;
        doc.item.key = None;
        doc.item.item_type = tyr_core::model::DOC_TYPE.into();
        doc.item.file = "requirements/customer.md".into();
        let r = rows(&[pin(c, "CUS-1", Some("tyr/cus")), doc], &index, true);
        assert_eq!(r[0].at, At::Other("tyr/cus".into()));
        assert!(by_id(&r[0], c) && by_id(&r[0], &format!("tyr/cus:{c}")));
        assert!(!by_id(&r[0], &format!("tyr/other:{c}")));
        assert!(!by_id(&r[0], ""));
        let name = "tyr/cus:requirements/customer.md";
        assert_eq!(
            (r[1].name.as_str(), r[1].unpin_ref()),
            (name, name.to_string())
        );
        assert_eq!(r[1].at, At::OtherDoc("tyr/cus".into()));
        assert!(!by_id(&r[1], "requirements/customer.md"));
        let mut gone = r[1].clone();
        gone.at = At::Gone;
        assert_eq!(gone.unpin_ref(), name);
    }

    /// <tyr-item id="0f4d8e2a-7c19-4b63-a5e1-2d9c6b8f3a70" type="unittest">
    /// A pin dropped before or after another row lands at the place `pin`'s `at` names
    /// (its own place taken out first), and nowhere when dropped beside itself; the most
    /// of the navigator's height the pins take is kept in tyr-h-pins, 30 % at first,
    /// 10–50 %, given to the CSS's max-height, and the section has its separator.
    /// <tyr-link type="verifies" target="44c909e4-ecc2-4993-b474-429a81e5337d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pins_move_and_take_a_share() {
        // Down: before the row two below is one place down.
        assert_eq!(drop_at(0, 2, false), Some(1));
        assert_eq!(drop_at(0, 2, true), Some(2));
        assert_eq!(drop_at(3, 0, false), Some(0));
        assert_eq!(drop_at(3, 1, true), Some(2));
        assert_eq!(drop_at(2, 2, false), None);
        assert_eq!(drop_at(2, 2, true), None);
        assert_eq!(drop_at(2, 1, true), None);
        assert_eq!(drop_at(2, 3, false), None);
        assert_eq!(Share::Pins.spec(), ("tyr-h-pins", 30, 10, 50));
        assert!(!Share::Pins.across());
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".pins").contains("max-height: var(--pins-share, 30%)"));
        assert!(rule(".pins .row").contains("height: 28px"));
        assert!(rule(".pins-head").contains("height: 28px"));
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("--pins-share: {pins}%"));
        let code = include_str!("pins.rs");
        assert!(code.contains("<crate::panes::ShareSplitter which=Share::Pins/>"));
        assert!(code.contains("const OPEN_KEY: &str = \"tyr-open-pins\";"));
    }

    /// <tyr-item id="f82fcb3e-065e-414a-9f77-ca6c2208065d" type="unittest">
    /// A pin's notice names what was pinned (up to three, else how many), what was pinned
    /// already, the count and the core's note; the item pane has a pressed toggle, Search
    /// pins its chosen items, a request card pins its places, and Read together searches
    /// for the pins with every one chosen.
    /// <tyr-link type="verifies" target="4024fe83-ca04-46b5-977c-e57a6d4ba31e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pinning_from_elsewhere_says_what_it_did() {
        let list = |n: usize, note: Option<&str>| PinsResult {
            pins: (0..n)
                .map(|k| pin(&format!("{k:08}-0000-4000-8000-000000000000"), "K", None))
                .collect(),
            file: String::new(),
            opened: None,
            note: note.map(str::to_string),
        };
        let r = |pinned: &[&str], unchanged: &[&str], n, note| PinResult {
            pinned: pinned.iter().map(|s| s.to_string()).collect(),
            unpinned: Vec::new(),
            unchanged: unchanged.iter().map(|s| s.to_string()).collect(),
            list: list(n, note),
        };
        assert_eq!(
            said(&r(&["SW-3"], &[], 4, None), "pin", false),
            "Pinned SW-3 (4 pinned)"
        );
        assert_eq!(
            said(&r(&["A", "B"], &["C"], 6, None), "pin", false),
            "Pinned A, B; already pinned C (6 pinned)"
        );
        assert_eq!(
            said(&r(&["A", "B", "C", "D"], &[], 9, None), "pin", false),
            "Pinned 4 items (9 pinned)"
        );
        assert_eq!(
            said(&r(&[], &["C"], 3, None), "pin", false),
            "Already pinned C (3 pinned)"
        );
        let many = said(
            &r(
                &["X"],
                &[],
                101,
                Some("101 pinned; a list this long is hard to use"),
            ),
            "pin",
            false,
        );
        assert!(
            many.starts_with("Pinned X (101 pinned): 101 pinned"),
            "{many}"
        );
        let unpinned = PinResult {
            unpinned: vec!["SW-3".into()],
            ..r(&[], &[], 3, None)
        };
        assert_eq!(said(&unpinned, "unpin", false), "Unpinned SW-3 (3 pinned)");
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("aria-pressed=move || pinned.get().to_string()"));
        assert!(shell.contains("if pinned.get() { \"Unpin (p)\" } else { \"Pin (p)\" }"));
        assert!(shell.contains("filter_map(|t| t.place.pin_ref())"));
        assert!(shell.contains("\"Pin these\""));
        let search = include_str!("search.rs");
        assert!(search.contains("crate::pins::pin_all(store().project(), chosen_in_order())"));
        assert!(search.contains("\"Pin chosen\""));
        let code = include_str!("pins.rs");
        assert!(code.contains("let q = crate::search::id_query(&ids);"));
        assert!(code.contains("st.selected.set(ids.into_iter().collect());"));
    }

    /// <tyr-item id="1e24b2fa-d7bb-4ffe-9421-a770d94f6171" type="unittest">
    /// The newest list of pins stays: a list read is outdated by the answer to a write and by
    /// what the server sends, a write's answer by a later write, by what the server sends and
    /// by another project shown in between.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// <tyr-link type="verifies" target="44c909e4-ecc2-4993-b474-429a81e5337d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_older_list_of_pins_never_replaces_a_newer_one() {
        // A list asked for, seen through whether its answer would still be taken.
        let read = |o: &Order| o.reads.asked();
        let o = Order::default();
        let r = read(&o);
        assert!(r());
        o.told();
        assert!(!r(), "read before the server's list");
        let r = read(&o);
        let first = o.writes();
        let second = o.writes();
        assert!(!o.answered(first) && r(), "overtaken by the second");
        assert!(o.answered(second) && !r());
        let third = o.writes();
        o.told();
        assert!(!o.answered(third), "the server's list came after it");
        // Written here, then away and back: the list read now is newer than the answer.
        o.reads("a");
        let fourth = o.writes();
        o.reads("a");
        assert!(o.answered(fourth), "the same project read again");
        let fifth = o.writes();
        o.reads("b");
        o.reads("a");
        let r = read(&o);
        assert!(!o.answered(fifth) && r());
        let state = include_str!("state.rs");
        assert!(state.contains("crate::pins::told(project, list);"));
    }
}
