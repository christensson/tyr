//! The frame around the perspectives: the top bar, the navigator, the item inspector, the
//! palette (Ctrl+K), help (?), the activity feed and toasts, and the keys.

use std::collections::{HashMap, HashSet};

use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::point::{Answer, PointRequest};
use wasm_bindgen::JsCast;

use crate::api;
use crate::icons::{Icon, icon};
use crate::md;
use crate::panes::{Pane, Splitter};
use crate::state::{ACTIVITY_KEPT, By, Index, Persp, Row, Wait, natural, store};
use crate::tree::{Folds, NavKind, NavRow, Quick, Shown, nav_rows, path_to, quick_set};
use crate::views;

/// Names items for the Markdown renderer.
pub struct Names<'a>(pub &'a Index);

impl md::Resolve for Names<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.0.find(target).map(|r| (r.name(), r.title()))
    }
}

/// Render Markdown with the project's items as links. No autolinks: editors render with
/// it, and a link must never be written back into the text (ADR 0031).
pub fn markdown(text: &str, skip_title: bool) -> String {
    store()
        .index
        .with_untracked(|i| md::render(text, &Names(i), skip_title))
}

/// What a text read in a view is, for the autolinks that apply to it (ADR 0031).
#[derive(Debug, Clone, Copy)]
pub enum Read<'a> {
    /// A document's prose: every rule.
    Prose,
    /// The text of the item with this id: its type's rules.
    Item(&'a str),
    /// A field of the item with this id.
    Field(&'a str, &'a str),
    /// Another project's text, whose model is not read here: none.
    Other,
}

/// A text's leaves for reading, as [`markdown_read`] renders it (a rich diff's blocks).
pub fn markdown_leaves(text: &str, what: Read) -> Vec<md::Leaf> {
    let s = store();
    s.track_others();
    let links = s.autolinks.get_value();
    s.index.with_untracked(|i| {
        let which = links.as_ref().and_then(|l| which(l, i, what));
        let text = md::linked(
            text,
            links.as_ref().zip(which).map(|(l, w)| (&l.rules, w)),
            &|k| s.names_an_item(i, k),
        );
        md::leaves(&text, &Names(i))
    })
}

/// Render Markdown for reading: [`markdown`] with the project's autolinks as links.
pub fn markdown_read(text: &str, skip_title: bool, what: Read) -> String {
    let s = store();
    s.track_others();
    let links = s.autolinks.get_value();
    s.index.with_untracked(|i| {
        let which = links.as_ref().and_then(|l| which(l, i, what));
        md::render_read(
            text,
            &Names(i),
            skip_title,
            links.as_ref().zip(which).map(|(l, w)| (&l.rules, w)),
            &|k| s.names_an_item(i, k),
        )
    })
}

/// A `text` field's value for reading, as HTML: escaped, its autolinks links.
pub fn plain_read(text: &str, id: &str, field: &str) -> String {
    let s = store();
    s.track_others();
    let Some(links) = s.autolinks.get_value() else {
        return md::escape(text);
    };
    s.index
        .with_untracked(|i| match which(&links, i, Read::Field(id, field)) {
            Some(w) => md::plain_read(text, &links.rules.find(text, w, &|k| s.names_an_item(i, k))),
            None => md::escape(text),
        })
}

/// The rules that apply to `what`; `None` for none.
fn which<'a>(
    l: &'a tyr_core::autolink::ModelLinks,
    i: &Index,
    what: Read,
) -> Option<tyr_core::autolink::Which<'a>> {
    use tyr_core::autolink::Which;
    let w = match what {
        Read::Prose => Which::All,
        // An item not in the index yet: the rules of a type that names none.
        Read::Item(id) => i.find(id).map_or(Which::All, |r| l.for_item(&r.ty)),
        Read::Field(id, field) => l.for_field(&i.find(id)?.ty, field),
        Read::Other => return None,
    };
    (w != Which::NONE).then_some(w)
}

/// A click that the browser should handle itself: Ctrl, Cmd or Shift opens the link's
/// address in a new tab or window.
pub fn opens_elsewhere(ev: &web_sys::MouseEvent) -> bool {
    ev.ctrl_key() || ev.meta_key() || ev.shift_key() || ev.button() != 0
}

/// A click in rendered Markdown on a reference focuses its item.
pub fn follow_refs(ev: web_sys::MouseEvent) {
    if opens_elsewhere(&ev) {
        return;
    }
    let Some(t) = ev
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
    else {
        return;
    };
    if let Ok(Some(a)) = t.closest("[data-item]")
        && let Some(item) = a.get_attribute("data-item")
    {
        ev.prevent_default();
        store().focus(&item);
    }
}

pub fn copy(text: &str, what: &str) {
    if let Some(w) = web_sys::window() {
        let _ = w.navigator().clipboard().write_text(text);
        store().toast(format!("Copied {what}: {text}"), false);
    }
}

/// The item's marks: ✗ an error, ! a warning or gap, ● changed by someone else since you
/// looked.
pub fn marks(id: &str) -> AnyView {
    let s = store();
    let id = id.to_string();
    let id2 = id.clone();
    // Its own mark only: a change to the feed redraws no other row's.
    let fresh = Memo::new(move |_| s.activity.with(|f| f.is_fresh(&id2)));
    view! {
        {move || {
            // By id, resolved once per check (`check` names items by key).
            let mark = s.problems.with(|p| p.get(&id).copied());
            let (e, w) = (mark == Some(true), mark == Some(false));
            view! {
                {e.then(|| view! { <span class="mark err" title="Has an error" role="img" aria-label="has an error">{icon(Icon::Error)}</span> })}
                {(!e && w).then(|| view! { <span class="mark warn" title="Has a warning" role="img" aria-label="has a warning">{icon(Icon::Warning)}</span> })}
            }
        }}
        {move || fresh.get().then(|| view! {
            <span class="mark fresh" title="Changed by an agent or on disk since you looked" role="img" aria-label="changed since you looked">{icon(Icon::Changed)}</span>
        })}
    }
    .into_any()
}

/// A click that should select: not the end of a text selection (people select text to
/// copy it).
pub fn selecting() -> bool {
    web_sys::window()
        .and_then(|w| w.get_selection().ok().flatten())
        .is_none_or(|sel| sel.is_collapsed())
}

/// What a pane shows when it has nothing: an icon, a line and what to do.
pub fn empty_state(i: Icon, what: &'static str, hint: impl Into<String>) -> impl IntoView {
    let hint: String = hint.into();
    view! {
        <div class="empty">
            {icon(i)}
            <p class="empty-what">{what}</p>
            <p class="muted">{hint}</p>
        </div>
    }
}

/// A wait the user sees: the loading icon and what is read, announced as a status. It
/// shows only after `--spin-delay` (CSS), so that a quick read does not flash.
pub fn loading(what: &'static str) -> impl IntoView {
    view! { <span class="loading" role="status">{crate::icons::spinner()}{what}</span> }
}

/// What a view says in place of what it waits for.
#[derive(Debug, PartialEq)]
pub enum Note {
    Loading(&'static str),
    Failed(String),
    Said(&'static str),
}

/// A [`Note`] drawn: the loading icon and words, an error, or plain words.
pub fn note_view(n: Note) -> AnyView {
    match n {
        Note::Loading(w) => loading(w).into_any(),
        Note::Failed(e) => view! { <span class="error-text">{e}</span> }.into_any(),
        Note::Said(t) => t.into_any(),
    }
}

/// Whether the tree's filter `f` is a query, run as `tyr list --query`, rather than text
/// matched against keys and titles.
pub fn is_query(f: &str) -> bool {
    !f.trim().is_empty() && f.contains(|c| "=<>(\"!&|.".contains(c))
}

/// What the empty tree says: that it is reading, that it failed, or that there is
/// nothing (to match), never "No items yet." before the items are read, nor "Nothing
/// matches" while a query is `asked` and not answered.
pub fn tree_note(filtered: bool, asked: bool, w: &Wait) -> Note {
    match (filtered, w) {
        (true, _) if asked => Note::Loading("Reading…"),
        (true, _) => Note::Said("Nothing matches the filter."),
        (false, Wait::Reading) => Note::Loading("Reading items…"),
        (false, Wait::Failed(e)) => Note::Failed(e.clone()),
        (false, Wait::Done) => Note::Said("No items yet."),
    }
}

/// What Check says in place of the problems until the check is read; `None` once it
/// is, when the problems (or "No problems") show.
pub fn check_note(w: &Wait) -> Option<Note> {
    match w {
        Wait::Reading => Some(Note::Loading("Checking…")),
        Wait::Failed(e) => Some(Note::Failed(e.clone())),
        Wait::Done => None,
    }
}

/// The check chip's name: the counts once the check is read, else what it waits for.
pub fn check_chip_title(w: &Wait, errors: usize, warnings: usize) -> String {
    match w {
        Wait::Done => check_title(errors, warnings),
        Wait::Reading => "The check: checking…".into(),
        Wait::Failed(e) => e.clone(),
    }
}

/// [`loading`] as a paragraph of its own, where a view's content will be.
pub fn loading_block(what: &'static str) -> AnyView {
    view! { <p class="muted">{loading(what)}</p> }.into_any()
}

/// The icon of a perspective, on its tab and in the palette.
pub fn persp_icon(p: Persp) -> Icon {
    match p {
        Persp::Browse => Icon::Browse,
        Persp::Document => Icon::Document,
        Persp::Search => Icon::Search,
        Persp::Check => Icon::Check,
        Persp::Review => Icon::Review,
        Persp::Impact => Icon::Impact,
        Persp::Log => Icon::Log,
        Persp::Model => Icon::Model,
    }
}

/// A key chip that focuses its item.
pub fn item_chip(name: String, title: String) -> AnyView {
    let s = store();
    let n = name.clone();
    // Its address, for hovering and opening in a new tab; a click focuses here.
    let href = s.focus_route(&name).url();
    view! {
        <a class="chip" href=href title=title on:click=move |ev| { ev.stop_propagation(); if opens_elsewhere(&ev) { return; } ev.prevent_default(); s.focus(&n); }>{name}</a>
    }
    .into_any()
}

/// Browse at item `name` of the served project `project`.
pub fn other_route(project: &str, name: &str) -> crate::state::Route {
    crate::state::Route {
        project: project.to_string(),
        persp: Persp::Browse,
        item: Some(name.to_string()),
        file: None,
        q: None,
    }
}

/// The project selector's tooltip for project `p` chosen, of the opened project `home` (its
/// name), served by a server started with `--readonly` or not: whose project it is, and
/// what a change there does.
pub fn project_title(
    p: &tyr_core::api::wire::ServedProject,
    home: &str,
    server_readonly: bool,
) -> String {
    let ro = if server_readonly {
        "; read-only (started with --readonly)"
    } else {
        ""
    };
    if p.home {
        return format!("{}: the opened project{ro}", p.name);
    }
    let of = format!("{} ({}): an external project of {home}", p.name, p.id);
    match (&p.unavailable, &p.maintained_in) {
        (Some(why), _) => format!("{of}, not available: {why}"),
        (None, _) if server_readonly => format!("{of}, with its own model{ro}"),
        (None, Some(dir)) => format!(
            "{of}, read-only here: this project's model marks it readonly: true; it is changed in {dir}"
        ),
        (None, None) => {
            format!("{of}, with its own model; changes here are written to its files")
        }
    }
}

/// A chip going to a place of its own, such as an item of another project.
pub fn route_chip(name: String, title: String, to: crate::state::Route) -> AnyView {
    let s = store();
    let href = to.url();
    view! {
        <a class="chip" href=href title=title on:click=move |ev| { ev.stop_propagation(); if opens_elsewhere(&ev) { return; } ev.prevent_default(); s.go(to.clone()); }>{name}</a>
    }
    .into_any()
}

#[component]
pub fn App() -> impl IntoView {
    let s = store();
    Effect::new(move |_| s.apply_theme());
    // Load when the server has said hello, and again when the project changes; once
    // when both come together at start.
    Effect::new(move |prev: Option<(String, bool)>| {
        let now = (
            s.route.with(|r| r.project.clone()),
            s.hello.with(Option::is_some),
        );
        if now.1 && prev.as_ref() != Some(&now) {
            s.reload();
        }
        now
    });
    keys();
    crate::panes::close_stale_drawer();
    // The window's title names the view, for the tab, the history and screen readers.
    Effect::new(move |_| {
        let (persp, item, file) = s.route.with(|r| (r.persp, r.item.clone(), r.file.clone()));
        let project = s.served().map(|p| p.name).unwrap_or_default();
        let what = item.or(file.filter(|_| persp == Persp::Document));
        let title = match what {
            Some(w) => format!("{w} · {} · {project} — tyr", persp.name()),
            None => format!("{} · {project} — tyr", persp.name()),
        };
        if let Some(d) = web_sys::window().and_then(|w| w.document()) {
            d.set_title(&title);
        }
    });
    // A dialog that closes gives the focus back to where it was.
    let before = StoredValue::new_local(None::<web_sys::HtmlElement>);
    Effect::new(move |was: Option<bool>| {
        let open = s.palette.get() || s.help.get() || s.feed.get();
        let doc = web_sys::window().and_then(|w| w.document());
        if open && was != Some(true) {
            before.set_value(
                doc.and_then(|d| d.active_element())
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()),
            );
        } else if !open && was == Some(true) {
            // The element may be gone (a view that was replaced): then the perspective.
            let back = before.get_value().filter(|e| e.is_connected()).or_else(|| {
                web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("main"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
            });
            if let Some(e) = back {
                let _ = e.focus();
            }
        }
        open
    });
    // Only whether the app can start, not every change of hello (revisions), rebuilds it.
    let state = Memo::new(move |_| (s.fatal.get(), s.hello.with(Option::is_some)));
    // Until the server answers, the page's own loader (`#boot` in index.html) stays: one
    // node from the first paint on, so nothing flickers. Then it goes.
    Effect::new(move |_| {
        if state.with(|s| *s != (None, false))
            && let Some(b) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("boot"))
        {
            b.remove();
        }
    });
    view! {
        {move || match state.get() {
            (Some(e), _) => view! { <div class="fatal"><h1>"tyr"</h1><p>{e}</p></div> }.into_any(),
            (None, false) => ().into_any(),
            (None, true) => view! {
                <div class="app">
                    <a class="skip" href="#main" on:click=|ev| {
                        ev.prevent_default();
                        if let Some(m) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("main")).and_then(|m| m.dyn_into::<web_sys::HtmlElement>().ok()) {
                            let _ = m.focus();
                        }
                    }>"Skip to the perspective"</a>
                    <TopBar/>
                    <div class="body" style=crate::panes::style(&[Pane::Nav, Pane::Inspector])>
                        <Navigator/>
                        <Splitter pane=Pane::Nav/>
                        <main class="main" id="main" tabindex="-1"><crate::find::FindBar/>{views::perspective}</main>
                        <Splitter pane=Pane::Inspector/>
                        <Inspector/>
                    </div>
                    <Palette/>
                    <Help/>
                    // The activity and the agents' requests share the right edge, one above the
                    // other, so that neither covers the other.
                    <div class="side-stack">
                        <Requests/>
                        <Feed/>
                    </div>
                    <Toasts/>
                </div>
            }.into_any(),
        }}
    }
}

