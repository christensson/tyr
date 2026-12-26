//! A document's chapters (ADR 0053): the ⋯ beside a heading with its menu, and **Move…**, the
//! form that asks for the file and the place, says what the move does and shows it before it
//! is made with `edit_doc`. The chapters, their places and the words of both come from the
//! core ([`Outline`], `ops/chapter`); File and its new path are the ones of an item's Move…
//! (`moving.rs`). What is chosen is kept as a draft, as in the form of a new item.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use tyr_core::api::chapter::{ChapterLook, LostLink};
use tyr_core::api::place::{ChapterArgs, ChapterAt, ChapterOf, ChapterPlaces, Outline};

use crate::drafts::{self, Of};
use crate::icons::{Icon, icon};
use crate::itemize::{Places, new_item, shell_word};
use crate::md::escape;
use crate::moving::{NEW_FILE, may_hold, select, stepped};
use crate::state::{Persp, store};

/// Where the form stands in the document drawn: below a block of a part.
type Stand = (usize, usize);

/// A chapter being moved: where from and to, as last read, and what is chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Moving {
    project: String,
    /// The document it is in, and the line of its heading there.
    from: Outline,
    line: usize,
    /// The document it goes to, as it is now.
    to: Places,
    at: Option<ChapterAt>,
    /// What is typed as the path of a new file, while that is chosen.
    making: Option<String>,
    /// Something was chosen.
    touched: bool,
    /// The form asks for the chapter too: opened from Go to.
    pick: bool,
    /// Its heading is no longer in the document.
    gone: bool,
    /// The file chosen is being read: it offers nothing yet.
    #[serde(skip)]
    reading: bool,
}

impl Moving {
    /// The chapter of the heading on `line` of `from`, where it is now.
    fn open(project: &str, from: Outline, line: usize, pick: bool) -> Moving {
        let mut m = Moving {
            project: project.to_string(),
            line,
            pick,
            ..Moving::default()
        };
        m.go_into(Places {
            file: from.file.clone(),
            outline: Some(from.clone()),
            ..Places::default()
        });
        m.from = from;
        m.at = m.start();
        m
    }

    fn chapter(&self) -> Option<ChapterOf> {
        self.from.chapter(self.line).filter(|_| !self.gone)
    }

    /// Its heading, with what tells it from its equals.
    fn name(&self) -> String {
        (self.from.headings().find(|h| h.line == self.line)).map_or_else(String::new, |h| h.label())
    }

    /// To `to`, at no place yet.
    fn go_into(&mut self, to: Places) {
        (self.to, self.at, self.making, self.reading) = (to, None, None, false);
    }

    /// The places of the file chosen, in the core's words.
    fn places(&self) -> ChapterPlaces {
        match &self.to.outline {
            Some(to) if !self.gone && self.making.is_none() => {
                self.from.chapter_places(self.line, to)
            }
            _ => ChapterPlaces::default(),
        }
    }

    /// The place a file starts on: the chapter's own, or the only one.
    fn start(&self) -> Option<ChapterAt> {
        let places = self.places().places;
        let own = places.iter().find(|p| p.here);
        let one = places.first().filter(|_| places.len() == 1);
        own.or(one).map(|p| p.at)
    }

    /// Whether the place chosen is the one it has.
    fn here(&self) -> bool {
        (self.places().places.iter()).any(|p| p.here && Some(p.at) == self.at)
    }

    /// `edit_doc`'s arguments; `None` while something is to be chosen. `may`: whether its
    /// items may be in a file.
    fn args(&self, may: &dyn Fn(&str) -> bool) -> Option<ChapterArgs> {
        let chapter = self.chapter()?;
        if let Some(path) = &self.making {
            let path = path.trim();
            return may(path).then(|| ChapterArgs {
                file: self.from.file.clone(),
                heading: chapter.heading.named(),
                to: Some(path.to_string()),
                ..ChapterArgs::default()
            });
        }
        (self.from).chapter_args(self.line, self.to.outline.as_ref()?, self.at.as_ref()?)
    }

    /// The same in both files as they are `now`: the chapter found by its heading, the place
    /// by the one it names. A file that is missing for now changes nothing.
    fn follow(&self, from: Option<Outline>, to: Option<Places>) -> Moving {
        let mut m = self.clone();
        let find = |was: &Outline, line: usize, now: &Outline| {
            let h = was.headings().find(|h| h.line == line)?;
            new_item::same_heading(was, h, now).map(|h| h.line)
        };
        let same = self.from.file == self.to.file;
        let to = match same {
            true => from.as_ref().map(|o| Places {
                outline: Some(o.clone()),
                ..self.to.clone()
            }),
            false => to,
        };
        if let Some(now) = from {
            let line = find(&self.from, self.line, &now);
            m.gone = line.is_none();
            m.line = line.unwrap_or(self.line);
            // Its old heading is what finds it again, should it come back.
            if !m.gone {
                m.from = now;
            }
        }
        let (Some(now), None) = (to, &self.making) else {
            return m;
        };
        let line = |line: usize| find(self.to.outline.as_ref()?, line, now.outline.as_ref()?);
        let at = self.at.and_then(|at| {
            Some(match at {
                ChapterAt::Before { line: l } => ChapterAt::Before { line: line(l)? },
                ChapterAt::After { line: l } => ChapterAt::After { line: line(l)? },
                ChapterAt::Under { line: l } => ChapterAt::Under { line: line(l)? },
                ChapterAt::End => at,
            })
        });
        if now.outline.is_some() || !same {
            m.to = now;
        }
        let there = |p: ChapterAt| m.places().places.iter().any(|x| x.at == p);
        m.at = match self.touched {
            true => at.filter(|p| there(*p)),
            false => m.start(),
        };
        m
    }

    /// As it is kept in a draft: the headings find the chapter and the place again.
    fn to_keep(&self) -> Moving {
        let mut m = self.clone();
        for o in [Some(&mut m.from), m.to.outline.as_mut()]
            .into_iter()
            .flatten()
        {
            o.chapters.iter_mut().for_each(|c| c.parts.clear());
        }
        m
    }
}

/// The command that does what `a` asks for.
fn command(a: &ChapterArgs) -> String {
    let mut cmd = format!(
        "tyr doc {} --move {}",
        shell_word(&a.file),
        shell_word(&a.heading)
    );
    let rest = [
        ("before", &a.before),
        ("after", &a.after),
        ("under", &a.under),
        ("to", &a.to),
    ];
    for (flag, v) in rest {
        if let Some(v) = v {
            cmd.push_str(&format!(" --{flag} {}", shell_word(v)));
        }
    }
    cmd
}

