//! The editor's height. The editor is laid out on its own (`contain: strict` in `tyr.css`),
//! so that a letter lays out its text and not the page around it, a document of a thousand
//! items. Such a box does not grow with what is in it: it is given its height here, which
//! the style's least and greatest height still limit.

use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, HtmlElement};

use super::{document, el};

/// Keeps the height of the editor `root` at its content's: after each change in it, whoever
/// made it, and when its width changes.
pub(super) fn follow(root: &HtmlElement) {
    let r = root.clone();
    let f = Closure::<dyn FnMut(js_sys::Array, web_sys::ResizeObserver)>::new(
        // Both observers call it with what was seen and themselves.
        move |_, by: web_sys::ResizeObserver| match r.is_connected() {
            true => fit(&r),
            false => by.disconnect(),
        },
    )
    .into_js_value();
    let f = f.unchecked_ref();
    // Called first before the editor is first painted.
    if let Ok(o) = web_sys::ResizeObserver::new(f) {
        o.observe(root);
    }
    if let Ok(o) = web_sys::MutationObserver::new(f) {
        let init = web_sys::MutationObserverInit::new();
        init.set_child_list(true);
        init.set_subtree(true);
        init.set_character_data(true);
        // A block's source, its box dragged larger.
        init.set_attributes(true);
        let _ = o.observe_with_options(root, &init);
    }
}

/// Gives `root` its content's height, when it has another: only then is the page around it
/// laid out again.
fn fit(root: &HtmlElement) {
    let Some(last) = root.last_child() else {
        return;
    };
    let bottom = match el(&last) {
        Some(e) => e.get_bounding_client_rect().bottom(),
        // Text of its own, as left when everything was deleted.
        None => {
            let Some(rg) = document().and_then(|d| d.create_range().ok()) else {
                return;
            };
            let _ = rg.select_node_contents(root);
            rg.get_bounding_client_rect().bottom()
        }
    };
    // From the top of its box to the end of the last block, wherever it is scrolled to, and
    // what is below that: margin, padding, a scroll bar and the border.
    let content = bottom - root.get_bounding_client_rect().top() + f64::from(root.scroll_top());
    let below = root.offset_height() - root.client_height() - root.client_top();
    let height = content + margin_below(root) + px(root, "padding-bottom") + f64::from(below);
    let height = format!("{}px", height.ceil());
    let style = root.style();
    if style.get_property_value("height").ok().as_deref() != Some(&height) {
        let _ = style.set_property("height", &height);
    }
}

/// The margin below the last block of `root`, which may be that of a block at its own end
/// (a list's last entry's), where neither padding nor border is between them.
fn margin_below(root: &Element) -> f64 {
    let mut most = 0f64;
    let mut last = root.last_element_child();
    while let Some(e) = last {
        most = most.max(px(&e, "margin-bottom"));
        let closed = px(&e, "padding-bottom") + px(&e, "border-bottom-width") > 0.0;
        last = e.last_element_child().filter(|_| !closed);
    }
    most
}

/// A length of `e`'s style as it is drawn.
fn px(e: &Element, name: &str) -> f64 {
    (web_sys::window().and_then(|w| w.get_computed_style(e).ok().flatten()))
        .and_then(|s| s.get_property_value(name).ok())
        .and_then(|v| v.trim_end_matches("px").parse().ok())
        .unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    /// The declarations of the rules of `tyr.css` whose selector is `sel`, alone or among
    /// others.
    fn rules(sel: &str) -> Vec<&'static str> {
        let css = include_str!("../../static/tyr.css");
        (css.split('}'))
            .filter_map(|r| r.rsplit_once('{'))
            .filter(|(sels, _)| {
                let sels = sels.rsplit(['{', '/']).next().unwrap_or("");
                sels.split(',').any(|s| s.trim() == sel)
            })
            .map(|(_, body)| body.trim())
            .collect()
    }

    /// <tyr-item id="7d81d625-a30f-4c64-838b-6d17c2b6b5c6" type="unittest">
    /// The view is sized without its content on a screen of 760 px or more, not under it nor
    /// in print, and by size alone, which moves no menu; an item of a document is never left
    /// undrawn (`content-visibility`), which would break its columns, Find and jumps.
    /// <tyr-link type="verifies" target="946b0c8f-53a2-40c7-993a-00047cdd6a49"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_change_beside_the_document_does_not_lay_it_out() {
        let css = include_str!("../../static/tyr.css");
        assert!(
            css.contains("\n@media screen and (min-width: 760px) { .main { contain: size; } }\n")
        );
        let main = rules(".main");
        let contained = main.iter().filter(|r| r.contains("contain:")).count();
        assert_eq!(contained, 1, "{main:?}");
        let item = rules(".doc-item");
        assert!(item.iter().any(|r| r.contains("subgrid")), "{item:?}");
        assert!(!item.iter().any(|r| r.contains("content-visibility")));
    }

    /// <tyr-item id="8f09182c-c0f4-4700-aea6-0f3f0d0421a8" type="unittest">
    /// The text editor is laid out on its own and given its height, which follows every change
    /// in it, between the least and the greatest of its style.
    /// <tyr-link type="verifies" target="946b0c8f-53a2-40c7-993a-00047cdd6a49"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_editor_is_laid_out_alone_and_follows_its_text() {
        let rich = rules(".rich");
        for p in ["contain: strict", "min-height: 220px", "max-height: 70vh"] {
            assert!(rich.iter().any(|r| r.contains(p)), "{p}: {rich:?}");
        }
        assert!(include_str!("../wysiwyg.rs").contains("height::follow(&r);"));
    }
}