fn keys() {
    let s = store();
    let h = window_event_listener(leptos::ev::keydown, move |e: web_sys::KeyboardEvent| {
        let typing = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| {
                matches!(el.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                    || el.closest("[contenteditable]").ok().flatten().is_some()
            });
        let k = e.key();
        // Ctrl+F: tyr's find in Browse and Document; again in its bar, the browser's own.
        if (e.ctrl_key() || e.meta_key()) && k.eq_ignore_ascii_case("f") {
            let in_bar = e
                .target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
                .is_some_and(|el| el.id() == "find-input");
            if !in_bar && crate::find::open() {
                e.prevent_default();
            }
            return;
        }
        if (e.ctrl_key() || e.meta_key()) && k.eq_ignore_ascii_case("k") {
            e.prevent_default();
            s.palette_pins.set(false);
            s.palette.update(|p| *p = !*p);
            return;
        }
        if k == "Escape" {
            let open = s.find.open.get_untracked()
                || s.palette.get_untracked()
                || s.help.get_untracked()
                || s.feed.get_untracked()
                || s.panes.drawer.get_untracked().is_some()
                || s.search.builder.get_untracked()
                || s.search.help.get_untracked()
                || s.search.columns_menu.get_untracked();
            // Nothing over the view to close: in Search, Esc lets the chosen items go.
            if !open && !typing && s.route.with_untracked(|r| r.persp == Persp::Search) {
                crate::search::key(&e);
                return;
            }
            if s.find.open.get_untracked() {
                crate::find::close();
            }
            s.palette.set(false);
            s.help.set(false);
            s.feed.set(false);
            s.panes.drawer.set(None);
            s.search.builder.set(false);
            s.search.help.set(false);
            s.search.columns_menu.set(false);
            return;
        }
        if !typing && s.route.with_untracked(|r| r.persp == Persp::Search) && crate::search::key(&e)
        {
            return;
        }
        if typing || e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        let served = s.served();
        match k.as_str() {
            "/" => {
                e.prevent_default();
                s.palette_pins.set(false);
                s.palette.set(true);
            }
            "?" => s.help.update(|h| *h = !*h),
            "p" => crate::pins::toggle_focused(),
            // Current: trace from the focused item.
            "." => crate::current::trace_here(),
            // Go to a pinned item: the palette offers only them.
            "'" => {
                e.prevent_default();
                s.palette_pins.set(true);
                s.palette.set(true);
            }
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" => {
                let p = Persp::ALL[k.parse::<usize>().unwrap_or(1) - 1];
                if views::available(p, served.as_ref()) {
                    s.persp(p);
                }
            }
            "j" | "ArrowDown" | "k" | "ArrowUp" => {
                let down = k == "j" || k == "ArrowDown";
                // Log, Impact and Review: their own list's rows, as in the TUI.
                let p = s.route.with_untracked(|r| r.persp);
                if views::steps_own_list(p) {
                    if views::step_list(p, down) {
                        e.prevent_default();
                    }
                    return;
                }
                // From the tree's row of the focus kept (the one clicked or stepped to).
                let rows = views::ORDER.with(|o| o.borrow().clone());
                let cur = s
                    .route
                    .with_untracked(|r| r.item.clone())
                    .and_then(|c| s.index.with_untracked(|i| i.find(&c).map(|r| r.id.clone())));
                let at = cur.and_then(|id| kept_row(&rows, &id));
                let Some(next) = crate::tree::step_rows(&rows, at, down) else {
                    return;
                };
                e.prevent_default();
                keep_row(&rows, next);
                let name = s
                    .index
                    .with_untracked(|i| i.find(&rows[next].id).map(Row::name));
                if let Some(n) = name {
                    s.focus(&n);
                    scroll_to_focus();
                }
            }
            "y" | "Y" => {
                if let Some(r) = s
                    .route
                    .with_untracked(|r| r.item.clone())
                    .and_then(|i| s.index.with_untracked(|x| x.find(&i).cloned()))
                {
                    if k == "y" {
                        copy(&r.name(), "key");
                    } else {
                        copy(&r.id, "id");
                    }
                }
            }
            "r" => {
                s.reload();
                s.toast("Read the project again", false);
            }
            // `A` as in the terminal UI, where `a` adds a link.
            "a" | "A" => s.feed.update(|f| *f = !*f),
            // As the TUI's diffs: inline or side by side, where a diff is shown.
            "s" if s.route.with_untracked(|r| {
                matches!(r.persp, Persp::Log | Persp::Impact | Persp::Review)
            }) =>
            {
                views::set_diff_side(!views::diff_side_now());
            }
            // As the TUI's `v`: a diff's text as it reads, or as written.
            "v" if s.route.with_untracked(|r| {
                matches!(r.persp, Persp::Log | Persp::Impact | Persp::Review)
            }) =>
            {
                views::set_diff_rich(!s.diff_rich.get_untracked());
            }
            "t" => crate::panes::toggle(Pane::Nav),
            "i" => crate::panes::toggle(Pane::Inspector),
            "o" => crate::panes::toggle(Pane::Outline),
            // Document: the selected item scrolled back into view (as the TUI's `L`).
            "L" if s.route.with_untracked(|r| r.persp == Persp::Document) => {
                if views::show_selected() {
                    e.prevent_default();
                }
            }
            // As the TUI's `e`: the focused item's text, in every perspective.
            "e" => {
                let focused = s
                    .route
                    .with_untracked(|r| r.item.clone())
                    .and_then(|i| s.index.with_untracked(|x| x.find(&i).map(|r| r.id.clone())));
                if let Some(id) = focused {
                    e.prevent_default();
                    // A read-only project says why instead of doing nothing.
                    if !crate::edit::say_read_only(None) {
                        crate::edit::open_text_editor(&id);
                    }
                }
            }
            "R" => {
                if let Some(b) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("mark-reviewed"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    e.prevent_default();
                    b.click();
                } else if s.route.with_untracked(|r| matches!(r.persp, Persp::Review))
                    && crate::edit::say_read_only(Some("mark-reviewed-note"))
                {
                    // A read-only project: the card's note, else why, instead of nothing.
                    e.prevent_default();
                }
            }
            "f" => {
                if let Some(el) = web_sys::window()
                    .and_then(|w| w.document())
                    .and_then(|d| d.get_element_by_id("filter"))
                    .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok())
                {
                    e.prevent_default();
                    let _ = el.focus();
                }
            }
            _ => {}
        }
    });
    std::mem::forget(h);
}

thread_local! {
    /// The next scroll to the focus is skipped: the item was clicked where it is.
    static CLICKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The tree's row of the focus clicked or stepped to, by its place
    /// (`tree::path_of_row`): an item shown in several places stays where it was chosen.
    static KEPT: std::cell::RefCell<Option<Vec<(String, String)>>> = const { std::cell::RefCell::new(None) };
}

/// Keep row `at` of the tree's `rows` as the focus's row.
fn keep_row(rows: &[NavRow], at: usize) {
    let place = crate::tree::path_of_row(rows, at);
    KEPT.with(|k| *k.borrow_mut() = Some(place));
}

/// The tree's row of item `id`: the one kept, else its first.
fn kept_row(rows: &[NavRow], id: &str) -> Option<usize> {
    KEPT.with(|k| crate::tree::place_of(rows, k.borrow().as_deref(), id))
}

/// Focus an item clicked in place (a document item): the view does not jump to it.
pub fn focus_in_place(name: &str) {
    CLICKED.with(|c| c.set(true));
    store().focus(name);
}

/// Scroll the focused rows into view after the next render. Not the navigator's: the tree
/// scrolls itself to its row (`Navigator`), Current to its item (`current.rs`), and a
/// pinned row is scrolled to inside its list alone, at once, so that nothing around them
/// moves.
pub fn scroll_to_focus() {
    if CLICKED.with(|c| c.replace(false)) {
        return;
    }
    let cb = wasm_bindgen::closure::Closure::once_into_js(|| {
        if let Some(d) = web_sys::window().and_then(|w| w.document())
            && let Ok(list) = d.query_selector_all(".focused")
        {
            for i in 0..list.length() {
                let Some(el) = list
                    .item(i)
                    .and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok())
                else {
                    continue;
                };
                // The tree and Current keep their own rows in view.
                if el.closest(".tree, .cur-list").ok().flatten().is_some() {
                    continue;
                }
                if let Some(pins) = el.closest(".pins-list").ok().flatten() {
                    let (row, box_) = (
                        el.get_bounding_client_rect(),
                        pins.get_bounding_client_rect(),
                    );
                    let top = f64::from(pins.scroll_top());
                    let up = row.top() - box_.top();
                    let down = row.bottom() - (box_.top() + f64::from(pins.client_height()));
                    if up < 0.0 {
                        pins.set_scroll_top((top + up) as i32);
                    } else if down > 0.0 {
                        pins.set_scroll_top((top + down) as i32);
                    }
                    continue;
                }
                let o = web_sys::ScrollIntoViewOptions::new();
                o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                el.scroll_into_view_with_scroll_into_view_options(&o);
            }
        }
    });
    if let Some(w) = web_sys::window() {
        let _ = w.request_animation_frame(cb.unchecked_ref());
    }
}

/// The brand's turn (`.yaw.busy`): one cycle of the mark and the name, the part of it
/// that turns (the last letter ends at 66.265 %), and the delay before it shows, in ms
/// (`--spin-name`, `tyr-yaw-3`, `--spin-delay` in tyr.css).
const NAME_CYCLE: f64 = 2075.0;
const NAME_TURNING: f64 = 1375.0;
const SPIN_DELAY: f64 = 200.0;

/// How much longer the brand turns once the reads have ended, `ms` after it began: to the
/// end of the turn in progress, so that it stops at rest and never jumps back mid-turn;
/// nothing while it has not shown yet or rests. `SLACK` covers the frame or two the
/// animation starts after the class: a turn just begun is still at rest, one about to
/// end is let end.
pub fn brand_finish_in(ms: f64) -> f64 {
    const SLACK: f64 = 50.0;
    if ms <= SPIN_DELAY {
        return 0.0;
    }
    let at = (ms - SPIN_DELAY) % NAME_CYCLE;
    if (SLACK..NAME_TURNING + SLACK).contains(&at) {
        NAME_TURNING + SLACK - at
    } else {
        0.0
    }
}

/// Whether the brand turns: while a request is on its way ([`api::in_flight`]), after the
/// loading icon's delay (CSS), and on to the end of its turn ([`brand_finish_in`]).
fn brand_turning() -> RwSignal<bool> {
    let turning = RwSignal::new(false);
    let since = StoredValue::new(0.0);
    let stop = StoredValue::new(None::<TimeoutHandle>);
    Effect::new(move |_| {
        let reading = api::in_flight() > 0;
        if let Some(h) = stop.get_value() {
            h.clear();
            stop.set_value(None);
        }
        if reading {
            if !turning.get_untracked() {
                since.set_value(js_sys::Date::now());
                turning.set(true);
            }
        } else if turning.get_untracked() {
            stop_at_rest(turning, since, stop);
        }
    });
    turning
}

/// Stop the brand once its turn in progress has ended: now if it rests, else look again
/// then (a busy main thread may fire the timer late, in the next turn).
fn stop_at_rest(
    turning: RwSignal<bool>,
    since: StoredValue<f64>,
    stop: StoredValue<Option<TimeoutHandle>>,
) {
    let Some(start) = since.try_get_value() else {
        return;
    };
    let left = brand_finish_in(js_sys::Date::now() - start);
    if left <= 0.0 {
        turning.try_set(false);
        return;
    }
    let h = set_timeout_with_handle(
        move || {
            stop.try_set_value(None);
            stop_at_rest(turning, since, stop);
        },
        std::time::Duration::from_millis(left as u64),
    );
    stop.try_set_value(h.ok());
}

#[component]
fn TopBar() -> impl IntoView {
    let s = store();
    // Not the route: focusing an item does not draw the chip again.
    let wait = Memo::new(move |_| s.check_wait());
    let top: NodeRef<leptos::html::Header> = NodeRef::new();
    crate::topbar::watched(top);
    let turning = brand_turning();
    let projects = move || {
        s.hello
            .with(|h| h.as_ref().map(|h| h.projects.clone()).unwrap_or_default())
    };
    let tabs = move || {
        let served = s.served();
        let cur = s.route.with(|r| r.persp);
        Persp::ALL
            .into_iter()
            .enumerate()
            .filter(|(_, p)| views::available(*p, served.as_ref()))
            .map(|(n, p)| {
                let count = move || match p {
                    Persp::Check => {
                        let c = s.counts.get();
                        (c.errors + c.warnings > 0).then(|| c.errors + c.warnings)
                    }
                    Persp::Review => {
                        let n = s.review_count.get();
                        (n > 0).then_some(n)
                    }
                    _ => None,
                };
                view! {
                    <button class="tab" class:active=cur == p aria-current=move || (cur == p).then_some("page") aria-label=p.name()
                        on:click=move |_| s.persp(p) title=format!("{} ({})", p.name(), n + 1)>
                        {icon(persp_icon(p))}
                        <span class="tab-label">{p.name()}</span>
                        {move || count().map(|c| view! { <span class="count">{c}</span> })}
                    </button>
                }
            })
            .collect_view()
    };
    // The theme button shows the theme in use and says what a click turns it to.
    let theme = move || match s.theme.get().as_str() {
        "light" => (Icon::Sun, "Theme: light. Switch to dark"),
        "dark" => (Icon::Moon, "Theme: dark. Switch to the system's"),
        _ => (Icon::SunMoon, "Theme: as the system. Switch to light"),
    };
    view! {
        <header class="top" node_ref=top>
            <a class="brand yaw" class:busy=move || turning.get() href="/" title="tyr: Type Your Requirements" on:click=move |ev| {
                ev.prevent_default();
                let project = s.route.with_untracked(|r| r.project.clone());
                s.go(crate::state::Route { project, persp: Persp::Browse, item: None, file: None, q: None });
            }>{crate::icons::mark()}<span class="vh">"tyr"</span><span class="word" aria-hidden="true"><span>"t"</span><span>"y"</span><span>"r"</span></span></a>
            <span class="select-wrap">
            <select class="project" aria-label="Project" title=move || {
                // Whose project the chosen one is, and what a change there does.
                let all = projects();
                let cur = s.route.with(|r| r.project.clone());
                let home = all.iter().find(|p| p.home).map(|p| p.name.clone()).unwrap_or_default();
                let server_readonly = all.iter().any(|p| p.home && p.readonly);
                all.iter().find(|p| p.id == cur).map(|p| project_title(p, &home, server_readonly)).unwrap_or_default()
            } on:change=move |ev| {
                let id = event_target_value(&ev);
                s.go(crate::state::Route { project: id, persp: Persp::Browse, item: None, file: None, q: None });
            }>
                {move || {
                    let cur = s.route.with(|r| r.project.clone());
                    projects().into_iter().map(|p| {
                        let label = format!(
                            "{}{}{}{}",
                            if p.home { "" } else { "↗ " },
                            p.name,
                            // Read-only by the opened project's model; with `--readonly`
                            // every one is, which the tooltip says.
                            if p.maintained_in.is_some() { " · read-only" } else { "" },
                            if p.unavailable.is_some() { " · unavailable" } else { "" },
                        );
                        view! { <option value=p.id.clone() selected=p.id == cur>{label}</option> }
                    }).collect_view()
                }}
            </select>
            {icon(Icon::ChevronDown)}
            </span>
            <nav class="tabs" aria-label="Perspectives">{tabs}</nav>
            <div class="spacer"></div>
            <button class="search" on:click=move |_| s.palette.set(true) title="Go to an item, a document or a command (Ctrl+K or /)" aria-label="Go to">
                {icon(Icon::GoTo)}<span class="search-label">"Go to…"</span><kbd>"Ctrl K"</kbd>
            </button>
            <button class="chip-btn check-chip" on:click=move |_| s.persp(Persp::Check)
                title=move || { let c = s.counts.get(); check_chip_title(&wait.get(), c.errors, c.warnings) }
                aria-label=move || { let c = s.counts.get(); check_chip_title(&wait.get(), c.errors, c.warnings) }>
                {move || {
                    match wait.get() {
                        Wait::Reading => return view! { <span class="loading">{crate::icons::spinner()}<span class="chip-label">"Checking"</span></span> }.into_any(),
                        Wait::Failed(_) => return view! { <span class="err">{icon(Icon::Error)}<span class="chip-label">"Not checked"</span></span> }.into_any(),
                        Wait::Done => {}
                    }
                    let c = s.counts.get();
                    if c.errors + c.warnings == 0 {
                        view! { <span class="ok">{icon(Icon::Ok)}<span class="chip-label">"Checked"</span></span> }.into_any()
                    } else {
                        view! {
                            {(c.errors > 0).then(|| view! { <span class="err">{icon(Icon::Error)}{c.errors}</span> })}
                            {(c.warnings > 0).then(|| view! { <span class="warn">{icon(Icon::Warning)}{c.warnings}</span> })}
                        }.into_any()
                    }
                }}
            </button>
            {move || {
                // Shown while any request is kept: answered ones stay listed behind it.
                let n = s.requests.with(|v| v.iter().filter(|r| r.answer.waiting()).count());
                let any = s.requests.with(|v| !v.is_empty());
                any.then(|| view! {
                    <button class="chip-btn req-btn" on:click=move |_| { s.requests_open.update(|o| *o = !*o); s.touring.set(None); }
                        title="Pointed out by agents: what they ask you to look at" aria-label=requests_label(n)
                        aria-pressed=move || s.requests_open.get().to_string()>
                        {icon(Icon::Flag)}{(n > 0).then_some(n)}
                    </button>
                })
            }}
            <button class="chip-btn feed-btn" class:offline=move || !s.live.get() on:click=move |_| s.feed.update(|f| *f = !*f)
                aria-label=move || if s.live.get() { "Live. Activity" } else { "Offline. Activity" }
                title=move || if s.live.get() {
                    "Live: changes by agents, on disk and here show at once. Activity (A)"
                } else {
                    "Offline: trying to reconnect. Activity (A)"
                }>
                {move || if s.live.get() { icon(Icon::Live).into_any() } else { icon(Icon::Offline).into_any() }}
                <span class="chip-label">{move || if s.live.get() { "Live" } else { "Offline" }}</span>
                {move || {
                    let n = s.activity.with(|f| f.fresh.len());
                    (n > 0).then(|| view! { <span class="badge" title=counted(n, "item changed", "items changed") + " since you looked">{n}</span> })
                }}
            </button>
            <button class="icon" title=move || theme().1 aria-label=move || theme().1 on:click=move |_| {
                s.theme.update(|t| *t = match t.as_str() { "auto" => "light".into(), "light" => "dark".into(), _ => "auto".into() });
            }>{move || icon(theme().0)}</button>
            <button class="icon" title="Keys and help (?)" aria-label="Keys and help" on:click=move |_| s.help.update(|h| *h = !*h)>{icon(Icon::Help)}</button>
        </header>
    }
}

/// A row of the navigator.
/// The height of a row of the tree in pixels (`.tree .row` in tyr.css), and the rows built
/// beyond those in view on either side.
const ROW_H: usize = 26;
const OVERSCAN: usize = 30;
/// `.tree`'s top padding in pixels.
const TREE_PAD: usize = 4;

/// The rows of `n` to build when the tree is scrolled to `top` and `height` pixels high:
/// those in view and `OVERSCAN` on either side, a first and an end index.
fn in_view(n: usize, top: usize, height: usize) -> (usize, usize) {
    // Scrolled past the end (the filter left fewer rows): the last rows.
    let first = (top / ROW_H)
        .min(n.saturating_sub(1))
        .saturating_sub(OVERSCAN);
    let last = (first + height.max(800) / ROW_H + 2 * OVERSCAN).min(n);
    (first, last)
}

/// Whether the tree's rows are others than before: compared by pointer, as a rebuild
/// always makes new ones.
fn other_rows(
    old: Option<&std::sync::Arc<Vec<NavRow>>>,
    new: Option<&std::sync::Arc<Vec<NavRow>>>,
) -> bool {
    !matches!((old, new), (Some(a), Some(b)) if std::sync::Arc::ptr_eq(a, b))
}