/// What was looked at, and what it would do; or why it is refused.
#[derive(Clone, PartialEq)]
struct Looked {
    args: ChapterArgs,
    rev: u64,
    result: Result<ChapterLook, String>,
}

/// A move just made, said until it is closed.
#[derive(Clone, PartialEq)]
struct Moved {
    project: String,
    file: String,
    words: String,
    links: Vec<LostLink>,
}

/// The menu of a heading that is open: its line, and where in the document its ⋯ stands.
#[derive(Clone, PartialEq)]
struct Menu {
    line: usize,
    style: String,
    /// It opens to the left, or upwards: no room else.
    end: bool,
    up: bool,
}

/// Reference counted, not owned by a view: the document drawn again takes nothing away.
#[derive(Clone)]
struct State {
    moving: ArcRwSignal<Option<Moving>>,
    stand: ArcRwSignal<Option<Stand>>,
    /// The name of its draft.
    draft: ArcRwSignal<String>,
    /// Why nothing was written, or that the form is in the way of another.
    said: ArcRwSignal<String>,
    looked: ArcRwSignal<Option<Looked>>,
    moved: ArcRwSignal<Option<Moved>>,
    menu: ArcRwSignal<Option<Menu>>,
}

/// The heading that is to have the keyboard once it is drawn: its file, line and text.
type Land = Option<(String, usize, String)>;

thread_local! {
    static STATE: std::cell::OnceCell<State> = const { std::cell::OnceCell::new() };
    /// Counts what is asked for: an answer that comes after the next one is not for it.
    static TURN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The control that gets the keyboard when the form is drawn.
    static ASKED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    static LAND: std::cell::RefCell<Land> = const { std::cell::RefCell::new(None) };
}

fn st() -> State {
    STATE.with(|s| {
        s.get_or_init(|| State {
            moving: ArcRwSignal::new(None),
            stand: ArcRwSignal::new(None),
            draft: ArcRwSignal::new(String::new()),
            said: ArcRwSignal::new(String::new()),
            looked: ArcRwSignal::new(None),
            moved: ArcRwSignal::new(None),
            menu: ArcRwSignal::new(None),
        })
        .clone()
    })
}

fn turn() -> u32 {
    TURN.set(TURN.get() + 1);
    TURN.get()
}

fn find(sel: &str) -> Option<web_sys::HtmlElement> {
    let d = web_sys::window()?.document()?;
    d.query_selector(sel).ok()??.dyn_into().ok()
}

/// The keyboard to the first element `sel` finds, once drawn.
fn focus(sel: String) {
    request_animation_frame(move || {
        if let Some(e) = find(&sel) {
            let _ = e.focus();
        }
    });
}

/// Whether the items of the chapter `m` moves may be in `file`, a Markdown document.
fn fits(m: &Moving, file: &str) -> bool {
    let types: Vec<String> = m.chapter().map_or_else(Vec::new, |c| {
        let ids: Vec<String> = c.items.into_iter().map(|(id, _)| id).collect();
        crate::moving::types_of(&ids)
    });
    crate::itemize::is_markdown(file) && may_hold(file, &types)
}

fn args_of(m: &Moving) -> Option<ChapterArgs> {
    m.args(&|f| fits(m, f))
}

// ---------------------------------------------------------------------------------------------
// The menu of a heading

/// The ⋯ beside a heading, as HTML; none for the document's title, which has nothing in its
/// menu.
pub fn button(h: &new_item::DrawnHead) -> Option<String> {
    if h.title {
        return None;
    }
    let name = escape(&format!("More for the chapter {}", h.label));
    Some(format!(
        "<button type=\"button\" class=\"icon sm ghost chapter-more\" data-chapter-menu=\"{}\" aria-haspopup=\"menu\" aria-expanded=\"false\" aria-label=\"{name}\" title=\"Move this chapter\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg></button>",
        h.line,
        Icon::Ellipsis.body()
    ))
}

fn more(line: usize) -> String {
    format!(".doc [data-chapter-menu=\"{line}\"]")
}

/// The ⋯ of the heading on `line` is pressed: its menu opens, or closes.
pub fn press(line: usize) {
    let menu = st().menu;
    if menu.with_untracked(|m| m.as_ref().is_some_and(|m| m.line == line)) {
        return close_menu(false);
    }
    close_menu(false);
    let (Some(b), Some(doc)) = (find(&more(line)), find(".doc")) else {
        return;
    };
    let _ = b.set_attribute("aria-expanded", "true");
    let (b, d) = (b.get_bounding_client_rect(), doc.get_bounding_client_rect());
    let height = web_sys::window().and_then(|w| w.inner_height().ok()?.as_f64());
    let below = height.unwrap_or(f64::MAX) - b.bottom();
    // Its list is as wide as the builder's: from the button's right edge where the left has
    // no room.
    let end = b.left() + 230.0 > d.right();
    menu.set(Some(Menu {
        line,
        style: format!(
            "left: {:.0}px; top: {:.0}px; width: {:.0}px; height: {:.0}px",
            b.left() - d.left(),
            b.top() - d.top(),
            b.width(),
            b.height()
        ),
        end,
        up: crate::builder::menu_up(below, b.top(), 60.0),
    }));
    focus(".chapter-menu [role=menuitem]".into());
}

/// The menu closes; `back`: its ⋯ has the keyboard again.
fn close_menu(back: bool) {
    let menu = st().menu;
    let Some(m) = menu.get_untracked() else {
        return;
    };
    menu.set(None);
    if let Some(b) = find(&more(m.line)) {
        let _ = b.set_attribute("aria-expanded", "false");
        if back {
            let _ = b.focus();
        }
    }
}

