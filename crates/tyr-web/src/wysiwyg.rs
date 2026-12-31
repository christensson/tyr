//! The WYSIWYG editor (ADR 0021, M5): one `contenteditable` over the blocks of
//! [`crate::rich`]. The browser edits; on every change the editor reads its blocks back
//! (only the structure it knows: paragraphs, headings, lists, quotes, bold, italic, code,
//! links, references; anything else is dropped, so pasted HTML is sanitized by
//! construction) and writes Markdown, keeping each block it did not change byte for byte.
//! Atoms (code, tables, tyr blocks…) are shown rendered and edited as source.
//!
//! Keys: Ctrl+K (or `@`) inserts a reference, `/` in an empty line opens the block menu,
//! `# `, `- `, `1. `, `> ` start a heading, a list or a quote, ```` ``` ```` alone in a
//! paragraph then Enter or a space a code block, `**x**` and `` `x` `` as typed and Ctrl+B
//! and Ctrl+I mark text, Ctrl+Enter saves. A key of an item written as plain text is
//! underlined (the check's `plain-key`), with "Make a reference".

use crate::prelude::*;
use tyr_core::api::wire::FindArgs;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement, Node};

use crate::icons::{Icon, icon};
use crate::md::escape;
use crate::rich::{self, Inline, Kind};
use crate::state::store;

mod chip;
mod code;
mod height;
mod history;
mod mark;
mod paste;
mod quote;
mod read;
mod select;

use read::{el, is_atom, is_block, read_back, unnest};

/// The editor's keys, for the help. None needs AltGr on a Nordic keyboard (`@` does, so
/// Ctrl+K does the same; ```` ``` ```` is typed text, and the toolbar's Code block does
/// the same).
pub const EDITOR_KEYS: &[(&str, &str)] = &[
    ("Ctrl+K, @", "in the editor: insert a reference to an item"),
    (
        "/",
        "in the editor, on an empty line: headings, lists, code, tables, lists of items",
    ),
    ("Ctrl+B, Ctrl+I", "in the editor: bold, italic"),
    (
        "**x**, `x`",
        "in the editor, typed: bold, code; Ctrl+Z takes it back to what was typed",
    ),
    (
        "# - 1. > ```",
        "in the editor, at a line's start, then a space: heading, list, quote; ``` alone \
         in a paragraph, then Enter or a space: code block",
    ),
    (
        "Tab, Shift+Tab",
        "in the editor, in a list: nest the item, move it out (at the top: a paragraph)",
    ),
    (
        "Enter, Backspace",
        "in the editor: on an empty item, or at an item's start, move it out of its list; \
         Enter on an empty line of a quote leaves it",
    ),
    (
        "Shift+Enter",
        "in the editor: a line break in the paragraph",
    ),
    (
        "Ctrl+Z, Ctrl+Shift+Z, Ctrl+Y",
        "in the editor: undo, redo (in a block's source, its text's)",
    ),
    ("Ctrl+Enter", "save the text"),
];

/// How an item's key or title is found for a reference's label; `target` as
/// [`crate::finder::value`] gives it.
fn label(target: &str) -> String {
    let s = store();
    if let Some((_, id)) = target.rsplit_once(':') {
        return match untrack(|| crate::finder::known(target)) {
            Some(i) => i.key.unwrap_or(i.short_id),
            None => id.chars().take(8).collect(),
        };
    }
    s.index.with_untracked(|i| {
        i.named(target)
            .map(|r| r.name())
            .unwrap_or_else(|| target.chars().take(8).collect())
    })
}

/// The id of an item of this project with this key.
fn key_id(key: &str) -> Option<String> {
    store()
        .index
        .with_untracked(|i| i.by_key.get(key).map(|&n| i.rows[n].id.clone()))
}

/// Text as HTML, a key of an item written as plain text underlined.
fn text_html(t: &str, is_key: &dyn Fn(&str) -> bool) -> String {
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let w = word.trim_end_matches(['-', '.']);
        let rest = &word[w.len()..];
        if w.chars().any(|c| c.is_ascii_digit()) && is_key(w) {
            out.push_str(&format!(
                "<span class=\"pk\" data-key=\"{0}\" title=\"{0} is written as text: click to make it a reference\">{0}</span>{1}",
                escape(w),
                escape(rest)
            ));
        } else {
            out.push_str(&escape(word));
        }
        word.clear();
    };
    for c in t.chars() {
        if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push_str(&escape(&c.to_string()));
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Runs as HTML the editor reads back.
pub fn inline_html(
    runs: &[Inline],
    is_key: &dyn Fn(&str) -> bool,
    label: &dyn Fn(&str) -> String,
) -> String {
    let mut out = String::new();
    for r in runs {
        match r {
            Inline::Text { text, bold, italic } => {
                let mut h = text_html(text, is_key);
                if *italic {
                    h = format!("<em>{h}</em>");
                }
                if *bold {
                    h = format!("<strong>{h}</strong>");
                }
                out.push_str(&h);
            }
            Inline::Code(c) => out.push_str(&format!("<code>{}</code>", escape(c))),
            Inline::Link { text, href } => out.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                escape(href),
                escape(text)
            )),
            Inline::Ref(src) => {
                let (target, project, text) = rich::ref_parts(src);
                // Another project's item is not in the index: its reference's own words.
                let shown = match project {
                    Some(_) if !text.is_empty() => text.to_string(),
                    Some(p) => label(&format!("{p}:{target}")),
                    None => label(target),
                };
                out.push_str(&format!(
                    "<span class=\"ref\" contenteditable=\"false\" data-src=\"{}\">{}</span>",
                    escape(src),
                    escape(&shown)
                ));
            }
            Inline::AsWritten(src) => {
                let (shown, tip) = match src.as_str() {
                    r"\$" => ("$", "A dollar sign, written \\$"),
                    f => (f, "A formula, kept as written: Markdown changes it"),
                };
                out.push_str(&format!(
                    "<span class=\"as-written\" contenteditable=\"false\" data-src=\"{}\" title=\"{tip}\">{}</span>",
                    escape(src),
                    escape(shown)
                ));
            }
            Inline::Break => out.push_str("<br>"),
            Inline::Marked { bold, italic, of } => {
                let mut h = inline_html(std::slice::from_ref(of), is_key, label);
                if *italic {
                    h = format!("<em>{h}</em>");
                }
                if *bold {
                    h = format!("<strong>{h}</strong>");
                }
                out.push_str(&h);
            }
            Inline::NewRef(id) => out.push_str(&format!(
                "<span class=\"ref\" contenteditable=\"false\" data-new-ref=\"{}\">{}</span>",
                escape(id),
                escape(&label(id))
            )),
        }
    }
    out
}

/// The text as the editor's HTML: each block an element carrying its source and the gap
/// before it, so that an unchanged block is written back as it was; and what precedes
/// the first block and follows the last.
pub fn editor_html(
    md: &str,
    is_key: &dyn Fn(&str) -> bool,
    label: &dyn Fn(&str) -> String,
    atom: &dyn Fn(&str) -> String,
) -> (String, String, String) {
    let (blocks, tail) = rich::blocks(md);
    let mut out = String::new();
    for (k, b) in blocks.iter().enumerate() {
        let attrs = format!(
            " data-b=\"{k}\" data-gap=\"{}\" data-src=\"{}\"",
            escape(&b.gap),
            escape(&b.src)
        );
        let content = rich::editable(b).then(|| rich::content(b)).flatten();
        let h = |runs: &[Inline]| inline_html(runs, is_key, label);
        let html = match (b.kind, content) {
            (Kind::Paragraph, Some(c)) => format!("<p{attrs}>{}</p>", h(&c[0])),
            (Kind::Heading(n), Some(c)) => format!("<h{n}{attrs}>{}</h{n}>", h(&c[0])),
            (Kind::Quote, Some(c)) => {
                let parts: String = c.iter().map(|p| format!("<p>{}</p>", h(p))).collect();
                format!("<blockquote{attrs}>{parts}</blockquote>")
            }
            (Kind::List { .. }, Some(_)) => match rich::list_items(&b.src) {
                Some(items) => list_html(&items, &format!("{attrs}{}", list_start(&b.src)), &h),
                None => String::new(),
            },
            _ => atom_html(&attrs, &atom(&b.src)),
        };
        out.push_str(&html);
    }
    if blocks.is_empty() {
        out.push_str("<p><br></p>");
    }
    let lead = blocks.first().map(|b| b.gap.clone()).unwrap_or_default();
    (out, lead, tail)
}

/// A block the editor shows rendered and edits as source, with `attrs`, `html` its view.
fn atom_html(attrs: &str, html: &str) -> String {
    format!(
        "<div class=\"atom\" contenteditable=\"false\"{attrs}><button type=\"button\" class=\"mini atom-edit\" title=\"Edit this block as Markdown\">Edit source</button><div class=\"md\">{html}</div></div>"
    )
}

/// An atom's view: a list or table of items not filled yet says so, anything else is
/// rendered, but a formula as written, which the views do not draw.
fn atom_view(src: &str) -> String {
    let lines: Vec<&str> = src.split('\n').collect();
    if tyr_core::markdown::math_block(&lines, 0).is_some() {
        return format!("<pre class=\"code\"><code>{}</code></pre>", escape(src));
    }
    crate::md::unfilled(src).unwrap_or_else(|| crate::shell::markdown(src, false))
}

/// The `start` of a numbered list whose first number is not 1, as the viewer draws it
/// (writing the list back keeps the number).
fn list_start(src: &str) -> String {
    match src.lines().next().and_then(crate::md::list_marker) {
        Some((m, _)) if m.ordered() && m.start != 1 => format!(" start=\"{}\"", m.start),
        _ => String::new(),
    }
}

