//! The writer of Markdown: a [`super::tree`] as text to be posted on a code host or archived.
//! Each section is folded (`<details>`) with its counts in its summary. All text is escaped in
//! [`inline`], but for an item's own text in a quote, whose Markdown still renders.

use super::MARKER;
use super::no_tags::without_tags;
use super::texts;
use super::tree::*;
use crate::api::diff::FieldDiff;
use crate::api::report::DiffMarks;
use crate::diff::Op;

/// The whole report, changed words in texts marked with `marks`.
pub fn report(r: &Report, marks: DiffMarks) -> String {
    let mut out = format!("{MARKER}\n# {}\n\n", r.title);
    blocks(&mut out, &r.blocks, marks);
    if let Some(l) = &r.last {
        line(&mut out, l);
    }
    // One blank line between blocks, whatever a name in code holds.
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    without_tags(out)
}

/// A line of a report by itself, with its end.
pub(super) fn text_line(l: &Line) -> String {
    let mut out = String::new();
    line(&mut out, l);
    out
}

/// Each block with a blank line after it.
fn blocks(out: &mut String, all: &[Block], marks: DiffMarks) {
    for b in all {
        block(out, b, marks);
        out.push('\n');
    }
}

fn block(out: &mut String, b: &Block, marks: DiffMarks) {
    #[cfg(test)]
    crate::growth::step();
    match b {
        Block::Heading(level, l) => {
            out.extend((0..*level).map(|_| '#'));
            out.push(' ');
            line(out, l);
        }
        Block::Section(s) => {
            out.push_str("<details><summary>");
            inlines(out, &s.title, false);
            if !s.count.is_empty() {
                out.push_str(" (");
                inlines(out, &s.count, false);
                out.push(')');
            }
            out.push_str("</summary>\n\n");
            blocks(out, &s.body, marks);
            out.push_str("</details>\n");
        }
        Block::Verdict(parts) => {
            for (k, p) in parts.iter().enumerate() {
                if k > 0 {
                    out.push_str(" · ");
                }
                out.push_str("**");
                inlines(out, &p.label, false);
                out.push_str(p.sign);
                out.push_str("** ");
                inlines(out, &p.words, false);
            }
            out.push('\n');
        }
        Block::Facts(facts) => {
            out.push_str("| | |\n|---|---|\n");
            for (name, value) in facts {
                row(out, [name, value]);
            }
        }
        Block::Table(t) => {
            row(out, &t.heads);
            out.push('|');
            for k in 0..t.heads.len() {
                out.push_str(if k < t.numbers { "---|" } else { "---:|" });
            }
            out.push('\n');
            for r in &t.rows {
                row(out, r);
            }
        }
        Block::List(entries) => entries.iter().for_each(|e| entry(out, e, marks)),
        Block::Para(l) => line(out, l),
        Block::Notes(notes) => {
            for n in notes {
                out.push_str("note: ");
                line(out, n);
            }
        }
        Block::Quote(q) => out.push_str(&quote(q, marks)),
    }
}

fn row<'a>(out: &mut String, cells: impl IntoIterator<Item = &'a Line>) {
    #[cfg(test)]
    crate::growth::step();
    out.push('|');
    for c in cells {
        out.push(' ');
        inlines(out, c, true);
        out.push_str(" |");
    }
    out.push('\n');
}

fn entry(out: &mut String, e: &Entry, marks: DiffMarks) {
    #[cfg(test)]
    crate::growth::step();
    out.push_str("- ");
    line(out, &e.line);
    for l in &e.below {
        out.push_str("  - ");
        line(out, l);
    }
    if let Some(q) = &e.quote {
        out.push('\n');
        // No Markdown: each line on its own.
        let end = if q.plain { "  \n" } else { "\n" };
        for l in quote(q, marks).lines() {
            out.push_str("  ");
            out.push_str(l);
            out.push_str(end);
        }
        out.truncate(out.trim_end().len());
        out.push_str("\n\n");
    }
}

fn line(out: &mut String, l: &Line) {
    inlines(out, l, false);
    out.push('\n');
}

fn inlines(out: &mut String, l: &Line, in_cell: bool) {
    l.0.iter().for_each(|i| inline(out, i, in_cell));
}