/// The menu open in the document, if any: over the text, beside its ⋯.
pub fn menu() -> AnyView {
    let menu = st().menu;
    on_cleanup(|| close_menu(false));
    (move || {
        let m = menu.get()?;
        let line = m.line;
        Some(view! {
            <span class="qb-menu-at chapter-menu" class:end=m.end style=m.style>
                <div class="qb-menu" class:up=m.up role="menu" aria-label="The chapter"
                    on:keydown=move |ev| {
                        let k = ev.key();
                        if k == "Escape" || k == "Tab" {
                            close_menu(true);
                        }
                        // One entry: the arrows stay on it, and choose no text.
                        if k == "Escape" || k.starts_with("Arrow") {
                            ev.prevent_default();
                        }
                        if k != "Tab" {
                            ev.stop_propagation();
                        }
                    }
                    on:focusout=move |ev| {
                        let to = ev.related_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
                        let inside = to.as_ref().is_some_and(|t| matches!(t.closest(".chapter-menu"), Ok(Some(_))));
                        // Its own button closes it by the press.
                        let own = to.is_some_and(|t| t.has_attribute("data-chapter-menu"));
                        if !inside && !own { close_menu(false) }
                    }>
                    <button type="button" role="menuitem" class="sm ghost" title="Move the chapter with its items (tyr doc FILE --move)"
                        on:click=move |_| { close_menu(true); open(line, false); }>{icon(Icon::Move)}"Move…"</button>
                </div>
            </span>
        })
    })
    .into_any()
}

// ---------------------------------------------------------------------------------------------
// Opening, keeping and closing the form

/// Whether the form is open in the document shown (followed): it waits with changes then.
pub fn is_open() -> bool {
    let s = st();
    let route = store().route;
    s.stand.with(Option::is_some)
        && s.moving.with(|m| {
            m.as_ref().is_some_and(|m| {
                route.with(|r| r.project == m.project && r.file.as_deref() == Some(&m.from.file))
            })
        })
}

/// The block of part `k` the form stands below, if it is in that part (followed).
pub fn stands_in(k: usize) -> Option<usize> {
    st().stand.get().filter(|(at, _)| *at == k).map(|(_, b)| b)
}

/// Whether the form is open with something chosen: it says so and is shown again, so that
/// another one does not take its place. An untouched one is closed.
pub fn in_the_way() -> bool {
    let s = st();
    match s.moving.with_untracked(|m| m.as_ref().map(|m| m.touched)) {
        None => false,
        Some(false) => {
            leave(false);
            false
        }
        Some(true) => {
            s.said
                .set("This form is still open: finish it or cancel it first".into());
            reveal();
            true
        }
    }
}

/// The form goes from the page; `drop`: and what was chosen with it.
fn leave(drop: bool) {
    let s = st();
    turn();
    if let Some(m) = s.moving.get_untracked().filter(|_| drop) {
        drafts::drop(&m.project, &Of::Chapter(s.draft.get_untracked()));
    }
    s.stand.set(None);
    s.moving.set(None);
    s.looked.set(None);
    s.said.set(String::new());
}

/// The form in view again, in its document.
fn reveal() {
    let Some(file) = st()
        .moving
        .with_untracked(|m| m.as_ref().map(|m| m.from.file.clone()))
    else {
        return;
    };
    to_document(&file, None);
    show(30);
}

/// Document shows `file`; its item stays the one shown where it is in that file, else
/// `item`.
fn to_document(file: &str, item: Option<String>) {
    let s = store();
    let mut r = s.route.get_untracked();
    if r.persp == Persp::Document && r.file.as_deref() == Some(file) {
        return;
    }
    let stays = r.item.as_ref().is_some_and(|i| {
        (s.index).with_untracked(|x| x.find(i).is_some_and(|row| row.file == file))
    });
    if !stays {
        r.item = item;
    }
    (r.persp, r.file, r.q, r.sort) = (Persp::Document, Some(file.to_string()), None, None);
    s.panes.drawer.set(None);
    s.go(r);
}

/// The form scrolled into view, the keyboard in what needs an answer, once it is drawn.
fn show(tries: u32) {
    request_animation_frame(move || {
        let first = ASKED.get().unwrap_or(".move-chapter [data-place]");
        let Some(form) = find(".move-chapter") else {
            if tries > 0 {
                show(tries - 1);
            }
            return;
        };
        ASKED.set(None);
        if let Some(e) = find(first).or_else(|| find(".move-chapter :is(select, input, button)")) {
            let _ = e.focus();
        }
        whole(&form);
    });
}

fn whole(form: &web_sys::HtmlElement) {
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Nearest);
    form.scroll_into_view_with_scroll_into_view_options(&o);
}

/// Move… of Go to: the form for the chapter chosen in the document, else for the one being
/// read, with a list of them all.
pub fn ask() {
    let s = store();
    if s.route
        .with_untracked(|r| r.persp != Persp::Document || r.file.is_none())
    {
        let why = crate::edit::read_only_why(None);
        let why = why.unwrap_or_else(|| "Open the document the chapter is in first".into());
        return s.toast(why, true);
    }
    if let Some(why) = crate::itemize::blocked() {
        return s.toast(why, true);
    }
    let heads = crate::itemize::heads_drawn();
    let chosen = untrack(crate::itemize::heading_alone_chosen);
    let bar = find(".doc-bar").map_or(0.0, |b| b.get_bounding_client_rect().bottom());
    let below = |line: usize| {
        crate::itemize::heading_drawn(line)
            .is_some_and(|e| e.get_bounding_client_rect().bottom() > bar)
    };
    let mut can = heads.iter().filter(|h| !h.title);
    let at = (can.clone())
        .find(|h| Some(h.line) == chosen)
        .or_else(|| can.clone().find(|h| below(h.line)))
        .or_else(|| can.next_back());
    match at {
        Some(h) => open(h.line, true),
        None => s.toast("This document has no chapter to move", true),
    }
}

/// Open the form for the chapter of the heading on `line` of the document drawn, once its
/// places are read.
pub fn open(line: usize, pick: bool) {
    let s = store();
    if let Some(why) = crate::itemize::blocked() {
        return s.toast(why, true);
    }
    if crate::itemize::in_the_way() {
        return;
    }
    // A text being edited keeps the document from showing the chapter where it goes.
    if find(".doc-wrap :is(.prose-edit, .doc-item-body.editing, form.builder)").is_some() {
        return s.toast("Finish what you are editing in this document first", true);
    }
    let (project, file) = crate::itemize::document_drawn();
    let heads = crate::itemize::heads_drawn();
    let Some(head) = heads.into_iter().find(|h| h.line == line) else {
        return;
    };
    if head.title {
        return s.toast("The document's title stays where it is", true);
    }
    let mine = turn();
    leptos::task::spawn_local(async move {
        let read = new_item::places(&file).await;
        if TURN.get() != mine || crate::itemize::document_drawn() != (project.clone(), file) {
            return;
        }
        let read = match read {
            Ok(p) => p,
            Err(e) => return s.toast(e.message, true),
        };
        // Moved by a change not drawn yet.
        let now = read.outline.and_then(|o| {
            let at = (o
                .headings()
                .find(|h| h.line == head.line && h.text == head.text))
            .or_else(|| o.headings().find(|h| h.label() == head.label))?
            .line;
            Some((o, at))
        });
        let Some((outline, line)) = now else {
            let why = "The document changed just now: choose the chapter again";
            return s.toast(why, true);
        };
        let m = Moving::open(&project, outline, line, pick);
        // Gone on with, where it was asked for before.
        let same = |k: &Moving| k.from.file == m.from.file && k.name() == m.name();
        if let Some((name, _)) = kept().into_iter().find(|(_, k)| same(k)) {
            return go_on(name);
        }
        put(m, drafts::name());
        draw();
        show(30);
    });
}

