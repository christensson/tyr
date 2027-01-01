//! The links and pictures written in a Markdown text, one reading for the check of links that
//! lead nowhere, for what a change of headings breaks (`api/chapter/links.rs`) and for the
//! browser: `[a](b)`, `[a][b]` with its definition, `<a href>`, `<img src>` and `srcset`. None
//! in code, in a comment, in a formula or in front matter; tyr's own tags are none of them.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::{
    BlockKind, Marks, block_from, column, entry_marker, fence, front_matter_lines, heading,
    html_comment, math_block, rule,
};

/// How a link is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// `[label](address)`.
    Inline,
    /// `[label]: address`; `used` when the text has a link of that label.
    Definition { used: bool },
    /// `href="address"`, `src="address"` or an address of `srcset="…"`.
    Html,
}

/// A link or picture as it is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// Where it starts: its `[`, its picture's `!`, or its HTML tag; line and column 1-based,
    /// the column in characters.
    pub line: usize,
    pub col: usize,
    pub start: usize,
    /// Where its address stands in the text, `<` and `>` around it too.
    pub at: Range<usize>,
    /// The address as it opens: without `<` and `>`, escapes and entities as their characters.
    pub address: String,
    pub kind: LinkKind,
    /// A picture, or a definition that only pictures use.
    pub picture: bool,
}

/// `text` with tyr's own references, lists and tables blanked, whose links tyr keeps itself,
/// and its other tags; every byte left stands where it stood.
pub(crate) fn without_own(text: &str) -> std::borrow::Cow<'_, str> {
    static TAG: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"</?tyr-[a-z-]+\b(?:[^>"']|"[^"]*"|'[^']*')*>"#).expect("valid regex")
    });
    if !text.contains("<tyr-") && !text.contains("</tyr-") {
        return text.into();
    }
    let mut out = text.to_string();
    for tag in ["ref", "list", "query", "table"] {
        let (open, close) = (format!("<tyr-{tag}"), format!("</tyr-{tag}>"));
        let mut from = 0;
        while let Some(at) = out[from..].find(&open).map(|p| p + from) {
            from = at + open.len();
            let Some(end) = out[from..].find(&close).map(|p| p + from) else {
                break;
            };
            // Those before the last one that starts before this end close themselves.
            let at = out[from..end].rfind(&open).map_or(at, |p| p + from);
            blank(&mut out, at..end);
            from = end;
        }
    }
    let tags: Vec<Range<usize>> = TAG.find_iter(&out).map(|m| m.range()).collect();
    for t in tags {
        blank(&mut out, t);
    }
    out.into()
}

/// Spaces in the place of `range`, as many bytes, its line ends kept. Where text follows on the
/// line, a character without a width comes first: spaces alone would make the line code.
fn blank(text: &mut String, range: Range<usize>) {
    let after = text[range.end..].lines().next().unwrap_or_default();
    let mark = if after.trim().is_empty() {
        ""
    } else {
        "\u{200b}"
    };
    let last = text[range.clone()].rfind('\n').map_or(0, |p| p + 1);
    let mut out: Vec<u8> = (text[range.clone()].bytes())
        .map(|b| if matches!(b, b'\n' | b'\r') { b } else { b' ' })
        .collect();
    if let Some(at) = out.get_mut(last..last + mark.len()) {
        at.copy_from_slice(mark.as_bytes());
    }
    let out = String::from_utf8(out).expect("spaces and one character");
    text.replace_range(range, &out);
}

/// A piece of a text that Markdown reads by itself (a paragraph, a list entry, a table's cell),
/// with what stands in it only for its container blanked, such as a quote's `>`.
pub(super) struct Piece {
    /// Where it starts in the text.
    pub at: usize,
    pub text: String,
    /// HTML up to a blank line, in which Markdown is not read.
    pub raw: bool,
    /// It is in a list or a quote.
    pub nested: bool,
    /// A paragraph can start here, and so a definition.
    pub opens: bool,
    /// A `$$` block, a formula's source.
    pub math: bool,
}

