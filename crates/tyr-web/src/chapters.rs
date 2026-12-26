//! A document's chapters (ADR 0053): the ⋯ beside a heading with its menu, and **Move…**, the
//! form that asks for the file and the place, says what the move does and shows it before it
//! is made with `edit_doc`. The chapters, their places and the words of both come from the
//! core ([`Outline`], `ops/chapter`); File and its new path are the ones of an item's Move…
//! (`moving.rs`). What is chosen is kept as a draft, as in the form of a new item.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use tyr_core::api::chapter::LostLink;
use tyr_core::api::place::{ChapterArgs, ChapterAt, ChapterOf, ChapterPlaces, Outline};

use crate::drafts::{self, Of};
use crate::icons::Icon;
use crate::itemize::{Places, new_item, shell_word};
use crate::md::{code_spans, escape};
use crate::moving::{NEW_FILE, may_hold, select, stepped};
use crate::state::{Persp, store};

/// Where the form stands in the document drawn: below a block of a part.
type Stand = (usize, usize);

/// A place in a draft: its word and line (`after 12`), read with less code than its type.
mod at_words {
    use super::ChapterAt;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(at: &Option<ChapterAt>, s: S) -> Result<S::Ok, S::Error> {
        let words = match at {
            None => String::new(),
            Some(ChapterAt::End) => "end 0".into(),
            Some(ChapterAt::Before { line }) => format!("before {line}"),
            Some(ChapterAt::After { line }) => format!("after {line}"),
            Some(ChapterAt::Under { line }) => format!("under {line}"),
        };
        words.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ChapterAt>, D::Error> {
        let words = String::deserialize(d)?;
        let at = words.split_once(' ').and_then(|(w, line)| {
            let line = line.parse().ok()?;
            Some(match w {
                "before" => ChapterAt::Before { line },
                "after" => ChapterAt::After { line },
                "under" => ChapterAt::Under { line },
                _ => ChapterAt::End,
            })
        });
        Ok(at)
    }
}

/// A chapter being moved: where from and to, as last read, and what is chosen.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Moving {
    project: String,
    /// The document it is in, and the line of its heading there.
    from: Outline,
    line: usize,
    /// The document it goes to, as it is now.
    to: Places,
    #[serde(with = "at_words")]
    at: Option<ChapterAt>,
    /// What is typed as the path of a new file, while that is chosen.
    making: Option<String>,
    /// Something was chosen.
    touched: bool,
    /// The form asks for the chapter too: opened from Go to.
    pick: bool,
    /// Its heading is no longer in the document.
    gone: bool,
    /// The chapter as last looked at (`expected`): another one is said to have changed.
    seen: Option<String>,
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
        // A file that is not there for now, as while a branch is switched, says nothing.
        let from = from.filter(|o| !o.chapters.is_empty() || self.from.chapters.is_empty());
        let to = to.filter(|t| t.outline.is_some() || self.to.outline.is_none());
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
            // As it was is what finds it, and its place, again, should it come back.
            let Some(line) = line else { return m };
            (m.line, m.from) = (line, now);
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

