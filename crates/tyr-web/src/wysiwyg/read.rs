//! The rich editor's content read back from the page: its blocks, as [`rich::assemble`]
//! writes them.

use wasm_bindgen::JsCast;
use web_sys::{Element, Node};

use super::{code, document, heading_of, paste};
use crate::rich::{self, Edited, Inline, ReadBack};

/// An item's own text, without the lists nested in it: its runs, and those of each further
/// block it holds (pasted paragraphs, say), which are written as items after it.
pub(super) fn li_parts(li: &Node, out: &mut Vec<Vec<Inline>>) {
    let mut line: Vec<Inline> = Vec::new();
    let flush = |line: &mut Vec<Inline>, out: &mut Vec<Vec<Inline>>| {
        let runs = trimmed(std::mem::take(line));
        if !runs.is_empty() {
            out.push(runs);
        }
    };
    let kids = li.child_nodes();
    for j in 0..kids.length() {
        let Some(n) = kids.get(j) else { continue };
        match el(&n).map(|x| x.tag_name()).as_deref() {
            Some("UL" | "OL") => {}
            Some("TABLE") => {
                flush(&mut line, out);
                if let Some(t) = el(&n) {
                    out.extend(rows_of(t).iter().map(|r| {
                        let cells = r.iter().flat_map(|c| [cell_runs(c), vec![rich::text(" ")]]);
                        trimmed(cells.flatten().collect())
                    }));
                }
            }
            Some("PRE") => {
                flush(&mut line, out);
                let code = n.text_content().unwrap_or_default();
                let code = code.lines().map(str::trim).filter(|l| !l.is_empty());
                out.extend(code.map(|l| vec![Inline::Code(l.to_string())]));
            }
            Some(t) if is_block(t) || el(&n).is_some_and(holds_blocks) => {
                flush(&mut line, out);
                li_parts(&n, out);
            }
            _ => read_node(&n, false, false, &mut line),
        }
    }
    flush(&mut line, out);
}

/// A list's items, nested ones one deeper; a list the browser put straight inside a list
/// (not in an item) counts as nested in the item before it.
fn read_list(list: &Element, depth: usize, out: &mut Vec<rich::Item>) {
    let ordered = list.tag_name() == "OL";
    let kids = list.children();
    for k in 0..kids.length() {
        let Some(c) = kids.item(k) else { continue };
        match c.tag_name().as_str() {
            "LI" => {
                let mut parts = Vec::new();
                li_parts(&c, &mut parts);
                // Emptied, its own list stands where it stood.
                let sub_depth = depth + usize::from(!parts.is_empty());
                out.extend(parts.into_iter().map(|runs| rich::Item {
                    depth,
                    ordered,
                    runs,
                }));
                let subs = c.children();
                for j in 0..subs.length() {
                    if let Some(sub) = subs.item(j)
                        && matches!(sub.tag_name().as_str(), "UL" | "OL")
                    {
                        read_list(&sub, sub_depth, out);
                    }
                }
            }
            "UL" | "OL" => read_list(&c, depth + 1, out),
            _ => {}
        }
    }
}

/// Depths as Markdown can hold them: the first item at the top, none more than one deeper
/// than the item above, and items that stood beside each other still do (an emptied
/// item's children move up together).
pub(super) fn level(items: &mut [rich::Item]) {
    let mut over: Vec<usize> = Vec::new();
    for it in items {
        while over.last().is_some_and(|d| *d >= it.depth) {
            over.pop();
        }
        over.push(it.depth);
        it.depth = over.len() - 1;
    }
}

pub(super) fn el(n: &Node) -> Option<&Element> {
    n.dyn_ref::<Element>()
}

/// The runs of an element: its text with the marks the editor knows; anything else
/// counts for its text only.
fn read_inline(n: &Node, bold: bool, italic: bool, out: &mut Vec<Inline>) {
    let kids = n.child_nodes();
    for k in 0..kids.length() {
        if let Some(c) = kids.get(k) {
            read_node(&c, bold, italic, out);
        }
    }
}

