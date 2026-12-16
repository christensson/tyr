//! Find in what a view shows (Ctrl+F): the matches of a text in its lines, as drawn, and
//! the lines with the matches marked.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

/// The find prompt: what is looked for, and which match is the current one.
#[derive(Debug, Clone, Default)]
pub struct Find {
    pub query: String,
    pub current: usize,
}

/// A match: its line, and its first and last-but-one character there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hit {
    pub line: usize,
    pub start: usize,
    pub end: usize,
}

/// A character as compared: case left out.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// The text of a line as drawn.
pub fn text(l: &Line) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// Every match of `query` in `lines`, in order, ignoring case; none for an empty query.
pub fn hits(lines: &[Line], query: &str) -> Vec<Hit> {
    let q: Vec<char> = query.chars().map(fold).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (k, l) in lines.iter().enumerate() {
        let t: Vec<char> = text(l).chars().map(fold).collect();
        let mut i = 0;
        while i + q.len() <= t.len() {
            if t[i..i + q.len()] == q[..] {
                out.push(Hit {
                    line: k,
                    start: i,
                    end: i + q.len(),
                });
                i += q.len();
            } else {
                i += 1;
            }
        }
    }
    out
}

/// How a match is marked: reversed, the current one in the accent colour.
fn marked(base: Style, current: bool) -> Style {
    if current {
        base.fg(Color::Black)
            .bg(Color::Yellow)
            .add_modifier(Modifier::BOLD)
    } else {
        base.add_modifier(Modifier::REVERSED)
    }
}

/// `lines` with `hits` marked, `current` (an index into `hits`) standing out.
pub fn mark(
    mut lines: Vec<Line<'static>>,
    hits: &[Hit],
    current: Option<usize>,
) -> Vec<Line<'static>> {
    for (n, h) in hits.iter().enumerate() {
        let Some(l) = lines.get_mut(h.line) else {
            continue;
        };
        let mut spans = Vec::new();
        let mut at = 0;
        for s in std::mem::take(&mut l.spans) {
            let chars: Vec<char> = s.content.chars().collect();
            let (from, to) = (at, at + chars.len());
            at = to;
            if h.end <= from || h.start >= to {
                spans.push(s);
                continue;
            }
            let a = h.start.max(from) - from;
            let b = h.end.min(to) - from;
            let part = |x: usize, y: usize| chars[x..y].iter().collect::<String>();
            if a > 0 {
                spans.push(Span::styled(part(0, a), s.style));
            }
            spans.push(Span::styled(
                part(a, b),
                marked(s.style, current == Some(n)),
            ));
            if b < chars.len() {
                spans.push(Span::styled(part(b, chars.len()), s.style));
            }
        }
        l.spans = spans;
    }
    lines
}

/// The match to start from: the first at or after row `top` (else the first).
pub fn first_from(rows: &[usize], top: usize) -> usize {
    rows.iter().position(|&r| r >= top).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="f8bd43ae-85d1-41b6-bce3-2c3284b2b8b3" type="unittest">
    /// Find matches across the spans of a line, ignoring case, and marks each match, the
    /// current one apart.
    /// <tyr-link type="verifies" target="57c208d8-73cb-4d2d-9c67-94cb5a944e88"></tyr-link>
    /// </tyr-item>
    #[test]
    fn finds_and_marks_across_spans() {
        let lines = vec![
            Line::from(vec![Span::raw("The La"), Span::raw("tency of SW")]),
            Line::raw("no match"),
            Line::raw("latency, LATENCY"),
        ];
        let h = hits(&lines, "latency");
        assert_eq!(h.len(), 3);
        assert_eq!(
            h[0],
            Hit {
                line: 0,
                start: 4,
                end: 11
            }
        );
        let m = mark(lines, &h, Some(0));
        assert_eq!(text(&m[0]), "The Latency of SW");
        // The match is split out of both spans, the current one in yellow.
        assert_eq!(m[0].spans.len(), 4);
        assert_eq!(m[0].spans[1].content, "La");
        assert_eq!(m[0].spans[1].style.bg, Some(Color::Yellow));
        assert!(
            m[2].spans[0]
                .style
                .add_modifier
                .contains(Modifier::REVERSED)
        );
        assert!(hits(&m, "").is_empty());
        assert_eq!(first_from(&[1, 5, 9], 4), 1);
        assert_eq!(first_from(&[1, 5, 9], 20), 0);
    }
}
