//! Code blocks in the rich editor: the toolbar's Code block button, `/` → Code block and
//! the typing rule (```` ``` ```` on an empty line, then Enter or a space). A code block
//! is an atom: its Markdown in a textarea, read back as source.

use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlTextAreaElement, Node};

use super::{document, el, is_atom, is_block};
use crate::md::escape;

/// The fence of a code block holding `code`: three backticks, or one more than the
/// longest run of backticks starting a line of it, so that no line of the code closes it.
pub fn code_fence(code: &str) -> String {
    let longest = (code.lines())
        .map(|l| l.trim_start_matches(' '))
        .filter(|l| l.starts_with("```"))
        .map(|l| l.chars().take_while(|&c| c == '`').count())
        .max()
        .unwrap_or(0);
    "`".repeat(3.max(longest + 1))
}

/// The Markdown of a code block with the language `lang` holding the lines of `texts`
/// (blocks' text, read from the page: zero-width spaces dropped, no-break spaces made
/// spaces, blank lines at either end left out), and where the caret goes: at the end of
/// the opening fence, or with `in_code` at the start of the code.
pub fn code_block(lang: &str, texts: &[String], in_code: bool) -> (String, u32) {
    let code = texts
        .iter()
        .map(|t| t.replace('\u{200b}', "").replace('\u{a0}', " "))
        .collect::<Vec<_>>()
        .join("\n");
    let lines: Vec<&str> = code.lines().map(str::trim_end).collect();
    let first = lines.iter().position(|l| !l.is_empty());
    let last = lines.iter().rposition(|l| !l.is_empty());
    let code = match (first, last) {
        (Some(a), Some(b)) => lines[a..=b].join("\n"),
        _ => String::new(),
    };
    let fence = code_fence(&code);
    let open = format!("{fence}{}", lang.trim());
    let caret = open.encode_utf16().count() + usize::from(in_code);
    (format!("{open}\n{code}\n{fence}"), caret as u32)
}

/// The language typed after a fence that is all of a line's text (```` ```rust ````), or
/// `None` when the text is not such a fence.
pub fn typed_fence(text: &str) -> Option<&str> {
    let lang = text.trim().strip_prefix("```")?;
    (!lang.contains('`')).then(|| lang.trim())
}

/// The textarea of an atom holding `src`, and its Done button, as "Edit source" shows it.
pub(super) fn source_html(src: &str) -> String {
    let rows = src.lines().count().clamp(2, 24) + 1;
    format!(
        "<textarea class=\"atom-src\" rows=\"{rows}\" aria-label=\"Markdown of this block\">{}</textarea><button type=\"button\" class=\"mini atom-done\">Done</button>",
        escape(src)
    )
}

/// A new atom showing `src` as source to edit.
pub(super) fn atom(src: &str) -> Option<Element> {
    let div = document()?.create_element("div").ok()?;
    let _ = div.set_attribute("class", "atom");
    let _ = div.set_attribute("contenteditable", "false");
    let _ = div.set_attribute("data-src", src);
    div.set_inner_html(&source_html(src));
    Some(div)
}

/// Gives the atom's textarea the focus, the caret at UTF-16 offset `at`.
pub(super) fn focus_source(atom: &Element, at: u32) {
    if let Some(t) = atom
        .query_selector("textarea")
        .ok()
        .flatten()
        .and_then(|t| t.dyn_into::<HtmlTextAreaElement>().ok())
    {
        crate::keyboard::give(&t);
        let _ = t.set_selection_range(at, at);
    }
}

/// The child of `root` holding `n` (`n` itself when it is one).
pub(super) fn top_of(root: &Element, n: &Node) -> Option<Node> {
    let mut n = n.clone();
    loop {
        let p = n.parent_node()?;
        if p.is_same_node(Some(root)) {
            return Some(n);
        }
        n = p;
    }
}

/// Whether a top-level node is text a code block can take: loose text, a paragraph or
/// a heading (not an atom, holding no block).
fn plain(n: &Node, headings: bool) -> bool {
    let Some(e) = el(n) else {
        return n.node_type() == Node::TEXT_NODE;
    };
    let tag = e.tag_name();
    let kids = e.children();
    let holds_block =
        (0..kids.length()).any(|i| kids.item(i).is_some_and(|c| is_block(&c.tag_name())));
    (matches!(tag.as_str(), "P" | "DIV")
        || headings && matches!(tag.as_str(), "H1" | "H2" | "H3" | "H4" | "H5" | "H6"))
        && !is_atom(e)
        && !holds_block
}

/// A node's text as shown: line breaks kept, marks dropped, a reference as its label.
fn shown_text(n: &Node) -> String {
    match n.dyn_ref::<web_sys::HtmlElement>() {
        Some(h) => h.inner_text(),
        None => n.text_content().unwrap_or_default(),
    }
}

