//! Typed words are no commands: which keys on the page run at once, wait or are dropped.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use crate::prelude::*;

/// A letter this soon (ms) after another, different letter is of a word being typed.
const PACE: f64 = 200.0;
/// How long `e` and `R`, which edit and write, wait for a next letter.
const HOLD: u64 = 150;

/// What becomes of a key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Press {
    Run,
    Wait,
    Drop,
}

/// The key before: when it was pressed, and whether it was dropped.
#[derive(Clone, Debug)]
pub struct Last {
    key: String,
    at: f64,
    word: bool,
}

fn one(key: &str) -> Option<char> {
    let mut c = key.chars();
    c.next().filter(|_| c.next().is_none())
}

fn letter(key: &str) -> bool {
    one(key).is_some_and(char::is_alphabetic)
}

fn steps(key: &str) -> bool {
    matches!(key, "j" | "k")
}

/// What `key`, pressed at `now` (ms), does after `last`.
pub fn press(key: &str, now: f64, last: Option<&Last>) -> Press {
    let last = last.filter(|l| now - l.at <= PACE);
    // A word goes on at its pace, through its spaces and digits too.
    let on = last.is_some_and(|l| l.word && one(key).is_some());
    // `j` and `k` step, at any speed: only after a waiting `e` are they of a word.
    let next = last.is_some_and(|l| {
        let steps = steps(&l.key) || (steps(key) && l.key != "e");
        letter(&l.key) && letter(key) && l.key != key && !steps
    });
    match key {
        _ if on || next => Press::Drop,
        "e" | "R" | "U" => Press::Wait,
        _ => Press::Run,
    }
}

/// What becomes of the key that waits when another is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Held {
    /// It goes on waiting: the same key again.
    Stays,
    Runs,
    Goes,
}

fn held(waiting: &str, key: &str, press: Press) -> Held {
    match (waiting, key) {
        (w, k) if w == k => Held::Stays,
        (_, "Escape") => Held::Goes,
        // Marked, or taken back, then on to the next at once.
        ("R" | "U", _) if press != Press::Drop => Held::Runs,
        _ => Held::Goes,
    }
}

struct Waiting {
    key: String,
    timer: Option<TimeoutHandle>,
    /// What it does, on what was shown when it was pressed.
    run: Callback<()>,
}

thread_local! {
    static LAST: RefCell<Option<Last>> = const { RefCell::new(None) };
    static WAITING: RefCell<Option<Waiting>> = const { RefCell::new(None) };
    static TOLD: Cell<bool> = const { Cell::new(false) };
}

/// A key pressed on the page, no form around it. `act` gives what `e`, `R` and `U` do here, once
/// they waited. Whether the key is done with.
pub fn take(e: &web_sys::KeyboardEvent, act: impl Fn(&str) -> Callback<()>) -> bool {
    let key = e.key();
    if matches!(key.as_str(), "Shift" | "AltGraph" | "CapsLock") || e.repeat() {
        return false;
    }
    if e.ctrl_key() || e.meta_key() || e.alt_key() {
        forget();
        return false;
    }
    let now = js_sys::Date::now();
    let does = LAST.with_borrow(|l| press(&key, now, l.as_ref()));
    LAST.set(Some(Last {
        key: key.clone(),
        at: now,
        word: does == Press::Drop,
    }));
    let before = WAITING.with_borrow(|w| w.as_ref().map(|w| held(&w.key, &key, does)));
    match before {
        Some(Held::Stays) => return true,
        Some(Held::Runs) => run(),
        Some(Held::Goes) => forget(),
        None => {}
    }
    match does {
        Press::Run => return false,
        Press::Wait => {
            let timer = set_timeout_with_handle(run, Duration::from_millis(HOLD)).ok();
            let run = act(&key);
            WAITING.set(Some(Waiting { key, timer, run }));
        }
        Press::Drop if !TOLD.replace(true) => {
            crate::state::store().toast("Typed letters are keys here: ? lists them", false);
        }
        Press::Drop => {}
    }
    true
}

fn run() {
    if let Some(w) = WAITING.take() {
        w.timer.inspect(TimeoutHandle::clear);
        w.run.run(());
    }
}

