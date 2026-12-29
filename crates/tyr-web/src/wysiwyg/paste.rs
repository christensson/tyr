//! Pasting into the rich editor, one way for all of it: what is pasted becomes Markdown,
//! is read as blocks, and those are put in at the caret. So the editor shows what will be
//! written, never HTML it cannot keep.

use wasm_bindgen::JsCast;
use web_sys::{DomParser, Element, Node, Range, SupportedType};

use super::code::top_of;
use super::read::{cell_runs, flatten, is_table_of_one, numbered, rows_of};
use super::{caret_block, caret_li, document, el, is_atom, li_text, restore, saved_range};
use crate::rich::{self, Edited, Inline, Kind, ReadBack};

/// Rows as a Markdown table, the first its heading, filled to the widest.
pub(super) fn pipe_table(rows: &[Vec<Vec<Inline>>]) -> String {
    let wide = rows.iter().map(Vec::len).max().unwrap_or(0);
    let cell = |runs: &[Inline]| {
        // A cell is one line, and a `|` in code would end it all the same.
        let runs: Vec<Inline> = (runs.iter())
            .map(|r| match r.parts().0 {
                Inline::Break => rich::text(" "),
                Inline::Code(c) if c.contains('|') => rich::text(c),
                _ => r.clone(),
            })
            .collect();
        rich::write_inline(&rich::norm(&runs)).replace('|', "\\|")
    };
    let line = |r: &[Vec<Inline>]| {
        let cells: String = (0..wide)
            .map(
                |k| match r.get(k).map(|c| cell(c)).unwrap_or_default().trim() {
                    "" => "  |".to_string(),
                    c => format!(" {c} |"),
                },
            )
            .collect();
        format!("|{cells}")
    };
    let mut out: Vec<String> = rows.iter().map(|r| line(r)).collect();
    out.insert(1.min(out.len()), format!("|{}", " --- |".repeat(wide)));
    out.join("\n")
}

/// Lines of cells between tabs, as a spreadsheet gives them, as a table; `None` for any
/// other text (code indented by tabs).
pub(super) fn tabs_table(plain: &str) -> Option<String> {
    let lines: Vec<&str> = plain.trim_end_matches(['\r', '\n']).lines().collect();
    let tabs = |l: &str| l.matches('\t').count();
    let n = tabs(lines.first()?);
    if n == 0 || lines.len() < 2 || lines[0].starts_with('\t') || lines.iter().any(|l| tabs(l) != n)
    {
        return None;
    }
    let rows: Vec<Vec<Vec<Inline>>> = (lines.iter())
        .map(|l| l.split('\t').map(|c| vec![rich::text(c.trim())]).collect())
        .collect();
    Some(pipe_table(&rows))
}

