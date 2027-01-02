//! A document's chapters (ADR 0053): the ⋯ beside a heading and in the document's bar with
//! its menu, and the one form of **Move…**, which asks for the file and the place, says what
//! the move does and shows it before it is made with `edit_doc`, of **New chapter…**,
//! **Rename…** and **Write text…**. The chapters, their places and the words of both come from the
//! core ([`Outline`], `ops/chapter`); File and its new path are the ones of an item's Move…
//! (`moving.rs`). What is chosen is kept as a draft, as in the form of a new item.

use crate::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

use tyr_core::api::chapter::LostLink;
use tyr_core::api::place::{ChapterArgs, ChapterAt, ChapterOf, ChapterPlaces, Outline};

use crate::drafts::{self, Of};
use crate::icons::Icon;
use crate::itemize::new_item::OPENS;
use crate::itemize::{Places, Spot, new_item, option, shell_word};
use crate::latest::{Latest, Question};
use crate::md::{code_spans, escape};
use crate::moving::{NEW_FILE, may_hold, select, stepped};
use crate::state::{Persp, store};

mod after;
mod asking;
mod form;
mod menu;

pub use after::written;
pub use after::{bar, settle};
use after::{land, moved_of};
pub use asking::Kind;
use asking::{Asking, command};
pub use form::form;
use form::link_list;
use menu::more;
use menu::{TITLE_STAYS, close_menu};
pub use menu::{button, dots, menu, press};

/// Where the form stands in the document drawn: below a block of a part, or below the part.
type Stand = new_item::Stand;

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
    args: Value,
    rev: u64,
    result: Result<Look, String>,
}

/// What was just made, said until it is closed.
#[derive(Clone, PartialEq)]
struct Moved {
    project: String,
    file: String,
    /// The line of its heading, or of the text written.
    line: usize,
    words: String,
    /// The line and heading of a new chapter, which can be written in.
    new: Option<(usize, String)>,
    links: Vec<LostLink>,
}

/// Reference counted, not owned by a view: the document drawn again takes nothing away.
#[derive(Clone)]
struct State {
    asking: ArcRwSignal<Option<Asking>>,
    stand: ArcRwSignal<Option<Stand>>,
    /// The name of its draft.
    draft: ArcRwSignal<String>,
    /// Why nothing was written, or that the form is in the way of another.
    said: ArcRwSignal<String>,
    looked: ArcRwSignal<Option<Looked>>,
    moved: ArcRwSignal<Option<Moved>>,
    /// It is being made: its draft goes with it.
    busy: ArcRwSignal<bool>,
}

/// The heading that is to have the keyboard once it is drawn: its file, line and text, and what
/// was done; of a text, the line it is on.
type Land = Option<(String, usize, String, Kind)>;

thread_local! {
    static STATE: std::cell::OnceCell<State> = const { std::cell::OnceCell::new() };
    /// The files of the form that is open.
    static PLACES: Latest = Latest::default();
    /// Counts the forms ([`form_is`]): the answer to a write is said also when the form that
    /// asked is gone, but not to the next one.
    static FORM: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The document was drawn without the form's heading: where it is now, its files say.
    static HOMELESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The control that gets the keyboard when the form is drawn.
    static ASKED: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// The user chose something: it is kept. What only follows the files brings back no draft
    /// that is gone, moved or dropped in another window.
    static GIVEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Enter was pressed on a new name before it was looked at.
    static SENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LAND: std::cell::RefCell<Land> = const { std::cell::RefCell::new(None) };
}