/// A list as nested `<ul>`/`<ol>`, a sublist inside the item above it; `attrs` on the
/// outer list.
fn list_html(items: &[rich::Item], attrs: &str, h: &dyn Fn(&[Inline]) -> String) -> String {
    let tag = |i: &rich::Item| if i.ordered { "ol" } else { "ul" };
    let mut out = String::new();
    let mut open: Vec<&str> = Vec::new();
    for (k, it) in items.iter().enumerate() {
        if k == 0 {
            out.push_str(&format!("<{}{attrs}>", tag(it)));
            open.push(tag(it));
        } else if it.depth > items[k - 1].depth {
            out.push_str(&format!("<{}>", tag(it)));
            open.push(tag(it));
        } else {
            out.push_str("</li>");
            for _ in it.depth..items[k - 1].depth {
                if let Some(t) = open.pop() {
                    out.push_str(&format!("</{t}></li>"));
                }
            }
        }
        out.push_str(&format!("<li>{}", h(&it.runs)));
    }
    if !items.is_empty() {
        out.push_str("</li>");
    }
    while let Some(t) = open.pop() {
        out.push_str(&format!("</{t}>"));
        if !open.is_empty() {
            out.push_str("</li>");
        }
    }
    out
}

fn document() -> Option<web_sys::Document> {
    web_sys::window()?.document()
}

fn exec(cmd: &str, value: &str) {
    if let Some(d) = document().and_then(|d| d.dyn_into::<web_sys::HtmlDocument>().ok()) {
        let _ = d.exec_command_with_show_ui_and_value(cmd, false, value);
    }
}

/// The innermost block holding the caret (a paragraph, heading, list item…), if the
/// caret is in the editor.
fn caret_block(root: &Element) -> Option<Element> {
    let sel = web_sys::window()?.get_selection().ok()??;
    let mut n: Node = sel.anchor_node()?;
    let mut found: Option<Element> = None;
    loop {
        if n.is_same_node(Some(root)) {
            return found;
        }
        if found.is_none()
            && let Some(e) = el(&n)
            && (is_block(&e.tag_name()) || e.tag_name() == "LI")
        {
            found = Some(e.clone());
        }
        n = n.parent_node()?;
    }
}

/// The list item holding the caret (the innermost), in the editor and not in an atom.
fn caret_li(root: &Element) -> Option<Element> {
    let sel = web_sys::window()?.get_selection().ok()??;
    let n = sel.anchor_node()?;
    let e = match el(&n) {
        Some(e) => e.clone(),
        None => n.parent_element()?,
    };
    let li = e.closest("li").ok()??;
    (root.contains(Some(&li)) && li.closest(".atom").ok().flatten().is_none()).then_some(li)
}

/// The caret, to put back after the blocks around it moved (the nodes stay the same).
fn caret() -> Option<(Node, u32)> {
    let sel = web_sys::window()?.get_selection().ok()??;
    Some((sel.anchor_node()?, sel.anchor_offset()))
}

fn put_caret(at: &Option<(Node, u32)>) {
    if let (Some((n, o)), Some(sel)) = (
        at,
        web_sys::window().and_then(|w| w.get_selection().ok().flatten()),
    ) {
        let _ = sel.collapse_with_offset(Some(n), *o);
    }
}

/// The caret at the start of the text in the editor `e` (rich, or a text area), below the
/// heading it starts with, which is the item's title.
pub fn caret_below_title(e: &Element) {
    if let Some(t) = e.dyn_ref::<web_sys::HtmlTextAreaElement>() {
        // Placed already, where it was in the rich text ([`rich_editor`] turning to
        // Markdown).
        if t.has_attribute("data-placed") {
            let _ = t.remove_attribute("data-placed");
            return;
        }
        let at = below_title(&t.value());
        let _ = t.set_selection_range(at, at);
        return;
    }
    let first = e.first_element_child();
    let block = first
        .as_ref()
        .filter(|f| heading_of(&f.tag_name()) > 0)
        .and_then(Element::next_element_sibling)
        .filter(|n| !is_atom(n))
        .or(first);
    if let Some(b) = block {
        put_caret(&Some((b.into(), 0)));
    }
}

/// A line to type in below the title, where nothing or a block kept as source follows it:
/// an empty paragraph, which is not written.
fn line_below_title(root: &Element) {
    if let Some(t) = root
        .first_element_child()
        .filter(|f| heading_of(&f.tag_name()) > 0)
        && t.next_element_sibling().is_none_or(|n| is_atom(&n))
        && let Some(p) = document().and_then(|d| d.create_element("p").ok())
    {
        p.set_inner_html("<br>");
        let _ = t.after_with_node_1(&p);
    }
}

/// Where the text below a heading on the first line starts (0 without one), counted as a
/// text area counts.
fn below_title(t: &str) -> u32 {
    if !t.starts_with('#') {
        return 0;
    }
    let below = (t.split_inclusive('\n').skip(1)).skip_while(|l| l.trim().is_empty());
    let left: usize = below.map(|l| l.encode_utf16().count()).sum();
    (t.encode_utf16().count() - left) as u32
}

/// An item's own text, without its nested lists and the zero-width space that holds a
/// caret in an empty item.
fn li_text(li: &Element) -> String {
    let mut t = String::new();
    let kids = li.child_nodes();
    for j in 0..kids.length() {
        if let Some(n) = kids.get(j)
            && !el(&n).is_some_and(|x| matches!(x.tag_name().as_str(), "UL" | "OL"))
        {
            t.push_str(&n.text_content().unwrap_or_default());
        }
    }
    t.replace('\u{200b}', "")
}

/// Whether the caret stands at the start of the item's own text (nothing selected).
fn at_li_start(li: &Element) -> bool {
    let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return false;
    };
    if !sel.is_collapsed() {
        return false;
    }
    let (Some(d), Some((n, o))) = (document(), caret()) else {
        return false;
    };
    let Ok(r) = d.create_range() else {
        return false;
    };
    if r.set_start(li, 0).is_err() || r.set_end(&n, o).is_err() {
        return false;
    }
    String::from(r.to_string())
        .replace('\u{200b}', "")
        .is_empty()
}

/// Nests the item in the one above it, at the end of that item's own list of the same
/// kind (made when it has none). The first item of a list stays: there is nothing to
/// nest it in.
fn indent_li(li: &Element) -> bool {
    let Some(prev) = li
        .previous_element_sibling()
        .filter(|p| p.tag_name() == "LI")
    else {
        return false;
    };
    let Some(list) = li.parent_element() else {
        return false;
    };
    let at = caret();
    let tag = list.tag_name().to_lowercase();
    let sub = match prev.last_element_child() {
        Some(x) if x.tag_name() == list.tag_name() => x,
        _ => match document().and_then(|d| d.create_element(&tag).ok()) {
            Some(x) => {
                let _ = prev.append_child(&x);
                x
            }
            None => return false,
        },
    };
    let _ = sub.append_child(li);
    put_caret(&at);
    true
}

/// Moves the item one level out: after the item it was nested in, taking the items
/// after it along as its own nested list. At the top it becomes a paragraph between
/// the list's two halves, its nested lists after it.
fn outdent_li(li: &Element) {
    let (Some(list), Some(d)) = (li.parent_element(), document()) else {
        return;
    };
    let at = caret();
    let tag = list.tag_name().to_lowercase();
    let mut after: Vec<Element> = Vec::new();
    let mut n = li.next_element_sibling();
    while let Some(x) = n {
        n = x.next_element_sibling();
        after.push(x);
    }
    let parent_li = list.parent_element().filter(|p| p.tag_name() == "LI");
    if let Some(up) = parent_li {
        if !after.is_empty()
            && let Ok(sub) = d.create_element(&tag)
        {
            for x in &after {
                let _ = sub.append_child(x);
            }
            let _ = li.append_child(&sub);
        }
        if let Some(outer) = up.parent_node() {
            let _ = outer.insert_before(li, up.next_sibling().as_ref());
        }
    } else {
        let Ok(p) = d.create_element("p") else { return };
        let mut subs: Vec<Node> = Vec::new();
        let kids = li.child_nodes();
        let nodes: Vec<Node> = (0..kids.length()).filter_map(|i| kids.get(i)).collect();
        for k in nodes {
            if el(&k).is_some_and(|x| matches!(x.tag_name().as_str(), "UL" | "OL")) {
                subs.push(k);
            } else {
                let _ = p.append_child(&k);
            }
        }
        if p.child_nodes().length() == 0 {
            let _ = p.append_child(&d.create_text_node("\u{200b}"));
        }
        let Some(outer) = list.parent_node() else {
            return;
        };
        let next = list.next_sibling();
        let _ = outer.insert_before(&p, next.as_ref());
        // The item's own nested lists, then the rest of the list, after the paragraph.
        for sub in subs {
            let _ = outer.insert_before(&sub, next.as_ref());
        }
        if !after.is_empty()
            && let Ok(rest) = d.create_element(&tag)
        {
            for x in &after {
                let _ = rest.append_child(x);
            }
            let _ = outer.insert_before(&rest, next.as_ref());
        }
        li.remove();
        let empty = p
            .text_content()
            .unwrap_or_default()
            .replace('\u{200b}', "")
            .is_empty();
        // The caret was in the item itself (or it is empty): at the paragraph's start.
        let in_li = at.as_ref().is_none_or(|(n, _)| n.is_same_node(Some(li)));
        if empty || in_li {
            if let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) {
                let _ = sel.collapse_with_offset(Some(&p), 0);
            }
            if list.children().length() == 0 {
                list.remove();
            }
            return;
        }
    }
    if list.children().length() == 0 {
        list.remove();
    }
    put_caret(&at);
}

/// Whether the caret follows a character that is not a space, in the same text.
fn word_before_caret() -> bool {
    let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) else {
        return false;
    };
    let (Some(n), o) = (sel.anchor_node(), sel.anchor_offset()) else {
        return false;
    };
    if n.node_type() != Node::TEXT_NODE || o == 0 {
        return false;
    }
    let t: Vec<u16> = n
        .text_content()
        .unwrap_or_default()
        .encode_utf16()
        .collect();
    t.get(o as usize - 1)
        .and_then(|&u| char::from_u32(u as u32))
        .is_some_and(|c| !c.is_whitespace() && c != '\u{200b}')
}

fn saved_range() -> Option<web_sys::Range> {
    let sel = web_sys::window()?.get_selection().ok()??;
    (sel.range_count() > 0)
        .then(|| sel.get_range_at(0).ok())
        .flatten()
}

fn restore(r: &web_sys::Range) {
    if let Some(sel) = web_sys::window().and_then(|w| w.get_selection().ok().flatten()) {
        let _ = sel.remove_all_ranges();
        let _ = sel.add_range(r);
    }
}