/// `m` is what the form asks about, its draft `name`d.
fn put(m: Moving, name: String) {
    let s = st();
    turn();
    crate::itemize::unchoose();
    s.moved.set(None);
    s.said.set(String::new());
    s.looked.set(None);
    s.draft.set(name);
    s.moving.set(Some(m));
}

/// The form stands below its heading in the document drawn; it goes where that is gone.
fn draw() {
    let s = st();
    let Some(m) = s.moving.get_untracked() else {
        return;
    };
    let (project, file) = crate::itemize::document_drawn();
    if (&project, &file) != (&m.project, &m.from.file) {
        return;
    }
    let heads = crate::itemize::heads_drawn();
    let name = m.name();
    let own = (heads.iter()).find(|h| h.line == m.line && h.label == name);
    let at = own.or_else(|| heads.iter().find(|h| h.label == name));
    match at {
        Some(h) => {
            if s.stand.get_untracked() != Some((h.part, h.block)) {
                s.stand.set(Some((h.part, h.block)));
            }
        }
        None => {
            leave(true);
            store().toast(format!("The chapter {name} is no longer there"), true);
        }
    }
}

/// A document is drawn: the form in it, or, of another one, put aside. What was chosen stays
/// its draft.
pub fn drawn() {
    let s = st();
    close_menu(false);
    let (project, file) = crate::itemize::document_drawn();
    // Drawn once more while the view is on its way to another.
    let on_way = store()
        .route
        .with_untracked(|r| r.file.as_deref() != Some(&file));
    if on_way {
        return;
    }
    let other = |p: &str, f: &str| p != project || f != file;
    let gone = s.moving.with_untracked(|m| {
        m.as_ref()
            .filter(|m| other(&m.project, &m.from.file))
            .map(|m| m.touched)
    });
    match gone {
        Some(touched) => leave(!touched),
        None => draw(),
    }
    // What a move did is said where it went; the links it broke, until they are looked at.
    let old = |m: &Moved| m.project != project || (m.links.is_empty() && m.file != file);
    if s.moved.with_untracked(|m| m.as_ref().is_some_and(old)) {
        s.moved.set(None);
    }
}

fn close() {
    let line = st().stand.get_untracked().and_then(|(part, block)| {
        let heads = crate::itemize::heads_drawn();
        let h = heads
            .into_iter()
            .find(|h| (h.part, h.block) == (part, block));
        h.map(|h| h.line)
    });
    leave(true);
    if let Some(l) = line {
        focus(more(l));
    }
}

/// The chapters chosen to be moved in the project shown and not moved: their drafts' names.
fn kept() -> Vec<(String, Moving)> {
    (drafts::all(&store().project(), drafts::CHAPTER).into_iter())
        .filter_map(|(n, d)| Some((n, serde_json::from_str(&d.text).ok()?)))
        .collect()
}

/// What is not finished in the project shown (followed), but not the form that is shown: the
/// draft's name, and what it is.
pub fn unfinished() -> Vec<(String, String)> {
    drafts::follow();
    let doc = store().route.with(|r| r.persp == Persp::Document);
    let shown = (doc && is_open()).then(|| st().draft.get());
    (untrack(kept).into_iter())
        .filter(|(n, _)| Some(n) != shown.as_ref())
        .map(|(n, m)| (n, format!("Move the chapter {}", m.name())))
        .collect()
}

/// The draft `name` goes, and the form with it.
pub fn drop_draft(name: &str) {
    drafts::discard(&store().project(), &Of::Chapter(name.to_string()));
    if st().draft.with_untracked(|d| d == name) {
        leave(true);
    }
}

/// **Continue**: the form of the draft `name` again, in both files as they are now.
pub fn go_on(name: String) {
    let s = store();
    let state = st();
    if state.moving.with_untracked(Option::is_some) && state.draft.with_untracked(|d| *d == name) {
        return reveal();
    }
    if crate::itemize::in_the_way() {
        return;
    }
    let project = s.project();
    let mine = turn();
    leptos::task::spawn_local(async move {
        let Some(m) = (kept().into_iter().find(|(n, _)| *n == name)).map(|(_, m)| m) else {
            return s.toast("That move was made or dropped in another window", false);
        };
        let from = new_item::places(&m.from.file).await;
        let to = new_item::places(&m.to.file).await;
        if TURN.get() != mine || s.project() != project {
            return;
        }
        let from = match from {
            Ok(p) => p.outline,
            Err(e) => return s.toast(e.message, true),
        };
        let missing = from.is_none();
        let now = m.follow(from, to.ok());
        if missing || now.gone {
            drop_draft(&name);
            let what = format!("{} in {}", m.name(), m.from.file);
            return s.toast(format!("The chapter {what} is no longer there"), true);
        }
        drafts::open(&project, &Of::Chapter(name.clone()));
        put(now, name);
        draw();
        reveal();
    });
}

// ---------------------------------------------------------------------------------------------
// The form

/// The links a move takes from its headings, `done` or before it; many of them folded.
fn link_list(links: &[LostLink], done: bool) -> AnyView {
    if links.is_empty() {
        return ().into_any();
    }
    let n = crate::shell::counted(links.len(), "link", "links");
    let title = match (done, links.len()) {
        (false, 1) => format!("{n} would no longer lead to its heading; it is not changed:"),
        (false, _) => format!("{n} would no longer lead to their headings; they are not changed:"),
        (true, _) => format!("{n} to change:"),
    };
    let rows = (links.iter())
        .map(|l| {
            let (file, line) = (l.file.clone(), l.line);
            let words = l.line(done);
            // After the move each is a way to where it stands.
            match done {
                true => view! { <li><button type="button" class="link" title="Show it in its document"
                    on:click=move |_| crate::views::open_at(file.clone(), line)>{words}</button></li> }
                .into_any(),
                false => view! { <li>{words}</li> }.into_any(),
            }
        })
        .collect_view();
    view! { <details class="lost-links" open=links.len() <= 5><summary>{title}</summary><ul>{rows}</ul></details> }
        .into_any()
}

