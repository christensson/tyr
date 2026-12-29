//! The WYSIWYG editor's model (ADR 0021, M5), pure and tested natively: Markdown text as
//! blocks that keep their source, an inline model the editor can show and read back, and
//! the Markdown written from it.
//!
//! A block is edited as rich text only when this module understands all of it and writes
//! it back as it reads (`editable`); anything else (code, tables, tyr blocks, HTML,
//! footnotes, line breaks written as two spaces, `_emphasis_`…) is an atom, shown rendered and edited as source.
//! A block the user did not change is written back byte for byte.

mod kept;
mod lines;
pub use kept::{CARET, HELD, caret_in, differs_at, lost, unsafe_at};

use crate::md::{self, Marker, MarkerKind};
use lines::{Like, Whole, laid_as, soft};
use tyr_core::markdown::{Marks, math_block, setext_underline};

/// What a block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Paragraph,
    Heading(u8),
    List { ordered: bool },
    Quote,
    Atom,
}

/// A block of the text: what precedes it (newlines and blank lines) and its own lines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub kind: Kind,
    pub gap: String,
    pub src: String,
}

/// Text: a block's content, with its marks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Inline {
    Text {
        text: String,
        bold: bool,
        italic: bool,
    },
    Code(String),
    Link {
        text: String,
        href: String,
    },
    /// A `<tyr-ref>` as written.
    Ref(String),
    /// A reference added in the editor: its target's id (`check --fix` writes its text).
    NewRef(String),
    /// A formula, or a `\$`: written back byte for byte, in the editor one piece.
    AsWritten(String),
    /// A line break that is kept (Shift+Enter): a backslash at the line's end.
    Break,
    /// Code, a link, a reference or a formula in bold or italic text ([`marked`]).
    Marked {
        bold: bool,
        italic: bool,
        of: Box<Inline>,
    },
}

pub fn text(t: &str) -> Inline {
    Inline::Text {
        text: t.to_string(),
        bold: false,
        italic: false,
    }
}

/// A list item: how deep it is nested (0 at the top), whether its own list is numbered,
/// and its text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub depth: usize,
    pub ordered: bool,
    pub runs: Vec<Inline>,
}

/// The text split into blocks, and what follows the last one. Joining every block's
/// `gap` and `src`, then the tail, gives the text back.
pub fn blocks(text: &str) -> (Vec<Block>, String) {
    let lines: Vec<&str> = text.split('\n').collect();
    let blank = |l: &str| l.trim().is_empty();
    let mut out = Vec::new();
    let mut prev_end: Option<usize> = None;
    let mut i = 0;
    while i < lines.len() {
        if blank(lines[i]) {
            i += 1;
            continue;
        }
        let (end, kind) = block_at(&lines, i);
        let gap = match prev_end {
            None if i == 0 => String::new(),
            None => format!("{}\n", lines[..i].join("\n")),
            Some(p) if p == i => "\n".to_string(),
            Some(p) => format!("\n{}\n", lines[p..i].join("\n")),
        };
        out.push(Block {
            kind,
            gap,
            src: lines[i..end].join("\n"),
        });
        prev_end = Some(end);
        i = end;
    }
    let tail = match prev_end {
        None => text.to_string(),
        Some(p) if p == lines.len() => String::new(),
        Some(p) => format!("\n{}", lines[p..].join("\n")),
    };
    (out, tail)
}

/// Leading spaces, at most three, then the rest.
fn unindent(l: &str) -> Option<&str> {
    let n = l.len() - l.trim_start_matches(' ').len();
    (n <= 3 && !l.starts_with('\t')).then(|| &l[n..])
}

fn heading_level(l: &str) -> Option<u8> {
    let t = unindent(l)?;
    let n = t.chars().take_while(|&c| c == '#').count();
    ((1..=6).contains(&n) && (t.len() == n || t[n..].starts_with(' '))).then_some(n as u8)
}

/// A list item's marker and the content after it, by the viewer's rule (`md::list_marker`)
/// after at most three spaces.
fn list_marker(l: &str) -> Option<(Marker, &str)> {
    md::list_marker(unindent(l)?).filter(|(m, _)| m.indent == 0)
}

/// A list's items as lines: depth, numbered, the item's lines (its marker taken off).
/// An item is nested when its marker stands at or after the content of the item above,
/// counted as its marker and one space (`- a` then `  - b`; `1.  a` then `   - b`), as
/// the viewer nests it. `None` for what the editor does not keep as a list: an item of
/// another kind beside one (another bullet or delimiter: a new list, in Markdown), a tab,
/// a marker indented further than its place allows.
fn list_shape(src: &str) -> Option<Vec<(usize, bool, Vec<&str>)>> {
    struct Open {
        marker: usize,
        content: usize,
        kind: MarkerKind,
    }
    let mut open: Vec<Open> = Vec::new();
    let mut items: Vec<(usize, bool, Vec<&str>)> = Vec::new();
    let mut top: Option<MarkerKind> = None;
    // After a blank line only the next item may follow: a second paragraph of an item is
    // more than a line of text here.
    let mut blank = false;
    let lines: Vec<&str> = src.split('\n').collect();
    // The line after a `$$` block, in which a marker is none.
    let mut math = 0;
    for (n, l) in lines.iter().copied().enumerate() {
        if l.trim().is_empty() {
            blank = true;
            continue;
        }
        let indent = l.len() - l.trim_start_matches(' ').len();
        let t = &l[indent..];
        if t.starts_with('\t') {
            return None;
        }
        let marker = list_marker(t);
        // Such a block as an item of its own, or in one.
        if n < math && marker.is_some() {
            return None;
        }
        let own = marker.map_or(t, |(_, rest)| rest.trim_start());
        if n >= math && own.starts_with("$$") {
            let mut from = vec![own];
            from.extend(lines[n + 1..].iter().map(|l| l.trim_start()));
            math = n + math_block(&from, 0).map_or(0, |(_, end)| end);
        }
        let Some((m, rest)) = marker else {
            // Nor a heading or a quote right under an item: written in its line, it would
            // be text of the item.
            if blank || interrupts(t) {
                return None;
            }
            items.last_mut()?.2.push(l);
            continue;
        };
        blank = false;
        // The content column for nesting: the marker and one space, also when more spaces
        // follow it (the viewer nests anything indented past a marker).
        let (kind, width) = (m.kind, t.find(' ').map_or(m.width, |k| k + 1));
        loop {
            match open.last() {
                None => break,
                Some(o) if indent >= o.content => {
                    if indent > o.content + 3 {
                        return None;
                    }
                    break;
                }
                Some(o) if indent >= o.marker => {
                    if o.kind != kind {
                        return None;
                    }
                    open.pop();
                    break;
                }
                Some(_) => {
                    open.pop();
                }
            }
        }
        if open.is_empty() {
            if indent > 3 || top.is_some_and(|k| k != kind) {
                return None;
            }
            top = Some(kind);
        }
        items.push((open.len(), m.ordered(), vec![rest]));
        open.push(Open {
            marker: indent,
            content: indent + width,
            kind,
        });
    }
    Some(items)
}

/// A list block's items, with their nesting and text; `None` when the editor cannot keep
/// all of it.
pub fn list_items(src: &str) -> Option<Vec<Item>> {
    list_shape(src)?
        .into_iter()
        .map(|(depth, ordered, lines)| {
            Some(Item {
                depth,
                ordered,
                runs: inline(&joined(&lines)?)?,
            })
        })
        .collect()
}

fn same_items(a: &[Item], b: &[Item]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.depth == y.depth && x.ordered == y.ordered && norm(&x.runs) == norm(&y.runs)
        })
}

fn fence(l: &str) -> Option<(char, usize)> {
    let t = unindent(l)?;
    let c = t.chars().next()?;
    let n = t.chars().take_while(|&x| x == c).count();
    // Code in a line of text (```` ```a``` ````) is no fence.
    let code = c == '`' && t[n..].contains('`');
    ((c == '`' || c == '~') && n >= 3 && !code).then_some((c, n))
}

fn is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

/// Whether a line starts a block of HTML: a reference is text, also first in a line, and so
/// is a `<` before anything that is no tag (`< 5 ms`).
fn is_html(t: &str) -> bool {
    let tag = |t: &str| t.starts_with(|c: char| c.is_ascii_alphabetic() || "/!?".contains(c));
    t.strip_prefix('<').is_some_and(tag) && !t.starts_with("<tyr-ref")
}

/// Whether a line starts a block of its own (and so ends a paragraph).
fn interrupts(l: &str) -> bool {
    let t = l.trim_start();
    heading_level(l).is_some()
        || fence(l).is_some()
        || t.starts_with('>')
        || is_html(t)
        || t.starts_with('|')
        || is_rule(l)
        || list_marker(l).is_some_and(|(m, rest)| m.interrupts(rest))
}

/// The block starting on line `i`: where it ends (exclusive) and its kind.
fn block_at(lines: &[&str], i: usize) -> (usize, Kind) {
    let l = lines[i];
    let t = l.trim_start();
    let blank = |l: &str| l.trim().is_empty();
    let until_blank = |from: usize| {
        let mut j = from;
        while j < lines.len() && !blank(lines[j]) {
            j += 1;
        }
        j
    };
    if let Some((c, n)) = fence(l) {
        let mut j = i + 1;
        while j < lines.len() {
            if fence(lines[j]).is_some_and(|(c2, n2)| c2 == c && n2 >= n)
                && lines[j].trim().chars().all(|x| x == c)
            {
                return (j + 1, Kind::Atom);
            }
            j += 1;
        }
        return (j, Kind::Atom);
    }
    for name in ["list", "table", "query"] {
        if t.starts_with(&format!("<tyr-{name}")) {
            let close = format!("</tyr-{name}>");
            let mut j = i;
            while j < lines.len() {
                if lines[j].trim() == close || (j == i && lines[j].trim_end().ends_with("/>")) {
                    return (j + 1, Kind::Atom);
                }
                j += 1;
            }
            return (j, Kind::Atom);
        }
    }
    if l.starts_with("    ") || l.starts_with('\t') || is_html(t) || t.starts_with('|') {
        return (until_blank(i), Kind::Atom);
    }
    if t.starts_with("[^") {
        return (until_blank(i), Kind::Atom);
    }
    if let Some((_, end)) = math_block(lines, i) {
        return (end, Kind::Atom);
    }
    if is_rule(l) {
        return (i + 1, Kind::Atom);
    }
    if let Some(n) = heading_level(l) {
        return (i + 1, Kind::Heading(n));
    }
    if let Some(after) = t.strip_prefix('>') {
        let mut j = i;
        while j < lines.len() && lines[j].trim_start().starts_with('>') {
            j += 1;
        }
        let alert = after.trim_start().starts_with("[!");
        return (j, if alert { Kind::Atom } else { Kind::Quote });
    }
    if let Some((m, _)) = list_marker(l) {
        let mut j = until_blank(i);
        // Over a blank line to what is indented under the marker, which is the item's, as
        // the viewer reads it (`md::list`): apart, it would be written as a block after the
        // list once the list is edited.
        let lead = |l: &str| l.len() - l.trim_start_matches([' ', '\t']).len();
        while j + 1 < lines.len() && !blank(lines[j + 1]) && lead(lines[j + 1]) > lead(l) {
            j = until_blank(j + 1);
        }
        // A list the editor cannot keep (items of another kind beside each other, code
        // in an item): edited as source.
        let kept = list_shape(&lines[i..j].join("\n")).is_some()
            && !lines[i + 1..j].iter().any(|x| fence(x).is_some());
        return (
            j,
            if kept {
                Kind::List {
                    ordered: m.ordered(),
                }
            } else {
                Kind::Atom
            },
        );
    }
    let mut j = i + 1;
    while j < lines.len()
        && !blank(lines[j])
        && !interrupts(lines[j])
        && math_block(lines, j).is_none()
    {
        // Underlined: a setext heading, edited as source, also where `-` makes one
        // elsewhere only.
        if setext_underline(lines[j]).is_some() || lines[j].trim() == "-" {
            return (j + 1, Kind::Atom);
        }
        j += 1;
    }
    // A setext heading: edited as source.
    if j < lines.len() && !blank(lines[j]) && lines[j].trim().chars().all(|c| c == '=' || c == '-')
    {
        return (j + 1, Kind::Atom);
    }
    (j, Kind::Paragraph)
}