    /// Another chapter of the same document, the one on `line`: the file and the place stay
    /// where they work for it too.
    fn of_chapter(&self, line: usize, may: &dyn Fn(&Moving, &str) -> bool) -> Moving {
        let mut m = Moving::open(&self.project, self.from.clone(), line, self.pick);
        let other = self.to.file != self.from.file;
        if let Some(path) = &self.making {
            m.go_into(Places::default());
            m.making = Some(path.clone());
        } else if other && !self.reading && may(&m, &self.to.file) {
            m.go_into(self.to.clone());
            m.at = m.start();
        }
        let there = |p: &ChapterAt| m.places().places.iter().any(|x| x.at == *p);
        let kept = self.at.filter(|p| !self.here() && there(p));
        m.touched =
            self.touched && (m.making.is_some() || m.to.file != m.from.file || kept.is_some());
        m.at = kept.or(m.at);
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

/// What a move would do, in the core's words, as `ops/chapter` answers.
#[derive(Clone, Default, PartialEq)]
struct Look {
    expected: Option<String>,
    says: Vec<String>,
    links: Vec<String>,
    unchanged: bool,
}

/// What was looked at, and what it would do; or why it is refused.
#[derive(Clone, PartialEq)]
struct Looked {
    args: ChapterArgs,
    rev: u64,
    result: Result<Look, String>,
}

/// A move just made, said until it is closed.
#[derive(Clone, PartialEq)]
struct Moved {
    project: String,
    file: String,
    words: String,
    links: Vec<LostLink>,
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
    /// The move is being made: its draft goes with it.
    busy: ArcRwSignal<bool>,
}

/// The heading that is to have the keyboard once it is drawn: its file, line and text.
type Land = Option<(String, usize, String)>;

thread_local! {
    static STATE: std::cell::OnceCell<State> = const { std::cell::OnceCell::new() };
    /// Counts what is asked for: an answer that comes after the next one is not for it.
    static TURN: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The control that gets the keyboard when the form is drawn.
    static ASKED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// The user chose something: it is kept. What only follows the files brings back no draft
    /// that is gone, moved or dropped in another window.
    static GIVEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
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
            busy: ArcRwSignal::new(false),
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

/// The files of `all` the items of the chapter `m` moves may be in: Markdown documents.
fn fitting<'a>(m: &Moving, all: impl Iterator<Item = &'a str>) -> Vec<String> {
    let types: Vec<String> = m.chapter().map_or_else(Vec::new, |c| {
        let ids: Vec<String> = c.items.into_iter().map(|(id, _)| id).collect();
        crate::moving::types_of(&ids)
    });
    let may = |f: &&str| crate::itemize::is_markdown(f) && may_hold(f, &types);
    all.filter(may).map(str::to_string).collect()
}

/// Whether they may be in `file`.
fn fits(m: &Moving, file: &str) -> bool {
    !fitting(m, std::iter::once(file)).is_empty()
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
    if close_menu(false) == Some(line) {
        return;
    }
    let (Some(b), Some(doc), Some(menu)) = (find(&more(line)), find(".doc"), find(MENU)) else {
        return;
    };
    let _ = b.set_attribute("aria-expanded", "true");
    let (b, d) = (b.get_bounding_client_rect(), doc.get_bounding_client_rect());
    let height = web_sys::window().and_then(|w| w.inner_height().ok()?.as_f64());
    let below = height.unwrap_or(f64::MAX) - b.bottom();
    let up = crate::builder::menu_up(below, b.top(), 60.0);
    // Its list is as wide as the builder's: from the button's right edge where the left has
    // no room.
    let end = b.left() + 230.0 > d.right();
    let _ = menu.set_attribute("data-line", &line.to_string());
    let _ = menu.set_attribute(
        "style",
        &format!(
            "left: {:.0}px; top: {:.0}px; width: {:.0}px; height: {:.0}px",
            b.left() - d.left(),
            b.top() - d.top(),
            b.width(),
            b.height()
        ),
    );
    menu.set_inner_html(&format!(
        "<div class=\"qb-menu{}{}\" role=\"menu\" aria-label=\"The chapter\"><button type=\"button\" role=\"menuitem\" class=\"sm ghost\" title=\"Move the chapter with its items (tyr doc FILE --move)\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg>Move…</button></div>",
        if up { " up" } else { "" },
        if end { " end" } else { "" },
        Icon::Move.body()
    ));
    focus(".chapter-menu [role=menuitem]".into());
}

const MENU: &str = ".doc .chapter-menu";

/// The menu closes, if one is open: the line it was of. `back`: its ⋯ has the keyboard again.
fn close_menu(back: bool) -> Option<usize> {
    let menu = find(MENU)?;
    let line = menu.get_attribute("data-line")?.parse().ok()?;
    // Before its entry goes, which would let the focus out once more.
    let _ = menu.remove_attribute("data-line");
    if let Some(b) = find(&more(line)) {
        let _ = b.set_attribute("aria-expanded", "false");
        if back {
            let _ = b.focus();
        }
    }
    menu.set_inner_html("");
    Some(line)
}

/// Where the menu of a heading opens: over the text, beside its ⋯.
pub fn menu() -> AnyView {
    view! {
        <span class="chapter-menu"
            on:click=move |ev| {
                ev.stop_propagation();
                if let Some(line) = close_menu(true) {
                    open(line, false);
                }
            }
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
                // Its own button closes it by the press.
                let own = |t: web_sys::Element| {
                    matches!(t.closest(".chapter-menu, [data-chapter-menu]"), Ok(Some(_)))
                };
                if !to.is_some_and(own) {
                    close_menu(false);
                }
            }></span>
    }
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
    let at = |m: &Moving| (m.project.clone(), m.from.file.clone());
    let Some((project, file)) = st().moving.with_untracked(|m| m.as_ref().map(at)) else {
        return;
    };
    to_document(&project, &file);
    show(30);
}

/// Document shows `file` of `project`; its item stays the one shown where it is in that file.
fn to_document(project: &str, file: &str) {
    let s = store();
    let mut r = s.route.get_untracked();
    if r.project == project && r.persp == Persp::Document && r.file.as_deref() == Some(file) {
        return;
    }
    let stays = r.item.as_ref().is_some_and(|i| {
        r.project == project
            && (s.index).with_untracked(|x| x.find(i).is_some_and(|row| row.file == file))
    });
    if !stays {
        r.item = None;
    }
    r.project = project.to_string();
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
    LAND.set(None);
    crate::itemize::unchoose();
    s.moved.set(None);
    s.said.set(String::new());
    s.looked.set(None);
    s.draft.set(name);
    s.moving.set(Some(m));
}

/// Whether the document drawn is the one of the chapter being moved.
fn at_home(m: &Moving) -> bool {
    crate::itemize::document_drawn() == (m.project.clone(), m.from.file.clone())
}

/// The form stands below its heading in the document drawn. Its words may have changed there
/// (an equal heading is new, the one around it has another name): the document is read again,
/// once, and the form goes only where that says the chapter is gone. The draft stays: it may
/// come back.
fn draw() {
    if stand() {
        return;
    }
    let Some(was) = st().moving.get_untracked().filter(at_home) else {
        return;
    };
    let mine = turn();
    leptos::task::spawn_local(async move {
        let from = new_item::places(&was.from.file).await;
        let to = new_item::places(&was.to.file).await.ok();
        let moving = st().moving;
        let Some(m) = moving.get_untracked().filter(at_home) else {
            return;
        };
        if TURN.get() != mine {
            return;
        }
        let Ok(Places { outline, .. }) = from else {
            return leave(false);
        };
        let now = m.follow(outline, to);
        if now.gone {
            leave(false);
            let what = format!("The chapter {} is no longer there", m.name());
            return store().toast_warn(what);
        }
        moving.set(Some(now));
        // Not drawn yet: with the next drawing, or where the form stands already.
        stand();
    });
}

/// Below the heading, as the document is drawn; whether it is there.
fn stand() -> bool {
    let s = st();
    let Some(m) = s.moving.get_untracked().filter(at_home) else {
        return false;
    };
    let heads = crate::itemize::heads_drawn();
    let (name, text) = (m.name(), m.chapter().map(|c| c.heading.text));
    let own = |h: &&new_item::DrawnHead| h.line == m.line && Some(&h.text) == text.as_ref();
    let at = heads.iter().find(own);
    let at = at.or_else(|| heads.iter().find(|h| h.label == name));
    let Some(h) = at else { return false };
    if s.stand.get_untracked() != Some((h.part, h.block)) {
        s.stand.set(Some((h.part, h.block)));
    }
    true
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
        .with_untracked(|r| r.project != project || r.file.as_deref() != Some(&file));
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
    let shown = state.stand.with_untracked(Option::is_some);
    if shown && state.draft.with_untracked(|d| *d == name) {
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
            // The line that led here stays: it may come back, and can be dropped there.
            let what = format!("{} in {}", m.name(), m.from.file);
            return s.toast(format!("The chapter {what} is not there now"), true);
        }
        drafts::open(&project, &Of::Chapter(name.clone()));
        put(now, name);
        draw();
        reveal();
    });
}

