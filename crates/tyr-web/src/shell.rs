//! The frame around the perspectives: the top bar, the navigator, the item inspector, the
//! palette (Ctrl+K), help (?), the activity feed and toasts, and the keys.

use std::collections::{HashMap, HashSet};

use crate::prelude::*;
use leptos::task::spawn_local;
use serde_json::{Value, json};
use tyr_core::api::point::{Answer, PointRequest};
use tyr_core::api::wire::CheckCounts;
use wasm_bindgen::JsCast;

use crate::api;
use crate::icons::{Icon, icon};
use crate::md;
use crate::panes::{Pane, Splitter};
use crate::pictures::{Source, with_images};
use crate::state::{ACTIVITY_KEPT, By, Index, OwnId, Persp, Row, Wait, natural, store};
use crate::tree::{Folds, NavKind, NavRow, Quick, Shown, nav_rows, path_to, quick_set};
use crate::views;

mod feed;
pub(crate) mod folds;
mod help;
mod inspector;
mod navigator;
mod palette;
mod requests;
mod top_bar;

pub use help::*;
pub use palette::{fuzzy, unitemized_files};

use feed::*;
use inspector::*;
use navigator::*;
use palette::*;
use requests::*;
use top_bar::*;

/// Names items for the Markdown renderer.
pub struct Names<'a> {
    index: &'a Index,
    /// It holds the project shown: not yet at first, nor after a switch, when the one before
    /// may have an item of the same key.
    here: bool,
}

impl<'a> Names<'a> {
    pub fn of(index: &'a Index) -> Names<'a> {
        let here = store().index_here();
        Names { index, here }
    }
}

impl md::Resolve for Names<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        let row = self.index.named(target).filter(|_| self.here);
        row.map(|r| (r.name(), r.title()))
    }

    fn read(&self) -> bool {
        self.here
    }
}

/// Names no item, and says of none that it is missing: for a text whose items are not read.
pub(crate) struct Elsewhere;

impl md::Resolve for Elsewhere {
    fn item(&self, _: &str) -> Option<(String, String)> {
        None
    }

    fn read(&self) -> bool {
        false
    }
}

/// [`Names`] for a document's prose, read at `file` of `project`: a relative link to a
/// Markdown file of the project opens it in Document (ADR 0020); one leaving the project
/// stays inert.
pub struct InDoc<'a>(pub Names<'a>, pub String, pub String);

impl md::Resolve for InDoc<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.0.item(target)
    }

    fn read(&self) -> bool {
        self.0.read()
    }

    fn doc(&self, url: &str) -> Option<(String, String, String)> {
        let (file, anchor) = tyr_core::markdown::link_target(&self.2, url)?;
        let lower = file.to_lowercase();
        if !(lower.ends_with(".md") || lower.ends_with(".markdown")) {
            return None;
        }
        let href = crate::state::Route {
            project: self.1.clone(),
            persp: crate::state::Persp::Document,
            file: Some(file.clone()),
            ..Default::default()
        }
        .url();
        let anchor = anchor.unwrap_or_default().to_string();
        Some((href, file, anchor))
    }
}

/// A message of tyr's, such as an error: its `commands` as code, nothing else marked up.
pub fn said(text: &str) -> AnyView {
    view! { <span inner_html=md::code_spans(text)></span> }.into_any()
}

/// `inner` for reading a text: formulas drawn, footnotes numbered, code blocks labelled, and a
/// query that fails says why (never in an editor, whose text is saved).
struct Reading<'a> {
    inner: &'a dyn md::Resolve,
    fails: Vec<md::QueryFails>,
    /// What stands above its tables.
    tables: Vec<tyr_core::refs::Written>,
    /// What the ids of its footnotes start with.
    id: String,
    /// The footnotes of the text it is a part of.
    notes: Option<&'a md::Noted>,
}

impl md::Resolve for Reading<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.inner.item(target)
    }

    fn read(&self) -> bool {
        self.inner.read()
    }

    fn doc(&self, url: &str) -> Option<(String, String, String)> {
        self.inner.doc(url)
    }

    fn query_fails(&self, attrs: &str) -> Option<String> {
        md::why_query_fails(attrs, &self.fails)
    }

    fn table(&self, key: &str) -> Option<tyr_core::refs::Caption> {
        let t = self.tables.iter().find(|t| t.key == key)?;
        Some(t.caption.clone())
    }

    fn reads(&self) -> Option<&str> {
        Some(&self.id)
    }

    fn notes(&self) -> Option<&md::Noted> {
        self.notes
    }
}

/// Render Markdown with the project's items as links. No autolinks: editors render with
/// it, and a link must never be written back into the text (ADR 0031).
pub fn markdown(text: &str, skip_title: bool) -> String {
    store()
        .index
        .with_untracked(|i| md::render(text, &Names::of(i), skip_title))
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
    /// What is no item's text, such as a message: none.
    Other,
    /// The text of another project's item, whose model and items are not read here: none, and
    /// an item it names is no item of this project that has the same key.
    Elsewhere,
}

impl<'a> Read<'a> {
    /// The text of the item with this id, of the project shown; without one, of another's.
    pub fn item(id: Option<&'a str>) -> Read<'a> {
        id.map_or(Read::Elsewhere, Read::Item)
    }

    /// Its field `name`.
    pub fn field(id: Option<&'a str>, name: &'a str) -> Read<'a> {
        id.map_or(Read::Elsewhere, |id| Read::Field(id, name))
    }
}

/// A text's leaves for reading, as [`markdown_read`] renders it (a rich diff's blocks).
pub fn markdown_leaves(text: &str, what: Read) -> Vec<md::Leaf> {
    let s = store();
    s.track_names();
    let links = s.autolinks.get_value();
    s.index.with_untracked(|i| {
        let which = links.as_ref().and_then(|l| which(l, i, what));
        let text = md::linked(
            text,
            links.as_ref().zip(which).map(|(l, w)| (&l.rules, w)),
            &|k| s.names_an_item(i, k),
        );
        match what {
            Read::Elsewhere => md::leaves(&text, &Elsewhere),
            _ => md::leaves(&text, &Names::of(i)),
        }
    })
}

/// Render Markdown for reading: [`markdown`] with the project's autolinks as links, and with the
/// images of a text written in `from`; without it (a list, a review) they stay labels.
pub fn markdown_read(text: &str, skip_title: bool, what: Read, from: Option<&Source>) -> String {
    store().track_names();
    markdown_part(text, skip_title, what, from, None)
}

/// [`markdown_read`] of a part of a text, whose footnotes are `notes`.
pub fn markdown_part(
    text: &str,
    skip_title: bool,
    what: Read,
    from: Option<&Source>,
    notes: Option<&md::Noted>,
) -> String {
    let s = store();
    s.track_names();
    let links = s.autolinks.get_value();
    s.index.with_untracked(|i| {
        let which = links.as_ref().and_then(|l| which(l, i, what));
        let names = Names::of(i);
        let in_doc;
        let r: &dyn md::Resolve = match (what, s.route.with_untracked(|r| r.file.clone())) {
            (Read::Prose, Some(f)) => {
                in_doc = InDoc(Names::of(i), s.project(), f);
                &in_doc
            }
            (Read::Elsewhere, _) => &Elsewhere,
            _ => &names,
        };
        // Drawn again when the check says something else of queries, not at every check.
        let (fails, tables) = match what {
            Read::Item(id) | Read::Field(id, _) if text.contains("<tyr-query") => {
                (s.query_failures(id), s.tables_of(id))
            }
            _ => Default::default(),
        };
        let reading = Reading {
            inner: r,
            fails,
            tables,
            id: md::text_id(text),
            notes,
        };
        with_images(text, from, &reading, &|r| {
            md::render_read(
                text,
                r,
                skip_title,
                links.as_ref().zip(which).map(|(l, w)| (&l.rules, w)),
                &|k| s.names_an_item(i, k),
            )
        })
    })
}

