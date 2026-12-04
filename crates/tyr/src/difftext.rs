//! `tyr diff` as text: unified, side by side, or as one text with changed words marked.
//!
//! All three are drawn from the same `DiffResult`; the comparison is done in tyr-core.

use anstyle::{AnsiColor, Style};
use tyr_core::api::diff::{DiffResult, ItemChange, ItemDiff, LinkChange, TextDiff, Version};
use tyr_core::diff::{Hunk, Line, Op, Seg, words};

use crate::render::{OneLine, Styles, Text};

/// How the text of an item is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Removed and added lines under each other, with `-` and `+`.
    Unified,
    /// The old text left, the new text right.
    SideBySide,
    /// One running text with removed and added words marked.
    Words,
}

pub struct DiffText<'a> {
    pub layout: Layout,
    /// The width to fill, for the side-by-side layout.
    pub width: usize,
    /// Mark removed and added words with `[-…-]` and `{+…+}`, for output without colour.
    pub marks: bool,
    pub styles: &'a Styles,
}

fn paint(s: &Styles, style: Style, t: &str) -> String {
    if s.color && !t.is_empty() {
        format!("{style}{t}{style:#}")
    } else {
        t.to_string()
    }
}

fn del() -> Style {
    AnsiColor::Red.on_default()
}

fn add() -> Style {
    AnsiColor::Green.on_default()
}

/// `a1b2c3d4 2026-11-02 Summary`, or the version's label.
pub fn version(v: &Version) -> String {
    match &v.commit {
        Some(c) => format!(
            "{} {} {}",
            v.label,
            &c.date[..c.date.len().min(10)],
            c.summary
        ),
        None => v.label.clone(),
    }
}

impl Text for DiffResult {
    fn text(&self, s: &Styles) -> String {
        DiffText {
            layout: Layout::Unified,
            width: 120,
            marks: false,
            styles: s,
        }
        .render(self)
    }
}