/// Plain lines as a list's items, for a caret in one; anything else as it is.
pub(super) fn lines_as_items(plain: &str) -> String {
    let plain_lines = rich::blocks(plain)
        .0
        .iter()
        .all(|b| b.kind == Kind::Paragraph);
    if !plain_lines || plain.trim().lines().count() < 2 {
        return plain.to_string();
    }
    let lines = plain.lines().map(str::trim).filter(|l| !l.is_empty());
    lines
        .map(|l| format!("- {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Paragraphs written with an empty line of breaks between them, apart.
fn apart(runs: Vec<Inline>) -> Vec<Vec<Inline>> {
    let mut out = vec![Vec::new()];
    let mut it = runs.into_iter().peekable();
    while let Some(r) = it.next() {
        if r == Inline::Break && it.peek() == Some(&Inline::Break) {
            while it.next_if_eq(&Inline::Break).is_some() {}
            out.push(Vec::new());
        } else if let Some(p) = out.last_mut() {
            p.push(r);
        }
    }
    out
}

/// Where the pointer is in the editor, as a range.
pub(super) fn range_at(root: &Element, x: i32, y: i32) -> Option<Range> {
    // No browser has both of these; neither is in every version.
    let d: wasm_bindgen::JsValue = document()?.into();
    let call = |name: &str| {
        let f = js_sys::Reflect::get(&d, &name.into()).ok()?;
        let f = f.dyn_into::<js_sys::Function>().ok()?;
        let at = f.call2(&d, &x.into(), &y.into()).ok()?;
        (!at.is_null() && !at.is_undefined()).then_some(at)
    };
    let r = match call("caretRangeFromPoint") {
        Some(r) => r.dyn_into::<Range>().ok()?,
        None => {
            let p = call("caretPositionFromPoint")?;
            let get = |k: &str| js_sys::Reflect::get(&p, &k.into()).ok();
            let n = get("offsetNode")?.dyn_into::<Node>().ok()?;
            let r = document()?.create_range().ok()?;
            r.set_start(&n, get("offset")?.as_f64()? as u32).ok()?;
            r
        }
    };
    let n = r.start_container().ok()?;
    let e = el(&n).cloned().or_else(|| n.parent_element())?;
    (root.contains(Some(&n)) && e.closest(".atom").ok().flatten().is_none()).then_some(r)
}

/// Raised or lowered text as characters, where there are some for all of it (`10²`, `H₂O`);
/// else raised text after a `^`, but for a note's mark (`[1]`).
fn raised(t: &str, up: bool) -> String {
    let from = "0123456789+-";
    let to = if up {
        "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻"
    } else {
        "₀₁₂₃₄₅₆₇₈₉₊₋"
    };
    let one = |c: char| {
        to.chars()
            .nth(from.find(if c == '\u{2212}' { '-' } else { c })?)
    };
    let t = t.trim();
    match t.chars().map(one).collect::<Option<String>>() {
        Some(s) => s,
        None if up && !t.starts_with('[') => format!("^{t}"),
        None => t.to_string(),
    }
}

/// Whether every letter and digit of `shown` is in `md`, in order.
fn all_in(shown: &str, md: &str) -> bool {
    let mut md = md.chars();
    (shown.chars().filter(|c| c.is_alphanumeric())).all(|c| md.any(|m| m == c))
}

/// Pasted HTML as Markdown, and what is to be said of it: what was left out.
fn html_as_markdown(html: &str) -> Option<(String, Vec<&'static str>)> {
    // Parsed apart from the page: nothing of it runs or loads.
    let doc = DomParser::new()
        .and_then(|p| p.parse_from_string(html, SupportedType::TextHtml))
        .ok()?;
    let body: Element = doc.body()?.into();
    let all = |sel: &str| -> Vec<Element> {
        let l = body.query_selector_all(sel).ok();
        l.map_or(Vec::new(), |l| {
            (0..l.length())
                .filter_map(|k| l.get(k)?.dyn_into().ok())
                .collect()
        })
    };
    let within = |from: &Element, tag: &str| {
        if let Ok(n) = doc.create_element(tag) {
            while let Some(c) = from.first_child() {
                let _ = n.append_child(&c);
            }
            let _ = from.replace_with_with_node_1(&n);
        }
    };
    for e in all("script, style, noscript, template, title") {
        e.remove();
    }
    // A formula as tyr draws it: its source is beside it. A footnote's way back is no text.
    for e in all("[data-src] math, .fn-back") {
        e.remove();
    }
    // The editor's marks count in its own blocks only: a page's `atom` is no block of
    // Markdown, and its text would be passed over.
    for e in all("[class], [data-b], [data-gap]") {
        let own = is_atom(&e) && e.has_attribute("data-src");
        for a in ["data-b", "data-gap"] {
            let _ = e.remove_attribute(a);
        }
        if !own {
            let _ = e.remove_attribute("class");
        }
    }
    // A table's caption stands above it.
    for e in all("caption") {
        if let Ok(Some(t)) = e.closest("table") {
            let _ = t.before_with_node_1(&e);
        }
    }
    for e in all(
        "dl, dt, dd, section, article, address, summary, details, caption, figure, figcaption, \
         main, header, footer, nav, aside, fieldset, legend, form, center",
    ) {
        within(&e, "div");
    }
    for e in all("button") {
        within(&e, "span");
    }
    for e in all("sup, sub") {
        let t = raised(&e.text_content().unwrap_or_default(), e.tag_name() == "SUP");
        let _ = e.replace_with_with_str_1(&t);
    }
    // A word processor marks text by style: bold off, on the element around all of it,
    // and on, on spans.
    for e in all("b[style], strong[style], span[style]") {
        let style = e
            .get_attribute("style")
            .unwrap_or_default()
            .replace(' ', "");
        let weight = style
            .split(';')
            .find_map(|s| s.strip_prefix("font-weight:"));
        let heavy = weight.map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600));
        let slanted = style.split(';').any(|s| s == "font-style:italic");
        let span = e.tag_name() == "SPAN";
        let tags: &[&str] = match (span, heavy) {
            (false, Some(false)) => &["span"],
            (true, Some(true)) if slanted => &["strong", "em"],
            (true, Some(true)) => &["strong"],
            (true, _) if slanted => &["em"],
            _ => continue,
        };
        let mut into: Node = e.clone().into();
        for (k, t) in tags.iter().enumerate() {
            let Ok(n) = doc.create_element(t) else {
                continue;
            };
            while let Some(c) = into.first_child() {
                let _ = n.append_child(&c);
            }
            if k == 0 && !span {
                let _ = e.replace_with_with_node_1(&n);
            } else {
                let _ = into.append_child(&n);
            }
            into = n.into();
        }
    }
    for br in all("pre br") {
        let _ = br.replace_with_with_str_1("\n");
    }
    for a in all("a[href]") {
        let href = a.get_attribute("href").unwrap_or_default();
        let solid = href
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control());
        let scheme = solid.take(11).collect::<String>().to_ascii_lowercase();
        if ["javascript:", "vbscript:", "data:"]
            .iter()
            .any(|s| scheme.starts_with(s))
        {
            let _ = a.remove_attribute("href");
            continue;
        }
        let safe = href
            .trim()
            .replace(' ', "%20")
            .replace('(', "%28")
            .replace(')', "%29");
        let _ = a.set_attribute("href", &safe);
    }
    let mut said = Vec::new();
    if !all("img, svg:not([aria-hidden=true]), picture").is_empty() {
        said.push("An image was left out: the text can't hold it.");
    }
    if !all("s, del, strike").is_empty() {
        said.push(
            "Struck-out text was pasted as plain text: check that it still says what you mean.",
        );
    }
    let mut nodes = Vec::new();
    flatten(&body, &mut nodes);
    let mut read: Vec<ReadBack> = Vec::new();
    for n in &nodes {
        let table = el(n).filter(|e| e.tag_name() == "TABLE" && is_table_of_one(e));
        let blocks: Vec<Edited> = match table {
            Some(t) => (rows_of(t).iter().flatten())
                .map(|c| Edited::Paragraph(cell_runs(c)))
                .collect(),
            None => super::read::edited(n).into_iter().collect(),
        };
        let blocks = blocks.into_iter().flat_map(|e| match e {
            Edited::Paragraph(runs) => (apart(runs).into_iter())
                .map(|r| rich::norm(&r))
                .filter(|r| !r.is_empty())
                .map(Edited::Paragraph)
                .collect(),
            e => vec![e],
        });
        read.extend(blocks.map(|edited| ReadBack {
            gap: None,
            at: None,
            src: el(n).and_then(numbered),
            edited,
        }));
    }
    let md = rich::assemble(&read, "", "");
    // Whatever else is on a page: never dropped without a word.
    for e in all(".atom, [data-src], [data-new-ref]") {
        e.remove();
    }
    if !all_in(&body.text_content().unwrap_or_default(), &md) {
        said.push("Some of the pasted text was left out: compare it with where it came from.");
    }
    Some((md, said))
}