/// A `text` field's value for reading, as HTML: escaped, its autolinks links.
pub fn plain_read(text: &str, what: Read) -> String {
    let s = store();
    s.track_names();
    let Some(links) = s.autolinks.get_value() else {
        return md::escape(text);
    };
    s.index.with_untracked(|i| match which(&links, i, what) {
        Some(w) => md::plain_read(text, &links.rules.find(text, w, &|k| s.names_an_item(i, k))),
        None => md::escape(text),
    })
}

/// The value `v` of the field `name` of item `id` for reading, as HTML read again when the
/// items it names are: [`markdown_read`], or [`plain_read`] for plain text. `from`: as there.
/// Without an id it is another project's.
pub fn value_read(
    v: &Value,
    markdown: bool,
    id: Option<&str>,
    name: &str,
    from: Option<Source>,
) -> impl Fn() -> String + Send + Sync + 'static {
    let (text, id) = (crate::edit::value_text(v), id.map(str::to_string));
    let name = name.to_string();
    move || {
        let what = Read::field(id.as_deref(), &name);
        match markdown {
            true => markdown_read(&text, false, what, from.as_ref()),
            false => plain_read(&text, what),
        }
    }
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
        Read::Other | Read::Elsewhere => return None,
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
    if let Ok(Some(a)) = t.closest("[data-note]") {
        // To a footnote and back, in the same text: the page stays where it is in the history.
        ev.prevent_default();
        let to = a.get_attribute("data-note").unwrap_or_default();
        crate::keyboard::to_note(&a, &to);
    } else if let Ok(Some(a)) = t.closest("[data-item]")
        && let Some(item) = a.get_attribute("data-item")
    {
        ev.prevent_default();
        store().focus(&item);
    } else if let Ok(Some(a)) = t.closest("[data-doc]")
        && let Some(file) = a.get_attribute("data-doc")
    {
        // Another document of the project, at the heading its anchor names.
        ev.prevent_default();
        let anchor = a.get_attribute("data-anchor").unwrap_or_default();
        crate::views::follow_doc_link(file, anchor);
    }
}

pub fn copy(text: &str, what: &str) {
    let Some(w) = web_sys::window() else { return };
    let done = w.navigator().clipboard().write_text(text);
    // A key or an id is shown, a whole text is not.
    let said = match text.contains('\n') || text.chars().count() > 80 {
        true => format!("Copied {what}"),
        false => format!("Copied {what}: {text}"),
    };
    spawn_local(async move {
        match wasm_bindgen_futures::JsFuture::from(done).await {
            Ok(_) => store().toast(said, false),
            Err(_) => store().toast("The browser does not let tyr copy".to_string(), true),
        }
    });
}

