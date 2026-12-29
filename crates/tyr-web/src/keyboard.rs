//! Where the keyboard goes when something opens, closes or is drawn again (SW-WEB-12). The
//! one module that moves it: the page's other parts name what gets it, by selectors.

mod keep;
mod letters;
mod stray;

pub use keep::{Held, held, keep, there};
pub use letters::take;
pub use stray::{moved, start, stray};

use std::cell::{Cell, RefCell};

use crate::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

fn page() -> Option<web_sys::Document> {
    web_sys::window()?.document()
}

/// What has the keyboard; `None` when nothing has: what had it is gone, or disabled.
pub fn at() -> Option<Element> {
    page()?.active_element().filter(|e| e.tag_name() != "BODY")
}

/// Whether the keyboard is in what `sel` finds.
pub fn is_in(sel: &str) -> bool {
    at().is_some_and(|e| matches!(e.closest(sel), Ok(Some(_))))
}

/// The keyboard to `e`, scrolled into view.
pub fn give(e: &HtmlElement) {
    let _ = e.focus();
}

/// The keyboard to `e`, the page left where it is; whether `e` took it.
fn give_still(e: &HtmlElement) -> bool {
    // An item or a block of text is no tab stop: it takes the keyboard when it is given it.
    if e.tab_index() < 0 && !e.has_attribute("tabindex") {
        let _ = e.set_attribute("tabindex", "-1");
    }
    let o = web_sys::FocusOptions::new();
    o.set_prevent_scroll(true);
    let _ = e.focus_with_options(&o);
    at().is_some_and(|a| a.is_same_node(Some(e)))
}

/// Everything `sel` finds in `around`, else on the page.
fn all(around: Option<&Element>, sel: &str) -> Vec<HtmlElement> {
    let list = match around {
        Some(a) => a.query_selector_all(sel).ok(),
        None => page().and_then(|d| d.query_selector_all(sel).ok()),
    };
    let Some(list) = list else {
        return Vec::new();
    };
    (0..list.length())
        .filter_map(|k| list.item(k)?.dyn_into().ok())
        .collect()
}

/// The first element `sel` finds that is shown.
pub fn shown(sel: &str) -> Option<HtmlElement> {
    (all(None, sel).into_iter()).find(|e| e.get_bounding_client_rect().height() > 0.0)
}

/// The first element `sel` finds, shown or in a pane folded away.
pub fn drawn_one(sel: &str) -> Option<HtmlElement> {
    all(None, sel).into_iter().next()
}

/// Everything `sel` finds on the page.
pub fn all_drawn(sel: &str) -> Vec<HtmlElement> {
    all(None, sel)
}

/// Everything `sel` finds in `around`.
pub fn in_it(around: &Element, sel: &str) -> Vec<HtmlElement> {
    all(Some(around), sel)
}

/// How many microtasks a change takes to be drawn at most: an effect that draws a form, one
/// in that form that fills it, one that follows what that set.
const DRAWN: u32 = 8;

/// Runs `f` once what was just changed is drawn and before the next key is heard: a timer or
/// the next frame may come after it, and the letter would go to the page or be lost. `f`
/// says whether it found what it is for; else it is run once more, a timer later.
pub fn drawn(f: impl FnMut() -> bool + 'static) {
    hop(DRAWN, Box::new(f));
}

fn hop(left: u32, mut f: Box<dyn FnMut() -> bool>) {
    queue_microtask(move || match left {
        0 => {
            if !f() {
                later(move || {
                    f();
                });
            }
        }
        _ => hop(left - 1, f),
    });
}

/// Runs `f` once what closes is gone.
fn later(f: impl FnOnce() + 'static) {
    set_timeout(f, std::time::Duration::from_millis(0));
}

/// The keyboard to the first of `sels`, in their order, that takes it: now.
pub fn now(sels: &[&str]) -> bool {
    first(None, sels.iter().copied())
}

fn first<'a>(around: Option<&Element>, mut sels: impl Iterator<Item = &'a str>) -> bool {
    sels.any(|sel| {
        all(around, sel).iter().any(give_still) || head(around, sel).is_some_and(|e| give_still(&e))
    })
}

/// The button that unfolds the section of the item pane in which what `sel` finds is folded
/// away: it has the keyboard in its place.
fn head(around: Option<&Element>, sel: &str) -> Option<HtmlElement> {
    let e = all(around, sel).into_iter().next()?;
    let section = e.closest("section.folded").ok()??;
    let head = in_it(&section, ".fold-head").into_iter().next()?;
    (head.get_bounding_client_rect().height() > 0.0).then_some(head)
}

