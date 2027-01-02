//! The drafts as one browser window has them. All windows of a browser share what it keeps, so
//! each draft has a place of its own there, its form's key and a name (`KEY~NAME`), that only
//! one window writes to. What another window had is read where it stands; the first letter
//! typed takes it over: written to a place of this window's, and gone from there. A window
//! whose draft goes so, while its form is on the page, writes it again. An older tyr's has the
//! key alone. The window remembers its places over a reload, also when it is duplicated: then
//! two remember one, and the first to type takes it over as from any other.

use std::cell::RefCell;
use std::collections::BTreeMap;

use super::{Draft, read, written};

/// What a browser keeps: for all windows, or for one.
pub(super) trait Shelf {
    fn get(&self, key: &str) -> Option<String>;
    /// Whether it was kept.
    fn set(&self, key: &str, value: &str) -> bool;
    fn remove(&self, key: &str);
    fn keys(&self) -> Vec<String>;
}

/// The draft a form of this window goes on with.
struct Held {
    place: String,
    /// As it was read or written last.
    draft: Draft,
    /// Typed in this window, now or before a reload.
    own: bool,
    /// Written to its place by this page.
    written: bool,
}

pub(super) struct Window {
    shared: Box<dyn Shelf>,
    /// What survives a reload of this window alone: the place of each form's draft.
    tab: Box<dyn Shelf>,
    held: BTreeMap<String, Held>,
    /// What the browser did not take.
    here: BTreeMap<String, String>,
    /// Every place there is, in order: read again after each write here or elsewhere, since
    /// a document asks it for each of its items.
    all: RefCell<Option<Vec<String>>>,
    /// A name for a place, never given twice.
    name: Box<dyn Fn() -> String>,
}

/// What became of a write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wrote {
    /// The draft is at another place than before, or began.
    pub moved: bool,
    /// The browser keeps it.
    pub kept: bool,
}

const AT: &str = "tyr-draft-at:";
/// The length of a place's name, and of the time it starts with.
const NAME: usize = 20;
const TIME: usize = 13;

/// A place's name, from when it is made and a number under 1.
pub(super) fn name(now: f64, random: f64) -> String {
    format!("{now:0TIME$}{:07}", (random * 1e7) as u32)
}

/// A place as the key of its form and its name; `None`: an older tyr's.
pub(super) fn parts(place: &str) -> (&str, Option<&str>) {
    let named = |n: &str| n.len() == NAME && n.bytes().all(|b| b.is_ascii_digit());
    match place.rsplit_once('~').filter(|(_, n)| named(n)) {
        Some((key, name)) => (key, Some(name)),
        None => (place, None),
    }
}

impl Window {
    pub fn new(
        shared: Box<dyn Shelf>,
        tab: Box<dyn Shelf>,
        name: Box<dyn Fn() -> String>,
    ) -> Window {
        Window {
            shared,
            tab,
            held: BTreeMap::new(),
            here: BTreeMap::new(),
            all: RefCell::new(None),
            name,
        }
    }

    pub fn raw(&self, place: &str) -> Option<String> {
        (self.here.get(place).cloned()).or_else(|| self.shared.get(place))
    }

    pub fn at(&self, place: &str) -> Option<Draft> {
        read(&self.raw(place)?)
    }

    /// Every place that starts with `start`, in order.
    pub fn places(&self, start: &str) -> Vec<String> {
        let mut all = self.all.borrow_mut();
        let all = all.get_or_insert_with(|| {
            let mut all = self.shared.keys();
            all.retain(|k| k.starts_with(super::PREFIX));
            all.extend(self.here.keys().cloned());
            crate::sort::plain(&mut all);
            all.dedup();
            all
        });
        let from = all.partition_point(|k| k.as_str() < start);
        (all[from..].iter().take_while(|k| k.starts_with(start)))
            .cloned()
            .collect()
    }

    /// Where the draft is that the form of `key` opens with: this window's, else an older
    /// tyr's, else the one typed in longest ago.
    pub fn place(&self, key: &str) -> Option<String> {
        let mine = (self.held.get(key).map(|h| h.place.clone())).or_else(|| self.before(key));
        if let Some(p) = mine.filter(|p| self.at(p).is_some()) {
            return Some(p);
        }
        let when = |p: &String| {
            let v = self.raw(p).and_then(|v| serde_json::from_str(&v).ok());
            v.and_then(|v: serde_json::Value| v["at"].as_f64())
                .unwrap_or(0.0)
        };
        (self.places(key).into_iter())
            .filter(|p| parts(p).0 == key && self.at(p).is_some())
            .min_by(|a, b| {
                let of = |p: &String| (parts(p).1.is_some(), when(p));
                let (a, b) = (of(a), of(b));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
            })
    }

