//! What is being written and not saved yet, of every form: kept in the browser with each
//! key, until it is saved or cancelled, so that a reload, another document or another view
//! takes nothing typed away. Each window keeps its own ([`window`]), of every form. (The files
//! of a run and what a split did are no drafts: they are the tab's alone already, in the
//! session's storage.) One not touched for [`KEEP_DAYS`] days goes when the page is opened;
//! where the browser keeps nothing (blocked, full), a draft lives with the page and that is
//! said once.

mod window;

use std::cell::{Cell, RefCell};

use crate::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;
use window::{Shelf, Window};

/// How long a draft nobody goes on with is kept.
pub const KEEP_DAYS: f64 = 30.0;

const PREFIX: &str = "tyr-draft:";
/// What the keys of a document's text and of new items start with, in a project.
pub const PROSE: &str = "prose/";
pub const NEW: &str = "new/";
/// Of the chapters being moved.
pub const CHAPTER: &str = "chapter/";

/// What a draft is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Of {
    /// An item's text, by the item's id.
    Text(String),
    /// A Markdown field in the text editor.
    Field(String, String),
    /// The field form of an item, or of a document by its path.
    Fields(String),
    /// Add link of an item.
    Link(String),
    /// Change the items chosen in Search.
    Many,
    /// Text between items: a name of its own ([`name`]), and the document.
    Prose(String, String),
    /// `tyr-model.yaml`.
    Model,
    /// A new item: a name of its own ([`name`]).
    New(String),
    /// A chapter being moved: a name of its own ([`name`]).
    Chapter(String),
    /// The form that splits an item, by its id.
    Split(String),
}

impl Of {
    /// Its key within a project. Of a text and a field as before there were others, so that
    /// a draft already in the browser is found; an id holds no `/`.
    pub fn key(&self) -> String {
        match self {
            Of::Text(id) => id.clone(),
            Of::Field(id, f) => format!("{id}:{f}"),
            Of::Fields(id) => format!("fields/{id}"),
            Of::Link(id) => format!("link/{id}"),
            Of::Many => "many/".into(),
            Of::Prose(n, file) => format!("{PROSE}{n}/{file}"),
            Of::Model => "model/".into(),
            Of::New(n) => format!("{NEW}{n}"),
            Of::Chapter(n) => format!("{CHAPTER}{n}"),
            Of::Split(id) => format!("split/{id}"),
        }
    }

    /// What the draft of `key` is of; `None` for a key of another tyr's.
    pub fn of_key(key: &str) -> Option<Of> {
        let Some((kind, rest)) = key.split_once('/') else {
            return Some(match key.split_once(':') {
                Some((id, f)) => Of::Field(id.into(), f.into()),
                None => Of::Text(key.into()),
            });
        };
        Some(match kind {
            "fields" => Of::Fields(rest.into()),
            "link" => Of::Link(rest.into()),
            "many" => Of::Many,
            "prose" => {
                let (n, file) = rest.split_once('/')?;
                Of::Prose(n.into(), file.into())
            }
            "model" => Of::Model,
            "new" => Of::New(rest.into()),
            "chapter" => Of::Chapter(rest.into()),
            "split" => Of::Split(rest.into()),
            _ => return None,
        })
    }
}

/// A draft: what it started from (the item's or file's hash, or more where a form needs it)
/// and what was typed (a form's answers as JSON).
#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub base: String,
    pub text: String,
}

fn written(d: &Draft, at: f64) -> String {
    json!({"base": d.base, "text": d.text, "at": at}).to_string()
}

fn read(v: &str) -> Option<Draft> {
    let v: Value = serde_json::from_str(v).ok()?;
    let s = |k: &str| v[k].as_str().map(str::to_string);
    Some(Draft {
        base: s("base")?,
        text: s("text")?,
    })
}

/// What to do at `now` with a draft as written, when the page is opened.
#[derive(Debug, PartialEq)]
enum Age {
    Keep,
    Drop,
    /// Without a time (an older tyr's): its time counts from now.
    Stamp(String),
}

fn age(v: &str, now: f64) -> Age {
    let at = serde_json::from_str::<Value>(v).ok();
    match (at.and_then(|v| v["at"].as_f64()), read(v)) {
        (Some(at), _) if now - at > KEEP_DAYS * 86_400_000.0 => Age::Drop,
        (None, Some(d)) => Age::Stamp(written(&d, now)),
        _ => Age::Keep,
    }
}

/// What the browser keeps for all windows, or (`TAB`) for this one.
struct Browser<const TAB: bool>;

impl<const TAB: bool> Browser<TAB> {
    fn storage(&self) -> Option<web_sys::Storage> {
        let w = web_sys::window()?;
        if TAB {
            w.session_storage().ok()?
        } else {
            w.local_storage().ok()?
        }
    }
}

impl<const TAB: bool> Shelf for Browser<TAB> {
    fn get(&self, key: &str) -> Option<String> {
        self.storage()?.get_item(key).ok()?
    }