/// What the form keeps, and what it reads again while it is shown.
fn follow_project() {
    let s = store();
    let state = st();
    // Kept with each choice, while the form is shown.
    {
        let state = state.clone();
        crate::effects::effect(move || {
            let Some(m) = state.moving.get().filter(|m| m.touched && !m.reading) else {
                return;
            };
            if let Ok(text) = serde_json::to_string(&m.to_keep()) {
                let of = Of::Chapter(state.draft.get_untracked());
                drafts::keep(&m.project, &of, "", &text);
            }
        });
    }
    // Both files again when the project changes, and once the server is back.
    // At once too: they may have changed while the form was not shown.
    crate::effects::effect(move || {
        let _ = (s.rev.get(), s.live.get());
        let Some(was) = state.moving.get_untracked() else {
            return;
        };
        let moving = state.moving.clone();
        leptos::task::spawn_local(async move {
            let Ok(from) = new_item::places(&was.from.file).await else {
                return;
            };
            let to = match was.to.file == was.from.file {
                true => None,
                false => new_item::places(&was.to.file).await.ok(),
            };
            let same = |m: &Moving| {
                (&m.from.file, &m.to.file) == (&was.from.file, &was.to.file) && !m.reading
            };
            let now = moving.get_untracked().filter(same);
            if let Some(m) = now {
                let next = m.follow(from.outline, to);
                if next != m {
                    moving.set(Some(next));
                }
            }
        });
    });
}

/// Ask what the move as chosen does, whenever that or the project changes.
fn look_ahead(args: Memo<Option<ChapterArgs>>, here: Memo<bool>) {
    let s = store();
    let looked = st().looked;
    crate::effects::effect(move || {
        let (rev, _) = (s.rev.get(), s.live.get());
        let looked = looked.clone();
        let Some(a) = args.get().filter(|_| !here.get()) else {
            return looked.set(None);
        };
        let project = s.project();
        leptos::task::spawn_local(async move {
            let sent = serde_json::to_value(&a).unwrap_or_default();
            let r = crate::api::op_as::<ChapterLook>(&project, "chapter", sent).await;
            // Something else chosen meanwhile, or changed.
            if args.try_get_untracked().flatten().as_ref() != Some(&a)
                || s.rev.get_untracked() != rev
            {
                return;
            }
            let was = looked.with_untracked(|l| {
                let l = l.as_ref().filter(|l| l.args == a)?;
                l.result.as_ref().ok()?.expected.clone()
            });
            let result = r.map(|(l, _)| l).map_err(|e| e.message);
            let changed = |l: &ChapterLook| was.is_some() && l.expected != was;
            if result.as_ref().is_ok_and(changed) {
                st().said
                    .set("The chapter changed meanwhile: below is what moving it does now".into());
            }
            looked.set(Some(Looked {
                args: a,
                rev,
                result,
            }));
        });
    });
}