/// What is pasted as Markdown, for a caret in a list item or not, and
/// what is to be said of it.
pub(super) fn as_markdown(html: &str, plain: &str, in_li: bool) -> (String, Vec<&'static str>) {
    // A code editor's text, coloured: its text says it, Markdown included.
    let coloured = ["white-space: pre;", "white-space:pre;"]
        .iter()
        .any(|s| html.contains(s));
    if !html.trim().is_empty()
        && (!coloured || plain.is_empty())
        && let Some((md, said)) = html_as_markdown(html)
        && (!md.is_empty() || plain.is_empty())
    {
        return (md, said);
    }
    let plain = plain.replace("\r\n", "\n");
    let md = match tabs_table(&plain) {
        Some(t) => t,
        None if in_li => lines_as_items(&plain),
        None => plain,
    };
    (md, Vec::new())
}

/// The nodes of `n`, taken out of it.
fn taken(n: &Node) -> Vec<Node> {
    let mut out = Vec::new();
    while let Some(c) = n.first_child() {
        let _ = n.remove_child(&c);
        out.push(c);
    }
    out
}

fn blank(n: &Node) -> bool {
    let chips = el(n).and_then(|e| e.query_selector(".ref, .as-written, .atom").ok().flatten());
    let t = n.text_content().unwrap_or_default();
    chips.is_none() && t.replace('\u{200b}', "").trim().is_empty()
}