// ---------------------------------------------------------------------------------------------
// The form

/// The links a move takes from its headings, in words, `done` or before it; many of them
/// folded. After it each is a way to where it stands (`data-link`).
fn link_list(links: &[String], done: bool) -> String {
    if links.is_empty() {
        return String::new();
    }
    let n = crate::shell::counted(links.len(), "link", "links");
    let title = match (done, links.len()) {
        (false, 1) => format!("{n} would no longer lead to its heading; it is not changed:"),
        (false, _) => format!("{n} would no longer lead to their headings; they are not changed:"),
        (true, _) => format!("{n} to change:"),
    };
    let open = if links.len() <= 5 { " open" } else { "" };
    let mut h = format!("<details class=\"lost-links\"{open}><summary>{title}</summary><ul>");
    for (k, words) in links.iter().enumerate() {
        let words = escape(words);
        h.push_str(&match done {
            true => format!(
                "<li><button type=\"button\" class=\"link\" data-link=\"{k}\" title=\"Show it in its document\">{words}</button></li>"
            ),
            false => format!("<li>{words}</li>"),
        });
    }
    h + "</ul></details>"
}

/// What the form keeps, and what it reads again while it is shown.
fn follow_project() {
    let s = store();
    let state = st();
    // Kept with each choice, while the form is shown.
    let had = StoredValue::new(false);
    {
        let state = state.clone();
        crate::effects::effect(move || {
            let Some(m) = state.moving.get().filter(|m| m.touched && !m.reading) else {
                return;
            };
            let of = Of::Chapter(state.draft.get_untracked());
            if !GIVEN.replace(false) && drafts::load(&m.project, &of).is_none() {
                return;
            }
            if let Ok(text) = serde_json::to_string(&m.to_keep()) {
                drafts::keep(&m.project, &of, "", &text);
                had.set_value(true);
            }
        });
    }
    {
        let state = state.clone();
        crate::effects::effect(move || {
            drafts::follow();
            let state = state.clone();
            // Once this window's own Move or Cancel has let the form go.
            request_animation_frame(move || {
                let of = Of::Chapter(state.draft.get_untracked());
                let left = state.moving.with_untracked(|m| {
                    (m.as_ref())
                        .is_some_and(|m| m.touched && drafts::load(&m.project, &of).is_none())
                });
                if left && !state.busy.get_untracked() && had.try_get_value() == Some(true) {
                    had.set_value(false);
                    (state.said).set(
                        "This chapter was moved, or the choice dropped, in another window".into(),
                    );
                }
            });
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
fn look_ahead() {
    let s = store();
    let asked = StoredValue::new(None::<(ChapterArgs, u64, bool)>);
    crate::effects::effect(move || {
        let (rev, live) = (s.rev.get(), s.live.get());
        let state = st();
        let a = (state.moving).with(|m| m.as_ref().filter(|m| !m.here()).and_then(args_of));
        let Some(a) = a else {
            asked.set_value(None);
            return state.looked.set(None);
        };
        let now = Some((a.clone(), rev, live));
        if asked.with_value(|was| *was == now) {
            return;
        }
        asked.set_value(now.clone());
        let project = s.project();
        leptos::task::spawn_local(async move {
            let sent = serde_json::to_value(&a).unwrap_or_default();
            let r = crate::api::read(&project, "chapter", sent).await;
            // Something else chosen meanwhile, or changed.
            if asked.try_get_value() != Some(now) {
                return;
            }
            let result = r.map(|v| look_of(&v)).map_err(|e| e.message);
            if let Ok(l) = &result {
                let was =
                    (state.moving).with_untracked(|m| m.as_ref().and_then(|m| m.seen.clone()));
                if was.is_some() && was != l.expected {
                    state.said.set(
                        "The chapter changed meanwhile: below is what moving it does now".into(),
                    );
                }
                if was != l.expected {
                    state.moving.update(|m| {
                        if let Some(m) = m {
                            m.seen = l.expected.clone();
                        }
                    });
                }
            }
            state.looked.set(Some(Looked {
                args: a,
                rev,
                result,
            }));
        });
    });
}

/// The answer `v` of `ops/chapter`.
fn look_of(v: &Value) -> Look {
    let says = |v: &Value| v.as_str().unwrap_or_default().to_string();
    let all = |v: &Value, f: &dyn Fn(&Value) -> String| {
        v.as_array().into_iter().flatten().map(f).collect()
    };
    Look {
        expected: v["expected"].as_str().map(str::to_string),
        says: all(&v["says"], &says),
        links: all(&v["links"], &|l| says(&l["says"])),
        unchanged: v["unchanged"] == true,
    }
}

/// What the form shows, a part each, from what is chosen and known.
#[derive(Default)]
struct Shown {
    /// The parts of [`FORM`] by name: what a part says that is only drawn again when it
    /// changes, and its HTML. Not the choice of a list: drawn again as one is chosen, it would
    /// lose the keyboard.
    parts: Vec<(&'static str, String, String)>,
    /// The row chosen in each list.
    chosen: Vec<(&'static str, Option<usize>)>,
    /// Move can be pressed: what is shown is what is chosen, in the project as it is.
    ready: bool,
}

/// The form of **Move…**: HTML with a slot for each part, so that the browser app needs no
/// code of its own for each.
const FORM: &str = "<h4 data-part=\"head\"></h4><div class=\"asked\" data-part=\"chapter\"></div><div class=\"asked\" data-part=\"file\"></div><div class=\"asked\" data-part=\"path\"></div><div class=\"asked\" data-part=\"place\"></div><p class=\"muted\" data-part=\"left\"></p><div class=\"does\" role=\"status\" data-part=\"does\"></div><pre class=\"cmd\" data-part=\"cmd\"></pre><p class=\"error-text\" role=\"alert\" data-part=\"said\"></p><div class=\"form-actions\"><button type=\"button\" class=\"primary\" aria-keyshortcuts=\"Control+Enter\" title=\"Move it (Ctrl+Enter)\" data-part=\"go\"></button><button type=\"button\" data-cancel>Cancel</button><span class=\"muted\" role=\"status\" data-part=\"status\"></span></div>";

/// What the form shows of `m`: `files` those it may go to, `there` whether the new path named
/// is a file that is there, `args` those of what is chosen.
fn shown(
    m: &Moving,
    files: &[String],
    there: bool,
    args: Option<&ChapterArgs>,
    looked: Option<&Looked>,
    said: &str,
    rev: u64,
) -> Shown {
    let mut out = Shown::default();
    let mut list = |attr: &'static str, label: &str, words: Vec<String>, now: Option<usize>| {
        let html = match words.is_empty() {
            true => String::new(),
            false => select(&format!("data-{attr}"), label, &words, now),
        };
        out.parts.push((attr, words.join("\n"), html));
        out.chosen.push((attr, now));
    };
    let heads = if m.pick {
        chapters_of(&m.from)
    } else {
        Vec::new()
    };
    let now = heads.iter().position(|(l, _)| *l == m.line);
    list(
        "chapter",
        "Chapter",
        heads.into_iter().map(|(_, w)| w).collect(),
        now,
    );
    let now = match m.making {
        Some(_) => Some(files.len()),
        None => files.iter().position(|f| *f == m.to.file),
    };
    let mut words = files.to_vec();
    words.push(NEW_FILE.into());
    list("file", "File", words, now);
    let offered = m.places();
    let top = offered.places.iter().map(|p| p.level).min().unwrap_or(1);
    let words = (offered.places.iter())
        .map(|p| {
            let here = if p.here { " (here now)" } else { "" };
            stepped(p.level, top, &format!("{}{here}", p.text))
        })
        .collect();
    let now = offered.places.iter().position(|p| Some(p.at) == m.at);
    list("place", "Place", words, now);
    let looked = looked.filter(|_| args.is_some() && !m.here());
    let look = looked.and_then(|l| l.result.as_ref().ok());
    out.ready = looked.is_some_and(|l| Some(&l.args) == args && l.rev == rev)
        && look.is_some_and(|l| !l.unchanged);
    let status = match &m.making {
        _ if m.reading => "Reading the file…",
        _ if m.gone => "It is no longer in its document",
        _ if m.here() => "It is there already",
        Some(_) if args.is_none() => "Name a Markdown file the model lets its items be in",
        Some(_) if there => "This file is there: it goes to its end",
        Some(_) => "",
        None if offered.places.is_empty() => "No place in this file works for it",
        None if m.at.is_none() => "Choose the place first",
        None => "",
    };
    let does = match looked.map(|l| &l.result) {
        None => String::new(),
        Some(Err(e)) => format!("<p class=\"error-text\">{}</p>", code_spans(e)),
        Some(Ok(l)) => {
            let says: String = (l.says.iter())
                .map(|t| format!("<li>{}</li>", escape(t)))
                .collect();
            let says = match says.is_empty() {
                true => says,
                false => format!("<ul>{says}</ul>"),
            };
            says + &link_list(&l.links, false)
        }
    };
    let cmd = args.filter(|_| !m.here()).map(command).unwrap_or_default();
    let mut text = |part, html: String| out.parts.push((part, html.clone(), html));
    text("head", format!("Move the chapter {}", escape(&m.name())));
    text(
        "left",
        escape(&offered.left_out_words().unwrap_or_default()),
    );
    text("does", does);
    text("cmd", escape(&cmd));
    text("said", code_spans(said));
    text("status", status.into());
    // Its value is the user's: set once.
    let path = m.making.as_ref().map(|p| crate::moving::path_html(p));
    out.parts
        .push(("path", path.is_some().to_string(), path.unwrap_or_default()));
    out
}

/// Something is chosen in the form.
fn give(f: impl FnOnce(&mut Moving)) {
    let state = st();
    state.said.set(String::new());
    GIVEN.set(true);
    let Some(mut m) = state.moving.get_untracked() else {
        return;
    };
    m.touched = true;
    f(&mut m);
    state.moving.set(Some(m));
}

/// The file `value` is chosen: its places are read.
fn choose_file(value: String) {
    let mine = turn();
    // Back to the file before, whose places are known, else to its own.
    let before = st().moving.get_untracked().map(|m| match m.reading {
        true => Moving::open(&m.project, m.from, m.line, m.pick),
        false => m,
    });
    give(|m| {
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
        let state = st();
        match read {
            Ok(to) => state.moving.update(|m| {
                if let Some(m) = m {
                    m.go_into(to);
                    m.at = m.start();
                }
            }),
            Err(e) => {
                state.moving.set(before);
                state.said.set(e.message);
            }
        }
    });
}

/// Make the move shown.
fn go(ready: bool) {
    let (s, state) = (store(), st());
    if !ready || state.busy.get_untracked() {
        return;
    }
    let Some(Looked {
        mut args,
        result: Ok(look),
        ..
    }) = state.looked.get_untracked()
    else {
        return;
    };
    args.expected = look.expected;
    state.busy.set(true);
    state.said.set(String::new());
    let project = s.project();
    let of = Of::Chapter(state.draft.get_untracked());
    let mine = turn();
    crate::edit::write_in_form("edit_doc", json!(args), "Moved", move |r| {
        state.busy.set(false);
        let ours = TURN.get() == mine;
        // Left meanwhile, for another page or project: nobody is taken back.
        let here = ours && untrack(is_open);
        match r {
            Ok(v) => {
                drafts::discard(&project, &of);
                if ours {
                    leave(true);
                }
                if here {
                    land(&project, &v);
                }
                state.moved.set(moved_of(&project, &v));
            }
            Err(e) => {
                if ours {
                    state.said.set(e.message.clone());
                }
                if !here {
                    s.toast(e.message, true);
                }
            }
        }
    });
}

/// The form of **Move…**, below the chapter's heading.
pub fn form() -> AnyView {
    let s = store();
    follow_project();
    look_ahead();
    let all = crate::moving::all_files();
    let node: NodeRef<leptos::html::Div> = NodeRef::new();
    // The files offered, and what is drawn of each part.
    let files = StoredValue::new(Vec::<String>::new());
    let drawn = StoredValue::new(Vec::<(&'static str, String)>::new());
    let ready = StoredValue::new(false);
    crate::effects::effect(move || {
        let state = st();
        let (Some(node), Some(m)) = (node.get(), state.moving.get()) else {
            return;
        };
        let root: &web_sys::Element = &node;
        let part = |name: &str, sel: &str| {
            let sel = format!("[data-part={name}]{sel}");
            root.query_selector(&sel).ok().flatten()
        };
        let mut list = all.with(|a| fitting(&m, a.iter().map(String::as_str)));
        if !list.contains(&m.from.file) {
            list.push(m.from.file.clone());
            crate::sort::plain(&mut list);
        }
        let new = m.making.as_deref().map(str::trim);
        let there = new.is_some_and(|p| all.with(|a| a.iter().any(|f| f == p)));
        let args = args_of(&m);
        let looked = state.looked.get();
        let said = state.said.get();
        let now = shown(
            &m,
            &list,
            there,
            args.as_ref(),
            looked.as_ref(),
            &said,
            s.rev.get(),
        );
        files.set_value(list);
        let _ = root.set_attribute("aria-label", &format!("Move the chapter {}", m.name()));
        for (name, key, html) in now.parts {
            let had = |d: &Vec<(&str, String)>| d.iter().any(|(n, k)| *n == name && *k == key);
            if drawn.with_value(had) {
                continue;
            }
            if let Some(e) = part(name, "") {
                e.set_inner_html(&html);
            }
            drawn.update_value(|d| {
                d.retain(|(n, _)| *n != name);
                d.push((name, key));
            });
        }
        for (name, at) in now.chosen {
            let e = part(name, " select");
            let e = e.and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok());
            if let (Some(e), Some(at)) = (e, at)
                && e.value() != at.to_string()
            {
                e.set_value(&at.to_string());
            }
        }
        let busy = state.busy.get();
        let can = now.ready && !busy;
        ready.set_value(can);
        if let Some(e) = part("go", "") {
            // Not `disabled`: a look at a change would take the keyboard from it.
            let _ = e.set_attribute("aria-disabled", if can { "false" } else { "true" });
            let _ = e.set_attribute("aria-busy", if busy { "true" } else { "false" });
            e.set_inner_html(&match busy {
                true => crate::icons::spinner_html() + "Move",
                false => "Move".into(),
            });
        }
    });
    let chosen = move |e: web_sys::HtmlSelectElement| {
        let Ok(k) = e.value().parse::<usize>() else {
            return;
        };
        let Some(m) = st().moving.get_untracked() else {
            return;
        };
        if e.has_attribute("data-file") {
            match files.with_value(|f| f.get(k).cloned()) {
                Some(f) => choose_file(f),
                None => {
                    turn();
                    give(|m| {
                        m.go_into(Places::default());
                        m.making = Some(String::new());
                    });
                    focus(".move-chapter [data-new-file]".into());
                }
            }
        } else if e.has_attribute("data-chapter") {
            let Some((l, _)) = chapters_of(&m.from).into_iter().nth(k) else {
                return;
            };
            // Below the heading chosen now, where it is open again.
            ASKED.set(Some(".move-chapter [data-chapter]"));
            turn();
            give(|m| *m = m.of_chapter(l, &fits));
            stand();
            show(30);
        } else {
            let at = m.places().places.get(k).map(|p| p.at);
            give(|m| m.at = at);
        }
    };
    view! {
        <div class="edit-form move-chapter" role="group" node_ref=node inner_html=FORM
            on:change=move |ev| {
                if let Some(e) = ev.target().and_then(|t| t.dyn_into().ok()) {
                    chosen(e);
                }
            }
            on:input=move |ev| {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok());
                if let Some(e) = e {
                    turn();
                    give(|m| m.making = Some(e.value()));
                }
            }
            on:click=move |ev| {
                if crate::itemize::target_with(&ev, "data-cancel").is_some() {
                    close();
                } else if crate::itemize::target_with(&ev, "data-part").is_some_and(|p| p == "go") {
                    go(ready.get_value());
                }
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" {
                    ev.prevent_default();
                    ev.stop_propagation();
                    close();
                }
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) {
                    ev.prevent_default();
                    go(ready.get_value());
                }
            }></div>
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
        links: (v["links"].as_array().into_iter().flatten())
            .map(|l| LostLink {
                file: s(&l["file"]),
                line: l["line"].as_u64().unwrap_or(1) as usize,
                link: s(&l["link"]),
                now: l["now"].as_str().map(str::to_string),
                now_line: l["now_line"].as_u64().map(|n| n as usize),
            })
            .collect(),
    })
}

/// The chapter moved is shown where it is now, with the keyboard on its ⋯.
fn land(project: &str, v: &Value) {
    let file = (v["files"].as_array().and_then(|f| f.last())).and_then(Value::as_str);
    let (Some(file), Some(line)) = (file, v["line"].as_u64()) else {
        return;
    };
    let text = v["moved"]["heading"].as_str().unwrap_or_default();
    let land = Some((file.to_string(), line as usize, text.to_string()));
    LAND.set(land.clone());
    to_document(project, file);
    request_animation_frame(settle);
    // Never drawn there (changed again meanwhile): the keyboard is left alone.
    let over = move || {
        if LAND.with(|l| *l.borrow() == land) {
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
    let moved = RwSignal::from(st().moved);
    let words = move || {
        let project = store().route.with(|r| r.project.clone());
        moved.with(|m| match m {
            Some(m) if m.project == project => {
                let links: Vec<String> = m.links.iter().map(|l| l.line(true)).collect();
                format!(
                    "<span>{}</span><button type=\"button\" class=\"sm ghost\" data-close>Close</button>{}",
                    escape(&m.words),
                    link_list(&links, true)
                )
            }
            _ => String::new(),
        })
    };
    view! {
        <div class="choose-bar moved-bar" role="status" inner_html=words
            on:click=move |ev| {
                if crate::itemize::target_with(&ev, "data-close").is_some() {
                    return moved.set(None);
                }
                let k = crate::itemize::target_with(&ev, "data-link").and_then(|k| k.parse().ok());
                let at = |k: usize| moved.with_untracked(|m| m.as_ref()?.links.get(k).cloned());
                if let Some(l) = k.and_then(at) {
                    crate::views::open_at(l.file, l.line);
                }
            }></div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::place::{Chapter, Heading, Part, told_apart};

    /// A heading's level, text and line, and the items under it with their titles' levels.
    type Head<'a> = (usize, &'a str, usize, &'a [(&'a str, usize)]);

    /// A document `file` of headings (level, text, line) with the items under each, by name
    /// and the level of their title.
    fn outline(file: &str, heads: &[Head]) -> Outline {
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
        assert_eq!(
            command(&a),
            "tyr doc a.md --move Heating --after '## Safety'"
        );
        // One of two headings that read the same.
        let mut t = Moving::open("p", kettle(), 14, false);
        assert_eq!(t.name(), "Tests (in Safety)");
        t.at = Some(ChapterAt::After { line: 9 });
        assert_eq!(
            command(&t.args(&may).unwrap()),
            "tyr doc a.md --move Tests:14 --after '### Tests:9'"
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
        for at in [
            None,
            Some(ChapterAt::End),
            Some(ChapterAt::Under { line: 9 }),
        ] {
            let was = Moving { at, ..m.clone() };
            let text = serde_json::to_string(&was).unwrap();
            assert_eq!(serde_json::from_str::<Moving>(&text).unwrap(), was);
        }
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
        // An equal heading is new: it is the one under the same heading still.
        let mut more = kettle();
        more.chapters
            .extend(outline("a.md", &[(3, "Heating", 30, &[])]).chapters);
        let one = m.follow(Some(more), None);
        assert_eq!((one.gone, one.line, one.at), (false, 3, m.at));
        // Back again.
        let back = now.follow(Some(later("")), None);
        assert_eq!((back.gone, back.line), (false, 13));
        assert_eq!(back.at, Some(ChapterAt::After { line: 22 }));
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
        // That file is missing for now: the server has no outline of it.
        let missing = Places {
            file: "b.md".into(),
            fresh: true,
            ..Places::default()
        };
        assert_eq!(m.follow(Some(kettle()), Some(missing)), m);
    }

    /// <tyr-item id="f87d3e68-bd1b-4d76-9778-1c2129f0571e" type="unittest">
    /// Another chapter chosen in the form keeps the file and the place where they work for it
    /// too, and starts on its own place otherwise.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_chapter_keeps_what_was_chosen() {
        let may = |_: &Moving, f: &str| f != "b.md";
        let mut m = Moving::open("p", kettle(), 9, true);
        (m.at, m.touched) = (Some(ChapterAt::After { line: 12 }), true);
        let now = m.of_chapter(3, &may);
        assert_eq!((now.line, now.at, now.touched), (3, m.at, true));
        // Not beside itself: where it is.
        let now = m.of_chapter(12, &may);
        assert!(now.here() && !now.touched);
        for (file, stays) in [("b.md", false), ("c.md", true)] {
            m.go_into(read(outline(
                file,
                &[(1, "Other", 1, &[]), (2, "P", 3, &[])],
            )));
            m.at = Some(ChapterAt::After { line: 3 });
            let now = m.of_chapter(3, &may);
            assert_eq!((now.to.file == file, now.touched), (stays, stays));
            assert_eq!(now.at == m.at, stays);
        }
        m.go_into(Places::default());
        m.making = Some("new.md".into());
        let now = m.of_chapter(3, &may);
        assert_eq!((now.making.as_deref(), now.touched), (Some("new.md"), true));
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

    /// <tyr-item id="f6a0e823-ea2c-4b50-ab09-35d99ee9981f" type="unittest">
    /// The form shows its lists with what is chosen, why places are left out, what the move
    /// does in the core's words, the links as a list, and the command; Move can be pressed
    /// only while what was looked at is what is chosen, in the project as it is.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_form_shows_what_the_move_does() {
        let files = ["a.md".to_string(), "b.md".to_string()];
        let part = |s: &Shown, name: &str| {
            let p = s.parts.iter().find(|(n, ..)| *n == name).unwrap();
            p.2.clone()
        };
        let mut m = Moving::open("p", kettle(), 3, false);
        let own = m.args(&|_| true);
        let now = shown(&m, &files, false, own.as_ref(), None, "", 7);
        assert!(!now.ready && part(&now, "status") == "It is there already");
        assert_eq!(part(&now, "head"), "Move the chapter Heating");
        assert!(part(&now, "chapter").is_empty() && part(&now, "cmd").is_empty());
        assert!(part(&now, "left").contains("left out: K-1"));
        assert_eq!(
            now.chosen,
            [("chapter", None), ("file", Some(0)), ("place", Some(0))]
        );
        m.at = Some(ChapterAt::After { line: 12 });
        let args = m.args(&|_| true).unwrap();
        let v = json!({
            "expected": "h", "says": ["1 item goes along"],
            "links": [{"says": "c.md:4: the link <x> would lead nowhere"}],
        });
        let mut looked = Looked {
            args: args.clone(),
            rev: 7,
            result: Ok(look_of(&v)),
        };
        let now = shown(&m, &files, false, Some(&args), Some(&looked), "Said `x`", 7);
        assert!(now.ready && now.chosen.contains(&("place", Some(1))));
        assert!(part(&now, "does").contains("<li>1 item goes along</li>"));
        assert!(part(&now, "does").contains("the link &lt;x&gt; would lead nowhere"));
        assert_eq!(
            part(&now, "cmd"),
            "tyr doc a.md --move Heating --after &#39;## Safety&#39;"
        );
        assert_eq!(part(&now, "said"), "Said <code>x</code>");
        // The project changed since, or something else is chosen now.
        assert!(!shown(&m, &files, false, Some(&args), Some(&looked), "", 8).ready);
        looked.args.after = None;
        assert!(!shown(&m, &files, false, Some(&args), Some(&looked), "", 7).ready);
        // Refused, for the reason given.
        looked.args = args.clone();
        looked.result = Err("no such heading".into());
        let now = shown(&m, &files, false, Some(&args), Some(&looked), "", 7);
        assert!(!now.ready && part(&now, "does").contains("no such heading"));
    }
}
