//! The way out of a form, the same by Escape and by Cancel: what was typed goes by the
//! second one only (SW-WEB-5).

use crate::prelude::*;

/// Said after the first one.
pub const AGAIN: &str = "Escape or Cancel again drops what you typed";

/// Whether the form goes now: nothing was `typed`, or it `asked` already.
pub fn goes(typed: bool, asked: bool) -> bool {
    !typed || asked
}

/// Ctrl+Enter in a form, on its buttons too: as its saving button (`data-save`), which may be
/// disabled. The text of an editor and an open list of choices have taken theirs before.
pub fn saves(ev: &web_sys::KeyboardEvent) {
    if ev.key() != "Enter" || !(ev.ctrl_key() || ev.meta_key()) || ev.default_prevented() {
        return;
    }
    ev.prevent_default();
    ev.stop_propagation();
    let Some(form) = crate::shell::around(ev, "[data-form]") else {
        return;
    };
    // Not the button of a form open inside this one.
    let own = |b: &web_sys::HtmlElement| matches!(b.closest("[data-form]"), Ok(Some(f)) if f.is_same_node(Some(&form)));
    let buttons = crate::keyboard::in_it(&form, "button[data-save]");
    if let Some(b) = buttons.into_iter().find(own) {
        b.click();
    }
}

/// The builder of a list or a table open in the form `around` goes first, by its own Cancel,
/// which asks when something is typed in it: whether there was one.
pub fn builder_first(around: &str) -> bool {
    let cancel = crate::keyboard::drawn_one(&format!("{around} form.builder [data-leave]"));
    cancel.is_some_and(|b| {
        b.click();
        true
    })
}

/// Of one form: whether it asked.
#[derive(Clone, Copy)]
pub struct Leave(RwSignal<bool>);

impl Leave {
    pub fn new() -> Leave {
        Leave(RwSignal::new(false))
    }

    /// Escape or Cancel, with something `typed` or not: whether the form goes now. Else it
    /// asks, where the user sees it.
    pub fn now(self, typed: bool) -> bool {
        let goes = goes(typed, self.0.get_untracked());
        self.0.set(!goes);
        if !goes {
            let show = || {
                if let Some(e) = crate::keyboard::shown(".leave-asks") {
                    let o = web_sys::ScrollIntoViewOptions::new();
                    o.set_block(web_sys::ScrollLogicalPosition::Nearest);
                    e.scroll_into_view_with_scroll_into_view_options(&o);
                }
            };
            set_timeout(show, std::time::Duration::ZERO);
        }
        goes
    }

    /// The user went on in the form: it asks anew.
    pub fn stay(self) {
        if self.0.get_untracked() {
            self.0.set(false);
        }
    }

    /// The question, else `hint`: after the form's buttons, which stay under the pointer.
    pub fn note(self, hint: &'static str) -> AnyView {
        let asked = self.0;
        view! {
            <span role="status" class=move || if asked.get() { "notice leave-asks" } else { "muted small" }>
                {part(move || if asked.get() { AGAIN } else { hint })}
            </span>
        }
        .into_any()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="0f1f6b8e-c7bb-4e23-b608-322c962d9bce" type="unittest">
    /// A form with nothing typed closes at once; else the first Escape or Cancel asks and the
    /// second drops it, and one typed on in asks anew.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn typed_text_goes_by_the_second_way_out() {
        assert!(goes(false, false));
        assert!(!goes(true, false));
        assert!(goes(true, true));
        let owner = Owner::new();
        owner.set();
        let leave = Leave::new();
        // As `now`, which also looks at the page.
        leave.0.set(true);
        leave.stay();
        assert!(!goes(true, leave.0.get_untracked()));
    }