impl DiffText<'_> {
    pub fn render(&self, r: &DiffResult) -> String {
        let s = self.styles;
        let between = format!("{}  →  {}", version(&r.base), version(&r.head));
        if !r.differs() {
            return match r.items.first() {
                Some(d) => {
                    let name = d.item.key.as_deref().unwrap_or(&d.item.short_id);
                    match &r.last_change {
                        Some(c) => {
                            let id = &c.id[..c.id.len().min(8)];
                            format!(
                                "{name} has no uncommitted changes. It last changed in {id} {} {} (tyr diff {name} -c {id})\n",
                                &c.date[..c.date.len().min(10)],
                                c.summary
                            )
                        }
                        None => format!(
                            "{name} did not change from {} to {}.\n",
                            r.base.label, r.head.label
                        ),
                    }
                }
                None => format!(
                    "No item changed from {} to {}.\n",
                    r.base.label, r.head.label
                ),
            };
        }
        let mut out = format!("{}\n", s.dim(&between));
        for d in &r.items {
            out.push('\n');
            self.item(&mut out, d);
        }
        out
    }

    fn item(&self, out: &mut String, d: &ItemDiff) {
        let s = self.styles;
        let what = match d.change {
            ItemChange::Added => s.ok("added   "),
            ItemChange::Modified => s.warn("modified"),
            ItemChange::Removed => s.err("removed "),
            ItemChange::Unchanged => s.dim("the same"),
        };
        out.push_str(&format!(
            "{what}  {}  {}\n",
            d.item.one_line(s),
            s.dim(&format!("{}:{}", d.item.file, d.item.line))
        ));
        if let Some(m) = &d.moved {
            out.push_str(&format!("  moved from {} to {}\n", m.from, m.to));
        }
        if d.formatting_only {
            out.push_str("  only the way the item is written changed, not its content\n");
        }
        if !d.fields.is_empty() {
            out.push_str(&format!("{}\n", s.bold("fields")));
            let one = |v: &str| v.replace('\n', " ⏎ ");
            for f in &d.fields {
                let line = match (&f.old, &f.new) {
                    (Some(o), Some(n)) => format!(
                        "~ {}: {} → {}",
                        f.name,
                        paint(s, del(), &one(o)),
                        paint(s, add(), &one(n))
                    ),
                    (None, Some(n)) => paint(s, add(), &format!("+ {}: {}", f.name, one(n))),
                    (Some(o), None) => paint(s, del(), &format!("- {}: {}", f.name, one(o))),
                    (None, None) => continue,
                };
                out.push_str(&format!("{line}\n"));
            }
        }
        if !d.links.is_empty() {
            out.push_str(&format!("{}\n", s.bold("links")));
            for l in &d.links {
                let (sign, style) = match l.change {
                    LinkChange::Added => ("+", add()),
                    LinkChange::Removed => ("-", del()),
                };
                let target = match &l.item {
                    Some(it) => it.one_line(s),
                    None => format!("{} {}", s.id(&l.target), s.dim("(not in the project now)")),
                };
                let project = match &l.project {
                    Some(p) => format!("  {}", s.dim(&format!("[{p}]"))),
                    None => String::new(),
                };
                out.push_str(&format!(
                    "{} {target}{project}\n",
                    paint(s, style, &format!("{sign} {} →", l.link_type))
                ));
            }
        }
        if let Some(t) = &d.text {
            out.push_str(&format!("{}\n", s.bold("text")));
            match self.layout {
                Layout::Unified => self.unified(out, t),
                Layout::SideBySide => self.side_by_side(out, t),
                Layout::Words => self.words(out, t),
            }
        }
    }

    fn hunk_head(&self, h: &Hunk) -> String {
        self.styles.link(&format!(
            "@@ -{},{} +{},{} @@",
            h.old_start, h.old_len, h.new_start, h.new_len
        ))
    }

    /// A line's text in its colour, the changed words standing out.
    fn line(&self, l: &Line) -> String {
        self.pieces(l.op, &pieces(l))
    }

    fn pieces(&self, op: Op, pieces: &[(bool, String)]) -> String {
        let style = match op {
            Op::Equal => return pieces.iter().map(|p| p.1.as_str()).collect(),
            Op::Delete => del(),
            Op::Insert => add(),
        };
        pieces
            .iter()
            .map(|(changed, t)| {
                let st = if *changed { style.invert() } else { style };
                paint(self.styles, st, t)
            })
            .collect()
    }

    fn unified(&self, out: &mut String, t: &TextDiff) {
        for h in &t.hunks {
            out.push_str(&format!("{}\n", self.hunk_head(h)));
            for l in &h.lines {
                let (sign, style) = match l.op {
                    Op::Equal => (" ", Style::new()),
                    Op::Delete => ("-", del()),
                    Op::Insert => ("+", add()),
                };
                out.push_str(&format!(
                    "{}{}\n",
                    paint(self.styles, style, sign),
                    self.line(l)
                ));
            }
        }
    }

    fn side_by_side(&self, out: &mut String, t: &TextDiff) {
        // Each side: a mark, a blank, and the text.
        let col = (self.width.saturating_sub(3) / 2).max(12);
        let text = col - 2;
        for h in &t.hunks {
            out.push_str(&format!("{}\n", self.hunk_head(h)));
            for (left, right) in rows(&h.lines) {
                let l = left.map(|l| wrap(&pieces(l), text)).unwrap_or_default();
                let r = right.map(|l| wrap(&pieces(l), text)).unwrap_or_default();
                for i in 0..l.len().max(r.len()).max(1) {
                    let cell = |side: Option<&Line>, rows: &[Vec<(bool, String)>], pad: bool| {
                        let Some(line) = side else {
                            return if pad { " ".repeat(col) } else { String::new() };
                        };
                        let row = rows.get(i).map(Vec::as_slice).unwrap_or_default();
                        let used: usize = row.iter().map(|p| p.1.chars().count()).sum();
                        let mark = match (line.op, i) {
                            (Op::Delete, 0) => paint(self.styles, del(), "-"),
                            (Op::Insert, 0) => paint(self.styles, add(), "+"),
                            _ => " ".to_string(),
                        };
                        let fill = if pad {
                            " ".repeat(text.saturating_sub(used))
                        } else {
                            String::new()
                        };
                        format!("{mark} {}{fill}", self.pieces(line.op, row))
                    };
                    let line = format!(
                        "{} {} {}",
                        cell(left, &l, true),
                        self.styles.dim("│"),
                        cell(right, &r, false)
                    );
                    out.push_str(line.trim_end());
                    out.push('\n');
                }
            }
        }
    }

    fn words(&self, out: &mut String, t: &TextDiff) {
        for w in words(&t.old, &t.new) {
            let (style, open, close) = match w.op {
                Op::Equal => {
                    out.push_str(&w.text);
                    continue;
                }
                Op::Delete => (del().strikethrough(), "[-", "-]"),
                Op::Insert => (add(), "{+", "+}"),
            };
            // The whitespace after the words stays outside the marks.
            let body = w.text.trim_end();
            let space = &w.text[body.len()..];
            if self.marks {
                out.push_str(&format!("{open}{body}{close}{space}"));
            } else {
                out.push_str(&format!("{}{space}", paint(self.styles, style, body)));
            }
        }
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
}

