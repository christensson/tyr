//! The ⋯ beside a heading and in the document's bar, and its menu.

use super::*;

/// The ⋯ beside a heading, as HTML.
pub fn button(h: &new_item::DrawnHead) -> String {
    let what = if h.title { "title" } else { "chapter" };
    dots(h.line, &format!("More for the {what} {}", h.label))
}

/// The ⋯ of the heading on `line`, or of the document (0).
pub fn dots(line: usize, name: &str) -> String {
    format!(
        "<button type=\"button\" class=\"icon sm ghost chapter-more\" data-chapter-menu=\"{line}\" aria-haspopup=\"menu\" aria-expanded=\"false\" aria-label=\"{0}\" title=\"{0}\">{1}</button>",
        escape(name),
        svg(Icon::Ellipsis)
    )
}

fn svg(i: Icon) -> String {
    format!(
        "<svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg>",
        i.body()
    )
}

pub(super) fn more(line: usize) -> String {
    format!("[data-chapter-menu=\"{line}\"]")
}

pub(super) const TITLE_STAYS: &str = "The document's title stays where it is";

/// The entries of the menu, their words and what each does.
const ENTRIES: [(Kind, &str, Icon, &str); 4] = [
    (
        Kind::New,
        "New chapter…",
        Icon::Plus,
        "A new heading at a place you choose (tyr doc FILE --add)",
    ),
    (
        Kind::Rename,
        "Rename…",
        Icon::Pencil,
        "Another heading; tyr lists the links that lose it (tyr doc FILE --replace)",
    ),
    (
        Kind::Text,
        "Write text…",
        Icon::Paragraph,
        "Text under a heading or beside an item (tyr doc FILE --add)",
    ),
    (
        Kind::Move,
        "Move…",
        Icon::Move,
        "Move the chapter with its items (tyr doc FILE --move)",
    ),
];

/// The menu of the heading on `line`, or of the document (0), as HTML; `title`: that heading
/// is the document's title, which stays.
pub(super) fn entries(line: usize, title: bool) -> String {
    (ENTRIES.iter().enumerate())
        .filter(|(_, e)| line > 0 || e.0 != Kind::Move)
        .map(|(k, (kind, words, icon, tip))| {
            let words = match line == 0 && *kind == Kind::Rename {
                true => "Rename the title…",
                false => words,
            };
            let (off, tip) = match title && *kind == Kind::Move {
                true => (" aria-disabled=\"true\"", TITLE_STAYS),
                false => ("", *tip),
            };
            format!(
                "<button type=\"button\" role=\"menuitem\" class=\"sm ghost\"{off} data-do=\"{k}\" title=\"{tip}\">{}{words}</button>",
                svg(*icon)
            )
        })
        .collect()
}

/// The ⋯ of the heading on `line` is pressed, or the document's (0): its menu opens, or
/// closes.
pub fn press(line: usize) {
    if close_menu(false) == Some(line) {
        return;
    }
    let host = if line == 0 { ".doc-bar" } else { ".doc" };
    let menu = find(&format!("{host} .chapter-menu"));
    let (Some(b), Some(host), Some(menu)) = (find(&more(line)), find(host), menu) else {
        return;
    };
    let _ = b.set_attribute("aria-expanded", "true");
    let (b, d) = (
        b.get_bounding_client_rect(),
        host.get_bounding_client_rect(),
    );
    let height = web_sys::window().and_then(|w| w.inner_height().ok()?.as_f64());
    let below = height.unwrap_or(f64::MAX) - b.bottom();
    let up = crate::builder::menu_up(below, b.top(), 150.0);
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
    let title = (crate::itemize::heads_drawn().iter()).any(|h| h.line == line && h.title);
    menu.set_inner_html(&format!(
        "<div class=\"qb-menu{}{}\" role=\"menu\" aria-label=\"{}\">{}</div>",
        if up { " up" } else { "" },
        if end { " end" } else { "" },
        if line == 0 {
            "The document"
        } else {
            "The chapter"
        },
        entries(line, title)
    ));
    crate::keyboard::to(&[".chapter-menu [role=menuitem]"]);
}

/// The menu that is open.
const MENU: &str = ".chapter-menu[data-line]";

/// The menu closes, if one is open: the line it was of. `back`: its ⋯ has the keyboard again.
pub(super) fn close_menu(back: bool) -> Option<usize> {
    let menu = find(MENU)?;
    let line = menu.get_attribute("data-line")?.parse().ok()?;
    // Before its entry goes, which would let the focus out once more.
    let _ = menu.remove_attribute("data-line");
    if let Some(b) = find(&more(line)) {
        let _ = b.set_attribute("aria-expanded", "false");
        if back {
            crate::keyboard::give(&b);
        }
    }
    menu.set_inner_html("");
    Some(line)
}

/// Where a menu opens: over the text, or the document's bar, at its ⋯.
pub fn menu() -> AnyView {
    view! {
        <span class="chapter-menu"
            on:click=move |ev| {
                ev.stop_propagation();
                let k = crate::itemize::target_with(&ev, "data-do");
                let e = k.and_then(|k| ENTRIES.get(k.parse::<usize>().ok()?));
                if let (Some(e), Some(line)) = (e, close_menu(true)) {
                    open(e.0, line, false);
                }
            }
            on:keydown=move |ev| {
                let k = ev.key();
                if k == "Escape" || k == "Tab" {
                    close_menu(true);
                }
                let now = web_sys::window().and_then(|w| w.document()?.active_element());
                // Round, and past no end: the last entry's next is the first.
                let to = now.and_then(|e| match k.as_str() {
                    "ArrowDown" => e.next_element_sibling().or(e.parent_element()?.first_element_child()),
                    "ArrowUp" => e.previous_element_sibling().or(e.parent_element()?.last_element_child()),
                    "Home" => e.parent_element()?.first_element_child(),
                    "End" => e.parent_element()?.last_element_child(),
                    _ => None,
                });
                if let Some(e) = to.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
                    crate::keyboard::give(&e);
                }
                // The arrows choose no text.
                if k == "Escape" || k.starts_with("Arrow") || k == "Home" || k == "End" {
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
