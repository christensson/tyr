//! A paragraph selected whole (a triple click) in the rich editor: the browser takes the
//! place after it along, the start of the next block, and what replaces the paragraph would
//! reach into that block.

use wasm_bindgen::JsCast;
use web_sys::{Element, Node, Range, Text};

use super::{document, el, is_atom, is_block, restore, saved_range};

/// What lies last before a selection's end.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Last {
    /// Something of the line the selection ends in.
    Same,
    /// The text of a line before that one.
    Text,
    /// An empty line before that one.
    Empty,
    /// A table, a code block or another block kept as source, taken along whole.
    Atom,
}

/// Whether the end goes back to the end of the line `last` is in. `all`: the selection
/// starts in the editor itself (Ctrl+A). `nothing`: it would then hold nothing. `puts`:
/// something is put in its place, not only taken out.
fn goes_back(last: Last, all: bool, nothing: bool, puts: bool) -> bool {
    match last {
        _ if all => false,
        Last::Same | Last::Atom => false,
        // Only the break between two lines is selected: it is meant.
        Last::Text => !nothing,
        // An empty line taken out goes with its break.
        Last::Empty => !nothing || puts,
    }
}

/// Before the selection is replaced, taken out or changed: where it ends at the start of a
/// block it holds nothing of, between blocks, or in a table or code block, its end goes back
/// to the end of the last line before that.
pub(super) fn trim(root: &Element, puts: bool) {
    if let Some(r) = saved_range()
        && let Some(r) = trimmed(root, &r, puts)
    {
        restore(&r);
    }
}

fn trimmed(root: &Element, r: &Range, puts: bool) -> Option<Range> {
    let (start, end) = (r.start_container().ok()?, r.end_container().ok()?);
    if r.collapsed() || !root.contains(Some(&start)) || !root.contains(Some(&end)) {
        return None;
    }
    let (last, line) = before(root, &end, r.end_offset().ok()?)?;
    let kind = match () {
        () if el(&last).is_some_and(is_atom) => Last::Atom,
        () if line.is_same_node(Some(&line_of(root, &end))) => Last::Same,
        () if last.node_name() == "BR" => Last::Empty,
        () => Last::Text,
    };
    let to = document()?.create_range().ok()?;
    match last.dyn_ref::<Text>() {
        Some(t) => to.set_end(t, t.length()).ok()?,
        // Before the break that holds an empty line open.
        None if kind == Last::Empty => to.set_end_before(&last).ok()?,
        None => to.set_end_after(&last).ok()?,
    }
    to.set_start(&start, r.start_offset().ok()?).ok()?;
    let held = String::from(to.to_string());
    let nothing = held.replace('\u{200b}', "").is_empty();
    goes_back(kind, start.is_same_node(Some(root)), nothing, puts).then_some(to)
}

/// The text, break, reference or kept block last before the place `at` in `n`, and the line it
/// is in. Of a place in a kept block, before that block.
fn before(root: &Element, n: &Node, at: u32) -> Option<(Node, Node)> {
    let mut n = n.clone();
    if let Some(atom) = atom_of(root, &n) {
        n = atom;
    } else if n.node_type() == Node::TEXT_NODE && at > 0 {
        let line = line_of(root, &n);
        return Some((n, line));
    } else if let Some(k) = at.checked_sub(1)
        && let Some(c) = n.child_nodes().get(k)
    {
        if let Some(leaf) = last_in(&c) {
            let line = line_of(root, &leaf);
            return Some((leaf, line));
        }
        n = c;
    }
    loop {
        while let Some(p) = n.previous_sibling() {
            if let Some(leaf) = last_in(&p) {
                let line = line_of(root, &leaf);
                return Some((leaf, line));
            }
            n = p;
        }
        n = n.parent_node()?;
        if n.is_same_node(Some(root)) {
            return None;
        }
    }
}

/// The last thing shown in `n`, or `n` itself.
fn last_in(n: &Node) -> Option<Node> {
    let held = el(n).is_some_and(|e| {
        e.tag_name() == "BR" || e.get_attribute("contenteditable").as_deref() == Some("false")
    });
    let text = n.node_type() == Node::TEXT_NODE && n.text_content().is_some_and(|t| !t.is_empty());
    if held || text {
        return Some(n.clone());
    }
    let mut kid = n.last_child();
    while let Some(k) = kid {
        if let Some(leaf) = last_in(&k) {
            return Some(leaf);
        }
        kid = k.previous_sibling();
    }
    None
}

/// The kept block that is or holds `n`.
fn atom_of(root: &Element, n: &Node) -> Option<Node> {
    let mut n = n.clone();
    while !n.is_same_node(Some(root)) {
        if el(&n).is_some_and(is_atom) {
            return Some(n);
        }
        n = n.parent_node()?;
    }
    None
}

/// The innermost block or list item around `n`, `n` itself if it is one; else the editor.
fn line_of(root: &Element, n: &Node) -> Node {
    let mut n = n.clone();
    while !n.is_same_node(Some(root)) {
        if el(&n).is_some_and(|e| is_block(&e.tag_name()) || e.tag_name() == "LI") {
            return n;
        }
        match n.parent_node() {
            Some(p) => n = p,
            None => break,
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="a97097e8-f723-45a2-83c4-b5955b8035e4" type="unittest">
    /// A selection that ends at the start of another block, between blocks or in a table or
    /// code block goes back to the end of the paragraph before; one that ends in its own
    /// line, that starts in the editor itself or that takes a kept block along stays. The
    /// break between two lines alone stays selected, and so does an empty line that is taken
    /// out; one that is written over leaves the next line alone.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_paragraph_selected_whole_ends_with_it() {
        for puts in [true, false] {
            assert!(goes_back(Last::Text, false, false, puts));
            for (last, all, nothing) in [
                (Last::Same, false, false),
                (Last::Atom, false, false),
                (Last::Text, true, false),
                (Last::Text, false, true),
            ] {
                assert!(!goes_back(last, all, nothing, puts), "{last:?}");
            }
            // An empty line below a paragraph selected with it.
            assert!(goes_back(Last::Empty, false, false, puts));
        }
        assert!(goes_back(Last::Empty, false, true, true));
        assert!(!goes_back(Last::Empty, false, true, false));
    }

    /// <tyr-item id="2a2314e5-923f-49e1-9c64-914487b82b07" type="unittest">
    /// Whatever changes a selection in the rich editor corrects its end first: typing, a dead
    /// key, Backspace, Delete, Enter, cutting, pasting, a reference and every button of the
    /// toolbar.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_change_corrects_the_selection() {
        let code = include_str!("../wysiwyg.rs");
        let body = |start: &str, end: &str| {
            let at = code.find(start).unwrap_or_else(|| panic!("{start}"));
            let rest = &code[at..];
            rest[..rest.find(end).unwrap_or_else(|| panic!("{end}"))].to_string()
        };
        for (start, end, puts) in [
            (
                "let open = move |p: Popup|",
                "range.set_value(",
                "trim(true);",
            ),
            ("let on_key = move", "// In a list item: Tab", "trim(puts);"),
            ("let on_before = move", "let take_in", "trim(false);"),
            ("let take_in = move", "ev.prevent_default();", "trim(true);"),
            ("let tool = move", "match cmd {", "trim(true);"),
        ] {
            assert!(body(start, end).contains(puts), "{start}");
        }
        let key = body("let on_key = move", "trim(puts);");
        for k in [
            "\"Enter\"",
            "\"Dead\"",
            "\"Backspace\"",
            "\"Delete\"",
            "\"x\"",
        ] {
            assert!(key.contains(k), "{k}");
        }
    }
}