/// The form of **Move…**, below the chapter's heading.
pub fn form() -> AnyView {
    let s = store();
    let state = st();
    let moving = RwSignal::from(state.moving.clone());
    let said = RwSignal::from(state.said.clone());
    let looked = RwSignal::from(state.looked.clone());
    let busy = RwSignal::new(false);
    follow_project();
    let of = move |f: fn(&Moving) -> String| moving.with(|m| m.as_ref().map(f).unwrap_or_default());
    let name = crate::effects::memo(move || of(Moving::name));
    let args = crate::effects::memo(move || moving.with(|m| m.as_ref().and_then(args_of)));
    let here = crate::effects::memo(move || moving.with(|m| m.as_ref().is_some_and(Moving::here)));
    look_ahead(args, here);
    let making =
        crate::effects::memo(move || moving.with(|m| m.as_ref().and_then(|m| m.making.clone())));
    let making_new = crate::effects::memo(move || making.with(Option::is_some));
    // The files its items may be in, its own first of all.
    let all = crate::moving::all_files();
    let files = crate::effects::memo(move || {
        all.with(|all| {
            moving.with(|m| {
                let Some(m) = m else { return Vec::new() };
                let fits = |f: &&String| **f == m.from.file || fits(m, f);
                all.iter().filter(fits).cloned().collect::<Vec<_>>()
            })
        })
    });
    let file = crate::effects::memo(move || of(|m| m.to.file.clone()));
    let heads = crate::effects::memo(move || {
        moving.with(|m| match m {
            Some(m) if m.pick => chapters_of(&m.from),
            _ => Vec::new(),
        })
    });
    let line = crate::effects::memo(move || moving.with(|m| m.as_ref().map_or(0, |m| m.line)));
    let offered = crate::effects::memo(move || {
        moving.with(|m| m.as_ref().map(Moving::places).unwrap_or_default())
    });
    let at = crate::effects::memo(move || moving.with(|m| m.as_ref().and_then(|m| m.at)));
    // Each list is drawn again only when others are offered, not as one is chosen in it: that
    // would take the keyboard away. A file that could not be read is no longer the one chosen.
    let refused = RwSignal::new(0u32);
    let chapter_row = move || {
        heads.with(|heads| {
            let words: Vec<String> = heads.iter().map(|(_, w)| w.clone()).collect();
            let k = heads.iter().position(|(l, _)| *l == line.get());
            match words.is_empty() {
                true => String::new(),
                false => select("data-chapter", "Chapter", &words, k),
            }
        })
    };
    let file_row = move || {
        refused.track();
        files.with(|f| {
            let k = match making_new.get_untracked() {
                true => Some(f.len()),
                false => f.iter().position(|x| file.with_untracked(|now| x == now)),
            };
            let mut f = f.clone();
            f.push(NEW_FILE.into());
            select("data-file", "File", &f, k)
        })
    };
    let place_row = move || {
        offered.with(|o| {
            if o.places.is_empty() {
                return String::new();
            }
            let top = o.places.iter().map(|p| p.level).min().unwrap_or(1);
            let words: Vec<String> = (o.places.iter())
                .map(|p| {
                    let here = if p.here { " (here now)" } else { "" };
                    stepped(p.level, top, &format!("{}{here}", p.text))
                })
                .collect();
            let at = at.get_untracked();
            let k = o.places.iter().position(|p| Some(p.at) == at);
            select("data-place", "Place", &words, k)
        })
    };
    // What was looked at is what is chosen, in the project as it is.
    let ready = crate::effects::memo(move || {
        let now = args.get();
        looked.with(|l| {
            let l = l.as_ref().filter(|l| Some(&l.args) == now.as_ref())?;
            let ok = l.result.as_ref().is_ok_and(|x| !x.unchanged);
            (ok && l.rev == s.rev.get()).then_some(())
        })
    });
    let update = move |f: &dyn Fn(&mut Moving)| {
        said.set(String::new());
        moving.update(|m| {
            if let Some(m) = m {
                m.touched = true;
                f(m);
            }
        });
    };
    let choose_file = move |value: String| {
        let mine = turn();
        let before = moving.get_untracked();
        update(&|m| {
            m.go_into(Places {
                file: value.clone(),
                ..Places::default()
            });
            m.reading = true;
        });
        leptos::task::spawn_local(async move {
            let read = new_item::places(&value).await;
            if TURN.get() != mine {
                return;
            }
            match read {
                Ok(to) => moving.update(|m| {
                    if let Some(m) = m {
                        m.go_into(to.clone());
                        m.at = m.start();
                    }
                }),
                // The file before, whose places are known.
                Err(e) => {
                    moving.set(before);
                    said.set(e.message);
                    refused.update(|n| *n += 1);
                    focus(".move-chapter [data-file]".into());
                }
            }
        });
    };
    let chosen = move |ev: web_sys::Event| {
        let e = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok());
        let Some((e, Ok(k))) = e.map(|e| (e.clone(), e.value().parse::<usize>())) else {
            return;
        };
        if e.has_attribute("data-file") {
            match files.with_untracked(|f| f.get(k).cloned()) {
                Some(f) => choose_file(f),
                None => {
                    turn();
                    update(&|m| {
                        m.go_into(Places::default());
                        m.making = Some(String::new());
                    });
                    focus(".move-chapter [data-new-file]".into());
                }
            }
        } else if e.has_attribute("data-chapter") {
            let Some((l, _)) = heads.with_untracked(|h| h.get(k).cloned()) else {
                return;
            };
            // Below the heading chosen now, where it is open again.
            ASKED.set(Some(".move-chapter [data-chapter]"));
            let m = moving.get_untracked().unwrap_or_default();
            leave(true);
            put(Moving::open(&m.project, m.from, l, true), drafts::name());
            draw();
            show(30);
        } else {
            let p = offered.with_untracked(|o| o.places.get(k).map(|p| p.at));
            update(&|m| m.at = p);
        }
    };
    let go = move || {
        if ready.get_untracked().is_none() || busy.get_untracked() {
            return;
        }
        let Some(Ok(look)) = looked.with_untracked(|l| l.as_ref().map(|l| l.result.clone())) else {
            return;
        };
        let Some(mut a) = args.get_untracked() else {
            return;
        };
        a.expected = look.expected.clone();
        busy.set(true);
        said.set(String::new());
        let project = s.project();
        let of = Of::Chapter(st().draft.get_untracked());
        let sent = drafts::load(&project, &of);
        let mine = turn();
        crate::edit::write_in_form("edit_doc", json!(a), "Moved", move |r| {
            busy.try_set(false);
            let ours = TURN.get() == mine;
            match r {
                Ok(v) => {
                    drafts::saved(&project, &of, sent.as_ref());
                    let moved = moved_of(&project, &v);
                    if ours {
                        leave(true);
                        land(&v);
                    }
                    st().moved.set(moved);
                }
                Err(e) if ours => st().said.set(e.message),
                Err(e) => s.toast(e.message, true),
            }
        });
    };
    let what_it_does = move || {
        looked.with(|l| {
            let l = l
                .as_ref()
                .filter(|_| args.with(Option::is_some) && !here.get())?;
            Some(match &l.result {
                Err(e) => view! { <p class="error-text">{crate::shell::said(e)}</p> }.into_any(),
                Ok(l) => {
                    let lines = l
                        .lines()
                        .into_iter()
                        .map(|t| view! { <li>{t}</li> })
                        .collect_view();
                    view! { <ul>{lines}</ul>{link_list(&l.links, false)} }.into_any()
                }
            })
        })
    };
    let status = move || {
        let m = moving.get().unwrap_or_default();
        let offers = offered.with(|o| !o.places.is_empty());
        match () {
            () if m.reading => "Reading the file…".to_string(),
            () if m.gone => "It is no longer in its document".to_string(),
            () if here.get() => "It is there already".to_string(),
            () if m.making.is_some() && args.with(Option::is_none) => {
                "Name a Markdown file the model lets its items be in".to_string()
            }
            () if m.making.is_some() => {
                let f = m.making.unwrap_or_default();
                match all.with(|a| a.iter().any(|x| x == f.trim())) {
                    true => "This file is there: it goes to its end".to_string(),
                    false => String::new(),
                }
            }
            () if !offers => "No place in this file works for it".to_string(),
            () if m.at.is_none() => "Choose the place first".to_string(),
            () => String::new(),
        }
    };
    view! {
        <div class="edit-form move-chapter" role="group" aria-label=move || format!("Move the chapter {}", name.get())
            on:change=chosen
            on:input=move |ev| {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok());
                if let Some(e) = e {
                    turn();
                    update(&|m| m.making = Some(e.value()));
                }
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" { ev.prevent_default(); ev.stop_propagation(); close(); }
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) { ev.prevent_default(); go(); }
            }>
            <h4>{move || format!("Move the chapter {}", name.get())}</h4>
            <div class="asked" inner_html=chapter_row></div>
            <div class="asked" inner_html=file_row></div>
            {crate::moving::path_box(making_new, making)}
            <div class="asked" inner_html=place_row></div>
            {move || offered.with(ChapterPlaces::left_out_words).map(|w| view! { <p class="muted">{w}</p> })}
            <div class="does" role="status">{what_it_does}</div>
            <pre class="cmd" hidden=move || here.get() || args.with(Option::is_none)>{move || args.with(|a| a.as_ref().map(command))}</pre>
            {move || Some(said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text" role="alert">{crate::shell::said(&e)}</p> })}
            <div class="form-actions">
                <button type="button" class="primary" aria-keyshortcuts="Control+Enter" title="Move it (Ctrl+Enter)"
                    aria-busy=move || busy.get().to_string()
                    // Not `disabled`: a look at a change would take the keyboard from it.
                    aria-disabled=move || (busy.get() || ready.get().is_none()).then_some("true")
                    on:click=move |_| go()>{move || busy.get().then(crate::icons::spinner)}"Move"</button>
                <button type="button" on:click=move |_| close()>"Cancel"</button>
                <span class="muted" role="status">{status}</span>
            </div>
        </div>
    }
    .into_any()
}