/// Whether the HTML that starts with `line` holds no Markdown up to the next blank line: a tag
/// of a block, or one alone in its line. `<b>x</b> [a](b)` is text.
fn raw_html(line: &str) -> bool {
    const BLOCKS: &[&str] = &[
        "address",
        "article",
        "aside",
        "base",
        "basefont",
        "blockquote",
        "body",
        "caption",
        "center",
        "col",
        "colgroup",
        "dd",
        "details",
        "dialog",
        "dir",
        "div",
        "dl",
        "dt",
        "fieldset",
        "figcaption",
        "figure",
        "footer",
        "form",
        "frame",
        "frameset",
        "h1",
        "h2",
        "h3",
        "h4",
        "h5",
        "h6",
        "head",
        "header",
        "hr",
        "html",
        "iframe",
        "legend",
        "li",
        "link",
        "main",
        "menu",
        "menuitem",
        "nav",
        "noframes",
        "ol",
        "optgroup",
        "option",
        "p",
        "param",
        "pre",
        "script",
        "search",
        "section",
        "style",
        "summary",
        "table",
        "tbody",
        "td",
        "textarea",
        "tfoot",
        "th",
        "thead",
        "title",
        "tr",
        "track",
        "ul",
    ];
    let t = line.trim();
    let Some(rest) = t.strip_prefix('<') else {
        return false;
    };
    if rest.starts_with(['!', '?']) {
        return true;
    }
    let name = rest.trim_start_matches('/');
    let end = (name.find(|c: char| !c.is_ascii_alphanumeric())).unwrap_or(name.len());
    BLOCKS.contains(&name[..end].to_ascii_lowercase().as_str())
        || end > 0 && t.find('>') == Some(t.len() - 1)
}

/// The pieces of `text` that are read for links and anchors, in order: nothing in code, in
/// front matter or in a `$$` block.
pub(super) fn pieces(text: &str) -> Vec<Piece> {
    let mut out = pieces_from(text, front_matter_lines(text));
    out.retain(|p| !p.math);
    out
}

/// The pieces of `text` from line `k` on, in order: every line that is not code, a rule or in
/// a comment that starts a line. Comments within a piece are left to its reader.
pub(super) fn pieces_from(text: &str, mut k: usize) -> Vec<Piece> {
    let lines: Vec<&str> = text.lines().collect();
    let mut starts = Vec::with_capacity(lines.len() + 1);
    let mut at = 0;
    for l in text.split_inclusive('\n') {
        starts.push(at);
        at += l.len();
    }
    starts.push(text.len());
    let mut out: Vec<Piece> = Vec::new();
    // Below a footnote, whose text goes on as far in as code would stand.
    let mut note = false;
    loop {
        k += (lines[k.min(lines.len())..].iter())
            .take_while(|l| l.trim().is_empty())
            .count();
        if lines.get(k).is_some_and(|l| html_comment(l)) {
            k = comment(&lines, &starts, k, &mut out);
            continue;
        }
        let Some(b) = block_from(&lines, k) else {
            return out;
        };
        let (mut from, end) = (b.lines.start, b.lines.end);
        #[cfg(test)]
        crate::growth::step_by(end - from);
        k = end;
        let piece = |lines: Range<usize>, raw: bool, opens: bool| Piece {
            at: starts[lines.start],
            text: text[starts[lines.start]..starts[lines.end]].to_string(),
            raw,
            nested: false,
            opens,
            math: false,
        };
        let in_note = note && b.kind == BlockKind::Code && column(lines[from]) >= 4;
        note = in_note
            || b.kind == BlockKind::Paragraph
                && (lines[from..end].iter()).any(|l| super::footnotes::footnote(l).is_some());
        match b.kind {
            BlockKind::Code if in_note => {
                nested(text, &lines, &starts, b.lines, 4, &mut out);
                continue;
            }
            BlockKind::Code | BlockKind::FrontMatter | BlockKind::Rule => continue,
            BlockKind::List | BlockKind::Quote => {
                if nested(text, &lines, &starts, b.lines, 0, &mut out) {
                    k = comment_ends(&lines, &starts, end, &mut out);
                }
                continue;
            }
            BlockKind::Html if raw_html(lines[from]) => {
                // It goes on to a blank line, but a comment open there goes on after that.
                let mut open = None;
                for (k, line) in (from..end).zip(&lines[from..end]) {
                    if open.is_none() && html_comment(line) {
                        open = Some(k);
                    }
                    open = open.filter(|_| !line.contains("-->"));
                }
                k = open.unwrap_or(end);
                out.push(piece(from..k, true, false));
                continue;
            }
            _ => {}
        }
        // Text, which a comment that starts a line parts.
        while from < end {
            let to = (from + 1..end)
                .find(|&k| html_comment(lines[k]))
                .unwrap_or(end);
            match b.kind {
                BlockKind::Heading(_) => out.push(piece(from..to, false, false)),
                BlockKind::Table => {
                    (from..to).for_each(|k| cells(text, starts[k], lines[k], &mut out))
                }
                _ => {
                    if let Some((_, after)) = math_block(&lines[..to], from) {
                        let mut math = piece(from..after, true, false);
                        math.math = true;
                        out.push(math);
                        from = after;
                        if from < to {
                            continue;
                        }
                    } else {
                        out.push(piece(from..to, false, true));
                    }
                }
            }
            from = to;
            while from < end && html_comment(lines[from]) {
                from = comment(&lines, &starts, from, &mut out);
                // Far in below it is code.
                from += (lines[from.min(end)..end].iter())
                    .take_while(|l| column(l) >= 4)
                    .count();
            }
        }
        k = from.max(end);
    }
}

