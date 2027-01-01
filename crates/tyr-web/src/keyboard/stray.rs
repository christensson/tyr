//! A key that reaches the bare page while a form is open goes to that form: a click on its
//! heading, or a control drawn again, must not turn what is typed on into commands.

use std::cell::RefCell;

use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::{Element, HtmlElement};

/// What a form carries: the key of its draft.
const FORM: &str = "data-form";
/// Where one writes.
const TEXT: &str = "input:not([type=checkbox], [type=radio]), textarea, [contenteditable=true]";
const CONTROL: &str = "input, textarea, select, button, [contenteditable=true]";

/// The form last used.
struct Form {
    key: String,
    /// Its control last written in, else last used, and what finds it drawn anew.
    at: Option<(HtmlElement, Option<String>)>,
    /// The caret in a rich text; an input keeps its own.
    caret: Option<web_sys::Range>,
}

thread_local! {
    static FORM_USED: RefCell<Option<Form>> = const { RefCell::new(None) };
}

/// Whether the key belongs to a form when it reaches the page: what one writes, moves or
/// ends with. Not the keys of the browser and the page: Tab, PgUp, F5, Ctrl+C, Ctrl+K.
fn of_forms(key: &str, ctrl: bool, alt: bool) -> bool {
    match key {
        "Enter" => !alt,
        _ if ctrl || alt => false,
        "Escape" | "Backspace" | "Delete" | "Home" | "End" | "Dead" => true,
        _ => key.starts_with("Arrow") || key.chars().count() == 1,
    }
}

/// Where a key was pressed, for the form last used.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    /// The bare page, or what only holds the form.
    Page,
    /// A control of its own: another form's, a list, a button.
    Other,
}

/// Whether a key goes to the form last used: `form` whether it is still there.
fn goes(on: On, form: Option<bool>, key: &str, ctrl: bool, alt: bool) -> bool {
    on == On::Page && form == Some(true) && of_forms(key, ctrl, alt)
}

fn form_of(key: &str, holds: Option<&HtmlElement>) -> Option<HtmlElement> {
    let forms = super::all(None, &super::marked(FORM, key));
    let shown = |f: &&HtmlElement| f.get_bounding_client_rect().height() > 0.0;
    let with = |f: &&HtmlElement| holds.is_some_and(|e| f.contains(Some(e)));
    (forms.iter().find(with))
        .or(forms.iter().find(shown))
        .cloned()
}

/// What finds `e` in its form when that is drawn again.
fn mark(e: &Element) -> Option<String> {
    let tag = e.tag_name().to_lowercase();
    (["id", "name", "aria-label", "placeholder"].iter())
        .find_map(|a| Some(format!("{tag}{}", super::marked(a, &e.get_attribute(a)?))))
}

/// The keyboard is on `e`.
fn used(e: &HtmlElement) {
    let Some(form) = e.closest(&format!("[{FORM}]")).ok().flatten() else {
        return;
    };
    super::letters::forget();
    let key = form.get_attribute(FORM).unwrap_or_default();
    if form.is_same_node(Some(e)) {
        return;
    }
    FORM_USED.with_borrow_mut(|f| {
        // A button of the same form: the text written before is gone on with.
        let writes = e.matches(TEXT).unwrap_or(false);
        let keeps = f.as_ref().is_some_and(|f| {
            f.key == key
                && !writes
                && f.at
                    .as_ref()
                    .is_some_and(|(e, _)| e.matches(TEXT) == Ok(true))
        });
        if !keeps {
            let at = Some((e.clone(), mark(e)));
            *f = Some(Form {
                key,
                at,
                caret: None,
            });
        }
    });
}

/// The caret moved: in the text last written in it is kept.
fn caret() {
    let Some(range) = super::caret() else {
        return;
    };
    FORM_USED.with_borrow_mut(|f| {
        if let Some(f) = f
            && let Some((e, _)) = &f.at
            && e.is_content_editable()
            && range.start_container().is_ok_and(|n| e.contains(Some(&n)))
        {
            f.caret = Some(range);
        }
    });
}