    fn set(&self, key: &str, value: &str) -> bool {
        self.storage()
            .is_some_and(|s| s.set_item(key, value).is_ok())
    }

    fn remove(&self, key: &str) {
        if let Some(s) = self.storage() {
            let _ = s.remove_item(key);
        }
    }

    fn keys(&self) -> Vec<String> {
        let Some(s) = self.storage() else {
            return Vec::new();
        };
        let n = s.length().unwrap_or(0);
        (0..n).filter_map(|k| s.key(k).ok()?).collect()
    }
}

thread_local! {
    /// Moves when a draft is begun or gone, here or in another window.
    static MOVED: ArcRwSignal<u32> = ArcRwSignal::new(0);
    static HERE: RefCell<Window> = RefCell::new(Window::new(
        Box::new(Browser::<false>),
        Box::new(Browser::<true>),
        Box::new(|| window::name(js_sys::Date::now(), js_sys::Math::random())),
    ));
    static SAID: Cell<bool> = const { Cell::new(false) };
    static SAID_TWO: Cell<bool> = const { Cell::new(false) };
}

/// The window's drafts; nothing that `f` calls asks for them again.
fn here<T>(f: impl FnOnce(&mut Window) -> T) -> T {
    HERE.with(|h| f(&mut h.borrow_mut()))
}

fn full_key(project: &str, of: &Of) -> String {
    format!("{PREFIX}{project}:{}", of.key())
}

fn moved() {
    MOVED.with(|m| m.update(|n| *n += 1));
}

/// Run the reader again when a draft is begun or gone.
pub fn follow() {
    MOVED.with(ArcRwSignal::track);
}

/// The draft that the form of `of` opens with, if any: this window's, else another's.
pub fn load(project: &str, of: &Of) -> Option<Draft> {
    here(|w| w.load(&full_key(project, of)))
}

/// The draft of `of` that this window goes on with: what is typed, or shown, here.
pub fn mine(project: &str, of: &Of) -> Option<Draft> {
    here(|w| w.mine(&full_key(project, of)).cloned())
}

/// The draft of `of`, to go on with here ([`load`]).
pub fn open(project: &str, of: &Of) -> Option<Draft> {
    here(|w| w.open(&full_key(project, of)))
}

/// Whether the draft at `place` is this window's ([`Left::mine`]).
pub fn is_mine(place: &str) -> bool {
    here(|w| w.has(place))
}

/// The draft at `place`, to be copied.
pub fn at(place: &str) -> Option<Draft> {
    here(|w| w.at(place))
}

/// The draft at `place` is the one its form opens with here; the one it had stays.
pub fn take(place: &str) -> Option<Draft> {
    let d = here(|w| w.take(place));
    moved();
    d
}

/// Keep what is typed.
pub fn keep(project: &str, of: &Of, base: &str, text: &str) {
    let d = Draft {
        base: base.to_string(),
        text: text.to_string(),
    };
    let r = here(|w| w.keep(&full_key(project, of), d, js_sys::Date::now()));
    if !r.kept && !SAID.with(|s| s.replace(true)) {
        crate::state::store().toast(
            "What you type can't be kept in this browser: save it before you reload or close this page",
            true,
        );
    }
    if r.moved {
        moved();
    }
}

/// Cancelled, written, or as it was before anything was typed. What was typed in another
/// window stays.
pub fn drop(project: &str, of: &Of) {
    if here(|w| w.drop(&full_key(project, of))) {
        moved();
    }
}

/// Saved as `sent`, the draft ([`mine`]) when the save began: gone, unless more was typed
/// since.
pub fn saved(project: &str, of: &Of, sent: Option<&Draft>) {
    if mine(project, of).as_ref() == sent {
        drop(project, of);
    }
}

/// The draft at `place` goes, wherever it was typed: the user said so of the draft itself.
pub fn discard(place: &str) {
    if here(|w| w.discard(place)) {
        moved();
    }
}

/// A draft in the browser.
#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    /// Its key without the kind asked for, and where it is, for [`take`] and [`discard`].
    pub key: String,
    pub place: String,
    /// This window's form has it, or had it before a reload.
    pub mine: bool,
    pub draft: Draft,
}

/// The drafts of `project` whose keys start with `kind` ([`PROSE`], [`NEW`], [`CHAPTER`]), in
/// the order they were begun, those of this window first.
pub fn all(project: &str, kind: &str) -> Vec<Left> {
    let start = format!("{PREFIX}{project}:{kind}");
    let mut out: Vec<Left> = here(|w| {
        (w.places(&start).into_iter())
            .filter_map(|place| {
                Some(Left {
                    key: window::parts(&place).0[start.len()..].to_string(),
                    mine: w.has(&place),
                    draft: read(&w.raw(&place)?)?,
                    place,
                })
            })
            .collect()
    });
    crate::sort::by_key(&mut out, |l| !l.mine);
    out
}

/// A name for a draft that has none from what it is of: when it was begun, so that they
/// sort by it.
pub fn name() -> String {
    format!("{:013}", js_sys::Date::now())
}