/// "Fold all" (around the focused item) or "Unfold all", in the tree's present layout.
fn fold_tree(folds: RwSignal<[Folds; 2]>, fold: bool) {
    let s = store();
    let files = s.nav_files.get_untracked();
    let obsolete = s.show_obsolete.get_untracked();
    let focus = s.route.with_untracked(|r| r.item.clone());
    let filtering = s.filter.with_untracked(|f| !f.trim().is_empty())
        || s.tree_set.with_untracked(Option::is_some);
    s.index.with_untracked(|idx| {
        // Around the focus's row kept (an item may be under several parents), else its
        // first place.
        let rows = views::ORDER.with(|o| o.borrow().clone());
        let kept = KEPT.with(|k| k.borrow().clone()).filter(|k| {
            k.last().map(|(_, id)| id) == focus.as_deref().and_then(|i| idx.find(i)).map(|r| &r.id)
                && crate::tree::keeps(&rows, k)
        });
        let path = kept
            .or_else(|| focus.as_deref().map(|i| path_to(idx, files, obsolete, i)))
            .unwrap_or_default();
        folds.update(|fs| {
            let f = &mut fs[usize::from(files)];
            if fold {
                f.fold_all(&path, filtering, files);
            } else {
                f.unfold_all();
            }
        });
    });
}

thread_local! {
    /// The navigator's folds, for the palette's commands.
    static FOLDS: std::cell::Cell<Option<RwSignal<[Folds; 2]>>> = const { std::cell::Cell::new(None) };
}

/// Fold or unfold the whole tree from outside the navigator (the palette).
pub fn fold_whole_tree(fold: bool) {
    if let Some(f) = FOLDS.with(std::cell::Cell::get) {
        fold_tree(f, fold);
    }
}

#[component]
fn Navigator() -> impl IntoView {
    let s = store();
    // What is unfolded, by trace and by files (crate::tree).
    let folds = RwSignal::new([Folds::default(), Folds::default()]);
    FOLDS.with(|f| f.set(Some(folds)));
    let query_ids: RwSignal<Option<HashSet<String>>> = RwSignal::new(None);
    let query_error: RwSignal<Option<String>> = RwSignal::new(None);
    // A filter that looks like CEL is run as `tyr list --query`; other text matches keys
    // and titles.
    Effect::new(move |_| {
        let f = s.filter.get();
        let _ = s.rev.get();
        if !is_query(&f) {
            query_ids.set(None);
            query_error.set(None);
            return;
        }
        let p = s.project();
        spawn_local(async move {
            let r = api::read(&p, "list", json!({"query": f, "obsolete": true})).await;
            // A late answer to a filter since changed is dropped.
            if s.filter.get_untracked() != f {
                return;
            }
            match r {
                Ok(v) => {
                    let ids = v["items"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|i| i["id"].as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    query_ids.set(Some(ids));
                    query_error.set(None);
                }
                Err(e) => query_error.set(Some(e.message)),
            }
        });
    });
    // Text typed in the filter box replaces a ready-made filter (also a type's tile in
    // Browse, which writes a query there); another project starts without one.
    Effect::new(move |_| {
        if !s.filter.with(|f| f.trim().is_empty()) {
            s.tree_set.set(None);
        }
    });
    Effect::new(move |was: Option<String>| {
        let p = s.project();
        if was.is_some_and(|w| w != p) {
            s.tree_set.set(None);
        }
        p
    });
    // Compared by pointer, not row by row: a rebuild is a change, and comparing tens of
    // thousands of rows costs as much as building them.
    let rows = Memo::new_with_compare(
        move |_| {
            let files = s.nav_files.get();
            let f = s.filter.get().to_lowercase();
            let obsolete = s.show_obsolete.get();
            let q = query_ids.get();
            let set = s.tree_set.get();
            let filtering = set.is_some() || q.is_some() || !f.trim().is_empty();
            let matches = |r: &Row| -> bool {
                if let Some((_, ids)) = &set {
                    return ids.contains(&r.id);
                }
                if let Some(q) = &q {
                    return q.contains(&r.id);
                }
                f.trim().is_empty()
                    || r.name().to_lowercase().contains(f.trim())
                    || r.title().to_lowercase().contains(f.trim())
            };
            let shown = Shown {
                files,
                filtering,
                matches: &matches,
                obsolete,
            };
            std::sync::Arc::new(folds.with(|fs| {
                s.index
                    .with(|idx| nav_rows(idx, &shown, &fs[usize::from(files)]))
            }))
        },
        other_rows,
    );
    // Shared, not copied: tens of thousands of rows by trace.
    Effect::new(move |_| {
        let order = rows.get();
        views::ORDER.with(|o| *o.borrow_mut() = order);
    });
    let focused = move || {
        s.route
            .with(|r| r.item.clone())
            .and_then(|i| s.index.with(|x| x.find(&i).map(|r| r.id.clone())))
    };
    // The ready-made filters' counts, as the TUI shows them: items, each once.
    let quick_ids = move |which: Quick| -> HashSet<String> {
        match which {
            Quick::Problems => s.problems.with(|p| p.keys().cloned().collect()),
            Quick::Changed => {
                let named: Vec<String> = s.activity.with(|f| f.fresh.iter().cloned().collect());
                s.index.with(|i| quick_set(i, named))
            }
        }
    };
    let problems = Memo::new(move |_| s.problems.with(HashMap::len));
    // Problems follows the check, as the TUI's quick filter does at each rescan; Changed
    // keeps the items it had when chosen, or looking at one would take it out of the tree.
    Effect::new(move |_| {
        s.problems.track();
        if s.tree_set
            .with_untracked(|t| t.as_ref().is_some_and(|(w, _)| *w == Quick::Problems))
        {
            let ids = untrack(|| quick_ids(Quick::Problems));
            s.tree_set.set(if ids.is_empty() {
                None
            } else {
                Some((Quick::Problems, ids))
            });
        }
    });
    let changed = Memo::new(move |_| quick_ids(Quick::Changed).len());
    // The chip's width, for the text typed after it.
    let chip: NodeRef<leptos::html::Span> = NodeRef::new();
    let chip_w = RwSignal::new(None::<i32>);
    Effect::new(move |_| {
        let on = s.tree_set.with(Option::is_some);
        let w = chip.get().filter(|_| on).map(|c| c.offset_width());
        chip_w.set(w);
    });
    // The ready-made filters' width, kept clear at the box's right end.
    let quick_box: NodeRef<leptos::html::Span> = NodeRef::new();
    let quick_w = RwSignal::new(0i32);
    // Measured whenever its size changes (a count, the navigator opened: closed, it is not
    // laid out).
    Effect::new(move |_| {
        let Some(q) = quick_box.get() else { return };
        let q2 = q.clone();
        let m = move || {
            quick_w.try_set(q2.offset_width());
        };
        m();
        if let Ok(cb) = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(m)
            .into_js_value()
            .dyn_into::<js_sys::Function>()
            && let Ok(o) = web_sys::ResizeObserver::new(&cb)
        {
            o.observe(&q);
            std::mem::forget(o);
        }
    });
    let pressed = move |which: Quick| {
        s.tree_set
            .with(|t| t.as_ref().is_some_and(|(w, _)| *w == which))
    };
    // A ready-made filter chosen, or let go when chosen again.
    let quick = move |which: Quick| {
        move |_| {
            if pressed(which) {
                s.tree_set.set(None);
                return;
            }
            let ids = untrack(|| quick_ids(which));
            if ids.is_empty() {
                s.toast(
                    match which {
                        Quick::Problems => "No item has a problem",
                        Quick::Changed => "Nothing changed by an agent or on disk since you looked",
                    },
                    false,
                );
                return;
            }
            s.filter.set(String::new());
            s.tree_set.set(Some((which, ids)));
        }
    };
    // The tree's scroll position and height, for the rows in view.
    let tree: NodeRef<leptos::html::Div> = NodeRef::new();
    let scroll = RwSignal::new((0usize, 0usize));
    let measure = move || {
        if let Some(t) = tree.get_untracked() {
            scroll.set((
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            ));
        }
    };
    let h = window_event_listener(leptos::ev::resize, move |_| measure());
    std::mem::forget(h);
    // The tree's height: measured when it is built and whenever it changes size.
    Effect::new(move |_| {
        let Some(t) = tree.get() else { return };
        measure();
        if let Ok(cb) = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(measure)
            .into_js_value()
            .dyn_into::<js_sys::Function>()
            && let Ok(o) = web_sys::ResizeObserver::new(&cb)
        {
            o.observe(&t);
            std::mem::forget(o);
        }
    });
    // The focused item is unfolded to and scrolled to when it moves, and when the tree is
    // laid out anew (by trace or files, a filter started or cleared, obsolete items); not
    // again when the project changes around it, nor when the user scrolls away or folds
    // its group. Another project starts folded.
    let focus_id = Memo::new(move |_| focused());
    let loaded = Memo::new(move |_| s.index.with(|i| !i.rows.is_empty()));
    let doc_file = Memo::new(move |_| {
        s.route.with(|r| {
            (r.persp == Persp::Document)
                .then(|| r.file.clone())
                .flatten()
        })
    });
    let filtering = Memo::new(move |_| {
        s.filter.with(|f| !f.trim().is_empty()) || s.tree_set.with(Option::is_some)
    });
    let project = Memo::new(move |_| s.project());
    Effect::new(move |was: Option<bool>| {
        let now = filtering.get();
        if now && was == Some(false) {
            folds.update(|fs| fs.iter_mut().for_each(Folds::filter_started));
        }
        now
    });
    Effect::new(move |was: Option<String>| {
        let id = focus_id.get();
        let files = s.nav_files.get();
        let obsolete = s.show_obsolete.get();
        let _ = (filtering.get(), loaded.get());
        let doc = doc_file.get();
        let p = project.get();
        // The row clicked or stepped to stays as it is: an item under several parents is
        // not moved to its first place, nor anything unfolded for it.
        let switched = was.as_ref().is_some_and(|w| *w != p);
        // A query sent and not answered: the rows are not known, the place kept stays.
        let asked =
            s.filter.with_untracked(|f| is_query(f)) && query_ids.with_untracked(Option::is_none);
        let shown = !switched
            && id.as_deref().is_some_and(|i| {
                KEPT.with(|k| {
                    k.borrow().as_deref().is_some_and(|k| {
                        k.last().is_some_and(|(_, x)| x == i)
                            && rows.with_untracked(|r| crate::tree::keeps(r, k))
                    })
                })
            });
        let path = (id.as_deref())
            .filter(|_| !shown)
            .map(|i| s.index.with_untracked(|x| path_to(x, files, obsolete, i)))
            .unwrap_or_default();
        if !shown && !asked {
            KEPT.with(|k| *k.borrow_mut() = (!path.is_empty()).then(|| path.clone()));
        }
        // Only a change of the folds builds the rows again: by trace unfolded, that is
        // tens of thousands of rows for each step.
        folds.maybe_update(|fs| {
            let mut changed = false;
            if switched {
                changed = *fs != <[Folds; 2]>::default();
                *fs = Default::default();
            }
            let f = &mut fs[usize::from(files)];
            if !shown {
                changed |= f.reveal(&path);
            }
            // An open document's file is unfolded in the tree by files.
            if files && let Some(d) = &doc {
                for dir in crate::tree::dirs_of(d) {
                    changed |= f.show(dir);
                }
                changed |= f.show(d);
            }
            changed
        });
        let Some(id) = id else { return p };
        // Once the rows are built anew.
        let cb = wasm_bindgen::closure::Closure::once_into_js(move || {
            let Some(t) = tree.get_untracked() else {
                return;
            };
            let pos = rows.with_untracked(|r| kept_row(r, &id));
            if let Some(pos) = pos {
                // The tree's top padding lies above the first row.
                let (y, h) = (TREE_PAD + pos * ROW_H, t.client_height().max(0) as usize);
                let top = t.scroll_top().max(0) as usize;
                if y < top || y + ROW_H > top + h {
                    t.set_scroll_top((y + ROW_H / 2).saturating_sub(h / 2) as i32);
                }
            }
            measure();
        });
        if let Some(w) = web_sys::window() {
            let _ = w.request_animation_frame(cb.unchecked_ref());
        }
        p
    });
    // Fold or unfold a group as the user does: with a filter, it is unfolded unless folded.
    let toggle = move |group: &str| {
        let filtering = query_ids.with_untracked(Option::is_some)
            || s.tree_set.with_untracked(Option::is_some)
            || s.filter.with_untracked(|f| !f.trim().is_empty());
        folds.update(|fs| fs[usize::from(s.nav_files.get_untracked())].toggle(group, filtering));
    };
    // The row the keyboard is on: a file or "N more" row by its place (`cursor`), else the
    // focused item's row kept; one tab stop for the whole tree, as Current.
    let cursor: RwSignal<Option<String>> = RwSignal::new(None);
    let active = Memo::new(move |_| {
        let focus = focus_id.get();
        let c = cursor.get();
        rows.with(|r| {
            (c.and_then(|p| r.iter().position(|x| x.place == p)))
                .filter(|&i| {
                    !matches!(r[i].kind, NavKind::Item { .. }) || Some(&r[i].id) == focus.as_ref()
                })
                .or_else(|| focus.as_deref().and_then(|id| kept_row(r, id)))
        })
    });
    // A focus moved (from the keys too, which keep the item's row): the cursor follows it.
    Effect::new(move |_| {
        focus_id.track();
        cursor.set(None);
    });
    // Keep row `at` in view, scrolling as little as needed.
    let show_row = move |at: usize| {
        if let Some(t) = tree.get_untracked() {
            let (top, h) = (
                t.scroll_top().max(0) as usize,
                t.client_height().max(0) as usize,
            );
            let y = TREE_PAD + at * ROW_H;
            if y < top {
                t.set_scroll_top(y as i32);
            } else if y + ROW_H > top + h {
                t.set_scroll_top((y + ROW_H).saturating_sub(h) as i32);
            }
        }
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        if ev.ctrl_key() || ev.meta_key() || ev.alt_key() {
            return;
        }
        let all = rows.get_untracked();
        let page = tree
            .get_untracked()
            .map_or(10, |t| t.client_height().max(0) as usize / ROW_H);
        let key = ev.key();
        let Some(step) = crate::tree::key_step(&all, active.get_untracked(), &key, page) else {
            return;
        };
        ev.prevent_default();
        ev.stop_propagation();
        match step {
            crate::tree::Step::To(at) => {
                let row = &all[at];
                cursor.set(Some(row.place.clone()));
                show_row(at);
                if matches!(row.kind, NavKind::Item { .. }) {
                    keep_row(&all, at);
                    if let Some(n) = s.index.with_untracked(|i| i.find(&row.id).map(Row::name)) {
                        s.focus(&n);
                        scroll_to_focus();
                    }
                }
            }
            crate::tree::Step::Toggle(at) => {
                cursor.set(Some(all[at].place.clone()));
                toggle(&all[at].place);
            }
            crate::tree::Step::Choose(at) => match &all[at].kind {
                NavKind::Item { .. } => {
                    keep_row(&all, at);
                    if let Some(n) = s
                        .index
                        .with_untracked(|i| i.find(&all[at].id).map(Row::name))
                    {
                        s.focus(&n);
                        scroll_to_focus();
                    }
                }
                NavKind::File { file, .. } => {
                    let mut r = s.route.get_untracked();
                    r.persp = Persp::Document;
                    r.file = Some(file.clone());
                    s.go(r);
                }
                NavKind::Dir { path, .. } => toggle(path),
                NavKind::More { group, .. } => {
                    // The cursor stays on the place: the first row shown in its stead.
                    folds.update(|fs| fs[usize::from(s.nav_files.get_untracked())].untrim(group));
                    cursor.set(rows.with_untracked(|r| r.get(at).map(|x| x.place.clone())));
                }
            },
        }
    };
    view! {
        <aside class="nav" id="nav" aria-label="Items" class:closed=move || !crate::panes::is_open(Pane::Nav)
            class:drawer=move || crate::panes::is_drawer(Pane::Nav)
            style=move || {
                let (pins, current) = crate::panes::section_shares(s.panes.pins_share.get(), s.panes.current_share.get());
                format!("--pins-share: {pins}%; --current-share: {current}%")
            }>
            {crate::panes::rail(Pane::Nav)}
            {crate::pins::rail_count()}
            // The pane's head: its name and close, at its top as the inspector's.
            <div class="nav-head-row">
                <span class="nav-name">"Tree"</span>
                {crate::panes::close_button(Pane::Nav)}
            </div>
            <crate::pins::PinnedSection/>
            <crate::current::CurrentSection/>
            // The tree's own head: its layout and the buttons that act on it alone.
            <div class="nav-head">
                <div class="nav-top">
                <div class="seg" role="group" aria-label="Tree layout">
                    <button class:active=move || !s.nav_files.get() aria-pressed=move || (!s.nav_files.get()).to_string() title="The tree by trace" on:click=move |_| { s.nav_files.set(false); crate::state::save("tyr-nav", "trace"); }>{icon(Icon::Trace)}<span class="seg-label">"By trace"</span></button>
                    <button class:active=move || s.nav_files.get() aria-pressed=move || s.nav_files.get().to_string() title="The tree by files" on:click=move |_| { s.nav_files.set(true); crate::state::save("tyr-nav", "files"); }>{icon(Icon::Files)}<span class="seg-label">"By files"</span></button>
                </div>
                <span class="nav-tools">
                    <button class="icon sm" title="Unfold the whole tree" aria-label="Unfold the whole tree"
                        on:click=move |_| fold_tree(folds, false)>{icon(Icon::UnfoldAll)}</button>
                    <button class="icon sm" title="Fold the tree around the focused item" aria-label="Fold the tree around the focused item"
                        on:click=move |_| fold_tree(folds, true)>{icon(Icon::FoldAll)}</button>
                    <button class="icon sm toggle" class:active=move || s.show_obsolete.get()
                        aria-pressed=move || s.show_obsolete.get().to_string()
                        title=move || if s.show_obsolete.get() { "Obsolete items are shown: hide them" } else { "Show obsolete items" }
                        aria-label="Show obsolete items"
                        on:click=move |_| s.show_obsolete.update(|o| *o = !*o)>{icon(Icon::Archive)}</button>
                </span>
                </div>
                <label class="field-icon" style=move || format!("--quick-w: {}px", quick_w.get())>
                    {icon(Icon::Filter)}
                    // A ready-made filter shows as a chip in the box: its name and how many
                    // items it keeps; × or Esc removes it, typing replaces it.
                    {move || s.tree_set.with(|t| t.as_ref().map(|(w, ids)| (w.name(), ids.len()))).map(|(name, n)| view! {
                        <span class="filter-chip" node_ref=chip title=format!("The tree shows the {n} items of the filter {name}")>
                            {format!("{name} · {n}")}
                            <button class="x" title="Remove the filter (Esc)" aria-label=format!("Remove the filter {name}")
                                on:click=move |ev| { ev.prevent_default(); ev.stop_propagation(); s.tree_set.set(None); }>{icon(Icon::X)}</button>
                        </span>
                    })}
                    <input id="filter" class="filter" type="search"
                        placeholder=move || if s.tree_set.with(Option::is_some) { "" } else { "Filter (f)" }
                        title="Filter the tree: text, or a query as in tyr list (f)"
                        aria-label=move || match s.tree_set.with(|t| t.as_ref().map(|(w, ids)| (w.name(), ids.len()))) {
                            Some((name, n)) => format!("Filter the tree: {name}, {n} items; type to filter by text or a query instead"),
                            None => "Filter the tree: text, or a query as in tyr list".to_string(),
                        }
                        style=move || chip_w.get().map(|w| format!("padding-left: {}px", w + 36)).unwrap_or_default()
                        prop:value=move || s.filter.get()
                        on:keydown=move |ev| {
                            let k = ev.key();
                            if s.tree_set.with_untracked(Option::is_some)
                                && (k == "Escape" || (k == "Backspace" && event_target_value(&ev).is_empty()))
                            {
                                ev.prevent_default();
                                // Not on to the window's Esc, which closes a drawer.
                                ev.stop_propagation();
                                s.tree_set.set(None);
                            }
                        }
                        on:input=move |ev| s.filter.set(event_target_value(&ev))/>
                    // The ready-made filters, at the box's right end: counted toggles; the
                    // chip's × or Esc lets go of one.
                    <span class="quick" node_ref=quick_box>
                        <button on:click=quick(Quick::Problems) aria-pressed=move || pressed(Quick::Problems).to_string() class:active=move || pressed(Quick::Problems)
                            aria-label=move || format!("Problems: {} items", problems.get())
                            title=move || format!("Problems: {} items with a problem", problems.get())>{icon(Icon::Warning)}<span class="n">{move || problems.get()}</span></button>
                        <button on:click=quick(Quick::Changed) aria-pressed=move || pressed(Quick::Changed).to_string() class:active=move || pressed(Quick::Changed)
                            aria-label=move || format!("Changed: {} items", changed.get())
                            title=move || format!("Changed: {} items changed by agents or on disk since you looked", changed.get())>{icon(Icon::Changed)}<span class="n">{move || changed.get()}</span></button>
                    </span>
                </label>
                {move || query_error.get().map(|e| view! { <div class="filter-error">{e}</div> })}
            </div>
            <div class="tree" role="tree" node_ref=tree tabindex="0" aria-label="Tree"
                // Only a row built (in view, or near): the tree builds no other.
                aria-activedescendant=move || {
                    let (top, height) = scroll.get();
                    let (first, last) = in_view(rows.with(|r| r.len()), top, height);
                    active.get().filter(|i| (first..last).contains(i)).map(|i| format!("nav-{i}"))
                }
                on:keydown=on_key
                on:scroll=move |ev| {
                    if let Some(t) = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok()) {
                        scroll.set((t.scroll_top().max(0) as usize, t.client_height().max(0) as usize));
                    }
                }>
                {move || {
                    let f = focused();
                    let cur = active.get();
                    let cur_file = s.route.with(|r| (r.persp == Persp::Document).then(|| r.file.clone()).flatten());
                    // Only the rows in view (and some around them) are built: a project of
                    // thousands of items would otherwise rebuild them all on every change.
                    let (top, height) = scroll.get();
                    let all = rows.get();
                    let n = all.len();
                    let (first, last) = in_view(n, top, height);
                    let shown: Vec<(usize, NavRow)> = all.iter().cloned().enumerate().skip(first).take(last - first).collect();
                    let body = shown.into_iter().map(|(i, row)| {
                        // Placed by its index: no spacer above it changes as the tree scrolls.
                        let pad = format!("top:{}px;padding-left:{}px", i * ROW_H, 8 + row.depth * 14);
                        let row_id = format!("nav-{i}");
                        let is_cursor = cur == Some(i);
                        match row.kind {
                            // A directory by files: the whole row folds or unfolds it.
                            NavKind::Dir { path, open } => {
                                let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or(&path).to_string();
                                let (p1, p2) = (path.clone(), path.clone());
                                view! {
                                    <div class="row dir" id=row_id class:cursor=is_cursor role="treeitem" style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())} aria-expanded=open.to_string()
                                        title=p2 on:click=move |_| toggle(&p1)>
                                        <span class="twisty">{icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })}</span>
                                        {icon(Icon::Folder)}
                                        <span class="title">{name}</span>
                                    </div>
                                }.into_any()
                            }
                            NavKind::File { file, open, empty } => {
                                let f1 = file.clone();
                                let f2 = file.clone();
                                let f3 = file.clone();
                                let open_doc = cur_file.as_deref() == Some(file.as_str());
                                // The whole row opens the file in the Document perspective.
                                view! {
                                    <div class="row file" id=row_id class:focused=open_doc class:cursor=is_cursor role="treeitem" style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())} aria-expanded=(!empty).then(|| open.to_string())
                                        title=format!("Open {} as a document", f2)
                                        on:click=move |_| { let mut r = s.route.get_untracked(); r.persp = Persp::Document; r.file = Some(f3.clone()); s.go(r); }>
                                        {if empty { view! { <span class="twisty"></span> }.into_any() } else { view! {
                                            <button class="twisty" tabindex="-1" aria-label=if open { "Fold" } else { "Unfold" } title=if open { "Fold" } else { "Unfold" } on:click=move |ev| { ev.stop_propagation(); toggle(&f1); }>{icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })}</button>
                                        }.into_any() }}
                                        {icon(Icon::File)}
                                        // In its directory: the file's name.
                                        <a class="title" href="#" tabindex="-1" on:click=|ev| ev.prevent_default()>{file.rsplit('/').next().unwrap_or(&file).to_string()}</a>
                                    </div>
                                }.into_any()
                            }
                            NavKind::Item { has_children, open } => {
                                let Some(r) = s.index.with_untracked(|i| i.find(&row.id).cloned()) else { return ().into_any() };
                                let is_focus = f.as_deref() == Some(r.id.as_str());
                                // A root only because its upstream items are obsolete, hidden (by files an item
                                // is never at the top).
                                let orphan = row.depth == 0
                                    && s.index.with_untracked(|x| x.by_id.get(&r.id).is_some_and(|&i| !x.is_root(i)));
                                let name = r.name();
                                let n2 = name.clone();
                                let at = i;
                                view! {
                                    <div class="row" id=row_id class:focused=is_focus class:cursor=is_cursor class:dim=row.dim class:obsolete=r.obsolete role="treeitem" aria-selected=is_focus.to_string() style={pad}
                                        {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())}
                                        aria-expanded=has_children.then(|| open.to_string())
                                        on:click=move |_| { cursor.set(None); rows.with_untracked(|r| keep_row(r, at)); s.focus(&n2) }>
                                        {if has_children {
                                            // Folded in this place alone.
                                            let place = row.place.clone();
                                            view! { <button class="twisty" tabindex="-1" aria-label=if open { "Fold" } else { "Unfold" } title=if open { "Fold" } else { "Unfold" } on:click=move |ev| { ev.stop_propagation(); toggle(&place); }>{icon(if open { Icon::ChevronDown } else { Icon::ChevronRight })}</button> }.into_any()
                                        } else { view! { <span class="twisty"></span> }.into_any() }}
                                        <span class="key" title=orphan.then_some("Its upstream items are obsolete: shown as a root while obsolete items are hidden")>{name}</span>
                                        <span class="title" title=r.title()>{r.title()}</span>
                                        {marks(&r.id)}
                                    </div>
                                }.into_any()
                            }
                            // After "Fold all": the rows of a group left out.
                            NavKind::More { group, n } => view! {
                                <div class="row more" id=row_id class:cursor=is_cursor role="treeitem" style={pad}
                                    {..leptos::tachys::html::attribute::custom::custom_attribute("aria-level", (row.depth + 1).to_string())}
                                    title="Show the other rows" on:click=move |_| folds.update(|fs| fs[usize::from(s.nav_files.get_untracked())].untrim(&group))>
                                    <span class="twisty"></span>
                                    <span class="title">{format!("{n} more")}</span>
                                </div>
                            }.into_any(),
                        }
                    }).collect_view();
                    view! { <div class="tree-rows" style=format!("height:{}px", n * ROW_H)>{body}</div> }
                }}
                {move || rows.with(|r| r.is_empty()).then(|| view! { <p class="muted pad">{move || {
                    let filtered = !s.filter.with(String::is_empty) || s.tree_set.with(Option::is_some);
                    // A query sent and not yet answered: nothing is known to match or not.
                    let asked = s.filter.with(|f| is_query(f)) && query_ids.with(Option::is_none) && query_error.with(Option::is_none);
                    note_view(tree_note(filtered, asked, &s.reading.get()))
                }}</p> })}
            </div>
        </aside>
    }
}

