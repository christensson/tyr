//! The way out of a form, the same by Escape and by Cancel: what was typed goes by the
//! second one only (SW-WEB-5).

use leptos::prelude::*;

/// Said after the first one.
pub const AGAIN: &str = "Escape or Cancel again drops what you typed";

/// Whether the form goes now: nothing was `typed`, or it `asked` already.
pub fn goes(typed: bool, asked: bool) -> bool {
    !typed || asked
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
                {move || if asked.get() { AGAIN } else { hint }}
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
    /// of many items and a chapter's form.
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
            (build, "fn refer_form_built(\n    from", "out()"),
            (include_str!("model.rs"), "pub fn model() ", "out()"),
            (
                include_str!("change.rs"),
                "fn form() -> AnyView {",
                "close()",
            ),
            (chapter, "pub fn form() ", "out()"),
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
        assert!(chapter.contains("crate::leave::goes(typed, asked)"));
    }
}