/// Lines as one text ([`soft`]); `None` for a break written as two trailing spaces, which
/// the editor does not keep.
fn joined(lines: &[&str]) -> Option<String> {
    let (_, but_last) = lines.split_last()?;
    if but_last.iter().any(|l| l.ends_with("  ")) {
        return None;
    }
    let lines: Vec<&str> = lines.iter().map(|l| l.trim()).collect();
    Some(soft(&lines.join("\n")))
}

/// A quote's text, without its `>`s.
fn quoted(src: &str) -> Option<String> {
    let lines: Option<Vec<&str>> = src
        .split('\n')
        .map(|l| {
            let t = l.trim_start().strip_prefix('>')?;
            Some(t.strip_prefix(' ').unwrap_or(t))
        })
        .collect();
    Some(lines?.join("\n"))
}

/// The inline content of a block: one run of lines for a paragraph or heading, one per
/// paragraph for a quote, one per item for a list. `None` when the editor cannot keep all
/// of it.
pub fn content(b: &Block) -> Option<Vec<Vec<Inline>>> {
    let lines: Vec<&str> = b.src.split('\n').collect();
    match b.kind {
        Kind::Atom => None,
        Kind::Paragraph => Some(vec![inline(&joined(&lines)?)?]),
        Kind::Heading(n) => {
            let t = unindent(lines[0])?[n as usize..].trim();
            // Closing `#`s after a space are no text; `C#` and `\#` are.
            let open = t.trim_end_matches('#');
            if open.len() < t.len() && (open.is_empty() || open.ends_with(' ')) {
                return None;
            }
            Some(vec![inline(t)?])
        }
        // A quote holding anything but paragraphs is kept as source.
        Kind::Quote => {
            let (inner, _) = blocks(&quoted(&b.src)?);
            (!inner.is_empty() && inner.iter().all(|b| b.kind == Kind::Paragraph))
                .then(|| inner.iter().map(|b| Some(content(b)?.remove(0))).collect())?
        }
        Kind::List { .. } => Some(list_items(&b.src)?.into_iter().map(|i| i.runs).collect()),
    }
}

/// Inline Markdown as runs; `None` for anything the editor cannot write back as read:
/// HTML other than `<tyr-ref>`, images, footnotes, reference links, entities,
/// `__`/`_` emphasis, strike-through, and unmatched markers.
pub fn inline(s: &str) -> Option<Vec<Inline>> {
    let c: Vec<char> = s.chars().collect();
    let at: Vec<usize> = s.char_indices().map(|(k, _)| k).collect();
    let marks = Marks::of(s);
    let mut out: Vec<Inline> = Vec::new();
    let mut buf = String::new();
    let (mut bold, mut italic) = (false, false);
    let flush = |buf: &mut String, out: &mut Vec<Inline>, bold: bool, italic: bool| {
        if !buf.is_empty() {
            out.push(Inline::Text {
                text: std::mem::take(buf),
                bold,
                italic,
            });
        }
    };
    let alnum = |k: Option<&char>| k.is_some_and(|c| c.is_alphanumeric());
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        // A formula, and a dollar that is written so as to be none.
        let whole = match ch {
            '$' => marks.math_at(at[i]).map(|m| m.len),
            '\\' if c.get(i + 1) == Some(&'$') => Some(2),
            _ => None,
        };
        if let Some(n) = whole {
            let src = &s[at[i]..at[i] + n];
            flush(&mut buf, &mut out, bold, italic);
            out.push(marked(Inline::AsWritten(src.to_string()), bold, italic));
            i += src.chars().count();
            continue;
        }
        match ch {
            '\\' if i + 1 < c.len() && c[i + 1].is_ascii_punctuation() => {
                buf.push(c[i + 1]);
                i += 2;
                continue;
            }
            '\\' if c.get(i + 1) == Some(&'\n') => {
                flush(&mut buf, &mut out, bold, italic);
                out.push(Inline::Break);
                i += 2;
                continue;
            }
            '\\' => return None,
            '`' => {
                let n = c[i..].iter().take_while(|&&x| x == '`').count();
                let mut j = i + n;
                let end = loop {
                    if j >= c.len() {
                        return None;
                    }
                    let m = c[j..].iter().take_while(|&&x| x == '`').count();
                    if m == n {
                        break j;
                    }
                    j += m.max(1);
                };
                let mut code: String = c[i + n..end].iter().collect();
                if code.len() >= 2
                    && code.starts_with(' ')
                    && code.ends_with(' ')
                    && !code.trim().is_empty()
                {
                    code = code[1..code.len() - 1].to_string();
                }
                flush(&mut buf, &mut out, bold, italic);
                out.push(marked(Inline::Code(code), bold, italic));
                i = end + n;
                continue;
            }
            '*' => {
                let n = c[i..].iter().take_while(|&&x| x == '*').count();
                if n > 3 {
                    return None;
                }
                let before = i.checked_sub(1).map(|k| c[k]);
                let after = c.get(i + n).copied();
                let opens = after.is_some_and(|a| !a.is_whitespace());
                let closes = before.is_some_and(|b| !b.is_whitespace());
                flush(&mut buf, &mut out, bold, italic);
                match n {
                    3 if bold == italic && (if bold { closes } else { opens }) => {
                        (bold, italic) = (!bold, !italic);
                    }
                    // One ends where the other starts.
                    3 if bold != italic && opens && closes => (bold, italic) = (italic, bold),
                    2 if bold && closes => bold = false,
                    2 if !bold && opens => bold = true,
                    1 if italic && closes => italic = false,
                    1 if !italic && opens => italic = true,
                    _ => return None,
                }
                i += n;
                continue;
            }
            '_' => {
                // Inside a word it is a letter; elsewhere it would be emphasis.
                if alnum(i.checked_sub(1).map(|k| &c[k])) && alnum(c.get(i + 1)) {
                    buf.push('_');
                    i += 1;
                    continue;
                }
                return None;
            }
            '~' if c.get(i + 1) == Some(&'~') => return None,
            '!' if c.get(i + 1) == Some(&'[') => return None,
            // As [`escape_text`] writes it.
            '&' if tag_at(&c, i + 4) && c[i..i + 4] == ['&', 'l', 't', ';'] => {
                buf.push('<');
                i += 4;
                continue;
            }
            '&' => {
                let rest: String = c[i + 1..].iter().take(32).collect();
                let name: String = rest
                    .chars()
                    .take_while(|x| x.is_ascii_alphanumeric() || *x == '#')
                    .collect();
                if !name.is_empty() && rest[name.len()..].starts_with(';') {
                    return None;
                }
                buf.push('&');
            }
            '<' => {
                let rest: String = c[i..].iter().collect();
                if !rest.starts_with("<tyr-ref") {
                    if c.get(i + 1)
                        .is_some_and(|x| x.is_ascii_alphabetic() || "/!?".contains(*x))
                    {
                        return None;
                    }
                    buf.push('<');
                    i += 1;
                    continue;
                }
                let gt = rest.find('>')?;
                let end = if rest[..gt].ends_with('/') {
                    gt + 1
                } else {
                    rest[gt..].find("</tyr-ref>")? + gt + "</tyr-ref>".len()
                };
                flush(&mut buf, &mut out, bold, italic);
                out.push(marked(Inline::Ref(rest[..end].to_string()), bold, italic));
                i += rest[..end].chars().count();
                continue;
            }
            '[' => {
                if c.get(i + 1) == Some(&'^') {
                    return None;
                }
                let rest: String = c[i + 1..].iter().collect();
                // `\[` and `\]` are text of the label.
                let mut escaped = false;
                let close = rest.find(|ch| {
                    let was = std::mem::take(&mut escaped);
                    escaped = ch == '\\' && !was;
                    !was && (ch == ']' || ch == '[')
                })?;
                let label = &rest[..close];
                if rest[close..].starts_with('[') || label.is_empty() {
                    return None;
                }
                let after = rest[close + 1..].strip_prefix('(')?;
                let href_end = after.find(')')?;
                let href = &after[..href_end];
                if href.is_empty() || href.contains(char::is_whitespace) || href.contains('(') {
                    return None;
                }
                // The label holds plain text only.
                let label_runs = inline(label)?;
                let label_text = match label_runs.as_slice() {
                    [
                        Inline::Text {
                            text,
                            bold: false,
                            italic: false,
                        },
                    ] => text.clone(),
                    _ => return None,
                };
                if escape_text(&label_text) != label {
                    return None;
                }
                flush(&mut buf, &mut out, bold, italic);
                let link = Inline::Link {
                    text: label_text,
                    href: href.to_string(),
                };
                out.push(marked(link, bold, italic));
                // `rest` counts bytes, `i` characters.
                i += 1 + rest[..close + 2 + href_end + 1].chars().count();
                continue;
            }
            ']' => return None,
            _ => buf.push(ch),
        }
        i += 1;
    }
    if bold || italic {
        return None;
    }
    flush(&mut buf, &mut out, bold, italic);
    Some(merge(out))
}

/// Adjacent text runs with the same marks as one.
pub fn merge(runs: Vec<Inline>) -> Vec<Inline> {
    let mut out: Vec<Inline> = Vec::new();
    for r in runs {
        if let (
            Some(Inline::Text {
                text: a,
                bold: b1,
                italic: i1,
            }),
            Inline::Text {
                text: t,
                bold: b2,
                italic: i2,
            },
        ) = (out.last_mut(), &r)
            && *b1 == *b2
            && *i1 == *i2
        {
            a.push_str(t);
            continue;
        }
        // Two codes with nothing between are one: their backticks would run together.
        if let (Inline::Code(more), b, i) = r.parts()
            && let Some((Inline::Code(code), b2, i2)) = out.last().map(Inline::parts)
            && (b, i) == (b2, i2)
        {
            let both = marked(Inline::Code(format!("{code}{more}")), b, i);
            out.pop();
            out.push(both);
            continue;
        }
        if matches!(&r, Inline::Text { text, .. } if text.is_empty()) {
            continue;
        }
        out.push(r);
    }
    out
}

/// Runs as they read: runs of whitespace as one space, spaces at a mark's edge moved
/// outside it and dropped beside a line break, adjacent runs with the same marks merged,
/// line breaks at either end left out (a browser's filler). Two texts that read the same
/// compare equal.
pub fn norm(runs: &[Inline]) -> Vec<Inline> {
    let mut out = Vec::new();
    for r in runs {
        match r {
            Inline::Text { text, bold, italic } => {
                let mut t = String::new();
                let mut space = false;
                for ch in text.chars() {
                    // Zero-width spaces hold the caret in an empty block: not text.
                    if ch == '\u{200b}' || ch == '\u{feff}' {
                        continue;
                    }
                    if ch.is_whitespace() {
                        space = true;
                    } else {
                        if space {
                            t.push(' ');
                        }
                        space = false;
                        t.push(ch);
                    }
                }
                if space {
                    t.push(' ');
                }
                let lead = t.len() - t.trim_start().len();
                let trail = t.len() - t.trim_end().len();
                let body = t.trim().to_string();
                if lead > 0 {
                    out.push(text_run(" "));
                }
                out.push(Inline::Text {
                    text: body,
                    bold: *bold,
                    italic: *italic,
                });
                if trail > 0 && !t.trim().is_empty() {
                    out.push(text_run(" "));
                }
            }
            other => out.push(other.clone()),
        }
    }
    // Merged, then spaces between runs collapsed again.
    let mut merged = merge(out);
    for k in 1..merged.len() {
        let ends_space = matches!(&merged[k - 1], Inline::Text { text, .. } if text.ends_with(' '));
        if ends_space && let Inline::Text { text, .. } = &mut merged[k] {
            while text.starts_with(' ') {
                text.remove(0);
            }
        }
    }
    let blank = |r: &Inline| matches!(r, Inline::Text { text, .. } if text.trim().is_empty());
    let mut out: Vec<Inline> = Vec::new();
    for mut r in merge(merged) {
        if matches!(out.last(), None | Some(Inline::Break)) {
            if r == Inline::Break && out.is_empty() {
                continue;
            }
            if out.last().is_some()
                && let Inline::Text { text, .. } = &mut r
            {
                *text = text.trim_start().to_string();
            }
        }
        if r == Inline::Break {
            if out.last().is_some_and(blank) {
                out.pop();
                if out.is_empty() {
                    continue;
                }
            }
            if let Some(Inline::Text { text, .. }) = out.last_mut() {
                *text = text.trim_end().to_string();
            }
        }
        out.push(r);
    }
    while let Some(k) = out.iter().rposition(|r| !blank(r))
        && out[k] == Inline::Break
    {
        out.truncate(k);
    }
    // A space between two runs of the same marks has them too: one bold text, not two.
    for k in 1..out.len().saturating_sub(1) {
        let ((_, b, i), (_, b2, i2)) = (out[k - 1].parts(), out[k + 1].parts());
        if blank(&out[k])
            && (b, i) == (b2, i2)
            && let Inline::Text { bold, italic, .. } = &mut out[k]
        {
            (*bold, *italic) = (b, i);
        }
    }
    merge(out)
}

