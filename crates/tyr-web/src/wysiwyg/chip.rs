//! The caret beside a piece that is not edited inside (a formula, a `\$`, a reference), where
//! the browser's own Enter, Backspace and Delete go wrong: a line break left before it, the
//! caret inside it, where nothing can be typed, or the piece gone instead of two
//! paragraphs joined.

use web_sys::{Element, Node, Range};

use super::{caret, caret_block, el, heading_of, is_atom, put_caret, saved_range};

fn is_chip(e: &Element) -> bool {
    e.get_attribute("contenteditable").as_deref() == Some("false") && !is_atom(e)
}

/// Whether `n` starts (`first`) or ends with such a piece, also in marked text.
fn at_edge(n: &Node, first: bool) -> bool {
    let mut kid = if first {
        n.first_child()
    } else {
        own_end(n)
            .checked_sub(1)
            .and_then(|k| n.child_nodes().get(k))
    };
    while let Some(k) = kid {
        if let Some(e) = el(&k) {
            return is_chip(e) || at_edge(&k, first);
        }
        if !blank(&k) {
            return false;
        }
        kid = if first {
            k.next_sibling()
        } else {
            k.previous_sibling()
        };
    }
    false
}

/// Where a block's own text ends: before the lists nested in an item.
fn own_end(n: &Node) -> u32 {
    let kids = n.child_nodes();
    let list = |k: &u32| {
        let kid = kids.get(*k);
        kid.is_some_and(|x| matches!(&*x.node_name(), "UL" | "OL"))
    };
    (0..kids.length()).find(list).unwrap_or(kids.length())
}

fn blank(n: &Node) -> bool {
    let t = n.text_content().unwrap_or_default();
    t.chars().all(|c| c == '\u{200b}')
}

/// Whether nothing of the text is in `r`.
fn nothing(r: &Range) -> bool {
    r.clone_contents().is_ok_and(|f| {
        let held = f.query_selector("[contenteditable], br").ok().flatten();
        held.is_none() && blank(&f)
    })
}

/// Backspace (`back`) at a paragraph's or heading's start, or Delete at its end or at an
/// item's, with such a piece where the two meet: joins them. Whether it did.
pub(super) fn join(root: &Element, back: bool) -> bool {
    let (Some(b), Some(r)) = (caret_block(root), saved_range()) else {
        return false;
    };
    let line = |e: &Element| {
        let tag = e.tag_name();
        !is_atom(e) && (matches!(&*tag, "P" | "DIV") || heading_of(&tag) > 0)
    };
    let item = |e: &Element| {
        let lists = e.query_selector("ul, ol").ok().flatten();
        !back && e.tag_name() == "LI" && lists.is_none()
    };
    let up_to = r.clone_range();
    let _ = match back {
        true => up_to.set_start(&b, 0),
        false => up_to.set_end(&b, b.child_nodes().length()),
    };
    if !r.collapsed() || !nothing(&up_to) {
        return false;
    }
    let (a, b) = match back {
        true => (b.previous_element_sibling(), Some(b)),
        false => (Some(b.clone()), b.next_element_sibling()),
    };
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    let both = line(&a) && line(&b) || item(&a) && b.tag_name() == "LI";
    if !both || !(at_edge(&a, false) || at_edge(&b, true)) {
        return false;
    }
    if blank(&a) {
        // An empty line above goes, the block below stays what it is.
        a.remove();
        put_caret(&Some((b.into(), 0)));
        return true;
    }
    // The break that only held its last line open.
    if let Some(br) = a.last_child().filter(|n| n.node_name() == "BR") {
        let _ = a.remove_child(&br);
    }
    let at = a.child_nodes().length();
    while let Some(n) = b.first_child() {
        let _ = a.append_child(&n);
    }
    b.remove();
    put_caret(&Some((a.into(), at)));
    true
}

/// End (`extend`: with Shift) in a line that ends with such a piece: to that end. The browser
/// goes on to the next paragraph's start. Whether it went.
pub(super) fn to_end(root: &Element, extend: bool) -> bool {
    let Some(b) = caret_block(root).filter(|b| at_edge(b, false)) else {
        return false;
    };
    let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return false;
    };
    let how = if extend { "extend" } else { "move" };
    if sel.modify(how, "forward", "lineboundary").is_err() {
        return false;
    }
    let line = sel.focus_node().and_then(|n| {
        let e = el(&n).cloned().or_else(|| n.parent_element())?;
        e.closest("p, div, li, h1, h2, h3, h4, h5, h6").ok()?
    });
    if !line.is_some_and(|l| l.is_same_node(Some(&b))) {
        let mut end = own_end(&b);
        // Before a nested list the browser types into that list, but not in a text.
        if let Some(sub) = b.child_nodes().get(end).filter(|_| !extend)
            && let Some(d) = super::document()
        {
            let _ = b.insert_before(&d.create_text_node("\u{200b}"), Some(&sub));
            end += 1;
        }
        let _ = match extend {
            true => sel.extend_with_offset(&b, end),
            false => sel.collapse_with_offset(Some(&b), end),
        };
    }
    true
}

/// After a change: the caret out of such a piece, and without the line break the browser puts
/// before one that starts a new paragraph (`split`).
pub(super) fn tidy(root: &Element, split: bool) {
    let Some((n, at)) = caret() else { return };
    if split
        && let Some(b) = caret_block(root)
        && let Some(br) = b.first_child().filter(|f| f.node_name() == "BR")
    {
        let _ = b.remove_child(&br);
        if at_edge(&b, true) {
            put_caret(&Some((b.into(), 0)));
        } else {
            let _ = b.insert_before(&br, b.first_child().as_ref());
            put_caret(&Some((n, at)));
        }
        return;
    }
    let inside = match el(&n) {
        Some(e) => Some(e.clone()),
        None => n.parent_element(),
    };
    let chip = inside.and_then(|e| e.closest("[contenteditable=false]").ok().flatten());
    if let Some(c) = chip.filter(|c| is_chip(c) && root.contains(Some(c)))
        && saved_range().is_some_and(|r| r.collapsed())
        && let Some(p) = c.parent_node()
    {
        let kids = p.child_nodes();
        let k = (0..kids.length()).find(|k| kids.get(*k).is_some_and(|x| x.is_same_node(Some(&c))));
        put_caret(&k.map(|k| (p, k + u32::from(at > 0))));
    }
}