/// The cells of a table's row, `line`, which starts at byte `at`.
fn cells(text: &str, at: usize, line: &str, out: &mut Vec<Piece>) {
    let mut from = at;
    let ends = line.match_indices('|').map(|(p, _)| at + p);
    let ends = ends.filter(|end| !text[..*end].ends_with('\\'));
    for end in ends.chain([at + line.len()]) {
        out.push(Piece {
            at: from,
            text: text[from..end].to_string(),
            raw: false,
            nested: false,
            opens: false,
            math: false,
        });
        from = (end + 1).min(text.len());
    }
}

/// Past the comment that starts line `k`, to the line after the one that ends it, whatever is
/// between. A line that holds all of it is a piece, for what follows it there.
fn comment(lines: &[&str], starts: &[usize], k: usize, out: &mut Vec<Piece>) -> usize {
    if !lines[k].contains("-->") {
        return comment_ends(lines, starts, k + 1, out);
    }
    out.push(Piece {
        at: starts[k],
        text: lines[k].to_string(),
        raw: true,
        nested: false,
        opens: false,
        math: false,
    });
    k + 1
}

/// Past the end of a comment that is open on line `k`: what stands after it there is a piece.
fn comment_ends(lines: &[&str], starts: &[usize], k: usize, out: &mut Vec<Piece>) -> usize {
    let end = (k..lines.len()).find(|&k| {
        #[cfg(test)]
        crate::growth::step();
        lines[k].contains("-->")
    });
    out.extend(end.and_then(|end| after_comment(lines, starts, end)));
    end.map_or(lines.len(), |k| k + 1)
}

/// What stands on line `k` after the end of the comment that ends there, if anything.
fn after_comment(lines: &[&str], starts: &[usize], k: usize) -> Option<Piece> {
    let from = lines[k].find("-->")? + 3;
    let rest = &lines[k][from..];
    (!rest.trim().is_empty()).then(|| Piece {
        at: starts[k] + from,
        text: rest.to_string(),
        raw: true,
        nested: true,
        opens: false,
        math: false,
    })
}

/// Where the text of `line` starts after the marks of the quotes it is in, `most` of them, and
/// how many those are.
fn past_quotes(line: &str, most: usize) -> (usize, usize) {
    let (mut from, mut n) = (0, 0);
    // Further in within a quote it is code.
    while n < most
        && line[from..].trim_start().starts_with('>')
        && (from == 0 || column(&line[from..]) < 4)
    {
        from += line[from..].len() - line[from..].trim_start().len() + 1;
        // With the space after it.
        from += usize::from(line[from..].starts_with(' '));
        n += 1;
    }
    (from, n)
}

/// Code or a comment in a list or quote, open until it ends or the list entry or quote does.
struct Open {
    /// The mark of a fence and how many; `None` for a comment.
    fence: Option<(char, usize)>,
    /// How many quotes it is in: more `>` than these are its own text.
    quotes: usize,
    /// How far in a line of the same list entry stands.
    inner: usize,
    /// It is a comment below the list or quote, which only `-->` ends.
    below: bool,
}

