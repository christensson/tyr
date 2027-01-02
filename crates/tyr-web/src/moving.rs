//! Move… in an item's actions, at the item in Document and in Go to: a form that asks for the file, the chapter and the place
//! under it, in the words of the core's places (ADR 0051), and moves the item with `move`; the
//! items chosen in Search too, in the form of `change.rs` ([`ask_many`]).
//! What is chosen is kept outside the item pane, which every change draws again.

use crate::prelude::*;
use serde_json::{Value, json};
use tyr_core::shell::Word;
use wasm_bindgen::JsCast;

use crate::itemize::{Places, Spot, new_item, option, shell_word};
use crate::latest::Latest;
use crate::md::escape;
use crate::state::store;

/// The chapter of a place: its heading's line, `None` above the first heading.
type Chapter = Option<usize>;

/// An item, or several, being moved: where to, and what is chosen.
#[derive(Clone, Debug, PartialEq)]
struct Moving {
    /// The items, in the order they are to stand in.
    ids: Vec<String>,
    /// They are those of Search's form, not the item pane's.
    many: bool,
    /// The file they are in, empty when they are in several.
    from: String,
    /// The file chosen, as it is now.
    to: Places,
    chapter: Option<Chapter>,
    at: Option<Spot>,
    /// The form before the file chosen, while that is read: it offers nothing yet, and one
    /// that can't be read gives this back.
    before: Option<Box<Moving>>,
    /// What is typed as the path of a new file, while that is chosen; `to` has it once it
    /// is one the model allows.
    making: Option<String>,
    /// Something was chosen by the user.
    touched: bool,
}

/// A place offered: its chapter, how it is asked for, its words.
type Offer = (Chapter, Spot, String);

impl Moving {
    /// `ids`, in `from`, on their way to `to`: at their own place there, or under its only
    /// chapter.
    fn open(ids: &[String], from: &str, to: Places) -> Moving {
        let mut m = Moving {
            ids: ids.to_vec(),
            many: false,
            from: from.to_string(),
            to,
            chapter: None,
            at: None,
            before: None,
            making: None,
            touched: false,
        };
        let offers = m.offers();
        match offers.iter().find(|(_, at, _)| m.stands(at)) {
            Some((c, at, _)) => (m.chapter, m.at) = (Some(*c), Some(at.clone())),
            None => {
                if let [(c, _)] = m.chapters().as_slice() {
                    m.enter(*c);
                    // The first of a source file: where it is has no name.
                    if from == m.to.file {
                        m.at = None;
                    }
                }
            }
        }
        m
    }

    /// Every place it can go to in the file, in the order they have down the page.
    fn offers(&self) -> Vec<Offer> {
        if self.before.is_some() {
            return Vec::new();
        }
        if let Some(o) = &self.to.outline {
            return (o.without(&self.ids).places_down().into_iter())
                .map(|(at, p)| (p.line, at, p.text))
                .collect();
        }
        let name = self.to.file.rsplit('/').next().unwrap_or_default();
        vec![(None, Spot::End, format!("at the end of {name}"))]
    }

    /// The chapters with a place, each once, with its heading, stepped in by its level.
    fn chapters(&self) -> Vec<(Chapter, String)> {
        let heads: Vec<_> = (self.to.outline.iter())
            .flat_map(|o| o.headings().cloned())
            .collect();
        let top = heads.iter().map(|h| h.level).min().unwrap_or(1);
        let mut out: Vec<(Chapter, String)> = Vec::new();
        for (c, ..) in self.offers() {
            if out.iter().any(|(x, _)| *x == c) {
                continue;
            }
            let label = match heads.iter().find(|h| Some(h.line) == c) {
                Some(h) => stepped(h.level, top, &h.label()),
                None if heads.is_empty() => String::new(),
                None => "above the first heading".to_string(),
            };
            out.push((c, label));
        }
        out
    }

    /// The places of the chapter chosen.
    fn places(&self) -> Vec<(Spot, String)> {
        (self.offers().into_iter())
            .filter(|(c, ..)| self.chapter == Some(*c))
            .map(|(_, at, w)| (at, w))
            .collect()
    }

    /// Choose the chapter `c`: at its own place where it stands there, else last in it.
    fn enter(&mut self, c: Chapter) {
        self.chapter = Some(c);
        let places = self.places();
        let own = places.iter().find(|(at, _)| self.stands(at));
        self.at = own.or(places.last()).map(|(at, _)| at.clone());
    }

    /// Whether they stand at `at` already.
    fn stands(&self, at: &Spot) -> bool {
        if self.to.file != self.from {
            return false;
        }
        let o = self.to.outline.as_ref();
        o.is_some_and(|o| o.stand_at(&self.ids, at))
    }

    /// What is chosen in the file as it is `now`; no place once that is gone.
    /// While a document is missing its headings are kept, to find the chapter again.
    fn follow(&self, from: &str, now: Places) -> Moving {
        if self.to.outline.is_some() && now.outline.is_none() {
            return self.clone();
        }
        let line = |l: usize| {
            let (was, is) = (self.to.outline.as_ref()?, now.outline.as_ref()?);
            let h = was.headings().find(|h| h.line == l)?;
            new_item::same_heading(was, h, is).map(|h| h.line)
        };
        let chapter = match self.chapter {
            Some(Some(l)) => line(l).map(Some),
            c => c,
        };
        let at = match &self.at {
            Some(Spot::Under { line: l, first }) => {
                line(*l).map(|l| new_item::under_line(l, *first))
            }
            Some(Spot::Line(l)) => new_item::same_code(&self.to, *l, &now),
            at => at.clone(),
        };
        let mut m = Moving {
            ids: self.ids.clone(),
            many: self.many,
            from: from.to_string(),
            to: now,
            chapter,
            at,
            before: None,
            making: self.making.clone(),
            touched: self.touched,
        };
        if !m.chapters().iter().any(|(c, _)| Some(*c) == m.chapter) {
            (m.chapter, m.at) = (None, None);
        }
        let places = m.places();
        if !places.iter().any(|(at, _)| Some(at) == m.at.as_ref()) {
            m.at = None;
        }
        m
    }

    /// In the file `value`, chosen and still to be read.
    fn in_file(&self, value: &str) -> Moving {
        Moving {
            before: Some((self.before.clone()).unwrap_or_else(|| Box::new(self.clone()))),
            to: Places {
                file: value.to_string(),
                ..Default::default()
            },
            chapter: None,
            at: None,
            making: None,
            touched: true,
            ..self.clone()
        }
    }