fn text_run(t: &str) -> Inline {
    text(t)
}

/// Whether what follows a `<` at `k` makes it a tyr tag: tyr finds one whatever is before it.
fn tag_at(c: &[char], k: usize) -> bool {
    let c = c.get(k..).unwrap_or_default();
    c.strip_prefix(&['/'])
        .unwrap_or(c)
        .starts_with(&['t', 'y', 'r', '-'])
}

/// Text written so that it reads back as the same text: Markdown's characters escaped,
/// `_` only where it would start or end emphasis, and the `<` of a tyr tag, which is a tag
/// after a backslash too, as `&lt;`. A formula typed as text is written as typed.
fn escape_text(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    let marks = Marks::of(t);
    let mut out = String::new();
    let mut formula = 0;
    for (k, (at, ch)) in t.char_indices().enumerate() {
        if ch == '$'
            && at >= formula
            && let Some(m) = marks.math_at(at)
        {
            formula = at + m.len;
        }
        if at < formula {
            out.push(ch);
            continue;
        }
        let alnum = |x: Option<&char>| x.is_some_and(|c| c.is_alphanumeric());
        match ch {
            '<' if tag_at(&c, k + 1) => out.push_str("&lt;"),
            // Before anything else it is no tag, nor ends one.
            '<' if !(c.get(k + 1))
                .is_some_and(|c| c.is_ascii_alphabetic() || "/!?".contains(*c)) =>
            {
                out.push(ch);
            }
            '\\' | '*' | '`' | '[' | ']' | '<' => {
                out.push('\\');
                out.push(ch);
            }
            '_' if !(alnum(k.checked_sub(1).map(|j| &c[j])) && alnum(c.get(k + 1))) => {
                out.push_str("\\_");
            }
            '~' if c.get(k + 1) == Some(&'~') => out.push_str("\\~"),
            '&' if {
                let name: String = c[k + 1..]
                    .iter()
                    .take_while(|x| x.is_ascii_alphanumeric() || **x == '#')
                    .collect();
                !name.is_empty() && c.get(k + 1 + name.chars().count()) == Some(&';')
            } =>
            {
                out.push_str("\\&");
            }
            _ => out.push(ch),
        }
    }
    out
}

/// Whether text at the start of a line would start a heading, a list, a quote, a table
/// or a rule.
fn starts_block(t: &str) -> bool {
    heading_level(t).is_some()
        || t.starts_with('>')
        || t.starts_with("+ ")
        || t == "+"
        || t.starts_with("- ")
        || t == "-"
        || list_marker(t).is_some_and(|(m, _)| m.ordered())
        || (t.chars().take_while(char::is_ascii_digit).count() > 0
            && (t.trim_start_matches(|c: char| c.is_ascii_digit()) == "."
                || t.trim_start_matches(|c: char| c.is_ascii_digit()) == ")"))
        || t.starts_with('|')
        || is_rule(t)
        // Alone on a line, it would underline the line above as a heading.
        || !t.is_empty() && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-'))
}

/// Code, a link or a reference with the marks of the text it stands in.
pub fn marked(of: Inline, bold: bool, italic: bool) -> Inline {
    match bold || italic {
        true => Inline::Marked {
            bold,
            italic,
            of: Box::new(of),
        },
        false => of,
    }
}

impl Inline {
    /// The run and its marks: bold, italic.
    pub fn parts(&self) -> (&Inline, bool, bool) {
        match self {
            Inline::Marked { bold, italic, of } => (of, *bold, *italic),
            Inline::Text { bold, italic, .. } => (self, *bold, *italic),
            _ => (self, false, false),
        }
    }
}

/// Runs written as Markdown, one line, or one more after each line break.
pub fn write_inline(runs: &[Inline]) -> String {
    written(runs, true)
}

/// [`write_inline`]; not `alone`: after a heading's `#`s, where no text starts a block.
fn written(runs: &[Inline], alone: bool) -> String {
    let runs = merge(runs.to_vec());
    let mut out = String::new();
    // The open marks, bold or not (italic), the innermost last.
    let mut open: Vec<bool> = Vec::new();
    let mark = |bold: bool| if bold { "**" } else { "*" };
    for (k, r) in runs.iter().enumerate() {
        let (r, b, i) = r.parts();
        let wanted = |bold: bool| if bold { b } else { i };
        // Markers never touch a space on their inner side.
        if open.iter().any(|m| !wanted(*m)) {
            let trimmed = out.trim_end_matches(' ').len();
            let spaces = out.split_off(trimmed);
            while open.iter().any(|m| !wanted(*m))
                && let Some(m) = open.pop()
            {
                out.push_str(mark(m));
            }
            out.push_str(&spaces);
        }
        let mut start = |out: &mut String| {
            // The one that ends first inside the other.
            let lasts = |bold: bool| {
                let on = |r: &&Inline| if bold { r.parts().1 } else { r.parts().2 };
                runs[k..].iter().take_while(on).count()
            };
            let order = if lasts(false) > lasts(true) {
                [false, true]
            } else {
                [true, false]
            };
            for m in order {
                if wanted(m) && !open.contains(&m) {
                    out.push_str(mark(m));
                    open.push(m);
                }
            }
        };
        if matches!(
            r,
            Inline::Code(_)
                | Inline::Link { .. }
                | Inline::Ref(_)
                | Inline::NewRef(_)
                | Inline::AsWritten(_)
        ) {
            start(&mut out);
        }
        match r {
            Inline::Break => {
                out.truncate(out.trim_end_matches(' ').len());
                out.push_str("\\\n");
            }
            Inline::Text { text, .. } => {
                let lead = text.len() - text.trim_start().len();
                let body = text.trim_start();
                if !out.ends_with('\n') {
                    out.push_str(&text[..lead]);
                }
                if body.is_empty() {
                    continue;
                }
                start(&mut out);
                let mut t = escape_text(body);
                if matches!(
                    runs.get(k + 1).map(|r| r.parts().0),
                    Some(Inline::Link { .. })
                ) && t.ends_with('!')
                {
                    t.insert(t.len() - 1, '\\');
                }
                out.push_str(&t);
            }
            Inline::Code(code) => {
                let longest = code.split(|c| c != '`').map(str::len).max().unwrap_or(0);
                let fence = "`".repeat(longest + 1);
                let pad = if code.starts_with('`')
                    || code.ends_with('`')
                    || (code.starts_with(' ') && code.ends_with(' ') && !code.trim().is_empty())
                {
                    " "
                } else {
                    ""
                };
                out.push_str(&format!("{fence}{pad}{code}{pad}{fence}"));
            }
            Inline::Link { text, href } => {
                out.push_str(&format!("[{}]({href})", escape_text(text)));
            }
            Inline::Ref(src) | Inline::AsWritten(src) => out.push_str(src),
            Inline::NewRef(to) => out.push_str(&match to.rsplit_once(':') {
                Some((p, id)) => format!("<tyr-ref target=\"{id}\" project=\"{p}\"/>"),
                None => format!("<tyr-ref target=\"{to}\"/>"),
            }),
            // Its parts are looked at: none holds another.
            Inline::Marked { .. } => {}
        }
    }
    let trimmed = out.trim_end_matches(' ').len();
    let spaces = out.split_off(trimmed);
    while let Some(m) = open.pop() {
        out.push_str(mark(m));
    }
    out.push_str(&spaces);
    // Its first line; the others are seen to where they are laid out.
    let line = out.split('\n').next().unwrap_or("");
    let lead = line.len() - line.trim_start().len();
    if alone && lines::opens_block(&line[lead..], " ") {
        let digits = line[lead..].bytes().take_while(u8::is_ascii_digit).count();
        out.insert(lead + digits, '\\');
    }
    // At the end it breaks nothing: there it would be a backslash.
    while let Some(t) = out.strip_suffix("\\\n") {
        out.truncate(t.len());
    }
    out
}

/// What the editor read back from a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edited {
    Paragraph(Vec<Inline>),
    Heading(u8, Vec<Inline>),
    List {
        ordered: bool,
        items: Vec<Item>,
    },
    /// Its blocks, each behind `> `.
    Quote(Vec<Edited>),
    /// A source block (an atom, or code the editor made), as written.
    Source(String),
}