/// The item's marks: ✗ an error or a required link missing, ! a warning or a wanted link
/// missing, ● changed by someone else since you
/// looked.
pub fn marks(id: &str) -> AnyView {
    let s = store();
    let id = id.to_string();
    let id2 = id.clone();
    // Its own mark only: a change to the feed redraws no other row's.
    let fresh = crate::effects::memo(move || s.activity.with(|f| f.is_fresh(&id2)));
    view! {
        {part(move || {
            // By id, resolved once per check (`check` names items by key).
            let mark = s.problems.with(|p| p.get(&id).copied());
            let (e, w) = (mark == Some(true), mark == Some(false));
            view! {
                {e.then(|| view! { <span class="mark err" title="Has an error, or lacks a required link" role="img" aria-label="has an error, or lacks a required link">{icon(Icon::Error)}</span> })}
                {(!e && w).then(|| view! { <span class="mark warn" title="Has a warning, or lacks a wanted link" role="img" aria-label="has a warning, or lacks a wanted link">{icon(Icon::Warning)}</span> })}
            }
        })}
        {part(move || fresh.get().then(|| view! {
            <span class="mark fresh" title="Changed by an agent or on disk since you looked" role="img" aria-label="changed since you looked">{icon(Icon::Changed)}</span>
        }))}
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
pub fn empty_state(i: Icon, what: &'static str, hint: impl Into<String>) -> AnyView {
    let hint: String = hint.into();
    view! {
        <div class="empty">
            {icon(i)}
            <p class="empty-what">{what}</p>
            <p class="muted">{hint}</p>
        </div>
    }
    .into_any()
}

/// A wait the user sees: the loading icon and what is read, announced as a status. It
/// shows only after `--spin-delay` (CSS), so that a quick read does not flash.
pub fn loading(what: &'static str) -> AnyView {
    view! { <span class="loading" role="status">{crate::icons::spinner()}{what}</span> }.into_any()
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
        Note::Failed(e) => view! { <span class="error-text">{said(&e)}</span> }.into_any(),
        Note::Said(t) => t.into_any(),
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

/// The check chip's name: the counts once the check is read, how many gaps are known and how
/// many findings only the strict one has, else what it waits for.
pub fn check_chip_title(w: &Wait, counts: CheckCounts, known: usize, only_strict: usize) -> String {
    match w {
        Wait::Done => {
            let known = (known > 0).then(|| tyr_core::api::known_gaps::counted(known));
            let strict =
                (only_strict > 0).then(|| tyr_core::api::check::shown::counted(only_strict));
            let said = std::iter::once(check_title(counts))
                .chain(known)
                .chain(strict);
            said.collect::<Vec<_>>().join("; ")
        }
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
    // Its address, for hovering and opening in a new tab; a click focuses here. In Document it
    // names the item's file, which the index knows, once it is read.
    let to = name.clone();
    let href = move || {
        s.track_names();
        s.focus_route(&to).url()
    };
    view! {
        <a class="chip" href=href title=title on:click=move |ev| { ev.stop_propagation(); if opens_elsewhere(&ev) { return; } ev.prevent_default(); s.focus(&n); }>{name}</a>
    }
    .into_any()
}

/// The project, key and id of the item `v`, as `show` gave it, if that is another project's and
/// `name` is its `PROJECT:ID` or `PROJECT:KEY`.
fn whole(v: &serde_json::Value, name: &str) -> Option<[String; 3]> {
    let project = v["project"].as_str()?;
    let rest = name.strip_prefix(project)?.strip_prefix(':')?;
    let (key, id) = (views::name_of(v), v["id"].as_str()?);
    (rest == id || rest == key).then(|| [project.into(), key, id.into()])
}

/// [`whole`] of the item in the item pane, if the address's `name` is of another project
/// (tracked).
pub fn of_another(name: &str) -> Option<[String; 3]> {
    (store().shown).with(|v| v.as_ref().and_then(|v| whole(v, name)))
}

/// The item `name` of an address as people read it (tracked): another project's by the key that
/// the item pane shows.
pub fn called(name: String) -> String {
    of_another(&name).map_or(name, |[_, key, _]| key)
}

/// Browse at item `name` of the served project `project`.
pub fn other_route(project: &str, name: &str) -> crate::state::Route {
    crate::state::Route {
        project: project.to_string(),
        persp: Persp::Browse,
        item: Some(name.to_string()),
        file: None,
        q: None,
        view: None,
        sort: None,
        base: None,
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
    crate::effects::effect(move || s.apply_theme());
    s.follow_documents();
    // Load when the server has said hello, and again when the project changes; once
    // when both come together at start.
    Effect::new(move |prev: Option<(String, bool)>| {
        let now = (
            s.route.with(|r| r.project.clone()),
            s.hello.with(Option::is_some),
        );
        if prev.as_ref().is_some_and(|p| p.0 != now.0) {
            s.model_left();
        }
        if now.1 && prev.as_ref() != Some(&now) {
            s.reload();
        }
        now
    });
    keys();
    crate::panes::close_stale_drawer();
    // The window's title names the view, for the tab, the history and screen readers.
    crate::effects::effect(move || {
        let (persp, item, file) = s.route.with(|r| (r.persp, r.item.clone(), r.file.clone()));
        let project = s.served().map(|p| p.name).unwrap_or_default();
        let item = item.map(called);
        let what = item.or(file.filter(|_| persp == Persp::Document));
        let title = match what {
            Some(w) => format!("{w} · {} · {project} — tyr", persp.name()),
            None => format!("{} · {project} — tyr", persp.name()),
        };
        if let Some(d) = web_sys::window().and_then(|w| w.document()) {
            d.set_title(&title);
        }
    });
    // A dialog that closes without a choice gives the keyboard back to where it was.
    crate::keyboard::start();
    let before = StoredValue::new_local(None::<crate::keyboard::Was>);
    Effect::new(move |was: Option<bool>| {
        let open = s.palette.get() || s.help.get() || s.feed.get();
        if open && was != Some(true) {
            before.set_value(Some(crate::keyboard::was()));
        } else if !open && was == Some(true) {
            before.with_value(|b| b.iter().for_each(crate::keyboard::Was::back));
        }
        open
    });
    // Only whether the app can start, not every change of hello (revisions), rebuilds it.
    let state = crate::effects::memo(move || (s.fatal.get(), s.hello.with(Option::is_some)));
    // Until the server answers, the page's own loader (`#boot` in index.html) stays: one
    // node from the first paint on, so nothing flickers. Then it goes.
    crate::effects::effect(move || {
        if state.with(|s| *s != (None, false))
            && let Some(b) = web_sys::window()
                .and_then(|w| w.document())
                .and_then(|d| d.get_element_by_id("boot"))
        {
            b.remove();
        }
    });
    view! {
        {part(move || match state.get() {
            (Some(e), _) => view! { <div class="fatal"><h1>"tyr"</h1><p>{said(&e)}</p></div> }.into_any(),
            (None, false) => ().into_any(),
            (None, true) => view! {
                <div class="app">
                    <a class="skip" href="#main" on:click=|ev| {
                        ev.prevent_default();
                        crate::keyboard::now(&["#main"]);
                    }>"Skip to the perspective"</a>
                    <TopBar/>
                    <OldBar/>
                    <div class="body" style=crate::panes::style(&[Pane::Nav, Pane::Inspector])>
                        <Navigator/>
                        <Splitter pane=Pane::Nav/>
                        <main class="main" id="main" tabindex="-1"><crate::find::FindBar/>{views::perspective}</main>
                        <Splitter pane=Pane::Inspector/>
                        <Inspector/>
                    </div>
                    <Palette/>
                    <Help/>
                    // What comes over the page's right edge, one below the other, so that none
                    // covers another: the agents' requests and the activity, then the notices,
                    // which come and go without moving a button above them.
                    <div class="corner">
                        <div class="side-stack">
                            <Requests/>
                            <Feed/>
                        </div>
                        <Toasts/>
                    </div>
                </div>
            }.into_any(),
        })}
    }
}

/// The element `sel` around the one an event is on.
pub fn around(ev: &web_sys::Event, sel: &str) -> Option<web_sys::Element> {
    let e = ev.target()?.dyn_into::<web_sys::Element>().ok()?;
    e.closest(sel).ok()?
}

/// Where letters are for what is being written, on a form's buttons too: no shortcuts.
const FORMS: &str = ".edit-form, .text-editor, .model-editor, .builder, .no-menu";

/// Whether `e` is where one writes: letters are text there.
fn writes(e: &web_sys::Element) -> bool {
    matches!(e.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
        || e.closest("[contenteditable]").ok().flatten().is_some()
}

/// Before any key is heard, by a list of its own too: one that belongs to the open form goes
/// there, a word typed on the page runs nothing, and `e` and `R` wait for a next letter.
fn before_keys() {
    let s = store();
    let f = move |e: web_sys::KeyboardEvent| {
        let Some(on) = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        else {
            return;
        };
        let over = s.palette.get_untracked() || s.help.get_untracked() || s.feed.get_untracked();
        // What lies over the page closes first.
        let closes = e.key() == "Escape"
            && (s.find.open.get_untracked()
                || s.search.help.get_untracked()
                || s.search.columns_menu.get_untracked());
        let done = match writes(&on) {
            true => false,
            false if !over && !closes && crate::keyboard::stray(&e) => {
                return e.stop_propagation();
            }
            false if on.closest(FORMS).ok().flatten().is_some() => false,
            false => crate::keyboard::take(&e, held),
        };
        if done {
            e.prevent_default();
            e.stop_propagation();
        }
    };
    // `Fn`: a key sent on to a form is heard here again meanwhile.
    let f = wasm_bindgen::closure::Closure::<dyn Fn(web_sys::KeyboardEvent)>::new(f);
    if let Some(w) = web_sys::window() {
        let f = f.as_ref().unchecked_ref();
        let _ = w.add_event_listener_with_callback_and_bool("keydown", f, true);
    }
    f.forget();
    // Another place shown: what is typed there is for it.
    Effect::new(move |was: Option<()>| {
        s.route.track();
        if was.is_some() {
            crate::keyboard::moved();
        }
    });
}

/// What `e` or `R`, pressed now, does when no letter follows: on the item or the link that was
/// shown then.
fn held(key: &str) -> Callback<()> {
    let s = store();
    let at = s.route.get_untracked();
    let link = || {
        (web_sys::window().and_then(|w| w.document()))
            .and_then(|d| d.get_element_by_id("mark-reviewed"))
            .and_then(|b| b.get_attribute("data-marks"))
    };
    let (marks, was) = (key == "R", link());
    let run = if marks { mark_shown } else { edit_focused };
    Callback::new(move |()| {
        if s.route.with_untracked(|r| *r == at) && (!marks || was == link()) {
            run();
        }
    })
}

/// `e`, as the TUI's: the focused item's text, in every perspective.
fn edit_focused() {
    let s = store();
    let focused = (s.route.with_untracked(|r| r.item.clone()))
        .and_then(|i| s.index.with_untracked(|x| x.find(&i).map(OwnId::of_row)));
    // A read-only project says why instead of doing nothing.
    if let Some(own) = focused
        && !crate::edit::say_read_only(None)
    {
        crate::edit::open_text_editor(&own);
    }
}

/// `R`: the link shown in Review is marked reviewed, as by its button.
fn mark_shown() {
    let button = (web_sys::window().and_then(|w| w.document()))
        .and_then(|d| d.get_element_by_id("mark-reviewed"))
        .and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
    if let Some(b) = button {
        b.click();
    } else if (store().route).with_untracked(|r| matches!(r.persp, Persp::Review)) {
        // A read-only project: the card's note, else why, instead of nothing.
        crate::edit::say_read_only(Some("mark-reviewed-note"));
    }
}

fn keys() {
    let s = store();
    before_keys();
    let h = window_event_listener(leptos::ev::keydown, move |e: web_sys::KeyboardEvent| {
        let typing = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| writes(&el));
        let in_form = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| el.closest(FORMS).ok().flatten().is_some());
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
            // Nothing over the view to close: in Search, Esc lets the chosen items go; in
            // Document, the chosen text.
            if !open && !typing && s.route.with_untracked(|r| r.persp == Persp::Search) {
                crate::search::key(&e);
                return;
            }
            if !open
                && !typing
                && s.route.with_untracked(|r| r.persp == Persp::Document)
                && crate::itemize::key(&e)
            {
                return;
            }
            if s.find.open.get_untracked() {
                crate::find::close();
            }
            s.palette.set(false);
            s.help.set(false);
            s.feed.set(false);
            if let Some(p) = s.panes.drawer.get_untracked() {
                s.panes.drawer.set(None);
                crate::panes::left(p);
            }
            s.search.builder.set(false);
            s.search.help.set(false);
            if s.search.columns_menu.get_untracked() {
                crate::search::close_columns_menu();
            }
            return;
        }
        if in_form {
            return;
        }
        if !typing && s.route.with_untracked(|r| r.persp == Persp::Search) && crate::search::key(&e)
        {
            return;
        }
        if typing || e.ctrl_key() || e.meta_key() || e.alt_key() {
            return;
        }
        // Document: V chooses text to make items of; while chosen, the arrows, c, Enter.
        if s.route.with_untracked(|r| r.persp == Persp::Document) && crate::itemize::key(&e) {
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
                    // Search's box has the keyboard at once: the digit is not for it.
                    e.prevent_default();
                    s.persp(p);
                }
            }
            "j" | "ArrowDown" | "k" | "ArrowUp" => {
                let down = k == "j" || k == "ArrowDown";
                // Log, Impact, Review and Check's results: their own rows, as in the TUI.
                let p = s.route.with_untracked(|r| r.persp);
                let stepped = views::step_list(p, down);
                if stepped {
                    e.prevent_default();
                }
                if stepped || views::steps_own_list(p) {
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
                let Some(i) = s.route.with_untracked(|r| r.item.clone()) else {
                    return;
                };
                let row =
                    (s.index).with_untracked(|x| x.find(&i).map(|r| (r.name(), r.id.clone())));
                // Another project's item, as the pane shows it.
                let shown = || untrack(|| of_another(&i)).map(|[_, key, id]| (key, id));
                if let Some((key, id)) = row.or_else(shown) {
                    match k == "y" {
                        true => copy(&key, "key"),
                        false => copy(&id, "id"),
                    }
                }
            }
            "r" => {
                s.reload();
                s.results_may_differ(None);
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
            // Model: the Summary or the Source, as a diff's two forms.
            "v" if s.route.with_untracked(|r| r.persp == Persp::Model) => {
                crate::model::toggle_view();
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
            // Review's second answer, as the TUI's `x`.
            "x" if s.route.with_untracked(|r| r.persp == Persp::Review) => views::press_no(),
            "f" if s.route.with_untracked(|r| r.persp == Persp::Review) => {
                e.prevent_default();
                views::show_only();
            }
            "F" if s.route.with_untracked(|r| r.persp == Persp::Review) => views::show_all(),
            "ArrowRight" | "ArrowLeft" | "Enter"
                if s.route.with_untracked(|r| r.persp == Persp::Review) =>
            {
                if views::list_key(&k) {
                    e.prevent_default();
                }
            }
            // `e` and `R` wait first (`held`).
            "f" => {
                e.prevent_default();
                crate::keyboard::now(&["#filter"]);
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

/// The tree's row of item `id`: the one kept, else its first (`tree::place_of`).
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

/// The check chip's title: "The check: 1 error, 1 gap, 2 warnings".
pub fn check_title(c: CheckCounts) -> String {
    format!(
        "The check: {}, {}, {}",
        counted(c.errors, "error", "errors"),
        counted(c.gaps, "gap", "gaps"),
        counted(c.warnings, "warning", "warnings")
    )
}

/// `n` and the words for it: "1 place", "2 places".
pub fn counted(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// This file's code, for the tests that read it: once it is split, its parts first, then
/// this file, so that what comes before the first `#[cfg(test)]` (here) is all the code.
#[cfg(test)]
pub(crate) const SOURCE: &str = concat!(
    include_str!("shell/top_bar.rs"),
    include_str!("shell/navigator.rs"),
    include_str!("shell/inspector.rs"),
    include_str!("shell/palette.rs"),
    include_str!("shell/help.rs"),
    include_str!("shell/feed.rs"),
    include_str!("shell/requests.rs"),
    include_str!("shell.rs"),
);

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="c438bda3-1823-4af2-bbae-9f685a49abd9" type="unittest">
    /// An item of another project in the item pane is read again with every new revision of the
    /// project shown, which a change there makes too, one of this project only with a change
    /// that concerns it. Its place is in its own project's document, and nothing that this
    /// project says by an id is said of it: no problem, mark or Edit text of an item of this
    /// project that has the same id, whose form does not stay open either.
    /// <tyr-link type="verifies" target="f661a0c5-4366-436f-a282-57280d0dbe1a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_projects_item_is_shown_as_its_own() {
        use crate::state::{Index, Row};
        let index = Index::new(
            vec![Row::test("one", "R-1", "a.md", 1, &[])],
            Default::default(),
            1,
        );
        let read = |row, rev: u64| inspector::changes_with(&index, row, |_| None, || rev);
        assert_ne!(read(None, 1), read(None, 2));
        let own = index.find("R-1");
        assert!(own.is_some());
        assert_eq!(read(own, 1), read(own, 2));
        // Named by its id or its key, never as another project's.
        let v = json!({"project": "other", "id": "one", "key": "R-1"});
        let named = Some(["other", "R-1", "one"].map(str::to_string));
        assert_eq!(whole(&v, "other:one"), named);
        assert_eq!(whole(&v, "other:R-1"), named);
        for name in ["one", "R-1", "others:one", "other:two"] {
            assert_eq!(whole(&v, name), None, "{name}");
        }
        assert_eq!(whole(&json!({"id": "one", "key": "R-1"}), "R-1"), None);
        // The id kept of an item read is looked up among this project's: never another's.
        assert_eq!(OwnId::of_item(&v), None);
        let own = OwnId::of_item(&json!({"id": "one"}));
        assert_eq!(OwnId::or_empty(own.as_ref()), "one");
        assert!(index.find("").is_none());
        let there = inspector::in_document(other_route("other", "one"), "b.md".into());
        assert_eq!(there.url(), "/p/other/doc/b.md?item=one");
        let code = include_str!("shell/inspector.rs");
        let head = &code[code.find("fn insp_head(").unwrap()..];
        for only in [
            "if let Some(p) = v[\"project\"].as_str() {",
            "{own.then(|| marks(&id))}",
            "OwnId::of_item(&v).filter(|_| edits).map(",
            "m[\"id\"] == v[\"id\"] && m[\"project\"] == v[\"project\"]",
        ] {
            assert!(head.contains(only), "{only}");
        }
        assert!(code.contains("|| n[\"project\"] != p[\"project\"] => p.clone()"));
        assert!(code.contains("(id.clone(), project.clone())"));
    }

    /// <tyr-item id="c3e8f1a6-2d94-4b7e-8a15-7f0c9d6e4b28" type="unittest">
    /// In a document's prose, a relative link to a Markdown file of the project is an
    /// in-app link to it in Document, with its anchor; one leaving the project, to a file
    /// of another kind or to the web stays as before (inert, or opening a new tab).
    /// <tyr-link type="verifies" target="e72c5cf6-4170-4602-a52a-011b97346c04"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_links_open_other_documents() {
        let index = Index::default();
        let r = InDoc(
            Names {
                index: &index,
                here: true,
            },
            "tyr/x".into(),
            "docs/adr/a.md".into(),
        );
        let html = md::render(
            "[B](b.md#set-up), [out](../../../x.md), [code](../src/x.rs) and [web](https://x.org/b.md).",
            &r,
            false,
        );
        assert!(
            html.contains("<a class=\"doc-link\" href=\"/p/tyr/x/doc/docs/adr/b.md\" data-doc=\"docs/adr/b.md\" data-anchor=\"set-up\" title=\"b.md#set-up\">B</a>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"link\" title=\"../../../x.md\">out</span>"),
            "{html}"
        );
        assert!(
            html.contains("<span class=\"link\" title=\"../src/x.rs\">code</span>"),
            "{html}"
        );
        assert!(
            html.contains("<a href=\"https://x.org/b.md\" target=\"_blank\""),
            "{html}"
        );
        // Elsewhere (an item's text), a relative link stays inert.
        let html = md::render(
            "[B](b.md)",
            &Names {
                index: &index,
                here: true,
            },
            false,
        );
        assert!(html.contains("<span class=\"link\""), "{html}");
    }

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
            events: false,
            unavailable: None,
            broken: None,
            kept: None,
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
        let mut unlisted = p(false, None);
        unlisted.readonly = true;
        assert_eq!(
            project_title(&unlisted, "Home", false),
            "Library (a/lib): an external project of Home, read-only here: this project's \
             model no longer lists it"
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
        assert!(top[..2000].contains("if p.readonly && !server_readonly { \" · read-only\" }"));
    }

    /// <tyr-item id="1d11bded-a6ad-475c-9977-3fd84e778d2d" type="unittest">
    /// The items kept of a folder that went are saved from an address of the project shown that ends
    /// in the file's name, with the project and the day, whatever is in the project's id; they are
    /// offered while the bar says that the project can't be read, and once it is back with those
    /// that are missing and **Let them go**, which sends what the user saw.
    /// <tyr-link type="verifies" target="c28edb65-aa9c-4dfa-bd23-976024bab083"></tyr-link>
    /// </tyr-item>
    #[test]
    fn kept_items_are_offered() {
        assert_eq!(
            top_bar::kept_url("demo/fans", "2026-12-31"),
            "/api/v1/projects/demo%2Ffans/kept/tyr-kept-demo-fans-2026-12-31.md"
        );
        assert_eq!(
            top_bar::kept_url("a b?/ü", "2026-12-31"),
            "/api/v1/projects/a%20b%3F%2F%C3%BC/kept/tyr-kept-a%20b%3F-%C3%BC-2026-12-31.md"
        );
        let k = tyr_core::api::wire::Kept {
            items: 9,
            ..Default::default()
        };
        assert!(
            k.text("15:29")
                .starts_with("tyr still has them as they were before 15:29")
        );
        assert!(
            k.held()
                .starts_with("tyr still has its 9 items, in memory only")
        );
        let top = crate::shell::SOURCE;
        let bar = &top[top.find("fn kept_bar").unwrap()..];
        assert!(bar.contains(".filter(|k| gone.get() || !k.lacks.is_empty())"));
        assert!(bar.contains("json!({\"since\": k.since, \"items\": k.items})"));
        assert!(bar.contains("The project is back {}. ") && bar.contains("hidden=!back"));
        assert!(bar.contains("Save them as a file…") && bar.contains("Save the items as a file…"));
    }

    /// <tyr-item id="b2f07e22-2b06-44ec-8710-f225bd1114b2" type="unittest">
    /// The project selector builds the new route with `Route::switched_to`, so choosing a
    /// project keeps the perspective and compatible view and clears old project fields.
    /// <tyr-link type="verifies" target="738e17a1-bcb8-42ce-a40b-a96577cbc1fa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_project_selector_uses_the_switch_route() {
        let top = crate::shell::SOURCE;
        let select = &top[top.find("<select class=\"project\"").unwrap()..];
        let select = &select[..select.find("</select>").unwrap()];
        let change = &select[select.find("on:change").unwrap()..];
        assert!(change.contains("r.switched_to(&id, target.as_ref())"));
        assert!(change.contains("s.go(r)"));
        assert!(!change.contains("Persp::Browse"));
        assert!(!change.contains("go_replace"));
    }

    /// <tyr-item id="cf9da6ef-839a-409f-b14e-2ecf07fc3503" type="unittest">
    /// While the model can't be read, the frame says so over every perspective, with the
    /// time (and the date, when it was another day); the check chip and Check don't call
    /// the old check a check, and Model reads the file again.
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_model_that_cannot_be_read_is_said() {
        assert_eq!(seen_at(("2026-12-24", "10:42"), "2026-12-24"), "10:42");
        assert_eq!(
            seen_at(("2026-12-23", "22:05"), "2026-12-24"),
            "2026-12-23 22:05"
        );
        let shell = crate::shell::SOURCE;
        let bar = shell.find("<OldBar/>").unwrap();
        assert!(bar < shell[bar..].find("{views::perspective}").unwrap() + bar);
        // The alert is there before what it says, and says the first sentence only.
        assert!(shell.contains(r#"<p role="alert">{part(move || headline.get()"#));
        let chip = &shell[shell.find("class=\"chip-btn check-chip\"").unwrap()..];
        assert!(chip.find("Check is old").unwrap() < chip.find("\"Checked\"").unwrap());
        let check = crate::views::SOURCE;
        assert!(
            check.contains("None if broken.get() => (Icon::Warning, \"Not checked as it is now\"")
        );
        let model = include_str!("model.rs");
        assert!(model.contains("let _ = (s.rev.get(), broken.get(), again.get());"));
        assert!(model.contains("let _ = (s.rev.get(), broken.get());"));
    }

    /// <tyr-item id="7c1e5a90-3b0d-4c5e-9d52-6f0b8a41e7d3" type="unittest">
    /// A project whose folder or model file is gone is headed so in the banner, not as a model
    /// that can't be read, and without **Open the model**; the project selector marks it "gone".
    /// <tyr-link type="verifies" target="1fb785b8-9e27-42c8-aca3-983846d411ef"></tyr-link>
    /// <tyr-link type="verifies" target="3133a565-3715-4c43-a89f-cb0713e577e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_project_that_is_gone_is_said() {
        use tyr_core::Gone;
        assert_eq!(Gone::Folder.headline(), "The folder is gone.");
        assert_eq!(Gone::Model.headline(), "The model file is gone.");
        assert_eq!(
            Gone::Another.headline(),
            "The folder holds another project."
        );
        let shell = crate::shell::SOURCE;
        assert!(shell.contains(r#"b.gone.map_or("The model can't be read.", |g| g.headline())"#));
        let open = &shell[shell.find("let to_model = ").unwrap()..];
        assert!(open[..200].contains("b.gone.is_none()"));
        assert!(shell.contains(r#"(None, Some(b)) if b.gone.is_some() => " · gone""#));
    }

    /// <tyr-item id="a2fb4a67-7882-4fe5-8a45-97b469c59323" type="unittest">
    /// The check chip's name gives the counts in words, one in the singular.
    /// <tyr-link type="verifies" target="4d1f3f2c-4756-49f2-88c2-869a0dbbcabe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn check_chip_named_in_words() {
        // A missing link is a gap, whatever its severity.
        let c = CheckCounts::of(
            [
                ("dangling-link", true),
                ("missing-incoming-link", true),
                ("missing-outgoing-link", false),
                ("suspect-link", false),
            ]
            .into_iter(),
        );
        assert_eq!(check_title(c), "The check: 1 error, 2 gaps, 1 warning");
        assert_eq!(c.total(), 4);
        assert_eq!(
            check_title(CheckCounts::default()),
            "The check: 0 errors, 0 gaps, 0 warnings"
        );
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

    /// <tyr-item id="47a99c15-beec-4c0c-94e0-8f3bae5fb1b8" type="unittest">
    /// Each form the user opens takes the keyboard: the text editor (once per opening, and
    /// after a switch or a choice of whose text to keep), the fields, the link, the query
    /// builder and the model's text, also after a check; and while the focus is in a form,
    /// on its buttons too, letters run no shortcut.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn forms_open_with_the_keyboard() {
        let shell = crate::shell::SOURCE;
        let keys = &shell[shell.find("\nfn keys() {").unwrap()..];
        let at = |w: &str| keys.find(w).unwrap_or_else(|| panic!("{w}"));
        // Ctrl+F, Ctrl+K and Escape work in a form; what follows does not run there.
        assert!(at("if k == \"Escape\"") < at("if in_form {\n            return;"));
        assert!(at("if in_form {\n            return;") < at("crate::search::key(&e)\n        {"));
        for class in ["edit-form", "text-editor", "model-editor", "builder"] {
            assert!(FORMS.contains(class), "{class}");
        }
        let edit = include_str!("edit.rs");
        let part = |of: &'static str, from: &str| {
            let f = &of[of.find(from).unwrap_or_else(|| panic!("{from}"))..];
            &f[..f.find("\n}\n").unwrap()]
        };
        for f in ["pub fn open_field_editor(", "pub fn open_text_editor("] {
            assert!(
                part(edit, f).contains("OPENED.with(|o| o.set(true))"),
                "{f}"
            );
        }
        let editor = part(edit, "pub fn text_editor(\n");
        assert!(editor.contains("OPENED.with(|o| o.replace(false))"));
        // Keep mine, Use theirs, and the switch or the opening.
        assert_eq!(editor.matches("write_in(at)").count(), 3);
        for f in ["pub fn fields_editor(", "pub fn add_link("] {
            assert!(
                part(edit, f).contains("crate::keyboard::within(form,"),
                "{f}"
            );
        }
        assert!(include_str!("builder.rs").contains("crate::keyboard::to(&[\".builder"));
        // Add link's first input is there only once its box is open: the box itself.
        assert!(part(edit, "pub fn add_link(").contains("\".edit-form .choice-btn\""));
        let refer = part(include_str!("build.rs"), "pub fn toggle_refer(");
        assert!(refer.contains("keyboard::to(&[REFER_FIRST])"));
        for f in [edit, include_str!("views/document.rs")] {
            assert_eq!(f.matches("build::toggle_refer(referring, ").count(), 1);
        }
        assert!(include_str!("wysiwyg.rs").contains("within(form, crate::build::REFER_FIRST)"));
        let model = include_str!("model.rs");
        assert!(model.matches("typing();").count() >= 5);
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

    /// <tyr-item id="bae3c199-49bd-456a-8c87-ecb0609b83b0" type="unittest">
    /// The item pane's body is built once per item and tracks nothing itself: a write
    /// elsewhere in the project, which moves its revision, or to the item leaves a form open
    /// in the pane with what is typed in it and the caret. What shows the item follows it.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_write_elsewhere_keeps_the_panes_form() {
        let shell = crate::shell::SOURCE;
        let pane = &shell[shell.find("fn Inspector()").unwrap()..];
        let pane = &pane[..pane.find("\n}\n").unwrap()];
        assert_eq!(pane.matches("inspector_body(").count(), 1);
        assert!(pane.contains("untrack(|| inspector_body(id, now, gone))"));
        let body = &shell[shell.find("fn inspector_body(").unwrap()..];
        let body = &body[..body.find("\n}\n").unwrap()];
        for form in ["fields_editor(", "add_link(", "refer_to("] {
            assert!(
                body.contains(&format!("crate::edit::{form}v.into(), ")),
                "{form}"
            );
        }
        for follows in ["insp_head(", "links_list(", "item_actions("] {
            let at = body.find(follows).unwrap();
            let line = &body[body[..at].rfind('\n').unwrap()..at];
            assert!(line.contains("part(move || "), "{follows}");
        }
        assert!(shell.contains("part(move || v.with(references_list))"));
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
        assert!(filter.contains(r#"<span class="quick""#) && filter.contains("Quick::New"));
        assert!(!nav.contains(r#">"All"</button>"#));
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(".nav-head-row { height: 28px; flex: none;"));
        assert!(css.contains(".quick { position: absolute; right: 3px;"));
    }

    /// <tyr-item id="c765f816-c6c8-499c-a1a2-269d187753c1" type="unittest">
    /// The tree's filter tells text from a query as Search does: brackets, a dot or `&` in
    /// words do not make them a query; a comparison without spaces is one, when it is a
    /// query by its grammar.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tree_filter_tells_words_from_a_query() {
        for words in [
            "",
            " ",
            "brake",
            "Brake (front)",
            "v1.2",
            "R&D",
            "STK-5",
            "a -> b",
            "risk>",
            "<b>",
        ] {
            assert!(!is_query(words), "{words:?}");
        }
        for query in [
            r#"type == "sw""#,
            "risk>3",
            "risk<3",
            "risk > 3",
            "!obsolete",
            "obsolete",
            r#"title.contains("x")"#,
            r#"reaches("SYS-1")"#,
        ] {
            assert!(is_query(query), "{query:?}");
        }
    }

    /// <tyr-item id="ac04bc32-69a6-4adc-a721-f10135ec4f9c" type="unittest">
    /// The tree builds only the rows in view and some on either side, never past the
    /// ends: a few dozen of 6000 wherever it is scrolled.
    /// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
    /// </tyr-item>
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
    /// warnings, success and an alert's kind have a contrast of at least 4.5:1 against the backgrounds they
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
                ("violet", "violet-soft"),
                // An alert's text and its links, on each kind's background.
                ("text", "accent-soft"),
                ("text", "ok-soft"),
                ("text", "violet-soft"),
                ("text", "warn-soft"),
                ("text", "err-soft"),
                ("accent", "ok-soft"),
                ("accent", "violet-soft"),
                ("accent", "warn-soft"),
                ("accent", "err-soft"),
                // An alert's label in a diff, also on an added or removed line.
                ("violet", "panel"),
                ("violet", "ins"),
                ("violet", "del"),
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

    /// <tyr-item id="35106a43-5abc-44cb-9440-bfa12e5a4242" type="unittest">
    /// Each of the five kinds of alert has a colour of its own for its bar, its label and its
    /// background, and in a diff for its bar alone, without a background.
    /// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn alerts_have_a_colour_each() {
        let css = include_str!("../static/tyr.css");
        let c = colours(css, ":root {");
        let mut seen = std::collections::HashSet::new();
        for (kind, token) in [
            ("tip", "ok"),
            ("important", "violet"),
            ("warning", "warn"),
            ("caution", "err"),
        ] {
            let title = format!(".alert-{kind} .alert-title {{ color: var(--{token}); }}");
            let edge = format!("border-color: var(--{token});");
            for rule in [
                format!(".alert-{kind} {{ {edge} background: var(--{token}-soft); }}"),
                title,
                format!(".rdiff .rq.alert-{kind} {{ {edge} }}"),
            ] {
                assert!(css.contains(&rule), "{rule}");
            }
            assert!(seen.insert(&c[token]), "{kind}");
        }
        assert!(css.contains(
            ".alert { border-left: 3px solid var(--accent); background: var(--accent-soft);"
        ));
        // The class that gives an alert its background is the diff's too.
        assert!(
            css.contains(".rdiff .rq[class*=\"alert-\"] { color: var(--text); background: none; }")
        );
        assert!(css.contains(".rdiff .rq.alert-note { border-color: var(--accent); }"));
        assert!(seen.insert(&c["accent"]));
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
    /// as a document; what only has the letters typed, scattered, is offered while nothing holds
    /// them as typed; with nothing typed it offers the commands, the items, then the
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
        let found = choices(&idx, &[], &cmds, "example area", false, &[]);
        assert_eq!(
            found.first(),
            Some(&Choice::File(
                "reqs/area/0001-Requirements_Example_Area.md".into()
            ))
        );
        // One choice per document, not per item in it.
        let docs = |v: &[Choice]| v.iter().filter(|c| matches!(c, Choice::File(_))).count();
        assert_eq!(docs(&choices(&idx, &[], &cmds, "", false, &[])), 2);
        // Words of the folder and the file name, as typed.
        assert!(matches!(
            choices(&idx, &[], &cmds, "example other", false, &[]).first(),
            Some(Choice::File(f)) if f == "reqs/example/other.md"
        ));
        // A match in the file name beats one in the folder.
        let found = choices(&idx, &[], &cmds, "example", false, &[]);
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
                choices(&idx, &[], &cmds, typed, false, &[])
                    .iter()
                    .any(|c| matches!(c, Choice::File(_))),
                "{typed}"
            );
        }
        // Letters scattered in a label match only while nothing holds them as typed.
        let far = [("far", "Refresh every quarter")];
        let offers = |typed: &str| {
            let found = choices(&idx, &[], &far, typed, false, &[]);
            (found.iter()).any(|c| matches!(c, Choice::Command(..)))
        };
        assert!(!offers("req") && offers("rfsh"));
        // Nothing typed: commands, documents, items.
        let all = choices(&idx, &[], &cmds, "", false, &[]);
        assert!(matches!(all[0], Choice::Command(..)));
        assert!(matches!(all[1], Choice::File(_)));
        assert!(matches!(all.last(), Some(Choice::Item(..))));
    }

    /// <tyr-item id="7e197fbf-5fc9-4d5b-8115-d5193f1444b4" type="unittest">
    /// The search finds the Markdown files without items yet (`doc` with `all`) by their
    /// path as it finds documents, once each.
    /// <tyr-link type="verifies" target="5aaa4e9a-0433-4081-8b6d-82b67d8b113f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn search_finds_files_without_items() {
        let idx = Index::new(
            vec![Row::test("a1", "REQ-1", "reqs/a.md", 1, &[])],
            Default::default(),
            1,
        );
        let fresh = [
            "sources/legacy-braking.md".to_string(),
            "reqs/a.md".to_string(),
        ];
        let found = choices(&idx, &[], &[], "legacy", false, &fresh);
        assert_eq!(
            found.first(),
            Some(&Choice::File("sources/legacy-braking.md".into()))
        );
        let files = choices(&idx, &[], &[], "", false, &fresh)
            .into_iter()
            .filter(|c| matches!(c, Choice::File(_)))
            .count();
        assert_eq!(files, 2);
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
            names(&choices(&idx, &pins, &cmds, "", false, &[])),
            ["pin REQ-2", "pin REQ-1", "help", "a.md", "REQ-1", "REQ-2"]
        );
        // Typed: no group of pins, the items match as ever.
        assert!(
            !names(&choices(&idx, &pins, &cmds, "req", false, &[]))
                .iter()
                .any(|n| n.starts_with("pin"))
        );
        assert_eq!(
            names(&choices(&idx, &pins, &cmds, "", true, &[])),
            ["pin REQ-2", "pin REQ-1"]
        );
        assert_eq!(
            names(&choices(&idx, &pins, &cmds, "light", true, &[])),
            ["pin REQ-1"]
        );
        assert!(choices(&idx, &[], &cmds, "", true, &[]).is_empty());
        assert!(KEYS.iter().any(|(k, _)| *k == "p"));
        assert!(KEYS.iter().any(|(k, _)| *k == "'"));
        let code = crate::shell::SOURCE;
        assert!(code.contains("(\"pin\", \"Pin or unpin the focused item (p)\")"));
        assert!(code.contains("(\"pinned\", \"Pinned items (')\")"));
        assert!(code.contains("\"p\" => crate::pins::toggle_focused(),"));
    }

    /// <tyr-item id="f3c0b7a4-5d1e-4c86-9a27-6e8b1d40c3f5" type="unittest">
    /// Enter in Go to prevents the browser's own action before it runs the choice, which
    /// gives the focus back: the button focused before is not pressed too.
    /// <tyr-link type="verifies" target="3d5bc707-93fa-47c1-97ad-f61df4b60144"></tyr-link>
    /// </tyr-item>
    #[test]
    fn enter_in_go_to_presses_nothing_else() {
        let code = include_str!("shell/palette.rs");
        let arm = code.split("\"Enter\" => {").nth(1).unwrap();
        let (prevents, runs) = (arm.find("ev.prevent_default();"), arm.find("run(c);"));
        assert!(prevents.is_some() && prevents < runs, "{arm}");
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
        assert!(
            spinner[..spinner.find("\n}\n").unwrap()]
                .contains("svg(\"i spin\", \"0 0 32 32\", \"3\", MARK)")
        );
        assert!(crate::icons::spinner_html().contains(crate::icons::MARK));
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

    /// <tyr-item id="71e2bf68-0ca8-4787-9023-5dddbc124e32" type="unittest">
    /// The page stops a `keydown` event that is no `KeyboardEvent` (Chrome's, when an entry
    /// of a list under an input is taken) before the app is loaded, so before any handler
    /// of the app sees it.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_keydown_without_a_key_reaches_no_handler() {
        let boot = include_str!("../static/boot.js");
        let guard = boot.find(r#"addEventListener("keydown""#).unwrap();
        let app = boot.find("import(").unwrap();
        assert!(guard < app);
        assert!(boot[guard..app].contains("instanceof KeyboardEvent"));
        assert!(boot[guard..app].contains("stopImmediatePropagation()"));
        // While the event goes down, before the handlers on the elements.
        assert!(boot[guard..app].contains("}, true);"));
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
        assert_eq!(check_note(&Wait::Reading), Some(Note::Loading("Checking…")));
        assert!(matches!(check_note(&failed), Some(Note::Failed(_))));
        assert_eq!(check_note(&Wait::Done), None);
        assert_eq!(
            check_chip_title(&Wait::Reading, CheckCounts::default(), 3, 2),
            "The check: checking…"
        );
        assert_eq!(
            check_chip_title(&failed, CheckCounts::default(), 3, 2),
            "The items could not be read: gone"
        );
        assert_eq!(
            check_chip_title(
                &Wait::Done,
                CheckCounts {
                    errors: 1,
                    gaps: 1,
                    warnings: 2
                },
                0,
                0
            ),
            "The check: 1 error, 1 gap, 2 warnings"
        );
        assert_eq!(
            check_chip_title(&Wait::Done, CheckCounts::default(), 0, 2),
            "The check: 0 errors, 0 gaps, 0 warnings; 2 only with --strict"
        );
        assert_eq!(
            check_chip_title(&Wait::Done, CheckCounts::default(), 3, 2),
            "The check: 0 errors, 0 gaps, 0 warnings; 3 known gaps; 2 only with --strict"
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
    /// A button that writes (Save, Create, Write or Insert, Check and Save of the model, Mark
    /// reviewed, Fix what tyr can) shows the loading icon and is marked busy while its
    /// write is on its way.
    /// <tyr-link type="verifies" target="0f11b69d-248f-4b34-9d83-cb2f12cb833c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn writes_show_they_are_busy() {
        let files = [
            ("edit.rs", include_str!("edit.rs"), &["Save"][..]),
            // Create, or Make items.
            ("form.rs", include_str!("itemize/form.rs"), &["{label}"]),
            (
                "build.rs",
                include_str!("build.rs"),
                &["{action}", "Save (Ctrl+Enter)"],
            ),
            ("model.rs", include_str!("model.rs"), &["Check", "Save"]),
            (
                "views",
                crate::views::SOURCE,
                // Mark reviewed, of a link and of a group.
                &["{words}", "Fix what tyr can"],
            ),
        ];
        for (name, src, labels) in files {
            for label in labels {
                // A label chosen in code (`{action}`: Write, or Insert) as written.
                let end = match label.strip_prefix('{') {
                    Some(_) => format!("{label}</button>"),
                    None => format!("\"{label}\"</button>"),
                };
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
    /// perspective not at all. The answers wrap before anything of them is cut, and in a
    /// narrow window a long list keeps to less than half of its height.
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
        assert!(rule(".rcard.changed-card").contains("flex: 1 0 0"));
        let p = crate::panes::REVIEW_SHARE;
        assert_eq!((p.1, p.2, p.3), (40, 15, 85));
        assert_eq!(crate::panes::Share::Review.clamp(5), 15);
        assert_eq!(crate::panes::Share::Review.clamp(95), 85);
        assert_eq!(crate::panes::Share::Review.clamp(60), 60);
        assert!(rule(".rcard-body").contains("overflow: auto"));
        assert!(rule(".rcard.changed-card").contains("min-height: min(260px, 60%)"));
        // Both answers are whole at every width: they go to a line of their own first.
        assert!(rule(".rcard-head").contains("flex-wrap: wrap"));
        assert!(rule(".answers").contains("flex-wrap: wrap"));
        assert!(css.contains(".split > #review-list { max-height: 45vh; overflow: auto; }"));
        let views = crate::views::SOURCE;
        let at = |s: &str| views.find(s).unwrap_or_else(|| panic!("no {s}"));
        let split = "class=\"split\" style=crate::panes::Share::ReviewList";
        assert!(at(split) < at("class=\"review-cards\""));
        assert!(at("class=\"rcard item-card\"") < at("<crate::panes::ShareSplitter/>"));
        assert!(
            at("<crate::panes::ShareSplitter/>") < at("class=\"rcard changed-card\" aria-label")
        );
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
        assert!(shell.contains("the filter New since you looked lists them."));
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

    /// <tyr-item id="b5c9ce4b-995d-4f21-a490-bb31944e4ed1" type="unittest">
    /// The keys table of the user guide's `docs/guide/web-ui.md` names the keys of the help's
    /// `KEYS` and no other, and that chapter names every key of the editor's (`EDITOR_KEYS`),
    /// apart from listed exceptions with their reason.
    /// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn guide_web_keys() {
        // (key, why the guide or the help leaves it out)
        const EXCEPTIONS: &[(&str, &str)] = &[];
        // A cell or a key's tokens: `(or X)` read as X, split on `,`, ` or ` and spaces.
        // Where a key works stands before it in both: `Tree: Home`.
        fn tokens(text: &str) -> Vec<String> {
            let text = text.trim();
            let text = ["Search:", "Tree:", "Current:", "Pinned:"]
                .iter()
                .find_map(|p| text.strip_prefix(p))
                .unwrap_or(text);
            let text = text.replace('`', "").replace("(or ", "").replace(')', "");
            (text.split(',').flat_map(|p| p.split(" or ")))
                .flat_map(|p| p.split_whitespace())
                // `Ctrl+K` is `ctrl+k`, but `A` is not `a`.
                .map(|t| {
                    if t.chars().count() == 1 {
                        t.to_string()
                    } else {
                        t.to_lowercase()
                    }
                })
                .collect()
        }
        let excepted = |k: &str| EXCEPTIONS.iter().any(|(e, _)| e.eq_ignore_ascii_case(k));
        let guide = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../docs/guide/web-ui.md"
        ))
        .unwrap();
        let start = guide
            .find("\n| Key | Does |\n")
            .expect("docs/guide/web-ui.md: the keys table");
        let table = &guide[start + 1..];
        let table = &table[..table.find("\n\n").unwrap_or(table.len())];
        let in_guide: std::collections::BTreeSet<String> = (table.lines().skip(2))
            .flat_map(|row| tokens(row.trim_start_matches('|').split(" | ").next().unwrap()))
            .collect();
        let in_help: std::collections::BTreeSet<String> =
            (KEYS.iter()).flat_map(|(k, _)| tokens(k)).collect();
        // The rules still find the keys: a change of form would leave nothing to compare.
        assert!(in_help.len() > 30, "{in_help:?}");
        let mut misses = Vec::new();
        for k in in_help.difference(&in_guide).filter(|k| !excepted(k)) {
            misses.push(format!(
                "the help (shell/help.rs KEYS) has `{k}`, the keys table of \
                 docs/guide/web-ui.md does not: add it to its row there, or to EXCEPTIONS in \
                 guide_web_keys with why"
            ));
        }
        for k in in_guide.difference(&in_help).filter(|k| !excepted(k)) {
            misses.push(format!(
                "docs/guide/web-ui.md's keys table has `{k}`, the help (shell/help.rs \
                 KEYS) does not: add it to KEYS, or to EXCEPTIONS in guide_web_keys with why"
            ));
        }
        // The editor's keys are told in the chapter's prose, not in the table.
        let web = guide.to_lowercase();
        // A key of one character in backticks (`` `# ` ``), a longer one as a word.
        let spans: std::collections::BTreeSet<&str> =
            web.split('`').skip(1).step_by(2).map(str::trim).collect();
        let words: std::collections::BTreeSet<&str> = (web.split_whitespace())
            .map(|w| w.trim_matches(|c: char| "`.,;:()".contains(c)))
            .filter(|w| w.chars().count() > 1)
            .collect();
        for (k, _) in crate::wysiwyg::EDITOR_KEYS {
            for t in tokens(k).into_iter().filter(|t| !excepted(t)) {
                let t = t.to_lowercase();
                if !spans.contains(t.as_str()) && !words.contains(t.as_str()) {
                    misses.push(format!(
                        "the editor's keys (wysiwyg.rs EDITOR_KEYS) have `{t}`, \
                         docs/guide/web-ui.md does not: tell it there, or add it to \
                         EXCEPTIONS in guide_web_keys with why"
                    ));
                }
            }
        }
        assert!(misses.is_empty(), "{}", misses.join("\n"));
    }

    /// <tyr-item id="348775b4-78c3-47aa-b697-0f2ba4c5429a" type="unittest">
    /// The help shows each alternative key or combination as a key of its own (`Alt+← →`
    /// one key), the separators between them as text and the context as a label, which put
    /// together read as the row's keys did; no key is empty or holds a separator, and none
    /// is longer than 12 characters, so that the key column of at most 11em wraps only
    /// between keys; under 760 px the key stands above its text.
    /// <tyr-link type="verifies" target="7d348254-1b51-4055-bcef-460d2086f97b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn help_keys_are_chips() {
        let mut contexts = Vec::new();
        for (keys, _) in KEYS.iter().chain(crate::wysiwyg::EDITOR_KEYS) {
            let (ctx, parts) = help::key_parts(keys);
            contexts.extend(ctx);
            let mut again = ctx.map(|c| format!("{c}: ")).unwrap_or_default();
            for p in &parts {
                match p {
                    help::KeyPart::Key(k) => {
                        assert!(!k.is_empty(), "{keys}");
                        assert!(!k.contains(", ") && !k.contains(" or "), "{keys}");
                        assert!(k.chars().count() <= 12, "{k} in {keys}");
                        again.push_str(k);
                    }
                    help::KeyPart::Sep(s) => again.push_str(s),
                }
            }
            assert_eq!(again, *keys);
        }
        assert_eq!(contexts, ["Search", "Tree", "Current", "Pinned"]);
        assert_eq!(
            help::key_parts("Alt+← →"),
            (None, vec![help::KeyPart::Key("Alt+← →")])
        );
        assert_eq!(
            help::key_parts("Pinned: Delete or p, J K").1,
            [
                help::KeyPart::Key("Delete"),
                help::KeyPart::Sep(" or "),
                help::KeyPart::Key("p"),
                help::KeyPart::Sep(", "),
                help::KeyPart::Key("J K"),
            ]
        );

        let css = include_str!("../static/tyr.css");
        let kbd = css
            .split("\nkbd {")
            .nth(1)
            .and_then(|r| r.split('}').next());
        assert!(kbd.is_some_and(|r| r.contains("white-space: nowrap")));
        assert!(css.contains(".dialog dl.keys { grid-template-columns: fit-content(11em) 1fr;"));
        let narrow = css
            .split("@media (max-width: 759.98px) {")
            .skip(1)
            .map(|b| b.split("\n}").next().unwrap_or(""))
            .collect::<String>();
        assert!(narrow.contains(".dialog dl.keys { grid-template-columns: minmax(0, 1fr);"));
    }

    /// <tyr-item id="6f862684-fbed-40e7-bbe5-bbdc47d52fef" type="unittest">
    /// The notices stand in the page's top right corner below the requests and the activity,
    /// at the window's top when it is narrow, over everything else. Each is drawn by its
    /// number with a Close button, whose click leaves the keyboard where it is, and is told
    /// as it comes; nothing in them asks for the keyboard. An item just made is scrolled
    /// well into view before it takes the keyboard.
    /// <tyr-link type="verifies" target="ce0fc7af-b4b6-479c-aa79-5b38a0124be2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn notices_stand_out_of_the_way() {
        let css = include_str!("../static/tyr.css");
        let rule = |css: &str, sel: &str| {
            let at = css
                .find(&format!("\n{sel} {{"))
                .unwrap_or_else(|| panic!("{sel}"));
            css[at..at + css[at..].find('}').unwrap()].to_string()
        };
        let corner = rule(css, ".corner");
        assert!(corner.contains("grid-row: 3") && corner.contains("right:"));
        assert!(!corner.contains("z-index"));
        let z = |sel: &str| -> u32 {
            let r = rule(css, sel);
            let v = &r[r.find("z-index: ").unwrap() + 9..];
            v[..v.find(';').unwrap()].parse().unwrap()
        };
        assert!(z(".toasts") > z(".overlay") && z(".overlay") > z(".side-stack"));
        let narrow = &css[css.find("  .corner { display: contents; }").unwrap()..];
        assert!(rule(narrow, "  .toasts").contains("top: 0; left: 0; right: 0"));
        let shell = include_str!("shell.rs");
        let corner = &shell[shell.find("class=\"corner\"").unwrap()..];
        assert!(corner.find("<Feed/>").unwrap() < corner.find("<Toasts/>").unwrap());

        let own = include_str!("shell/requests.rs");
        let own = &own[own.find("fn Toasts(").unwrap()..];
        for has in [
            r#"role="status" aria-live="polite" aria-atomic="false""#,
            "key=|t| t.n",
            r#"aria-label="Close this notice""#,
            "on:mousedown=|ev| ev.prevent_default()",
        ] {
            assert!(own.contains(has), "{has}");
        }
        // Only after a Close pressed by a key does the keyboard go elsewhere.
        assert_eq!(own.matches("keyboard::").count(), 2);
        assert!(own.contains("if had {\n            crate::keyboard::after("));

        let new = include_str!("itemize/new_item.rs");
        let settle = &new[new.find("pub fn settle()").unwrap()..];
        let shown = settle.find("if in_doc {\n        crate::views::show_selected();");
        assert!(shown.unwrap() < settle.find("keyboard::give(e)").unwrap());
        let form = include_str!("itemize/form.rs");
        assert_eq!(form.matches("st().landed.set(true);").count(), 1);
    }
}
