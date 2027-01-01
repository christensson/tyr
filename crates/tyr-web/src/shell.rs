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
pub use palette::{WHOLE, fuzzy, unitemized_files};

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
    crate::panes::keep_the_keyboard();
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
        let report = s.report.with(Option::is_some);
        let open = s.palette.get() || s.help.get() || s.feed.get() || report;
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
                    {crate::report::dialog()}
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
        // The Report dialog's keys are its own, on its text and links too: none waits or runs here.
        if s.report.with_untracked(Option::is_some) {
            return;
        }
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

/// What `e`, `R` or `U`, pressed now, does when no letter follows: on the item or the link that was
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
    if key == "U" {
        // Of no link shown, so it stands while another is chosen.
        return Callback::new(move |()| {
            let same = |r: &crate::state::Route| (&r.project, r.persp) == (&at.project, at.persp);
            if s.route.with_untracked(same) {
                crate::views::take_back();
            }
        });
    }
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
        // The Report dialog has every key while it is open: what one opened would lie under it.
        if s.report.with_untracked(Option::is_some) {
            if k == "Escape" && !e.is_composing() {
                s.report.set(None);
            }
            if (e.ctrl_key() || e.meta_key()) && k.eq_ignore_ascii_case("k") {
                e.prevent_default();
            }
            return;
        }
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
                let cur = s.route.with_untracked(|r| r.item.clone()).and_then(|c| {
                    s.index
                        .with_untracked(|i| i.find(&c).map(|r| i.found_by(r).to_string()))
                });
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
                crate::panes::show_tree_to_filter();
                crate::keyboard::to(&["#filter"]);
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
mod tests;