fn inline(out: &mut String, i: &Inline, in_cell: bool) {
    match i {
        Inline::Text(t) | Inline::Item(t, _) => escape(out, t, true),
        Inline::Said(t) => escape(out, t, in_cell),
        Inline::Code(t) => {
            out.push('`');
            for c in t.chars() {
                match c {
                    '`' => out.push('\''),
                    // It would end the cell.
                    '|' if in_cell => out.push_str("\\|"),
                    c => out.push(c),
                }
            }
            out.push('`');
        }
        Inline::Strong(l) => {
            out.push_str("**");
            inlines(out, l, in_cell);
            out.push_str("**");
        }
        Inline::Title(t) => out.push_str(&title(t)),
        Inline::Status(word, _) => out.push_str(word),
        Inline::Aside(l) => {
            out.push('(');
            inlines(out, l, in_cell);
            out.push(')');
        }
        Inline::Break if in_cell => out.push_str("<br>"),
        Inline::Break => out.push_str("\\\n"),
        Inline::Soft => out.push(if in_cell { ' ' } else { '\n' }),
    }
}

/// `t` without HTML, and with `|` escaped where `bars`.
fn escape(out: &mut String, t: &str, bars: bool) {
    for c in t.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '|' if bars => out.push_str("\\|"),
            c => out.push(c),
        }
    }
}

/// Text for a table cell or a line: no line breaks, `|` escaped, no HTML.
pub fn cell(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    escape(&mut out, &joined(t), true);
    out
}

/// The title of an item, plain text, for the same places: read as itself there.
pub fn title(t: &str) -> String {
    crate::formats::title_as_markdown_in_html(t).replace('|', "\\|")
}

/// A changed field, in the list of changes: old and new value, or for a multiple field the
/// values gained and lost.
pub fn field_line(f: &FieldDiff, marks: DiffMarks) -> String {
    let mut out = String::new();
    entry(&mut out, &texts::field(f), marks);
    out
}

/// Two texts compared by words, as a quote, and their code blocks by lines; one all new or all
/// gone unmarked. With `spacing`, a line of code that differs only in white space differs.
pub fn marked(old: &str, new: &str, spacing: bool, marks: DiffMarks) -> String {
    quote(&texts::compared(old, new, spacing), marks)
}

/// A compared text as a quote, which keeps the text's lines: its Markdown (headings, lists)
/// still renders. Changed words are marked (`<del>`/`<ins>` or `~~`/`**`).
fn quote(q: &Quote, marks: DiffMarks) -> String {
    let mut text = String::new();
    for l in &q.lines {
        match l {
            Quoted::Words(pieces) => {
                pieces.iter().for_each(|p| piece(&mut text, p, marks));
                text.push('\n');
            }
            Quoted::Code(lines) => {
                for l in lines {
                    text.push_str(l);
                    text.push('\n');
                }
            }
            Quoted::Diff(lines) => diff_block(&mut text, lines),
        }
    }
    (text.trim_end().lines())
        .map(|l| match l.trim_end() {
            "" => ">\n".to_string(),
            l => format!("> {l}\n"),
        })
        .collect()
}

fn piece(out: &mut String, p: &Piece, marks: DiffMarks) {
    let (open, close) = match (p.op, marks) {
        (Op::Equal, _) => ("", ""),
        (Op::Delete, DiffMarks::Html) => ("<del>", "</del>"),
        (Op::Insert, DiffMarks::Html) => ("<ins>", "</ins>"),
        (Op::Delete, DiffMarks::Markdown) => ("~~", "~~"),
        (Op::Insert, DiffMarks::Markdown) => ("**", "**"),
    };
    // Within marks of Markdown's their own signs would end them.
    let signs = p.op != Op::Equal && matches!(marks, DiffMarks::Markdown);
    out.push_str(open);
    for part in &p.parts {
        match part {
            // Only `<` escaped: the text's Markdown (a nested `>` quote, `&` entities) stays.
            Part::Text(t) => {
                for c in t.chars() {
                    match c {
                        '<' => out.push_str("&lt;"),
                        '~' | '*' if signs => out.extend(['\\', c]),
                        c => out.push(c),
                    }
                }
            }
            Part::Sign(c) => out.push_str(&format!("&#{};", *c as u32)),
        }
    }
    out.push_str(close);
}

/// The lines of a code block that changed, as a `diff` block.
fn diff_block(out: &mut String, lines: &[(Op, String)]) {
    let sign = |op: &Op| match op {
        Op::Equal => ' ',
        Op::Delete => '-',
        Op::Insert => '+',
    };
    let lines: Vec<String> = (lines.iter())
        .map(|(op, l)| format!("{}{l}", sign(op)))
        .collect();
    // No line of it closes the block around it.
    let longest = (lines.iter())
        .map(|l| l.trim_start().bytes().take_while(|&b| b == b'`').count())
        .max();
    let fence = "`".repeat(longest.map_or(3, |n| (n + 1).max(3)));
    out.push_str(&format!("{fence}diff\n"));
    for l in &lines {
        out.push_str(l);
        out.push('\n');
    }
    out.push_str(&format!("{fence}\n"));
}