    /// Where this window had it before it was loaded again.
    fn before(&self, key: &str) -> Option<String> {
        let place = self.tab.get(&format!("{AT}{key}"))?;
        (parts(&place).0 == key).then_some(place)
    }

    /// The draft that the form of `key` would open with.
    pub fn load(&self, key: &str) -> Option<Draft> {
        self.at(&self.place(key)?)
    }

    /// The draft the form of `key` goes on with here.
    pub fn mine(&self, key: &str) -> Option<&Draft> {
        self.held.get(key).map(|h| &h.draft)
    }

    /// Whether the draft at `place` is the one its form has here, or had before a reload.
    pub fn has(&self, place: &str) -> bool {
        let key = parts(place).0;
        match self.held.get(key) {
            Some(h) => h.place == place,
            None => self.before(key).as_deref() == Some(place),
        }
    }

    /// The draft at `place`, for its form to open with. It stays there until something is typed.
    pub fn take(&mut self, place: &str) -> Option<Draft> {
        let draft = self.at(place)?;
        let key = parts(place).0;
        if self
            .held
            .get(key)
            .is_some_and(|h| h.place == place && h.draft == draft)
        {
            return Some(draft);
        }
        let held = Held {
            place: place.to_string(),
            draft: draft.clone(),
            own: self.before(key).as_deref() == Some(place),
            written: false,
        };
        self.held.insert(key.to_string(), held);
        Some(draft)
    }

    pub fn open(&mut self, key: &str) -> Option<Draft> {
        match self.place(key) {
            Some(p) => self.take(&p),
            None => {
                self.held.remove(key);
                None
            }
        }
    }

    /// Keep what is typed in the form of `key`, at `now`.
    pub fn keep(&mut self, key: &str, draft: Draft, now: f64) -> Wrote {
        let held = self.held.get(key);
        if held.is_some_and(|h| h.draft == draft && self.raw(&h.place).is_some()) {
            // As it stands there: nothing was typed.
            return Wrote {
                moved: false,
                kept: true,
            };
        }
        let own = (held.filter(|h| h.written)).map(|h| h.place.clone());
        let from = (held.filter(|h| !h.written)).map(|h| (h.place.clone(), h.draft.clone()));
        let place = own.unwrap_or_else(|| format!("{key}~{}", (self.name)()));
        let begun = self.raw(&place).is_none();
        let text = written(&draft, now);
        let mut kept = self.write(&place, &text);
        // Taken over, unless something else was typed there meanwhile.
        if let Some((from, was)) = from
            && self.at(&from) == Some(was)
        {
            self.remove(&from);
            // There was no room for both.
            kept = kept || self.write(&place, &text);
        }
        self.tab.set(&format!("{AT}{key}"), &place);
        let held = Held {
            place,
            draft,
            own: true,
            written: true,
        };
        self.held.insert(key.to_string(), held);
        Wrote { moved: begun, kept }
    }

    fn write(&mut self, place: &str, value: &str) -> bool {
        self.all.take();
        // An older state of it would come back in place of one the browser does not take.
        let set = self.shared.set(place, value) || {
            self.shared.remove(place);
            self.shared.set(place, value)
        };
        match set {
            true => self.here.remove(place),
            false => self.here.insert(place.to_string(), value.to_string()),
        };
        set
    }

    fn remove(&mut self, place: &str) {
        self.all.take();
        self.here.remove(place);
        self.shared.remove(place);
    }

    /// The draft of this window's form goes, unless its place holds another by now.
    pub fn drop(&mut self, key: &str) -> bool {
        let Some(h) = self.held.remove(key) else {
            return false;
        };
        self.tab.remove(&format!("{AT}{key}"));
        let its = self.at(&h.place) == Some(h.draft);
        if its {
            self.remove(&h.place);
        }
        its
    }

    /// The draft at `place` goes, whoever typed it.
    pub fn discard(&mut self, place: &str) -> bool {
        let key = parts(place).0.to_string();
        if self.held.get(&key).is_some_and(|h| h.place == place) {
            self.held.remove(&key);
        }
        if self.before(&key).as_deref() == Some(place) {
            self.tab.remove(&format!("{AT}{key}"));
        }
        let there = self.raw(place).is_some();
        self.remove(place);
        there
    }