/// The pieces of a list, a quote or a footnote's further text, which may hold any other block and
/// stands `far_in`, and whether a comment that is
/// below it, not in it, goes on after its last line.
fn nested(
    text: &str,
    lines: &[&str],
    starts: &[usize],
    block: Range<usize>,
    far_in: usize,
    out: &mut Vec<Piece>,
) -> bool {
    let quote = past_quotes(lines[block.start], 1).1 > 0;
    let mut open: Option<Open> = None;
    // How far in the text of the last list entry stands, in the text itself and in each quote
    // around a line, one in the other; and whether a blank line or code
    // stands above, after which a line far enough in is code.
    let mut inners = vec![far_in];
    let mut gap = true;
    let mut piece: Option<Piece> = None;
    for k in block {
        #[cfg(test)]
        crate::growth::step();
        let line = lines[k];
        if let Some(o) = &open {
            let (from, quotes) = past_quotes(line, o.quotes);
            let rest = &line[from..];
            let t = rest.trim_start();
            let closes = o.fence.is_some_and(|(c, n)| {
                fence(t).is_some_and(|(c2, n2, words)| c2 == c && n2 >= n && words.is_empty())
            });
            let left = quotes < o.quotes || !closes && !t.is_empty() && column(rest) < o.inner;
            if !left {
                if closes {
                    open = None;
                } else if o.fence.is_none() && t.contains("-->") {
                    open = None;
                    out.extend(after_comment(lines, starts, k));
                }
                gap = true;
                continue;
            }
            open = None;
            gap = true;
        }
        // Past the marks of quotes and list entries, which the line may start with.
        let mut from = 0;
        let (mut marker, mut quotes) = (false, 0);
        loop {
            let rest = &line[from..];
            let (past, more) = past_quotes(rest, usize::MAX);
            let inner = inners[quotes];
            let code = match marker {
                true => column(rest) >= 4,
                false => (gap || quotes > 0) && column(rest) >= inner + 4,
            };
            let lead = rest.len() - rest.trim_start().len();
            if past > 0 && !code {
                from += past;
                quotes += more;
                inners.resize(inners.len().max(quotes + 1), 0);
            } else if let Some(w) = entry_marker(rest.trim_start())
                && (column(rest) < inner + 4 || !gap)
                && !(marker && column(rest) >= 4)
            {
                from = (from + lead + w).min(line.len());
                while !line.is_char_boundary(from) {
                    from -= 1;
                }
                inners.truncate(quotes + 1);
                // From the entry this one starts in, on the same line.
                inners[quotes] = column(rest) + w + if marker { inner } else { 0 };
                marker = true;
            } else {
                break;
            }
        }
        let rest = &line[from..];
        let t = rest.trim_start();
        // Else a line that goes on a paragraph may leave out the marks of its quotes.
        if t.is_empty() || gap {
            inners.truncate(quotes + 1);
        }
        let inner = inners[quotes];
        if t.is_empty() {
            out.extend(piece.take());
            gap = true;
            continue;
        }
        let lead = column(rest);
        // What a fence or comment here is in.
        let need = if marker || lead >= inner { inner } else { 0 };
        let within = move |fence| Open {
            fence,
            below: false,
            quotes,
            inner: need,
        };
        let code = if marker {
            lead >= 4
        } else {
            gap && lead >= inner + 4
        };
        if let Some((c, n, _)) = fence(t).filter(|_| !code) {
            out.extend(piece.take());
            open = Some(within(Some((c, n))));
            continue;
        }
        if code {
            out.extend(piece.take());
            gap = true;
            continue;
        }
        if t.starts_with("<!--") && (marker || lead < inner + 4) {
            out.extend(piece.take());
            let below = !marker && quotes == 0 && (quote || lead < 2);
            if below {
                inners[0] = 0;
            }
            match t.contains("-->") {
                true => out.push(Piece {
                    at: starts[k],
                    text: " ".repeat(from) + &text[starts[k] + from..starts[k + 1]],
                    raw: true,
                    nested: true,
                    opens: false,
                    math: false,
                }),
                false => {
                    open = Some(Open {
                        below,
                        ..within(None)
                    })
                }
            }
            gap = true;
            continue;
        }
        if gap && !marker && lead < inner {
            // Back in the entry around the last one, or its own code would be read as text.
            inners[quotes] = lead;
        }
        // A piece starts with a marker, below a blank line, at a heading and at a row.
        if marker || t.starts_with(['#', '|']) {
            out.extend(piece.take());
        }
        let end = starts[k + 1];
        match &mut piece {
            Some(p) => {
                p.text.push_str(&" ".repeat(from));
                p.text.push_str(&text[starts[k] + from..end]);
            }
            None => {
                piece = Some(Piece {
                    at: starts[k],
                    text: " ".repeat(from) + &text[starts[k] + from..end],
                    raw: raw_html(t),
                    nested: true,
                    opens: true,
                    math: false,
                })
            }
        }
        if t.starts_with(['#', '|']) {
            out.extend(piece.take());
        }
        gap = heading(t).is_some() || rule(t);
    }
    out.extend(piece);
    open.is_some_and(|o| o.below)
}