/// The runs of one node ([`read_inline`]).
fn read_node(c: &Node, bold: bool, italic: bool, out: &mut Vec<Inline>) {
    if c.node_type() == Node::TEXT_NODE {
        let t: String = c
            .text_content()
            .unwrap_or_default()
            .chars()
            .filter(|&ch| ch != '\u{200b}' && ch != '\u{feff}')
            .map(|ch| {
                if ch == '\u{a0}' || ch == '\n' {
                    ' '
                } else {
                    ch
                }
            })
            .collect();
        out.push(Inline::Text {
            text: t,
            bold,
            italic,
        });
        return;
    }
    let Some(e) = el(c) else { return };
    // Chrome sometimes writes a mark as the style of another's element, by its keyword; the
    // number a heading's text brings along when joined to a line is no mark.
    let style = e
        .get_attribute("style")
        .unwrap_or_default()
        .replace(' ', "");
    let styled = |on: &str, off: &str, now: bool| match style
        .split(';')
        .rev()
        .find(|s| *s == on || *s == off)
    {
        Some(s) => s == on,
        None => now,
    };
    let tag = e.tag_name();
    let bold = styled(
        "font-weight:bold",
        "font-weight:normal",
        bold || matches!(tag.as_str(), "STRONG" | "B"),
    );
    let italic = styled(
        "font-style:italic",
        "font-style:normal",
        italic || matches!(tag.as_str(), "EM" | "I"),
    );
    let marked = |r: Inline| rich::marked(r, bold, italic);
    if let Some(src) = as_written(e) {
        out.push(marked(Inline::AsWritten(src)));
        return;
    }
    match tag.as_str() {
        "CODE" => match one_line(c) {
            t if t.is_empty() => {}
            t => out.push(marked(Inline::Code(t))),
        },
        // A link without text (around an image, say) or without an address is no link.
        "A" => match (one_line(c), e.get_attribute("href").unwrap_or_default()) {
            (t, _) if t.trim().is_empty() => {}
            (_, href) if href.is_empty() => read_inline(c, bold, italic, out),
            (text, href) => out.push(marked(Inline::Link { text, href })),
        },
        "BR" => out.push(Inline::Break),
        // A chip pasted from elsewhere counts only if it holds a reference.
        "SPAN"
            if e.get_attribute("data-src").is_some_and(|s| {
                s.starts_with("<tyr-ref ")
                    && rich::inline(&s).is_some_and(|r| matches!(r.as_slice(), [Inline::Ref(_)]))
            }) =>
        {
            let src = e.get_attribute("data-src").unwrap_or_default();
            out.push(marked(Inline::Ref(src)));
        }
        "SPAN"
            if e.get_attribute("data-new-ref")
                .is_some_and(|id| rich::is_ref_target(&id)) =>
        {
            let id = e.get_attribute("data-new-ref").unwrap_or_default();
            out.push(marked(Inline::NewRef(id)));
        }
        "BUTTON" | "TEXTAREA" | "SCRIPT" | "STYLE" | "IMG" => {}
        _ => read_inline(c, bold, italic, out),
    }
}

/// The formula or `\$` an element stands for; `None` for one pasted from elsewhere that holds
/// anything else.
fn as_written(e: &Element) -> Option<String> {
    let src = e
        .get_attribute("data-src")
        .filter(|_| e.tag_name() == "SPAN")?;
    match rich::inline(&src)?.as_slice() {
        [Inline::AsWritten(of)] if *of == src => Some(src),
        _ => None,
    }
}

/// A node's text, its line ends as spaces.
fn one_line(n: &Node) -> String {
    let t = n.text_content().unwrap_or_default();
    t.replace("\r\n", " ").replace(['\n', '\r'], " ")
}