/// The item inspector: what `tyr show` gives, read as the TUI reads it.
#[component]
fn Inspector() -> impl IntoView {
    let s = store();
    // Fetched again when the item or an item linking to it changed, not on every change
    // of the project: an open form keeps what the user typed.
    let signature = Memo::new(move |_| {
        let item = s.route.with(|r| r.item.clone())?;
        s.index.with(|i| {
            let row = i.find(&item)?;
            let mut sig = row.hash.clone();
            for r in &i.rows {
                if r.links.iter().any(|l| l.target == row.id) {
                    sig.push_str(&r.hash);
                }
            }
            Some(sig)
        })
    });
    let shown = LocalResource::new(move || {
        let item = s.route.with(|r| r.item.clone());
        let p = s.route.with(|r| r.project.clone());
        let _ = signature.get();
        async move {
            match item {
                Some(i) => Some(api::read(&p, "show", json!({"item": i})).await),
                None => None,
            }
        }
    });
    // Shared with Browse (its links to other projects); an answer that failed is kept as
    // such, so that Browse stops waiting for it.
    Effect::new(move |_| {
        let v = match shown.get() {
            Some(Some(Ok(v))) => {
                s.remember(&v);
                Some(v)
            }
            Some(Some(Err(e))) => s.route.with_untracked(|r| r.item.clone()).map(|i| {
                let id = s
                    .index
                    .with_untracked(|x| x.find(&i).map_or(i, |r| r.id.clone()));
                json!({"id": id, "error": e.message})
            }),
            _ => None,
        };
        s.shown.set(v);
    });
    view! {
        <aside class="inspector" id="inspector" aria-label="Item" class:closed=move || !crate::panes::is_open(Pane::Inspector)
            class:drawer=move || crate::panes::is_drawer(Pane::Inspector)>
            {crate::panes::rail(Pane::Inspector)}
            {crate::panes::close_button(Pane::Inspector)}
            {move || match shown.get() {
                None => view! { <p class="muted pad">{loading("Loading…")}</p> }.into_any(),
                Some(None) => empty_state(Icon::Browse, "No item selected", "Click one in the tree, or press Ctrl K to go to one.").into_any(),
                Some(Some(Err(e))) => view! { <div class="pad"><p class="error-text">{e.message}</p></div> }.into_any(),
                Some(Some(Ok(v))) => inspector_body(v),
            }}
        </aside>
    }
}

fn link_row(this: &Value, l: &Value) -> AnyView {
    let item = &l["item"];
    // A target that is not loaded (another project not available, or missing) is named
    // by the start of its id.
    let name = item["key"]
        .as_str()
        .or(item["short_id"].as_str())
        .map(str::to_string)
        .unwrap_or_else(|| {
            l["target"]
                .as_str()
                .unwrap_or("?")
                .chars()
                .take(8)
                .collect()
        });
    let project = l["project"].as_str().map(str::to_string);
    let title = item["title"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| match &project {
            Some(p) => format!("in {p}, not available"),
            None => "missing".into(),
        });
    let ty = l["type"].as_str().unwrap_or("").to_string();
    let review = l["review"].as_str().map(str::to_string);
    let n = name.clone();
    let s = store();
    let ext = project.is_some();
    // An item of this project, or of another one served here, can be shown; one of a
    // project not available, or a missing one, not.
    let place = views::link_place(l, &s.served_ids(), &s.project());
    let to = match &place {
        views::Place::Served(p) => Some(other_route(p, &name)),
        _ => None,
    };
    let here = place == views::Place::Here;
    let goes = here || to.is_some();
    let tip = title.clone();
    let chip = match to.clone() {
        Some(r) => route_chip(name, title.clone(), r),
        None if here => item_chip(name, title.clone()),
        // Nowhere to go: named, not a link.
        None => view! { <span class="chip inert" title=title.clone()>{name}</span> }.into_any(),
    };
    // The whole row goes to the linked item; its controls do their own thing.
    view! {
        <li class="link" class:ext=ext class:inert=!goes on:click=move |_| if selecting() {
            match &to { Some(r) => s.go(r.clone()), None if here => s.focus(&n), None => {} }
        }>
            <span class="ltype">{ty}</span>
            {chip}
            <span class="ltitle" title=tip>
                {project.map(|p| view! { <span class="proj" title=format!("In project {p}")>{icon(Icon::External)}</span> })}
                {title}
            </span>
            {review.map(|r| review_badge(r, views::review_place(this, l, &available(), &s.project())))}
            {crate::edit::unlink_button(this, l)}
        </li>
    }
    .into_any()
}

/// The ids of the served projects that are available (loaded).
fn available() -> Vec<String> {
    store().hello.with_untracked(|h| {
        (h.iter().flat_map(|h| &h.projects))
            .filter(|p| p.unavailable.is_none())
            .map(|p| p.id.clone())
            .collect()
    })
}

/// A link's review state (`suspect`, `unreviewed`), a link to the Review row where it is
/// reviewed (`views::review_route`): here, or in the project it is written in.
fn review_badge(state: String, to: Option<(crate::state::Route, crate::state::Pick)>) -> AnyView {
    let class = format!("state {state}");
    let Some((to, pick)) = to else {
        return view! { <span class=class>{state}</span> }.into_any();
    };
    let s = store();
    let title = if to.project == s.project() {
        "Open this link in Review (5)".to_string()
    } else {
        let name = (s.hello.with_untracked(|h| {
            h.as_ref().and_then(|h| {
                h.projects
                    .iter()
                    .find(|p| p.id == to.project)
                    .map(|p| p.name.clone())
            })
        }))
        .unwrap_or_else(|| to.project.clone());
        format!("Written in {name}: open it in Review there")
    };
    let href = to.url();
    view! {
        <a class=class href=href title=title on:click=move |ev| {
            ev.stop_propagation();
            if opens_elsewhere(&ev) { return; }
            ev.prevent_default();
            s.pick.set(Some(pick.clone()));
            s.go(to.clone());
        }>{state}</a>
    }
    .into_any()
}

/// The item's document, by its title with its own fields, as `show` gives it (`doc`);
/// nothing when the document has no fields.
fn doc_about(v: &Value) -> Option<AnyView> {
    let d = &v["doc"];
    let fields = d["fields"].as_object().filter(|f| !f.is_empty())?;
    let title = d["title"].as_str().unwrap_or("").to_string();
    let about = (fields.iter())
        .map(|(k, v)| format!("{k}={}", crate::edit::value_text(v)))
        .collect::<Vec<_>>()
        .join("  ");
    Some(
        view! {
            <div class="insp-doc" title="The document's fields (set them in Document)">
                {icon(Icon::File)}<span class="dtitle">{title}</span><span class="muted">{about}</span>
            </div>
        }
        .into_any(),
    )
}