/// The chapters of `o` that can be moved, with their lines, stepped in by their level.
fn chapters_of(o: &Outline) -> Vec<(usize, String)> {
    let heads = || (o.headings()).filter(|h| o.chapter(h.line).is_some_and(|c| !c.title));
    let top = heads().map(|h| h.level).min().unwrap_or(1);
    heads()
        .map(|h| (h.line, stepped(h.level, top, &h.label())))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// After the move

/// What `edit_doc`'s answer `v` says of the move made.
fn moved_of(project: &str, v: &Value) -> Option<Moved> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let m = &v["moved"];
    let file = s(v["files"].as_array()?.last()?);
    let place = s(&v["place"]["text"]);
    let mut words = format!("Moved {} {place}, {file}:{}", s(&m["heading"]), v["line"]);
    words.push_str(&format!(
        ". It was {}, {}:{}",
        s(&m["was"]["text"]),
        s(&v["file"]),
        m["was_line"]
    ));
    if let Some(f) = v["files_removed"][0].as_str() {
        words.push_str(&format!(". {f} held nothing else and is removed"));
    }
    Some(Moved {
        project: project.to_string(),
        file,
        words: words + ".",
        links: serde_json::from_value(v["links"].clone()).unwrap_or_default(),
    })
}

/// The chapter moved is shown where it is now, with the keyboard on its ⋯.
fn land(v: &Value) {
    let file = (v["files"].as_array().and_then(|f| f.last())).and_then(Value::as_str);
    let (Some(file), Some(line)) = (file, v["line"].as_u64()) else {
        return;
    };
    let text = v["moved"]["heading"].as_str().unwrap_or_default();
    LAND.set(Some((file.to_string(), line as usize, text.to_string())));
    to_document(file, None);
    request_animation_frame(settle);
    // Never drawn there (changed again meanwhile): the keyboard is left alone.
    let mine = turn();
    let over = move || {
        if TURN.get() == mine {
            LAND.set(None);
        }
    };
    set_timeout(over, std::time::Duration::from_secs(5));
}

/// The chapter just moved takes the keyboard once the document is drawn with it there.
pub fn settle() {
    let Some((file, line, text)) = LAND.with(|l| l.borrow().clone()) else {
        return;
    };
    let there = |h: &new_item::DrawnHead| h.line == line && h.text == text;
    if crate::itemize::document_drawn().1 != file
        || !crate::itemize::heads_drawn().iter().any(there)
    {
        return;
    }
    let Some(head) = crate::itemize::heading_drawn(line) else {
        return;
    };
    // The document is drawn once more when the project's new state comes, which takes the
    // keyboard from it: kept for that, unless the user went on.
    let has = web_sys::window().and_then(|w| w.document()?.active_element());
    let has = has.filter(|e| e.tag_name() != "BODY");
    // The title of a new document has no menu.
    let e = find(&more(line)).or_else(|| {
        let _ = head.set_attribute("tabindex", "-1");
        head.clone().dyn_into().ok()
    });
    match (has, e) {
        (Some(has), Some(e)) if e.is_same_node(Some(&has)) => return,
        (Some(_), _) => return LAND.set(None),
        (None, Some(e)) => {
            let _ = e.focus();
        }
        (None, None) => {}
    }
    // After the focus, which scrolls too, and the document's own scroll to its item.
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Start);
    request_animation_frame(move || head.scroll_into_view_with_scroll_into_view_options(&o));
}