    /// Its file as it is `now`, and the items left, `ids`, with their file `from`: a file
    /// just chosen is begun with, else what is chosen follows it.
    fn read(&self, ids: Vec<String>, from: &str, now: Places) -> Moving {
        let mut m = match self.before {
            Some(_) => Moving::open(&ids, from, now),
            // Named, not read: it has the one place.
            None if self.making.is_some() => Moving {
                from: from.to_string(),
                ..self.clone()
            },
            None => self.follow(from, now),
        };
        (m.ids, m.many, m.touched) = (ids, self.many, self.touched);
        m
    }

    /// `move`'s arguments; `None` while something is to be chosen.
    fn args(&self) -> Option<Value> {
        let mut a = json!({"items": self.ids});
        let elsewhere = self.to.file != self.from;
        match self.at.as_ref()? {
            Spot::After(id) => a["after"] = json!(id),
            Spot::Before(id) => a["before"] = json!(id),
            at => {
                if elsewhere || *at == Spot::End {
                    a["to"] = json!(self.to.file);
                }
                if let Some(o) = &self.to.outline {
                    new_item::under_args(o, at, &mut a);
                    // Refused when the file changed and other code stands there.
                    if let Some(code) = o.code_at(at) {
                        a["expected_line"] = json!(code);
                    }
                }
            }
        }
        Some(a)
    }
}

/// The command that does what `a`, the arguments of `move`, asks for, items named by `name`.
fn command(a: &Value, name: &dyn Fn(&str) -> String) -> Word {
    let mut cmd = vec![Word::from("tyr move")];
    let mut add = |w: Word| cmd.push(w);
    for i in a["items"].as_array().into_iter().flatten() {
        add(shell_word(&name(i.as_str().unwrap_or_default())));
    }
    for (k, item) in [
        ("to", false),
        ("under", false),
        ("before", true),
        ("after", true),
    ] {
        if let Some(v) = a[k].as_str() {
            let v = if item { name(v) } else { v.to_string() };
            add(option(&format!("--{k}"), &v));
        }
    }
    if a["first"] == true {
        add(Word::from("--first"));
    }
    if let Some(l) = a["line"].as_u64() {
        add(option("--line", &l.to_string()));
    }
    Word::all(&cmd)
}

thread_local! {
    /// Which list had the keyboard, for the form drawn again.
    static AT: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    /// The places of the form's file, or of the one it opens with.
    static PLACES: Latest = Latest::default();
    /// Counts the forms ([`form_is`]): the answer to a write is said also when the form that
    /// asked is gone, but not to the next one.
    static FORM: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    /// The form was just asked for: the keyboard goes to it once it is drawn.
    static ASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// What asked for the form outside the item pane, which gets the keyboard back, and
    /// whether the pane was opened as a drawer for it.
    static OPENER: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    static DRAWER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The item being moved, if any, and why moving it was refused.
    static STATE: std::cell::OnceCell<(ArcRwSignal<Option<Moving>>, ArcRwSignal<String>)> =
        const { std::cell::OnceCell::new() };
}

fn st() -> (ArcRwSignal<Option<Moving>>, ArcRwSignal<String>) {
    STATE.with(|s| {
        s.get_or_init(|| (ArcRwSignal::new(None), ArcRwSignal::new(String::new())))
            .clone()
    })
}

/// The form is another one now, in another file, or closed: what was asked for the one before
/// is no longer waited for.
fn form_is(m: Option<Moving>) {
    PLACES.with(Latest::forget);
    FORM.set(FORM.get() + 1);
    st().0.set(m);
}

/// Read the places of the form's file, for a file just chosen as for a change of the project:
/// one question, so that the answer to the last one counts for both. `files`: those offered.
fn ask_places(files: Memo<Vec<String>>) {
    // A new file has nothing to be read: only where the items are is looked up.
    let file = |m: &Moving| match m.making {
        Some(_) => String::new(),
        None => m.to.file.clone(),
    };
    let Some(file) = (st().0).with_untracked(|m| m.as_ref().map(file)) else {
        return;
    };
    PLACES
        .with(Clone::clone)
        .ask(0, new_item::places(&file), move |read| {
            let (moving, said) = st();
            let Some(m) = moving.get_untracked() else {
                return;
            };
            match (read, &m.before) {
                (Ok(now), before) => {
                    // Those deleted meanwhile stay behind; the item pane's goes with its item.
                    let mut left = m.ids.clone();
                    if m.many {
                        left.retain(|id| store().index.with_untracked(|i| i.find(id).is_some()));
                    }
                    let Some(from) = file_of(&left) else { return };
                    let next = m.read(left, &from, now);
                    if before.is_some() {
                        request_animation_frame(whole);
                    }
                    if next != m {
                        moving.set(Some(next));
                    }
                }
                (Err(why), Some(before)) => {
                    said.set(why.message);
                    let k =
                        files.try_with_untracked(|f| f.iter().position(|f| *f == before.to.file));
                    let list = crate::keyboard::shown(".move-item select[data-file]");
                    if let Some(e) =
                        list.and_then(|e| e.dyn_into::<web_sys::HtmlSelectElement>().ok())
                    {
                        e.set_selected_index(k.flatten().map_or(-1, |k| k as i32));
                    }
                    form_is(Some((**before).clone()));
                    // It may have changed since.
                    ask_places(files);
                }
                (Err(_), None) => {}
            }
        });
}

/// The file `ids` are in, empty when they are in several; `None` when one is gone.
fn file_of(ids: &[String]) -> Option<String> {
    (store().index).with_untracked(|i| {
        let mut files = ids.iter().map(|id| i.find(id).map(|r| r.file.clone()));
        let first = files.next()??;
        files.try_fold(first.clone(), |one, f| {
            f.map(|f| if f == first { one } else { String::new() })
        })
    })
}

/// The types of `ids`, each once.
pub(crate) fn types_of(ids: &[String]) -> Vec<String> {
    let mut t: Vec<String> = (store().index)
        .with_untracked(|i| (ids.iter().filter_map(|id| Some(i.find(id)?.ty.clone()))).collect());
    crate::sort::plain(&mut t);
    t.dedup();
    t
}

/// Ask where the items `ids` go together, in Search's form; `path`: the new file named
/// before, if any.
pub fn ask_many(ids: &[String], path: &str) {
    OPENER.set(None);
    DRAWER.set(false);
    open(ids, true, path);
}