/// A block as Markdown, following `like` (the block it came from, if any): its list
/// marker and the width its lines were wrapped at.
pub fn write_block(e: &Edited, like: Option<&str>) -> String {
    let width = like.and_then(wrap_width);
    // In its place, no list's marker before it.
    fn as_was(like: Option<&str>, width: Option<usize>) -> Like<'_> {
        Like {
            texts: like.into_iter().collect(),
            width,
            first: "",
            rest: "",
            in_place: true,
        }
    }
    match e {
        Edited::Paragraph(r) => {
            let (whole, r) = Whole::of(r);
            laid_as(&write_inline(&r), &as_was(like, width), &whole)
        }
        Edited::Heading(n, r) => {
            let (whole, r) = Whole::of(r);
            let t = written(&r, false).replace("\\\n", " ").replace('\n', " ");
            let own = like.map(|l| l.trim_start().trim_start_matches('#'));
            let mut t = laid_as(&t, &as_was(own, None), &whole.on_one_line());
            // `#`s at its end, after a space, would close it.
            let open = t.trim_end_matches('#').len();
            if open < t.len() && (open == 0 || t[..open].ends_with(' ')) {
                t.insert(open, '\\');
            }
            format!("{} {t}", "#".repeat(*n as usize))
        }
        Edited::Quote(parts) => {
            // Each part follows the one it was: in its place, or the one it still reads as.
            let was = like.and_then(quoted).map_or(Vec::new(), |t| blocks(&t).0);
            let own = |k: usize, e: &Edited| match was.len() == parts.len() {
                true => was.get(k),
                false => was.iter().find(|b| same_as(&b.src, e)),
            };
            let out: Vec<String> = (parts.iter().enumerate())
                .map(|(k, e)| match own(k, e).map(|b| b.src.as_str()) {
                    Some(src) if same_as(src, e) => src.to_string(),
                    l => write_block(e, l.or(was.first().map(|b| b.src.as_str()))),
                })
                .collect();
            // `>x`, where its first line is so written.
            let close = (like.and_then(|l| l.trim_start().strip_prefix('>')))
                .is_some_and(|l| !l.starts_with([' ', '\n']));
            let mark = |l: &str| match l {
                "" => ">".to_string(),
                l if close && !l.starts_with(' ') => format!(">{l}"),
                l => format!("> {l}"),
            };
            let out: Vec<String> = out.join("\n\n").split('\n').map(mark).collect();
            out.join("\n")
        }
        Edited::List { ordered, items } => {
            // The marker of the list it came from: its bullet, delimiter and first number,
            // so that it stays apart from a list of another kind beside it.
            let head = like
                .and_then(|l| list_marker(l.lines().next()?))
                .map(|(m, _)| m);
            let (bullet, delim) = match head.map(|m| m.kind) {
                Some(MarkerKind::Bullet(c)) => (c, '.'),
                Some(MarkerKind::Ordered(c)) => ('-', c),
                None => ('-', '.'),
            };
            let start = head.filter(Marker::ordered).map_or(1, |m| m.start as usize);
            // Each item under the content of the one it is nested in, numbered within its
            // own list; a depth past the one above is taken as one deeper. A nested list
            // takes the top list's bullet or delimiter (its nesting is what is kept).
            let mut cols: Vec<usize> = Vec::new();
            let mut num: Vec<usize> = Vec::new();
            let mut out = String::new();
            let apart = apart(like, items.len());
            let shape = like.and_then(list_shape).unwrap_or_default();
            let depths = shape.iter().map(|i| i.0).eq(items.iter().map(|i| i.depth));
            let was: Vec<String> = shape.iter().map(|(.., l)| l.join("\n")).collect();
            let own = own_texts(&was, items);
            for (k, it) in items.iter().enumerate() {
                let d = it.depth.min(cols.len());
                cols.truncate(d);
                num.truncate(d + 1);
                if num.len() <= d {
                    num.push(if d == 0 { start } else { 1 });
                } else {
                    num[d] += 1;
                }
                let indent = if d == 0 { 0 } else { cols[d - 1] };
                let numbered = if d == 0 { *ordered } else { it.ordered };
                let m = if numbered {
                    format!("{}{delim} ", num[d])
                } else {
                    format!("{bullet} ")
                };
                cols.push(indent + m.len());
                let first = format!("{}{m}", " ".repeat(indent));
                let rest = " ".repeat(indent + m.len());
                if k > 0 {
                    out.push_str(if apart[k] { "\n\n" } else { "\n" });
                }
                let as_was = Like {
                    texts: own[k].clone(),
                    width,
                    first: &first,
                    rest: &rest,
                    in_place: depths,
                };
                let (whole, runs) = Whole::of(&it.runs);
                out.push_str(&laid_as(&write_inline(&runs), &as_was, &whole));
            }
            out
        }
        Edited::Source(s) => s.clone(),
    }
}