/// A table's rows, each its cells; a table inside a cell is the cell's text.
pub(super) fn rows_of(table: &Element) -> Vec<Vec<Element>> {
    let list = |e: &Element, sel: &str| -> Vec<Element> {
        let l = e.query_selector_all(sel).ok();
        l.map_or(Vec::new(), |l| {
            (0..l.length())
                .filter_map(|k| l.get(k)?.dyn_into().ok())
                .collect()
        })
    };
    let own = |e: &Element| {
        let t = e.closest("table").ok().flatten();
        t.is_some_and(|t| t.is_same_node(Some(table)))
    };
    let mut rows = Vec::new();
    // Cells over several rows: for each column how many rows below still have one, and an
    // empty cell for them, so that the row's own cells keep their columns.
    let mut below: Vec<(usize, Option<Element>)> = Vec::new();
    for tr in list(table, "tr").iter().filter(|t| own(t)) {
        let mut row: Vec<Element> = Vec::new();
        let down = |row: &mut Vec<Element>, below: &mut Vec<(usize, Option<Element>)>| {
            while let Some((n, e)) = below.get_mut(row.len()).filter(|b| b.0 > 0) {
                *n -= 1;
                match e
                    .as_ref()
                    .and_then(|e| e.clone_node().ok()?.dyn_into().ok())
                {
                    Some(e) => row.push(e),
                    None => break,
                }
            }
        };
        for c in list(tr, "td, th").into_iter().filter(own) {
            down(&mut row, &mut below);
            // A cell over several columns: empty ones after it.
            let span = |of: &str| {
                let n = c.get_attribute(of).and_then(|n| n.parse::<usize>().ok());
                n.unwrap_or(1).clamp(1, 50)
            };
            let (wide, high) = (span("colspan"), span("rowspan"));
            let empty: Option<Element> = c.clone_node().ok().and_then(|n| n.dyn_into().ok());
            row.push(c);
            for k in 0..wide {
                if k > 0 {
                    row.extend(
                        empty
                            .clone()
                            .and_then(|e| e.clone_node().ok()?.dyn_into().ok()),
                    );
                }
                let at = row.len() - 1;
                if below.len() <= at {
                    below.resize(at + 1, (0, None));
                }
                below[at] = (high - 1, empty.clone());
            }
        }
        down(&mut row, &mut below);
        if !row.is_empty() {
            rows.push(row);
        }
    }
    rows
}

/// A table of one cell (a frame around a text) is no table.
pub(super) fn is_table_of_one(table: &Element) -> bool {
    matches!(rows_of(table).as_slice(), [r] if r.len() == 1)
}

/// A cell's text in one run, its blocks apart by a space.
pub(super) fn cell_runs(cell: &Element) -> Vec<Inline> {
    fn walk(n: &Node, out: &mut Vec<Inline>) {
        let kids = n.child_nodes();
        for c in (0..kids.length()).filter_map(|k| kids.get(k)) {
            let block = el(&c).is_some_and(|e| {
                is_block(&e.tag_name())
                    || holds_blocks(e)
                    || matches!(e.tag_name().as_str(), "LI" | "TBODY" | "TR" | "TD" | "TH")
            });
            if block {
                out.push(rich::text(" "));
                walk(&c, out);
                out.push(rich::text(" "));
            } else {
                read_node(&c, false, false, out);
            }
        }
    }
    let mut v = Vec::new();
    walk(cell, &mut v);
    trimmed(v)
}

/// The words the editor shows, but not those of references and of blocks edited as source, a
/// formula as one [`rich::HELD`]:
/// what [`rich::lost`] compares with what is read and written.
pub(super) fn shown_words(root: &Element) -> String {
    fn walk(n: &Node, top: bool, out: &mut String) {
        let kids = n.child_nodes();
        for c in (0..kids.length()).filter_map(|k| kids.get(k)) {
            let Some(e) = el(&c) else {
                if c.node_type() == Node::TEXT_NODE {
                    out.push_str(&c.text_content().unwrap_or_default());
                }
                continue;
            };
            let tag = e.tag_name();
            if as_written(e).is_some() {
                out.push(rich::HELD);
                continue;
            }
            let source = is_atom(e) || top && matches!(tag.as_str(), "PRE" | "TABLE" | "HR");
            let chip =
                e.has_attribute("data-new-ref") || tag == "SPAN" && e.has_attribute("data-src");
            if source || chip || matches!(tag.as_str(), "BUTTON" | "TEXTAREA" | "SCRIPT" | "STYLE")
            {
                continue;
            }
            let apart = is_block(&tag) || matches!(tag.as_str(), "BR" | "LI" | "TR" | "TD" | "TH");
            if apart {
                out.push(' ');
            }
            walk(
                &c,
                top && matches!(tag.as_str(), "DIV" | "P" | "BLOCKQUOTE"),
                out,
            );
            if apart {
                out.push(' ');
            }
        }
    }
    let mut out = String::new();
    walk(root, true, &mut out);
    out
}

fn runs_of(n: &Node) -> Vec<Inline> {
    let mut v = Vec::new();
    read_inline(n, false, false, &mut v);
    trimmed(v)
}

/// Runs as they read, without the spaces at either end, which are not text.
fn trimmed(v: Vec<Inline>) -> Vec<Inline> {
    let mut v = rich::norm(&v);
    if let Some(Inline::Text { text, .. }) = v.first_mut() {
        *text = text.trim_start().to_string();
    }
    if let Some(Inline::Text { text, .. }) = v.last_mut() {
        *text = text.trim_end().to_string();
    }
    rich::merge(v)
}