fn is_list(n: &Node) -> bool {
    el(n).is_some_and(|e| matches!(e.tag_name().as_str(), "UL" | "OL"))
}

/// What follows the caret in `b`, taken out of it.
fn after_caret(r: &Range, b: &Element) -> Option<Vec<Node>> {
    let rest = r.clone_range();
    rest.set_end(b, b.child_nodes().length()).ok()?;
    Some(taken(&rest.extract_contents().ok()?.into()))
}

/// Put `nodes` in at `r`, one after the other, the caret after them.
fn put(r: &Range, nodes: &[Node]) {
    for n in nodes.iter().rev() {
        let _ = r.insert_node(n);
    }
    if let Some(n) = nodes.last() {
        let _ = r.set_start_after(n);
    }
    r.collapse_with_to_start(true);
    restore(r);
}

/// The items the pasted blocks are in a list; `None` when one cannot be an item.
fn items_of(blocks: &[Element]) -> Option<Vec<Element>> {
    if blocks.iter().any(is_atom) {
        return None;
    }
    let d = document()?;
    let mut out = Vec::new();
    for b in blocks {
        let kids = b.children();
        let kids = (0..kids.length()).filter_map(|k| kids.item(k));
        match b.tag_name().as_str() {
            "UL" | "OL" => out.extend(kids),
            "BLOCKQUOTE" => out.extend(items_of(&kids.collect::<Vec<_>>())?),
            _ => {
                let li = d.create_element("li").ok()?;
                for n in taken(b) {
                    let _ = li.append_child(&n);
                }
                out.push(li);
            }
        }
    }
    Some(out)
}