/// The keyboard to the first of `sels` that takes it, once it is drawn. For what the user
/// opened: letters typed before a click into it would run as shortcuts.
pub fn to(sels: &[&str]) {
    over();
    let sels: Vec<String> = sels.iter().map(|s| s.to_string()).collect();
    drawn(move || first(None, sels.iter().map(String::as_str)));
}

/// [`to`], in `around` where there is one.
pub fn within(around: Option<Element>, sel: &'static str) {
    drawn(move || first(around.as_ref(), std::iter::once(sel)));
}

/// The keyboard to the footnote or its number `id` nearest around `from`, scrolled into view:
/// the same text may stand twice on the page.
pub fn to_note(from: &Element, id: &str) {
    let mut around = from.parent_element();
    while let Some(e) = around {
        if let Some(n) = in_it(&e, &format!("[id=\"{id}\"]")).first() {
            return give(n);
        }
        around = e.parent_element();
    }
}

/// [`to`], unless the keyboard is somewhere by then.
pub fn if_nowhere(sels: &[&str]) {
    let sels: Vec<String> = sels.iter().map(|s| s.to_string()).collect();
    later(move || {
        if at().is_none() {
            first(None, sels.iter().map(String::as_str));
        }
    });
}

/// The item shown: the focused one in Browse, Document and Search.
const ITEM: &str = ".browse > .item-page, .doc-item.focused";
/// The perspective, which the skip link goes to too.
const VIEW: &str = "#main";
/// How long [`after`] gives the keyboard back to what a change of the project draws again (ms).
const REDRAWN: f64 = 5000.0;

/// Whether the keyboard is on nothing of use: on nothing at all, or on the bare page.
pub fn nowhere() -> bool {
    at().is_none_or(|e| e.id() == "main")
}

/// Where the keyboard is, for [`after`].
#[derive(Clone, Copy, Debug, PartialEq)]
enum Has {
    Nothing,
    /// One of those it is to go to.
    Target,
    /// What closes, still there.
    Closing,
    /// What the user has gone on to.
    Other,
}

/// What [`after`] does next.
#[derive(Debug, PartialEq)]
enum Turn {
    /// The keyboard to this one of the targets.
    Give(usize),
    /// It is where it belongs, or nothing can take it yet.
    Wait,
    Over,
}

/// The one rule: the keyboard belongs to what the user has gone on to, else to the first of
/// the targets that is `shown`.
fn turn(has: Has, shown: &[bool]) -> Turn {
    match has {
        Has::Other => Turn::Over,
        Has::Target | Has::Closing => Turn::Wait,
        Has::Nothing => (shown.iter().position(|s| *s)).map_or(Turn::Wait, Turn::Give),
    }
}

struct Wait {
    sels: Vec<String>,
    /// What had the keyboard when it closed: it may take a moment to go.
    from: Option<Element>,
    until: f64,
}

thread_local! {
    static WAIT: RefCell<Option<Wait>> = const { RefCell::new(None) };
    /// Looks at what is drawn while [`WAIT`] waits.
    static WATCH: RefCell<Option<web_sys::MutationObserver>> = const { RefCell::new(None) };
    /// How often Go to or the pins led somewhere: what opened before gives nothing back.
    static GONE: Cell<u32> = const { Cell::new(0) };
    /// [`land`] looks again soon.
    static SOON: Cell<bool> = const { Cell::new(false) };
}

/// Something closed, was saved or goes with a change: the keyboard, unless the user has gone
/// on to something else, to the first of `sels` that is shown, else to the item shown, else to
/// the perspective; again when a change of the project draws that anew, for a few seconds or
/// until the mouse is pressed.
pub fn after(sels: &[&str]) {
    let mut sels: Vec<String> = sels.iter().map(|s| s.to_string()).collect();
    sels.extend([ITEM.to_string(), VIEW.to_string()]);
    let until = js_sys::Date::now() + REDRAWN;
    let from = at();
    WAIT.set(Some(Wait { sels, from, until }));
    later(land);
}

