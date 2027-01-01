//! What of a Markdown text is no prose, in which a word may become a reference.

use std::ops::Range;

use super::links::{Piece, definition, html_tag, pieces};
use super::{Marks, heading, setext_underline, without_own};

/// Elements of HTML whose content is code, or a link already.
const WHOLE: &[&str] = &[
    "a", "code", "kbd", "pre", "samp", "script", "style", "textarea",
];

/// An element at the start of a line that Markdown ends at an end tag, not at a blank line.
static RAW: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(
        r"(?ims)^(?:[ \t>*+-]|\d+[.)])*<(?:pre|script|style|textarea)(?:\s[^>]*)?>.*?</(?:pre|script|style|textarea)>",
    )
    .expect("valid regex")
});

/// Where `text` holds no prose: code of every kind (fenced, indented, in a line), front
/// matter, formulas, headings, links with their definitions and what else stands in brackets,
/// HTML, and the marks of quotes, lists and tables. tyr's own tags are no matter here: the text
/// of a reference may count as prose.
pub(crate) fn not_prose(text: &str) -> Vec<Range<usize>> {
    let read = without_own(text);
    let mut out = Vec::new();
    let mut from = 0;
    let mut pieces = pieces(&read);
    // `<pre>` and its like go on over blank lines, up to an end tag.
    for m in RAW.find_iter(&read) {
        let at = m.start() + m.as_str().find('<').unwrap_or_default();
        if (pieces.iter()).any(|p| p.raw && p.at <= at && at < p.at + p.text.len()) {
            out.push(at..m.end());
        }
    }
    pieces.retain(|p| !p.raw);
    crate::sort::by_key(&mut pieces, |p| p.at);
    for p in &pieces {
        if from < p.at {
            out.push(from..p.at);
        }
        from = from.max(p.at + p.text.len());
        in_piece(p, &mut out);
    }
    if from < text.len() {
        out.push(from..text.len());
    }
    out
}

/// What of the piece `p` is no prose, by its place in the text.
fn in_piece(p: &Piece, out: &mut Vec<Range<usize>>) {
    let text = p.text.as_str();
    let mut push = |r: Range<usize>| out.push(p.at + r.start..p.at + r.end);
    // Its headings, an underlined one with every line above the underline, and definitions.
    let (mut at, mut above, mut defines) = (0, None, p.opens);
    for line in text.split_inclusive('\n') {
        let end = at + line.len();
        defines = defines && definition(line).is_some();
        if defines || heading(line.trim_start()).is_some() {
            push(at..end);
            above = None;
        } else if let Some(start) = above
            && setext_underline(line.trim()).is_some()
        {
            push(start..end);
            above = None;
        } else {
            above = above.or((!line.trim().is_empty()).then_some(at));
        }
        at = end;
    }
    let marks = Marks::of(text);
    let mut i = 0;
    while i < text.len() {
        #[cfg(test)]
        crate::growth::step();
        let (len, prose) = match text.as_bytes()[i] {
            b'\\' => (
                1 + text[i + 1..].chars().next().map_or(0, char::len_utf8),
                true,
            ),
            b'`' => match marks.code_len(i) {
                Some(n) => (n, false),
                None => (text[i..].bytes().take_while(|b| *b == b'`').count(), true),
            },
            b'$' => marks.math_at(i).map_or((1, true), |m| (m.len, false)),
            b'<' if text[i..].starts_with("<!--") => {
                let end = text[i..].find("-->").map(|e| e + 3);
                (end.unwrap_or(text.len() - i), false)
            }
            b'<' => match html_tag(text, i) {
                None => (1, true),
                Some(tag) => {
                    let whole = WHOLE.iter().find(|n| tag.name.eq_ignore_ascii_case(n));
                    let close = whole.and_then(|n| {
                        let rest = &text[i + tag.len..];
                        let ends = |k: usize| {
                            let name = rest.get(k + 2..k + 2 + n.len());
                            let after = rest.as_bytes().get(k + 2 + n.len());
                            name.is_some_and(|name| name.eq_ignore_ascii_case(n))
                                && !after.is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'-')
                        };
                        let end = rest.match_indices("</").find(|(k, _)| ends(*k))?.0;
                        Some(tag.len + end)
                    });
                    (close.unwrap_or(tag.len), false)
                }
            },
            b'[' => match (marks.link_at(i), marks.bracket_end(i)) {
                (Some(l), _) => (l.len, false),
                // `[label]`, and `[label][other]` by its second part after it.
                (None, Some(close)) => (close + 1 - i, false),
                (None, None) => (1, true),
            },
            _ => (text[i..].chars().next().map_or(1, char::len_utf8), true),
        };
        if !prose {
            push(i..i + len);
        }
        i += len;
    }
}
