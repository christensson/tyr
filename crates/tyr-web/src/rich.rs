//! The WYSIWYG editor's model (ADR 0021, M5), pure and tested natively: Markdown text as
//! blocks that keep their source, an inline model the editor can show and read back, and
//! the Markdown written from it.
//!
//! A block is edited as rich text only when this module understands all of it and writes
//! it back as it reads (`editable`); anything else (code, tables, tyr blocks, HTML,
//! footnotes, hard breaks, `_emphasis_`…) is an atom, shown rendered and edited as source.
//! A block the user did not change is written back byte for byte.

use crate::md::{self, Marker, MarkerKind};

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
    for l in src.split('\n') {
        let indent = l.len() - l.trim_start_matches(' ').len();
        let t = &l[indent..];
        if t.starts_with('\t') {
            return None;
        }
        let Some((m, rest)) = list_marker(t) else {
            items.last_mut()?.2.push(l);
            continue;
        };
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
            let parts: Option<Vec<&str>> = lines.iter().map(|l| soft(l)).collect();
            Some(Item {
                depth,
                ordered,
                runs: inline(&parts?.join(" "))?,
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
    ((c == '`' || c == '~') && n >= 3).then_some((c, n))
}

fn is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

/// Whether a line starts a block of its own (and so ends a paragraph).
fn interrupts(l: &str) -> bool {
    let t = l.trim_start();
    heading_level(l).is_some()
        || fence(l).is_some()
        || t.starts_with('>')
        || t.starts_with('<')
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
    if l.starts_with("    ") || l.starts_with('\t') || t.starts_with('<') || t.starts_with('|') {
        return (until_blank(i), Kind::Atom);
    }
    if t.starts_with("[^") {
        return (until_blank(i), Kind::Atom);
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
        let j = until_blank(i);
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
    while j < lines.len() && !blank(lines[j]) && !interrupts(lines[j]) {
        // Underlined with `=`: a setext heading, edited as source.
        let u = lines[j].trim();
        if u.chars().all(|c| c == '=') && unindent(lines[j]).is_some() {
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

/// A line's text without a hard break; `None` when it has one (two trailing spaces or a
/// backslash), which the editor does not keep.
fn soft(l: &str) -> Option<&str> {
    (!l.ends_with("  ") && !l.ends_with('\\')).then(|| l.trim())
}

/// The inline content of a block: one run of lines for a paragraph, heading or quote, one
/// per item for a list. `None` when the editor cannot keep all of it.
pub fn content(b: &Block) -> Option<Vec<Vec<Inline>>> {
    let lines: Vec<&str> = b.src.split('\n').collect();
    let joined = |ls: &[&str]| -> Option<Vec<Inline>> {
        let parts: Option<Vec<&str>> = ls.iter().map(|l| soft(l)).collect();
        inline(&parts?.join(" "))
    };
    match b.kind {
        Kind::Atom => None,
        Kind::Paragraph => Some(vec![joined(&lines)?]),
        Kind::Heading(n) => {
            let t = unindent(lines[0])?[n as usize..].trim();
            if t.ends_with('#') {
                return None;
            }
            Some(vec![inline(t)?])
        }
        Kind::Quote => {
            let inner: Option<Vec<&str>> = lines
                .iter()
                .map(|l| {
                    let t = l.trim_start().strip_prefix('>')?;
                    Some(t.strip_prefix(' ').unwrap_or(t))
                })
                .collect();
            let inner = inner?;
            // A quote holding a list, a heading, code or another quote is kept as source.
            if inner.iter().any(|l| {
                l.trim().is_empty()
                    || starts_block(l.trim_start())
                    || l.trim_start().starts_with("```")
                    || l.trim_start().starts_with("~~~")
                    || l.starts_with("    ")
            }) {
                return None;
            }
            Some(vec![joined(&inner)?])
        }
        Kind::List { .. } => Some(list_items(&b.src)?.into_iter().map(|i| i.runs).collect()),
    }
}

/// Inline Markdown as runs; `None` for anything the editor cannot write back as read:
/// HTML other than `<tyr-ref>`, images, footnotes, reference links, entities,
/// `__`/`_` emphasis, strike-through, and unmatched markers.
pub fn inline(s: &str) -> Option<Vec<Inline>> {
    let c: Vec<char> = s.chars().collect();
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
        match ch {
            '\\' if i + 1 < c.len() && c[i + 1].is_ascii_punctuation() => {
                buf.push(c[i + 1]);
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
                out.push(Inline::Code(code));
                i = end + n;
                continue;
            }
            '*' => {
                let n = c[i..].iter().take_while(|&&x| x == '*').count();
                if n > 2 {
                    return None;
                }
                let before = i.checked_sub(1).map(|k| c[k]);
                let after = c.get(i + n).copied();
                let opens = after.is_some_and(|a| !a.is_whitespace());
                let closes = before.is_some_and(|b| !b.is_whitespace());
                flush(&mut buf, &mut out, bold, italic);
                match n {
                    2 if bold && closes => bold = false,
                    2 if !bold && opens && !italic => bold = true,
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
                out.push(Inline::Ref(rest[..end].to_string()));
                i += rest[..end].chars().count();
                continue;
            }
            '[' => {
                if c.get(i + 1) == Some(&'^') {
                    return None;
                }
                let rest: String = c[i + 1..].iter().collect();
                let close = rest.find(']')?;
                let label = &rest[..close];
                if label.contains('[') || label.is_empty() {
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
                if escape_text(&label_text, false) != label {
                    return None;
                }
                flush(&mut buf, &mut out, bold, italic);
                out.push(Inline::Link {
                    text: label_text,
                    href: href.to_string(),
                });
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
        if matches!(&r, Inline::Text { text, .. } if text.is_empty()) {
            continue;
        }
        out.push(r);
    }
    out
}

/// Runs as they read: runs of whitespace as one space, spaces at a mark's edge moved
/// outside it, adjacent runs with the same marks merged. Two texts that read the same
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
    merge(merged)
}

fn text_run(t: &str) -> Inline {
    text(t)
}

/// Text written so that it reads back as the same text: Markdown's characters escaped,
/// `_` only where it would start or end emphasis.
fn escape_text(t: &str, line_start: bool) -> String {
    let c: Vec<char> = t.chars().collect();
    let mut out = String::new();
    for (k, &ch) in c.iter().enumerate() {
        let alnum = |x: Option<&char>| x.is_some_and(|c| c.is_alphanumeric());
        match ch {
            '\\' | '*' | '`' | '[' | ']' | '<' => {
                out.push('\\');
                out.push(ch);
            }
            '_' if !(alnum(k.checked_sub(1).map(|j| &c[j])) && alnum(c.get(k + 1))) => {
                out.push_str("\\_");
            }
            '~' if c.get(k + 1) == Some(&'~') => out.push_str("\\~"),
            '!' if c.get(k + 1) == Some(&'[') => out.push_str("\\!"),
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
    if line_start {
        let t = out.trim_start();
        let lead = out.len() - t.len();
        if starts_block(t) {
            let digits = t.chars().take_while(char::is_ascii_digit).count();
            let at = lead + digits;
            out.insert(at, '\\');
        }
    }
    out
}

/// Whether text at the start of a line would start a heading, a list, a quote, a table
/// or a rule.
fn starts_block(t: &str) -> bool {
    t.starts_with('#')
        || t.starts_with('>')
        || t.starts_with('+')
        || t.starts_with("- ")
        || t == "-"
        || list_marker(t).is_some_and(|(m, _)| m.ordered())
        || (t.chars().take_while(char::is_ascii_digit).count() > 0
            && (t.trim_start_matches(|c: char| c.is_ascii_digit()) == "."
                || t.trim_start_matches(|c: char| c.is_ascii_digit()) == ")"))
        || t.starts_with('|')
        || t.starts_with("---")
}

/// Runs written as Markdown, one line.
pub fn write_inline(runs: &[Inline]) -> String {
    let runs = merge(runs.to_vec());
    let mut out = String::new();
    let (mut bold, mut italic) = (false, false);
    let close = |out: &mut String, bold: &mut bool, italic: &mut bool, b: bool, i: bool| {
        // Markers never touch a space on their inner side.
        let trimmed = out.trim_end_matches(' ').len();
        let spaces = out[trimmed..].to_string();
        out.truncate(trimmed);
        if *italic && !i {
            out.push('*');
            *italic = false;
        }
        if *bold && !b {
            if *italic {
                out.push('*');
                *italic = false;
            }
            out.push_str("**");
            *bold = false;
        }
        out.push_str(&spaces);
    };
    for (k, r) in runs.iter().enumerate() {
        let (b, i) = match r {
            Inline::Text { bold, italic, .. } => (*bold, *italic),
            _ => (false, false),
        };
        close(&mut out, &mut bold, &mut italic, b, i);
        match r {
            Inline::Text { text, .. } => {
                let lead = text.len() - text.trim_start().len();
                let body = text.trim_start();
                out.push_str(&text[..lead]);
                if body.is_empty() {
                    continue;
                }
                if b && !bold {
                    out.push_str("**");
                    bold = true;
                }
                if i && !italic {
                    out.push('*');
                    italic = true;
                }
                let at_start = out.trim().is_empty();
                let mut t = escape_text(body, at_start);
                if matches!(runs.get(k + 1), Some(Inline::Link { .. })) && t.ends_with('!') {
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
                out.push_str(&format!("[{}]({href})", escape_text(text, false)));
            }
            Inline::Ref(src) => out.push_str(src),
            Inline::NewRef(id) => out.push_str(&format!("<tyr-ref target=\"{id}\"/>")),
        }
    }
    close(&mut out, &mut bold, &mut italic, false, false);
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
    Quote(Vec<Inline>),
    /// A source block (an atom, or code the editor made), as written.
    Source(String),
}

/// A block as Markdown, following `like` (the block it came from, if any): its list
/// marker and the width its lines were wrapped at.
pub fn write_block(e: &Edited, like: Option<&str>) -> String {
    let width = like.and_then(wrap_width);
    let wrap = |s: String, first: &str, rest: &str| match width {
        Some(w) => wrapped(&s, w, first, rest),
        None => format!("{first}{s}"),
    };
    match e {
        Edited::Paragraph(r) => match like.filter(|l| l.lines().count() > 1) {
            Some(l) => kept_breaks(&write_inline(r), l, false, width),
            None => wrap(write_inline(r), "", ""),
        },
        Edited::Heading(n, r) => format!("{} {}", "#".repeat(*n as usize), write_inline(r)),
        Edited::Quote(r) => match like.filter(|l| l.lines().count() > 1) {
            Some(l) => kept_breaks(&write_inline(r), l, true, width),
            None => wrap(write_inline(r), "> ", "> "),
        },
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
            let mut out = Vec::new();
            for it in items {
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
                out.push(wrap(write_inline(&it.runs), &first, &rest));
            }
            out.join("\n")
        }
        Edited::Source(s) => s.clone(),
    }
}

/// The width a block's lines were wrapped at: its longest line, when it has several
/// lines and they are long.
fn wrap_width(src: &str) -> Option<usize> {
    let lines: Vec<&str> = src.lines().collect();
    let w = lines.iter().map(|l| l.chars().count()).max()?;
    (lines.len() > 1 && w >= 60).then_some(w)
}

/// Markdown text wrapped at `w` columns between words, never inside code, a link or a
/// reference.
fn wrapped(s: &str, w: usize, first: &str, rest: &str) -> String {
    let words = words(s);
    lay(&words, &vec![false; words.len()], Some(w), first, rest)
}

/// An edited paragraph or quote written with the line breaks of the text it came from:
/// a break before a word that kept its place stays (the words matched as their longest
/// common sequence), and only a line grown past the width the text was wrapped at is
/// wrapped. A text with lines of a sentence each keeps them so.
fn kept_breaks(s: &str, like: &str, quote: bool, width: Option<usize>) -> String {
    let (first, rest) = if quote { ("> ", "> ") } else { ("", "") };
    let new = words(s);
    let mut old: Vec<(String, bool)> = Vec::new();
    for (n, l) in like.lines().enumerate() {
        let l = if quote {
            let t = l.trim_start().strip_prefix('>').unwrap_or(l);
            t.strip_prefix(' ').unwrap_or(t)
        } else {
            l
        };
        for (k, w) in words(l.trim()).into_iter().enumerate() {
            old.push((w, n > 0 && k == 0));
        }
    }
    // Too long to compare word by word: wrapped as before.
    if old.len() * new.len() > 250_000 {
        return match width {
            Some(w) => wrapped(s, w, first, rest),
            None => format!("{first}{s}"),
        };
    }
    // An escape tyr wrote at a line's start is no change of the word.
    let key = |w: &str| w.trim_start_matches('\\').to_string();
    let (n, m) = (old.len(), new.len());
    let mut len = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            len[i][j] = if key(&old[i].0) == key(&new[j]) {
                len[i + 1][j + 1] + 1
            } else {
                len[i + 1][j].max(len[i][j + 1])
            };
        }
    }
    let mut breaks = vec![false; m];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if key(&old[i].0) == key(&new[j]) {
            breaks[j] = old[i].1;
            i += 1;
            j += 1;
        } else if len[i + 1][j] >= len[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    lay(&new, &breaks, width, first, rest)
}

/// Markdown text as words: split at spaces outside `…`, […](…) and references.
fn words(s: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    let mut cur = String::new();
    let (mut code, mut link, mut tag) = (false, 0i32, false);
    let c: Vec<char> = s.chars().collect();
    let mut k = 0;
    while k < c.len() {
        let ch = c[k];
        if ch == '\\' && k + 1 < c.len() {
            cur.push(ch);
            cur.push(c[k + 1]);
            k += 2;
            continue;
        }
        match ch {
            '`' => code = !code,
            '[' if !code => link += 1,
            ')' if !code && link > 0 => link -= 1,
            '<' if !code && c[k..].iter().collect::<String>().starts_with("<tyr-ref") => tag = true,
            '>' if tag && (cur.ends_with("</tyr-ref") || cur.ends_with('/')) => tag = false,
            ' ' if !code && link == 0 && !tag => {
                if !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
                k += 1;
                continue;
            }
            _ => {}
        }
        cur.push(ch);
        k += 1;
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

/// Words laid out in lines: a new line where `breaks` says and before a word that would
/// pass the width.
fn lay(words: &[String], breaks: &[bool], w: Option<usize>, first: &str, rest: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut line = first.to_string();
    let mut empty = true;
    for (j, word) in words.iter().enumerate() {
        let word = word.clone();
        let past = w.is_some_and(|w| line.chars().count() + 1 + word.chars().count() > w);
        if !empty && (breaks[j] || past) {
            lines.push(std::mem::replace(&mut line, rest.to_string()));
            empty = true;
        }
        if !empty {
            line.push(' ');
        }
        // A word that would start a block at the start of a line is escaped.
        let word = if empty && !lines.is_empty() && starts_block(&word) {
            let digits = word.chars().take_while(char::is_ascii_digit).count();
            format!("{}\\{}", &word[..digits], &word[digits..])
        } else {
            word
        };
        line.push_str(&word);
        empty = false;
    }
    lines.push(line);
    lines.join("\n")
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
    let Some(content) = content(b) else {
        return false;
    };
    match (b.kind, e) {
        (Kind::Paragraph, Edited::Paragraph(r)) | (Kind::Quote, Edited::Quote(r)) => {
            norm(&content[0]) == norm(r)
        }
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

#[cfg(test)]
mod tests {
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
            "***both***",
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
        assert_eq!(
            write_block(&edited, Some(src)),
            "- a\n  - b\n    1. c more\n    2. d\n- e"
        );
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
        let q = Edited::Quote(vec![t("Quoted text, line one. And line two.")]);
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

    /// <tyr-item id="7c100feb-5d60-4abb-a9f9-5992672c8701" type="unittest">
    /// Every Markdown file of the repository and its examples splits into blocks that give
    /// it back byte for byte, and each block offered as rich text writes back what it
    /// says: its text read back, written and read again is the same.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_document_round_trips() {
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
        assert!(files.len() > 20, "{}", files.len());
        let mut rich = 0;
        for f in files {
            // The cases of files that are not UTF-8 (validation/cases/not-utf8) are no text.
            let Ok(text) = std::fs::read_to_string(&f) else {
                continue;
            };
            let (bs, tail) = blocks(&text);
            let back: String = bs
                .iter()
                .map(|b| format!("{}{}", b.gap, b.src))
                .collect::<String>()
                + &tail;
            assert_eq!(back, text, "{}", f.display());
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
                        f.display(),
                        b.src
                    );
                }
                for runs in content(b).unwrap() {
                    let md = write_inline(&runs);
                    assert_eq!(
                        inline(&md).map(|r| norm(&r)),
                        Some(norm(&runs)),
                        "{}: {}",
                        f.display(),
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
            (Kind::Quote, Some(c)) => Edited::Quote(c[0].clone()),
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
}
