//! The ⋯ beside a heading and its menu.

use super::*;

/// The ⋯ beside a heading, as HTML; none for the document's title, which has nothing in its
/// menu.
pub fn button(h: &new_item::DrawnHead) -> Option<String> {
    if h.title {
        return None;
    }
    let name = escape(&format!("More for the chapter {}", h.label));
    Some(format!(
        "<button type=\"button\" class=\"icon sm ghost chapter-more\" data-chapter-menu=\"{}\" aria-haspopup=\"menu\" aria-expanded=\"false\" aria-label=\"{name}\" title=\"Move this chapter\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg></button>",
        h.line,
        Icon::Ellipsis.body()
    ))
}

pub(super) fn more(line: usize) -> String {
    format!(".doc [data-chapter-menu=\"{line}\"]")
}

/// The ⋯ of the heading on `line` is pressed: its menu opens, or closes.
pub fn press(line: usize) {
    if close_menu(false) == Some(line) {
        return;
    }
    let (Some(b), Some(doc), Some(menu)) = (find(&more(line)), find(".doc"), find(MENU)) else {
        return;
    };
    let _ = b.set_attribute("aria-expanded", "true");
    let (b, d) = (b.get_bounding_client_rect(), doc.get_bounding_client_rect());
    let height = web_sys::window().and_then(|w| w.inner_height().ok()?.as_f64());
    let below = height.unwrap_or(f64::MAX) - b.bottom();
    let up = crate::builder::menu_up(below, b.top(), 60.0);
    // Its list is as wide as the builder's: from the button's right edge where the left has
    // no room.
    let end = b.left() + 230.0 > d.right();
    let _ = menu.set_attribute("data-line", &line.to_string());
    let _ = menu.set_attribute(
        "style",
        &format!(
            "left: {:.0}px; top: {:.0}px; width: {:.0}px; height: {:.0}px",
            b.left() - d.left(),
            b.top() - d.top(),
            b.width(),
            b.height()
        ),
    );
    menu.set_inner_html(&format!(
        "<div class=\"qb-menu{}{}\" role=\"menu\" aria-label=\"The chapter\"><button type=\"button\" role=\"menuitem\" class=\"sm ghost\" title=\"Move the chapter with its items (tyr doc FILE --move)\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg>Move…</button></div>",
        if up { " up" } else { "" },
        if end { " end" } else { "" },
        Icon::Move.body()
    ));
    focus(".chapter-menu [role=menuitem]".into());
}

pub(super) const MENU: &str = ".doc .chapter-menu";

/// The menu closes, if one is open: the line it was of. `back`: its ⋯ has the keyboard again.
pub(super) fn close_menu(back: bool) -> Option<usize> {
    let menu = find(MENU)?;
    let line = menu.get_attribute("data-line")?.parse().ok()?;
    // Before its entry goes, which would let the focus out once more.
    let _ = menu.remove_attribute("data-line");
    if let Some(b) = find(&more(line)) {
        let _ = b.set_attribute("aria-expanded", "false");
        if back {
            let _ = b.focus();
        }
    }
    menu.set_inner_html("");
    Some(line)
}

/// Where the menu of a heading opens: over the text, beside its ⋯.
pub fn menu() -> AnyView {
    view! {
        <span class="chapter-menu"
            on:click=move |ev| {
                ev.stop_propagation();
                if let Some(line) = close_menu(true) {
                    open(line, false);
                }
            }
            on:keydown=move |ev| {
                let k = ev.key();
                if k == "Escape" || k == "Tab" {
                    close_menu(true);
                }
                // One entry: the arrows stay on it, and choose no text.
                if k == "Escape" || k.starts_with("Arrow") {
                    ev.prevent_default();
                }
                if k != "Tab" {
                    ev.stop_propagation();
                }
            }
            on:focusout=move |ev| {
                let to = ev.related_target().and_then(|t| t.dyn_into::<web_sys::Element>().ok());
                // Its own button closes it by the press.
                let own = |t: web_sys::Element| {
                    matches!(t.closest(".chapter-menu, [data-chapter-menu]"), Ok(Some(_)))
                };
                if !to.is_some_and(own) {
                    close_menu(false);
                }
            }></span>
    }
    .into_any()
}