/// What a block of the editor holds; `None` for an empty one (emptied, or the empty half
/// of a paragraph split at its start), which is gone: the block it shares its attributes
/// with, if any, keeps them.
pub(super) fn edited(c: &Node) -> Option<Edited> {
    let Some(e) = el(c) else {
        let t = c.text_content().unwrap_or_default();
        let t = t.replace('\u{200b}', "");
        return (!t.trim().is_empty()).then(|| Edited::Paragraph(vec![rich::text(t.trim())]));
    };
    if is_atom(e) {
        let ta = (e.query_selector("textarea").ok().flatten())
            .and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok());
        return Some(Edited::Source(match ta {
            Some(t) => t.value(),
            None => e.get_attribute("data-src").unwrap_or_default(),
        }));
    }
    let tag = e.tag_name();
    match tag.as_str() {
        "H1" | "H2" | "H3" | "H4" | "H5" | "H6" => {
            // A heading is one line.
            let runs = runs_of(c).into_iter().map(|r| match r {
                Inline::Break => rich::text(" "),
                r => r,
            });
            Some(Edited::Heading(
                heading_of(&tag),
                rich::norm(&runs.collect::<Vec<_>>()),
            ))
        }
        "UL" | "OL" => {
            let mut items = Vec::new();
            read_list(e, 0, &mut items);
            level(&mut items);
            (!items.is_empty()).then_some(Edited::List {
                ordered: tag == "OL",
                items,
            })
        }
        "BLOCKQUOTE" => {
            let mut parts = Vec::new();
            flatten(c, &mut parts);
            let parts: Vec<Edited> = parts.iter().filter_map(edited).collect();
            (!parts.is_empty()).then_some(Edited::Quote(parts))
        }
        "PRE" => {
            let text = c.text_content().unwrap_or_default();
            Some(Edited::Source(code::code_block("", &[text], false).0))
        }
        "HR" => Some(Edited::Source("---".into())),
        "TABLE" if is_table_of_one(e) => {
            let runs: Vec<Inline> = rows_of(e).iter().flatten().flat_map(cell_runs).collect();
            (!runs.is_empty()).then_some(Edited::Paragraph(runs))
        }
        "TABLE" => {
            let rows: Vec<Vec<Vec<Inline>>> = (rows_of(e).iter())
                .map(|r| r.iter().map(cell_runs).collect())
                .collect();
            (!rows.is_empty()).then(|| Edited::Source(paste::pipe_table(&rows)))
        }
        _ => Some(runs_of(c))
            .filter(|r| !r.is_empty())
            .map(Edited::Paragraph),
    }
}

/// A list numbered from another number than 1 (a pasted one), as a source to write it like.
pub(super) fn numbered(e: &Element) -> Option<String> {
    let n: u32 = e.get_attribute("start")?.parse().ok()?;
    (e.tag_name() == "OL" && n != 1).then(|| format!("{n}. x"))
}

/// The editor's blocks read back.
pub fn read_back(root: &Element) -> Vec<ReadBack> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut nodes = Vec::new();
    flatten(root, &mut nodes);
    for c in nodes {
        let Some(edited) = edited(&c) else { continue };
        let Some(e) = el(&c) else {
            out.push(ReadBack {
                gap: None,
                at: None,
                src: None,
                edited,
            });
            continue;
        };
        // A block the browser split keeps the attributes of the one it came from: only
        // the first that is read counts as that block. A block the editor drew has a gap
        // (an element pasted from Document's view has `data-b` alone).
        let b = e
            .get_attribute("data-b")
            .filter(|_| e.has_attribute("data-gap"));
        let first = b.clone().is_some_and(|b| seen.insert(b));
        let (gap, at, src) = if first {
            (
                e.get_attribute("data-gap"),
                b.and_then(|b| b.parse().ok()),
                e.get_attribute("data-src"),
            )
        } else {
            (None, None, numbered(e))
        };
        out.push(ReadBack {
            gap,
            at,
            src,
            edited,
        });
    }
    out
}

pub(super) fn is_block(tag: &str) -> bool {
    matches!(
        tag,
        "P" | "DIV"
            | "H1"
            | "H2"
            | "H3"
            | "H4"
            | "H5"
            | "H6"
            | "UL"
            | "OL"
            | "BLOCKQUOTE"
            | "PRE"
            | "HR"
            | "TABLE"
    )
}