fn land() {
    let Some((sels, from)) = WAIT.with_borrow(|w| {
        let w = w.as_ref().filter(|w| js_sys::Date::now() < w.until)?;
        Some((w.sels.clone(), w.from.clone()))
    }) else {
        return over();
    };
    let has = match at() {
        _ if nowhere() => Has::Nothing,
        Some(e) if sels.iter().any(|s| e.matches(s).unwrap_or(false)) => Has::Target,
        // Not gone yet, or hidden without a change of the page's elements: looked at again.
        e if e == from => {
            if !SOON.replace(true) {
                let look = || {
                    SOON.set(false);
                    land();
                };
                set_timeout(look, std::time::Duration::from_millis(100));
            }
            Has::Closing
        }
        _ => Has::Other,
    };
    let found: Vec<Option<HtmlElement>> = match has {
        Has::Nothing => (sels.iter())
            .map(|s| shown(s).or_else(|| head(None, s)))
            .collect(),
        _ => Vec::new(),
    };
    let there: Vec<bool> = found.iter().map(Option::is_some).collect();
    match turn(has, &there) {
        Turn::Over => return over(),
        // One that doesn't take it (disabled) leaves it to the next.
        Turn::Give(k) => {
            found[k..].iter().flatten().any(give_still);
        }
        Turn::Wait => {}
    }
    watch();
}

fn watch() {
    if WATCH.with_borrow(Option::is_some) {
        return;
    }
    let look = wasm_bindgen::closure::Closure::<dyn FnMut()>::new(land);
    let watch = web_sys::MutationObserver::new(look.as_ref().unchecked_ref()).ok();
    look.forget();
    let init = web_sys::MutationObserverInit::new();
    init.set_child_list(true);
    init.set_subtree(true);
    if let (Some(w), Some(b)) = (&watch, page().and_then(|d| d.body())) {
        let _ = w.observe_with_options(&b, &init);
    }
    WATCH.set(watch);
}

fn over() {
    WAIT.set(None);
    if let Some(w) = WATCH.take() {
        w.disconnect();
    }
}

fn caret() -> Option<web_sys::Range> {
    let sel = web_sys::window()?.get_selection().ok()??;
    Some(sel.get_range_at(0).ok()?.clone_range())
}

fn set_caret(at: &web_sys::Range) {
    if let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) {
        let _ = sel.remove_all_ranges();
        let _ = sel.add_range(at);
    }
}

/// Go to, or another list of places, led somewhere: the keyboard goes there.
pub fn gone_on() {
    GONE.set(GONE.get() + 1);
    stray::forget();
    after(&[]);
}

/// Where the keyboard was when something opened over it, with the caret of a rich text (an
/// input keeps its own).
pub struct Was {
    at: Option<(HtmlElement, Option<web_sys::Range>)>,
    gone: u32,
}

pub fn was() -> Was {
    let e = at().and_then(|e| e.dyn_into::<HtmlElement>().ok());
    let at = e.map(|e| {
        let rich = e.is_content_editable();
        (e, rich.then(caret).flatten())
    });
    Was {
        at,
        gone: GONE.get(),
    }
}

impl Was {
    /// The keyboard back there, unless a choice led on ([`gone_on`]).
    pub fn back(&self) {
        if GONE.get() != self.gone {
            return after(&[]);
        }
        match &self.at {
            Some((e, caret)) if e.is_connected() => {
                give_still(e);
                if let Some(caret) = caret {
                    set_caret(caret);
                }
            }
            // It is gone, a view that was replaced.
            Some(_) => after(&[]),
            None => {
                now(&[VIEW]);
            }
        }
    }
}

/// What finds the button that opens the form of `key`, marked `data-opens`.
pub fn opener(key: &str) -> String {
    marked("data-opens", key)
}

/// What finds the element whose attribute `name` is `value`, whatever that holds.
pub fn marked(name: &str, value: &str) -> String {
    let value = value.replace('\\', "\\\\").replace('"', "\\\"");
    format!("[{name}=\"{value}\"]")
}