/// What waits is not run: the mouse was pressed, or the keyboard went into a form.
pub fn forget() {
    if let Some(w) = WAITING.take() {
        w.timer.inspect(TimeoutHandle::clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What becomes of `keys`, `pace` ms apart: `.` run, `w` wait, `x` drop; the ones that
    /// waited and then ran in the second.
    fn typed(keys: &[&str], pace: f64) -> (String, Vec<String>) {
        let (mut last, mut said) = (None, String::new());
        let (mut waits, mut ran) = (None::<(String, f64)>, Vec::new());
        for (k, key) in keys.iter().enumerate() {
            let now = 1000.0 + pace * k as f64;
            if let Some((w, at)) = waits.take() {
                match now - at >= HOLD as f64 {
                    true => ran.push(w),
                    false => waits = Some((w, at)),
                }
            }
            let does = press(key, now, last.as_ref());
            if let Some((w, at)) = waits.take() {
                match held(&w, key, does) {
                    Held::Stays => waits = Some((w, at)),
                    Held::Runs => ran.push(w),
                    Held::Goes => {}
                }
            }
            if does == Press::Wait && waits.is_none() {
                waits = Some((key.to_string(), now));
            }
            said.push(match does {
                Press::Run => '.',
                Press::Wait => 'w',
                Press::Drop => 'x',
            });
            last = Some(Last {
                key: key.to_string(),
                at: now,
                word: does == Press::Drop,
            });
        }
        ran.extend(waits.map(|(w, _)| w));
        (said, ran)
    }

    fn word(w: &str, pace: f64) -> (String, Vec<String>) {
        let keys: Vec<String> = w.chars().map(String::from).collect();
        typed(&keys.iter().map(String::as_str).collect::<Vec<_>>(), pace)
    }

    /// <tyr-item id="12c0e8b6-2367-45be-8cd5-f35073eb2df6" type="unittest">
    /// A word typed on the page opens no editor and marks nothing: its letters after the
    /// first are dropped, `e`, `R` and `U` wait for a next letter. Alone they run; so do `j`, `k`,
    /// digits, arrows and the same key again at any speed.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_typed_word_is_no_command() {
        let ran = |r: &[&str]| r.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(word("Relay", 90.0), ("wxxxx".into(), ran(&[])));
        assert_eq!(word("type", 90.0), (".xxx".into(), ran(&[])));
        assert_eq!(word("element 3 to", 90.0).1, ran(&[]));
        assert_eq!(word("element 3 to", 90.0).0, "wxxxxxxxxxxx");
        assert_eq!(word("ejk", 90.0), ("wxx".into(), ran(&[])));
        assert_eq!(word("e", 0.0), ("w".into(), ran(&["e"])));
        assert_eq!(word("R", 0.0), ("w".into(), ran(&["R"])));
        assert_eq!(word("jje", 30.0), ("..w".into(), ran(&["e"])));
        assert_eq!(word("jkjk", 30.0), ("....".into(), ran(&[])));
        assert_eq!(word("3f", 30.0), ("..".into(), ran(&[])));
        assert_eq!(word("5R", 30.0), (".w".into(), ran(&["R"])));
        assert_eq!(word("Rj", 30.0), ("w.".into(), ran(&["R"])));
        // Pressed twice at once it is done once: the next link has not been read.
        assert_eq!(word("RR", 90.0), ("ww".into(), ran(&["R"])));
        assert_eq!(word("RR", 300.0), ("ww".into(), ran(&["R", "R"])));
        // `U` as `R`.
        assert_eq!(word("Under", 90.0), ("wxxxx".into(), ran(&[])));
        assert_eq!(word("UU", 90.0), ("ww".into(), ran(&["U"])));
        assert_eq!(word("Uj", 30.0), ("w.".into(), ran(&["U"])));
        assert_eq!(word("RU", 300.0), ("ww".into(), ran(&["R", "U"])));
        assert_eq!(word("ti", 199.0).0, ".x");
        assert_eq!(word("ti", 201.0).0, "..");
        let keys = typed(&["R", "ArrowDown", "t", "ArrowDown", "e", "Escape"], 30.0);
        assert_eq!(keys, ("w...w.".into(), ran(&["R"])));
    }
}