/// Whether an element that is no block itself has blocks in it (a section, a span around
/// paragraphs).
fn holds_blocks(e: &Element) -> bool {
    const BLOCKS: &str = "p, div, h1, h2, h3, h4, h5, h6, ul, ol, blockquote, pre, hr, table";
    !is_block(&e.tag_name()) && e.query_selector(BLOCKS).ok().flatten().is_some()
}

pub(super) fn is_atom(e: &Element) -> bool {
    e.get_attribute("class")
        .is_some_and(|c| c.split(' ').any(|x| x == "atom"))
}

/// The editor's blocks in order. The browser sometimes puts blocks inside a paragraph
/// (a list made in an empty line, say): such a paragraph gives its blocks, and the text
/// between them as paragraphs of their own.
pub(super) fn flatten(parent: &Node, out: &mut Vec<Node>) {
    let kids = parent.child_nodes();
    let mut loose: Vec<Node> = Vec::new();
    let flush = |loose: &mut Vec<Node>, out: &mut Vec<Node>| {
        if loose.is_empty() {
            return;
        }
        if let Some(p) = document().and_then(|d| d.create_element("p").ok()) {
            for n in loose.drain(..) {
                if let Ok(c) = n.clone_node_with_deep(true) {
                    let _ = p.append_child(&c);
                }
            }
            out.push(p.into());
        }
        loose.clear();
    };
    let nested = |e: &Element| {
        let k = e.children();
        (0..k.length()).any(|i| k.item(i).is_some_and(|c| is_block(&c.tag_name())))
    };
    for k in 0..kids.length() {
        let Some(c) = kids.get(k) else { continue };
        match el(&c) {
            Some(e) if matches!(e.tag_name().as_str(), "P" | "DIV") && !is_atom(e) && nested(e) => {
                flush(&mut loose, out);
                flatten(&c, out);
            }
            Some(e) if is_block(&e.tag_name()) => {
                flush(&mut loose, out);
                out.push(c);
            }
            Some(e) if holds_blocks(e) => {
                flush(&mut loose, out);
                flatten(&c, out);
            }
            _ if parent
                .dyn_ref::<Element>()
                .is_some_and(|p| p.get_attribute("contenteditable").is_some()) =>
            {
                // Loose text at the editor's top level is a block of its own.
                flush(&mut loose, out);
                out.push(c);
            }
            _ => loose.push(c),
        }
    }
    flush(&mut loose, out);
}

/// Lifts blocks the browser put inside a top-level paragraph out to the top level, the
/// text around them in paragraphs of their own, so that later commands (a heading made
/// with `# `, say) act on one block. The caret stays where it was.
pub(super) fn unnest(root: &Element) {
    let Some(d) = document() else { return };
    let sel = web_sys::window().and_then(|w| w.get_selection().ok().flatten());
    let caret = sel
        .as_ref()
        .and_then(|s| Some((s.anchor_node()?, s.anchor_offset())));
    let kids = root.children();
    let tops: Vec<Element> = (0..kids.length()).filter_map(|i| kids.item(i)).collect();
    let mut moved = false;
    for top in tops {
        if !matches!(top.tag_name().as_str(), "P" | "DIV") || is_atom(&top) {
            continue;
        }
        let inner = top.children();
        if !(0..inner.length()).any(|i| inner.item(i).is_some_and(|c| is_block(&c.tag_name()))) {
            continue;
        }
        let nodes: Vec<Node> = {
            let c = top.child_nodes();
            (0..c.length()).filter_map(|i| c.get(i)).collect()
        };
        let mut para: Option<Element> = None;
        for n in nodes {
            if el(&n).is_some_and(|e| is_block(&e.tag_name())) {
                para = None;
                let _ = root.insert_before(&n, Some(&top));
            } else {
                if para.is_none()
                    && let Ok(p) = d.create_element("p")
                {
                    let _ = root.insert_before(&p, Some(&top));
                    para = Some(p);
                }
                if let Some(p) = &para {
                    let _ = p.append_child(&n);
                }
            }
        }
        top.remove();
        moved = true;
    }
    if moved && let (Some(s), Some((n, o))) = (sel, caret) {
        let _ = s.collapse_with_offset(Some(&n), o);
    }
}