/// Put the pasted `blocks` in at the caret, nothing being selected, and the caret after
/// them. One paragraph is text in the line; in a list the blocks are items; else they
/// stand between the two halves of the block, the first and last paragraph in its lines.
pub(super) fn insert(root: &Element, blocks: &[Element]) {
    let Some(r) = saved_range() else { return };
    let paragraph = |b: &Element| b.tag_name() == "P";
    let li = caret_li(root);
    let at = caret_block(root);
    if let [b] = blocks
        && paragraph(b)
        && at.is_some()
    {
        put(&r, &taken(b));
        root.normalize();
        return;
    }
    if let Some(li) = &li
        && let Some(items) = items_of(blocks)
    {
        let Some(rest) = after_caret(&r, li) else {
            return;
        };
        if li_text(li).trim().is_empty() && blank(li) {
            taken(li);
        }
        let mut last = li.clone();
        for (k, item) in items.iter().enumerate() {
            if k == 0 {
                for n in taken(item) {
                    let _ = li.append_child(&n);
                }
            } else {
                let _ = last.after_with_node_1(item);
                last = item.clone();
            }
        }
        // What followed the caret goes on in the last item, the innermost.
        while let Some(li) = (last.last_element_child())
            .filter(|l| is_list(l))
            .and_then(|l| l.last_element_child())
        {
            last = li;
        }
        let end = last.last_child();
        for n in &rest {
            let _ = last.append_child(n);
        }
        let _ = match &end {
            Some(n) => r.set_start_after(n),
            None => r.set_start(&last, 0),
        };
        r.collapse_with_to_start(true);
        restore(&r);
        root.normalize();
        return;
    }
    // Blocks that cannot stand in the list go after it.
    let top = match (&li, &at) {
        (Some(li), _) => top_of(root, li),
        (None, Some(b)) => Some(b.clone().into()),
        (None, None) => (saved_range())
            .and_then(|r| r.start_container().ok())
            .and_then(|n| top_of(root, &n)),
    };
    let mut blocks = blocks.to_vec();
    let mut tail: Option<Element> = None;
    let mut end: Option<Node> = None;
    let mut keep = true;
    let mut before = false;
    if li.is_none()
        && let Some(b) = &at
        && let Some(rest) = after_caret(&r, b)
    {
        let left = !blank(b);
        let right = rest.iter().any(|n| {
            !blank(n) || el(n).is_some_and(|e| matches!(&*e.class_name(), "ref" | "as-written"))
        });
        if left && blocks.first().is_some_and(paragraph) {
            for n in taken(&blocks.remove(0)) {
                end = Some(n.clone());
                let _ = b.append_child(&n);
            }
        }
        if !left && right {
            // At its start: the block stays what it is, a heading say, after the paste.
            for n in rest {
                let _ = b.append_child(&n);
            }
            before = true;
        } else if right {
            match blocks.last().filter(|p| paragraph(p)) {
                Some(p) => {
                    end = p.last_child();
                    for n in rest {
                        let _ = p.append_child(&n);
                    }
                }
                None => {
                    let p = document().and_then(|d| d.create_element("p").ok());
                    if let Some(p) = p {
                        for n in rest {
                            let _ = p.append_child(&n);
                        }
                        tail = Some(p);
                    }
                }
            }
        } else {
            keep = left;
        }
    }
    let parent = top
        .as_ref()
        .and_then(Node::parent_node)
        .unwrap_or_else(|| root.clone().into());
    let next = match &top {
        Some(t) if before => Some(t.clone()),
        Some(t) => t.next_sibling(),
        None => None,
    };
    for b in blocks.iter().chain(&tail) {
        let _ = parent.insert_before(b, next.as_ref());
    }
    if !keep && let Some(b) = &at {
        b.remove();
    }
    // The caret after what was pasted: in its last block, or beside one kept as source.
    let last = blocks.last();
    let done = match (&end, last) {
        (Some(n), _) if last.is_none_or(|l| l.contains(Some(n))) => r.set_start_after(n),
        (_, Some(l)) if !is_atom(l) => {
            let mut deep: Node = l.clone().into();
            while let Some(c) = (deep.last_child()).filter(|c| {
                el(c).is_some_and(|e| matches!(e.tag_name().as_str(), "LI" | "UL" | "OL" | "P"))
            }) {
                deep = c;
            }
            r.set_start(&deep, deep.child_nodes().length())
        }
        // Beside a block kept as source there is no line to type in: the one after it, or
        // a new one.
        (_, Some(l)) => {
            let next = l
                .next_element_sibling()
                .filter(|n| !is_atom(n))
                .or_else(|| {
                    let p = document()?.create_element("p").ok()?;
                    p.set_inner_html("<br>");
                    l.after_with_node_1(&p).ok()?;
                    Some(p)
                });
            match next {
                Some(n) => r.set_start(&n, 0),
                None => Ok(()),
            }
        }
        _ => Ok(()),
    };
    let _ = done;
    r.collapse_with_to_start(true);
    restore(&r);
    root.normalize();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="13c77e3f-b274-4e8d-a2da-6e36b3462331" type="unittest">
    /// A pasted table, or lines with the same number of tabs, becomes a Markdown table with
    /// its first row as the heading, short rows filled, a `|` in a cell escaped and a line
    /// break in one a space; it reads back as one table block. Code indented by tabs and a
    /// single line are no table.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pasted_tables_become_markdown() {
        let t = |s: &str| vec![rich::text(s)];
        let rows = [
            vec![t("Zone"), t("Set | point")],
            vec![vec![rich::text("North"), Inline::Break, rich::text("wing")]],
            vec![vec![Inline::Code("a|b".into())], t("18 `C")],
        ];
        let md = pipe_table(&rows);
        assert_eq!(
            md,
            "| Zone | Set \\| point |\n| --- | --- |\n| North wing |  |\n| a\\|b | 18 \\`C |"
        );
        assert_eq!(rich::blocks(&md).0.len(), 1);
        let html = crate::md::render(&md, &(), false);
        assert_eq!(html.matches("<td").count(), 4, "{html}");
        assert!(
            html.contains("Set | point") && html.contains("a|b"),
            "{html}"
        );

        assert_eq!(
            tabs_table("Zone\tSet\nNorth\t18\n\t19\n").as_deref(),
            Some("| Zone | Set |\n| --- | --- |\n| North | 18 |\n|  | 19 |")
        );
        for no in ["one\ttwo", "\tlet a;\n\tlet b;", "a\tb\nc", "a\nb", ""] {
            assert_eq!(tabs_table(no), None, "{no:?}");
        }
    }

    /// <tyr-item id="aeba3c9e-8e56-47fc-8ca4-20bcf5400f41" type="unittest">
    /// Plain lines pasted into a list item become items; a text with its own structure, or
    /// of one line, is read as the Markdown it is. An empty line made of line breaks in
    /// pasted HTML parts two paragraphs.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn pasted_lines_become_items() {
        assert_eq!(lines_as_items("l1\nl2\n\n l3\n"), "- l1\n- l2\n- l3");
        for s in ["one line\n", "- a\n- b", "# T\n\nx", "```\na\nb\n```"] {
            assert_eq!(lines_as_items(s), s);
        }
        let (t, br) = (|s: &str| rich::text(s), || Inline::Break);
        assert_eq!(
            apart(vec![t("a"), br(), t("b"), br(), br(), br(), t("c")]),
            [vec![t("a"), br(), t("b")], vec![t("c")]]
        );
    }

    /// <tyr-item id="afc11e26-21d5-4515-a9fc-997a2bda18d0" type="unittest">
    /// Raised and lowered figures keep their meaning as characters (`10²`), other raised
    /// text after a `^`, a note's mark as it is; and text of a page that is not in the
    /// Markdown made of it is noticed.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nothing_pasted_changes_unsaid() {
        assert_eq!(
            (raised("2", true), raised("-3", true)),
            ("²".into(), "⁻³".into())
        );
        assert_eq!(
            (raised("2", false), raised("n", true)),
            ("₂".into(), "^n".into())
        );
        assert_eq!(
            (raised("[1]", true), raised("max", false)),
            ("[1]".into(), "max".into())
        );
        assert!(all_in("Zone\n Set 18", "| Zone | Set |\n| 18 |"));
        assert!(!all_in("Zone Set", "| Zone |"));
    }
}