/// Put `node` where the range is, and the caret after it.
fn insert_at(r: &web_sys::Range, node: &Node) {
    let _ = r.delete_contents();
    let _ = r.insert_node(node);
    let _ = r.set_start_after(node);
    r.collapse_with_to_start(true);
    restore(r);
}

/// A reference chip for a new reference to `id` (`PROJECT:ID` in another project).
fn chip(id: &str) -> Option<Element> {
    let e = document()?.create_element("span").ok()?;
    let _ = e.set_attribute("class", "ref");
    let _ = e.set_attribute("contenteditable", "false");
    let _ = e.set_attribute("data-new-ref", id);
    e.set_text_content(Some(&label(id)));
    Some(e)
}

/// What a popup of the editor is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Popup {
    /// The item picker; `at`: opened by typing `@`, which it types when closed.
    Picker { at: bool },
    /// The block menu, opened by `/`.
    Blocks,
}

/// What the block menu offers (Heading 4 only with heading levels: in prose).
const BLOCK_MENU: &[(&str, &str)] = &[
    ("h1", "Heading 1"),
    ("h2", "Heading 2"),
    ("h3", "Heading 3"),
    ("h4", "Heading 4"),
    ("ul", "Bulleted list"),
    ("ol", "Numbered list"),
    ("quote", "Quote"),
    ("code", "Code block"),
    ("table", "Table"),
    ("ref", "Reference to an item…"),
    ("list", "List of items (or a query)…"),
    ("items-table", "Table of items…"),
];

/// The levels the toolbar offers with `levels` (a document's prose): the block's tag, its
/// icon (Lucide's heading-n), and its tooltip, also its name for a screen reader. The
/// outline lists levels 1–3; level 4 is for a sub-section it leaves out.
pub const LEVELS: [(&str, Icon, &str); 4] = [
    (
        "h1",
        Icon::Heading1,
        "Heading 1 (# at a line's start); again: a paragraph",
    ),
    (
        "h2",
        Icon::Heading,
        "Heading 2 (## at a line's start); again: a paragraph",
    ),
    (
        "h3",
        Icon::Heading3,
        "Heading 3 (### at a line's start); again: a paragraph",
    ),
    (
        "h4",
        Icon::Heading4,
        "Heading 4 (#### at a line's start), not in the outline; again: a paragraph",
    ),
];

/// The heading level of a block's tag (`H2` → 2), 0 for any other block.
pub fn heading_of(tag: &str) -> u8 {
    match tag.as_bytes() {
        [b'H', d @ b'1'..=b'6'] => d - b'0',
        _ => 0,
    }
}

/// The headings an editor offers.
#[derive(Clone, Copy, PartialEq)]
pub enum Headings {
    /// A document's prose: one button per level of [`LEVELS`], the one at the caret
    /// pressed, and `/` offers Heading 4 too.
    Levels,
    /// An item's text, its title the heading it starts with.
    One,
    /// The text of an item whose title is asked for beside it: a heading anywhere but
    /// first, where it would be the title a second time.
    Below,
}

/// Whether the caret is in the first block of the editor `root`, or in none yet.
fn in_first_block(root: &Element) -> bool {
    match (caret_block(root), root.first_element_child()) {
        (Some(b), Some(first)) => first.contains(Some(&b)),
        _ => true,
    }
}

/// A number of its own for each editor, so that two open at once (an item's and a
/// document's prose) never share an element id.
fn editor_number() -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The editor of `text` with its choice of **Rich text | Markdown** (`rich`): [`rich_editor`],
/// or a box with the text as written, `rows` high (0: as its style has it). One for every
/// form, so that the wasm holds it once. `cr`: the text has CR LF, edited as Markdown only.
#[allow(clippy::too_many_arguments)]
pub fn text_box(
    rich: RwSignal<bool>,
    text: RwSignal<String>,
    label: Signal<String>,
    changed: Callback<String>,
    save: Callback<()>,
    refs_in: Option<(String, String)>,
    headings: Headings,
    (cr, rows): (Signal<bool>, usize),
) -> AnyView {
    view! {
        {crate::edit::mode_switch(rich, cr)}
        {part(move || if rich.get() {
            rich_editor(text, label, changed, save, refs_in.clone(), headings)
        } else {
            view! {
                <textarea class="plain" rows=(rows > 0).then_some(rows) spellcheck="true" aria-label=move || label.get()
                    prop:value=move || text.get()
                    on:input=move |ev| { changed.try_run(event_target_value(&ev)); }
                    on:keydown=move |ev| {
                        if ev.key() == "Enter" && (ev.ctrl_key() || ev.meta_key()) {
                            ev.prevent_default();
                            save.try_run(());
                        }
                    }></textarea>
            }.into_any()
        })}
    }
    .into_any()
}

/// The editor in `wrap` takes the keys: at first, and after a switch of `rich`.
pub fn takes_keys(rich: RwSignal<bool>, wrap: NodeRef<leptos::html::Div>) {
    crate::effects::effect(move || {
        rich.track();
        if wrap.get().is_none() {
            return;
        }
        let focus = move || {
            let e = wrap.try_get_untracked().flatten();
            let e = e.and_then(|w| w.query_selector(".rich, textarea").ok().flatten());
            let e = e.and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok());
            e.inspect(crate::keyboard::give).is_some()
        };
        crate::keyboard::drawn(focus);
    });
}

/// What a rich text holds, and where the caret is in it, for the editor drawn again.
#[derive(Clone)]
pub struct Content {
    step: history::Step,
    text: String,
}