fn inspector_body(v: Value) -> AnyView {
    let s = store();
    let name = v["key"]
        .as_str()
        .or(v["short_id"].as_str())
        .unwrap_or("")
        .to_string();
    let id = v["id"].as_str().unwrap_or("").to_string();
    let title = v["title"].as_str().unwrap_or("").to_string();
    let ty = v["type"].as_str().unwrap_or("").to_string();
    let ty_pin = ty.clone();
    let file = v["file"].as_str().unwrap_or("").to_string();
    let line = v["line"].as_u64().unwrap_or(0);
    let all: Vec<Value> = v["links_out"]
        .as_array()
        .into_iter()
        .chain(v["links_in"].as_array())
        .flatten()
        .cloned()
        .collect();
    let up: Vec<Value> = all
        .iter()
        .filter(|l| l["direction"] == "up")
        .cloned()
        .collect();
    let down: Vec<Value> = all
        .iter()
        .filter(|l| l["direction"] != "up")
        .cloned()
        .collect();
    let refs = v["refs"].as_array().cloned().unwrap_or_default();
    let by = v["referenced_by"].as_array().cloned().unwrap_or_default();
    let listed = v["listed_by"].as_array().cloned().unwrap_or_default();
    let id_d = id.clone();
    let diags = move || -> Vec<crate::state::Diag> {
        // Named by key or short id: matched against the item's row.
        let Some(row) = s.index.with(|i| i.find(&id_d).cloned()) else {
            return Vec::new();
        };
        s.diags
            .with(|d| d.iter().filter(|x| x.is_about(&row)).cloned().collect())
    };
    let (n1, id1) = (name.clone(), id.clone());
    let where_ = format!("{file}:{line}");
    let file2 = file.clone();
    view! {
        <div class="insp">
            <div class="insp-head">
                <div class="insp-key">
                    <span class="key">{name.clone()}</span>
                    <span class="type">{ty}</span>
                    {
                        // Marked obsolete: said, as the TUI says "(obsolete)".
                        let id_o = id.clone();
                        move || s.index.with(|i| i.find(&id_o).is_some_and(|r| r.obsolete)).then(|| view! {
                            <span class="obsolete-tag" title="Marked obsolete (tyr obsolete); Bring back undoes it">"obsolete"</span>
                        })
                    }
                    {marks(&id)}
                    {
                        // Pin or unpin it (p): a document by its path.
                        let doc = (ty_pin == tyr_core::model::DOC_TYPE).then(|| file.clone());
                        let (id_p, doc_p) = (id.clone(), doc.clone());
                        let pinned = Memo::new(move |_| crate::pins::is_pinned(&id_p, doc_p.as_deref()));
                        let id_t = id.clone();
                        view! {
                            <button class="icon sm ghost pin-toggle" class:active=move || pinned.get()
                                aria-pressed=move || pinned.get().to_string() aria-label="Pinned"
                                title=move || if pinned.get() { "Unpin (p)" } else { "Pin (p)" }
                                on:click=move |_| crate::pins::toggle(&id_t, doc.as_deref())>
                                {move || icon(if pinned.get() { Icon::Unpin } else { Icon::Pin })}
                            </button>
                        }
                    }
                </div>
                <h2 class="insp-title">{title}</h2>
                {
                    // Its document, with an address of its own (opens in a new tab too).
                    let to = move || {
                        let mut r = s.route.get();
                        r.persp = Persp::Document;
                        r.file = Some(file2.clone());
                        r
                    };
                    let to2 = to.clone();
                    view! { <a class="where" href=move || to().url() title="Show it in its document" on:click=move |ev| {
                        if ev.ctrl_key() || ev.meta_key() || ev.shift_key() { return; }
                        ev.prevent_default();
                        s.go(to2());
                    }>{where_}</a> }
                }
                {doc_about(&v)}
            </div>
            <div class="actions">
                <button class="sm ghost" on:click=move |_| copy(&n1, "key") title="Copy the key (y)">{icon(Icon::Copy)}"Key"</button>
                <button class="sm ghost" on:click=move |_| copy(&id1, "id") title="Copy the id (Y)">{icon(Icon::Copy)}"Id"</button>
                {
                    // Its text, where the item is shown, else in Browse: an item of this
                    // project, not a document.
                    let id_e = id.clone();
                    let ours = Memo::new(move |_| s.index.with(|i| i.find(&id_e).is_some()));
                    let id_e = id.clone();
                    (crate::edit::writable() && ty_pin != tyr_core::model::DOC_TYPE).then(|| view! {
                        <Show when=move || ours.get()>
                            <button class="sm ghost" on:click={let id = id_e.clone(); move |_| crate::edit::open_text_editor(&id)}
                                title="Edit the item's text as written: in place in Browse, Document and Search, else in Browse (e)">
                                {icon(Icon::Pencil)}"Edit text"
                            </button>
                        </Show>
                    })
                }
            </div>
            {move || { let diags = diags(); (!diags.is_empty()).then(|| view! {
                <section><h3>"Problems"</h3><ul class="diags">
                    {diags.into_iter().map(|d| view! {
                        <li class=format!("diag {}", d.severity)>
                            <span class="sev">{icon(if d.severity == "error" { Icon::Error } else { Icon::Warning })}</span>
                            <span class="msg">{d.message}</span>
                            <span class="code">{d.code}</span>
                        </li>
                    }).collect_view()}
                </ul></section>
            })}}
            {crate::edit::fields_editor(&v)}
            <section>
                <h3>{icon(Icon::Up)}"Upstream"<span class="count">{up.len()}</span></h3>
                <ul class="links">{up.iter().map(|l| link_row(&v, l)).collect_view()}</ul>
                {crate::edit::add_link(&v)}
            </section>
            <section>
                <h3>{icon(Icon::Down)}"Downstream"<span class="count">{down.len()}</span></h3>
                <ul class="links">{down.iter().map(|l| link_row(&v, l)).collect_view()}</ul>
            </section>
            <section><h3>"Actions"</h3>{crate::edit::item_actions(&v)}</section>
            {(!refs.is_empty() || !by.is_empty() || !listed.is_empty()).then(|| view! {
                <section>
                    <h3>"References"</h3>
                    <ul class="links">
                        {refs.iter().map(|r| {
                            let n = r["item"]["key"].as_str().or(r["item"]["short_id"].as_str()).unwrap_or("?").to_string();
                            let t = r["item"]["title"].as_str().unwrap_or("").to_string();
                            let n2 = n.clone();
                            view! { <li class="link" on:click=move |_| if selecting() { s.focus(&n2) }><span class="ltype">"refers to"</span>{item_chip(n, t.clone())}<span class="ltitle" title=t.clone()>{t.clone()}</span></li> }
                        }).collect_view()}
                        {by.iter().map(|r| {
                            let at = format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]);
                            let item = r["item"]["key"].as_str().or(r["item"]["short_id"].as_str()).map(str::to_string);
                            let t = r["item"]["title"].as_str().unwrap_or("").to_string();
                            let n2 = item.clone();
                            view! { <li class="link" class:inert=n2.is_none() on:click=move |_| if let Some(n) = &n2 && selecting() { s.focus(n) }><span class="ltype">"referred by"</span>{item.map(|n| item_chip(n, t))}<span class="ltitle muted" title=at.clone()>{at.clone()}</span></li> }
                        }).collect_view()}
                        {listed.iter().map(|r| {
                            let at = format!("{}:{}", r["file"].as_str().unwrap_or(""), r["line"]);
                            let q = r["q"].as_str().unwrap_or_default().to_string();
                            let tip = format!("{at} {q}");
                            view! { <li class="link inert"><span class="ltype">{if q.is_empty() { "listed in" } else { "queried in" }}</span><span class="ltitle muted" title=tip>{at}" "<code>{q}</code></span></li> }
                        }).collect_view()}
                    </ul>
                </section>
            })}
        </div>
    }
    .into_any()
}

/// Fuzzy score of `needle` in `hay` (both lower case): consecutive and word-start
/// matches count more; `None` when not all characters are found in order.
pub fn fuzzy(needle: &str, hay: &str) -> Option<i32> {
    if needle.is_empty() {
        return Some(0);
    }
    let h: Vec<char> = hay.chars().collect();
    let mut score = 0;
    let mut at = 0;
    let mut prev: Option<usize> = None;
    for c in needle.chars() {
        let found = (at..h.len()).find(|&i| h[i] == c)?;
        score += 1;
        if prev == Some(found.wrapping_sub(1)) {
            score += 5;
        }
        if found == 0 || !h[found - 1].is_alphanumeric() {
            score += 3;
        }
        prev = Some(found);
        at = found + 1;
    }
    if hay.contains(needle) {
        score += 20;
    }
    Some(score - (h.len() as i32 / 20))
}

#[derive(Clone, PartialEq, Debug)]
pub enum Choice {
    /// An item: its name, title and type.
    Item(String, String, String),
    /// A document: a file that holds items, or with a `<tyr-doc>`.
    File(String),
    Command(&'static str, &'static str),
    /// A pinned item or document.
    Pin(Box<crate::pins::PinRow>),
}

/// What the search offers for `needle`, best first: items by key and title, documents
/// by path (a match in the file name counts most), and commands. With nothing typed:
/// the pinned items in their order, the commands, the documents (fewer than the items),
/// then the items. With `only_pins` (`'`): the pinned items alone, those matching.
pub fn choices(
    index: &Index,
    pins: &[crate::pins::PinRow],
    commands: &[(&'static str, &'static str)],
    needle: &str,
    only_pins: bool,
) -> Vec<Choice> {
    let needle = needle.trim().to_lowercase();
    if only_pins {
        let mut out: Vec<(i32, Choice)> = (pins.iter())
            .filter_map(|p| {
                let hay = format!("{} {}", p.name, p.title).to_lowercase();
                fuzzy(&needle, &hay).map(|sc| (sc, Choice::Pin(Box::new(p.clone()))))
            })
            .collect();
        if !needle.is_empty() {
            out.sort_by_key(|a| std::cmp::Reverse(a.0));
        }
        return out.into_iter().map(|(_, c)| c).collect();
    }
    let mut out: Vec<(i32, Choice)> = Vec::new();
    for r in &index.rows {
        let hay = format!("{} {}", r.name(), r.title()).to_lowercase();
        if let Some(sc) = fuzzy(&needle, &hay) {
            out.push((
                sc + if r.obsolete { -10 } else { 0 },
                Choice::Item(r.name(), r.title(), r.ty.clone()),
            ));
        }
    }
    // The text typed, read as a path is: "brake.md" and "system/brake" find a document.
    let words: String = needle
        .chars()
        .map(|c| {
            if matches!(c, '/' | '_' | '-' | '.') {
                ' '
            } else {
                c
            }
        })
        .collect();
    for f in &index.files() {
        // `/`, `_`, `-` and `.` in a path read as spaces: "long name" finds
        // Long_Name.md, "system brake" system/brake.md.
        let lower = f.to_lowercase();
        let path: String = lower
            .chars()
            .map(|c| {
                if matches!(c, '/' | '_' | '-' | '.') {
                    ' '
                } else {
                    c
                }
            })
            .collect();
        let base = &path[lower.rfind('/').map_or(0, |i| i + 1)..];
        // A file name that holds the whole text typed is what was looked for.
        let named = !words.is_empty() && base.contains(words.as_str());
        let sc = fuzzy(&words, &path)
            .max(fuzzy(&words, base).map(|b| b + 10))
            .map(|b| b + if named { 30 } else { 0 });
        if let Some(sc) = sc {
            out.push((sc, Choice::File(f.to_string())));
        }
    }
    for &(c, label) in commands {
        if let Some(sc) = fuzzy(&needle, &label.to_lowercase()) {
            out.push((sc - 2, Choice::Command(c, label)));
        }
    }
    if needle.is_empty() {
        // The pins first, in the user's order (a stable sort keeps it).
        out.splice(
            0..0,
            (pins.iter()).map(|p| (0, Choice::Pin(Box::new(p.clone())))),
        );
        let rank = |c: &Choice| match c {
            Choice::Pin(..) => 0,
            Choice::Command(..) => 1,
            Choice::File(..) => 2,
            Choice::Item(..) => 3,
        };
        out.sort_by(|a, b| {
            rank(&a.1)
                .cmp(&rank(&b.1))
                .then_with(|| match (&a.1, &b.1) {
                    (Choice::Item(x, ..), Choice::Item(y, ..)) => natural(x, y),
                    (Choice::File(x), Choice::File(y)) => natural(x, y),
                    _ => std::cmp::Ordering::Equal,
                })
        });
    } else {
        out.sort_by_key(|a| std::cmp::Reverse(a.0));
    }
    out.truncate(60);
    out.into_iter().map(|(_, c)| c).collect()
}

#[component]
fn Palette() -> impl IntoView {
    let s = store();
    let q = RwSignal::new(String::new());
    let sel = RwSignal::new(0usize);
    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        if s.palette.get() {
            q.set(String::new());
            sel.set(0);
            if let Some(i) = input.get() {
                let _ = i.focus();
            }
        }
    });
    const COMMANDS: [(&str, &str); 27] = [
        ("browse", "Browse: the item and its links (1)"),
        ("doc", "Document: the item's file as a document (2)"),
        (
            "search",
            "Search: items by words or a query, several read together (3)",
        ),
        ("check", "Check: problems and coverage (4)"),
        ("review", "Review: links to review (5)"),
        ("impact", "Impact: what changed and what it affects (6)"),
        ("log", "Log: commits and their changes (7)"),
        (
            "model",
            "Model: item and link types, and tyr-model.yaml (8)",
        ),
        ("theme", "Theme: light, dark or as the system"),
        ("files", "Tree by files (else by trace)"),
        ("unfold", "Unfold the whole tree"),
        ("fold", "Fold the tree around the focused item"),
        ("current", "Fold or unfold the current trace"),
        (
            "trace-here",
            "Trace from here: the focused item's trace in Current (.)",
        ),
        (
            "activity",
            "Activity: changes by you, agents and on disk (A)",
        ),
        ("find", "Find in this item or document (Ctrl+F)"),
        ("tree", "Open or close the tree (t)"),
        ("item-pane", "Open or close the item pane (i)"),
        ("outline", "Open or close the outline of the document (o)"),
        (
            "show-selected",
            "Show the selected item in the document (L)",
        ),
        ("reload", "Read the project again (r)"),
        ("pin", "Pin or unpin the focused item (p)"),
        ("pinned", "Pinned items (')"),
        ("pins-search", "Read the pinned items together in Search"),
        ("diff-side", "Diffs inline or side by side (s)"),
        ("diff-text", "Diffs as rich text or as Markdown (v)"),
        ("help", "Keys and help (?)"),
    ];
    // Back to every choice once closed: `'` opens it on the pins alone.
    Effect::new(move |_| {
        if !s.palette.get() {
            s.palette_pins.set(false);
        }
    });
    let pins = Memo::new(move |_| crate::pins::current());
    let results = Memo::new(move |_| {
        let needle = q.get();
        let only = s.palette_pins.get();
        pins.with(|p| s.index.with(|i| choices(i, p, &COMMANDS, &needle, only)))
    });
    let run = move |c: Choice| {
        if c == Choice::Command("pinned", "Pinned items (')") {
            q.set(String::new());
            sel.set(0);
            s.palette_pins.set(true);
            return;
        }
        s.palette.set(false);
        match c {
            Choice::Pin(p) => crate::pins::go(&p),
            Choice::Item(n, ..) => {
                s.focus(&n);
                scroll_to_focus();
            }
            Choice::File(f) => {
                // Its first item focused, as the TUI does.
                let first = s.index.with_untracked(|i| {
                    i.rows
                        .iter()
                        .filter(|r| r.file == f)
                        .min_by_key(|r| r.line)
                        .map(Row::name)
                });
                let mut r = s.route.get_untracked();
                r.persp = Persp::Document;
                r.file = Some(f);
                r.item = first.or(r.item);
                s.go(r);
            }
            Choice::Command(c, _) => match c {
                "theme" => s.theme.update(|t| {
                    *t = match t.as_str() {
                        "auto" => "light".into(),
                        "light" => "dark".into(),
                        _ => "auto".into(),
                    }
                }),
                "files" => s.nav_files.update(|f| *f = !*f),
                "unfold" => fold_whole_tree(false),
                "fold" => fold_whole_tree(true),
                "current" => crate::current::toggle_open(),
                "trace-here" => crate::current::trace_here(),
                "activity" => s.feed.set(true),
                "reload" => s.reload(),
                "pin" => crate::pins::toggle_focused(),
                "pins-search" => crate::pins::read_together(),
                "diff-side" => views::set_diff_side(!views::diff_side_now()),
                "diff-text" => views::set_diff_rich(!s.diff_rich.get_untracked()),
                "find" => {
                    if !crate::find::open() {
                        s.toast(
                            "Find works in an item (Browse) and in a document (Document)",
                            false,
                        );
                    }
                }
                "help" => s.help.set(true),
                "tree" => crate::panes::toggle(Pane::Nav),
                "item-pane" => crate::panes::toggle(Pane::Inspector),
                "outline" => crate::panes::toggle(Pane::Outline),
                "show-selected" => {
                    let here = s.route.with_untracked(|r| r.persp == Persp::Document);
                    if !(here && views::show_selected()) {
                        s.toast(
                            "Show the selected item works in Document, on an item of the document shown",
                            false,
                        );
                    }
                }
                p => {
                    if let Some(p) = Persp::ALL.into_iter().find(|x| x.slug() == p) {
                        if views::available(p, s.served().as_ref()) {
                            s.persp(p);
                        } else {
                            s.toast(views::absent_reason(p), true);
                        }
                    }
                }
            },
        }
    };
    view! {
        <Show when=move || s.palette.get()>
            <div class="overlay" on:click=move |_| s.palette.set(false)>
                <div class="palette" role="dialog" aria-modal="true" aria-label="Go to" on:click=|ev| ev.stop_propagation()>
                    <input node_ref=input type="text"
                        placeholder=move || if s.palette_pins.get() { "Go to a pinned item…" } else { "Go to an item, a document or a command…" }
                        aria-label=move || if s.palette_pins.get() { "Go to pinned" } else { "Go to" }
                        role="combobox" aria-expanded="true" aria-controls="palette-results" aria-autocomplete="list"
                        aria-activedescendant=move || (!results.with(Vec::is_empty)).then(|| format!("palette-{}", sel.get()))
                        prop:value=move || q.get()
                        on:input=move |ev| { q.set(event_target_value(&ev)); sel.set(0); }
                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                            let n = results.with(Vec::len);
                            match ev.key().as_str() {
                                "ArrowDown" => { ev.prevent_default(); sel.update(|x| *x = (*x + 1).min(n.saturating_sub(1))); }
                                "ArrowUp" => { ev.prevent_default(); sel.update(|x| *x = x.saturating_sub(1)); }
                                "Enter" => { if let Some(c) = results.with(|r| r.get(sel.get_untracked()).cloned()) { run(c); } }
                                _ => {}
                            }
                        }/>
                    <ul class="results" id="palette-results" role="listbox" aria-label="Items, documents and commands">
                        {move || results.get().into_iter().enumerate().map(|(i, c)| {
                            let active = sel.get() == i;
                            let c2 = c.clone();
                            let body = match c {
                                Choice::Item(n, t, ty) => view! { <span class="key">{n}</span><span class="title">{t}</span><span class="type">{ty}</span> }.into_any(),
                                Choice::File(f) => {
                                    let (dir, base) = f.rsplit_once('/').map_or((String::new(), f.clone()), |(d, b)| (format!("{d}/"), b.to_string()));
                                    view! { <span class="cmd">{icon(Icon::File)}</span><span class="title" title=f><span class="dir">{dir}</span>{base}</span><span class="type">"doc"</span> }.into_any()
                                }
                                Choice::Pin(p) => {
                                    let (i, ty) = if matches!(p.at, crate::pins::At::Doc | crate::pins::At::OtherDoc(_)) { (Icon::File, "pinned doc") } else { (Icon::Pin, "pinned") };
                                    let title = match p.at {
                                        crate::pins::At::Gone => "— no longer in the project".to_string(),
                                        crate::pins::At::Unavailable => "— its project is not available".to_string(),
                                        _ => p.title.clone(),
                                    };
                                    view! { <span class="cmd">{icon(i)}</span><span class="key">{p.name.clone()}</span><span class="title">{title}</span><span class="type">{ty}</span> }.into_any()
                                }
                                Choice::Command(slug, l) => {
                                    let i = Persp::ALL.into_iter().find(|p| p.slug() == slug).map_or(Icon::Command, persp_icon);
                                    view! { <span class="cmd">{icon(i)}</span><span class="title">{l}</span><span class="type">"command"</span> }.into_any()
                                }
                            };
                            view! { <li role="option" id=format!("palette-{i}") class:active=active aria-selected=active.to_string() on:mousemove=move |_| sel.set(i) on:click=move |_| run(c2.clone())>{body}</li> }
                        }).collect_view()}
                        {move || (s.palette_pins.get() && results.with(Vec::is_empty)).then(|| view! {
                            <li class="muted" role="presentation">{if pins.with(Vec::is_empty) { "No pinned items: p pins the focused item" } else { "No pinned item matches" }}</li>
                        })}
                    </ul>
                </div>
            </div>
        </Show>
    }
}