/// The values of attribute `name` on the page, in its order.
pub fn marks(name: &str) -> Vec<String> {
    (all(None, &format!("[{name}]")).iter())
        .filter_map(|e| e.get_attribute(name))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="ca52c368-ef8d-400c-8fc1-79c389bfbf9b" type="unittest">
    /// What closed gives the keyboard to the first of its targets that is shown: the button
    /// that opened it, the item, the perspective. One that has it keeps it, what the user has
    /// gone on to is left alone, and where nothing is drawn yet it waits.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_keyboard_goes_back() {
        assert_eq!(turn(Has::Nothing, &[true, true, true]), Turn::Give(0));
        assert_eq!(turn(Has::Nothing, &[false, true, true]), Turn::Give(1));
        assert_eq!(turn(Has::Nothing, &[false, false, true]), Turn::Give(2));
        assert_eq!(turn(Has::Nothing, &[false, false, false]), Turn::Wait);
        assert_eq!(turn(Has::Target, &[]), Turn::Wait);
        assert_eq!(turn(Has::Closing, &[]), Turn::Wait);
        assert_eq!(turn(Has::Other, &[true, true, true]), Turn::Over);
    }

    /// <tyr-item id="c0f85cbf-f45f-46c2-bd00-907e51521881" type="unittest">
    /// Every form that names the button it goes back to has that button, marked with the same
    /// name; a name may hold quotes.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_form_names_its_button() {
        assert_eq!(opener("link/a"), "[data-opens=\"link/a\"]");
        assert_eq!(marked("x", "a\"b\\"), "[x=\"a\\\"b\\\\\"]");
        let edit = include_str!("edit.rs");
        // The fields and Add link; closed by Save and by Cancel.
        assert_eq!(edit.matches("data-opens=of.with_value(").count(), 2);
        // Insert reference… of an item and of its document, both on the page.
        assert!(edit.contains("data-opens=new_from.with_value(|(i, _)| crate::build::refers(i))"));
        let document = include_str!("views/document.rs");
        assert!(document.contains("data-opens=crate::build::refers(&file)"));
        assert!(include_str!("model.rs").contains("data-opens=Of::Model.key()"));
        let search = include_str!("search.rs");
        for key in ["builder", "search-help"] {
            assert!(search.contains(&format!("data-opens=\"{key}\"")), "{key}");
        }
    }

    /// <tyr-item id="77eaaca3-7492-42ea-88ff-95a0f41d64b5" type="unittest">
    /// Only the keyboard's own module moves it, so that one rule holds everywhere.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_module_moves_the_keyboard() {
        fn walk(dir: &std::path::Path, found: &mut Vec<String>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, found);
                } else if p.file_name().is_some_and(|n| n != "keyboard.rs") {
                    let code = std::fs::read_to_string(&p).unwrap();
                    let moves = |l: &&str| l.contains(".focus()") || l.contains(".focus_with_");
                    let lines = code.lines().filter(moves);
                    found.extend(lines.map(|l| format!("{}: {}", p.display(), l.trim())));
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut found = Vec::new();
        walk(&src, &mut found);
        assert!(found.is_empty(), "use crate::keyboard: {found:#?}");
    }

    /// <tyr-item id="568bd5e1-751d-45f0-9df6-1c3c5393fac2" type="unittest">
    /// A form gets the keyboard in microtasks, which run before the next key is heard: no timer or
    /// frame of the app gives it, and the list of choices can take it before it is placed.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn no_form_waits_for_the_keyboard() {
        let code = include_str!("keyboard.rs");
        let part = |from: &str| {
            let at = code.find(from).expect(from);
            &code[at..at + code[at..].find("\n}\n").unwrap()]
        };
        for f in ["pub fn to(", "pub fn within("] {
            assert!(part(f).contains("    drawn(move ||"), "{f}");
        }
        assert!(part("pub fn drawn(").contains("hop(DRAWN,"));
        assert!(part("fn hop(").contains("queue_microtask(move ||"));
        for (name, code) in [
            ("builder", include_str!("builder.rs")),
            ("chapters", include_str!("chapters.rs")),
            ("choice", include_str!("choice.rs")),
            ("edit", include_str!("edit.rs")),
            ("find", include_str!("find.rs")),
            ("form", include_str!("itemize/form.rs")),
            ("groups", include_str!("views/review/groups.rs")),
            ("model", include_str!("model.rs")),
            ("wysiwyg", include_str!("wysiwyg.rs")),
        ] {
            for wait in ["set_timeout(", "request_animation_frame("] {
                for (at, _) in code.match_indices(wait) {
                    let mut depth = 0;
                    let end = code[at..].find(|c| {
                        depth += i32::from(c == '(') - i32::from(c == ')');
                        c == ')' && depth == 0
                    });
                    let run = &code[at..at + end.unwrap()];
                    let gives = run.contains("keyboard::") || run.contains("focus_text");
                    assert!(!gives, "{name}: {run}");
                }
            }
        }
        assert!(!include_str!("choice.rs").contains("visibility: hidden"));
    }
}