/// The words of a text, for whether two say the same: a space typed last is in neither's
/// Markdown.
fn words_in(e: &Element) -> String {
    let t = e.text_content().unwrap_or_default();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn content(editor: &Element) -> Content {
    Content {
        step: history::step(editor, Default::default()),
        text: words_in(editor),
    }
}

/// The caret in `editor` where `c` has it, with the space typed last; at the end of a text
/// that is another one by now.
pub fn put_back(editor: &Element, c: &Content) {
    let mut step = c.step.clone();
    if words_in(editor) != c.text {
        step.html = editor.inner_html();
        step.at = None;
    }
    history::show(editor, &step);
}

/// The rich editor of `text`. `changed` gets the Markdown after each change; `save` runs
/// on Ctrl+Enter. `refs`: the file the text is written in, whose references, lists and
/// tables `check --fix` writes after the save; `/`'s List of items… and Table of items…
/// open the builder, which inserts the block's tags at the caret. Without it (a field's
/// value, ADR 0027) it offers no references at all: a field holds none.
///
/// The handlers are `Callback`s, not generic closures: each caller's closure types would
/// copy the whole editor into the wasm. They run with `try_run`: a blur may come after
/// the editor's owner is gone.
///
/// `headings`: which it offers ([`Headings`]).
pub fn rich_editor(
    text: RwSignal<String>,
    label_text: Signal<String>,
    changed: Callback<String>,
    save: Callback<()>,
    refs_in: Option<(String, String)>,
    headings: Headings,
) -> AnyView {
    let s = store();
    let levels = headings == Headings::Levels;
    let refs = refs_in.is_some();
    // The builder open at the caret (`/` List of items…, Table of items…).
    let inserting = RwSignal::new(None::<crate::build::Kind>);
    let root = NodeRef::<leptos::html::Div>::new();
    let wrap = NodeRef::<leptos::html::Div>::new();
    let n = editor_number();
    let list_id = format!("popup-list-{n}");
    let opt_id = move |k: usize| format!("popup-opt-{n}-{k}");
    // The heading level at the caret (0: not in a heading), for the level buttons.
    let level = RwSignal::new(0u8);
    // No heading where the caret is: in the first block below a title of its own.
    let no_heading = RwSignal::new(headings == Headings::Below);
    let read_level = move || {
        if headings == Headings::Below {
            let first = (root.try_get_untracked().flatten()).is_none_or(|r| in_first_block(&r));
            if no_heading.try_get_untracked() != Some(first) {
                no_heading.try_set(first);
            }
        }
        if !levels {
            return;
        }
        // Also run after a key closed the editor: then it does nothing.
        let at = root
            .try_get_untracked()
            .flatten()
            .and_then(|r| caret_block(&r))
            .map_or(0, |b| heading_of(&b.tag_name()));
        if level.try_get_untracked() != Some(at) {
            level.try_set(at);
        }
    };
    // The Markdown the editor shows, and what follows its last block.
    let shown = StoredValue::new(String::new());
    let tail = StoredValue::new((String::new(), String::new()));
    let range = StoredValue::new_local(None::<web_sys::Range>);
    let popup = RwSignal::new(None::<(Popup, f64, f64)>);
    let query = RwSignal::new(String::new());
    let chosen = RwSignal::new(0usize);
    // The row the arrows went to stays chosen while others come; `entered`: Enter was
    // pressed before the answer to what is typed, whose best is then taken.
    let held = StoredValue::new(String::new());
    let entered = RwSignal::new(false);
    let plain_key = RwSignal::new(None::<(String, f64, f64)>);
    let is_key = move |w: &str| s.index.with_untracked(|i| i.by_key.contains_key(w));
    let render = move |md: &str| {
        let Some(r) = root.get_untracked() else {
            return;
        };
        let (html, l, t) = editor_html(md, &is_key, &label, &atom_view);
        r.set_inner_html(&html);
        shown.set_value(md.to_string());
        tail.set_value((l, t));
    };
    // Its own undo ([`history`]): the content after each change, and the kind of the typing
    // that made it, set just before.
    let steps = StoredValue::new_local(history::History::default());
    let typing = StoredValue::new(None::<(String, bool)>);
    // While a paste takes out what was selected.
    let busy = StoredValue::new(false);
    // What this editor cannot keep is edited as Markdown, in the text area of the form it is
    // in, with the reason above it; the keyboard goes along.
    let mode = use_context::<crate::edit::EditorMode>();
    let as_markdown = move |why: String, md: Option<String>| {
        let Some(mode) = mode else { return };
        let form = wrap.get_untracked().and_then(|w| w.parent_element());
        let r = root.get_untracked();
        let had = (document().and_then(|d| d.active_element()))
            .is_some_and(|a| r.as_ref().is_some_and(|r| r.contains(Some(&a))));
        // The caret goes along: what is typed next belongs where it was.
        let at = r.filter(|_| had).zip(md).map(|(r, md)| {
            if let (Some(rg), Some(d)) = (saved_range(), document()) {
                rg.collapse();
                let _ = rg.insert_node(&d.create_text_node(&rich::CARET.to_string()));
            }
            let t = tail.get_value();
            let at = rich::caret_in(&md, &rich::assemble(&read_back(&r), &t.0, &t.1));
            (md, at)
        });
        mode.why.set(Some(why));
        mode.rich.set(false);
        if had {
            let area = move || {
                let e = form.as_ref()?.query_selector("textarea").ok().flatten()?;
                let e = e.dyn_into::<web_sys::HtmlTextAreaElement>().ok()?;
                crate::keyboard::give(&e);
                if let Some((md, at)) = &at {
                    // Its text first: given later, it would take the caret to its end.
                    e.set_value(md);
                    let _ = e.set_selection_range(*at, *at);
                    let _ = e.set_attribute("data-placed", "");
                }
                Some(())
            };
            // At once, before the next key, if it is there already.
            crate::keyboard::drawn(move || area().is_some());
        }
    };
    // A change made while a character was composed is looked at once it is there.
    let due = StoredValue::new(false);
    // Also called after the editor closed (a blur as it goes): then it does nothing.
    let emit = move || {
        let Some(Some(r)) = root.try_get_untracked() else {
            return;
        };
        let (Some(t), Some(was)) = (tail.try_get_value(), shown.try_get_value()) else {
            return;
        };
        let read = read_back(&r);
        let md = rich::assemble(&read, &t.0, &t.1);
        // Not while a character is being composed: the browser needs its text left alone,
        // and half of one is no step.
        let how = typing.try_update_value(Option::take).flatten();
        let composing = how.as_ref().is_some_and(|(_, composing)| *composing);
        if !composing {
            let step = history::step(&r, t);
            let block = step.at.as_ref().and_then(|p| p[0].0.first().copied());
            let how = how.map(|(k, _)| (k, block.into_iter().collect()));
            steps.try_update_value(|s| s.record(step, how, js_sys::Date::now()));
        }
        let look = !composing && due.try_get_value() == Some(true);
        due.try_set_value(composing && (md != was || due.get_value()));
        if md != was || look {
            if md != was {
                shown.set_value(md.clone());
                changed.try_run(md.clone());
            }
            // Words on the page that are not in what is written: never without a word.
            if !composing && let Some(word) = rich::lost(&read, &read::shown_words(&r)) {
                as_markdown(
                    format!(
                        "Rich text could not write all of your text as shown (near “{word}”). Check it here before you save."
                    ),
                    Some(md),
                );
            }
        }
    };
    crate::effects::effect(move || {
        if let Some(r) = root.get() {
            height::follow(&r);
        }
    });
    // Show the text; again when it changes from outside (Use theirs, the item followed).
    crate::effects::effect(move || {
        let t = text.get();
        // An empty text too: its first line is a paragraph, as those after it.
        let blank = |r: &web_sys::HtmlDivElement| r.first_element_child().is_none() && t.is_empty();
        if (root.get()).is_some_and(|r| blank(&r) || t != shown.get_value()) {
            // A text it would damage is not opened here.
            if let Some(line) = rich::unsafe_at(&t) {
                as_markdown(cannot_keep(line), None);
                return;
            }
            render(&t);
            if let Some(r) = root.get_untracked() {
                let t = t.clone();
                let ends = tail.get_value();
                let back = rich::assemble(&read_back(&r), &ends.0, &ends.1);
                if let Some(line) = rich::differs_at(&t, &back).filter(|_| !t.trim().is_empty()) {
                    as_markdown(cannot_keep(line), None);
                    return;
                }
                if headings == Headings::One {
                    line_below_title(&r);
                }
                steps.update_value(|s| s.start(history::step(&r, tail.get_value())));
            }
        }
        exec("defaultParagraphSeparator", "p");
    });
    // The caret as it is before the next change.
    let stand = move || {
        if let Some(r) = root.get_untracked() {
            steps.update_value(|s| s.stand(history::place(&r)));
        }
    };
    // What is about to change is the paragraph selected, not the next one too.
    let trim = move |puts: bool| {
        if let Some(r) = root.get_untracked() {
            select::trim(&r, puts);
        }
    };
    // Undo (`back`) or redo.
    let go = move |back: bool| {
        let Some(r) = root.get_untracked() else {
            return;
        };
        if let Some(step) = steps.try_update_value(|s| s.go(back)).flatten() {
            plain_key.set(None);
            tail.set_value(step.ends.clone());
            history::show(&r, &step);
            steps.update_value(|s| s.settle(r.inner_html()));
            emit();
            read_level();
        }
    };
    let open = move |p: Popup| {
        let Some(r) = root.get_untracked() else {
            return;
        };
        trim(true);
        range.set_value(saved_range().map(|x| x.clone_range()));
        // Below the caret's line, in the box that holds the toolbar too.
        let rect = wrap.get_untracked().map_or_else(
            || r.get_bounding_client_rect(),
            |w| w.get_bounding_client_rect(),
        );
        let at = saved_range()
            .map(|x| x.get_bounding_client_rect())
            .filter(|x| x.height() > 0.0);
        let (x, y) = at.map_or((8.0, 8.0), |a| {
            (a.left() - rect.left(), a.bottom() - rect.top() + 4.0)
        });
        // Ctrl+K on selected text (a key, words of a title): the picker searches for it.
        let selected = match p {
            Popup::Picker { at: false } => saved_range()
                .filter(|x| !x.collapsed())
                .map(|x| String::from(x.to_string()).trim().to_string())
                .unwrap_or_default(),
            _ => String::new(),
        };
        query.set(selected);
        chosen.set(0);
        held.set_value(String::new());
        entered.set(false);
        popup.set(Some((p, x.max(0.0), y.max(0.0))));
        // Typing goes to the popup's field.
        crate::keyboard::within(wrap.get_untracked().map(Into::into), ".popup-q");
    };
    let close_popup = move |typed: Option<&str>| {
        let p = popup.get_untracked();
        popup.set(None);
        if let Some(r) = root.get_untracked() {
            crate::keyboard::give(&r);
        }
        if let Some(rg) = range.get_value() {
            restore(&rg);
        }
        if let (Some((Popup::Picker { at: true }, ..)), Some(t))
        | (Some((Popup::Blocks, ..)), Some(t)) = (p, typed)
        {
            exec("insertText", t);
        }
    };
    let pick_item = move |id: String| {
        popup.set(None);
        if let Some(r) = root.get_untracked() {
            crate::keyboard::give(&r);
        }
        if let (Some(rg), Some(c)) = (range.get_value(), chip(&id)) {
            insert_at(&rg, &c);
            emit();
        }
    };
    // Items of this project and of the others it lists, asked of the server while the
    // picker is open.
    let args = crate::effects::memo(move || {
        let picking = popup.with(|p| matches!(p, Some((Popup::Picker { .. }, ..))));
        picking.then(|| FindArgs {
            words: query.get(),
            limit: Some(8),
            ..FindArgs::default()
        })
    });
    let found = crate::finder::finder(args.into());
    crate::effects::effect(move || {
        let at = found.with(|f| {
            let held = held.get_value();
            (f.items.iter())
                .position(|i| crate::finder::value(i) == held)
                .unwrap_or(0)
        });
        if untrack(|| args.with(Option::is_none)) {
            return;
        }
        chosen.set(at);
        if entered.get() && !found.with(|f| f.busy) {
            entered.set(false);
            if let Some(i) = found.with_untracked(|f| f.items.get(at).map(crate::finder::value)) {
                pick_item(i);
            }
        }
    });
    let menu = crate::effects::memo(move || {
        let q = query.get().to_lowercase();
        BLOCK_MENU
            .iter()
            .filter(|(_, l)| l.to_lowercase().contains(&q))
            .filter(|(w, _)| refs || !matches!(*w, "ref" | "list" | "items-table"))
            .filter(|(w, _)| levels || *w != "h4")
            .filter(|(_, l)| !no_heading.get() || !l.starts_with("Heading"))
            .copied()
            .collect::<Vec<_>>()
    });
    let apply_block = move |what: &str| {
        close_popup(None);
        let Some(r) = root.get_untracked() else {
            return;
        };
        match what {
            "h1" | "h2" | "h3" | "h4" => exec("formatBlock", what),
            "quote" => {
                quote::quote_at(&r);
            }
            "ul" => exec("insertUnorderedList", ""),
            "ol" => exec("insertOrderedList", ""),
            "code" => {
                code::code_block_at(&r);
            }
            "table" => {
                let src = "| Column | Column |\n| --- | --- |\n|  |  |";
                if let Some(b) = caret_block(&r)
                    && let Some(div) = code::atom(src)
                {
                    if let Some(parent) = b.parent_node() {
                        let _ = parent.replace_child(&div, &b);
                    }
                    code::focus_source(&div, 0);
                }
            }
            "ref" => {
                open(Popup::Picker { at: false });
                return;
            }
            "list" | "items-table" => {
                let kind = if what == "list" {
                    crate::build::Kind::List
                } else {
                    crate::build::Kind::Table
                };
                // The caret, where the block goes once the builder hands it over: a
                // copy, which the form's own selections leave alone.
                range.set_value(saved_range().map(|x| x.clone_range()));
                inserting.set(Some(kind));
                // The keys go to the form (its first field), so that Escape closes it.
                let form = wrap.get_untracked().map(Into::into);
                crate::keyboard::within(form, crate::build::REFER_FIRST);
                return;
            }
            _ => {}
        }
        emit();
        read_level();
    };
    let on_key = move |ev: web_sys::KeyboardEvent| {
        // The level buttons follow the caret once the key moved it. (No handler of its
        // own on the editor: each attribute more copies its whole view in the wasm.)
        if headings != Headings::One {
            set_timeout(read_level, std::time::Duration::from_millis(0));
        }
        let in_source = ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .is_some_and(|t| t.tag_name() == "TEXTAREA");
        let ctrl = ev.ctrl_key() || ev.meta_key();
        if ctrl && ev.key() == "Enter" {
            ev.prevent_default();
            emit();
            save.try_run(());
            return;
        }
        if in_source {
            return;
        }
        let z = ctrl && !ev.alt_key() && ev.key().eq_ignore_ascii_case("z");
        if z || ctrl && !ev.shift_key() && ev.key().eq_ignore_ascii_case("y") {
            ev.prevent_default();
            go(z && !ev.shift_key());
            return;
        }
        if !ev.is_composing() {
            stand();
            // A dead key too, before it composes: no selection is moved after that.
            let k = ev.key();
            let puts = k == "Enter"
                || matches!(k.as_str(), "Dead" | "Process")
                || k.chars().count() == 1 && (!ctrl || ev.alt_key());
            let takes = matches!(k.as_str(), "Backspace" | "Delete");
            if puts || takes || ctrl && k.eq_ignore_ascii_case("x") {
                trim(puts);
            }
            if k == "Backspace" {
                mark::step_back();
            }
        }
        // In a list item: Tab nests it, Shift+Tab (and Enter on an empty item, Backspace
        // at its start) moves it out, a paragraph at the top. Elsewhere Tab moves focus.
        if !ctrl
            && !ev.alt_key()
            && let Some(r) = root.get_untracked()
            && let Some(li) = caret_li(&r)
        {
            let k = ev.key();
            let out = (k == "Tab" && ev.shift_key())
                || (k == "Enter" && !ev.shift_key() && li_text(&li).trim().is_empty() && {
                    let kids = li.children();
                    !(0..kids.length()).any(|i| {
                        kids.item(i)
                            .is_some_and(|x| matches!(x.tag_name().as_str(), "UL" | "OL"))
                    })
                })
                || (k == "Backspace" && !ev.shift_key() && at_li_start(&li));
            if out {
                ev.prevent_default();
                outdent_li(&li);
                emit();
                return;
            }
            if k == "Tab" {
                ev.prevent_default();
                if indent_li(&li) {
                    emit();
                }
                return;
            }
        }
        if ev.key() == "End"
            && !ctrl
            && !ev.alt_key()
            && let Some(r) = root.get_untracked()
            && chip::to_end(&r, ev.shift_key())
        {
            ev.prevent_default();
        }
        if matches!(ev.key().as_str(), "Backspace" | "Delete")
            && !ev.is_composing()
            && let Some(r) = root.get_untracked()
            && chip::join(&r, ev.key() == "Backspace")
        {
            ev.prevent_default();
            emit();
            return;
        }
        if ev.key() == "Enter"
            && !ctrl
            && !ev.is_composing()
            && let Some(r) = root.get_untracked()
        {
            // An empty paragraph of a quote leaves it; a heading is one line, so Shift+Enter
            // there starts a paragraph, as Enter does.
            let left = !ev.shift_key() && quote::leave(&r);
            let heading =
                ev.shift_key() && caret_block(&r).is_some_and(|b| heading_of(&b.tag_name()) > 0);
            if heading {
                exec("insertParagraph", "");
            }
            if left || heading {
                ev.prevent_default();
                emit();
                return;
            }
        }
        // A paragraph holding only a fence (and a language): a code block.
        if ev.key() == "Enter"
            && !ctrl
            && !ev.shift_key()
            && !ev.alt_key()
            && !ev.is_composing()
            && let Some(r) = root.get_untracked()
            && code::fence_typed(&r, true)
        {
            ev.prevent_default();
            emit();
            return;
        }
        if !refs && (ev.key() == "@" || ctrl && ev.key().eq_ignore_ascii_case("k")) {
            // Typed as it is: a field holds no references.
        } else if ctrl && ev.key().eq_ignore_ascii_case("k") {
            ev.prevent_default();
            ev.stop_propagation();
            open(Popup::Picker { at: false });
        } else if ev.key() == "@"
            // AltGr types `@` on many layouts and reads as Ctrl+Alt on Windows.
            && (!ctrl || ev.alt_key())
            // Not inside a word, such as an email address.
            && !word_before_caret()
        {
            ev.prevent_default();
            open(Popup::Picker { at: true });
        } else if ev.key() == "/" && !ctrl {
            let empty = root
                .get_untracked()
                .and_then(|r| caret_block(&r))
                .is_some_and(|b| b.text_content().unwrap_or_default().trim().is_empty());
            if empty {
                ev.prevent_default();
                open(Popup::Blocks);
            }
        } else if ev.key() == "Escape" && plain_key.get_untracked().is_some() {
            // Only the popup closes: not the editor around it (prose's Escape).
            ev.stop_propagation();
            plain_key.set(None);
        }
    };
    // Input rules: `# ` to `#### `, `- `, `* `, `1. `, `> ` at the start of a line;
    // ```` ``` ```` alone in a paragraph, then a space (or Enter, in `on_key`): a code block.
    let on_input = move |ev: web_sys::Event| {
        if busy.get_value() {
            return;
        }
        // Typed in a block's source: no rule.
        if ev
            .target()
            .and_then(|t| t.dyn_into::<Element>().ok())
            .is_some_and(|t| t.tag_name() == "TEXTAREA")
        {
            // A pause's typing there is one step too, for when the caret is outside again.
            typing.set_value(Some(("source".into(), false)));
            emit();
            return;
        }
        let input = ev.dyn_ref::<web_sys::InputEvent>();
        let typed_space = input
            .and_then(web_sys::InputEvent::data)
            .is_some_and(|d| d.ends_with(' '));
        // Characters typed or taken out one by one; anything else is a step of its own.
        typing.set_value(input.and_then(|e| {
            let k = e.input_type();
            let one = matches!(
                k.as_str(),
                "insertText" | "deleteContentBackward" | "deleteContentForward"
            );
            (one || e.is_composing()).then(|| (k, e.is_composing()))
        }));
        if let Some(r) = root.get_untracked() {
            unnest(&r);
            if !input.is_some_and(web_sys::InputEvent::is_composing) {
                chip::tidy(
                    &r,
                    input.is_some_and(|e| e.input_type() == "insertParagraph"),
                );
            }
        }
        // Two steps: undo brings the marks back as they were typed.
        if (input
            .filter(|e| !e.is_composing())
            .and_then(web_sys::InputEvent::data))
        .is_some_and(|d| mark::close(&d, emit))
        {
            emit();
            return;
        }
        if typed_space
            && let Some(r) = root.get_untracked()
            && code::fence_typed(&r, false)
        {
            typing.set_value(None);
            emit();
            return;
        }
        if typed_space
            && let Some(r) = root.get_untracked()
            && let Some(b) = caret_block(&r)
            && matches!(b.tag_name().as_str(), "P" | "DIV")
        {
            // The marker is the start of the block's first text: what follows it (bold,
            // a reference) moves into the new block.
            let first = b.first_child().filter(|f| f.node_type() == Node::TEXT_NODE);
            let t = first
                .as_ref()
                .and_then(|f| f.text_content())
                .unwrap_or_default()
                .replace('\u{a0}', " ");
            let rule = [
                ("#### ", "h4"),
                ("### ", "h3"),
                ("## ", "h2"),
                ("# ", "h1"),
                ("- ", "ul"),
                ("* ", "ul"),
                ("1. ", "ol"),
                ("> ", "quote"),
            ]
            .into_iter()
            .find(|(m, _)| t.starts_with(m))
            .filter(|(m, _)| {
                !(m.starts_with('#') && headings == Headings::Below && in_first_block(&r))
            })
            // Only a marker just typed at the start of the line: not a `- ` read from
            // the text, with the caret elsewhere.
            .filter(|(m, _)| {
                web_sys::window()
                    .and_then(|w| w.get_selection().ok().flatten())
                    .is_some_and(|sel| {
                        sel.anchor_node().is_some_and(|n| {
                            b.first_child().is_some_and(|f| f.is_same_node(Some(&n)))
                        }) && sel.anchor_offset() as usize == m.len()
                    })
            });
            if let Some((m, what)) = rule {
                // Two steps: undo brings the marker back as it was typed.
                emit();
                // The block is replaced by hand: the browser's commands, run from an
                // input event, copy blocks around the caret in some cases.
                let rest = t[m.len()..].to_string();
                let more = b.child_nodes().length() > 1;
                let tag = match what {
                    "ul" | "ol" => what,
                    "quote" => "blockquote",
                    h => h,
                };
                if let Some(d) = document()
                    && let Ok(new) = d.create_element(tag)
                {
                    let inner: Element = if matches!(what, "ul" | "ol") {
                        match d.create_element("li") {
                            Ok(li) => {
                                let _ = new.append_child(&li);
                                li
                            }
                            Err(_) => new.clone(),
                        }
                    } else if what == "quote" {
                        match d.create_element("p") {
                            Ok(p) => {
                                let _ = new.append_child(&p);
                                p
                            }
                            Err(_) => new.clone(),
                        }
                    } else {
                        new.clone()
                    };
                    let text = d.create_text_node(if rest.is_empty() && !more {
                        "\u{200b}"
                    } else {
                        &rest
                    });
                    let _ = inner.append_child(&text);
                    // The rest of the block after its first text.
                    if let Some(f) = &first {
                        while let Some(n) = f.next_sibling() {
                            let _ = inner.append_child(&n);
                        }
                    }
                    if let Some(parent) = b.parent_node() {
                        let _ = parent.replace_child(&new, &b);
                    }
                    if let Some(sel) =
                        web_sys::window().and_then(|w| w.get_selection().ok().flatten())
                    {
                        // Where the marker was: before the text that follows it.
                        let at = if rest.is_empty() && !more { 1 } else { 0 };
                        let _ = sel.collapse_with_offset(Some(&text), at);
                    }
                }
            }
        }
        emit();
        read_level();
    };
    let on_click = move |ev: web_sys::MouseEvent| {
        read_level();
        let Some(t) = ev.target().and_then(|t| t.dyn_into::<Element>().ok()) else {
            return;
        };
        let Some(r) = root.get_untracked() else {
            return;
        };
        chip::tidy(&r, false);
        if let Ok(Some(b)) = t.closest("button.atom-edit") {
            ev.prevent_default();
            if let Ok(Some(atom)) = b.closest(".atom") {
                let src = atom.get_attribute("data-src").unwrap_or_default();
                atom.set_inner_html(&code::source_html(&src));
                if let Some(ta) = atom
                    .query_selector("textarea")
                    .ok()
                    .flatten()
                    .and_then(|t| t.dyn_into::<HtmlElement>().ok())
                {
                    crate::keyboard::give(&ta);
                }
            }
        } else if t.closest("button.atom-done").ok().flatten().is_some() {
            ev.prevent_default();
            emit();
            let md = shown.get_value();
            let at = (t.closest(".atom").ok().flatten()).and_then(|a| {
                let kids = r.children();
                (0..kids.length()).find(|k| kids.item(*k).is_some_and(|x| x.is_same_node(Some(&a))))
            });
            render(&md);
            // On below the block, on a line of its own where it is the last.
            let kids = r.children();
            let next = kids.item(at.map_or(kids.length(), |k| k + 1)).or_else(|| {
                let p = document()?.create_element("p").ok()?;
                p.set_inner_html("<br>");
                r.append_child(&p).ok()?;
                Some(p)
            });
            crate::keyboard::give(&r);
            let sel = web_sys::window().and_then(|w| w.get_selection().ok().flatten());
            if let (Some(sel), Some(next)) = (sel, next) {
                let _ = sel.collapse_with_offset(Some(&next), 0);
            }
        } else if refs && let Ok(Some(pk)) = t.closest("span.pk") {
            let key = pk.get_attribute("data-key").unwrap_or_default();
            if let Ok(Some(old)) = r.query_selector("span.pk[data-pending]") {
                let _ = old.remove_attribute("data-pending");
            }
            let _ = pk.set_attribute("data-pending", "");
            let a = pk.get_bounding_client_rect();
            let b = wrap.get_untracked().map_or_else(
                || r.get_bounding_client_rect(),
                |w| w.get_bounding_client_rect(),
            );
            plain_key.set(Some((key, a.left() - b.left(), a.bottom() - b.top() + 4.0)));
        } else {
            plain_key.set(None);
        }
    };
    let make_ref = move |_| {
        let Some((key, ..)) = plain_key.get_untracked() else {
            return;
        };
        plain_key.set(None);
        let Some(r) = root.get_untracked() else {
            return;
        };
        if let (Ok(Some(pk)), Some(id)) = (r.query_selector("span.pk[data-pending]"), key_id(&key))
            && let Some(c) = chip(&id)
            && let Some(parent) = pk.parent_node()
        {
            let _ = parent.replace_child(&c, &pk);
            emit();
        }
    };
    // The builder's block, at the caret kept when `/` chose it: in place of the empty
    // paragraph or heading the `/` was typed in, else after the top-level block holding
    // the caret.
    let insert_block = Callback::new(move |src: String| {
        inserting.set(None);
        let Some(r) = root.get_untracked() else {
            return;
        };
        crate::keyboard::give(&r);
        let kids = r.child_nodes();
        let top = range.get_value().and_then(|rg| {
            let c = rg.start_container().ok()?;
            if c.is_same_node(Some(&r)) {
                let o = rg.start_offset().ok()?;
                kids.get(o).or_else(|| kids.get(o.saturating_sub(1)))
            } else {
                code::top_of(&r, &c)
            }
        });
        let empty = top.as_ref().and_then(el).is_some_and(|e| {
            !is_atom(e)
                && matches!(
                    e.tag_name().as_str(),
                    "P" | "DIV" | "H1" | "H2" | "H3" | "H4" | "H5" | "H6"
                )
                && e.text_content()
                    .unwrap_or_default()
                    .replace('\u{200b}', "")
                    .trim()
                    .is_empty()
        });
        // The place among the editor's blocks, by index.
        let index = |n: &Node| {
            (0..kids.length()).find(|&k| kids.get(k).is_some_and(|x| x.is_same_node(Some(n))))
        };
        let at = match &top {
            Some(t) if empty => {
                let k = index(t);
                if let Some(p) = t.parent_node() {
                    let _ = p.remove_child(t);
                }
                k
            }
            Some(t) => index(t).map(|k| k + 1),
            None => None,
        }
        .unwrap_or(kids.length());
        if let Some(d) = document()
            && let Ok(rg) = d.create_range()
            && rg.set_start(&r, at.min(r.child_nodes().length())).is_ok()
        {
            rg.collapse_with_to_start(true);
            restore(&rg);
        }
        exec(
            "insertHTML",
            &atom_html(&format!(" data-src=\"{}\"", escape(&src)), &atom_view(&src)),
        );
        // The caret at the start of the block after it (a new paragraph at the end), so
        // that typing goes on below the block, never into it.
        let new = (0..r.child_nodes().length())
            .filter_map(|k| r.child_nodes().get(k))
            .filter_map(|n| n.dyn_into::<Element>().ok())
            .rfind(|e| {
                is_atom(e)
                    && e.get_attribute("data-b").is_none()
                    && e.get_attribute("data-src").as_deref() == Some(src.as_str())
            });
        if let (Some(a), Some(d)) = (new, document()) {
            let next = match a.next_element_sibling() {
                Some(n) if !is_atom(&n) => Some(n),
                _ => d.create_element("p").ok().inspect(|p| {
                    p.set_inner_html("<br>");
                    let _ = r.insert_before(p, a.next_sibling().as_ref());
                }),
            };
            if let (Some(n), Some(sel)) = (
                next,
                web_sys::window().and_then(|w| w.get_selection().ok().flatten()),
            ) {
                let _ = sel.collapse_with_offset(Some(&n), 0);
            }
        }
        emit();
        read_level();
    });
    let close_insert = Callback::new(move |()| {
        inserting.set(None);
        if let Some(r) = root.get_untracked() {
            crate::keyboard::give(&r);
        }
        if let Some(rg) = range.get_value() {
            restore(&rg);
        }
    });
    // From the browser's own menu.
    let on_before = move |ev: web_sys::InputEvent| {
        let k = ev.input_type();
        let in_source = (ev.target().and_then(|t| t.dyn_into::<Element>().ok()))
            .is_some_and(|t| t.tag_name() == "TEXTAREA");
        if !in_source && k.starts_with("history") {
            ev.prevent_default();
            go(k == "historyUndo");
        } else if !in_source && k.starts_with("delete") && k != "deleteByDrag" {
            // Cut or Delete of the browser's own menu.
            trim(false);
        }
    };
    // Everything pasted goes through Markdown ([`paste`]); one line of plain text is the
    // browser's to put in.
    let take_in = move |ev: &web_sys::Event,
                        dt: Option<web_sys::DataTransfer>,
                        at: Option<web_sys::Range>| {
        let in_source = (ev.target().and_then(|t| t.dyn_into::<Element>().ok()))
            .is_some_and(|t| t.tag_name() == "TEXTAREA");
        let (Some(dt), Some(r)) = (dt, root.get_untracked()) else {
            return;
        };
        if !in_source && at.is_none() {
            trim(true);
        }
        let html = dt.get_data("text/html").unwrap_or_default();
        let plain = dt.get_data("text/plain").unwrap_or_default();
        if in_source || html.is_empty() && !plain.is_empty() && !plain.contains('\n') {
            return;
        }
        ev.prevent_default();
        if let Some(at) = &at {
            crate::keyboard::give(&r);
            restore(at);
        }
        let left_out = || {
            store().toast_warn("An image was left out: the text can't hold it.");
        };
        if html.is_empty() && plain.is_empty() {
            if dt.types().includes(&"Files".into(), 0) {
                left_out();
            }
            return;
        }
        stand();
        let (md, said) = paste::as_markdown(&html, &plain, caret_li(&r).is_some());
        for s in said {
            store().toast_warn(s);
        }
        let (h, ..) = editor_html(&md, &is_key, &label, &atom_view);
        let Some(t) = document().and_then(|d| d.create_element("div").ok()) else {
            return;
        };
        t.set_inner_html(&h);
        let kids = t.children();
        let blocks: Vec<Element> = (0..kids.length()).filter_map(|k| kids.item(k)).collect();
        // Pasted blocks are new: they take no place of a block of the text.
        for e in &blocks {
            let _ = e.remove_attribute("data-b");
            let _ = e.remove_attribute("data-gap");
            if !is_atom(e) {
                let _ = e.remove_attribute("data-src");
            }
        }
        if md.trim().is_empty() {
            return;
        }
        if saved_range().is_some_and(|r| !r.collapsed()) {
            // One step with what follows.
            busy.set_value(true);
            exec("delete", "");
            busy.set_value(false);
        }
        paste::insert(&r, &blocks);
        emit();
        read_level();
    };
    let on_paste = move |ev: web_sys::ClipboardEvent| {
        take_in(&ev, ev.clipboard_data(), None);
    };
    // Dropped from elsewhere: as pasted where it is let go. The editor's own text, dragged,
    // is the browser's to move.
    let dragging = StoredValue::new(false);
    let on_drop = move |ev: web_sys::DragEvent| {
        if dragging.get_value() {
            dragging.set_value(false);
            return;
        }
        let at = root
            .get_untracked()
            .and_then(|r| paste::range_at(&r, ev.client_x(), ev.client_y()));
        take_in(&ev, ev.data_transfer(), at);
    };
    let tool = move |cmd: &'static str, i: Icon, label: &'static str, title: &'static str| {
        view! {
            <button type="button" class="tool" title=title aria-label=title
                // A heading level of prose's toolbar: pressed at a heading of its level.
                aria-pressed=move || (levels && cmd.starts_with('h')).then(|| {
                    (level.get() == heading_of(&cmd.to_uppercase())).to_string()
                })
                prop:disabled=move || cmd == "h2" && no_heading.get()
                on:mousedown=move |ev| ev.prevent_default()
                on:click=move |_| {
                    stand();
                    trim(true);
                    match cmd {
                        "code" => {
                            if let Some(rg) = saved_range()
                                && !rg.collapsed()
                                && let Some(c) = document().and_then(|d| d.create_element("code").ok())
                            {
                                let _ = rg.surround_contents(&c);
                            }
                        }
                        "ref" => open(Popup::Picker { at: false }),
                        "codeblock" => {
                            if let Some(r) = root.get_untracked() {
                                code::code_block_at(&r);
                            }
                        }
                        // Pressed again in prose: a paragraph.
                        h @ ("h1" | "h2" | "h3" | "h4") => exec(
                            "formatBlock",
                            if levels && level.get_untracked() == heading_of(&h.to_uppercase()) { "p" } else { h },
                        ),
                        "p" => exec("formatBlock", "p"),
                        "quote" => {
                            if let Some(r) = root.get_untracked() {
                                quote::quote_at(&r);
                            }
                        }
                        c => exec(c, ""),
                    }
                    emit();
                    read_level();
                }>{icon(i)}{(!label.is_empty()).then_some(label)}</button>
        }
    };
    view! {
        <div class="rich-wrap" node_ref=wrap>
            <div class="toolbar rich-tools" role="toolbar" aria-label="Format">
                {tool("bold", Icon::Bold, "", "Bold (Ctrl+B)")}
                {tool("italic", Icon::Italic, "", "Italic (Ctrl+I)")}
                {tool("code", Icon::Code, "", "Inline code")}
                <span class="sep" aria-hidden="true"></span>
                {tool("p", Icon::Paragraph, "", "Paragraph")}
                {levels.then(|| LEVELS.map(|(h, i, title)| tool(h, i, "", title)))}
                {(!levels).then(|| tool("h2", Icon::Heading, "", if headings == Headings::Below { "Heading (not on the first line: the title is above)" } else { "Heading" }))}
                {tool("insertUnorderedList", Icon::List, "", "Bulleted list")}
                {tool("insertOrderedList", Icon::ListOrdered, "", "Numbered list")}
                {tool("quote", Icon::Quote, "", "Quote")}
                {tool("codeblock", Icon::CodeBlock, "", "Code block")}
                <span class="sep" aria-hidden="true"></span>
                {refs.then(|| tool("ref", Icon::Reference, "Reference", "Insert a reference to an item (Ctrl+K)"))}
                <span class="muted small hint">"Type / on an empty line for more"</span>
            </div>
            <div class="rich md" node_ref=root contenteditable="true" role="textbox" aria-multiline="true"
                aria-label=move || label_text.get() spellcheck="true"
                on:keydown=on_key on:input=on_input on:click=on_click on:paste=on_paste
                on:drop=on_drop on:dragstart=move |_| dragging.set_value(true)
                on:dragend=move |_| dragging.set_value(false)
                on:compositionend=move |ev| {
                    // Some layouts compose a backtick.
                    let _ = ev.data().is_some_and(|d| mark::close(&d, emit));
                    emit();
                }
                on:beforeinput=on_before
                on:blur=move |_| emit()></div>
            {part(move || plain_key.get().map(|(key, x, y)| view! {
                <div class="popup" style=format!("--x:{x}px;--y:{y}px")>
                    <button class="primary" on:mousedown=|ev| ev.prevent_default() on:click=make_ref>{format!("Make {key} a reference")}</button>
                </div>
            }))}
            {part(move || inserting.get().map(|k| crate::build::insert_form(refs_in.clone().unwrap_or_default(), k, insert_block, close_insert)))}
            {part(move || popup.get().map(|(p, x, y)| {
                let is_picker = matches!(p, Popup::Picker { .. });
                view! {
                    <div class="popup" style=format!("--x:{x}px;--y:{y}px") role="dialog"
                        aria-label=if is_picker { "Insert a reference" } else { "Insert a block" }>
                        <input type="text" class="popup-q" autofocus role="combobox"
                            aria-expanded="true" aria-controls=list_id.clone() aria-autocomplete="list"
                            aria-label=if is_picker { "Item to refer to" } else { "Block to insert" }
                            aria-activedescendant=move || opt_id(chosen.get())
                            on:blur=move |_| { let _ = popup.try_set(None); }
                            placeholder=if is_picker { "Item: key or words of its title" } else { "Block: heading, list, table…" }
                            prop:value=move || query.get()
                            on:input=move |ev| { held.set_value(String::new()); entered.set(false); query.set(event_target_value(&ev)); chosen.set(0); }
                            on:keydown=move |ev| {
                                let n = if is_picker { found.with_untracked(|f| f.items.len()) } else { menu.with(Vec::len) };
                                let hold = move || {
                                    // This row is meant now, not the best of what comes.
                                    entered.set(false);
                                    let on = found.with_untracked(|f| f.items.get(chosen.get_untracked()).map(crate::finder::value));
                                    held.set_value(on.unwrap_or_default());
                                };
                                match ev.key().as_str() {
                                    "ArrowDown" => { ev.prevent_default(); chosen.update(|c| *c = (*c + 1).min(n.saturating_sub(1))); hold(); }
                                    "ArrowUp" => { ev.prevent_default(); chosen.update(|c| *c = c.saturating_sub(1)); hold(); }
                                    "Enter" => {
                                        ev.prevent_default();
                                        let c = chosen.get_untracked();
                                        if is_picker {
                                            // Not a row of an older answer, unless it was gone to.
                                            if found.with_untracked(|f| f.busy) && held.with_value(String::is_empty) {
                                                entered.set(query.with_untracked(|q| !q.trim().is_empty()));
                                            } else if let Some(i) = found.with_untracked(|f| f.items.get(c).map(crate::finder::value)) {
                                                pick_item(i);
                                            }
                                        } else if let Some((k, _)) = menu.with_untracked(|m| m.get(c).copied()) {
                                            apply_block(k);
                                        }
                                    }
                                    "Escape" => {
                                        ev.prevent_default();
                                        ev.stop_propagation();
                                        close_popup(Some(if is_picker { "@" } else { "/" }));
                                    }
                                    _ => {}
                                }
                            }/>
                        <ul class="popup-list" id=list_id.clone() role="listbox">
                            {part(move || if is_picker {
                                found.with(|f| f.items.clone()).into_iter().enumerate().map(|(k, i)| {
                                    let id = crate::finder::value(&i);
                                    view! {
                                    <li role="option" id=opt_id(k) aria-selected=move || (chosen.get() == k).to_string() class:on=move || chosen.get() == k
                                        on:mousedown=|ev| ev.prevent_default() on:click=move |_| pick_item(id.clone())>
                                        <span class="key">{i.key.unwrap_or(i.short_id)}</span>" "{i.title}
                                        {i.project.map(|p| view! { " "<span class="written">{p}</span> })}
                                    </li>
                                }}).collect_view().into_any()
                            } else {
                                menu.get().into_iter().enumerate().map(|(k, (what, l))| view! {
                                    <li role="option" id=opt_id(k) aria-selected=move || (chosen.get() == k).to_string() class:on=move || chosen.get() == k
                                        on:mousedown=|ev| ev.prevent_default() on:click=move |_| apply_block(what)>{l}</li>
                                }).collect_view().into_any()
                            })}
                        </ul>
                        // Outside the list, which holds options only.
                        <div class="muted small" role="status">{part(move || {
                            let notes = match is_picker {
                                true => found.with(crate::finder::Found::notes),
                                false if menu.with(Vec::is_empty) => vec!["no block matches".to_string()],
                                false => Vec::new(),
                            };
                            notes.into_iter().map(|n| view! { <p class="none">{n}</p> }).collect_view()
                        })}</div>
                    </div>
                }
            }))}
        </div>
    }
    .into_any()
}