/// The app's keys, as the help lists them.
pub const KEYS: &[(&str, &str)] = &[
    ("Ctrl+K, /", "go to an item, a document or a command"),
    (
        "Ctrl+F",
        "find in the item or document shown: Enter next, Shift+Enter previous, Esc closes",
    ),
    (
        "1 – 8",
        "Browse, Document, Search, Check, Review, Impact, Log, Model",
    ),
    (
        "↑ ↓, j k",
        "the previous or next item in the tree; the list's row in Search, Log, Impact, Review",
    ),
    (
        "f",
        "filter the tree (text, or a query as in tyr list); in Search, the search box",
    ),
    (
        "Search: ↑ ↓, Space or m, Ctrl+A or *, Esc, b",
        "the next row alone (Shift: more rows), add or take away a row, every match, let every chosen row go, build a query",
    ),
    ("s", "a diff inline or side by side (Log, Impact, Review)"),
    (
        "v",
        "a diff's text as rich text or as Markdown (Log, Impact, Review)",
    ),
    (
        "t, i, o",
        "open or close the tree, the item pane, the outline (Document)",
    ),
    (
        "L",
        "show the selected item again (Document): scrolled back into view, a third down, when you read elsewhere",
    ),
    ("y, Y", "copy the item's key, its id"),
    (
        "p",
        "pin the focused item (in Document without one, the document), or unpin it: your pinned items, above the tree",
    ),
    ("'", "go to a pinned item"),
    (
        ".",
        "trace from the focused item: Current, above the tree, shows its trace (it follows the focus, but not a row chosen in it)",
    ),
    (
        "Tree: ↑ ↓ or j k, Home, End, PgUp PgDn, ← →, Enter, Space",
        "on the tree: the next or previous row (an item focused), the first or last, a page on, fold or unfold (or the row below, the row above), choose the row, fold or unfold",
    ),
    (
        "Current: ↑ ↓ or j k, Home, End, ← →, Enter, .",
        "on the trace: the next or previous row, the first or last, fold or unfold (or the row above), focus its item, trace from it",
    ),
    (
        "Pinned: ↑ ↓ or j k, Home, End, Enter, Delete or p, J K",
        "on a pinned row: the next or previous row, the first or last, go to it, unpin it, move it down or up",
    ),
    (
        "A, a",
        "activity: the last 100 changes by you, agents and on disk since the page opened, with how long ago (as in the terminal UI); those by an agent or on disk in bold until opened or marked seen; Clear empties it",
    ),
    (
        "e",
        "edit the focused item's text (in place in Browse, Document and Search, else in Browse); Ctrl+Enter saves",
    ),
    ("R", "mark the link reviewed (Review)"),
    ("r", "read the project again"),
    ("Alt+← →", "back and forward (the browser's)"),
    ("Esc", "close"),
    ("?", "this help"),
];

#[component]
fn Help() -> impl IntoView {
    let s = store();
    // The dialog takes the focus, so that the keys and screen readers are in it.
    let help_box: NodeRef<leptos::html::Div> = NodeRef::new();
    Effect::new(move |_| {
        if let Some(d) = help_box.get() {
            let _ = d.focus();
        }
    });
    view! {
        <Show when=move || s.help.get()>
            <div class="overlay" on:click=move |_| s.help.set(false)>
                <div class="dialog" role="dialog" aria-modal="true" aria-label="Keys" tabindex="-1" node_ref=help_box on:click=|ev| ev.stop_propagation()>
                    <h2>"Keys"</h2>
                    <dl class="keys">{KEYS.iter().chain(crate::wysiwyg::EDITOR_KEYS).map(|(k, d)| view! { <dt><kbd>{*k}</kbd></dt><dd>{*d}</dd> }).collect_view()}</dl>
                    <h3>"Marks"</h3>
                    <ul class="legend">
                        <li><span class="mark err">{icon(Icon::Error)}</span>"an error"</li>
                        <li><span class="mark warn">{icon(Icon::Warning)}</span>"a warning or a missing link"</li>
                        <li><span class="mark fresh">{icon(Icon::Changed)}</span>"changed by an agent or on disk since you looked"</li>
                        <li><span class="mark fresh">{icon(Icon::Changed)}</span><b>"Bold"</b>" in Activity: a change by an agent or on disk not opened yet"</li>
                    </ul>
                    <p class="muted">"Every view has its own address: copy it to share or bookmark it."</p>
                </div>
            </div>
        </Show>
    }
}

#[component]
fn Feed() -> impl IntoView {
    let s = store();
    // The feed takes the focus when it opens, so that Esc and screen readers are in it.
    let feed_box: NodeRef<leptos::html::Div> = NodeRef::new();
    Effect::new(move |_| {
        if let Some(d) = feed_box.get() {
            let _ = d.focus();
        }
    });
    let new = Memo::new(move |_| {
        let p = s.route.with(|r| r.project.clone());
        s.activity.with(|f| f.new_count(&p))
    });
    // The rows' ages go on while the feed is open.
    let tick = RwSignal::new(0u32);
    if let Ok(h) = set_interval_with_handle(
        move || {
            if s.feed.get_untracked() {
                tick.update(|t| *t = t.wrapping_add(1));
            }
        },
        std::time::Duration::from_secs(30),
    ) {
        on_cleanup(move || h.clear());
    }
    let nothing_to_mark =
        Memo::new(move |_| new.get() == 0 && s.activity.with(|f| f.fresh.is_empty()));
    // Cleared by the user, rather than empty since the page opened.
    let cleared = RwSignal::new(false);
    let close: NodeRef<leptos::html::Button> = NodeRef::new();
    let clear = move |_| {
        s.activity.update(|f| {
            f.clear();
        });
        cleared.set(true);
        // The button goes with the rows it cleared: the focus stays in the feed.
        if let Some(b) = close.get_untracked() {
            let _ = b.focus();
        }
    };
    view! {
        <Show when=move || s.feed.get()>
            <div class="feed" role="dialog" aria-label="Activity" tabindex="-1" node_ref=feed_box>
                <div class="feed-head">
                    <h2>"Activity"{move || (new.get() > 0).then(|| view! { " " <span class="feed-new">{format!("{} new", new.get())}</span> })}</h2>
                    <button class="sm ghost" on:click=move |_| s.mark_all_seen()
                        disabled=move || nothing_to_mark.get()
                        title="Mark every change seen: the rows and the items' marks">{icon(Icon::Eye)}"Mark all seen"</button>
                    <button class="sm ghost" on:click=clear disabled=move || s.activity.with(|f| f.rows.is_empty())
                        title="Empty the list (the ● marks stay)">{icon(Icon::ListX)}"Clear"</button>
                    <button class="icon sm feed-close" node_ref=close on:click=move |_| s.feed.set(false) aria-label="Close" title="Close (Esc)">{icon(Icon::X)}</button>
                </div>
                <Show when=move || !s.activity.with(|f| f.rows.is_empty()) fallback=move || if cleared.get() {
                    let still = match s.activity.with(|f| f.fresh.len()) {
                        0 => String::new(),
                        1 => " 1 item is still marked ●: the Changed filter lists it.".to_string(),
                        n => format!(" {n} items are still marked ●: the Changed filter lists them."),
                    };
                    empty_state(Icon::ListX, "Cleared", format!("New changes show here.{still}")).into_any()
                } else {
                    empty_state(Icon::Activity, "Nothing yet", "Changes by agents (MCP), on disk and here are listed as they happen.").into_any()
                }>
                    // Rows by their number: a row opened or a new change leaves the others
                    // (and the keyboard's focus) in place.
                    <ul class="activity"><For each=move || s.activity.with(|f| f.rows.clone()) key=|a| a.n children=move |a| activity_row(a, tick)/></ul>
                    <p class="feed-foot">{format!("The last {ACTIVITY_KEPT} changes since this page opened")}</p>
                </Show>
            </div>
        </Show>
    }
}

/// A row of the activity: new (bold, a leading ●) while by others and not opened yet.
fn activity_row(a: crate::state::Activity, tick: RwSignal<u32>) -> impl IntoView {
    let s = store();
    let src = a.by.word();
    let i = match a.by {
        By::Agent => Icon::Bot,
        By::Disk => Icon::Disk,
        By::You => Icon::User,
    };
    let n = a.n;
    let inert = a.items.is_empty();
    let at = a.at;
    // Counted again when the feed opens or changes, and every 30 s while it is open.
    let time = move || {
        s.activity.track();
        tick.track();
        crate::state::ago(at, (js_sys::Date::now() / 1000.0) as u64)
    };
    let is_new = Memo::new(move |_| {
        let p = s.route.with(|r| r.project.clone());
        s.activity.with(|f| {
            (f.rows.iter())
                .find(|x| x.n == n)
                .is_some_and(|x| f.is_new(x, &p))
        })
    });
    let a = StoredValue::new(a);
    let summary = move || {
        s.index
            .with(|i| a.with_value(|a| a.summary(|id| i.find(id).map(Row::name))))
    };
    // The whole row goes to the (first) item it changed, and is seen.
    view! {
        <li class:inert=inert class:new=move || is_new.get() on:click=move |_| if selecting() { s.open_activity(n); }>
            {move || if is_new.get() {
                view! { <span class="mark fresh" title="New: not opened yet">{icon(Icon::Changed)}</span> }.into_any()
            } else {
                view! { <span class="mark"></span> }.into_any()
            }}
            <span class=format!("src {src}") title=format!("Changed by {src}")>{icon(i)}{src}</span>
            <a class="summary" href="#" on:click=|ev| ev.prevent_default()
                aria-label=move || if is_new.get() { format!("New: {}", summary()) } else { summary() }>{summary}</a>
            <span class="time">{time}</span>
        </li>
    }
}

/// Requests from agents (`tyr point`) to look at places: offered, never followed on their
/// own. A card per request waiting (those put off only while the ⚑ list is open); the one
/// being gone through folds to a bar.
#[component]
fn Requests() -> impl IntoView {
    let s = store();
    view! {
        <div class="requests" role="region" aria-label="Pointed out by agents" aria-live="polite">
            {move || {
                let open = s.requests_open.get();
                let touring = s.touring.get();
                let now = (js_sys::Date::now() / 1000.0) as u64;
                s.requests.get().into_iter()
                    .filter(|r| open || (r.answer.waiting() && (r.answer == Answer::Open || touring.as_deref() == Some(&r.request))))
                    .map(|r| if touring.as_deref() == Some(&r.request) && !open {
                        tour_bar(r).into_any()
                    } else {
                        request_card(r, now).into_any()
                    })
                    .collect_view()
            }}
        </div>
    }
}

/// The icon of a kind of place: the perspective it opens.
fn place_icon(p: &tyr_core::api::point::Place) -> Icon {
    use tyr_core::api::point::Place;
    match p {
        Place::Item { .. } => Icon::Browse,
        Place::Document { .. } => Icon::Document,
        Place::Perspective { .. } => Icon::Eye,
        Place::Link { .. } => Icon::Review,
        Place::Change { .. } => Icon::Impact,
        Place::Problems { .. } => Icon::Check,
        Place::Unknown => Icon::Help,
    }
}

/// The places' order and state: how many seen, the next to see.
fn progress(r: &PointRequest) -> (usize, usize, Option<usize>) {
    let seen = r.marks.iter().filter(|m| m.seen || m.settled).count();
    (seen, r.targets.len(), r.next())
}

/// "Pin these": a request's items and documents pinned in its order.
fn pin_these(project: String, refs: Vec<String>) -> Option<impl IntoView> {
    (!refs.is_empty()).then(|| view! {
        <button class="sm ghost" title="Pin every item and document these places name"
            on:click=move |_| crate::pins::pin_all(project.clone(), refs.clone())>{icon(Icon::Pin)}"Pin these"</button>
    })
}

fn request_card(r: PointRequest, now: u64) -> impl IntoView {
    let s = store();
    let (seen, n, next) = progress(&r);
    let id = r.request.clone();
    let html = r.message.as_deref().map(|m| markdown(m, false));
    let places = r.targets.iter().enumerate().map(|(k, t)| {
        let m = r.marks.get(k).cloned().unwrap_or_default();
        let r2 = r.clone();
        // A pin for a place that names an item or a document.
        let pin = t.place.pin_ref().map(|reference| {
            let project = r.project.clone();
            let label = format!("Pin {reference}");
            view! {
                <button class="icon xs ghost req-pin" title=label.clone() aria-label=label
                    on:click=move |ev| { ev.stop_propagation(); crate::pins::pin_all(project.clone(), vec![reference.clone()]); }>
                    {icon(Icon::Pin)}
                </button>
            }
        });
        let tick = if m.seen { icon(Icon::Tick).into_any() } else { view! { <span>{k + 1}</span> }.into_any() };
        view! {
            <li class:seen=m.seen class:settled=m.settled class:next=next == Some(k)
                on:click=move |_| if selecting() { s.go_place(&r2, k) }
                title="Go there">
                <span class="req-tick" aria-label=if m.seen { "seen" } else { "not seen" }>{tick}</span>
                <span class="req-place">
                    <span class="req-kind" title=t.place.kind()>{icon(place_icon(&t.place))}</span>
                    <span class="req-label">{t.place.label()}</span>
                    {m.since.clone().map(|x| view! { <span class="req-since">{x}</span> })}
                    {t.note.clone().map(|x| view! { <span class="req-note">{x}</span> })}
                </span>
                {pin}
            </li>
        }
    }).collect_view();
    let (r1, id1, id2, id3) = (r.clone(), id.clone(), id.clone(), id);
    // Every place that names an item or a document, in the request's order.
    let refs: Vec<String> = (r.targets.iter())
        .filter_map(|t| t.place.pin_ref())
        .collect();
    let (refs2, pin_project, pin_project2) = (refs.clone(), r.project.clone(), r.project.clone());
    let go_label = match (n, seen) {
        (1, _) => "Go there",
        (_, 0) => "Start",
        _ => "Next",
    };
    view! {
        <div class="request">
            <div class="req-from">{icon(Icon::Flag)}{format!("{} · {}", r.from, crate::state::ago(r.asked, now))}
                {(r.answer != Answer::Open).then(|| view! { <span class="req-state">{r.answer.name()}</span> })}
            </div>
            {html.map(|h| view! { <div class="md req-msg" on:click=follow_refs inner_html=h></div> })}
            <ol class="req-places" aria-label=format!("{}, {seen} seen", counted(n, "place", "places"))>{places}</ol>
            {(!r.answer.waiting()).then(|| view! { <div class="form-actions">{pin_these(pin_project, refs)}</div> })}
            {r.answer.waiting().then(|| view! { <div class="form-actions">
                {match next {
                    Some(k) => view! {
                        <button class="sm primary" on:click=move |_| s.go_place(&r1, k)>{go_label}</button>
                        <button class="sm" on:click=move |_| s.answer(&id1, "done")>"Done"</button>
                    }.into_any(),
                    None => view! {
                        <button class="sm primary" on:click=move |_| s.answer(&id1, "done")>"Done"</button>
                    }.into_any(),
                }}
                {(r.answer != Answer::Later).then(|| view! {
                    <button class="sm" on:click=move |_| s.answer(&id2, "later") title="Keep it behind the ⚑ in the header">"Later"</button>
                })}
                <button class="sm ghost" on:click=move |_| s.answer(&id3, "dismissed")>"Dismiss"</button>
                {pin_these(pin_project2, refs2)}
            </div> })}
        </div>
    }
}

/// The request being gone through, folded: where one is, Next and Done.
fn tour_bar(r: PointRequest) -> impl IntoView {
    let s = store();
    let (seen, n, next) = progress(&r);
    let (r1, id1) = (r.clone(), r.request.clone());
    view! {
        <div class="request tour" aria-label="The request you are going through">
            <div class="req-from">{icon(Icon::Flag)}{format!("{seen} of {n} seen · {}", r.from)}</div>
            <div class="form-actions">
                {next.map(|k| view! { <button class="sm primary" on:click=move |_| s.go_place(&r1, k)>"Next"</button> })}
                <button class="sm" class:primary=next.is_none() on:click=move |_| s.answer(&id1, "done")>"Done"</button>
                <button class="sm ghost" on:click=move |_| s.touring.set(None) title="Show the message and the places">"Show"</button>
            </div>
        </div>
    }
}

#[component]
fn Toasts() -> impl IntoView {
    let s = store();
    view! {
        <div class="toasts" role="status" aria-live="polite">
            {move || s.toasts.get().into_iter().map(|t| view! {
                <div class="toast" class:error=t.error class:warn=t.warn>{icon(if t.error { Icon::Error } else if t.warn { Icon::Warning } else { Icon::Tick })}<span>{t.text}</span></div>
            }).collect_view()}
        </div>
    }
}

/// The check chip's title: "The check: 1 error, 2 warnings".
pub fn check_title(errors: usize, warnings: usize) -> String {
    format!(
        "The check: {}, {}",
        counted(errors, "error", "errors"),
        counted(warnings, "warning", "warnings")
    )
}