/// Of [`ask_many`]'s form (followed): the path typed for a new file, and whether anything
/// was chosen. `None` when it is not open.
pub fn many_given() -> Option<(String, bool)> {
    (st().0).with(|m| {
        let m = m.as_ref().filter(|m| m.many)?;
        Some((m.making.clone().unwrap_or_default(), m.touched))
    })
}

/// Whether [`ask_many`]'s items are being moved (followed), and not another form's.
pub fn many_open() -> bool {
    (st().0).with(|m| m.as_ref().is_some_and(|m| m.many))
}

/// Whether an item is being moved in the item pane (followed).
pub fn one_open() -> bool {
    (st().0).with(|m| m.as_ref().is_some_and(|m| !m.many))
}

/// Whether [`ask_many`] asked for just these.
pub fn is_moving_many(ids: &[String]) -> bool {
    (st().0).with_untracked(|m| m.as_ref().is_some_and(|m| m.many && m.ids == ids))
}

/// Search's form no longer asks where its items go.
pub fn leave_many() {
    if untrack(many_open) {
        AT.set(None);
        form_is(None);
    }
}

/// Ask where the item `id` goes; again: close the form.
pub fn ask(id: &str) {
    if is_moving(id) {
        close();
        return;
    }
    OPENER.set(None);
    DRAWER.set(false);
    open(&[id.to_string()], false, "");
}

/// Ask where the item in focus, `id`, goes from outside its pane, which opens for it (in
/// place, or as a drawer). A form open for it stays, and gets the keyboard.
pub fn ask_from(id: &str) {
    use crate::panes::{Pane, is_drawer, is_open, show_inspector};
    OPENER.set(Some(format!("[data-move-here=\"{id}\"]")));
    // A drawer the user opened stays; one opened for a form still open goes with this one.
    if st().0.with_untracked(Option::is_none) {
        DRAWER.set(false);
    }
    if !untrack(|| is_open(Pane::Inspector) || is_drawer(Pane::Inspector)) {
        show_inspector();
        DRAWER.set(untrack(|| is_drawer(Pane::Inspector)));
    }
    if is_moving(id) {
        focus(FIRST);
    } else {
        open(&[id.to_string()], false, "");
    }
}

/// Move… of Go to: [`ask_from`] for the item in focus, or why not.
pub fn ask_focused() {
    let s = store();
    if let Some(why) = crate::edit::read_only_why(None) {
        s.toast(why, true);
        return;
    }
    let id = (s.route.with_untracked(|r| r.item.clone()))
        .and_then(|n| (s.index).with_untracked(|i| i.find(&n).map(|r| r.id.clone())));
    match id.filter(|_| crate::edit::writable()) {
        Some(id) => ask_from(&id),
        None => s.toast("Nothing to move: focus an item", false),
    }
}

/// Whether the form is open for the item `id`.
fn is_moving(id: &str) -> bool {
    (st().0).with_untracked(|m| m.as_ref().is_some_and(|m| !m.many && m.ids[0] == id))
}

/// The first list that has the keyboard as the form opens.
const FIRST: &str = ".move-item select[data-chapter], .move-item select[data-place]";

/// Open the form for the items `ids`; `many`: Search's; `path`: into this new file.
fn open(ids: &[String], many: bool, path: &str) {
    st().1.set(String::new());
    let Some(from) = file_of(ids) else { return };
    // Of several files, the first item's is offered first.
    let at = match from.is_empty() {
        true => file_of(&ids[..1]).unwrap_or_default(),
        false => from.clone(),
    };
    // Another item's form goes now: closing later (`is_open`), it would forget this one's.
    form_is(None);
    let (ids, path) = (ids.to_vec(), path.to_string());
    PLACES
        .with(Clone::clone)
        .ask(0, new_item::places(&at), move |read| match read {
            Ok(to) => {
                ASKED.set(true);
                let mut m = Moving::open(&ids, &from, to);
                m.many = many;
                if !path.is_empty() {
                    to_new(&mut m, &path);
                }
                form_is(Some(m));
            }
            Err(e) => store().toast(e.message, true),
        });
}

/// The keyboard to the control `sel` finds, and the form in view whole, once drawn.
fn focus(sel: &str) {
    crate::keyboard::to(&[sel]);
    request_animation_frame(whole);
}

/// The form scrolled into view whole, its buttons too.
fn whole() {
    if let Some(f) = crate::keyboard::shown(".move-item") {
        let o = web_sys::ScrollIntoViewOptions::new();
        o.set_block(web_sys::ScrollLogicalPosition::Nearest);
        f.scroll_into_view_with_scroll_into_view_options(&o);
    }
}

/// The drawer opened for the form goes with it: whether there was one.
fn close_drawer() -> bool {
    let opened = DRAWER.take();
    if opened {
        store().panes.drawer.set(None);
    }
    opened
}

/// Whether the keyboard is in the form, or nowhere: its button, disabled, lets it go.
fn has_keyboard() -> bool {
    crate::keyboard::nowhere() || crate::keyboard::is_in(".move-item")
}

/// The form, or one of its lists, is drawn again by a change to the project: the keyboard
/// stays where it was.
fn keep_keyboard() {
    if let Some(sel) = AT.get() {
        crate::keyboard::if_nowhere(&[sel]);
    }
}

fn close() {
    AT.set(None);
    form_is(None);
    // The button that was used; else the pane's, or the item where that closes.
    let from = OPENER.take();
    let from = from.as_deref().into_iter();
    let pane = (!close_drawer()).then_some(".inspector [data-move]");
    crate::keyboard::after(&from.chain(pane).collect::<Vec<_>>());
}

/// Whether the item `id` is being moved. Another one's form closes.
pub fn is_open(id: &str) -> bool {
    let moving = st().0;
    let open = crate::effects::memo(move || {
        moving.with(|m| {
            // Search's items are moved in its own form.
            let m = m.as_ref().filter(|m| !m.many);
            m.map(|m| m.ids[0].clone())
        })
    });
    match open.get() {
        Some(x) if x == id => true,
        Some(_) => {
            request_animation_frame(|| {
                let shown = store().route.with_untracked(|r| r.item.clone());
                let shown = shown.and_then(|i| {
                    (store().index).with_untracked(|x| x.find(&i).map(|r| r.id.clone()))
                });
                let other = |m: &Moving| !m.many && Some(&m.ids[0]) != shown.as_ref();
                if (st().0).with_untracked(|m| m.as_ref().is_some_and(other)) {
                    form_is(None);
                }
            });
            false
        }
        None => false,
    }
}