    /// Another window wrote or took away what stood at `place` (`None`: anywhere). A form's
    /// that is `shown` with what was typed in this window is written again; of one that is
    /// not, the draft is that window's now. Whether something was written.
    pub fn heard(&mut self, place: Option<&str>, shown: &dyn Fn(&str) -> bool, now: f64) -> bool {
        self.all.take();
        let gone = |w: &Window, h: &Held| {
            place.is_none_or(|p| p == h.place) && w.at(&h.place).as_ref() != Some(&h.draft)
        };
        let keys: Vec<String> = (self.held.iter())
            .filter(|(_, h)| gone(self, h))
            .map(|(k, _)| k.clone())
            .collect();
        let mut again = false;
        for key in keys {
            if !shown(&key) {
                self.held.remove(&key);
                self.tab.remove(&format!("{AT}{key}"));
                continue;
            }
            let Some(h) = self.held.get(&key).filter(|h| h.own) else {
                continue;
            };
            let draft = h.draft.clone();
            // At its own place, unless something else is there.
            if self.raw(&h.place).is_some() {
                self.held.remove(&key);
            } else if let Some(h) = self.held.get_mut(&key) {
                h.written = true;
            }
            self.keep(&key, draft, now);
            again = true;
        }
        again
    }

    /// Places remembered for drafts that are gone are forgotten.
    pub fn tidy(&self) {
        for k in self.tab.keys() {
            if k.starts_with(AT) && self.tab.get(&k).is_none_or(|p| self.raw(&p).is_none()) {
                self.tab.remove(&k);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// What a browser keeps, for as many windows as have a copy; it takes `room` drafts.
    #[derive(Clone)]
    struct Kept {
        all: Rc<RefCell<BTreeMap<String, String>>>,
        room: usize,
    }

    impl Kept {
        fn new() -> Kept {
            Kept {
                all: Rc::default(),
                room: 100,
            }
        }
        /// Another with the same in it, as of a window that is duplicated.
        fn copy(&self) -> Kept {
            let all = Rc::new(RefCell::new(self.all.borrow().clone()));
            Kept { all, ..*self }
        }
        fn texts(&self) -> Vec<String> {
            let all = self.all.borrow();
            all.values().map(|v| read(v).unwrap().text).collect()
        }
    }

    impl Shelf for Kept {
        fn get(&self, key: &str) -> Option<String> {
            self.all.borrow().get(key).cloned()
        }
        fn set(&self, key: &str, value: &str) -> bool {
            let mut all = self.all.borrow_mut();
            let fits = all.contains_key(key) || all.len() < self.room;
            if fits {
                all.insert(key.into(), value.into());
            }
            fits
        }
        fn remove(&self, key: &str) {
            self.all.borrow_mut().remove(key);
        }
        fn keys(&self) -> Vec<String> {
            self.all.borrow().keys().cloned().collect()
        }
    }

    thread_local! {
        static NAMES: Cell<f64> = const { Cell::new(0.0) };
    }

    /// A window opened, or loaded again, with what the browser and its tab keep.
    fn window(shared: &Kept, tab: &Kept) -> Window {
        let next = || name(NAMES.replace(NAMES.get() + 1.0), 0.5);
        Window::new(
            Box::new(shared.clone()),
            Box::new(tab.clone()),
            Box::new(next),
        )
    }

    fn d(text: &str) -> Draft {
        Draft {
            base: "h".into(),
            text: text.into(),
        }
    }

    fn text(d: Option<Draft>) -> Option<String> {
        d.map(|d| d.text)
    }

    const K: &str = "tyr-draft:demo:8b8e724f";

    /// All windows but `from` hear that something changed; their forms are on the page.
    fn all_hear(windows: &mut [&mut Window]) {
        for w in windows {
            w.heard(None, &|_| true, 9.0);
        }
    }

    /// <tyr-item id="be3bab24-a4c7-4f4f-91d8-1f390b8ce1c9" type="unittest">
    /// Two windows with one form open each keep what is typed in it, whoever types, saves or
    /// cancels first, and each has its own text back after a reload; so has a window
    /// duplicated from another, which remembers the same place.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn each_window_keeps_its_own_text() {
        let (shared, ta, tb) = (Kept::new(), Kept::new(), Kept::new());
        let (mut a, mut b) = (window(&shared, &ta), window(&shared, &tb));
        // Both open before anything is typed.
        assert_eq!((a.open(K), b.open(K)), (None, None));
        a.keep(K, d("AAA"), 1.0);
        b.keep(K, d("BBB"), 2.0);
        a.keep(K, d("AAAA"), 3.0);
        all_hear(&mut [&mut a, &mut b]);
        assert_eq!(shared.texts(), ["AAAA", "BBB"]);
        // Loaded again, both, in any order.
        let (mut b, mut a) = (window(&shared, &tb), window(&shared, &ta));
        assert_eq!(text(b.open(K)).unwrap(), "BBB");
        assert_eq!(text(a.open(K)).unwrap(), "AAAA");
        // One saves, or cancels: the other's stays, also over the next reload.
        assert!(a.drop(K));
        all_hear(&mut [&mut b]);
        assert_eq!(shared.texts(), ["BBB"]);
        assert_eq!(text(window(&shared, &tb).open(K)).unwrap(), "BBB");

        // Duplicated: the same text, and then each its own.
        let tc = tb.copy();
        let mut c = window(&shared, &tc);
        assert_eq!(text(c.open(K)).unwrap(), "BBB");
        c.keep(K, d("CCC"), 4.0);
        // Loaded again before it heard of that, and typed in before it did.
        b.keep(K, d("BBBB"), 5.0);
        all_hear(&mut [&mut b, &mut c]);
        assert_eq!(shared.texts(), ["CCC", "BBBB"]);
        let (mut b, mut c) = (window(&shared, &tb), window(&shared, &tc));
        assert_eq!(text(b.open(K)).unwrap(), "BBBB");
        assert_eq!(text(c.open(K)).unwrap(), "CCC");
        // The copy drops what it only read: the window it was typed in still shows it.
        let mut e = window(&shared, &tb.copy());
        e.open(K);
        assert!(e.drop(K));
        assert_eq!(shared.texts(), ["CCC"]);
        all_hear(&mut [&mut b]);
        assert_eq!(shared.texts().len(), 2);
        assert_eq!(text(window(&shared, &tb).open(K)).unwrap(), "BBBB");
        // What was typed there since it was read stays, also before the copy hears of it.
        let mut e = window(&shared, &tb.copy());
        e.open(K);
        b.keep(K, d("BBBBB"), 6.0);
        assert!(!e.drop(K));
        assert_eq!(text(window(&shared, &tb).open(K)).unwrap(), "BBBBB");
    }

    /// <tyr-item id="e53f5d64-4603-46a2-afd1-f43e2aaf9e14" type="unittest">
    /// A draft whose window is closed, or left its form, is gone on with in another without
    /// a second one left behind; opened and not typed in, it stays as it was and where it was.
    /// One dropped goes from where it is. An older tyr's, without a place, is found first. A
    /// window's own comes back before others', and no draft for another item or project.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_draft_left_is_gone_on_with() {
        let shared = Kept::new();
        let (ta, tb) = (Kept::new(), Kept::new());
        let mut a = window(&shared, &ta);
        a.keep(K, d("AAA"), 1.0);
        let was = shared.all.borrow().clone();
        // Closed, and opened in a new tab: nothing changes until something is typed.
        let mut b = window(&shared, &tb);
        assert_eq!(text(b.open(K)).unwrap(), "AAA");
        assert!(!b.keep(K, d("AAA"), 2.0).moved);
        assert_eq!(*shared.all.borrow(), was);
        b.keep(K, d("AAAB"), 3.0);
        assert_eq!(shared.texts(), ["AAAB"]);
        // The first window lives, its form closed: it has none any more, and finds that one.
        assert!(!a.heard(None, &|_| false, 4.0));
        assert_eq!((a.mine(K), shared.texts().len()), (None, 1));
        assert_eq!(text(a.open(K)).unwrap(), "AAAB");
        // Only read there, it is not written again when it goes, nor when it is typed on.
        b.keep(K, d("AAABC"), 5.0);
        assert!(!a.heard(None, &|_| true, 5.0));
        assert_eq!(shared.texts(), ["AAABC"]);
        assert!(b.drop(K));
        assert!(!a.heard(None, &|_| true, 5.0));
        assert!(shared.texts().is_empty());
        // Typed in then, it is that window's.
        a.keep(K, d("AAAB and"), 6.0);
        assert_eq!(shared.texts(), ["AAAB and"]);
        let place = a.place(K).unwrap();
        assert!(a.has(&place) && a.discard(&place) && !a.has(&place));
        assert!(shared.texts().is_empty() && ta.keys().is_empty() && tb.keys().is_empty());

        // Of several: this window's, an older tyr's, the one typed in longest ago.
        let old = r#"{"base":"h","text":"old"}"#;
        window(&shared, &Kept::new()).keep(K, d("2"), 2.0);
        window(&shared, &Kept::new()).keep(K, d("1"), 1.0);
        let other = format!("{K}:note");
        window(&shared, &Kept::new()).keep(&other, d("a field"), 0.0);
        let mut n = window(&shared, &Kept::new());
        assert_eq!(text(n.load(K)).unwrap(), "1");
        shared.set(K, old);
        n.heard(Some(K), &|_| false, 2.0);
        assert_eq!(text(n.open(K)).unwrap(), "old");
        n.keep(K, d("old and new"), 3.0);
        assert_eq!(shared.get(K), None);
        assert_eq!(text(n.load(K)).unwrap(), "old and new");
        for k in [
            "tyr-draft:demo:8b8e724",
            "tyr-draft:demo2:8b8e724f",
            "tyr-draft:dem",
        ] {
            assert_eq!(n.load(k), None);
        }
        assert_eq!(text(n.load(&other)).unwrap(), "a field");
        // Another of them chosen: the one before stays.
        let two = (n.places(K).into_iter()).find(|p| text(n.at(p)).as_deref() == Some("2"));
        assert_eq!(text(n.take(&two.unwrap())).unwrap(), "2");
        n.keep(K, d("22"), 4.0);
        let mut left = shared.texts();
        left.sort();
        assert_eq!(left, ["1", "22", "a field", "old and new"]);
        // A window remembers no place of a draft that is gone.
        let tab = Kept::new();
        window(&shared, &tab).keep("tyr-draft:demo:many/", d("x"), 1.0);
        window(&shared, &tab).tidy();
        assert_eq!(tab.keys().len(), 1);
        shared.all.borrow_mut().clear();
        window(&shared, &tab).tidy();
        assert!(tab.keys().is_empty());
    }

    /// <tyr-item id="a60a8bbd-736b-4fe8-9465-34a8b00f0dfd" type="unittest">
    /// Where the browser has no room a draft lives with the page, and says so; the state
    /// before it is not found in its place. With room for one, it is kept when it is gone on
    /// with. A place is told from a file whose name has a `~`.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_full_browser_keeps_no_older_text() {
        let mut shared = Kept::new();
        shared.room = 0;
        let mut a = window(&shared, &Kept::new());
        assert!(!a.keep(K, d("AAA"), 1.0).kept);
        assert_eq!(text(a.load(K)).unwrap(), "AAA");
        assert_eq!(a.places(K).len(), 1);
        assert!(!a.heard(None, &|_| true, 1.0));
        assert!(a.drop(K) && a.load(K).is_none());
        // Room for one: loaded again and typed on, it takes the place of what it was.
        shared.room = 1;
        let tab = Kept::new();
        assert!(window(&shared, &tab).keep(K, d("AAA"), 1.0).kept);
        let mut a = window(&shared, &tab);
        a.open(K);
        assert!(a.keep(K, d("AAAB"), 2.0).kept);
        assert_eq!(shared.texts(), ["AAAB"]);

        let n = name(1_766_990_000_000.0, 0.1234567);
        assert_eq!(n, "17669900000001234567");
        let place = format!("{K}~{n}");
        assert_eq!(parts(&place), (K, Some(n.as_str())));
        let file = "tyr-draft:demo:prose/1766990000000/docs/a~1.md";
        assert_eq!(parts(file), (file, None));
        assert_eq!(parts(&format!("{file}~{n}")).0, file);
    }

    /// <tyr-item id="6ad2bd5a-57da-4d3e-a473-7d547f314d27" type="unittest">
    /// What was typed while a save was under way is kept when it is answered: only the draft
    /// that was saved goes.
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_typed_during_a_save_is_kept() {
        use crate::drafts::{HERE, Of, full_key, here, mine, saved};
        HERE.with(|h| h.replace(window(&Kept::new(), &Kept::new())));
        let of = Of::Text("8b8e724f".into());
        let typed = |text: &str| {
            here(|w| w.keep(&full_key("p", &of), d(text), 1.0));
            d(text)
        };
        // Begun during the save, and gone on with.
        for sent in [None, Some("One")] {
            let sent = sent.map(typed);
            let more = typed("One two");
            saved("p", &of, sent.as_ref());
            assert_eq!(mine("p", &of), Some(more.clone()));
            saved("p", &of, Some(&more));
            assert_eq!(mine("p", &of), None);
        }
    }
}