fn st() -> State {
    STATE.with(|s| {
        s.get_or_init(|| State {
            asking: ArcRwSignal::new(None),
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

/// The form is another one now, goes to another file, or is closed: what was asked for the
/// one before is no longer waited for.
fn form_is(m: Option<Asking>) {
    OPENS.with(Latest::forget);
    PLACES.with(Latest::forget);
    FORM.set(FORM.get() + 1);
    HOMELESS.set(false);
    st().asking.set(m);
}

/// Read the form's files, the chapter's and the one it goes to: for a file just chosen, a
/// change of the project and a document drawn anew one question, so that the answer to the
/// last one counts for all. While it is written there is nothing to follow.
fn ask_files() {
    let s = st();
    let ours = |m: &Asking| !st().busy.get_untracked() && m.project == store().project();
    let Some(m) = s.asking.get_untracked().filter(ours) else {
        return;
    };
    let files = files_of(&m);
    PLACES.with(Clone::clone).ask(0, files, move |(from, to)| {
        let s = st();
        let Some(m) = s.asking.get_untracked().filter(ours) else {
            return;
        };
        let homeless = HOMELESS.get() && at_home(&m);
        let chosen = to.as_ref().unwrap_or(&from);
        if let (Err(e), Some(before)) = (chosen, m.before.clone()) {
            s.said.set(e.message.clone());
            // It may have changed since.
            return file_is(*before);
        }
        let from = match from {
            Ok(p) => p.outline,
            Err(_) if homeless => return leave(false),
            Err(_) if m.before.is_none() => return,
            Err(_) => None,
        };
        let next = m.read(from, to.and_then(Result::ok));
        if homeless && next.gone {
            leave(false);
            let what = format!("The chapter {} is no longer there", m.name());
            return store().toast_warn(what);
        }
        if next != m {
            s.asking.set(Some(next));
        }
        if homeless {
            HOMELESS.set(false);
            // Not drawn yet: with the next drawing, or where the form stands already.
            stand();
        }
    });
}

/// `m`, which goes to another file or is of another chapter: its files are read.
fn file_is(m: Asking) {
    let homeless = HOMELESS.get();
    form_is(Some(m));
    HOMELESS.set(homeless);
    ask_files();
}

/// The files of the form `m`: the chapter's, and the one it goes to where that is another.
fn files_of(m: &Asking) -> Question<(Read, Option<Read>)> {
    let other = m.to.file != m.from.file && m.making.is_none();
    new_item::places(&m.from.file).and(other.then(|| new_item::places(&m.to.file)))
}

type Read = Result<Places, crate::api::ApiError>;

fn find(sel: &str) -> Option<web_sys::HtmlElement> {
    let d = web_sys::window()?.document()?;
    d.query_selector(sel).ok()??.dyn_into().ok()
}

/// The files of `all` the items of the chapter `m` moves may be in: Markdown documents.
fn fitting<'a>(m: &Asking, all: impl Iterator<Item = &'a str>) -> Vec<String> {
    let types: Vec<String> = m.chapter().map_or_else(Vec::new, |c| {
        let ids: Vec<String> = c.items.into_iter().map(|(id, _)| id).collect();
        crate::moving::types_of(&ids)
    });
    let may = |f: &&str| crate::itemize::is_markdown(f) && may_hold(f, &types);
    all.filter(may).map(str::to_string).collect()
}

/// Whether they may be in `file`.
fn fits(m: &Asking, file: &str) -> bool {
    !fitting(m, std::iter::once(file)).is_empty()
}

fn args_of(m: &Asking) -> Option<Value> {
    m.args(&|f| fits(m, f))
}

/// Whether the form is open in the document shown (followed): it waits with changes then.
pub fn is_open() -> bool {
    let s = st();
    let route = store().route;
    s.stand.with(Option::is_some)
        && s.asking.with(|m| {
            m.as_ref().is_some_and(|m| {
                route.with(|r| r.project == m.project && r.file.as_deref() == Some(&m.from.file))
            })
        })
}

/// The block of part `k` the form stands below, if it is in that part (followed).
pub fn stands_in(k: usize) -> Option<usize> {
    st().stand.get().filter(|(at, _)| *at == k)?.1
}

/// Whether it stands below part `k` (followed).
pub fn stands_below(k: usize) -> bool {
    st().stand.get() == Some((k, None))
}

/// Whether the form is open with something chosen: it says so and is shown again, so that
/// another one does not take its place. An untouched one is closed.
pub fn in_the_way() -> bool {
    let s = st();
    match s.asking.with_untracked(|m| m.as_ref().map(|m| m.touched)) {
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
    if let Some(m) = s.asking.get_untracked().filter(|_| drop) {
        drafts::drop(&m.project, &Of::Chapter(s.draft.get_untracked()));
    }
    s.stand.set(None);
    form_is(None);
    s.looked.set(None);
    s.said.set(String::new());
}

/// The form in view again, in its document.
fn reveal() {
    let at = |m: &Asking| (m.project.clone(), m.from.file.clone());
    let Some((project, file)) = st().asking.with_untracked(|m| m.as_ref().map(at)) else {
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
    crate::keyboard::drawn(move || {
        look(tries);
        true
    });
}

/// The document it stands in may have to be read and drawn first: looked for with each frame.
fn look(tries: u32) {
    let first = ASKED
        .get()
        .unwrap_or(".move-chapter :is([data-heading], .rich, textarea)");
    let Some(form) = find(".move-chapter") else {
        if tries > 0 {
            request_animation_frame(move || look(tries - 1));
        }
        return;
    };
    ASKED.set(None);
    if let Some(e) = find(first)
        .or_else(|| find(".move-chapter [data-place]"))
        .or_else(|| find(".move-chapter :is(select, input, button)"))
    {
        crate::keyboard::give(&e);
        // A name to type over.
        if let Some(i) = e.dyn_ref::<web_sys::HtmlInputElement>() {
            i.select();
        }
    }
    whole(&form);
}

fn whole(form: &web_sys::HtmlElement) {
    let o = web_sys::ScrollIntoViewOptions::new();
    o.set_block(web_sys::ScrollLogicalPosition::Nearest);
    form.scroll_into_view_with_scroll_into_view_options(&o);
}

/// The commands of Go to: the form for the chapter chosen in the document, else for the one
/// being read; to move or rename one with a list of them all.
pub fn ask(kind: Kind) {
    let s = store();
    if s.route
        .with_untracked(|r| r.persp != Persp::Document || r.file.is_none())
    {
        let why = crate::edit::read_only_why(None);
        let why = why.unwrap_or_else(|| "Open the document first".into());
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
    let mut can = heads.iter().filter(|h| kind != Kind::Move || !h.title);
    let at = (can.clone())
        .find(|h| Some(h.line) == chosen)
        .or_else(|| can.clone().find(|h| below(h.line)))
        .or_else(|| can.next_back());
    match at {
        Some(h) => open(kind, h.line, matches!(kind, Kind::Move | Kind::Rename)),
        None if kind != Kind::Move => open(kind, 0, false),
        None => s.toast("This document has no chapter to move", true),
    }
}

/// Open the form for the chapter of the heading on `line` of the document drawn, 0 for its
/// end, or its title to rename, once its places are read.
pub fn open(kind: Kind, line: usize, pick: bool) {
    let s = store();
    if let Some(why) = crate::itemize::blocked() {
        return s.toast(why, true);
    }
    if crate::itemize::in_the_way() {
        return;
    }
    // A text being edited keeps the document from showing the chapter where it goes.
    if find(".doc-wrap :is(.prose-edit:not([data-part]), .doc-item-body.editing, form.builder)")
        .is_some()
    {
        return s.toast("Finish what you are editing in this document first", true);
    }
    let (project, file) = crate::itemize::document_drawn();
    let heads = crate::itemize::heads_drawn();
    let title = kind == Kind::Rename && line == 0;
    let head = (heads.into_iter()).find(|h| if title { h.title } else { h.line == line });
    if title && head.is_none() {
        let why = "This document has no title, a single heading of level 1";
        return s.toast(why, true);
    }
    if head.is_none() && line > 0 {
        return;
    }
    if kind == Kind::Move && head.as_ref().is_some_and(|h| h.title) {
        return s.toast(TITLE_STAYS, true);
    }
    let places = new_item::places(&file);
    OPENS.with(Clone::clone).ask(0, places, move |read| {
        if crate::itemize::document_drawn() != (project.clone(), file) {
            return;
        }
        let read = match read {
            Ok(p) => p,
            Err(e) => return s.toast(e.message, true),
        };
        // Moved by a change not drawn yet.
        let now = read.outline.and_then(|o| {
            let Some(head) = &head else {
                return Some((o, 0));
            };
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
        let m = Asking::open(&project, kind, outline, line, pick);
        // Gone on with, where it was asked for before.
        if let Some((left, _)) = kept().into_iter().find(|(_, k)| k.same(&m)) {
            return go_on(left.place, pick);
        }
        put(m, drafts::name());
        draw();
        show(30);
    });
}

/// `m` is what the form asks about, its draft `name`d.
fn put(m: Asking, name: String) {
    let s = st();
    LAND.set(None);
    SENT.set(false);
    crate::itemize::unchoose();
    after::form_opens();
    s.said.set(String::new());
    s.looked.set(None);
    s.draft.set(name);
    form_is(Some(m));
}

/// Whether the document drawn is the one of the chapter being moved.
fn at_home(m: &Asking) -> bool {
    crate::itemize::document_drawn() == (m.project.clone(), m.from.file.clone())
}

/// The form stands below its heading in the document drawn. Its words may have changed there
/// (an equal heading is new, the one around it has another name): the document is read again,
/// once, and the form goes only where that says the chapter is gone. The draft stays: it may
/// come back.
fn draw() {
    let home = st()
        .asking
        .with_untracked(|m| m.as_ref().is_some_and(at_home));
    HOMELESS.set(home && !stand());
    if HOMELESS.get() {
        ask_files();
    }
}

/// Below the heading, as the document is drawn; whether it is there.
fn stand() -> bool {
    let s = st();
    let Some(m) = s.asking.get_untracked().filter(at_home) else {
        return false;
    };
    let place = |at: Stand| {
        if s.stand.get_untracked() != Some(at) {
            s.stand.set(Some(at));
        }
        true
    };
    if m.line == 0 {
        return place(crate::itemize::end_drawn());
    }
    let heads = crate::itemize::heads_drawn();
    let (name, text) = (m.name(), m.chapter().map(|c| c.heading.text));
    let own = |h: &&new_item::DrawnHead| h.line == m.line && Some(&h.text) == text.as_ref();
    let at = heads.iter().find(own);
    let at = at.or_else(|| heads.iter().find(|h| h.label == name));
    at.is_some_and(|h| place((h.part, Some(h.block))))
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
    let gone = s.asking.with_untracked(|m| {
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
    let line = st().stand.get_untracked().map(|(part, block)| {
        let heads = crate::itemize::heads_drawn();
        let h = heads
            .into_iter()
            .find(|h| (h.part, Some(h.block)) == (part, block));
        h.map_or(0, |h| h.line)
    });
    // Being written: kept, should it be refused.
    leave(!st().busy.get_untracked());
    if let Some(l) = line {
        crate::keyboard::after(&[&more(l)]);
    }
}

/// What is not finished in the project shown: the drafts, named by their keys, and the forms.
fn kept() -> Vec<(drafts::Left, Asking)> {
    (drafts::all(&store().project(), drafts::CHAPTER).into_iter())
        .filter_map(|l| {
            let form = serde_json::from_str(&l.draft.text).ok()?;
            Some((l, form))
        })
        .collect()
}

/// What is not finished in the project shown (followed), but not the form that is shown: the
/// draft's place, and what it is and has.
pub fn unfinished() -> Vec<(String, String, &'static str)> {
    drafts::follow();
    let doc = store().route.with(|r| r.persp == Persp::Document);
    let shown = (doc && is_open()).then(|| st().draft.get());
    (untrack(kept).into_iter())
        .filter(|(l, _)| !l.mine || Some(&l.key) != shown.as_ref())
        .map(|(l, m)| {
            let did = if m.kind == Kind::Move {
                "chose"
            } else {
                "typed"
            };
            (l.place, m.title(), did)
        })
        .collect()
}

/// The draft at `place` goes, and the form with it.
pub fn drop_draft(place: &str) {
    if is_ours(place) {
        leave(true);
    }
    drafts::discard(place);
}

/// Whether the draft at `place` is of the form that is open, or put aside, here.
fn is_ours(place: &str) -> bool {
    let name = st().draft.get_untracked();
    kept()
        .iter()
        .any(|(l, _)| l.place == place && l.mine && l.key == name)
}

/// **Continue**: the form of the draft at `place` again, in both files as they are now; `pick`:
/// with the list of the chapters.
pub fn go_on(place: String, pick: bool) {
    let s = store();
    let state = st();
    let shown = state.stand.with_untracked(Option::is_some);
    if shown && is_ours(&place) {
        return reveal();
    }
    if crate::itemize::in_the_way() {
        return;
    }
    let Some((left, m)) = kept().into_iter().find(|(l, _)| l.place == place) else {
        return s.toast("That was finished or dropped in another window", false);
    };
    let files = files_of(&m);
    OPENS.with(Clone::clone).ask(0, files, move |(from, to)| {
        let from = match from {
            Ok(p) => p.outline,
            Err(e) => return s.toast(e.message, true),
        };
        let missing = from.is_none();
        let mut now = m.follow(from, to.and_then(Result::ok));
        now.pick |= pick;
        if missing || now.gone {
            // The line that led here stays: it may come back, and can be dropped there.
            let what = format!("{} in {}", m.name(), m.from.file);
            return s.toast(format!("The chapter {what} is not there now"), true);
        }
        drafts::take(&place);
        put(now, left.key);
        draw();
        reveal();
    });
}

#[cfg(test)]
mod tests {
    use super::form::{Shown, chapters_of, look_of, shown};
    use super::menu::entries;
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
            start: None,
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

    fn words(m: &Asking) -> Vec<String> {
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
        let mut m = Asking::open("p", Kind::Move, kettle(), 3, false);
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
        let mut t = Asking::open("p", Kind::Move, kettle(), 14, false);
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
        let mut m = Asking::open("p", Kind::Move, kettle(), 3, false);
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
        let kept: Asking =
            serde_json::from_str(&serde_json::to_string(&m.to_keep()).unwrap()).unwrap();
        assert!(kept.from.chapters.iter().all(|c| c.parts.is_empty()));
        for at in [
            None,
            Some(ChapterAt::End),
            Some(ChapterAt::Under { line: 9 }),
        ] {
            let was = Asking { at, ..m.clone() };
            let text = serde_json::to_string(&was).unwrap();
            assert_eq!(serde_json::from_str::<Asking>(&text).unwrap(), was);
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
        let own = Asking::open("p", Kind::Move, kettle(), 3, false).follow(Some(later("")), None);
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

    /// <tyr-item id="224a9eab-37b4-4d15-aa61-75146f127df9" type="unittest">
    /// A file chosen for a chapter while the project changes is begun with as it is when it is
    /// read last, whichever of its answers comes first, and the chapter followed with it;
    /// read once more what is chosen in it is followed.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_chosen_for_a_chapter_is_begun_with_once() {
        let at = |by: usize| {
            let mut o = kettle();
            for h in o.chapters.iter_mut().filter_map(|c| c.heading.as_mut()) {
                h.line += by;
            }
            o
        };
        let to = |line| read(outline("c.md", &[(1, "Empty", line, &[])]));
        let own = Asking::open("p", Kind::Move, kettle(), 3, false);
        let mut chosen = own.clone();
        chosen.go_into(Places {
            file: "c.md".into(),
            ..Places::default()
        });
        (chosen.before, chosen.touched) = (Some(Box::new(own)), true);
        assert!(chosen.places().places.is_empty());
        let last = chosen.read(Some(at(10)), Some(to(8)));
        assert_eq!(
            (last.line, last.at),
            (13, Some(ChapterAt::Under { line: 8 }))
        );
        assert!(last.before.is_none());
        let first = chosen.read(Some(kettle()), Some(to(1)));
        assert_eq!(first.read(Some(at(10)), Some(to(8))), last);
        // Back in its own file: as that is now.
        let mut back = chosen.clone();
        back.to.file = "a.md".into();
        let back = back.read(Some(at(10)), None);
        assert_eq!(back.to.outline.as_ref(), Some(&back.from));
        assert!(back.here());
    }

    /// <tyr-item id="34e0a1a1-0ada-4b4d-8950-76deb7d6a074" type="unittest">
    /// The form of a chapter is made another, sent to another file or closed in one place,
    /// which forgets what was asked for the one before; its files are asked for as one
    /// question, also when the document is drawn without its heading.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_chapters_form_forgets_the_question() {
        let (code, form) = (
            include_str!("chapters.rs"),
            include_str!("chapters/form.rs"),
        );
        let code = &code[..code.find("\n#[cfg(test)]\nmod tests").unwrap()];
        let body = |code: &str, from: &str| {
            let i = code.find(from).unwrap();
            code[i..i + code[i..].find("\n}\n").unwrap()].to_string()
        };
        let is = body(code, "\nfn form_is(");
        assert!(is.contains("PLACES.with(Latest::forget)") && is.contains("asking.set(m)"));
        // The forms that open have one question, of a chapter or of a new item.
        assert!(is.contains("OPENS.with(Latest::forget)") && !code.contains("static OPENS"));
        // Not followed while it is written, but after it.
        let ask = body(code, "\nfn ask_files()");
        assert_eq!(ask.matches(".filter(ours)").count(), 2);
        assert!(ask.contains("|m: &Asking| !st().busy.get_untracked()"));
        assert!(body(form, "\n    let then = move |r").contains("\n        ask_files();"));
        // Drawn without its heading, it is so still when it goes to another file.
        assert!(body(code, "\nfn file_is(").contains("HOMELESS.set(homeless)"));
        // There, and where the files read are followed.
        assert_eq!(code.matches("asking.set(").count(), 2);
        assert!(body(code, "\nfn ask_files()").contains("asking.set(Some(next))"));
        // What is chosen in the same file; another one is asked for.
        assert_eq!(form.matches("asking.set(").count(), 1);
        assert!(body(form, "fn give(").contains("false => file_is(m)"));
        assert!(body(code, "\nfn draw()").contains("ask_files()"));
        assert_eq!(
            (code.to_string() + form)
                .matches("PLACES.with(Clone::clone)")
                .count(),
            1
        );
    }

    /// <tyr-item id="f87d3e68-bd1b-4d76-9778-1c2129f0571e" type="unittest">
    /// Another chapter chosen in the form keeps the file and the place where they work for it
    /// too, and starts on its own place otherwise.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_chapter_keeps_what_was_chosen() {
        let may = |_: &Asking, f: &str| f != "b.md";
        let mut m = Asking::open("p", Kind::Move, kettle(), 9, true);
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
    /// Every heading has a ⋯ named after its chapter, equal headings told apart, the words
    /// escaped, and the document one without Move; only chapters that can be moved are listed,
    /// stepped in by their level.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_have_a_menu() {
        let parts = [json!({"line": 1, "text": "# T\n\n## A <b>\n\n### X\n\n## C\n\n### X\n"})];
        let heads = new_item::drawn_heads(&parts);
        let all: Vec<String> = heads.iter().map(button).collect();
        assert_eq!(all.len(), 5);
        assert!(all[0].contains("More for the title T"));
        let all = &all[1..];
        assert!(all[0].contains("aria-label=\"More for the chapter A &lt;b&gt;\""));
        assert!(all[0].contains("data-chapter-menu=\"3\"") && all[0].contains("aria-haspopup"));
        assert!(all[3].contains("More for the chapter X (in C)"));
        assert!(entries(3, false).contains("Move…") && !entries(0, false).contains("Move…"));
        assert!(
            !entries(3, false).contains("aria-disabled") && entries(1, true).contains(TITLE_STAYS)
        );
        assert!(entries(0, false).contains("New chapter…"));
        let list = chapters_of(&kettle(), false);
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
        let m = moved_of("p", &v, &Asking::default()).unwrap();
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

    /// <tyr-item id="b902c644-9ade-4ba4-9d93-a8a4ba94d2d6" type="unittest">
    /// The next write closes the bar that says what became of a chapter; with links to change
    /// only its words go, and it closes when the last of them is mended. A link that is still
    /// as it was draws nothing anew.
    /// <tyr-link type="verifies" target="75fa8140-a639-4ff0-b881-65e784e99631"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_bar_goes_when_it_is_no_longer_true() {
        use after::{another_write as next, changed};
        let mut v = json!({
            "file": "a.md", "line": 9, "place": {"text": "after Power"},
            "moved": {"heading": "Heating", "was": {"text": "under Kettle"}, "was_line": 3},
        });
        let m = moved_of("p", &v, &Asking::default()).unwrap();
        assert!(changed(&m, next).unwrap().is_none());
        v["links"] = json!([{"file": "c.md", "line": 4, "link": "a.md#heating"}]);
        let m = moved_of("p", &v, &Asking::default()).unwrap();
        let left = changed(&m, next).unwrap().unwrap();
        assert!(left.words.is_empty() && left.links == m.links);
        assert!(changed(&left, next).is_none());
        assert!(changed(&left, |m| m.links.clear()).unwrap().is_none());
        // Another chapter's change adds its own, each link once.
        v["links"][0]["link"] = json!("a.md#power");
        let second = moved_of("p", &v, &Asking::default()).unwrap();
        let both = after::with_links(second.clone(), Some(left.clone()));
        let of = |m: &Moved| m.links.iter().map(|l| l.link.clone()).collect::<Vec<_>>();
        assert_eq!(of(&both), ["a.md#power", "a.md#heating"]);
        assert_eq!(both.words, second.words);
        assert_eq!(of(&after::with_links(second, Some(both))).len(), 2);
        // Asked again at each revision of the project, and after a chapter's own write.
        let code = include_str!("chapters/after.rs");
        assert!(code.contains("store().rev.track();\n        ask_links();"));
        let tell = &code[code.find("fn tell(").unwrap()..];
        assert!(tell[..tell.find("\n}\n").unwrap()].contains("ask_links();"));
        // Every write of this window, the model's too.
        let state = include_str!("state.rs");
        let written = &state[state.find("pub fn written(").unwrap()..];
        assert!(written[..120].contains("crate::chapters::written();"));
        assert!(include_str!("model.rs").contains("crate::chapters::written();"));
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
        let mut m = Asking::open("p", Kind::Move, kettle(), 3, false);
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
            "links": ["c.md:4: the link <x> would lead nowhere"],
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
        // Whether to drop it is asked beside the buttons, which stay where they are.
        let again = crate::leave::AGAIN;
        let asks = shown(&m, &files, false, Some(&args), Some(&looked), again, 7);
        assert!(part(&asks, "said").is_empty() && part(&asks, "status").contains(again));
        // The project changed since, or something else is chosen now.
        assert!(!shown(&m, &files, false, Some(&args), Some(&looked), "", 8).ready);
        looked.args["after"] = json!(null);
        assert!(!shown(&m, &files, false, Some(&args), Some(&looked), "", 7).ready);
        // Refused, for the reason given.
        looked.args = args.clone();
        looked.result = Err("no such heading".into());
        let now = shown(&m, &files, false, Some(&args), Some(&looked), "", 7);
        assert!(!now.ready && part(&now, "does").contains("no such heading"));
    }

    /// <tyr-item id="b59a7d52-b8ad-4738-b196-1e16a3fb77cc" type="unittest">
    /// New chapter… opens on the place after the chapter it was asked for from, at the end for
    /// a document without headings, gives the heading typed the level of its place, refuses a
    /// title of several lines or with a tag, names an equal heading by its line, keeps what is
    /// typed when the headings change, and shows the command that does it.
    /// <tyr-link type="verifies" target="4f5e0626-182c-4d36-b1a0-c6310eca36e8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_chapter_is_asked_for() {
        let none = |_: &str| false;
        let new = |o: Outline, line: usize| Asking::open("p", Kind::New, o, line, false);
        let mut m = new(kettle(), 3);
        assert_eq!(m.at, Some(ChapterAt::After { line: 3 }));
        assert!(!m.here() && !m.typed() && m.args(&none).is_none() && m.heading().is_none());
        let now = shown(&m, &[], false, None, None, "", 7);
        let part = |s: &Shown, name: &str| {
            let p = s.parts.iter().find(|(n, ..)| *n == name).unwrap();
            p.2.clone()
        };
        assert!(!now.ready && part(&now, "status") == "Type its heading, without #");
        assert!(part(&now, "file").is_empty() && part(&now, "heading").contains("data-heading"));
        m.text = " Cooling ".into();
        let args = m.args(&none).unwrap();
        assert_eq!(args["add"], "## Cooling");
        assert_eq!(
            command(&args),
            "tyr doc a.md --add '## Cooling' --after '## Heating'"
        );
        assert!(shown(&m, &[], false, Some(&args), None, "", 7).ready);
        // Under one of two equal headings: a level deeper, by its line.
        m.at = Some(ChapterAt::Under { line: 14 });
        assert_eq!(
            command(&m.args(&none).unwrap()),
            "tyr doc a.md --add '#### Cooling' --under '### Tests:14'"
        );
        // Refused, with the reason, and what was typed stays.
        for text in ["two\nlines", "a <tyr-item>"] {
            m.text = text.into();
            assert!(m.args(&none).is_none() && m.typed());
            let now = shown(&m, &[], false, None, None, "", 7);
            assert!(!now.ready && part(&now, "does").contains("error-text"));
        }
        // The heading it was asked for from is gone: it goes on at the document's end.
        (m.text, m.touched) = ("Cooling".into(), true);
        m.at = Some(ChapterAt::After { line: 12 });
        let mut o = kettle();
        o.chapters.remove(4);
        let mut from = new(kettle(), 14);
        (from.text, from.touched, from.at) = (m.text.clone(), true, m.at);
        let now = from.follow(Some(o), None);
        assert_eq!((now.gone, now.line, now.at), (false, 0, m.at));
        // Another document, without headings, and one with nothing.
        for o in [
            outline("b.md", &[]),
            Outline {
                file: "b.md".into(),
                ..Default::default()
            },
        ] {
            let mut m = new(o, 0);
            m.text = "Pump".into();
            assert_eq!(
                command(&m.args(&none).unwrap()),
                "tyr doc b.md --add '# Pump'"
            );
        }
        let v = json!({"file": "a.md", "line": 9, "place": {"text": "after Heating"}, "links": []});
        let told = moved_of("p", &v, &from).unwrap();
        assert_eq!(told.words, "New chapter Cooling after Heating, a.md:9.");
        assert_eq!(
            crate::edit::told(&v, Kind::New.done(), None).0,
            "New chapter after Heating, a.md:9"
        );
    }

    /// <tyr-item id="48baee2f-ad61-47c8-9e6d-a233bb4ca516" type="unittest">
    /// Rename… starts with the heading's text and asks for no place; the new one is written
    /// with the heading's own `#`s and line, one that is refused, is the same or not looked at
    /// yet is not; its draft is of that heading, and the notice says both names.
    /// <tyr-link type="verifies" target="4f5e0626-182c-4d36-b1a0-c6310eca36e8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_chapter_is_renamed() {
        let may = |_: &str| false;
        let mut m = Asking::open("p", Kind::Rename, kettle(), 14, true);
        assert_eq!((m.text.as_str(), m.at), ("Tests", None));
        assert!(m.here() && m.looks() && !m.typed());
        let now = shown(&m, &[], false, None, None, "", 7);
        let part = |s: &Shown, name: &str| {
            let p = s.parts.iter().find(|(n, ..)| *n == name).unwrap();
            p.2.clone()
        };
        assert_eq!(part(&now, "head"), "Rename the heading Tests (in Safety)");
        assert_eq!(part(&now, "status"), "It has that name already");
        assert!(part(&now, "place").is_empty() && part(&now, "file").is_empty());
        // The title can be renamed too.
        assert!(part(&now, "chapter").contains(">Kettle<"));
        m.text = "Trials".into();
        let args = m.args(&may).unwrap();
        assert_eq!(
            command(&args),
            "tyr doc a.md --replace '### Tests' --with '### Trials' --line 14"
        );
        let v = json!({"links": ["c.md:4: the link would lead nowhere"]});
        let looked = Looked {
            args: args.clone(),
            rev: 7,
            result: Ok(look_of(&v)),
        };
        assert!(!shown(&m, &[], false, Some(&args), None, "", 7).ready);
        let now = shown(&m, &[], false, Some(&args), Some(&looked), "", 7);
        assert!(now.ready && part(&now, "does").contains("would lead nowhere"));
        for text in ["", "two\nlines", "a <tyr-item>"] {
            m.text = text.into();
            assert!(m.args(&may).is_none(), "{text}");
        }
        m.text = "Trials".into();
        let other = |line: usize| Asking::open("p", Kind::Rename, kettle(), line, false);
        assert!(m.same(&other(14)) && !m.same(&other(9)));
        assert!(!m.same(&Asking::open("p", Kind::Move, kettle(), 14, false)));
        let v = json!({"file": "a.md", "links": []});
        assert_eq!(
            moved_of("p", &v, &m).unwrap().words,
            "Renamed the heading Tests to Trials, a.md:14."
        );
    }

    /// <tyr-item id="ab62d6c3-4035-410c-8627-00487456f5b4" type="unittest">
    /// Write text… starts under the heading it was asked for from, else at the document's end,
    /// offers a place beside an item too, and one of its own in an empty document. A heading in
    /// the text that would end its chapter, or take the items below it from theirs, is refused
    /// with the text kept, a typed item tag is written as text, and a place whose heading is
    /// gone is asked for again.
    /// <tyr-link type="verifies" target="4f5e0626-182c-4d36-b1a0-c6310eca36e8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_is_written_under_a_heading() {
        let may = |_: &str| false;
        let text = |o: Outline, line: usize| Asking::open("p", Kind::Text, o, line, false);
        let with_items = || {
            let mut o = kettle();
            let two = outline("a.md", &[(2, "Heating", 3, &[("K-1", 3), ("K-2", 3)])]);
            o.chapters[1] = two.chapters[0].clone();
            o
        };
        let mut m = text(with_items(), 3);
        assert_eq!(m.spot, Some(new_item::under_line(3, false)));
        assert!(!m.looks() && !m.typed() && m.args(&may).is_none());
        m.text = "Some <tyr-item> text.\n\n### Deeper\n".into();
        let a = m.args(&may).unwrap();
        assert_eq!(a["add"], "Some &lt;tyr-item> text.\n\n### Deeper\n");
        assert_eq!(a["under"], "## Heating");
        // A heading in it that would end the chapter.
        m.text = "Words.\n\n## Next".into();
        assert!(m.args(&may).is_none() && m.typed());
        let why = m.heading().unwrap().unwrap_err();
        assert!(why.starts_with(
            "the heading 'Next' in it is at level 2 and would end the chapter Heating"
        ));
        // Beside an item: none at all.
        let spots = m.spots();
        let (after, _) = spots.iter().find(|(_, w)| w == "after K-1").unwrap();
        m.spot = Some(after.clone());
        m.text = "#### Deep".into();
        assert!(
            m.heading()
                .unwrap()
                .unwrap_err()
                .contains("take the items below it")
        );
        // The command holds the text, not a word in its place.
        m.text = "- It's\n\n  two\n".into();
        let now = shown(&m, &[], false, m.args(&may).as_ref(), None, "", 7);
        let part = |name: &str| {
            now.parts
                .iter()
                .find(|(n, ..)| *n == name)
                .unwrap()
                .2
                .clone()
        };
        assert_eq!(
            part("cmd"),
            escape("tyr doc a.md --add='- It'\\''s\n\n  two\n' --after id-K-1")
        );
        assert!(part("to-copy").contains("data-copy"));
        let (forms, _) = crate::effects::form_commands("edit_doc");
        for (a, shown) in &forms {
            assert_eq!(command(a), *shown);
        }
        m.text = "Words.".into();
        assert_eq!(
            command(&m.args(&may).unwrap()),
            "tyr doc a.md --add Words. --after id-K-1"
        );
        // The last place, and that of a document with nothing.
        let end = text(kettle(), 0);
        assert_eq!(end.spot, Some(new_item::under_line(14, false)));
        let mut none = text(outline("b.md", &[]), 0);
        none.text = "Words.".into();
        assert_eq!(
            command(&none.args(&may).unwrap()),
            "tyr doc b.md --add Words."
        );
        // Followed by its heading; gone, it is asked for again.
        m.spot = Some(new_item::under_line(3, false));
        m.touched = true;
        let mut o = kettle();
        o.chapters.remove(1);
        let now = m.follow(Some(o), None);
        assert_eq!((now.line, now.spot.clone()), (0, None));
        assert!(!now.gone && now.typed() && now.args(&may).is_none());
        let back: Asking =
            serde_json::from_str(&serde_json::to_string(&m.to_keep()).unwrap()).unwrap();
        assert_eq!((back.text, back.spot), (m.text.clone(), m.spot.clone()));
        let v = json!({"file": "a.md", "line": 9, "place": {"text": "after K-1"}});
        assert_eq!(
            moved_of("p", &v, &m).unwrap().words,
            "Wrote the text after K-1, a.md:9."
        );
    }
}
