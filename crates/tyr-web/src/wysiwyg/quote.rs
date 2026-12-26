//! Quotes in the rich editor: a quote holds paragraphs, so that Enter in it starts another
//! one, and Enter on an empty one leaves it, as an empty item leaves its list.

use web_sys::{Element, Node};

use super::code::top_of;
use super::{caret, caret_block, document, el, is_atom, put_caret, saved_range};

/// The toolbar's Quote (and `/` → Quote): the blocks at the caret or selection become one
/// quote; in a quote, its blocks come out of it. Whether it changed the text.
pub(super) fn quote_at(root: &Element) -> bool {
    let (Some(d), Some(r)) = (document(), saved_range()) else {
        return false;
    };
    let top = |n: Result<Node, _>| n.ok().and_then(|n| top_of(root, &n));
    let at = caret();
    let (Some(first), Some(last)) = (top(r.start_container()), top(r.end_container())) else {
        return false;
    };
    if let Some(q) = el(&first).filter(|e| e.tag_name() == "BLOCKQUOTE") {
        while let Some(n) = q.first_child() {
            let _ = root.insert_before(&n, Some(q));
        }
        q.remove();
        put_caret(&at);
        return true;
    }
    if el(&first).is_some_and(is_atom) {
        return false;
    }
    let Ok(q) = d.create_element("blockquote") else {
        return false;
    };
    let _ = root.insert_before(&q, Some(&first));
    let mut next = Some(first);
    while let Some(n) = next {
        let end = n.is_same_node(Some(&last));
        next = n.next_sibling().filter(|_| !end);
        let _ = q.append_child(&n);
    }
    put_caret(&at);
    true
}

/// Enter on an empty paragraph of a quote: out of the quote, a paragraph after it, what
/// follows in the quote a quote of its own. Whether it did.
pub(super) fn leave(root: &Element) -> bool {
    let Some(p) = caret_block(root).filter(|b| matches!(b.tag_name().as_str(), "P" | "DIV")) else {
        return false;
    };
    let Some(q) = p.parent_element().filter(|q| q.tag_name() == "BLOCKQUOTE") else {
        return false;
    };
    let text = p.text_content().unwrap_or_default().replace('\u{200b}', "");
    if !text.trim().is_empty()
        || p.query_selector("[contenteditable]")
            .ok()
            .flatten()
            .is_some()
    {
        return false;
    }
    let (Some(d), Some(outer)) = (document(), q.parent_node()) else {
        return false;
    };
    // What followed it stays quoted, after it.
    let mut after: Vec<Node> = Vec::new();
    while let Some(n) = after
        .last()
        .map_or_else(|| p.next_sibling(), Node::next_sibling)
    {
        after.push(n);
    }
    let next = q.next_sibling();
    let _ = outer.insert_before(&p, next.as_ref());
    if !after.is_empty()
        && let Ok(rest) = d.create_element("blockquote")
    {
        for n in &after {
            let _ = rest.append_child(n);
        }
        let _ = outer.insert_before(&rest, next.as_ref());
    }
    if q.children().length() == 0 {
        q.remove();
    }
    put_caret(&Some((p.into(), 0)));
    true
}