/// For each of a list's items the texts of the items `was` that it came from: the one in its
/// place, counted from the list's start, or from its end, while they read the same; between
/// these, one that reads the same, else all of them, of many the ones around its place.
fn own_texts<'a>(was: &'a [String], items: &[Item]) -> Vec<Vec<&'a str>> {
    let read: Vec<Option<Vec<Inline>>> = was
        .iter()
        .map(|t| inline(&joined(&t.split('\n').collect::<Vec<_>>())?).map(|r| norm(&r)))
        .collect();
    let now: Vec<Option<Vec<Inline>>> = items.iter().map(|i| Some(norm(&i.runs))).collect();
    let (n, m) = (was.len(), items.len());
    let lead = read.iter().zip(&now).take_while(|(a, b)| a == b).count();
    let tail = (read[lead..].iter().rev())
        .zip(now[lead..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let between = lead..n - tail;
    (0..m)
        .map(|k| match k {
            k if n == m || k < lead => vec![was[k].as_str()],
            k if k >= m - tail => vec![was[k + n - m].as_str()],
            k => match between.clone().find(|j| read[*j] == now[k]) {
                Some(j) => vec![was[j].as_str()],
                None => {
                    let far = 50 + n.abs_diff(m);
                    let from = between.start.max(k.saturating_sub(far)).min(between.end);
                    let to = between.end.min(k + far).max(from);
                    was[from..to].iter().map(String::as_str).collect()
                }
            },
        })
        .collect()
}

/// Which of `n` items of a list has a blank line before it, as in `like`, the list it came
/// from: item by item while there are as many, else all or none.
fn apart(like: Option<&str>, n: usize) -> Vec<bool> {
    let mut was: Vec<bool> = Vec::new();
    let mut blank = false;
    for l in like.unwrap_or("").lines() {
        if l.trim().is_empty() {
            blank = true;
        } else if list_marker(l.trim_start()).is_some() {
            was.push(std::mem::take(&mut blank));
        }
    }
    if was.len() == n {
        return was;
    }
    vec![was.len() > 1 && was[1..].iter().all(|b| *b); n]
}

/// The width a block's lines were wrapped at: its longest line, when it has several
/// lines and they are long.
fn wrap_width(src: &str) -> Option<usize> {
    let lines: Vec<&str> = src.lines().collect();
    let w = lines.iter().map(|l| l.chars().count()).max()?;
    (lines.len() > 1 && w >= 60).then_some(w)
}

/// The blocks read back from the editor, with the gap each was read with (`None` for a
/// block the editor made), its place among the text's blocks (`at`) and its source when
/// it had one, written as the text: a block that reads as its source did is written as
/// its source.
pub struct ReadBack {
    pub gap: Option<String>,
    pub at: Option<usize>,
    pub src: Option<String>,
    pub edited: Edited,
}

/// The text: `lead` (what preceded the text's first block) before the block written
/// first, whichever it is, and `tail` after the last.
pub fn assemble(read: &[ReadBack], lead: &str, tail: &str) -> String {
    let mut out = String::new();
    let mut before: Option<usize> = None;
    for (k, r) in read.iter().enumerate() {
        // A block's gap holds when the block before it is still the one it followed in
        // the text. After another (a block typed above it, one between taken out), a gap
        // without a blank line would join the two: a heading typed above the first
        // paragraph would take the paragraph into its line.
        let follows = matches!((before, r.at), (Some(b), Some(a)) if b + 1 == a);
        let gap = match &r.gap {
            _ if k == 0 => lead.to_string(),
            Some(g) if follows || g.matches('\n').count() >= 2 => g.clone(),
            _ => "\n\n".to_string(),
        };
        before = r.at;
        out.push_str(&gap);
        let same = r.src.as_deref().is_some_and(|src| same_as(src, &r.edited));
        match (&r.src, same) {
            (Some(src), true) => out.push_str(src),
            (like, _) => out.push_str(&write_block(&r.edited, like.as_deref())),
        }
    }
    if !read.is_empty() || !tail.trim().is_empty() {
        out.push_str(tail);
    }
    out
}

/// Whether a block read back says what its source says.
fn same_as(src: &str, e: &Edited) -> bool {
    if let Edited::Source(s) = e {
        return s == src;
    }
    let (bs, _) = blocks(src);
    let [b] = bs.as_slice() else {
        return false;
    };
    // A quote holds any blocks here, though only one of paragraphs is edited as shown.
    if let (Kind::Quote, Edited::Quote(parts)) = (b.kind, e) {
        let inner = quoted(src).map_or(Vec::new(), |t| blocks(&t).0);
        return inner.len() == parts.len()
            && inner.iter().zip(parts).all(|(b, e)| same_as(&b.src, e));
    }
    let Some(content) = content(b) else {
        return false;
    };
    match (b.kind, e) {
        (Kind::Paragraph, Edited::Paragraph(r)) => norm(&content[0]) == norm(r),
        (Kind::Heading(n), Edited::Heading(m, r)) => n == *m && norm(&content[0]) == norm(r),
        (Kind::List { ordered }, Edited::List { ordered: o, items }) => {
            ordered == *o && list_items(src).is_some_and(|read| same_items(&read, items))
        }
        _ => false,
    }
}

/// Whether a block is edited as rich text: the editor understands all of it, and what it
/// writes reads back the same.
pub fn editable(b: &Block) -> bool {
    let Some(c) = content(b) else {
        return false;
    };
    let runs_kept = c
        .iter()
        .all(|runs| inline(&write_inline(runs)).is_some_and(|back| norm(&back) == norm(runs)));
    // A list: written again, it reads as the same items at the same depths.
    let list_kept = match b.kind {
        Kind::List { ordered } => list_items(&b.src).is_some_and(|items| {
            let w = write_block(
                &Edited::List {
                    ordered,
                    items: items.clone(),
                },
                Some(&b.src),
            );
            list_items(&w).is_some_and(|back| same_items(&back, &items))
        }),
        _ => true,
    };
    runs_kept && list_kept
}

/// The target, the project and the words shown of a `<tyr-ref>` as written.
pub fn ref_parts(src: &str) -> (&str, Option<&str>, &str) {
    let (head, rest) = src.split_once('>').unwrap_or((src, ""));
    let attr = |name: &str| head.split_once(name)?.1.split('"').next();
    let text = rest.split("</tyr-ref").next().unwrap_or("").trim();
    // `tyr check --fix` writes a link to the item: its words.
    let text = (text.strip_prefix('['))
        .and_then(|t| t.rsplit_once("]("))
        .map_or(text, |(words, _)| words);
    (attr(" target=\"").unwrap_or(""), attr(" project=\""), text)
}

/// Whether `to` names an item as a new reference does: its id, `PROJECT:ID` in another
/// project. Nothing else on a page (pasted, say) is written into a tag.
pub fn is_ref_target(to: &str) -> bool {
    let (project, id) = match to.rsplit_once(':') {
        Some((p, id)) => (Some(p), id),
        None => (None, to),
    };
    let word = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | '/');
    !id.is_empty()
        && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        && project.is_none_or(|p| !p.is_empty() && p.chars().all(word))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn t(s: &str) -> Inline {
        text(s)
    }

    fn b(s: &str) -> Inline {
        Inline::Text {
            text: s.into(),
            bold: true,
            italic: false,
        }
    }

    fn item(depth: usize, ordered: bool, s: &str) -> Item {
        Item {
            depth,
            ordered,
            runs: vec![t(s)],
        }
    }

    fn i(s: &str) -> Inline {
        Inline::Text {
            text: s.into(),
            bold: false,
            italic: true,
        }
    }

    /// <tyr-item id="a06f4647-e212-4c14-b659-49e703285bd2" type="unittest">
    /// The rich editor's text: blocks give the text back byte for byte; inline Markdown
    /// reads as runs and is written back the same; what it cannot keep (HTML, footnotes,
    /// `_emphasis_`, hard breaks, lists of mixed kinds, alerts, code, tables, tyr blocks) is an
    /// atom; a changed block follows its list marker and wrap width; an unchanged one
    /// keeps its bytes.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rich_text_keeps_what_it_does_not_change() {
        let doc = concat!(
            "# Title\n\nSome *em* and **strong** text,\nwrapped `code` and a [link](a.md).\n\n\n",
            "- one\n- two\n\n> quote\n\n> [!NOTE]\n> alert\n\n```c\nx;\n\n```\n",
            "| a |\n| - |\n\n<tyr-list>\n\n- x\n\n</tyr-list>\n\n",
            "See <tyr-ref target=\"8b8e724f\">[SW-1](a.md)</tyr-ref>.\n\n[^n]: note\n",
        );
        let (bs, tail) = blocks(doc);
        let back: String = bs
            .iter()
            .map(|b| format!("{}{}", b.gap, b.src))
            .collect::<String>()
            + &tail;
        assert_eq!(back, doc);
        let kinds: Vec<Kind> = bs.iter().map(|b| b.kind).collect();
        assert_eq!(
            kinds,
            [
                Kind::Heading(1),
                Kind::Paragraph,
                Kind::List { ordered: false },
                Kind::Quote,
                Kind::Atom,
                Kind::Atom,
                Kind::Atom,
                Kind::Atom,
                Kind::Paragraph,
                Kind::Atom
            ]
        );
        assert!(bs.iter().filter(|b| b.kind != Kind::Atom).all(editable));
        // Text after a link whose label is not ASCII is kept.
        assert_eq!(
            inline("Se [bröms](a.md).").unwrap(),
            vec![
                t("Se "),
                Inline::Link {
                    text: "bröms".into(),
                    href: "a.md".into()
                },
                t(".")
            ]
        );
        // A quote holding blocks of its own is not offered as rich text.
        for q in [
            "> - a\n> - b\n",
            "> # Note\n> text\n",
            "> ```\n> x\n> ```\n",
            "> > a\n",
        ] {
            let (qb, _) = blocks(q);
            assert!(!editable(&qb[0]), "{q}");
        }
        // The zero-width space holding the caret in an empty block is not text.
        assert_eq!(norm(&[t("\u{200b}foo")]), vec![t("foo")]);
        assert_eq!(
            content(&bs[1]).unwrap()[0],
            vec![
                t("Some "),
                i("em"),
                t(" and "),
                b("strong"),
                t(" text, wrapped "),
                Inline::Code("code".into()),
                t(" and a "),
                Inline::Link {
                    text: "link".into(),
                    href: "a.md".into()
                },
                t("."),
            ]
        );
        // What the editor cannot keep is not offered as rich text.
        for s in [
            "a <b>x</b>",
            "a ![i](x.png)",
            "a[^1]",
            "_em_",
            "__b__",
            "a &copy; b",
            "~~s~~",
            "a [x][y]",
            "*open",
            "****four****",
        ] {
            assert_eq!(inline(s), None, "{s}");
        }
        let (bs, _) = blocks("line with a hard break  \nnext\n\n- a\n1. other kind\n");
        assert!(!bs.iter().any(editable), "{bs:?}");
        // Unchanged blocks keep their bytes; a changed list keeps its marker, and a changed
        // paragraph its wrap width.
        let (bs, tail) = blocks("* one\n* two\n\nkept  as   written\n");
        let read = |e: Edited, k: usize| ReadBack {
            gap: Some(bs[k].gap.clone()),
            at: Some(k),
            src: Some(bs[k].src.clone()),
            edited: e,
        };
        let out = assemble(
            &[
                read(
                    Edited::List {
                        ordered: false,
                        items: vec![item(0, false, "one"), item(0, false, "2")],
                    },
                    0,
                ),
                read(Edited::Paragraph(vec![t("kept as written")]), 1),
                ReadBack {
                    gap: None,
                    at: None,
                    src: None,
                    edited: Edited::Heading(2, vec![t("New")]),
                },
            ],
            "",
            &tail,
        );
        assert_eq!(out, "* one\n* 2\n\nkept  as   written\n\n## New\n");
        let long = "word ".repeat(30);
        let src = format!("{}\n{}", long[..70].trim(), long[..20].trim());
        let w = write_block(
            &Edited::Paragraph(vec![t(long.trim()), Inline::Code("a b".into())]),
            Some(&src),
        );
        assert!(w.lines().all(|l| l.chars().count() <= 70), "{w}");
        assert!(w.ends_with("`a b`"), "{w}");
        // Wrapping never escapes a reference, and escapes what would start a block.
        let r = Inline::Ref("<tyr-ref target=\"x\">[A](a.md)</tyr-ref>".into());
        let w = write_block(
            &Edited::Paragraph(vec![t(&"a ".repeat(34)), r, t(" b - c 1. d")]),
            Some(&src),
        );
        assert!(
            w.contains("\n<tyr-ref target=\"x\">[A](a.md)</tyr-ref> b"),
            "{w}"
        );
        let narrow = write_block(
            &Edited::Paragraph(vec![t("aaaa - 1. # x")]),
            Some(&"a\n".repeat(2).replace('a', &"w".repeat(60))),
        );
        assert!(
            !narrow.contains("\n-") && !narrow.contains("\n1.") && !narrow.contains("\n#"),
            "{narrow}"
        );
    }

    /// <tyr-item id="a9c8a01c-e025-4360-8b5e-a010b2fc1eab" type="unittest">
    /// Nested lists are rich text: an item under the content of the one above is nested,
    /// of its own kind, and a list written again puts each item under its parent's
    /// content (two columns under `- `, three under `1. `), numbered within its own list;
    /// items of two kinds side by side stay source.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nested_lists_are_kept() {
        let src = "- a\n  - b\n    1. c\n       more\n    2. d\n- e";
        let (bs, _) = blocks(src);
        assert_eq!(bs.len(), 1);
        assert_eq!(bs[0].kind, Kind::List { ordered: false });
        assert!(editable(&bs[0]));
        let items = list_items(src).unwrap();
        let shape: Vec<(usize, bool)> = items.iter().map(|i| (i.depth, i.ordered)).collect();
        assert_eq!(
            shape,
            [(0, false), (1, false), (2, true), (2, true), (0, false)]
        );
        assert_eq!(items[2].runs, vec![t("c more")]);
        let edited = Edited::List {
            ordered: false,
            items: items.clone(),
        };
        assert_eq!(write_block(&edited, Some(src)), src);
        // Indented and outdented in the editor: under a numbered item, three columns.
        let e = Edited::List {
            ordered: true,
            items: vec![
                item(0, true, "one"),
                item(1, false, "sub"),
                item(3, true, "too deep: one level down"),
                item(0, true, "two"),
            ],
        };
        assert_eq!(
            write_block(&e, None),
            "1. one\n   - sub\n     1. too deep: one level down\n2. two"
        );
        // Kinds side by side, a tab, or a marker too far in: source.
        for s in ["- a\n1. b", "- a\n\t- b", "- a\n        - b", "1. a\n  - b"] {
            let (bs, _) = blocks(s);
            assert!(bs.iter().all(|b| !editable(b)), "{s}");
        }
    }

    /// <tyr-item id="bc0a5b79-3f33-4b88-a728-e506a90c7b1b" type="unittest">
    /// An edited paragraph or quote keeps the line breaks of its text where the words
    /// around them stayed: a sentence a line stays so, and only a line grown past the
    /// width the text was wrapped at is wrapped, the lines after it as they were.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn edits_keep_line_breaks() {
        let src = "One sentence here.\nAnother one there.\nA third.";
        let e = Edited::Paragraph(vec![t("One sentence here. Another two there. A third.")]);
        assert_eq!(
            write_block(&e, Some(src)),
            "One sentence here.\nAnother two there.\nA third."
        );
        let q = Edited::Quote(vec![Edited::Paragraph(vec![t(
            "Quoted text, line one. And line two.",
        )])]);
        assert_eq!(
            write_block(&q, Some("> Quoted text,\n> line two.")),
            "> Quoted text,\n> line one. And line two."
        );
        let long = format!(
            "{}\n{}\nlast line",
            "w ".repeat(35).trim(),
            "x ".repeat(35).trim()
        );
        let grown = format!(
            "{} {} last line",
            "w ".repeat(35).trim(),
            "x ".repeat(45).trim()
        );
        let out = write_block(&Edited::Paragraph(vec![t(&grown)]), Some(&long));
        let lines: Vec<&str> = out.lines().collect();
        assert_eq!(lines[0], "w ".repeat(35).trim());
        assert!(lines.iter().all(|l| l.chars().count() <= 69), "{out}");
        assert_eq!(*lines.last().unwrap(), "last line", "{out}");
        assert_eq!(lines.len(), 4, "{out}");
    }

    /// <tyr-item id="24cdf4dd-7533-44a4-8896-b9fa61adc41b" type="unittest">
    /// Runs the editor reads back are written as Markdown that reads as the same runs:
    /// markers stay off spaces, characters that would be Markdown are escaped (a `#` or
    /// `-` that would start a block, `_` only at a word's edge), code spans get enough
    /// backticks, and a reference added in the editor is written for `check --fix`.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn written_inline_reads_back() {
        let cases: Vec<Vec<Inline>> = vec![
            vec![t("a "), b("bold "), t("b")],
            vec![b("x "), i("y"), b(" z")],
            vec![t("# not a heading")],
            vec![t(
                "- not a list, 1. nor *this* [x] <b> snake_case _x_ a\\b ~~s~~ &amp;",
            )],
            vec![t("1. no")],
            vec![
                Inline::Code("a ` b".into()),
                t(" and "),
                Inline::Code("`x`".into()),
            ],
            vec![
                t("wow!"),
                Inline::Link {
                    text: "l".into(),
                    href: "u".into(),
                },
            ],
        ];
        for runs in cases {
            let md = write_inline(&runs);
            assert_eq!(inline(&md).map(|r| norm(&r)), Some(norm(&runs)), "{md}");
        }
        assert_eq!(write_inline(&[t("a "), b("bold "), t("b")]), "a **bold** b");
        assert_eq!(write_inline(&[t("# x")]), "\\# x");
        assert_eq!(
            write_inline(&[t("see "), Inline::NewRef("8b8e724f".into())]),
            "see <tyr-ref target=\"8b8e724f\"/>"
        );
    }

    /// <tyr-item id="b161fa56-c803-4def-855b-e22c9a41a32a" type="unittest">
    /// A tyr tag typed as text is written so that tyr reads none (`&lt;tyr-`), and reads back
    /// as typed; any other `<` keeps its backslash, and other entities are left to Markdown.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_tag_typed_is_text() {
        let typed = [text("a <tyr-item> or </tyr-ref>, <b> <tyrant>")];
        let md = write_inline(&typed);
        assert_eq!(md, "a &lt;tyr-item> or &lt;/tyr-ref>, \\<b> \\<tyrant>");
        assert_eq!(inline(&md).unwrap(), typed);
        assert!(editable(&blocks(&md).0[0]));
        assert_eq!(inline("a &lt;b>"), None);
        let shown = crate::md::inline(&md, &());
        assert!(
            shown.contains("a &lt;tyr-item&gt; or &lt;/tyr-ref&gt;"),
            "{shown}"
        );
    }

    /// The Markdown files of the repository and its examples, by path.
    pub(super) fn documents() -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        let mut dirs = vec![root.clone()];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                let name = e.file_name().to_string_lossy().into_owned();
                if p.is_dir()
                    && !name.starts_with('.')
                    && name != "target"
                    && name != "node_modules"
                {
                    dirs.push(p);
                } else if name.ends_with(".md") {
                    files.push(p);
                }
            }
        }
        let mut out = Vec::new();
        for f in files {
            // The cases of files that are not UTF-8 (validation/cases/not-utf8) are no text.
            if let Ok(text) = std::fs::read_to_string(&f) {
                out.push((f.display().to_string(), text));
            }
        }
        out
    }

    /// <tyr-item id="13d788dc-0a09-4b96-95b1-415440736e05" type="unittest">
    /// Code, a link and a reference in bold or italic text keep the marks when the text
    /// around them is edited: the marks were closed around them, and lost where they were
    /// all of it.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marks_go_over_code_and_links() {
        for src in [
            "**`--fix`** writes.",
            "**A6. Set `vcs: git`, and [see](x.md) it.** Then.",
            "*An `a` b* and `c`.",
            "**<tyr-ref target=\"8b8e724f\"/>**",
        ] {
            let runs = inline(src).unwrap();
            assert_eq!(write_inline(&norm(&runs)), src);
            let html = crate::wysiwyg::inline_html(&runs, &|_| false, &|t| t.to_string());
            assert!(
                html.starts_with("<strong>") || html.starts_with("<em>"),
                "{html}"
            );
        }
        // Two bold texts with a space between read as one.
        assert_eq!(
            norm(&inline("**a** **`b`**").unwrap()),
            norm(&inline("**a `b`**").unwrap())
        );
    }

    /// <tyr-item id="de9ce6fe-e0e9-45fb-998d-904ae0a80c76" type="unittest">
    /// Whatever is typed and marked in a paragraph, a heading, a quote or an item is written
    /// so that it reads back the same and is drawn with the same words: every pair of runs
    /// of bold, italic, both or neither, over plain words, `#`s at the end, brackets, code
    /// and links. No such text turns the editor to Markdown.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn typed_runs_read_back() {
        let of = |k: usize, m: usize| {
            let (bold, italic) = (m & 1 > 0, m & 2 > 0);
            let run = |s: &str| Inline::Text {
                text: s.into(),
                bold,
                italic,
            };
            match k {
                0 => run("one"),
                1 => run(" two "),
                2 => run("Fix #"),
                3 => run("C# [x] *"),
                4 => marked(Inline::Code("a ` b".into()), bold, italic),
                _ => marked(
                    Inline::Link {
                        text: "l [1]".into(),
                        href: "x.md".into(),
                    },
                    bold,
                    italic,
                ),
            }
        };
        let n = 6 * 4;
        for k in 0..n * n * n {
            let runs = [k % n, k / n % n, k / n / n].map(|r| of(r / 4, r % 4));
            // Read back, a block has no space at either end.
            if [&runs[0], &runs[2]]
                .iter()
                .any(|r| matches!(r, Inline::Text { text, .. } if text == " two "))
            {
                continue;
            }
            // Bold that ends right where italic goes on or starts, no space between, or three
            // marks in one word, cannot always be written: `lost` tells those.
            let marks = runs.each_ref().map(|r| (r.parts().1, r.parts().2));
            let spaced =
                |a: usize| matches!(&runs[a], Inline::Text { text, .. } if text == " two ");
            let apart = |a: usize| {
                marks[a] == marks[a + 1]
                    || marks[a] == (false, false)
                    || marks[a + 1] == (false, false)
                    || spaced(a)
                    || spaced(a + 1)
            };
            if !(apart(0) && apart(1)) {
                continue;
            }
            for e in [
                Edited::Paragraph(runs.to_vec()),
                Edited::Heading(2, runs.to_vec()),
                Edited::Quote(vec![Edited::Paragraph(runs.to_vec())]),
                Edited::List {
                    ordered: false,
                    items: vec![Item {
                        depth: 0,
                        ordered: false,
                        runs: runs.to_vec(),
                    }],
                },
            ] {
                let w = write_block(&e, None);
                assert!(same_as(&w, &e), "{runs:?}\n{w}");
            }
        }
    }

    /// <tyr-item id="7c100feb-5d60-4abb-a9f9-5992672c8701" type="unittest">
    /// Every Markdown file of the repository and its examples splits into blocks that give
    /// it back byte for byte, and each block offered as rich text writes back what it
    /// says: its text read back, written and read again is the same.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_document_round_trips() {
        let files = documents();
        assert!(files.len() > 20, "{}", files.len());
        let mut rich = 0;
        for (f, text) in files {
            let (bs, tail) = blocks(&text);
            let back: String = bs
                .iter()
                .map(|b| format!("{}{}", b.gap, b.src))
                .collect::<String>()
                + &tail;
            assert_eq!(back, text, "{}", f);
            for b in bs.iter().filter(|b| editable(b)) {
                rich += 1;
                if let Kind::List { ordered } = b.kind {
                    let items = list_items(&b.src).unwrap();
                    let w = write_block(
                        &Edited::List {
                            ordered,
                            items: items.clone(),
                        },
                        Some(&b.src),
                    );
                    assert!(
                        same_items(&list_items(&w).unwrap(), &items),
                        "{}: {}",
                        f,
                        b.src
                    );
                }
                for runs in content(b).unwrap() {
                    let md = write_inline(&runs);
                    assert_eq!(
                        inline(&md).map(|r| norm(&r)),
                        Some(norm(&runs)),
                        "{}: {}",
                        f,
                        b.src
                    );
                }
            }
        }
        assert!(rich > 500, "{rich}");
    }

    /// <tyr-item id="49a10bac-6ceb-4085-954d-9054dc541024" type="unittest">
    /// The editor reads lists by the viewer's marker rule and gives the text back byte
    /// for byte: a change of bullet character or delimiter after a blank line is a new
    /// list, without one the list stays source, a list written again reads back the same
    /// under its own bullet, delimiter and first number, an item starting at 1 ends a
    /// paragraph (another number does not), and a list indented under an item nests in
    /// it, as the viewer nests it (also with more than one space after the marker).
    /// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lists_round_trip_where_the_marker_changes() {
        let list = |ordered| Kind::List { ordered };
        let cases: [(&str, &[Kind]); 11] = [
            (
                "- Check the value against the limit in these steps:\n\n1.  Step one: read the value.\n2.  Step two: compare the value.\n",
                &[list(false), list(true)],
            ),
            (
                "- Check the value\r\n\r\n1. Step one\r\n2. Step two\r\n",
                &[list(false), list(true)],
            ),
            ("- Check the value\n1. Step one\n2. Step two", &[Kind::Atom]),
            (
                "1. Step one\n2. Step two\n\n- Check the value\n- Check the limit",
                &[list(true), list(false)],
            ),
            (
                "- Check the value\n- Check the limit\n\n* Other bullet",
                &[list(false), list(false)],
            ),
            ("- Check the value\n* Other bullet", &[Kind::Atom]),
            (
                "1) Step one\n2) Step two\n\n3. Step three",
                &[list(true), list(true)],
            ),
            ("1) Step one\n2. Step two", &[Kind::Atom]),
            (
                "- Check the value\n   1. Step one\n   2. Step two\n- Check the limit",
                &[list(false)],
            ),
            (
                "- Level one\n  - Level two\n    - Level three\n      1. Step one",
                &[list(false)],
            ),
            (
                "Check the value:\n1. Step one",
                &[Kind::Paragraph, list(true)],
            ),
        ];
        for (text, kinds) in cases {
            let (bs, tail) = blocks(text);
            let back: String = bs.iter().map(|b| format!("{}{}", b.gap, b.src)).collect();
            assert_eq!(back + &tail, text);
            assert_eq!(
                bs.iter().map(|b| b.kind).collect::<Vec<_>>(),
                kinds,
                "{text}"
            );
            for b in &bs {
                if let Kind::List { ordered } = b.kind {
                    assert!(editable(b), "{text}");
                    let items = list_items(&b.src).unwrap();
                    let w = write_block(
                        &Edited::List {
                            ordered,
                            items: items.clone(),
                        },
                        Some(&b.src),
                    );
                    // Written again: the same items, under a marker of the same kind.
                    assert!(same_items(&list_items(&w).unwrap(), &items), "{text}");
                    let kind = |s: &str| list_marker(s).map(|(m, _)| (m.kind, m.start));
                    assert_eq!(kind(&w), kind(&b.src), "{text}");
                }
            }
        }
        // More than one space after a marker: nested in the editor as in the viewer.
        for (src, html) in [
            (
                "-   Check the value\n  - Check the limit",
                "<ul><li><p>Check the value</p><ul><li>Check the limit</li></ul></li></ul>",
            ),
            (
                "1.  Step one\n   - Check the value",
                "<ol><li><p>Step one</p><ul><li>Check the value</li></ul></li></ol>",
            ),
        ] {
            let depths: Vec<usize> = list_items(src).unwrap().iter().map(|i| i.depth).collect();
            assert_eq!(depths, [0, 1], "{src}");
            assert_eq!(md::render(src, &(), false), html);
        }
        // A number in running text stays text; the first number is kept.
        assert_eq!(blocks("Check the value in\n2026. Then stop.").0.len(), 1);
        let src = "3. Step three\n4. Step four";
        let items = list_items(src).unwrap();
        assert_eq!(
            write_block(
                &Edited::List {
                    ordered: true,
                    items
                },
                Some(src)
            ),
            src
        );
    }

    /// A block as the editor reads it back when nobody changed it.
    fn as_read(b: &Block) -> Edited {
        let c = editable(b).then(|| content(b)).flatten();
        match (b.kind, c) {
            (Kind::Paragraph, Some(c)) => Edited::Paragraph(c[0].clone()),
            (Kind::Heading(n), Some(c)) => Edited::Heading(n, c[0].clone()),
            (Kind::Quote, Some(c)) => Edited::Quote(c.into_iter().map(Edited::Paragraph).collect()),
            (Kind::List { ordered }, Some(_)) => Edited::List {
                ordered,
                items: list_items(&b.src).unwrap(),
            },
            _ => Edited::Source(b.src.clone()),
        }
    }

    /// `text`'s blocks read back unchanged, but block `k` read as `edit`.
    fn read_with(text: &str, edit: Option<(usize, Edited)>) -> String {
        let (bs, tail) = blocks(text);
        let read: Vec<ReadBack> = bs
            .iter()
            .enumerate()
            .map(|(k, b)| ReadBack {
                gap: Some(b.gap.clone()),
                at: Some(k),
                src: Some(b.src.clone()),
                edited: match &edit {
                    Some((at, e)) if *at == k => e.clone(),
                    _ => as_read(b),
                },
            })
            .collect();
        assemble(&read, bs.first().map_or("", |b| b.gap.as_str()), &tail)
    }

    /// Where block `k` of `text` stands: its source's range.
    fn span_of(text: &str, k: usize) -> std::ops::Range<usize> {
        let (bs, _) = blocks(text);
        let start: usize = bs[..k]
            .iter()
            .map(|b| b.gap.len() + b.src.len())
            .sum::<usize>()
            + bs[k].gap.len();
        start..start + bs[k].src.len()
    }

    /// One paragraph of `text` edited: only its bytes change.
    fn edits_only_that_block(text: &str, what: &str) {
        let (bs, _) = blocks(text);
        let Some(k) = bs
            .iter()
            .position(|b| b.kind == Kind::Paragraph && editable(b))
        else {
            return;
        };
        let mut runs = content(&bs[k]).unwrap()[0].clone();
        runs.push(text_run(" Edited."));
        let out = read_with(text, Some((k, Edited::Paragraph(runs))));
        let r = span_of(text, k);
        assert!(out.starts_with(&text[..r.start]), "{what}");
        assert!(out.ends_with(&text[r.end..]), "{what}");
        assert!(out.contains("Edited."), "{what}");
    }

    fn text_run(t: &str) -> Inline {
        text(t)
    }

    /// <tyr-item id="888ffb9d-dddb-4745-8319-9e5bdcad2d0d" type="unittest">
    /// Every prose part `doc` gives of the examples' and the repository's Markdown
    /// documents splits into blocks that give it back, is written back byte for byte when
    /// left alone, and when one paragraph is edited changes only that paragraph's bytes.
    /// <tyr-link type="verifies" target="48a3b6d2-41ca-4520-9ff0-8249d2aefea5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_parts_round_trip() {
        use tyr_core::api::document::{DocArgs, run_doc};
        use tyr_core::api::{Access, Workspace};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut projects = vec![root.clone()];
        for e in std::fs::read_dir(root.join("examples")).unwrap().flatten() {
            projects.push(e.path());
        }
        let mut parts = 0;
        for p in projects {
            let ws = Workspace::open(&p, Access::ReadOnly).unwrap();
            let docs = run_doc(&ws, &DocArgs::default()).unwrap();
            for d in docs.documents.unwrap() {
                if !d.file.ends_with(".md") {
                    continue;
                }
                let args = DocArgs {
                    file: Some(d.file.clone()),
                    ..DocArgs::default()
                };
                let v = serde_json::to_value(run_doc(&ws, &args).unwrap()).unwrap();
                for part in v["parts"].as_array().unwrap() {
                    let Some(t) = part["text"].as_str() else {
                        continue;
                    };
                    let what = format!("{}:{}", d.file, part["line"]);
                    let (bs, tail) = blocks(t);
                    let back: String = bs.iter().map(|b| format!("{}{}", b.gap, b.src)).collect();
                    assert_eq!(back + &tail, t, "{what}");
                    assert_eq!(read_with(t, None), t, "{what}");
                    edits_only_that_block(t, &what);
                    parts += 1;
                }
            }
        }
        assert!(parts > 30, "{parts}");
    }

    /// <tyr-item id="41782070-f64c-4a60-9ec1-b271d93e24e3" type="unittest">
    /// Prose the editor cannot show as written (a setext heading, an HTML comment, a link
    /// reference definition, front matter, a reference in a paragraph, a hard break) is
    /// kept as written: as a block of source, or a paragraph whose reference stays as
    /// written; a neighbour paragraph edited leaves them byte for byte.
    /// <tyr-link type="verifies" target="48a3b6d2-41ca-4520-9ff0-8249d2aefea5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_keeps_what_it_cannot_show() {
        let text = concat!(
            "---\n",
            "title: Brakes\n",
            "---\n",
            "\n",
            "Overview\n",
            "========\n",
            "\n",
            "<!-- kept as written -->\n",
            "\n",
            "As <tyr-ref target=\"a1\">[BRK-1](a.md#brk-1)</tyr-ref> says,  the  pedal.\n",
            "\n",
            "A line with a hard break  \n",
            "and the next.\n",
            "\n",
            "See [the standard][std].\n",
            "\n",
            "[std]: https://example.com/std\n",
            "\n",
            "The paragraph to edit.\n",
        );
        let (bs, _) = blocks(text);
        for (k, b) in bs.iter().enumerate() {
            let keeps = b.src.starts_with("As ") || b.src.starts_with("The paragraph");
            assert_eq!(editable(b), keeps, "{k}: {}", b.src);
        }
        let k = bs
            .iter()
            .position(|b| b.src.starts_with("The paragraph"))
            .unwrap();
        let out = read_with(
            text,
            Some((
                k,
                Edited::Paragraph(vec![text_run("The paragraph, edited.")]),
            )),
        );
        assert_eq!(
            out,
            text.replace("The paragraph to edit.", "The paragraph, edited.")
        );
        // The paragraph with a reference, read back unchanged: its spaces and reference
        // as written.
        assert_eq!(read_with(text, None), text);
    }

    /// <tyr-item id="ba1033b9-41d1-4902-8dba-ebb2b1d8058d" type="unittest">
    /// What the editor could not keep before is kept: a quote of several paragraphs is edited
    /// by paragraph, a `>` between them, only the edited one written anew; a list item's
    /// second paragraph, or a list under it after a blank line, belongs to the list, which
    /// is one block of source for the first and nested items for the second, the blank lines
    /// kept; items with a blank line between them keep it.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn quotes_and_lists_keep_their_paragraphs() {
        let para = |s: &str| Edited::Paragraph(vec![t(s)]);
        let src = "> One  line,\n> two.\n>\n> Second.";
        let (bs, _) = blocks(src);
        assert_eq!(content(&bs[0]).unwrap().len(), 2);
        assert_eq!(read_with(src, None), src);
        let q = |v: Vec<Edited>| read_with(src, Some((0, Edited::Quote(v))));
        assert_eq!(
            q(vec![para("One line, two."), para("Second, edited.")]),
            "> One  line,\n> two.\n>\n> Second, edited."
        );
        assert_eq!(
            q(vec![para("One line, two."), para("New."), para("Second.")]),
            "> One  line,\n> two.\n>\n> New.\n>\n> Second."
        );
        // Pasted into a quote: a list, a block of code.
        let list = Edited::List {
            ordered: false,
            items: vec![item(0, false, "x")],
        };
        let code = Edited::Source("```\na\n\nb\n```".into());
        let e = Edited::Quote(vec![para("a"), list, code]);
        let w = write_block(&e, None);
        assert_eq!(w, "> a\n>\n> - x\n>\n> ```\n> a\n>\n> b\n> ```");
        assert!(same_as(&w, &e), "{w}");

        let kinds = |s: &str| blocks(s).0.iter().map(|b| b.kind).collect::<Vec<_>>();
        for s in [
            "1. First.\n\n   More of the first.\n2. Second.",
            "- a\n\n  b",
            "- a\n  - b\n\n    c",
        ] {
            assert_eq!(kinds(s), [Kind::Atom], "{s}");
        }
        assert_eq!(
            kinds("- a\n\nAfter."),
            [Kind::List { ordered: false }, Kind::Paragraph]
        );
        let src = "- a\n\n  - b\n- c";
        assert_eq!(kinds(src), [Kind::List { ordered: false }]);
        let mut items = list_items(src).unwrap();
        assert_eq!(items.iter().map(|i| i.depth).collect::<Vec<_>>(), [0, 1, 0]);
        items[2].runs = vec![t("edited")];
        let e = Edited::List {
            ordered: false,
            items,
        };
        assert_eq!(write_block(&e, Some(src)), "- a\n\n  - b\n- edited");
    }

    /// <tyr-item id="ff1ea4a6-820a-423a-8306-857f2b6a7a71" type="unittest">
    /// A line break made with Shift+Enter is written as a backslash at the line's end, in a
    /// paragraph, a quote and a list item, read back as the same break and kept when the
    /// text around it is edited; one at either end of a block, which breaks nothing, and one
    /// in a heading are not written, and what follows one never starts a block. A line break
    /// written as two spaces stays source.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn line_breaks_are_kept() {
        let br = || Inline::Break;
        let runs = vec![b("Alpha "), br(), t(" beta")];
        let p = Edited::Paragraph(runs.clone());
        assert_eq!(write_block(&p, None), "**Alpha**\\\nbeta");
        assert_eq!(
            write_block(&Edited::Quote(vec![p.clone()]), None),
            "> **Alpha**\\\n> beta"
        );
        let l = Edited::List {
            ordered: true,
            items: vec![Item {
                depth: 0,
                ordered: true,
                runs: runs.clone(),
            }],
        };
        assert_eq!(write_block(&l, None), "1. **Alpha**\\\n   beta");
        for e in [p, l] {
            let w = write_block(&e, None);
            assert!(same_as(&w, &e) && editable(&blocks(&w).0[0]), "{w}");
        }
        assert_eq!(
            norm(&[br(), t("a "), br(), br(), t(" b"), t(" "), br()]),
            [t("a"), br(), br(), t("b")]
        );
        assert_eq!(write_inline(&[t("a"), br()]), "a");
        assert_eq!(
            write_block(&Edited::Heading(2, vec![t("a"), br(), t("b")]), None),
            "## a b"
        );
        for start in ["# x", "- x", "1. x", "===", "--", "> x", "| x"] {
            let e = Edited::Paragraph(vec![t("a"), br(), t(start)]);
            let w = write_block(&e, None);
            assert!(same_as(&w, &e), "{w}");
        }
        // Edited: the breaks of the source stay, both kinds.
        let src = "Alpha beta\\\ngamma\ndelta.";
        let e = Edited::Paragraph(vec![t("Alpha beta"), br(), t("gamma delta, more.")]);
        assert_eq!(
            read_with(src, Some((0, e))),
            "Alpha beta\\\ngamma\ndelta, more."
        );
        assert_eq!(read_with(src, None), src);
        assert!(!editable(&blocks("a  \nb").0[0]));
        assert_eq!(md::render("a\\\nb", &(), false), "<p>a<br>b</p>");
    }

    /// <tyr-item id="4943cb2b-d52d-44c6-afd9-ce82f5bc4f3d" type="unittest">
    /// Code in backticks is never split over lines, also with several backticks around it or
    /// a backslash in it, and code whose backticks would open a code block at the start of
    /// a line does not come to stand there.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_keeps_its_line() {
        let words = lines::words("a ```` ``` x ```` b `\\` c");
        let words: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
        assert_eq!(words, ["a", "```` ``` x ````", "b", "`\\`", "c"]);
        let runs = |n: usize| {
            vec![
                t(&"word ".repeat(n)),
                Inline::Code("``` x".into()),
                t(" and what follows it."),
            ]
        };
        let src = format!("{}\n{}", "word ".repeat(13).trim(), "word");
        for n in 8..16 {
            let e = Edited::Paragraph(runs(n));
            let w = write_block(&e, Some(&src));
            assert!(!w.contains("\n`") && same_as(&w, &e), "{w}");
        }
    }

    /// `text`'s blocks as the editor reads them back, unchanged, with `new` (a block the
    /// editor made) at place `k`, and block `gone` taken out.
    fn with_new(text: &str, k: usize, new: Option<Edited>, gone: Option<usize>) -> String {
        let (bs, tail) = blocks(text);
        let mut read: Vec<ReadBack> = bs
            .iter()
            .enumerate()
            .filter(|(a, _)| Some(*a) != gone)
            .map(|(a, b)| ReadBack {
                gap: Some(b.gap.clone()),
                at: Some(a),
                src: Some(b.src.clone()),
                edited: as_read(b),
            })
            .collect();
        if let Some(new) = new {
            read.insert(
                k,
                ReadBack {
                    gap: None,
                    at: None,
                    src: None,
                    edited: new,
                },
            );
        }
        assemble(&read, bs.first().map_or("", |b| b.gap.as_str()), &tail)
    }

    /// <tyr-item id="81065465-7771-4873-bb78-27e1a1022ec6" type="unittest">
    /// A heading typed on a new line above an item's first paragraph (Enter at its start,
    /// the line above made a heading, which the browser makes without the paragraph's
    /// attributes) is written as a block of its own, a blank line before the paragraph,
    /// in an item's text and in prose between items, where it takes the blank line the
    /// text started with; a block typed between a heading and the paragraph right under
    /// it, or a block taken out from between two, leaves a blank line too, the first
    /// block taken out leaves the text's start as it was, and blocks that still follow
    /// theirs keep their gap.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_block_typed_above_another_stays_apart() {
        let para = "The controller holds the car still on a slope once it has stopped, until the driver\npresses the accelerator.";
        let h = || Some(Edited::Heading(2, vec![text_run("Hold on a slope")]));
        // An item made of one paragraph, without a title.
        assert_eq!(
            with_new(para, 0, h(), None),
            format!("## Hold on a slope\n\n{para}")
        );
        assert_eq!(
            with_new(&format!("{para}\n"), 0, h(), None),
            format!("## Hold on a slope\n\n{para}\n")
        );
        // Prose between items: its part starts after a blank line.
        let prose = format!("\n{para}\n\nA second paragraph.\n");
        assert_eq!(
            with_new(&prose, 0, h(), None),
            format!("\n## Hold on a slope\n\n{para}\n\nA second paragraph.\n")
        );
        assert_eq!(
            with_new(&prose, 1, h(), None),
            format!("\n{para}\n\n## Hold on a slope\n\nA second paragraph.\n")
        );
        // An item with a title right above its text.
        let titled = "### Hold\nThe car stays still.\n";
        assert_eq!(
            with_new(
                titled,
                1,
                Some(Edited::Paragraph(vec![text_run("New.")])),
                None
            ),
            "### Hold\n\nNew.\n\nThe car stays still.\n"
        );
        assert_eq!(
            with_new(
                "Before.\n\n### Hold\nThe car stays still.\n",
                0,
                None,
                Some(1)
            ),
            "Before.\n\nThe car stays still.\n"
        );
        // The first block taken out: the next one first, after what preceded the text.
        assert_eq!(
            with_new("\n### Hold\nThe car stays still.\n", 0, None, Some(0)),
            "\nThe car stays still.\n"
        );
        // Left alone, the gaps stay byte for byte.
        assert_eq!(read_with(titled, None), titled);
    }

    /// <tyr-item id="253c43cb-e62b-4d14-b336-11b534168a5e" type="unittest">
    /// A reference made in the editor to an item of another project is written with the
    /// project beside the id, and its parts are read back; a target that is none, pasted
    /// from a page, is not written.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_reference_names_its_project() {
        let to = "demo/lib:8b8e724f";
        assert!(is_ref_target(to) && is_ref_target("8b8e724f"));
        for bad in ["", "SW-1", "demo/lib:", ":8b8e", "a\"b:8b8e", "a b:8b8e"] {
            assert!(!is_ref_target(bad), "{bad}");
        }
        let src = write_inline(&[Inline::NewRef(to.into())]);
        assert_eq!(src, r#"<tyr-ref target="8b8e724f" project="demo/lib"/>"#);
        assert_eq!(ref_parts(&src), ("8b8e724f", Some("demo/lib"), ""));
        assert_eq!(
            ref_parts(r#"<tyr-ref project="p" target="8b8e">L-5</tyr-ref>"#),
            ("8b8e", Some("p"), "L-5")
        );
        let link = r#"<tyr-ref target="8b8e" project="p">[L-5: A](../l/a.md#a)</tyr-ref>"#;
        assert_eq!(ref_parts(link), ("8b8e", Some("p"), "L-5: A"));
        assert_eq!(inline(&src), Some(vec![Inline::Ref(src.clone())]));
    }

    /// <tyr-item id="3d6ed4ed-d6e0-4bc8-980d-cef587a249f2" type="unittest">
    /// A paragraph that starts with a reference, or has one first in a line, is edited as text
    /// and keeps its bytes but for the word edited.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_reference_first_in_a_line_is_text() {
        let r = r#"<tyr-ref target="8b8e724f">[SW-1](a.md)</tyr-ref>"#;
        for src in [format!("{r} holds word."), format!("The word\n{r} holds.")] {
            let (bs, _) = blocks(&src);
            assert_eq!(bs.len(), 1, "{src}");
            assert_eq!(word_changed(&src), src.replace("word", "changed"));
        }
    }

    /// `runs` with "word" written "changed", as a user edits it.
    fn change_word(runs: &mut [Inline]) {
        for r in runs {
            match r {
                Inline::Text { text, .. } => *text = text.replace("word", "changed"),
                Inline::Marked { of, .. } => change_word(std::slice::from_mut(of)),
                _ => {}
            }
        }
    }

    /// `text` with "word" changed in each of its blocks, as the editor writes it.
    fn word_changed(text: &str) -> String {
        let (bs, tail) = blocks(text);
        let read: Vec<ReadBack> = (bs.iter().enumerate())
            .map(|(k, b)| {
                let mut edited = as_read(b);
                match &mut edited {
                    Edited::Paragraph(r) | Edited::Heading(_, r) => change_word(r),
                    Edited::List { items, .. } => {
                        items.iter_mut().for_each(|i| change_word(&mut i.runs));
                    }
                    Edited::Quote(parts) => {
                        for p in parts {
                            if let Edited::Paragraph(r) = p {
                                change_word(r);
                            }
                        }
                    }
                    Edited::Source(_) => {}
                }
                ReadBack {
                    gap: Some(b.gap.clone()),
                    at: Some(k),
                    src: Some(b.src.clone()),
                    edited,
                }
            })
            .collect();
        assemble(&read, bs.first().map_or("", |b| b.gap.as_str()), &tail)
    }

    /// <tyr-item id="0979f5ce-3c45-4ae9-9168-dd34be8dd194" type="unittest">
    /// A formula and a `\$` keep their bytes when a word beside them is edited: in a
    /// paragraph, over a line's end, in a heading, a list item, a quote, bold text, two in a
    /// line, at either end; a `$$` block is source, also with lines that look like a heading
    /// or a list in it, and a price or a path stays text.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn formulas_keep_their_bytes() {
        for src in [
            r"A word $S = \{1, 2\}$ here.",
            r"A word $5\,\%$ here.",
            r"A word \$5 and x\$ here.",
            r"$S = \{1\}$ word",
            r"word $S = \{1\}$",
            r"\$ word \$",
            r"A $a_{b}^*$ word, $\\ \_c$ and $`x\,\` y`$.",
            r"The **word $\{a*b*c\}$ x** and *$\{b\}$* word.",
            r"In a line $$\{a\} + b$$ word.",
            "One $a +\n\\{b\\} -\nc$ word\nthree.",
            "## 1. The word $\\{a\\}$",
            "- a $\\{1\\}$ word\n  - b \\$5 and $\\,x$\n- c",
            "- a word\n- b $x +\n  \\{y\\}$ z\n  more",
            "> a word $\\{1\\}$\n> and \\$5\n>\n> $\\,x$",
            "word:\n$$\n- \\{a\n# b\n= c\\}\n$$\nword",
            "word\n\n$$ \\{x\\} $$\n",
            "- a word $5\n- up to 10$ more\n- < 5 ms word",
            "> a word $5\n>\n> up to 10$ more",
            "A word $x or `$`, $5 in `a$`.",
            "< 5 ms word",
            "A word for $5 or $10, US\\$5, $HOME/bin:$PATH and $x$y.",
        ] {
            let changed = word_changed(src);
            assert!(changed.contains("changed"), "{src}");
            assert_eq!(changed, src.replace("word", "changed"));
            assert_eq!(unsafe_at(src), None, "{src}");
        }
        // Each formula of the examples, a word added beside it.
        let example = include_str!("../../../examples/markdown/requirements/markdown.md");
        let math = example.split("### Math").nth(1).unwrap();
        let math = math.split("```xml").next().unwrap();
        assert_eq!(
            word_changed(&math.replace("shall", "word")),
            math.replace("shall", "changed")
        );
        // What is no formula is text to edit.
        for (t, formulas) in tyr_core::markdown::MATH_CASES {
            let runs = inline(t).unwrap_or_default();
            let kept: Vec<&str> = (runs.iter())
                .filter_map(|r| match r.parts().0 {
                    Inline::AsWritten(s) if s != r"\$" => Some(s.as_str()),
                    _ => None,
                })
                .collect();
            assert_eq!(kept, *formulas, "{t}");
        }
        for (t, block) in tyr_core::markdown::BLOCK_CASES {
            let first = &blocks(t).0[0];
            if let Some((_, n)) = block {
                assert_eq!(first.kind, Kind::Atom, "{t}");
                assert_eq!(first.src.split('\n').count(), *n, "{t}");
            }
        }
    }

    /// <tyr-item id="705042ae-1495-4ce1-9118-52362ff77df4" type="unittest">
    /// What is written in the editor around a formula leaves it as it is, right before and
    /// after it too; a formula typed or pasted as text is written as typed, and a formula put
    /// into another block fits there.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_goes_around_a_formula() {
        let f = || Inline::AsWritten(r"$S = \{1\}$".into());
        assert_eq!(
            write_inline(&[t("a"), f(), t("b * "), f(), f()]),
            r"a$S = \{1\}$b \* $S = \{1\}$$S = \{1\}$"
        );
        assert_eq!(
            write_inline(&[t(r"typed $\{a_{b}*c\}$ and *x* $5 or $10_")]),
            r"typed $\{a_{b}*c\}$ and \*x\* $5 or $10\_"
        );
        // Saved with a letter right before it, it was text; without the letter it is itself.
        let src = r"See e$S = \{1, 2\} \\ \_\$b$ here.";
        let e = Edited::Paragraph(vec![
            t(r"See $S = {1, 2} \ _"),
            Inline::AsWritten(r"\$".into()),
            t("b$ here."),
        ]);
        assert_eq!(write_block(&e, Some(src)), src.replace("e$", "$"));
        let src = r"See e$S = \{1, 2\}$ here.";
        let e = Edited::Paragraph(vec![t(r"See $S = {1, 2}$ here.")]);
        assert_eq!(write_block(&e, Some(src)), src.replace("e$", "$"));
        // The same with text right beside it in a line that is wrapped, or another formula.
        let long = format!("{}\nword", "word ".repeat(13).trim());
        for n in 8..14 {
            for beside in [t("s "), Inline::AsWritten("$`q r`$".into())] {
                let set = Inline::AsWritten(r"$S \= \{1, 2\}$".into());
                let runs = vec![t(&"word ".repeat(n)), beside.clone(), set, beside, t(" x")];
                let w = write_block(&Edited::Paragraph(runs), Some(&long));
                assert!(w.contains(r"$S \= \{1, 2\}$"), "{w}");
            }
        }
        // Typed in the place of a word: no backslash of that word.
        let e = Edited::Paragraph(vec![t("The $x_1$ is y_.")]);
        assert_eq!(
            write_block(&e, Some(r"The x\_1 is y\_.")),
            r"The $x_1$ is y\_."
        );
        // A tag of tyr's is escaped between dollars too.
        assert_eq!(
            write_inline(&[t("$<tyr-item id=\"a\">$")]),
            "$&lt;tyr-item id=\"a\">$"
        );
        let lines = Inline::AsWritten("$a\n3. b$".into());
        let list = |runs| Edited::List {
            ordered: false,
            items: vec![Item {
                depth: 0,
                ordered: false,
                runs,
            }],
        };
        assert_eq!(write_block(&list(vec![lines.clone()]), None), "- $a 3. b$");
        assert_eq!(
            write_block(&Edited::Heading(2, vec![lines]), None),
            "## $a 3. b$"
        );
        let plain = Inline::AsWritten("$a\nb$".into());
        assert_eq!(write_block(&list(vec![plain]), None), "- $a\n  b$");
        // Wrapped, a formula stays in one piece.
        let src = format!("{}\nword", "word ".repeat(13).trim());
        for n in 8..16 {
            let long = Inline::AsWritten("$$a = b + c$$".into());
            let e = Edited::Paragraph(vec![t(&"word ".repeat(n)), long, t(" and more")]);
            let w = write_block(&e, Some(&src));
            assert!(w.contains("$$a = b + c$$") && !w.contains("\n$$"), "{w}");
        }
    }

    /// <tyr-item id="969e43ed-62e6-4098-85c3-4ad5718d961c" type="unittest">
    /// Every escape the user wrote stays when a word beside it, or its own word, is edited:
    /// a backslash before each punctuation character, at a word's start, end and middle, in
    /// texts put together at random; and nothing that needs none gets one.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn escapes_stay_as_written() {
        let marks: Vec<char> = (33u8..127)
            .map(char::from)
            .filter(char::is_ascii_punctuation)
            .collect();
        let check = |src: &str| {
            // Neither in a formula nor in code, whose words are not changed here.
            let whole = lines::pieces(src)
                .any(|(p, t)| p != lines::Piece::Char && t.len() > 2 && t.contains("word"));
            if whole || !blocks(src).0.iter().all(editable) {
                return false;
            }
            assert_eq!(word_changed(src), src.replace("word", "changed"));
            true
        };
        for p in &marks {
            for src in [
                format!("A word a\\{p}b here."),
                format!("\\{p}a word"),
                format!("a word\\{p} b"),
                format!("a \\{p} word \\{p}"),
                format!("a word\n\\{p} b\\{p}\n\\{p}c"),
                format!("## a\\{p} word"),
                format!("- a\n- word \\{p}b\n- \\{p} c"),
                format!("> a\\{p}\n> word"),
            ] {
                assert!(check(&src), "{src}");
            }
        }
        for src in [
            "x < 5 ms, a <- b and word <",
            "+5 V, word",
            "#5 is a word",
            "word of the year\n2026. Then\n+5 V",
            "a word\\\n7) b",
            "## 1. word",
            "--- word",
        ] {
            assert!(check(src), "{src}");
        }
        let mut seed = 7u32;
        let mut next = |n: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 8) as usize % n
        };
        let mut checked = 0;
        for _ in 0..6000 {
            let mut src = String::new();
            for _ in 0..3 + next(12) {
                match next(9) {
                    0 | 1 => src.extend(['\\', marks[next(marks.len())]]),
                    2 => src.push_str("word"),
                    3 => src.push_str(["$x$", "$\\{a\\}$", "`a\\b` ", "**b**"][next(4)]),
                    4 => src.push(marks[next(marks.len())]),
                    5 if !src.is_empty() && !src.ends_with([' ', '\n']) => src.push('\n'),
                    6 => src.push_str(["a", "7", "å"][next(3)]),
                    _ if !src.is_empty() && !src.ends_with([' ', '\n']) => src.push(' '),
                    _ => src.push('b'),
                }
            }
            // Left out: a marker alone on a line (a list elsewhere, text here), and a line
            // break that is kept with a space, or nothing, before it.
            let odd = |l: &str| {
                starts_block(l) && list_marker(l).is_none() || l == "\\" || l.ends_with(" \\")
            };
            if !src.lines().any(odd) {
                checked += usize::from(check(src.trim()));
            }
        }
        assert!(checked > 1000, "{checked}");
    }
}