/// `text` with its code spans blanked, every other byte where it stood.
pub(super) fn without_code(text: &str) -> std::borrow::Cow<'_, str> {
    if !text.contains('`') {
        return text.into();
    }
    let (marks, mut out, mut i) = (Marks::of(text), text.to_string(), 0);
    while let Some(k) = text[i..].find('`').map(|k| i + k) {
        i = match marks.code_len(k) {
            Some(n) => {
                blank(&mut out, k..k + n);
                k + n
            }
            None => k + text[k..].bytes().take_while(|b| *b == b'`').count(),
        };
    }
    out.into()
}

/// A tag of HTML at the start of a text: its name and its attributes.
static TAG: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r#"\A<([a-zA-Z][a-zA-Z0-9-]*)((?:\s+[^\s<>"'=/]+(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s"'=<>`]+))?)*)\s*/?>"#,
    )
    .expect("valid regex")
});
static ATTRIBUTE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r#"([^\s<>"'=/]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))"#)
        .expect("valid regex")
});

/// A tag of HTML at byte `i` of `text`: its name, its length, and each attribute with where
/// its value stands.
pub(super) fn html_tag(text: &str, i: usize) -> Option<Tag<'_>> {
    // No tag of a text is longer, and many `<` without an end cost no more than one.
    let mut end = text.len().min(i + 4096);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    let rest = &text[i..end];
    if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let tag = TAG.captures(rest)?;
    let inner = tag.get(2).expect("a group that always matches");
    let attributes = (ATTRIBUTE.captures_iter(inner.as_str()))
        .filter_map(|a| {
            let value = a.get(2).or(a.get(3)).or(a.get(4))?;
            let from = i + inner.start();
            Some((a.get(1)?.as_str(), from + value.start()..from + value.end()))
        })
        .collect();
    Some(Tag {
        name: tag.get(1).expect("a group that always matches").as_str(),
        len: tag.get(0).expect("the match").len(),
        attributes,
    })
}

pub(super) struct Tag<'a> {
    pub name: &'a str,
    pub len: usize,
    pub attributes: Vec<(&'a str, Range<usize>)>,
}

/// The definition a line starts with, `[label]: address "title"`: its label and where its
/// address stands. A footnote's is none.
pub(super) fn definition(line: &str) -> Option<(&str, Range<usize>)> {
    static DEFINITION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r#"\A\s*\[((?:[^\[\]\\]|\\.)+)\]:\s*(<[^<>]*>|[^\s<]\S*)(?:\s+(?:"[^"]*"|'[^']*'|\([^()]*\)))?\s*\z"#,
        )
        .expect("valid regex")
    });
    let c = DEFINITION.captures(line)?;
    let label = c.get(1)?.as_str();
    (!label.starts_with('^') && !label.trim().is_empty())
        .then(|| Some((label, c.get(2)?.range())))
        .flatten()
}

