//! Where the keyboard goes when something opens, closes or is drawn again (SW-WEB-12). The
//! one module that moves it: the page's other parts name what gets it, by selectors.

use leptos::prelude::*;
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

/// Runs `f` once what was just changed is drawn.
fn drawn(f: impl FnOnce() + 'static) {
    set_timeout(f, std::time::Duration::from_millis(0));
}

/// The keyboard to the first of `sels`, in their order, that takes it: now.
pub fn now(sels: &[&str]) -> bool {
    first(None, sels.iter().copied())
}

fn first<'a>(around: Option<&Element>, mut sels: impl Iterator<Item = &'a str>) -> bool {
    sels.any(|sel| all(around, sel).iter().any(give_still))
}

/// The keyboard to the first of `sels` that takes it, once it is drawn. For what the user
/// opened: letters typed before a click into it would run as shortcuts.
pub fn to(sels: &[&str]) {
    let sels: Vec<String> = sels.iter().map(|s| s.to_string()).collect();
    drawn(move || {
        first(None, sels.iter().map(String::as_str));
    });
}

/// [`to`], in `around` where there is one.
pub fn within(around: Option<Element>, sel: &'static str) {
    drawn(move || {
        first(around.as_ref(), std::iter::once(sel));
    });
}

/// [`to`], unless the keyboard is somewhere by then.
pub fn if_nowhere(sels: &[&str]) {
    let sels: Vec<String> = sels.iter().map(|s| s.to_string()).collect();
    drawn(move || {
        if at().is_none() {
            first(None, sels.iter().map(String::as_str));
        }
    });
}

/// `root` is about to be drawn again: a control in it that has the keyboard has it again, at
/// the same letter, or what is typed next would run as shortcuts.
pub fn keep(root: &str) {
    let controls = format!("{root} :is(input, textarea, select, button)");
    let Some(e) = at().filter(|e| e.matches(&controls).unwrap_or(false)) else {
        return;
    };
    // A tick box has its label's words only.
    let name = |e: &Element| {
        let label = || (e.closest("label").ok().flatten()).and_then(|l| l.text_content());
        (e.tag_name(), e.get_attribute("aria-label").or_else(label))
    };
    let had = name(&e);
    let caret = match (
        e.dyn_ref::<web_sys::HtmlInputElement>(),
        e.dyn_ref::<web_sys::HtmlTextAreaElement>(),
    ) {
        (Some(i), _) => i.selection_start().ok().flatten(),
        (_, Some(t)) => t.selection_start().ok().flatten(),
        _ => None,
    };
    drawn(move || {
        let Some(e) = all(None, &controls).into_iter().find(|e| name(e) == had) else {
            return;
        };
        give(&e);
        let Some(at) = caret else { return };
        if let Some(i) = e.dyn_ref::<web_sys::HtmlInputElement>() {
            let _ = i.set_selection_range(at, at);
        } else if let Some(t) = e.dyn_ref::<web_sys::HtmlTextAreaElement>() {
            let _ = t.set_selection_range(at, at);
        }
    });
}

#[cfg(test)]
mod tests {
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
}