/// A line as pieces: its marked segments, or the whole line as one unmarked piece.
pub fn pieces(l: &Line) -> Vec<(bool, String)> {
    let tabs = |t: &str| t.replace('\t', "    ");
    if l.segments.is_empty() {
        return vec![(false, tabs(&l.text))];
    }
    l.segments
        .iter()
        .map(|Seg { changed, text }| (*changed, tabs(text)))
        .collect()
}

/// The lines of a hunk in rows of an old and a new line: unchanged lines on both sides,
/// removed lines beside the lines that replaced them.
pub fn rows(lines: &[Line]) -> Vec<(Option<&Line>, Option<&Line>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if lines[i].op == Op::Equal {
            out.push((Some(&lines[i]), Some(&lines[i])));
            i += 1;
            continue;
        }
        let run = |from: usize, op: Op| {
            lines[from..]
                .iter()
                .take_while(|l| l.op == op)
                .collect::<Vec<_>>()
        };
        let dels = run(i, Op::Delete);
        let adds = run(i + dels.len(), Op::Insert);
        for k in 0..dels.len().max(adds.len()) {
            out.push((dels.get(k).copied(), adds.get(k).copied()));
        }
        i += dels.len() + adds.len();
    }
    out
}

/// Pieces wrapped to `width` characters a row, at a blank where there is one.
pub fn wrap(pieces: &[(bool, String)], width: usize) -> Vec<Vec<(bool, String)>> {
    let width = width.max(1);
    let chars: Vec<(bool, char)> = pieces
        .iter()
        .flat_map(|(c, t)| t.chars().map(move |ch| (*c, ch)))
        .collect();
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + width).min(chars.len());
        if end < chars.len() && chars[end].1 != ' ' {
            // Break after the last blank, unless that leaves most of the row empty.
            if let Some(b) = chars[start..end].iter().rposition(|c| c.1 == ' ')
                && b >= width / 2
            {
                end = start + b + 1;
            }
        }
        let mut row: Vec<(bool, String)> = Vec::new();
        for &(changed, ch) in &chars[start..end] {
            match row.last_mut() {
                Some(p) if p.0 == changed => p.1.push(ch),
                _ => row.push((changed, ch.to_string())),
            }
        }
        out.push(row);
        start = end;
        // The blank a row was broken at is not carried to the next one.
        if start < chars.len() && chars[start].1 == ' ' && end - start == 0 {
            start += 1;
        }
    }
    if out.is_empty() {
        out.push(Vec::new());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="9d5d21d8-6da7-421a-ae50-cd0fccabad00" type="unittest">
    /// Laying a diff out side by side: unchanged lines on both sides, removed lines
    /// beside the lines that replaced them, and long lines wrapped at blanks with their
    /// marked words kept.
    /// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"/>
    /// </tyr-item>
    #[test]
    fn rows_and_wrapping() {
        let line = |op, text: &str| Line {
            op,
            old_line: None,
            new_line: None,
            text: text.to_string(),
            segments: Vec::new(),
        };
        let lines = [
            line(Op::Equal, "same"),
            line(Op::Delete, "old 1"),
            line(Op::Delete, "old 2"),
            line(Op::Insert, "new 1"),
            line(Op::Equal, "end"),
            line(Op::Insert, "more"),
        ];
        let got: Vec<(Option<&str>, Option<&str>)> = rows(&lines)
            .into_iter()
            .map(|(l, r)| (l.map(|l| l.text.as_str()), r.map(|l| l.text.as_str())))
            .collect();
        assert_eq!(
            got,
            [
                (Some("same"), Some("same")),
                (Some("old 1"), Some("new 1")),
                (Some("old 2"), None),
                (Some("end"), Some("end")),
                (None, Some("more")),
            ]
        );

        let p = [
            (false, "The brake shall ".to_string()),
            (true, "always engage".to_string()),
            (false, " at once".to_string()),
        ];
        let w = wrap(&p, 20);
        let text: Vec<String> = w
            .iter()
            .map(|r| r.iter().map(|p| p.1.as_str()).collect())
            .collect();
        assert_eq!(text, ["The brake shall ", "always engage at ", "once"]);
        assert!(text.iter().all(|t| t.chars().count() <= 20));
        assert_eq!(w[1][0], (true, "always engage".to_string()));
        // A word longer than a row is cut.
        let long = [(false, "x".repeat(25))];
        assert_eq!(wrap(&long, 10).len(), 3);
        assert_eq!(wrap(&[], 10), vec![Vec::new()]);
    }
}