/// `n` and the words for it: "1 place", "2 places".
pub fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The name of the header's ⚑ button: the requests still waiting, "1 request from an
/// agent", "3 requests from agents"; with none waiting, the answered ones kept behind it.
pub fn requests_label(waiting: usize) -> String {
    match waiting {
        0 => "Requests from agents: none waiting".into(),
        1 => "1 request from an agent".into(),
        n => format!("{n} requests from agents"),
    }
}

/// This file's code, for the tests that read it: once it is split, its parts first, then
/// this file, so that what comes before the first `#[cfg(test)]` (here) is all the code.
#[cfg(test)]
pub(crate) const SOURCE: &str = include_str!("shell.rs");

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="79c7de1d-8873-49d6-9ca9-fc600f1fc204" type="unittest">
    /// The project selector's tooltip says whose project the chosen one is: the opened
    /// one; an external, whose changes are written to its files; one the model marks
    /// `readonly: true`, where it is changed; with `--readonly`, that nothing is written.
    /// Only a marked external says read-only in its option.
    /// <tyr-link type="verifies" target="7b4848bb-70eb-4bc8-aa63-9f39fa5f1bde"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_project_selector_says_whose_project_it_is() {
        let p = |home: bool, dir: Option<&str>| tyr_core::api::wire::ServedProject {
            id: if home { "a/home" } else { "a/lib" }.into(),
            name: if home { "Home" } else { "Library" }.into(),
            home,
            readonly: dir.is_some(),
            maintained_in: dir.map(str::to_string),
            revision: 1,
            vcs: false,
            review: false,
            unavailable: None,
        };
        assert_eq!(
            project_title(&p(true, None), "Home", false),
            "Home: the opened project"
        );
        assert_eq!(
            project_title(&p(false, None), "Home", false),
            "Library (a/lib): an external project of Home, with its own model; changes here \
             are written to its files"
        );
        assert_eq!(
            project_title(&p(false, Some("/src/lib")), "Home", false),
            "Library (a/lib): an external project of Home, read-only here: this project's \
             model marks it readonly: true; it is changed in /src/lib"
        );
        assert!(
            project_title(&p(true, None), "Home", true)
                .ends_with("; read-only (started with --readonly)")
        );
        assert!(
            project_title(&p(false, None), "Home", true)
                .ends_with("; read-only (started with --readonly)")
        );
        let top = crate::shell::SOURCE;
        let top = &top[top.find("<select class=\"project\"").unwrap()..];
        assert!(top[..2000].contains("if p.maintained_in.is_some() { \" · read-only\" }"));
    }

    /// <tyr-item id="ac04bc32-69a6-4adc-a721-f10135ec4f9c" type="unittest">
    /// The tree builds only the rows in view and some on either side, never past the
    /// ends: a few dozen of 6000 wherever it is scrolled.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    /// <tyr-item id="a2fb4a67-7882-4fe5-8a45-97b469c59323" type="unittest">
    /// The check chip's name gives the counts in words, one in the singular.
    /// <tyr-link type="verifies" target="4d1f3f2c-4756-49f2-88c2-869a0dbbcabe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn check_chip_named_in_words() {
        assert_eq!(check_title(1, 1), "The check: 1 error, 1 warning");
        assert_eq!(check_title(0, 2), "The check: 0 errors, 2 warnings");
    }

    /// <tyr-item id="93d61b22-ae11-41d0-93b5-545cbc1f37b3" type="unittest">
    /// The header's ⚑ button is named by the requests waiting, one in the singular ("1
    /// request from an agent"), and a request's places are counted the same way.
    /// <tyr-link type="verifies" target="1272fa10-0145-45ed-927c-01ffd8ca78a4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn requests_counted_in_words() {
        assert_eq!(requests_label(1), "1 request from an agent");
        assert_eq!(requests_label(3), "3 requests from agents");
        assert_eq!(requests_label(0), "Requests from agents: none waiting");
        assert_eq!(counted(1, "place", "places"), "1 place");
        assert_eq!(counted(2, "place", "places"), "2 places");
    }

    /// <tyr-item id="241e5091-92f2-49ef-aaa5-2d0f20a19d65" type="unittest">
    /// The tree never moves by itself: its rows are placed in a box as tall as all of
    /// them, the browser does not anchor its scroll position to a row, and only the tree
    /// scrolls itself to the focus, at once.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_rows_do_not_anchor() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            let at = css
                .find(&format!("\n{sel} {{"))
                .unwrap_or_else(|| panic!("no {sel}"));
            css[at..].split('}').next().unwrap_or("").to_string()
        };
        assert!(rule(".tree").contains("overflow-anchor: none"));
        assert!(rule(".tree .row").contains("position: absolute"));
        assert!(rule(".tree-rows").contains("position: relative"));
        assert!(!css.contains("scroll-behavior: smooth"));
        let shell = crate::shell::SOURCE;
        let f = &shell[shell.find("pub fn scroll_to_focus").unwrap()..];
        let f = &f[..f.find("\n}\n").unwrap()];
        assert!(f.contains(r#"closest(".tree, .cur-list")"#) && f.contains("continue"));
    }

    /// <tyr-item id="1bfc2d1b-7ac6-4ba9-bdd4-163befc8fa52" type="unittest">
    /// The tree is one tab stop, as Current: the tree itself takes the keyboard and names
    /// its row in `aria-activedescendant`; no row, twisty or file link is a tab stop.
    /// <tyr-link type="verifies" target="3d76b149-97b0-4937-88ef-cd7c5bf5799c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_is_one_tab_stop() {
        let shell = crate::shell::SOURCE;
        let nav = &shell[shell.find("fn Navigator()").unwrap()..];
        let nav = &nav[..nav.find("\n}\n").unwrap()];
        let tree = &nav[nav.find(r#"<div class="tree" role="tree""#).unwrap()..];
        let head = &tree[..tree.find("on:scroll").unwrap()];
        assert!(head.contains(r#"tabindex="0""#) && head.contains("aria-activedescendant"));
        assert!(head.contains("on:keydown=on_key"));
        let body = &tree[tree.find("on:scroll").unwrap()..];
        assert!(!body.contains(r#"tabindex="0""#) && !body.contains("tabindex=if"));
        assert_eq!(
            body.matches(r#"<button class="twisty" tabindex="-1""#)
                .count(),
            body.matches(r#"<button class="twisty""#).count()
        );
        assert!(body.contains(r##"<a class="title" href="#" tabindex="-1""##));
    }

    /// <tyr-item id="0c014a2e-0d7c-482e-994e-831906bb899b" type="unittest">
    /// The tree's close button is in the pane's head at its very top, with the pane's
    /// name, above the pinned items and Current, as the inspector's is at its top; the
    /// buttons that fold, unfold and show obsolete items act on the tree alone and sit in
    /// the tree's own head, beside By trace | By files; the ready-made filters sit inside
    /// the filter box, at its right end, with no "All" (the chip's × and Esc let go).
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_closes_from_its_top() {
        let shell = crate::shell::SOURCE;
        let nav = &shell[shell.find("fn Navigator()").unwrap()..];
        let nav = &nav[nav.find("view! {").unwrap()..nav.find("\n}\n").unwrap()];
        let at = |s: &str| nav.find(s).unwrap_or_else(|| panic!("no {s}"));
        let close = at("{crate::panes::close_button(Pane::Nav)}");
        assert!(at(r#"<div class="nav-head-row">"#) < close);
        assert!(close < at("<crate::pins::PinnedSection/>"));
        assert!(at("<crate::pins::PinnedSection/>") < at("<crate::current::CurrentSection/>"));
        assert!(at("<crate::current::CurrentSection/>") < at(r#"<div class="nav-top">"#));
        assert_eq!(nav.matches("close_button(Pane::Nav)").count(), 1);
        let head = &nav[at(r#"<div class="nav-head-row">"#)..at("<crate::pins::PinnedSection/>")];
        assert!(!head.contains("Fold the tree around the focused item"));
        let tree_head = &nav[at(r#"<div class="nav-top">"#)..at(r#"<label class="field-icon""#)];
        assert!(tree_head.contains(r#"aria-label="Tree layout""#));
        assert!(tree_head.contains("Fold the tree around the focused item"));
        assert!(tree_head.contains("Show obsolete items"));
        let filter = &nav[at(r#"<label class="field-icon""#)..at("</label>")];
        assert!(filter.contains(r#"<input id="filter""#));
        assert!(filter.contains(r#"<span class="quick""#) && filter.contains("Quick::Changed"));
        assert!(!nav.contains(r#">"All"</button>"#));
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(".nav-head-row { height: 28px; flex: none;"));
        assert!(css.contains(".quick { position: absolute; right: 3px;"));
    }

    #[test]
    fn tree_builds_the_rows_in_view() {
        assert_eq!(in_view(6000, 0, 900), (0, 94));
        let (first, last) = in_view(6000, 100 * ROW_H, 900);
        assert_eq!(first, 100 - OVERSCAN);
        assert!(last > 100 + 900 / ROW_H && last - first < 120);
        assert_eq!(in_view(6000, 6000 * ROW_H, 900).1, 6000);
        assert_eq!(in_view(10, 5000, 900), (0, 10));
        assert_eq!(in_view(0, 0, 0), (0, 0));
    }

    /// The colours of a theme in tyr.css: `--name: #rrggbb` in the block from `start`.
    fn colours(css: &str, start: &str) -> std::collections::HashMap<String, String> {
        let at = css.find(start).unwrap();
        let block = &css[at..at + css[at..].find('}').unwrap()];
        block
            .split(['{', ';', '\n'])
            .filter_map(|d| {
                let (k, v) = d.trim().strip_prefix("--")?.split_once(':')?;
                let v = v.trim();
                (v.len() == 7 && v.starts_with('#')).then(|| (k.trim().to_string(), v.to_string()))
            })
            .collect()
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let lum = |h: &str| {
            let c = |i: usize| {
                let x = f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap()) / 255.0;
                if x <= 0.03928 {
                    x / 12.92
                } else {
                    ((x + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * c(1) + 0.7152 * c(3) + 0.0722 * c(5)
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// <tyr-item id="0125346a-0c48-4cdd-9e68-32f6cad9e297" type="unittest">
    /// In the light and the dark theme, text, muted text and the colours of links, errors,
    /// warnings and success have a contrast of at least 4.5:1 against the backgrounds they
    /// are shown on, and the edges of inputs and buttons at least 3:1.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn colours_have_contrast() {
        let css = include_str!("../static/tyr.css");
        // The dark theme is written twice (chosen, and as the system's): the same both times.
        assert_eq!(
            colours(css, ":root[data-theme=\"auto\"] {"),
            colours(css, ":root[data-theme=\"dark\"] {")
        );
        for theme in [":root {", ":root[data-theme=\"dark\"] {"] {
            let c = colours(css, theme);
            let text = [
                ("text", "bg"),
                ("text", "panel"),
                ("muted", "bg"),
                ("muted", "panel"),
                ("muted", "panel-2"),
                ("accent", "panel"),
                ("accent", "accent-soft"),
                ("err", "panel"),
                ("err", "err-soft"),
                ("warn", "panel"),
                ("warn", "warn-soft"),
                ("ok", "panel"),
                ("ok", "ok-soft"),
                ("text", "mark-ins"),
                ("text", "mark-del"),
            ];
            for (fg, bg) in text {
                let r = contrast(&c[fg], &c[bg]);
                assert!(r >= 4.5, "{theme} {fg} on {bg}: {r:.2}");
            }
            for bg in ["bg", "panel", "panel-2"] {
                let r = contrast(&c["control"], &c[bg]);
                assert!(r >= 3.0, "{theme} control on {bg}: {r:.2}");
            }
        }
    }

    /// <tyr-item id="a1e11922-e074-44d4-9751-8cb8bb00b8f3" type="unittest">
    /// The style sheet takes its colours from the theme (no colour written outside the
    /// theme blocks), and every font file the font sheet names is shipped with the app.
    /// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn styles_use_the_theme_and_shipped_fonts() {
        let css = include_str!("../static/tyr.css");
        let themes_end = css.find("/* Base */").unwrap();
        for (n, line) in css[themes_end..].lines().enumerate() {
            let hex = line.match_indices('#').any(|(i, _)| {
                let rest = &line[i + 1..];
                rest.len() >= 3
                    && rest[..3].chars().all(|c| c.is_ascii_hexdigit())
                    && !line[..i].ends_with('[')
            });
            assert!(
                !hex && !line.contains("rgb"),
                "a colour outside the theme, line {}: {line}",
                n + 1
            );
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("static/fonts");
        let fonts = std::fs::read_to_string(dir.join("fonts.css")).unwrap();
        let mut n = 0;
        for part in fonts.split("url(\"").skip(1) {
            let file = &part[..part.find('"').unwrap()];
            assert!(dir.join(file).is_file(), "{file}");
            n += 1;
        }
        assert!(n >= 20, "{n} fonts");
    }

    /// <tyr-item id="d4989c6b-2d3e-498a-9fe6-35ed1dc5eb3b" type="unittest">
    /// The search finds documents by their path, a match in the file name first, opened
    /// as a document; with nothing typed it offers the commands, the items, then the
    /// documents.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn search_finds_documents_by_path() {
        let row = |id: &str, key: &str, file: &str| Row::test(id, key, file, 1, &[]);
        let idx = Index::new(
            vec![
                row("a1", "REQ-1", "reqs/area/0001-Requirements_Example_Area.md"),
                row("a2", "REQ-2", "reqs/area/0001-Requirements_Example_Area.md"),
                row("a3", "REQ-3", "reqs/example/other.md"),
            ],
            Default::default(),
            1,
        );
        let cmds = [("help", "Keys and help (?)")];
        let found = choices(&idx, &[], &cmds, "example area", false);
        assert_eq!(
            found.first(),
            Some(&Choice::File(
                "reqs/area/0001-Requirements_Example_Area.md".into()
            ))
        );
        // One choice per document, not per item in it.
        let docs = |v: &[Choice]| v.iter().filter(|c| matches!(c, Choice::File(_))).count();
        assert_eq!(docs(&choices(&idx, &[], &cmds, "", false)), 2);
        // Words of the folder and the file name, as typed.
        assert!(matches!(
            choices(&idx, &[], &cmds, "example other", false).first(),
            Some(Choice::File(f)) if f == "reqs/example/other.md"
        ));
        // A match in the file name beats one in the folder.
        let found = choices(&idx, &[], &cmds, "example", false);
        let files: Vec<_> = found
            .iter()
            .filter_map(|c| match c {
                Choice::File(f) => Some(f.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(files[0], "reqs/area/0001-Requirements_Example_Area.md");
        // Typed as a path is written.
        for typed in ["other.md", "example/other", "Example_Area"] {
            assert!(
                choices(&idx, &[], &cmds, typed, false)
                    .iter()
                    .any(|c| matches!(c, Choice::File(_))),
                "{typed}"
            );
        }
        // Nothing typed: commands, documents, items.
        let all = choices(&idx, &[], &cmds, "", false);
        assert!(matches!(all[0], Choice::Command(..)));
        assert!(matches!(all[1], Choice::File(_)));
        assert!(matches!(all.last(), Some(Choice::Item(..))));
    }

    /// <tyr-item id="3e7a91c5-48d2-4f06-9b3a-c51e7d2f8a64" type="unittest">
    /// With nothing typed the palette offers the pinned items first, in the user's order;
    /// `'` offers them alone, those matching what is typed; the help lists `p` and `'`, and
    /// the palette has their commands.
    /// <tyr-link type="verifies" target="44c909e4-ecc2-4993-b474-429a81e5337d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_palette_offers_pins_first() {
        let idx = Index::new(
            vec![
                Row::test("a1", "REQ-1", "a.md", 1, &[]),
                Row::test("a2", "REQ-2", "a.md", 9, &[]),
            ],
            Default::default(),
            1,
        );
        let pin = |name: &str, title: &str| crate::pins::PinRow {
            reference: name.into(),
            name: name.into(),
            item: name.into(),
            id: name.into(),
            title: title.into(),
            ty: "req".into(),
            status: None,
            file: "a.md".into(),
            line: 1,
            obsolete: false,
            at: crate::pins::At::Here,
        };
        let pins = [pin("REQ-2", "Brakes"), pin("REQ-1", "Lights")];
        let cmds = [("help", "Keys and help (?)")];
        let names = |v: &[Choice]| -> Vec<String> {
            v.iter()
                .map(|c| match c {
                    Choice::Pin(p) => format!("pin {}", p.name),
                    Choice::Item(n, ..) => n.clone(),
                    Choice::File(f) => f.clone(),
                    Choice::Command(c, _) => c.to_string(),
                })
                .collect()
        };
        assert_eq!(
            names(&choices(&idx, &pins, &cmds, "", false)),
            ["pin REQ-2", "pin REQ-1", "help", "a.md", "REQ-1", "REQ-2"]
        );
        // Typed: no group of pins, the items match as ever.
        assert!(
            !names(&choices(&idx, &pins, &cmds, "req", false))
                .iter()
                .any(|n| n.starts_with("pin"))
        );
        assert_eq!(
            names(&choices(&idx, &pins, &cmds, "", true)),
            ["pin REQ-2", "pin REQ-1"]
        );
        assert_eq!(
            names(&choices(&idx, &pins, &cmds, "light", true)),
            ["pin REQ-1"]
        );
        assert!(choices(&idx, &[], &cmds, "", true).is_empty());
        assert!(KEYS.iter().any(|(k, _)| *k == "p"));
        assert!(KEYS.iter().any(|(k, _)| *k == "'"));
        let code = crate::shell::SOURCE;
        assert!(code.contains("(\"pin\", \"Pin or unpin the focused item (p)\")"));
        assert!(code.contains("(\"pinned\", \"Pinned items (')\")"));
        assert!(code.contains("\"p\" => crate::pins::toggle_focused(),"));
    }

    /// <tyr-item id="7b62db94-b510-4cff-8dcf-d79dd33ded50" type="unittest">
    /// Under 760 px the panes stack in one column that no row wider than the window (a
    /// Log commit, say) can widen: the column is `minmax(0, 1fr)`, not `1fr`.
    /// <tyr-link type="verifies" target="9e392d94-7d34-4330-a2ee-efde650d912e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn stacked_panes_stay_inside_the_window() {
        let css = include_str!("../static/tyr.css");
        let narrow = css
            .split("@media (max-width: 759.98px) {")
            .skip(1)
            .map(|b| b.split("\n}").next().unwrap_or(""))
            .collect::<String>();
        assert!(narrow.contains(".split { grid-template-columns: minmax(0, 1fr); }"));
        assert!(!narrow.contains("grid-template-columns: 1fr;"));
    }

    /// <tyr-item id="cd9a91a3-e17b-4c5c-8359-d92baf591d0a" type="unittest">
    /// The loading icon is tyr's mark: it shows only after a delay, then turns about its
    /// stem, eased, and rests, starting with the turn; under reduced motion it pulses and
    /// does not turn; the views say what they read in the TUI's words, as a status.
    /// Current, which keeps its rows for the delay first, shows it at once after them, not
    /// after a second delay.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn loading_waits_and_spins_still_when_asked() {
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(
            "--spin-delay: 200ms; --spin-time: .7s; --spin-pause: .7s; --spin-ease: cubic-bezier(.65, 0, .35, 1);"
        ));
        for k in ["tyr-appear", "tyr-yaw", "tyr-pulse"] {
            assert!(css.contains(&format!("@keyframes {k} ")), "{k}");
        }
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.trim_start().starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".loading").contains("var(--spin-delay) both"));
        let spin = rule("svg.spin");
        assert!(spin.contains("tyr-appear .15s ease-out var(--spin-delay) both"));
        // The turn starts after the same delay, with the turn and not the rest.
        assert!(spin.contains(
            "tyr-yaw calc(var(--spin-time) + var(--spin-pause)) var(--spin-ease) var(--spin-delay) infinite"
        ));
        let yaw = rule("@keyframes tyr-yaw");
        assert!(yaw.contains("0% { transform: perspective(4em) rotateY(0deg); }"));
        assert!(yaw.contains("50%, 100% { transform: perspective(4em) rotateY(360deg); }"));
        let still = css
            .split("@media (prefers-reduced-motion: reduce) {")
            .nth(1)
            .and_then(|b| b.split("\n}").next())
            .expect("a block for reduced motion");
        assert!(still.contains("svg.spin") && still.contains("tyr-pulse"));
        assert!(
            !still.contains("tyr-yaw") && !still.contains("rotate"),
            "it still turns under reduced motion"
        );
        let shell = crate::shell::SOURCE;
        assert!(shell.contains(
            r#"<span class="loading" role="status">{crate::icons::spinner()}{what}</span>"#
        ));
        let icons = include_str!("icons.rs");
        let spinner = &icons[icons.find("pub fn spinner()").unwrap()..];
        assert!(spinner[..spinner.find("</svg>").unwrap()].contains("inner_html=MARK"));
        assert!(css.contains(".waited { --spin-delay: 0ms; }"));
        let current = include_str!("current.rs");
        assert!(current.contains(
            r#"<p class="muted pad cur-note" class:waited=slow>{crate::shell::loading("Reading the trace…")}</p>"#
        ));
        let views = crate::views::SOURCE;
        for words in ["Comparing…", "Reading links to review…", "Reading history…"] {
            assert!(
                views.contains(&format!("loading_block(\"{words}\")")),
                "{words}"
            );
        }
    }

    /// <tyr-item id="4413dc1e-3647-4b1b-b2fc-f45ca5c86bb1" type="unittest">
    /// The page shows tyr's mark and name, hidden from screen readers, and "Loading tyr…"
    /// as a status from its first paint, without an inline script, and says why when the
    /// app cannot start.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn page_shows_the_loader_before_the_app() {
        let page = include_str!("../static/index.html");
        let body = &page[page.find("<body>").unwrap()..];
        assert!(
            body.contains(r#"<div id="boot" class="boot" role="status""#),
            "{page}"
        );
        assert!(body.contains(concat!(
            r#"<span class="yaw busy" aria-hidden="true"><svg class="mark" viewBox="0 0 32 32" "#,
            r#"fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" "#,
            r#"stroke-linejoin="round" aria-hidden="true" focusable="false">"#
        )));
        assert!(body.contains(&format!(
            "{}</svg><span class=\"word\"><span>t</span><span>y</span><span>r</span></span></span><span>Loading tyr…</span>",
            crate::icons::MARK
        )));
        assert!(!page.contains("<script>") && page.matches("<script").count() == 1);
        let boot = include_str!("../static/boot.js");
        assert!(boot.contains(".catch(") && boot.contains("tyr could not start: "));
        assert!(boot.contains("run `tyr webui` again") && body.contains("<noscript>"));
        assert!(crate::shell::SOURCE.contains(r#"get_element_by_id("boot")"#));
    }

    /// <tyr-item id="68ca84a4-a87c-4943-a7d8-57fb42c50c31" type="unittest">
    /// The mark and the name turn one part after another, in the order mark, t, y, r,
    /// each eased and after the same delay as the loading icon, then rest; under reduced
    /// motion each part fades in its turn and none turns.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_name_turns_one_part_after_another() {
        let css = include_str!("../static/tyr.css");
        let line = |start: &str| {
            css.lines()
                .find(|l| l.trim_start().starts_with(start))
                .unwrap_or_else(|| panic!("no line {start}"))
        };
        assert!(line("--spin-name: 2.075s;").contains("--spin-lg: 40px;"));
        // Each part's turn starts later and ends later than the one before.
        let mut last = (-1.0, -1.0);
        for n in 0..4 {
            let k = line(&format!("@keyframes tyr-yaw-{n} {{"));
            let pcts: Vec<f64> = k
                .split(['{', ',', ' '])
                .filter_map(|w| w.strip_suffix('%')?.parse().ok())
                .collect();
            let (from, to) = if n == 0 {
                (0.0, pcts[1])
            } else {
                (pcts[1], pcts[2])
            };
            assert!(from > last.0 && to > last.1 && to < 100.0, "{k}");
            assert!(k.contains("rotateY(0deg)") && k.contains("rotateY(360deg)"));
            last = (from, to);
            let part = if n == 0 {
                ".yaw.busy > svg.mark".to_string()
            } else {
                format!(".yaw.busy .word > :nth-child({n})")
            };
            assert!(line(&format!("{part} {{")).contains(&format!(
                "animation: tyr-yaw-{n} var(--spin-name) var(--spin-ease) var(--spin-delay) infinite;"
            )));
            assert!(css.contains(&format!(
                "  {part} {{ animation-name: tyr-calm-{n}; animation-timing-function: ease-in-out; }}"
            )));
            assert!(line(&format!("@keyframes tyr-calm-{n} {{")).contains("{ opacity: .3; }"));
        }
        // The rest: the last letter is still for a third of the cycle (.7 s of 2.075 s).
        assert!((100.0 - last.1) / 100.0 * 2.075 > 0.69);
        let still = css
            .split("@media (prefers-reduced-motion: reduce) {")
            .nth(1)
            .and_then(|b| b.split("\n}").next())
            .expect("a block for reduced motion");
        assert!(!still.contains("tyr-yaw") && !still.contains("rotate"));
    }

    /// <tyr-item id="f118b344-82e3-46d2-9d8e-7e974712707e" type="unittest">
    /// The top bar's mark and name turn while any request is on its way, counted from
    /// sent to answered, failed or dropped; when the requests end they turn on to the end
    /// of the turn in progress, by the stylesheet's timings, and stop at once if they have
    /// not shown yet or rest; screen readers hear the name once.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_brand_turns_while_reading_and_stops_at_rest() {
        // Not shown yet, a turn not yet begun, at rest: it stops at once.
        for ms in [
            0.0,
            150.0,
            200.0,
            230.0,
            200.0 + 1500.0,
            200.0 + 2075.0 + 1440.0,
        ] {
            assert_eq!(brand_finish_in(ms), 0.0, "{ms}");
        }
        // Mid-turn, in the first cycle and a later one: to the end of the last letter's turn.
        assert_eq!(brand_finish_in(200.0 + 700.0), 725.0);
        assert_eq!(brand_finish_in(200.0 + 2.0 * 2075.0 + 1000.0), 425.0);
        assert_eq!(brand_finish_in(200.0 + 1390.0), 35.0);
        // The numbers are the stylesheet's.
        let css = include_str!("../static/tyr.css");
        assert!(css.contains("--spin-delay: 200ms;") && css.contains("--spin-name: 2.075s;"));
        assert_eq!(SPIN_DELAY, 200.0);
        assert!(css.contains("66.265%, 100% { transform: perspective(4em) rotateY(360deg); }"));
        assert_eq!((NAME_CYCLE * 0.66265_f64).round(), NAME_TURNING);
        let shell = crate::shell::SOURCE;
        assert!(shell.contains(r#"<a class="brand yaw" class:busy=move || turning.get() "#));
        assert!(shell.contains(concat!(
            r#"{crate::icons::mark()}<span class="vh">"tyr"</span><span class="word" aria-hidden="true">"#,
            r#"<span>"t"</span><span>"y"</span><span>"r"</span></span></a>"#
        )));
        // Every request counts, from when it is sent until it is answered, fails or is dropped.
        let api = include_str!("api.rs");
        let fetch = &api[api.find("async fn fetch(").unwrap()..];
        assert!(
            fetch
                .lines()
                .nth(1)
                .unwrap()
                .contains("let _counted = InFlight::start();")
        );
        assert!(api.contains("impl Drop for InFlight {"));
    }

    /// <tyr-item id="ad0014a6-0085-4b6b-a7c6-f60fa1b204c6" type="unittest">
    /// Nothing is said to be absent before it is read: while the project is read the
    /// empty tree says "Reading items…", and Check and the check chip say they are
    /// checking until the check has come; a read or check that failed says why instead,
    /// never "No items yet.", "No problems" or a count.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nothing_found_waits_for_the_read() {
        let failed = Wait::Failed("The items could not be read: gone".into());
        assert_eq!(
            tree_note(false, false, &Wait::Reading),
            Note::Loading("Reading items…")
        );
        assert_eq!(
            tree_note(false, false, &failed),
            Note::Failed("The items could not be read: gone".into())
        );
        assert_eq!(
            tree_note(false, false, &Wait::Done),
            Note::Said("No items yet.")
        );
        assert_eq!(
            tree_note(true, false, &Wait::Done),
            Note::Said("Nothing matches the filter.")
        );
        // A query sent and not answered yet: reading, not "nothing".
        assert_eq!(
            tree_note(true, true, &Wait::Done),
            Note::Loading("Reading…")
        );
        assert!(is_query(r#"type == "sw""#) && !is_query("brake") && !is_query(" "));
        assert_eq!(check_note(&Wait::Reading), Some(Note::Loading("Checking…")));
        assert!(matches!(check_note(&failed), Some(Note::Failed(_))));
        assert_eq!(check_note(&Wait::Done), None);
        assert_eq!(
            check_chip_title(&Wait::Reading, 0, 0),
            "The check: checking…"
        );
        assert_eq!(
            check_chip_title(&failed, 0, 0),
            "The items could not be read: gone"
        );
        assert_eq!(
            check_chip_title(&Wait::Done, 1, 2),
            "The check: 1 error, 2 warnings"
        );
        // Check and the chip ask before they count; the tree asks before it says none.
        let views = crate::views::SOURCE;
        let at = |src: &str, s: &str| src.find(s).unwrap_or_else(|| panic!("no {s}"));
        let asks = at(views, "crate::shell::check_note(&wait.get())");
        assert!(asks < at(views, r#""No problems", "The check"#));
        let shell = crate::shell::SOURCE;
        let chip = &shell[at(shell, r#"class="chip-btn check-chip""#)..];
        assert!(at(chip, "match wait.get()") < at(chip, r#""Checked""#));
        assert!(shell.contains("note_view(tree_note("));
    }

    /// <tyr-item id="3c5d2ce7-a3b4-4c63-9ae9-21d96997d7e7" type="unittest">
    /// A button that writes (Save, Create, Write, Check and Save of the model, Mark
    /// reviewed, Fix what tyr can) shows the loading icon and is marked busy while its
    /// write is on its way.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn writes_show_they_are_busy() {
        let files = [
            ("edit.rs", include_str!("edit.rs"), &["Save", "Create"][..]),
            (
                "build.rs",
                include_str!("build.rs"),
                &["Write", "Save (Ctrl+Enter)"],
            ),
            ("model.rs", include_str!("model.rs"), &["Check", "Save"]),
            (
                "views.rs",
                crate::views::SOURCE,
                &["Mark reviewed (R)", "Fix what tyr can"],
            ),
        ];
        for (name, src, labels) in files {
            for label in labels {
                let end = format!("\"{label}\"</button>");
                let found: Vec<_> = src.match_indices(&end).map(|(i, _)| i).collect();
                assert!(!found.is_empty(), "{name}: no {label}");
                for i in found {
                    let button = &src[src[..i].rfind("<button").unwrap()..i];
                    assert!(
                        button.contains("aria-busy=") && button.contains("spinner"),
                        "{name}: {label} does not show it is busy: {button}"
                    );
                }
            }
        }
    }

    /// <tyr-item id="9c6f3712-af28-4f1c-bedd-32dd4034a190" type="unittest">
    /// The document's margin is a column the items share (a subgrid), as wide as its
    /// widest left value (the key) up to a limit, and what is in it is cut, not spilled.
    /// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn document_margin_fits_its_widest_key() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".doc").contains("fit-content(min(240px, 30%))"));
        assert!(rule(".margin").contains("max-width: 240px"));
        assert!(rule(".doc-item").contains("grid-template-columns: subgrid"));
        assert!(rule(".margin > *").contains("text-overflow: ellipsis"));
        assert!(!css.contains("124px"), "a fixed margin width is back");
    }

    /// <tyr-item id="9d6a63dd-4e66-4035-9bed-b9a1e997a15b" type="unittest">
    /// Review lays out the list beside the item's card and the changed target's card, one
    /// above the other with a separator between them that shares the height (the item's
    /// from 15 % to 85 %, 40 % at first); the list and each card scroll on their own, the
    /// perspective not at all.
    /// <tyr-link type="verifies" target="d826fd83-c647-4e0b-99dd-97a1f7065882"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_keeps_both_cards_in_view() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule(".split").contains("height: 100%"));
        assert!(rule(".split > .list-pane, .split > .diff-pane").contains("overflow: auto"));
        assert!(rule(".review-cards").contains("flex-direction: column"));
        assert!(rule(".review-cards").contains("overflow: hidden"));
        assert!(rule(".rcard.item-card").contains("var(--share, 40%)"));
        assert!(rule(".rcard.changed-card").contains("flex: 1 1 0"));
        let p = crate::panes::REVIEW_SHARE;
        assert_eq!((p.1, p.2, p.3), (40, 15, 85));
        assert_eq!(crate::panes::Share::Review.clamp(5), 15);
        assert_eq!(crate::panes::Share::Review.clamp(95), 85);
        assert_eq!(crate::panes::Share::Review.clamp(60), 60);
        assert!(rule(".rcard-body").contains("overflow: auto"));
        let views = crate::views::SOURCE;
        let at = |s: &str| views.find(s).unwrap_or_else(|| panic!("no {s}"));
        let split = "class=\"split\" style=crate::panes::Share::ReviewList";
        assert!(at(split) < at("class=\"review-cards\""));
        assert!(at("class=\"rcard item-card\"") < at("<crate::panes::ShareSplitter/>"));
        assert!(at("<crate::panes::ShareSplitter/>") < at("class=\"rcard changed-card\""));
    }

    /// <tyr-item id="541eaa2b-b175-46bd-aa2a-2eb91be551fd" type="unittest">
    /// The style sheet bolds a new activity row's summary and keeps the mark's cell in
    /// every row, so that the columns line up; a new row's name starts with "New:".
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_activity_rows_are_bold_and_marked() {
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(".activity li.new .summary { font-weight: 600; }"));
        assert!(css.contains(".activity .mark { width: 14px; }"));
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("format!(\"New: {}\", summary())"));
        assert!(shell.contains("<span class=\"mark\"></span>"));
    }

    /// <tyr-item id="ff056c02-2902-40d1-b5c1-2893378e64f0" type="unittest">
    /// The activity says it keeps the last changes since the page opened; Clear empties
    /// it and says the marks stay; under 760 px its header wraps.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn activity_clears_and_says_what_it_keeps() {
        let shell = crate::shell::SOURCE;
        assert!(shell.contains("\"The last {ACTIVITY_KEPT} changes since this page opened\""));
        assert!(shell.contains("title=\"Empty the list (the ● marks stay)\""));
        assert!(shell.contains("the Changed filter lists them."));
        let css = include_str!("../static/tyr.css");
        let narrow = css
            .split("@media (max-width: 759.98px) {")
            .skip(1)
            .map(|b| b.split("\n}").next().unwrap_or(""))
            .collect::<String>();
        assert!(narrow.contains(".feed-head { flex-wrap: wrap; }"));
        assert!(narrow.contains(".feed-head .feed-close { order: 1; }"));
    }

    /// <tyr-item id="a44d8493-0051-4cb0-9de9-d75b465ac596" type="unittest">
    /// `L` shows the selected item in Document: it is in the help's keys, a command of the
    /// palette naming it, and the key handler's, only in Document.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn locate_key_is_listed() {
        assert!(
            KEYS.iter()
                .any(|(k, d)| *k == "L" && d.starts_with("show the selected item"))
        );
        // In the code, not this test.
        let shell = crate::shell::SOURCE;
        let code = &shell[..shell.find("#[cfg(test)]").expect("the tests")];
        let flat: String = code.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            flat.contains(r#"( "show-selected", "Show the selected item in the document (L)", ),"#)
        );
        assert!(
            flat.contains(r#""L" if s.route.with_untracked(|r| r.persp == Persp::Document) => {"#)
        );
        assert!(flat.contains(r#""show-selected" => {"#));
    }
}