/// A label as it is compared: without case, a run of spaces as one.
fn label_key(label: &str) -> String {
    let words: Vec<&str> = label.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// Where the address stands in what follows a link's `(` up to its `)`; `None` where more
/// than a title follows it: `(Commit message rules)` is text, no address.
fn address_in(inside: &str) -> Option<Range<usize>> {
    let from = inside.len() - inside.trim_start().len();
    let t = inside[from..].trim_end();
    if t.starts_with('<') {
        let end = t
            .char_indices()
            .skip(1)
            .find(|(k, c)| *c == '>' && !t[..*k].ends_with('\\'))?;
        return Some(from..from + end.0 + 1);
    }
    let Some(end) = t.find(char::is_whitespace) else {
        return Some(from..from + t.len());
    };
    let title = t[end..].trim_start();
    let titled = [('"', '"'), ('\'', '\''), ('(', ')')]
        .iter()
        .any(|(a, b)| title.len() > 1 && title.starts_with(*a) && title.ends_with(*b));
    titled.then_some(from..from + end)
}

/// The address `written` opens: without angle brackets, a character after a backslash and an
/// entity as themselves.
fn opened(written: &str) -> String {
    let t = (written.strip_prefix('<').and_then(|t| t.strip_suffix('>'))).unwrap_or(written);
    entities(&super::inline::unescaped(t))
}

/// The names of the characters from U+00C0 to U+00FF.
#[rustfmt::skip]
const LETTERS: [&str; 64] = [
    "Agrave", "Aacute", "Acirc", "Atilde", "Auml", "Aring", "AElig", "Ccedil",
    "Egrave", "Eacute", "Ecirc", "Euml", "Igrave", "Iacute", "Icirc", "Iuml",
    "ETH", "Ntilde", "Ograve", "Oacute", "Ocirc", "Otilde", "Ouml", "times",
    "Oslash", "Ugrave", "Uacute", "Ucirc", "Uuml", "Yacute", "THORN", "szlig",
    "agrave", "aacute", "acirc", "atilde", "auml", "aring", "aelig", "ccedil",
    "egrave", "eacute", "ecirc", "euml", "igrave", "iacute", "icirc", "iuml",
    "eth", "ntilde", "ograve", "oacute", "ocirc", "otilde", "ouml", "divide",
    "oslash", "ugrave", "uacute", "ucirc", "uuml", "yacute", "thorn", "yuml",
];

/// `s` with its entities as their characters: the letters of western Europe and those an address
/// holds by name, and numbers.
pub(super) fn entities(s: &str) -> String {
    static NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"&#(?:[xX]([0-9a-fA-F]{1,6})|([0-9]{1,7}));").expect("valid regex")
    });
    if !s.contains('&') {
        return s.to_string();
    }
    static LETTER: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r"&([a-zA-Z]+);").expect("valid regex"));
    let s = LETTER.replace_all(s, |c: &regex::Captures| {
        let k = LETTERS.iter().position(|n| *n == &c[1]);
        k.and_then(|k| char::from_u32(0xc0 + k as u32))
            .map_or_else(|| c[0].to_string(), |l| l.to_string())
    });
    let s = NUMBER.replace_all(&s, |c: &regex::Captures| {
        let n = match (c.get(1), c.get(2)) {
            (Some(h), _) => u32::from_str_radix(h.as_str(), 16).ok(),
            (_, Some(d)) => d.as_str().parse().ok(),
            _ => None,
        };
        n.and_then(char::from_u32).unwrap_or('\u{fffd}').to_string()
    });
    crate::parse::decode_entities(&s)
}

/// The links and pictures of a Markdown text, in order.
pub fn written(text: &str) -> Vec<Written> {
    of_pieces(text, &pieces(text))
}

/// The links in `pieces`, with the lines and columns they have in `text`.
pub(super) fn of_pieces(text: &str, pieces: &[Piece]) -> Vec<Written> {
    let mut found = Found {
        out: Vec::new(),
        uses: HashMap::new(),
    };
    for p in pieces {
        found.read(p);
    }
    let Found { mut out, uses } = found;
    // The first definition of a label counts.
    let mut defined = HashSet::new();
    let mut links: Vec<Written> = (out.drain(..))
        .map(|(mut w, label)| {
            if let Some(key) = label {
                let by = uses.get(&key).filter(|_| defined.insert(key.clone()));
                w.kind = LinkKind::Definition { used: by.is_some() };
                w.picture = by.is_some_and(|text| !text);
            }
            w
        })
        .collect();
    crate::sort::by_key(&mut links, |w| w.start);
    // Lines and columns in one pass over the text.
    let mut line = 1;
    let mut start = text.len() - text.trim_start_matches('\u{feff}').len();
    let mut seen = 0;
    for w in &mut links {
        for (k, _) in text[seen..w.start].match_indices('\n') {
            line += 1;
            start = seen + k + 1;
        }
        seen = w.start;
        w.line = line;
        w.col = text[start..w.start].chars().count() + 1;
    }
    links
}

/// What the pieces hold: links, those of a definition with its label, and the labels links and
/// pictures use, `true` where a link does.
struct Found {
    out: Vec<(Written, Option<String>)>,
    uses: HashMap<String, bool>,
}

impl Found {
    fn push(&mut self, p: &Piece, (start, at): (usize, Range<usize>), kind: LinkKind, pic: bool) {
        let w = Written {
            line: 0,
            col: 0,
            start: p.at + start,
            address: opened(&p.text[at.clone()]),
            at: p.at + at.start..p.at + at.end,
            kind,
            picture: pic,
        };
        self.out.push((w, None));
    }