/// Puts `atom` in place of `nodes` (or after `after`), the caret in it at `at`.
fn place(root: &Element, atom: &Element, replace: &[Node], after: Option<&Node>, at: u32) {
    match (replace.first(), after) {
        (Some(first), _) => {
            if let Some(parent) = first.parent_node() {
                let _ = parent.replace_child(atom, first);
            }
            for n in &replace[1..] {
                if let Some(parent) = n.parent_node() {
                    let _ = parent.remove_child(n);
                }
            }
        }
        (None, Some(a)) => {
            let _ = root.insert_before(atom, a.next_sibling().as_ref());
        }
        (None, None) => {
            let _ = root.append_child(atom);
        }
    }
    focus_source(atom, at);
}

/// The toolbar's Code block (and `/` → Code block): the paragraphs or headings at the
/// caret or selection become one code block of their text; in a list, a quote or another
/// block an empty code block is added after it. Nothing when the caret is not in the
/// editor or is in a block's source. Whether it changed the text.
pub(super) fn code_block_at(root: &Element) -> bool {
    let Some(d) = document() else { return false };
    if d.active_element()
        .is_some_and(|a| a.tag_name() == "TEXTAREA")
    {
        return false;
    }
    let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return false;
    };
    let Some(range) = (sel.range_count() > 0)
        .then(|| sel.get_range_at(0).ok())
        .flatten()
    else {
        return false;
    };
    let (Ok(sc), Ok(ec)) = (range.start_container(), range.end_container()) else {
        return false;
    };
    if !root.contains(Some(&sc)) || !root.contains(Some(&ec)) {
        return false;
    }
    // A caret in the editor itself (an empty editor, beside a block's source): an empty
    // code block there.
    if range.collapsed() && sc.is_same_node(Some(root)) {
        let (src, at) = code_block("", &[], false);
        let Some(a) = atom(&src) else { return false };
        let _ = root.insert_before(
            &a,
            root.child_nodes()
                .get(range.start_offset().unwrap_or(0))
                .as_ref(),
        );
        focus_source(&a, at);
        return true;
    }
    let top = |c: &Node, o: u32| {
        if c.is_same_node(Some(root)) {
            let kids = root.child_nodes();
            kids.get(o).or_else(|| kids.get(o.saturating_sub(1)))
        } else {
            top_of(root, c)
        }
    };
    let (Some(mut first), Some(mut last)) = (
        top(&sc, range.start_offset().unwrap_or(0)),
        top(&ec, range.end_offset().unwrap_or(0)),
    ) else {
        let (src, at) = code_block("", &[], false);
        if let Some(a) = atom(&src) {
            place(root, &a, &[], None, at);
            return true;
        }
        return false;
    };
    // A selection starting at the end of a block leaves that block out; one ending at
    // the start of the next block (a triple click) leaves that one out.
    if !range.collapsed()
        && !first.is_same_node(Some(&last))
        && let Ok(r) = d.create_range()
        && range
            .start_offset()
            .is_ok_and(|o| r.set_start(&sc, o).is_ok())
        && r.set_end(&first, first.child_nodes().length()).is_ok()
        && String::from(r.to_string()).trim().is_empty()
        && let Some(x) = first.next_sibling()
    {
        first = x;
    }
    if !range.collapsed()
        && !first.is_same_node(Some(&last))
        && let Ok(r) = d.create_range()
        && r.set_start(&last, 0).is_ok()
        && range.end_offset().is_ok_and(|o| r.set_end(&ec, o).is_ok())
        && String::from(r.to_string()).trim().is_empty()
        && let Some(p) = last.previous_sibling()
    {
        last = p;
    }
    let mut nodes = vec![first.clone()];
    let mut n = first.clone();
    while !n.is_same_node(Some(&last)) {
        match n.next_sibling() {
            Some(x) => {
                nodes.push(x.clone());
                n = x;
            }
            None => break,
        }
    }
    let whitespace = |n: &Node| {
        n.node_type() == Node::TEXT_NODE && n.text_content().unwrap_or_default().trim().is_empty()
    };
    let convert = nodes.iter().all(|n| plain(n, true));
    let texts: Vec<String> = if convert {
        nodes
            .iter()
            .filter(|n| !whitespace(n))
            .map(shown_text)
            .collect()
    } else {
        Vec::new()
    };
    let (src, at) = code_block("", &texts, false);
    let Some(a) = atom(&src) else { return false };
    if convert {
        place(root, &a, &nodes, None, at);
    } else {
        // An empty list item at the caret (`/` on it) goes: the block takes its place.
        let li = range.collapsed().then(|| super::caret_li(root)).flatten();
        place(root, &a, &[], nodes.last(), at);
        if let Some(li) = li
            && super::li_text(&li).trim().is_empty()
            && li.query_selector("ul, ol").ok().flatten().is_none()
        {
            let list = li.parent_element();
            li.remove();
            if let Some(l) = list.filter(|l| l.children().length() == 0) {
                l.remove();
            }
        }
    }
    true
}

