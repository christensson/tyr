//! What is being written and not saved yet, of every form: kept in the browser with each
//! key, until it is saved or cancelled, so that a reload, another document or another view
//! takes nothing typed away. One not touched for [`KEEP_DAYS`] days goes when the page is
//! opened; where the browser keeps nothing (blocked, full), a draft lives with the page and
//! that is said once.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use crate::prelude::*;
use serde_json::{Value, json};
use wasm_bindgen::JsCast;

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

thread_local! {
    /// Moves when a draft is begun or gone, here or in another window.
    static MOVED: ArcRwSignal<u32> = ArcRwSignal::new(0);
    /// What the browser did not take.
    static HERE: RefCell<BTreeMap<String, String>> = const { RefCell::new(BTreeMap::new()) };
    static SAID: Cell<bool> = const { Cell::new(false) };
    /// Those written or gone on with in this window: only these are its to drop.
    static OWN: RefCell<BTreeSet<String>> = const { RefCell::new(BTreeSet::new()) };
}

fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

fn full_key(project: &str, of: &Of) -> String {
    format!("{PREFIX}{project}:{}", of.key())
}

fn raw(key: &str) -> Option<String> {
    (HERE.with(|h| h.borrow().get(key).cloned())).or_else(|| storage()?.get_item(key).ok()?)
}

fn moved() {
    MOVED.with(|m| m.update(|n| *n += 1));
}

/// Run the reader again when a draft is begun or gone.
pub fn follow() {
    MOVED.with(ArcRwSignal::track);
}

/// The draft of `of`, if any.
pub fn load(project: &str, of: &Of) -> Option<Draft> {
    read(&raw(&full_key(project, of))?)
}

/// The draft of `of`, to go on with here.
pub fn open(project: &str, of: &Of) -> Option<Draft> {
    let d = load(project, of)?;
    OWN.with(|o| o.borrow_mut().insert(full_key(project, of)));
    Some(d)
}

/// Keep what is typed.
pub fn keep(project: &str, of: &Of, base: &str, text: &str) {
    let key = full_key(project, of);
    let begun = raw(&key).is_none();
    let d = Draft {
        base: base.to_string(),
        text: text.to_string(),
    };
    let v = written(&d, js_sys::Date::now());
    if storage().is_some_and(|s| s.set_item(&key, &v).is_ok()) {
        HERE.with(|h| h.borrow_mut().remove(&key));
    } else {
        // An older state of it there would come back in place of this one.
        if let Some(s) = storage() {
            let _ = s.remove_item(&key);
        }
        HERE.with(|h| h.borrow_mut().insert(key, v));
        if !SAID.with(|s| s.replace(true)) {
            crate::state::store().toast(
                "What you type can't be kept in this browser: save it before you reload or close this page",
                true,
            );
        }
    }
    OWN.with(|o| o.borrow_mut().insert(full_key(project, of)));
    if begun {
        moved();
    }
}

/// Cancelled, or as it was before anything was typed. A draft typed in another window
/// meanwhile, which this one never showed, stays.
pub fn drop(project: &str, of: &Of) {
    let key = full_key(project, of);
    if OWN.with(|o| o.borrow_mut().remove(&key)) {
        discard(project, of);
    }
}

/// Saved as `sent`, the draft when the save began: gone, unless more was typed since.
pub fn saved(project: &str, of: &Of, sent: Option<&Draft>) {
    if load(project, of).as_ref() == sent {
        discard(project, of);
    }
}

/// The draft goes, wherever it was typed: the user said so of the draft itself.
pub fn discard(project: &str, of: &Of) {
    let key = full_key(project, of);
    if raw(&key).is_none() {
        return;
    }
    HERE.with(|h| h.borrow_mut().remove(&key));
    if let Some(s) = storage() {
        let _ = s.remove_item(&key);
    }
    moved();
}

/// The drafts of `project` whose keys start with `kind` ([`PROSE`], [`NEW`], [`CHAPTER`]), in the order
/// they were begun: the rest of the key, and the draft.
pub fn all(project: &str, kind: &str) -> Vec<(String, Draft)> {
    let start = format!("{PREFIX}{project}:{kind}");
    let mut out: BTreeMap<String, Draft> = BTreeMap::new();
    for key in keys() {
        if let Some(rest) = key.strip_prefix(&start)
            && let Some(d) = raw(&key).and_then(|v| read(&v))
        {
            out.insert(rest.to_string(), d);
        }
    }
    out.into_iter().collect()
}

fn keys() -> Vec<String> {
    let mut out: Vec<String> = HERE.with(|h| h.borrow().keys().cloned().collect());
    if let Some(s) = storage() {
        let n = s.length().unwrap_or(0);
        out.extend((0..n).filter_map(|k| s.key(k).ok()?));
    }
    out.retain(|k| k.starts_with(PREFIX));
    out
}

/// A name for a draft that has none from what it is of: when it was begun, so that they
/// sort by it.
pub fn name() -> String {
    format!("{:013}", js_sys::Date::now())
}

/// The page is opened: old drafts go, and those of other windows are followed.
pub fn start() {
    if let Some(s) = storage() {
        let now = js_sys::Date::now();
        for key in keys() {
            match raw(&key).map(|v| age(&v, now)) {
                Some(Age::Drop) => {
                    let _ = s.remove_item(&key);
                }
                Some(Age::Stamp(v)) => {
                    let _ = s.set_item(&key, &v);
                }
                _ => {}
            }
        }
    }
    let heard = wasm_bindgen::closure::Closure::<dyn Fn(web_sys::StorageEvent)>::new(
        |e: web_sys::StorageEvent| {
            let ours = e.key().is_none_or(|k| k.starts_with(PREFIX));
            // Typed on there: only begun and gone ones matter here.
            if ours && (e.old_value().is_none() || e.new_value().is_none()) {
                moved();
            }
        },
    );
    if let Some(w) = web_sys::window() {
        let _ =
            w.add_event_listener_with_callback("storage", heard.into_js_value().unchecked_ref());
    }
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