/// Whether the model lets items of every one of `types` be in `file`.
pub(crate) fn may_hold(file: &str, types: &[String]) -> bool {
    let may = (store().model).with_untracked(|m| crate::itemize::types_for(m, file));
    (types.iter()).all(|ty| may.iter().any(|(t, _)| t == ty))
}

/// `words` of a list's row, stepped in by its `level` from `top`: no-break spaces, since a
/// row keeps no others.
pub(crate) fn stepped(level: usize, top: usize, words: &str) -> String {
    "\u{a0}\u{a0}\u{a0}".repeat(level.saturating_sub(top)) + words
}

/// The project's files, those without items too once they are read.
pub(crate) fn all_files() -> RwSignal<Vec<String>> {
    let s = store();
    let files = RwSignal::new(s.index.with_untracked(|i| i.files()));
    let project = s.project();
    leptos::task::spawn_local(async move {
        let Some(mut more) = crate::shell::unitemized_files(&project).await else {
            return;
        };
        if !more.is_empty() {
            files.try_update(|f| {
                f.append(&mut more);
                crate::sort::plain(f);
                f.dedup();
            });
        }
    });
    files
}

/// The box for the path of a new file, `path` typed so far.
pub(crate) fn path_html(path: &str) -> String {
    format!(
        "<label class=\"row\"><span class=\"label\">Its path</span><input type=\"text\" data-new-file placeholder=\"reqs/new.md\" value=\"{}\"></label>",
        escape(path)
    )
}

/// The last of the files offered: one named in a box of its own.
pub(crate) const NEW_FILE: &str = "a new file…";

/// The options of a list, `now` chosen, or nothing yet.
pub(crate) fn select(attr: &str, label: &str, options: &[String], now: Option<usize>) -> String {
    let mut h = format!(
        "<label class=\"row\"><span class=\"label\">{label}</span><select {attr}{}>",
        if now.is_none() {
            " class=\"unchosen\" aria-invalid=\"true\""
        } else {
            ""
        }
    );
    if now.is_none() {
        h.push_str("<option value=\"\" selected disabled>Choose…</option>");
    }
    for (k, words) in options.iter().enumerate() {
        let sel = if now == Some(k) { " selected" } else { "" };
        h.push_str(&format!(
            "<option value=\"{k}\"{sel}>{}</option>",
            escape(words)
        ));
    }
    h + "</select></label>"
}

/// `m` into a file to be made, `typed` its path: nowhere yet while the model lets the items
/// be in no such file.
fn to_new(m: &mut Moving, typed: &str) {
    let path = typed.trim();
    let ok = may_hold(path, &types_of(&m.ids));
    let to = Places {
        file: if ok { path } else { "" }.to_string(),
        fresh: true,
        ..Default::default()
    };
    let many = m.many;
    *m = Moving::open(&m.ids, &m.from, to);
    (m.many, m.making, m.touched) = (many, Some(typed.to_string()), true);
    if !ok {
        (m.chapter, m.at) = (None, None);
    }
}