/// The typing rule: a top-level paragraph holding only a fence (```` ``` ````, or with a language
/// on `enter`) becomes a code block. On a space typed after ```` ``` ```` the caret goes
/// to the end of the fence, for a language; on Enter to the code. Whether it did.
pub(super) fn fence_typed(root: &Element, enter: bool) -> bool {
    let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return false;
    };
    if !sel.is_collapsed() {
        return false;
    }
    let Some(top) = sel.anchor_node().and_then(|n| top_of(root, &n)) else {
        return false;
    };
    // Plain text only: not a fence in inline code or bold, nor one line of several.
    let kids = top.child_nodes();
    let text_only = (0..kids.length()).filter_map(|i| kids.get(i)).all(|k| {
        k.node_type() == Node::TEXT_NODE
            || el(&k).is_some_and(|e| e.tag_name() == "BR" && k.next_sibling().is_none())
    });
    if !plain(&top, false) || !text_only {
        return false;
    }
    let text = top
        .text_content()
        .unwrap_or_default()
        .replace('\u{200b}', "")
        .replace('\u{a0}', " ");
    let lang = if enter {
        typed_fence(&text)
    } else {
        (text.trim_start() == "``` ").then_some("")
    };
    let Some(lang) = lang else { return false };
    let (src, at) = code_block(lang, &[], enter);
    let Some(a) = atom(&src) else { return false };
    place(root, &a, &[top], None, at);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rich::{self, Kind};

    /// <tyr-item id="45c9151a-a454-4b91-a899-b10dc737b476" type="unittest">
    /// A code block's fence is three backticks, or longer than any run of backticks that
    /// starts a line of its code, so that the block reads back as one block holding the
    /// code.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_fence_outlasts_the_code() {
        assert_eq!(code_fence(""), "```");
        assert_eq!(code_fence("x"), "```");
        assert_eq!(code_fence("a ```` b"), "```");
        assert_eq!(code_fence("~~~\nx\n~~~"), "```");
        assert_eq!(code_fence("```rust\nx\n```"), "````");
        assert_eq!(code_fence("  `````"), "``````");
        for code in ["", "x", "```rust\nfn f() {}\n```", "~~~\n````\nx"] {
            let (src, _) = code_block("", &[code.to_string()], false);
            let (blocks, _) = rich::blocks(&src);
            assert_eq!(blocks.len(), 1, "{src}");
            assert_eq!(blocks[0].kind, Kind::Atom, "{src}");
            let inner: Vec<&str> = src.lines().collect();
            assert_eq!(inner[1..inner.len() - 1].join("\n"), code, "{src}");
        }
    }

    /// <tyr-item id="48838080-d6ef-4b04-b32c-a162d5b3a41f" type="unittest">
    /// Blocks turned into a code block give one line each (an empty one an empty
    /// block), without zero-width or no-break spaces; the caret goes to the end of the
    /// opening fence, for a language, or to the code's start.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_block_from_texts() {
        let t = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            code_block("", &t(&["let a = 1;", "let b = 2;"]), false),
            ("```\nlet a = 1;\nlet b = 2;\n```".into(), 3)
        );
        assert_eq!(code_block("", &t(&[""]), false), ("```\n\n```".into(), 3));
        assert_eq!(code_block("", &[], false), ("```\n\n```".into(), 3));
        assert_eq!(
            code_block("", &t(&["\u{200b}", "a\u{a0}b  ", "\n"]), false),
            ("```\na b\n```".into(), 3)
        );
        assert_eq!(
            code_block(" rust ", &[], true),
            ("```rust\n\n```".into(), 8)
        );
        assert_eq!(
            code_block("", &t(&["x", "", "y"]), false).0,
            "```\nx\n\ny\n```"
        );
    }

    /// <tyr-item id="4594d38b-9671-48bb-9d83-9a04ba7b0fd4" type="unittest">
    /// A line holding only ```` ``` ````, or a fence with a language after it, is a typed
    /// fence giving that language; text before the fence, or a backtick after it, is not.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn typed_fence_gives_the_language() {
        assert_eq!(typed_fence("```"), Some(""));
        assert_eq!(typed_fence("```rust"), Some("rust"));
        assert_eq!(typed_fence("``` text "), Some("text"));
        assert_eq!(typed_fence("a ```"), None);
        assert_eq!(typed_fence("```x```"), None);
        assert_eq!(typed_fence("``"), None);
    }
}