/// The blank edge around a form that still counts as the form (px).
const EDGE: f64 = 16.0;

/// Whether the mouse, pressed at `at`, is on the blank edge of the form last used.
fn on_edge(e: &Element, at: (f64, f64)) -> bool {
    let form = FORM_USED.with_borrow(|f| {
        let f = f.as_ref()?;
        form_of(&f.key, f.at.as_ref().map(|(e, _)| e))
    });
    form.filter(|f| e.contains(Some(f))).is_some_and(|f| {
        let r = f.get_bounding_client_rect();
        let near = |x: f64, from: f64, to: f64| x > from - EDGE && x < to + EDGE;
        near(at.0, r.left(), r.right()) && near(at.1, r.top(), r.bottom())
    })
}

/// The mouse was pressed on `e`: outside every form it ends the use of one.
fn pressed(e: &Element, at: (f64, f64)) {
    if let Ok(Some(form)) = e.closest(&format!("[{FORM}]")) {
        let key = form.get_attribute(FORM).unwrap_or_default();
        if FORM_USED.with_borrow(|f| f.as_ref().is_none_or(|f| f.key != key)) {
            FORM_USED.set(Some(Form {
                key,
                at: None,
                caret: None,
            }));
        }
    } else if e.closest(".toasts, .find-bar").ok().flatten().is_none() && !on_edge(e, at) {
        forget();
    }
}

/// The user went on: letters are commands again.
pub fn forget() {
    FORM_USED.set(None);
}

/// Another place is shown; the form that the keyboard is in, or that opens there, stays.
pub fn moved() {
    if super::nowhere() {
        forget();
    }
}

/// Sends a key pressed on the bare page to the form last used, where it was last written in;
/// whether it did.
pub fn stray(e: &web_sys::KeyboardEvent) -> bool {
    let Some(target) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
        return false;
    };
    let Some((key, at, caret)) = FORM_USED.with_borrow(|f| {
        let f = f.as_ref()?;
        Some((f.key.clone(), f.at.clone(), f.caret.clone()))
    }) else {
        return false;
    };
    let form = form_of(&key, at.as_ref().map(|(e, _)| e));
    let holds = form.as_ref().is_some_and(|f| target.contains(Some(f)));
    let on = match holds
        || matches!(target.tag_name().as_str(), "BODY" | "HTML")
        || target.id() == "main"
    {
        true => On::Page,
        false => On::Other,
    };
    // AltGr types a character, though some systems call it Ctrl+Alt.
    let typed = e.get_modifier_state("AltGraph") && e.key().chars().count() == 1;
    let ctrl = (e.ctrl_key() || e.meta_key()) && !typed;
    if !goes(
        on,
        Some(form.is_some()),
        &e.key(),
        ctrl,
        e.alt_key() && !typed,
    ) {
        if form.is_none() {
            forget();
        }
        return false;
    }
    let Some(form) = form else { return false };
    let there = at.as_ref().filter(|(e, _)| form.contains(Some(e)));
    let there = there.map(|(e, _)| e.clone());
    let anew = || {
        super::all(Some(&form), at.as_ref()?.1.as_ref()?)
            .into_iter()
            .next()
    };
    let first = |sel| super::all(Some(&form), sel).into_iter().next();
    let same = there.is_some();
    let Some(control) = there
        .filter(super::give_still)
        .or_else(|| anew().filter(super::give_still))
        .or_else(|| first(TEXT).filter(super::give_still))
        .or_else(|| first(CONTROL).filter(super::give_still))
    else {
        // All disabled, while it is saved: the key does nothing elsewhere either.
        e.prevent_default();
        return true;
    };
    if let Some(c) = caret.filter(|_| same) {
        super::set_caret(&c);
    }
    // The control's own keys (Ctrl+Enter, Escape, Enter in a list) hear a copy; what the
    // browser does with a key goes to the control that has the keyboard now.
    let init = web_sys::KeyboardEventInit::new();
    init.set_key(&e.key());
    init.set_code(&e.code());
    init.set_ctrl_key(e.ctrl_key());
    init.set_meta_key(e.meta_key());
    init.set_shift_key(e.shift_key());
    init.set_alt_key(e.alt_key());
    // A button is not pressed by a key given elsewhere: it has the keyboard, for the next.
    let presses = !ctrl && matches!(e.key().as_str(), "Enter" | " ");
    if presses && control.tag_name() == "BUTTON" {
        e.prevent_default();
        return true;
    }
    init.set_bubbles(true);
    init.set_cancelable(true);
    if let Ok(copy) = web_sys::KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init)
        && control.dispatch_event(&copy) == Ok(false)
    {
        e.prevent_default();
    }
    true
}