    /// <tyr-item id="f8f6cdcb-aca0-488a-8548-cf0982cd41ea" type="unittest">
    /// In every form where something is typed, Escape and Cancel are the same way out, which
    /// asks: the fields, an item's text, a document's text, a reference, the model, a change
    /// of many items, a chapter's form and a split.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// <tyr-link type="verifies" target="48a3b6d2-41ca-4520-9ff0-8249d2aefea5"></tyr-link>
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn escape_and_cancel_are_one_way_out() {
        let edit = include_str!("edit.rs");
        let build = include_str!("build.rs");
        let chapter = include_str!("chapters/form.rs");
        // The form, what leaves it and what drops its draft.
        for (src, form, out) in [
            (edit, "pub fn fields_editor(", "out()"),
            (edit, "pub fn text_editor(", "out()"),
            (build, "pub fn prose_editor(", "out()"),
            (build, "fn refer_form_built(\n    (from", "out()"),
            (include_str!("model.rs"), "pub fn model() ", "out()"),
            (
                include_str!("change.rs"),
                "fn form() -> AnyView {",
                "close()",
            ),
            (chapter, "pub fn form() ", "out()"),
            (
                include_str!("splitting.rs"),
                "fn form() -> AnyView {",
                "out()",
            ),
        ] {
            let at = src.find(form).unwrap_or_else(|| panic!("{form}"));
            let body = &src[at..];
            let body = &body[..body.find("\n}\n").unwrap()];
            let escape = body
                .split("== \"Escape\"")
                .nth(1)
                .unwrap_or_else(|| panic!("{form}"));
            assert!(
                escape[..escape.len().min(500)].contains(out),
                "{form}: Escape"
            );
            let cancel = body
                .lines()
                .find(|l| l.contains("\"Cancel\"") && l.contains("on:click"));
            match cancel {
                Some(l) => assert!(l.contains(&format!("move |_| {out}")), "{form}: {l}"),
                // Drawn as HTML, its buttons read by their names.
                None => assert!(
                    body.split("\"data-cancel\"").nth(1).unwrap()[..80].contains(out),
                    "{form}"
                ),
            }
        }
        for src in [
            edit,
            build,
            include_str!("model.rs"),
            include_str!("change.rs"),
        ] {
            assert!(src.contains("leave.now("));
        }
        for src in [chapter, include_str!("splitting.rs")] {
            assert!(src.contains("crate::leave::goes(typed, asked)"));
        }
    }
    /// <tyr-item id="464622ce-4bee-4cba-abf9-3d425ee1f79a" type="unittest">
    /// Every form where one writes is saved by Ctrl+Enter and left by Escape, its saving button
    /// naming the key; Enter in Move's new path moves, and in a new item's title goes on to the
    /// text.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ctrl_enter_saves_every_form() {
        let edit = include_str!("edit.rs");
        let build = include_str!("build.rs");
        let make = include_str!("itemize/form.rs");
        let moving = include_str!("moving.rs");
        // The form, what saves it, and its button's words.
        for (src, form, saves, tip) in [
            (
                edit,
                "pub fn fields_editor(",
                "leave::saves(&ev)",
                "Ctrl+Enter",
            ),
            (edit, "pub fn add_link(", "leave::saves(&ev)", "Ctrl+Enter"),
            (
                edit,
                "pub fn text_editor(",
                "leave::saves(&ev)",
                "title=save_tip",
            ),
            (
                build,
                "pub fn prose_editor(",
                "leave::saves(&ev)",
                "Ctrl+Enter",
            ),
            (
                build,
                "fn refer_form_built(\n    (from",
                "leave::saves(&ev)",
                "Ctrl+Enter",
            ),
            (
                include_str!("model.rs"),
                "pub fn model() ",
                "ctrl_key()",
                "Ctrl+Enter",
            ),
            (
                include_str!("change.rs"),
                "fn form() -> AnyView {",
                "ctrl_key()",
                "Ctrl+Enter",
            ),
            (moving, "pub fn form(", "ctrl_key()", "Ctrl+Enter"),
            (
                include_str!("splitting.rs"),
                "fn form() -> AnyView {",
                "ctrl_key()",
                "go();",
            ),
        ] {
            let at = src.find(form).unwrap_or_else(|| panic!("{form}"));
            let body = &src[at..];
            let body = &body[..body.find("\n}\n").unwrap()];
            assert!(body.contains("\"Escape\""), "{form}: Escape");
            assert!(body.contains(saves) && body.contains(tip), "{form}");
        }
        assert!(moving.contains("ev.meta_key() || done()"));
        assert!(make.contains("\"data-title\").is_some() && focus_text()"));
        assert!(make.contains("(true, true) => \"Create it (Ctrl+Enter)\""));
    }

    /// <tyr-item id="f6745be1-7acf-4045-9f0e-6fc9dad3696e" type="unittest">
    /// Each form that Ctrl+Enter saves, however it is reached, says that it is a form, without which
    /// the key would find no button: also the one that points a link at another item.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_form_that_saves_is_found() {
        let mut forms = 0;
        for (file, code) in crate::writes::sources() {
            for (at, _) in code.match_indices("leave::saves(&ev)") {
                // The element the key is heard on: the nearest one before it that hears keys.
                let heard = code[..at]
                    .rfind("on:keydown=")
                    .unwrap_or_else(|| panic!("{file}"));
                let tag = code[..heard].rfind(['<']).unwrap();
                assert!(
                    code[tag..heard].contains("data-form="),
                    "{file}: {}",
                    &code[tag..heard]
                );
                forms += 1;
            }
        }
        assert!(forms >= 6, "{forms}");
    }
}