    fn read(&mut self, p: &Piece) {
        let text = p.text.as_str();
        let mut i = 0;
        // Definitions stand first in a paragraph, a line each.
        let line = |i: usize| text[i..].find('\n').map_or(text.len(), |e| i + e + 1);
        let opens = p.opens && !p.raw;
        while let Some((label, at)) = opens.then(|| definition(&text[i..line(i)])).flatten() {
            let end = line(i);
            let lead = text[i..end].len() - text[i..end].trim_start().len();
            let kind = LinkKind::Definition { used: false };
            self.push(p, (i + lead, i + at.start..i + at.end), kind, false);
            if let Some(last) = self.out.last_mut() {
                last.1 = Some(label_key(label));
            }
            i = end;
        }
        let marks = Marks::of(text);
        // The links whose label is being read: where the label ends, where the link does, its
        // number in `out`, and whether it is a picture.
        let mut open: Vec<(usize, usize, usize, bool)> = Vec::new();
        while i < text.len() {
            #[cfg(test)]
            crate::growth::step();
            if let Some(&(close, end, n, picture)) = open.last()
                && i >= close
            {
                open.pop();
                // A link holds no other: the outer one is text then.
                let holds = |(w, _): &(Written, Option<String>)| {
                    w.kind == LinkKind::Inline && !w.picture && w.start < p.at + close
                };
                if !picture && self.out[n + 1..].iter().any(holds) {
                    self.out.remove(n);
                } else {
                    i = end;
                }
                continue;
            }
            i += match text.as_bytes()[i] {
                b'\\' if !p.raw => 1 + text[i + 1..].chars().next().map_or(0, char::len_utf8),
                b'`' if !p.raw => marks
                    .code_len(i)
                    .unwrap_or_else(|| text[i..].bytes().take_while(|b| *b == b'`').count()),
                b'$' if !p.raw => marks.math_at(i).map_or(1, |m| m.len),
                b'<' if text[i..].starts_with("<!--") => {
                    text[i..].find("-->").map_or(text.len() - i, |e| e + 3)
                }
                b'<' => self.tag(p, i),
                b'[' if !p.raw => {
                    let picture = text[..i].ends_with('!') && !text[..i].ends_with("\\!");
                    let start = i - usize::from(picture);
                    match marks.link_at(i) {
                        Some(l) => {
                            let close = i + 1 + l.label.len();
                            let inside = &text[close + 2..i + l.len - 1];
                            if let Some(at) = address_in(inside) {
                                let at = close + 2 + at.start..close + 2 + at.end;
                                open.push((close, i + l.len, self.out.len(), picture));
                                self.push(p, (start, at), LinkKind::Inline, picture);
                            }
                        }
                        None => self.reference(&marks, text, i, picture),
                    }
                    1
                }
                _ => text[i..].chars().next().map_or(1, char::len_utf8),
            };
        }
    }

    /// The label that the `[` at byte `i` uses, where it starts no inline link.
    fn reference(&mut self, marks: &Marks, text: &str, i: usize, picture: bool) {
        // The second part of `[text][label]` was read with the first.
        let Some(close) = marks.bracket_end(i).filter(|_| !text[..i].ends_with(']')) else {
            return;
        };
        let second = (text[close + 1..].starts_with('['))
            .then(|| marks.bracket_end(close + 1))
            .flatten()
            .map(|end| &text[close + 2..end])
            .filter(|l| !l.trim().is_empty());
        let label = second.unwrap_or(&text[i + 1..close]);
        // A label is at most 999 characters: brackets in brackets cost no more than that.
        if label.len() < 1000 {
            *self.uses.entry(label_key(label)).or_default() |= !picture;
        }
    }

    /// The addresses in the HTML tag at byte `i`, and how far to go on.
    fn tag(&mut self, p: &Piece, i: usize) -> usize {
        let Some(tag) = html_tag(&p.text, i) else {
            return 1;
        };
        for (name, at) in &tag.attributes {
            let name = name.to_ascii_lowercase();
            let link = matches!(tag.name.to_ascii_lowercase().as_str(), "a" | "area");
            let picture = tag.name.eq_ignore_ascii_case("img");
            match name.as_str() {
                "href" if link => self.push(p, (i, at.clone()), LinkKind::Html, false),
                "src" => self.push(p, (i, at.clone()), LinkKind::Html, picture),
                "srcset" => {
                    let mut from = at.start;
                    for part in p.text[at.clone()].split(',') {
                        let lead = part.len() - part.trim_start().len();
                        let one = part.trim_start();
                        let one = &one[..one.find(char::is_whitespace).unwrap_or(one.len())];
                        if !one.is_empty() {
                            let one = from + lead..from + lead + one.len();
                            self.push(p, (i, one), LinkKind::Html, true);
                        }
                        from += part.len() + 1;
                    }
                }
                _ => {}
            }
        }
        // What a script holds is no HTML.
        let script = matches!(tag.name, "script" | "style");
        match script.then(|| p.text[i..].find(&format!("</{}", tag.name))) {
            Some(end) => end.unwrap_or(p.text.len() - i).max(tag.len),
            None => tag.len,
        }
    }
}