/// The form of [`ask`] and [`ask_many`]: `name`, the item or how many (followed). Cancel and Escape of
/// Search's items are its form's.
pub fn form(name: Signal<String>) -> AnyView {
    let s = store();
    let (moving, said) = st();
    let moving = RwSignal::from(moving);
    let said = RwSignal::from(said);
    let busy = RwSignal::new(false);
    let ids = move || moving.with_untracked(|m| m.as_ref().map(|m| m.ids.clone()));
    let ids = move || ids().unwrap_or_default();
    let many = moving.with_untracked(|m| m.as_ref().is_some_and(|m| m.many));
    // The files their types may be in, those without items too.
    let types = types_of(&ids());
    // What is typed for a new file, while that is chosen: kept with the rest, for the form
    // drawn again.
    let making = crate::effects::memo(move || moving.with(|m| m.as_ref()?.making.clone()));
    let is_new = move || moving.with_untracked(|m| m.as_ref().is_some_and(|m| m.making.is_some()));
    let own = moving.with_untracked(|x| x.as_ref().map(|x| x.from.clone()));
    let all = all_files();
    let files = crate::effects::memo(move || {
        let fits = |f: &&String| Some(*f) == own.as_ref() || may_hold(f, &types);
        all.with(|a| a.iter().filter(fits).cloned().collect::<Vec<_>>())
    });
    // Each list is set again only when others are offered: choosing keeps the keyboard.
    let file = crate::effects::memo(move || moving.with(|m| m.as_ref().map(|m| m.to.file.clone())));
    // Only their words, so that lines written above the headings set nothing again.
    let chapters = crate::effects::memo(move || {
        let words = moving.with(|m| m.as_ref().map(Moving::chapters).unwrap_or_default());
        (
            file.get(),
            words.into_iter().map(|(_, l)| l).collect::<Vec<_>>(),
        )
    });
    let places = crate::effects::memo(move || {
        let words = moving.with(|m| m.as_ref().map(Moving::places).unwrap_or_default());
        (
            file.get(),
            words.into_iter().map(|(_, l)| l).collect::<Vec<_>>(),
        )
    });
    let making_new = crate::effects::memo(move || making.with(Option::is_some));
    // Chosen by the user, or no longer there: which is said by the list itself.
    let chapter_there = crate::effects::memo(move || {
        moving.with(|m| m.as_ref().is_some_and(|m| m.chapter.is_some()))
    });
    let place_there =
        crate::effects::memo(move || moving.with(|m| m.as_ref().is_some_and(|m| m.at.is_some())));
    let file_row = move || {
        let now = file.get_untracked();
        files.with(|f| {
            let k = match is_new() {
                true => Some(f.len()),
                false => f.iter().position(|x| Some(x) == now.as_ref()),
            };
            let mut f = f.clone();
            f.push(NEW_FILE.into());
            select("data-file", "File", &f, k)
        })
    };
    let chapter_row = move || {
        // Read, not only tracked: a memo nothing reads counts as changed once.
        let _ = chapter_there.get();
        keep_keyboard();
        chapters.with(|(_, c)| {
            if c.iter().all(String::is_empty) {
                return String::new();
            }
            let k = moving.with_untracked(|m| {
                let m = m.as_ref()?;
                m.chapters().iter().position(|(x, _)| Some(*x) == m.chapter)
            });
            select("data-chapter", "Chapter", c, k)
        })
    };
    let place_row = move || {
        let _ = place_there.get();
        keep_keyboard();
        places.with(|(_, p)| {
            // A new file has the one place.
            if p.is_empty() || is_new() {
                return String::new();
            }
            let k = moving.with_untracked(|m| {
                let m = m.as_ref()?;
                m.places()
                    .iter()
                    .position(|(x, _)| Some(x) == m.at.as_ref())
            });
            select("data-place", "Place", &new_item::titled(p), k)
        })
    };
    let stands = crate::effects::memo(move || {
        moving.with(|m| {
            m.as_ref()
                .is_some_and(|m| m.at.as_ref().is_some_and(|at| m.stands(at)))
        })
    });
    let args = move || moving.with(|m| m.as_ref().and_then(Moving::args));
    // The file chosen read again when it changes, and when the item went elsewhere.
    crate::effects::effect(move || {
        s.rev.track();
        ask_places(files);
    });
    let chosen = move |ev: web_sys::Event| {
        let Some(e) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
        else {
            return;
        };
        said.set(String::new());
        let Ok(k) = e.value().parse::<usize>() else {
            return;
        };
        if e.has_attribute("data-file") {
            let Some(now) = moving.get_untracked() else {
                return;
            };
            match files.with_untracked(|f| f.get(k).cloned()) {
                Some(value) => {
                    form_is(Some(now.in_file(&value)));
                    ask_places(files);
                }
                None => {
                    let mut now = now;
                    to_new(&mut now, "");
                    form_is(Some(now));
                    ask_places(files);
                    focus(".move-item [data-new-file]");
                }
            }
            return;
        }
        let chapter = e.has_attribute("data-chapter");
        moving.update(|m| {
            let Some(m) = m else { return };
            m.touched = true;
            if chapter {
                if let Some((c, _)) = m.chapters().get(k) {
                    m.enter(*c);
                }
            } else {
                m.at = m.places().into_iter().nth(k).map(|(at, _)| at);
            }
        });
        // The command that shows now moves the buttons down.
        request_animation_frame(whole);
    };
    let go = move || {
        let Some(mut a) = untrack(args).filter(|_| !busy.get_untracked()) else {
            return;
        };
        if stands.get_untracked() {
            return;
        }
        let ids = ids();
        let hashes: Vec<String> = s.index.with_untracked(|i| {
            (ids.iter().filter_map(|id| Some(i.find(id)?.hash.clone()))).collect()
        });
        // One is gone and the form does not know yet: it is asked for again.
        if hashes.len() < ids.len() {
            return;
        }
        a["expected"] = json!(hashes);
        busy.set(true);
        let sent = many.then(crate::change::sending);
        let mine = FORM.get();
        // Next to an item, that one is looked for. A path typed is a new file's, unless the form
        // says that it is there.
        let to = a["to"].as_str().map(|f| {
            let listed = files.with_untracked(|x| x.iter().any(|x| x == f));
            (f.to_string(), !is_new() || crate::edit::is_there(f, listed))
        });
        let then = move |r: Result<Value, crate::api::ApiError>| {
            busy.try_set(false);
            if let Some(turn) = sent {
                crate::change::sent(turn);
            }
            // Closed, or another item's form meanwhile: that one stays as it is.
            let ours = FORM.get() == mine;
            match r {
                Ok(_) if !ours => {}
                Ok(v) => {
                    form_is(None);
                    if many {
                        AT.set(None);
                        return crate::change::moved(&v);
                    }
                    close_drawer();
                    // What the user has gone on to keeps the keyboard.
                    let to = &v["moved"][0];
                    if let Some(f) = to["file"].as_str().filter(|_| has_keyboard()) {
                        crate::itemize::land(&ids[0], f, to["line"].as_u64());
                    }
                    AT.set(None);
                    if let Some(f) = v["files_empty"][0].as_str() {
                        store().toast(format!("{f} is empty now; it stays"), false);
                    }
                }
                Err(e) if ours => st().1.set(e.message),
                Err(e) => store().toast(e.message, true),
            }
        };
        crate::edit::write_boxed("move", a, to, "Moved".into(), false, false, Box::new(then));
    };
    match ASKED.take() {
        true => focus(FIRST),
        false => keep_keyboard(),
    }
    view! {
        <div class="move-item" class:edit-form=!many data-form=(!many).then_some("move/") role="group" aria-label=move || format!("Move {}", name.get())
            on:change=chosen
            on:input=move |ev| {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok());
                if let Some(e) = e {
                    said.set(String::new());
                    if let Some(mut m) = moving.get_untracked() {
                        to_new(&mut m, &e.value());
                        form_is(Some(m));
                        ask_places(files);
                    }
                }
            }
            on:focusin=move |ev| {
                let e = ev.target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
                let has = |a: &str| e.as_ref().is_some_and(|e| e.has_attribute(a));
                AT.set(Some(match () {
                    () if has("data-file") => ".move-item [data-file]",
                    () if has("data-new-file") => ".move-item [data-new-file]",
                    () if has("data-chapter") => ".move-item [data-chapter]",
                    () if has("data-place") => ".move-item [data-place]",
                    () => ".move-item button.primary",
                }));
            }
            on:keydown=move |ev| {
                if ev.key() == "Escape" && !many { ev.prevent_default(); ev.stop_propagation(); close(); }
                // Enter in the new file's path, the one box of one line, says it is done.
                let done = || !ev.is_composing() && crate::itemize::target_with(&ev, "data-new-file").is_some();
                if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key() || done()) { ev.prevent_default(); go(); }
            }>
            {(!many).then(|| view! { <h4>{format!("Move {}", name.get())}</h4> })}
            <div class="asked" inner_html=file_row></div>
            {part(move || making_new.get().then(|| view! {
                <label class="row"><span class="label">"Its path"</span>
                    <input type="text" data-new-file placeholder="reqs/new.md" prop:value=move || making.get().unwrap_or_default()/></label>
            }))}
            <div class="asked" inner_html=chapter_row></div>
            <div class="asked" inner_html=place_row></div>
            {part(move || {
                let key = |i: &str| s.index.with_untracked(|x| x.find(i).map(|r| r.name())).unwrap_or_else(|| i.to_string());
                let a = args().filter(|_| !stands.get());
                crate::effects::command_view(a.map(|a| command(&a, &key)), true)
            })}
            {part(move || Some(said.get()).filter(|e| !e.is_empty()).map(|e| view! { <p class="error-text" role="alert">{crate::shell::said(&e)}</p> }))}
            <div class="form-actions">
                <button type="button" class="primary" aria-keyshortcuts="Control+Enter" title="Move it (Ctrl+Enter)"
                    aria-busy=move || busy.get().to_string()
                    aria-disabled=move || busy.get().then_some("true")
                    // Pressed, it keeps the keyboard.
                    disabled=move || !busy.get() && (stands.get() || args().is_none())
                    on:click=move |_| go()>{part(move || busy.get().then(crate::icons::spinner))}"Move"</button>
                <button type="button" on:click=move |_| if many { crate::change::close() } else { close() }>"Cancel"</button>
                {many.then(crate::change::note)}
                <span class="muted" role="status">{part(move || if moving.with(|m| m.as_ref().is_some_and(|m| m.before.is_some())) {
                    "Reading the file…".to_string()
                } else if stands.get() {
                    format!("{} {} there already", name.get(), if many { "are" } else { "is" })
                } else if let Some(f) = making.get() {
                    // Refused, the server said whether it is.
                    said.track();
                    let listed = files.with(|x| x.iter().any(|x| x == f.trim()));
                    let there = crate::edit::is_there(f.trim(), listed);
                    match () {
                        () if there => format!("This file is there: {} to its end", if many { "they go" } else { "it goes" }),
                        () if place_there.get() => String::new(),
                        () => format!("Name a Markdown or source file the model lets {} be in", if many { "them" } else { "it" }),
                    }
                } else if !chapter_there.get() {
                    "Choose the chapter first".to_string()
                } else if !place_there.get() {
                    "Choose the place first".to_string()
                } else {
                    String::new()
                })}</span>
            </div>
        </div>
    }
    .into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::place::{self, Heading, Outline, Part, told_apart};

    /// A document of `chapters` (level, text, line, what stands there: `t` text, else an
    /// item of that name); level 0: above the first heading.
    fn doc(file: &str, chapters: &[(usize, &str, usize, &[&str])]) -> Places {
        let heads: Vec<(usize, &str, usize)> = (chapters.iter().filter(|c| c.0 > 0))
            .map(|c| (c.0, c.1, c.2))
            .collect();
        let mut apart = told_apart(&heads).into_iter();
        let part = |n: &&str| match *n {
            "t" => Part::Text,
            n => Part::Item {
                id: format!("id-{n}"),
                name: n.to_string(),
                level: Some(3),
            },
        };
        let chapters = (chapters.iter())
            .map(|c| place::Chapter {
                heading: (c.0 > 0).then(|| Heading {
                    text: c.1.to_string(),
                    level: c.0,
                    line: c.2,
                    whole: String::new(),
                    apart: apart.next().flatten(),
                }),
                code: None,
                parts: c.3.iter().map(part).collect(),
            })
            .collect();
        Places {
            file: file.to_string(),
            outline: Some(Outline {
                file: file.to_string(),
                source: false,
                start: None,
                chapters,
            }),
            ..Default::default()
        }
    }

    fn pump() -> Places {
        doc(
            "reqs/pump.md",
            &[
                (0, "", 0, &[]),
                (1, "Pump", 1, &["t"]),
                (2, "Limits", 5, &["t", "R-1", "R-2"]),
                (3, "Tests", 20, &[]),
                (2, "Faults", 24, &["R-3"]),
                (3, "Tests", 30, &["t"]),
            ],
        )
    }

    fn name(id: &str) -> String {
        id.trim_start_matches("id-").to_string()
    }

    fn words(m: &Moving) -> Vec<String> {
        m.places().into_iter().map(|(_, w)| w).collect()
    }

    fn cmd(m: &Moving) -> Word {
        m.args().map(|a| command(&a, &name)).unwrap_or_default()
    }

    /// <tyr-item id="450eed2e-7dae-4eb4-b66a-203ee4d85627" type="unittest">
    /// Move… opens on the place the item has, said to be there already; its chapters are
    /// the document's headings in order, stepped in by level, equal ones told apart; a
    /// chapter chosen starts on its last place; the places are the core's words in the order
    /// they have down the page, without the item itself, and what is sent is `move`'s, with a line for one of equal headings.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn move_offers_chapters_and_places() {
        let file = "reqs/pump.md";
        let mut m = Moving::open(&["id-R-1".to_string()], file, pump());
        assert_eq!(m.chapter, Some(Some(5)));
        assert!(m.stands(m.at.as_ref().unwrap()));
        let labels: Vec<String> = m.chapters().into_iter().map(|(_, l)| l).collect();
        let step = "\u{a0}\u{a0}\u{a0}";
        assert_eq!(
            labels,
            [
                "Pump".to_string(),
                format!("{step}Limits"),
                format!("{step}{step}Tests (in Limits)"),
                format!("{step}Faults"),
                format!("{step}{step}Tests (in Faults)"),
            ]
        );
        assert_eq!(
            words(&m),
            [
                "first under Limits, above its text",
                "before R-2",
                "under Limits, after R-2",
            ]
        );
        m.enter(Some(24));
        assert_eq!(words(&m), ["before R-3", "under Faults, after R-3"]);
        assert!(!m.stands(m.at.as_ref().unwrap()));
        assert_eq!(cmd(&m), "tyr move R-1 --under Faults");
        m.at = Some(m.places()[0].0.clone());
        assert_eq!(cmd(&m), "tyr move R-1 --before R-3");
        m.enter(Some(30));
        m.at = Some(new_item::under_line(30, true));
        assert_eq!(cmd(&m), "tyr move R-1 --under Tests --first --line 30");
    }

    /// <tyr-item id="4740ed4e-7774-4f0e-a5a8-cd5f817505f7" type="unittest">
    /// Into another file: one with several chapters asks for one first, one with a single
    /// place takes it; a source file offers the place after each of its items, above the code
    /// that has none, and its end, and the code chosen is followed by its name and sent as
    /// it was read.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn move_into_another_file() {
        let from = "reqs/other.md";
        let mut m = Moving::open(&["id-R-9".to_string()], from, pump());
        assert_eq!((m.chapter, &m.at), (None, &None));
        assert!(m.args().is_none() && m.places().is_empty());
        m.enter(Some(20));
        assert_eq!(
            cmd(&m),
            "tyr move R-9 --to reqs/pump.md --under Tests --line 20"
        );
        let plain = doc("reqs/plain.md", &[(0, "", 0, &["t"])]);
        let m = Moving::open(&["id-R-9".to_string()], from, plain);
        assert_eq!(words(&m), ["at the end of plain.md"]);
        assert_eq!(cmd(&m), "tyr move R-9 --to reqs/plain.md");
        let code = |line: usize| {
            let part = |name: &str| Part::Item {
                id: format!("id-{name}"),
                name: name.to_string(),
                level: None,
            };
            let above = |name: &str, line: usize, parts: Vec<Part>| place::Chapter {
                heading: None,
                code: Some(place::Code {
                    name: name.to_string(),
                    from: line,
                    line,
                    text: name.to_string(),
                    twice: false,
                    test: false,
                    inside: false,
                }),
                parts,
            };
            Places {
                file: "src/a.rs".into(),
                outline: Some(Outline {
                    file: "src/a.rs".into(),
                    source: true,
                    start: None,
                    chapters: vec![
                        above("fn a", 3, vec![part("T-1")]),
                        above("fn b", line, Vec::new()),
                        above("fn c", line + 9, vec![part("T-2")]),
                        place::Chapter {
                            heading: None,
                            code: None,
                            parts: Vec::new(),
                        },
                    ],
                }),
                ..Default::default()
            }
        };
        let mut m = Moving::open(&["id-T-2".to_string()], "src/a.rs", code(9));
        assert_eq!(
            words(&m),
            [
                "after T-1",
                "above fn b",
                "above fn c",
                "at the end of a.rs"
            ]
        );
        assert_eq!(m.at, Some(Spot::Line(18)));
        assert!(m.stands(m.at.as_ref().unwrap()));
        // Lines written above it: the code is found again by its name.
        m.at = Some(Spot::Line(9));
        let m = m.follow("src/a.rs", code(12));
        assert_eq!(cmd(&m), "tyr move T-2 --line 12");
        // The move is refused where that line holds other code by now.
        assert_eq!(m.args().unwrap()["expected_line"], "fn b");
    }

    /// <tyr-item id="6d3a0915-27cf-4e84-99ab-e3f5c814a072" type="unittest">
    /// Several items move together: the places are named without them, they stand there
    /// already only when they follow each other in that place, and one command keeps their
    /// order; from several files the file is always named. A new file has one place, its
    /// end.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn several_moved_together() {
        let two = ["id-R-1".to_string(), "id-R-2".to_string()];
        let mut m = Moving::open(&two, "reqs/pump.md", pump());
        assert_eq!(m.chapter, Some(Some(5)));
        assert!(m.stands(m.at.as_ref().unwrap()));
        assert_eq!(
            words(&m),
            [
                "first under Limits, above its text",
                "under Limits, after its text"
            ]
        );
        m.enter(Some(24));
        assert_eq!(cmd(&m), "tyr move R-1 R-2 --under Faults");
        let turned = [two[1].clone(), two[0].clone()];
        let t = Moving::open(&turned, "reqs/pump.md", pump());
        assert!(!t.at.as_ref().is_some_and(|at| t.stands(at)));
        let mut m = Moving::open(&two, "", pump());
        m.enter(Some(24));
        assert_eq!(cmd(&m), "tyr move R-1 R-2 --to reqs/pump.md --under Faults");
        let new = Places {
            file: "reqs/new.md".into(),
            fresh: true,
            ..Default::default()
        };
        let m = Moving::open(&two[..1], "reqs/pump.md", new);
        assert_eq!(cmd(&m), "tyr move R-1 --to reqs/new.md");
        let code = include_str!("moving.rs");
        assert!(code.contains("f.push(NEW_FILE.into())"));
    }

    /// <tyr-item id="4e445371-9bed-419e-b626-443c1bdfdd31" type="unittest">
    /// While the file changes, the chapter chosen is followed by its heading and the place
    /// stays while it is offered; a heading or a place that is gone is chosen again.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn move_follows_the_file() {
        let file = "reqs/pump.md";
        let mut m = Moving::open(&["id-R-1".to_string()], file, pump());
        m.enter(Some(24));
        m.at = Some(Spot::Before("id-R-3".into()));
        let moved = doc(
            file,
            &[
                (0, "", 0, &[]),
                (2, "Faults", 9, &["R-3", "R-2"]),
                (2, "Limits", 20, &["R-1"]),
            ],
        );
        let f = m.follow(file, moved.clone());
        assert_eq!((f.chapter, &f.at), (Some(Some(9)), &m.at));
        let bare = doc(
            file,
            &[
                (0, "", 0, &[]),
                (2, "Faults", 9, &["t"]),
                (2, "Limits", 20, &["R-1"]),
            ],
        );
        let g = f.follow(file, bare);
        assert_eq!((g.chapter, g.at), (Some(Some(9)), None));
        // The path typed for a new file outlasts any change of the project.
        let made = Moving {
            making: Some("reqs/ne".into()),
            ..f.clone()
        };
        let kept = made.follow(file, moved.clone()).making;
        assert_eq!(kept.as_deref(), Some("reqs/ne"));
        // The file missing for a while keeps what is chosen.
        let missing = Places {
            file: file.into(),
            fresh: true,
            ..Default::default()
        };
        assert_eq!(f.follow(file, missing), f);
        // One being read offers nothing, and nothing can be sent.
        let reading = Moving {
            before: Some(Box::new(f.clone())),
            ..f.clone()
        };
        assert!(reading.offers().is_empty());
        let gone = doc(file, &[(0, "", 0, &[]), (2, "Limits", 5, &["R-1"])]);
        let g = f.follow(file, gone);
        assert_eq!((g.chapter, g.at), (None, None));
    }

    /// <tyr-item id="66b4a3ae-bed4-461e-a174-b9d8f9b62c8c" type="unittest">
    /// A file chosen in Move… while the project changes is begun with as it is when it is
    /// read last, whichever of its answers comes first; read once more it is followed. One
    /// that can't be read gives the form before back, also after a second choice. A path
    /// typed for a new file keeps its place whatever is read.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_chosen_is_begun_with_once() {
        let ids = ["id-R-1".to_string()];
        let own = Moving::open(&ids, "reqs/pump.md", pump());
        let valve = |line: usize| {
            let heads: &[(usize, &str, usize, &[&str])] = &[
                (0, "", 0, &[]),
                (1, "Valve", line, &[]),
                (2, "Limits", line + 4, &["V-1"]),
            ];
            doc("reqs/valve.md", heads)
        };
        let chosen = own.in_file("reqs/valve.md");
        assert!(chosen.offers().is_empty() && chosen.args().is_none());
        let read = |m: &Moving, line| m.read(ids.to_vec(), "reqs/pump.md", valve(line));
        // Only the last answer lands; had the one before landed, it is the same.
        let last = read(&chosen, 21);
        assert_eq!(read(&read(&chosen, 1), 21), last);
        assert!(last.before.is_none() && last.touched && !last.offers().is_empty());
        // Begun with: its only chapter is chosen, and in its own file where it stands.
        let one = doc("reqs/valve.md", &[(1, "Valve", 7, &[])]);
        let one = chosen.read(ids.to_vec(), "reqs/pump.md", one);
        assert_eq!((one.chapter, one.at.is_some()), (Some(Some(7)), true));
        let back = chosen.in_file("reqs/pump.md");
        let back = back.read(ids.to_vec(), "reqs/pump.md", pump());
        assert_eq!((back.chapter, &back.at), (own.chapter, &own.at));
        // A place chosen then is followed, not begun with again.
        let mut placed = last.clone();
        placed.enter(Some(25));
        assert_eq!(read(&placed, 31).chapter, Some(Some(35)));
        let twice = chosen.in_file("reqs/tank.md");
        assert_eq!(twice.before.as_deref(), Some(&own));
        let new = Places {
            file: "reqs/new.md".into(),
            fresh: true,
            ..Default::default()
        };
        let mut making = Moving::open(&ids, "reqs/pump.md", new);
        making.making = Some("reqs/new.md".into());
        assert_eq!(read(&making, 1), making);
    }

    /// <tyr-item id="b44e8dc5-1dc0-4fdf-8550-68bf70e7201a" type="unittest">
    /// The open Move… is made another form, sent to another file or closed in one place, which
    /// forgets what was asked for the one before; its places are asked for as one question.
    /// <tyr-link type="verifies" target="16cac55b-3faa-4a41-ae3f-5b41bde2ae2a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn another_move_forgets_the_question() {
        let part = |code: &str, from: &str, to: &str| {
            let i = code.find(from).unwrap();
            code[i..i + code[i..].find(to).unwrap()].to_string()
        };
        let code = include_str!("moving.rs");
        let code = &code[..code.find("\n#[cfg(test)]\nmod tests").unwrap()];
        let is = part(code, "\nfn form_is(", "\n}\n");
        assert!(is.contains("PLACES.with(Latest::forget)") && is.contains("st().0.set(m)"));
        assert_eq!(code.matches(".0.set(").count(), 1);
        // Followed there, and a chapter or place chosen: the file stays.
        assert_eq!(code.matches("moving.set(").count(), 1);
        assert_eq!(code.matches("moving.update(").count(), 1);
        assert!(!part(code, "moving.update(", "\n        });").contains("to_new"));
        assert_eq!(code.matches("new_item::places(").count(), 2);
    }

    /// <tyr-item id="ed1cbb63-dcae-4c16-8590-4fbc90135f03" type="unittest">
    /// The code that shows a moved item waits for its new line before it gives it the
    /// keyboard, and only when the form it was sent from is still the open one and has the
    /// keyboard; the item pane names its file and line from the index.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_moved_item_stays_shown() {
        let new = include_str!("itemize/new_item.rs");
        let settle = &new[new.find("pub fn settle()").unwrap()..];
        let waits = settle.find("e.id() != format!(\"l{l}\")").unwrap();
        assert!(waits < settle.find("keyboard::give(e)").unwrap());
        let code = include_str!("moving.rs");
        let sent = &code[code.find("let to = a[\"to\"]").unwrap()..];
        let other = sent.find("Ok(_) if !ours => {}").unwrap();
        assert!(other < sent.find("filter(|_| has_keyboard())").unwrap());
        assert!(sent.contains("Err(e) if ours => st().1.set(e.message)"));
        let pane = include_str!("shell/inspector.rs");
        let at = &pane[pane.find("let where_ = crate::effects::memo(").unwrap()..];
        assert!(at[..300].contains("(r.file.clone(), r.line as u64)"));
        assert!(include_str!("edit.rs").contains("crate::moving::ask("));
    }

    /// <tyr-item id="5244404a-d148-4e9b-9d4e-a1088fdab61f" type="unittest">
    /// Move… also stands at the item in Document beside Edit, shown as that is, and in Go
    /// to: both open the item pane for the form, which takes the keyboard once drawn.
    /// Closed, the button at the item has the keyboard again, and the drawer opened for the
    /// form goes. A place chosen scrolls the form into view with its buttons.
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn move_from_the_document_and_go_to() {
        let part = |code: &'static str, from: &str, to: &str| {
            let at = &code[code.find(from).unwrap()..];
            &at[..at.find(to).unwrap()]
        };
        let edit = include_str!("edit.rs");
        let button = part(edit, "pub fn move_button(", "\n    }\n");
        assert!(button.contains("edit-item") && button.contains("data-move-here="));
        // Its item is the focused one before the form asks for it.
        let focused = button.find("focus_in_place(").unwrap();
        assert!(focused < button.find("moving::ask_from(").unwrap());
        let document = include_str!("views/document.rs");
        let tools = part(document, "\"margin-tools\"", "</span>");
        assert!(tools.find("ed_here.button(") < tools.find("ed_here.move_button("));
        let palette = include_str!("shell/palette.rs");
        assert!(palette.contains("(\"move\", \"Move the focused item…\")"));
        assert!(palette.contains("\"move\" => crate::moving::ask_focused()"));
        let code = include_str!("moving.rs");
        assert!(part(code, "pub fn ask_from(", "\n}\n").contains("show_inspector()"));
        let close = part(code, "\nfn close() {", "\n}\n");
        assert!(close.contains("OPENER.take()") && close.contains("close_drawer()"));
        // Another item's form is gone before this one asks: it forgets no question later.
        let open = part(code, "\nfn open(", "\n}\n");
        assert!(open.find("form_is(None)").unwrap() < open.find(".ask(").unwrap());
        let read = part(code, "\nfn ask_places(", "\n}\n");
        let chosen = part(code, "let chosen = move", "let go = move");
        assert!(read.contains("request_animation_frame(whole)"));
        assert!(chosen.contains("request_animation_frame(whole)"));
    }
}