/// Why a text is not opened as rich text.
fn cannot_keep(line: usize) -> String {
    format!(
        "Rich text can't keep this text as written (from line {line}), so it is edited as Markdown."
    )
}

#[cfg(test)]
mod tests {
    use super::read::level;
    use super::*;

    /// <tyr-item id="d40998f0-f389-4691-a734-f0ed6c8f141f" type="unittest">
    /// The reference picker asks the server for the items of this project and the ones it
    /// lists, only while it is open; Enter waits for the answer to what is typed, unless
    /// the arrows went to a row, and what could not be looked in is said below. A chosen
    /// item of another project becomes a chip that is read back as written.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn picker_finds_items_of_every_project() {
        let src = include_str!("wysiwyg.rs");
        let src = &src[..src.find("#[cfg(test)]").unwrap()];
        for w in [
            "matches!(p, Some((Popup::Picker { .. }, ..)))",
            "picking.then(|| FindArgs {",
            "found.with_untracked(|f| f.busy) && held.with_value(String::is_empty)",
            "found.with(crate::finder::Found::notes)",
        ] {
            assert!(src.contains(w), "{w}");
        }
        let id = "00000005-0000-4000-8000-000000000005";
        let far = format!("demo/lib:{id}");
        let h = |r: Inline| inline_html(&[r], &|_| false, &|t| format!("<{t}>"));
        let new = h(Inline::NewRef(far.clone()));
        assert!(new.contains(&format!("data-new-ref=\"{far}\"")), "{new}");
        let src = |text| format!("<tyr-ref target=\"{id}\" project=\"demo/lib\">{text}</tyr-ref>");
        assert!(h(Inline::Ref(src("L-5"))).ends_with(">L-5</span>"));
        assert!(h(Inline::Ref(src(""))).ends_with(&format!(">&lt;{far}&gt;</span>")));
    }

    /// <tyr-item id="8665efe3-a64d-41ee-932e-8d826cef5951" type="unittest">
    /// The editor shows a formula with its dollars, and a `\$` as the dollar it is, each one
    /// piece that isn't edited inside and holds what is written; a `$$` block as written.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn formulas_are_shown_whole() {
        let html = |s: &str| {
            let runs = rich::inline(s).unwrap();
            inline_html(&runs, &|_| false, &|_| String::new())
        };
        let h = html(r"$\{a < b\}$");
        assert!(
            h.starts_with("<span class=\"as-written\" contenteditable=\"false\" "),
            "{h}"
        );
        assert!(h.contains(r#" data-src="$\{a &lt; b\}$" "#), "{h}");
        assert!(h.ends_with(r">$\{a &lt; b\}$</span>"), "{h}");
        let h = html(r"\$5");
        assert!(h.contains(r#" data-src="\$" "#) && h.ends_with(">$</span>5"));
        assert_eq!(
            atom_view("$$\n\\{a\n- b\n$$"),
            "<pre class=\"code\"><code>$$\n\\{a\n- b\n$$</code></pre>"
        );
    }

    /// <tyr-item id="a2b7eac8-d0ae-46f8-9641-f0ca808ac017" type="unittest">
    /// A nested list is shown with each sublist inside the item above it, and items read
    /// back from the editor get depths Markdown can hold: the first at the top, none more
    /// than one deeper than the item before it.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nested_lists_show_and_read_back() {
        let items = rich::list_items("- a\n  1. b\n  2. c\n- d").unwrap();
        let h = |r: &[Inline]| inline_html(r, &|_| false, &|_| String::new());
        assert_eq!(
            list_html(&items, " data-b=\"0\"", &h),
            "<ul data-b=\"0\"><li>a<ol><li>b</li><li>c</li></ol></li><li>d</li></ul>"
        );
        let item = |depth| rich::Item {
            depth,
            ordered: false,
            runs: vec![rich::text("x")],
        };
        let mut v = vec![item(1), item(3), item(2), item(0)];
        level(&mut v);
        let d: Vec<usize> = v.iter().map(|i| i.depth).collect();
        assert_eq!(d, [0, 1, 1, 0]);
    }

    /// <tyr-item id="59345b11-8577-4f59-81dd-a6f988a3bfd4" type="unittest">
    /// The editor shows rich blocks as HTML carrying their source and gap, atoms rendered
    /// with an "Edit source" button, references as chips with their key, and a key written
    /// as plain text underlined; text is escaped.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn editor_html_carries_the_source() {
        let is_key = |w: &str| w == "SW-1";
        let label = |t: &str| {
            if t == "8b8e724f" {
                "SW-2".to_string()
            } else {
                t.to_string()
            }
        };
        let (h, lead, tail) = editor_html(
            "# T\n\nSee SW-1 and <tyr-ref target=\"8b8e724f\"/> <b>.\n\n```\nx\n```\n",
            &is_key,
            &label,
            &|src| format!("[{src}]"),
        );
        assert_eq!((lead.as_str(), tail.as_str()), ("", "\n"));
        assert!(
            h.starts_with("<h1 data-b=\"0\" data-gap=\"\" data-src=\"# T\">T</h1>"),
            "{h}"
        );
        // A `<b>` is HTML: the paragraph is an atom, shown rendered.
        assert!(h.contains("class=\"atom\""), "{h}");
        let (h, ..) = editor_html(
            "See SW-1, and **SW-1x** <tyr-ref target=\"8b8e724f\"/>.",
            &is_key,
            &label,
            &|s| s.into(),
        );
        assert!(h.contains("<span class=\"pk\" data-key=\"SW-1\""), "{h}");
        assert!(h.contains("<strong>SW-1x</strong>"), "{h}");
        assert!(h.contains(">SW-2</span>"), "{h}");
    }

    /// <tyr-item id="9bad61fa-5ce0-4056-92f4-0b8e8ec13d22" type="unittest">
    /// The editor's toolbar wraps rather than scrolling sideways, its buttons never shrink,
    /// and its hint gives way (to a row of its own, cut with an ellipsis only when that is
    /// too narrow) instead of pushing the buttons into each other.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rich_tools_wrap_and_never_shrink() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            let at = css
                .find(&format!("\n{sel} {{"))
                .unwrap_or_else(|| panic!("{sel}"));
            let r = &css[at + 1..];
            r[..r.find('}').unwrap()].to_string()
        };
        let tools = rule(".rich-tools");
        assert!(tools.contains("flex-wrap: wrap"), "{tools}");
        assert!(!tools.contains("overflow-x"), "{tools}");
        assert!(rule(".rich-tools > *").contains("flex: none"));
        let hint = rule(".rich-tools .hint");
        for p in ["flex: 1 1 auto", "min-width: 0", "text-overflow: ellipsis"] {
            assert!(hint.contains(p), "{hint}");
        }
    }

    /// <tyr-item id="ed802d14-15b2-4183-ab2c-7184bb389275" type="unittest">
    /// What is written in the text of a new item wraps (a form's row keeps its line), Edit on
    /// a document's prose lies above the text it is for, and a popup at the caret stays
    /// inside the editor's width.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_wraps_and_edit_can_be_clicked() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            let at = css
                .find(&format!("\n{sel} {{"))
                .unwrap_or_else(|| panic!("{sel}"));
            css[at + 1..].split('}').next().unwrap()
        };
        assert!(rule(".item-text").contains("white-space: normal"));
        assert!(rule(".prose.editable .edit-prose").contains("z-index: 1"));
        let popup = rule(".popup");
        assert!(
            popup.contains("left: min(var(--x), max(0px, 100% - 420px))"),
            "{popup}"
        );
        assert!(popup.contains("width: min(420px, 100%)"), "{popup}");
        assert_eq!(
            include_str!("wysiwyg.rs")
                .matches("\"--x:{x}px;--y:{y}px\"")
                .count(),
            2
        );
    }

    /// <tyr-item id="df72000d-b46a-409d-8735-5c71b74e497c" type="unittest">
    /// The toolbar's block group ends with Code block (its own icon, after Quote), and the
    /// inline code button is named Inline code.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn toolbar_names_the_code_block() {
        let src = include_str!("wysiwyg.rs");
        let quote = src
            .find(r#"{tool("quote", Icon::Quote, "", "Quote")}"#)
            .unwrap();
        let block = src
            .find(r#"{tool("codeblock", Icon::CodeBlock, "", "Code block")}"#)
            .unwrap();
        let sep = quote + src[quote..].find(r#"<span class="sep""#).unwrap();
        assert!(quote < block && block < sep);
        assert!(src.contains(r#"{tool("code", Icon::Code, "", "Inline code")}"#));
        assert!(crate::icons::Icon::ALL.contains(&crate::icons::Icon::CodeBlock));
    }

    /// <tyr-item id="c16c2c8c-f21d-4a58-bd05-61b3d03945ce" type="unittest">
    /// An item's text opens with the caret below the heading that is its title, counted as
    /// a text area counts (UTF-16), and at its start without one.
    /// <tyr-link type="verifies" target="302f5a0b-5b3f-476b-9fb2-e40b9172b5b5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_caret_starts_below_the_title() {
        assert_eq!(below_title("### Åäö 🚲\n\nText."), 12);
        assert_eq!(below_title("# T"), 3);
        assert_eq!(below_title("Text.\n\n# T"), 0);
        assert_eq!(below_title(""), 0);
    }

    /// <tyr-item id="0e701e05-ba40-4de1-80dd-8c7c125d5550" type="unittest">
    /// Editing a document's prose, the toolbar's Heading is a group of levels 1 to 4, each
    /// named for a screen reader, saying the Markdown it writes (level 4: not in the
    /// outline), pressed at a heading of its level; an item's text keeps the one Heading
    /// button, and the text of a new item, its title asked for beside it, offers none on its
    /// first line (toolbar, `/`, `# `); `/` offers Heading 4 in prose only, and the prose editor saves with
    /// `edit_doc`, its references written after the save.
    /// <tyr-link type="verifies" target="48a3b6d2-41ca-4520-9ff0-8249d2aefea5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_has_heading_levels() {
        assert_eq!(
            LEVELS.map(|(h, ..)| heading_of(&h.to_uppercase())),
            [1, 2, 3, 4]
        );
        assert!(
            LEVELS[3]
                .2
                .contains("#### at a line's start), not in the outline")
        );
        assert_eq!(heading_of("H3"), 3);
        assert_eq!(heading_of("P"), 0);
        assert_eq!(heading_of("HR"), 0);
        let src = include_str!("wysiwyg.rs");
        for part in [
            r#"{levels.then(|| LEVELS.map(|(h, i, title)| tool(h, i, "", title)))}"#,
            r#"{(!levels).then(|| tool("h2", Icon::Heading, "", if headings == Headings::Below"#,
            "aria-pressed=move || (levels && cmd.starts_with('h'))",
            r#".filter(|(w, _)| levels || *w != "h4")"#,
            r#"prop:disabled=move || cmd == "h2" && no_heading.get()"#,
            r#".filter(|(_, l)| !no_heading.get() || !l.starts_with("Heading"))"#,
            "m.starts_with('#') && headings == Headings::Below && in_first_block(&r)",
        ] {
            assert!(src.contains(part), "{part}");
        }
        let build = include_str!("build.rs");
        let prose = &build[build.find("pub fn prose_editor(").unwrap()..];
        assert!(prose.contains(
            "changed, saving, file.try_get_value().map(|f| (f.clone(), f)), crate::wysiwyg::Headings::Levels, ("
        ));
        assert!(prose.contains("write_text("));
        assert!(prose.contains(r#"saved("tyr-editor")"#));
        let css = include_str!("../static/tyr.css");
        assert!(css.contains(".prose-edit .rich { min-height: 6em; }"));
    }

    /// <tyr-item id="9723f38f-ca53-4a50-834c-2236151947bd" type="unittest">
    /// No key of the web UI or its editor needs AltGr on a Swedish, Norwegian, Danish or
    /// Finnish keyboard, except `@`, which Ctrl+K stands in for, and the typed fence
    /// ```` ``` ```` and `` `x` ``, which the toolbar's Code block and Code stand in for; none
    /// is one the browser keeps (Ctrl+L, T, W, N, R).
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn keys_work_on_nordic_layouts() {
        // Typed with AltGr (or a dead key) on those layouts.
        let altgr = [
            '@', '[', ']', '{', '}', '\\', '|', '~', '$', '£', '€', '`', '´', '^',
        ];
        for (keys, _) in crate::shell::KEYS.iter().chain(EDITOR_KEYS) {
            for c in keys.chars() {
                assert!(
                    !altgr.contains(&c)
                        || (c == '@' && keys.contains("Ctrl+K"))
                        || (c == '`' && (keys.ends_with("```") || keys.contains("`x`"))),
                    "{keys}"
                );
            }
            for reserved in ["Ctrl+L", "Ctrl+T", "Ctrl+W", "Ctrl+N", "Ctrl+R"] {
                assert!(!keys.contains(reserved), "{keys}");
            }
        }
    }
}