/// Listens to where the keyboard and the mouse go.
pub fn start() {
    let on = |target: Option<web_sys::EventTarget>, name: &str, f: fn(&web_sys::Event)| {
        let f = Closure::<dyn Fn(web_sys::Event)>::new(move |e| f(&e));
        if let Some(t) = target {
            let _ =
                t.add_event_listener_with_callback_and_bool(name, f.as_ref().unchecked_ref(), true);
        }
        f.forget();
    };
    let page = || super::page().map(Into::into);
    on(page(), "focusin", |e| {
        if let Some(e) = e.target().and_then(|t| t.dyn_into().ok()) {
            used(&e);
        }
    });
    on(page(), "selectionchange", |_| caret());
    on(page(), "pointerdown", |e| {
        super::over();
        super::letters::forget();
        let at = (e.dyn_ref::<web_sys::MouseEvent>())
            .map_or((0.0, 0.0), |m| (m.client_x().into(), m.client_y().into()));
        if let Some(e) = e.target().and_then(|t| t.dyn_into::<Element>().ok()) {
            pressed(&e, at);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="553963f8-1bc9-4b67-a100-d8181e022271" type="unittest">
    /// A key on the bare page goes to the form last used while that is there: what one writes
    /// with, Enter, Ctrl+Enter and Escape. Tab, PgUp, F5, Ctrl+C, Ctrl+K and Ctrl+F stay the
    /// browser's and the page's; a key on another control, or once the form is gone, is that
    /// one's.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_stray_key_goes_to_the_form() {
        let on_page = |key, ctrl| goes(On::Page, Some(true), key, ctrl, false);
        for key in [
            "a",
            "R",
            "3",
            " ",
            "å",
            "Enter",
            "Escape",
            "Backspace",
            "ArrowLeft",
        ] {
            assert!(on_page(key, false), "{key}");
            assert!(!goes(On::Other, Some(true), key, false, false), "{key}");
            assert!(!goes(On::Page, Some(false), key, false, false), "{key}");
            assert!(!goes(On::Page, None, key, false, false), "{key}");
        }
        assert!(on_page("Enter", true));
        for key in ["Tab", "PageUp", "PageDown", "F5", "Shift", "Control"] {
            assert!(!on_page(key, false), "{key}");
        }
        for key in ["c", "k", "f", "ArrowLeft"] {
            assert!(!on_page(key, true), "{key}");
        }
        assert!(!goes(On::Page, Some(true), "ArrowLeft", false, true));
        // Every form says whose it is, or its keys would run as commands.
        for (code, forms) in [
            (include_str!("../edit.rs"), 3),
            (include_str!("../build.rs"), 2),
            (include_str!("../model.rs"), 1),
            (include_str!("../change.rs"), 1),
            (include_str!("../moving.rs"), 1),
            (include_str!("../builder.rs"), 1),
            (include_str!("../chapters/form.rs"), 1),
            (include_str!("../itemize/form.rs"), 1),
            (include_str!("../views/results/files.rs"), 1),
            (include_str!("../report.rs"), 1),
        ] {
            assert_eq!(code.matches(" data-form=").count(), forms);
        }
    }
}