/// The bar under Document's bar after a move: what moved, where it was, and the links it
/// broke.
pub fn bar() -> AnyView {
    let moved = st().moved;
    (move || {
        let m = moved.get()?;
        let moved = moved.clone();
        Some(view! {
            <div class="choose-bar" role="status">
                <span>{m.words}</span>
                <button class="sm ghost" on:click=move |_| moved.set(None)>"Close"</button>
                {link_list(&m.links, true)}
            </div>
        })
    })
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::place::{Chapter, Heading, Part, told_apart};

    /// A document `file` of headings (level, text, line) with the items under each, by name
    /// and the level of their title.
    fn outline(file: &str, heads: &[(usize, &str, usize, &[(&str, usize)])]) -> Outline {
        let all: Vec<_> = heads.iter().map(|h| (h.0, h.1, h.2)).collect();
        let chapters = heads.iter().zip(told_apart(&all)).map(|(h, apart)| {
            let item = |(name, level): &(&str, usize)| Part::Item {
                id: format!("id-{name}"),
                name: name.to_string(),
                level: Some(*level),
            };
            Chapter {
                heading: Some(Heading {
                    text: h.1.into(),
                    level: h.0,
                    line: h.2,
                    whole: format!("{} {}", "#".repeat(h.0), h.1),
                    apart,
                }),
                code: None,
                parts: h.3.iter().map(item).collect(),
            }
        });
        Outline {
            file: file.into(),
            source: false,
            chapters: chapters.collect(),
        }
    }

    fn kettle() -> Outline {
        outline(
            "a.md",
            &[
                (1, "Kettle", 1, &[]),
                (2, "Heating", 3, &[("K-1", 3)]),
                (3, "Tests", 9, &[]),
                (2, "Safety", 12, &[]),
                (3, "Tests", 14, &[]),
            ],
        )
    }

    fn read(o: Outline) -> Places {
        Places {
            file: o.file.clone(),
            outline: Some(o),
            ..Places::default()
        }
    }

    fn words(m: &Moving) -> Vec<String> {
        m.places().places.into_iter().map(|p| p.text).collect()
    }

    /// <tyr-item id="0712e68a-76f7-4ec4-8b24-7081b3651230" type="unittest">
    /// A chapter's Move… opens on its own place, offers the places the core gives and sends
    /// `edit_doc`'s arguments, equal headings by their line; another file starts on no place
    /// unless it has one, a new one asks for a path its items may be in; the command shown
    /// is the one that does it.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapter_is_asked_where_to() {
        let may = |f: &str| f.ends_with(".md");
        let mut m = Moving::open("p", kettle(), 3, false);
        assert!(m.here() && !m.touched);
        assert_eq!(m.at, Some(ChapterAt::Before { line: 12 }));
        assert_eq!(words(&m), ["before Safety", "after Safety"]);
        m.at = Some(ChapterAt::After { line: 12 });
        assert!(!m.here());
        let a = m.args(&may).unwrap();
        assert_eq!(command(&a), "tyr doc a.md --move Heating --after Safety");
        // One of two headings that read the same.
        let mut t = Moving::open("p", kettle(), 14, false);
        assert_eq!(t.name(), "Tests (in Safety)");
        t.at = Some(ChapterAt::After { line: 9 });
        assert_eq!(
            command(&t.args(&may).unwrap()),
            "tyr doc a.md --move Tests:14 --after Tests:9"
        );
        // Another file: one place is chosen, of several none.
        let other = outline("b.md", &[(1, "Other", 1, &[]), (2, "Power", 3, &[])]);
        m.go_into(read(other));
        assert_eq!((m.start(), m.args(&may)), (None, None));
        m.go_into(read(outline("c.md", &[(1, "Empty", 1, &[])])));
        assert_eq!(m.start(), Some(ChapterAt::Under { line: 1 }));
        // A new one, once its path is whole.
        m.go_into(Places::default());
        m.making = Some("reqs/new".into());
        assert!(words(&m).is_empty() && m.args(&may).is_none());
        m.making = Some(" reqs/new.md ".into());
        assert_eq!(
            command(&m.args(&may).unwrap()),
            "tyr doc a.md --move Heating --to reqs/new.md"
        );
    }

    /// <tyr-item id="ae5623f1-8a00-4504-b42a-52a3bdfeb243" type="unittest">
    /// The open Move… of a chapter follows the file: the chapter and the place chosen are
    /// found by their headings, also from its draft, which keeps no items; a place that is
    /// gone is asked for again, a chapter that is gone is not moved, and a file that is
    /// missing for now changes nothing.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapters_move_follows_the_file() {
        let may = |_: &str| true;
        let mut m = Moving::open("p", kettle(), 3, false);
        (m.at, m.touched) = (Some(ChapterAt::After { line: 12 }), true);
        let later = |skip: &str| {
            let mut o = kettle();
            o.chapters
                .retain(|c| c.heading.as_ref().is_some_and(|h| h.text != skip));
            for h in o.chapters.iter_mut().filter_map(|c| c.heading.as_mut()) {
                h.line += 10;
            }
            o
        };
        let kept: Moving =
            serde_json::from_str(&serde_json::to_string(&m.to_keep()).unwrap()).unwrap();
        assert!(kept.from.chapters.iter().all(|c| c.parts.is_empty()));
        for m in [&m, &kept] {
            let now = m.follow(Some(later("")), None);
            assert_eq!(
                (now.line, now.at),
                (13, Some(ChapterAt::After { line: 22 }))
            );
            assert!(now.args(&may).is_some());
        }
        let now = m.follow(Some(later("Safety")), None);
        assert_eq!((now.at, now.gone), (None, false));
        let now = m.follow(Some(later("Heating")), None);
        assert!(now.gone && now.args(&may).is_none() && now.places().places.is_empty());
        // Back again.
        let back = now.follow(Some(later("")), None);
        assert_eq!((back.gone, back.line), (false, 13));
        assert_eq!(m.follow(None, None), m);
        // Untouched it stays on the chapter's own place.
        let own = Moving::open("p", kettle(), 3, false).follow(Some(later("")), None);
        assert!(own.here());
        // To another file, that one's headings.
        let other = outline("b.md", &[(1, "Other", 1, &[]), (2, "Power", 3, &[])]);
        m.go_into(read(other));
        m.at = Some(ChapterAt::After { line: 3 });
        let moved = outline("b.md", &[(1, "Other", 1, &[]), (2, "Power", 8, &[])]);
        let now = m.follow(Some(kettle()), Some(read(moved)));
        assert_eq!(now.at, Some(ChapterAt::After { line: 8 }));
    }

    /// <tyr-item id="2f5562bb-2e17-49a0-860a-6efe5ecab94e" type="unittest">
    /// Every heading but the document's title has a ⋯ named after its chapter, equal
    /// headings told apart, the words escaped; only chapters that can be moved are listed,
    /// stepped in by their level.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_have_a_menu() {
        let parts = [json!({"line": 1, "text": "# T\n\n## A <b>\n\n### X\n\n## C\n\n### X\n"})];
        let heads = new_item::drawn_heads(&parts);
        let buttons: Vec<Option<String>> = heads.iter().map(button).collect();
        assert!(buttons[0].is_none());
        let all: Vec<&String> = buttons.iter().flatten().collect();
        assert_eq!(all.len(), 4);
        assert!(all[0].contains("aria-label=\"More for the chapter A &lt;b&gt;\""));
        assert!(all[0].contains("data-chapter-menu=\"3\"") && all[0].contains("aria-haspopup"));
        assert!(all[3].contains("More for the chapter X (in C)"));
        let list = chapters_of(&kettle());
        let lines: Vec<usize> = list.iter().map(|(l, _)| *l).collect();
        assert_eq!(lines, [3, 9, 12, 14]);
        assert_eq!(list[1].1, "\u{a0}\u{a0}\u{a0}Tests (in Heating)");
    }

    /// <tyr-item id="9ae4b2cf-3d1f-46c5-85e3-d74b68a6f6d3" type="unittest">
    /// After a chapter's move the bar says where it went and where it was, that a file was
    /// removed, and keeps the links to change.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapters_move_is_told() {
        let v = json!({
            "file": "a.md", "files": ["a.md", "b.md"], "line": 9, "files_removed": ["a.md"],
            "place": {"text": "after Power"},
            "moved": {"heading": "Heating", "was": {"text": "under Kettle"}, "was_line": 3},
            "links": [{"file": "c.md", "line": 4, "link": "a.md#heating"}],
        });
        let m = moved_of("p", &v).unwrap();
        assert_eq!(
            m.words,
            "Moved Heating after Power, b.md:9. It was under Kettle, a.md:3. a.md held nothing else and is removed."
        );
        assert_eq!((m.file.as_str(), m.links.len()), ("b.md", 1));
        assert_eq!(
            crate::edit::told(&v, "Moved", None).0,
            "Moved Heating after Power, b.md:9"
        );
    }
}