/// The addresses of the links and pictures of a Markdown text outside code and comments, as
/// they are written, with their 1-based lines: [`written`], and definitions no link uses.
pub fn links(text: &str) -> Vec<(usize, String)> {
    (written(text).into_iter())
        .map(|w| (w.line, text[w.at].to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="7e3d9a10-94c1-4b6f-8d25-5c8e1f0b6a47" type="unittest">
    /// The links and pictures of a text are found as Markdown and HTML write them, each with its
    /// line, column and address: by a label, around a picture, with a title, in a table, a list
    /// and a quote. Text in brackets before one in parentheses with more than an address is none,
    /// and nothing in code, a formula, a comment or tyr's own references is; what stands below
    /// one of these is read again.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_as_they_are_written() {
        let read = |t: &str| -> Vec<String> {
            (of_pieces(t, &pieces(&without_own(t))).into_iter())
                .map(|w| {
                    let kind = match (w.kind, w.picture) {
                        (LinkKind::Definition { used: false }, _) => "unused ",
                        (_, true) => "picture ",
                        _ => "",
                    };
                    format!("{}:{} {kind}{}", w.line, w.col, w.address)
                })
                .collect()
        };
        for (text, want) in [
            ("a [b](c.md 'T') d", &["1:3 c.md"][..]),
            ("[a](<b c.md>)", &["1:1 b c.md"]),
            ("[a](b\\_c.md#x&amp;y)", &["1:1 b_c.md#x&y"]),
            ("[a](b_(c).md)", &["1:1 b_(c).md"]),
            ("[![p](p.png)](x.md)", &["1:1 x.md", "1:2 picture p.png"]),
            (
                "[a][L] ![p][q]\n\n[l]: x.md\n[q]: <y z.png> \"T\"\n[r]: z.md",
                &["3:1 x.md", "4:1 picture y z.png", "5:1 unused z.md"],
            ),
            (
                "<a class=x href=\"x.md\">x</a> <img src='p.png'>",
                &["1:1 x.md", "1:30 picture p.png"],
            ),
            (
                "<div>\n<a href=\"x.md\">x</a> [n](o.md)\n</div>",
                &["2:1 x.md"],
            ),
            (
                "| a | b |\n|---|---|\n| [x](x.md) | `[n](o.md)` |",
                &["3:3 x.md"],
            ),
            ("- a\n  > [x](x.md)\n\n      [y](y.md)", &["2:5 x.md"]),
            (
                "- a\n\n  ```\n  [n](o.md)\n  ```\n- [x](x.md)",
                &["6:3 x.md"],
            ),
            ("fix[core](Commit message rules)", &[]),
            ("\\[a](b.md) `[a](b.md)` $[a](b.md)$", &[]),
            ("<!-- [a](b.md) -->\n\n<!--\n[a](b.md)\n-->", &[]),
            ("    [a](b.md)", &[]),
            (
                "<tyr-ref to=\"x\">[a](b.md)</tyr-ref> [c](d.md)",
                &["1:37 d.md"],
            ),
            ("[^1]: a.md", &[]),
            // Below a comment or a formula, and after code that ends with its list or quote.
            ("<!-- a -->\n[x](x.md)", &["2:1 x.md"]),
            ("$$a$$\n[x](x.md)", &["2:1 x.md"]),
            ("- ```\n  a\n[x](x.md)", &["3:1 x.md"]),
            ("> ```\n> a\n[x](x.md)", &["3:1 x.md"]),
            (
                "- a\n  <!-- b\n\n  [a](b.md) -->\n- [x](x.md)",
                &["5:3 x.md"],
            ),
        ] {
            assert_eq!(read(text), want, "{text}");
        }
    }
}