/// Whether the form of the draft `key` is on the page.
fn shown(key: &str) -> bool {
    let Some((project, key)) = key[PREFIX.len()..].split_once(':') else {
        return false;
    };
    if crate::state::store().project() != project {
        return false;
    }
    let form = crate::keyboard::marked("data-form", key);
    let page = web_sys::window().and_then(|w| w.document());
    page.is_some_and(|d| matches!(d.query_selector(&form), Ok(Some(_))))
}

/// Another window wrote or took away the draft at `place` (`None`: any).
fn heard(place: Option<&str>, wrote: bool) {
    let again = here(|w| w.heard(place, &shown, js_sys::Date::now()));
    let other = |p| here(|w| !w.has(p)) && shown(window::parts(p).0);
    if (again || wrote && place.is_some_and(other)) && !SAID_TWO.with(|s| s.replace(true)) {
        crate::state::store().toast(
            "Another window has this open too: each keeps what is typed in it",
            false,
        );
    }
    if again {
        moved();
    }
}

/// The page is opened: old drafts go, and those of other windows are followed.
pub fn start() {
    let now = js_sys::Date::now();
    let shelf = Browser::<false>;
    for key in shelf.keys().iter().filter(|k| k.starts_with(PREFIX)) {
        match shelf.get(key).map(|v| age(&v, now)) {
            Some(Age::Drop) => shelf.remove(key),
            Some(Age::Stamp(v)) => {
                shelf.set(key, &v);
            }
            _ => {}
        }
    }
    here(|w| w.tidy());
    let on = |what: &str, f: Box<dyn Fn(web_sys::StorageEvent)>| {
        let f = wasm_bindgen::closure::Closure::wrap(f).into_js_value();
        if let Some(w) = web_sys::window() {
            let _ = w.add_event_listener_with_callback(what, f.unchecked_ref());
        }
    };
    on(
        "storage",
        Box::new(|e| {
            let key = e.key();
            if !key.as_ref().is_none_or(|k| k.starts_with(PREFIX)) {
                return;
            }
            heard(key.as_deref(), e.new_value().is_some());
            // Typed on there: only begun and gone ones matter to who follows.
            if e.old_value().is_none() || e.new_value().is_none() {
                moved();
            }
        }),
    );
    // Closed or loaded again before the last of that was heard.
    on("pagehide", Box::new(|_| heard(None, false)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="7db4c8a3-6b9c-446f-b1b0-1418e0201cc6" type="unittest">
    /// Every form keeps its draft under a key of its own; an item's text and a field keep
    /// the keys and the shape of older versions, so that a draft in the browser is found.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn drafts_have_keys_of_their_own() {
        let id = || "8b8e724f".to_string();
        let of = [
            Of::Text(id()),
            Of::Field(id(), "note".into()),
            Of::Fields(id()),
            Of::Link(id()),
            Of::Many,
            Of::Prose("7".into(), "d/a.md".into()),
            Of::Model,
            Of::New("7".into()),
            Of::Chapter("7".into()),
            Of::Split(id()),
        ];
        let keys: Vec<String> = of.iter().map(|o| full_key("demo/pump", o)).collect();
        assert_eq!(keys[0], "tyr-draft:demo/pump:8b8e724f");
        assert_eq!(keys[1], "tyr-draft:demo/pump:8b8e724f:note");
        assert_eq!(keys[5], "tyr-draft:demo/pump:prose/7/d/a.md");
        let one: std::collections::BTreeSet<&String> = keys.iter().collect();
        assert_eq!(one.len(), keys.len());
        // And the key says what it is of.
        for of in &of {
            assert_eq!(Of::of_key(&of.key()).as_ref(), Some(of));
        }
        assert_eq!(Of::of_key("other/1"), None);
        let d = Draft {
            base: "h".into(),
            text: "a \"b\"\n".into(),
        };
        assert_eq!(read(&written(&d, 5.0)), Some(d.clone()));
        let old = json!({"base": "h", "text": "a \"b\"\n"}).to_string();
        assert_eq!(read(&old), Some(d));
    }

    /// <tyr-item id="eecea55a-5fe4-4340-ad43-a0c5c99e3a37" type="unittest">
    /// A draft nobody goes on with goes after 30 days, when the page is opened, not
    /// before; one of an older version, without a time, is counted from then.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn old_drafts_go() {
        let day = 86_400_000.0;
        let d = Draft {
            base: String::new(),
            text: "x".into(),
        };
        assert_eq!(age(&written(&d, day), day * 30.9), Age::Keep);
        assert_eq!(age(&written(&d, day), day * 31.1), Age::Drop);
        // A clock set back drops nothing.
        assert_eq!(age(&written(&d, day * 99.0), day), Age::Keep);
        let old = json!({"base": "", "text": "x"}).to_string();
        assert_eq!(age(&old, day), Age::Stamp(written(&d, day)));
        assert!(include_str!("main.rs").contains("drafts::start();"));
    }
}
