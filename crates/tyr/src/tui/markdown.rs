//! A Markdown visualization for the text pane: headings, emphasis, code, lists, quotes,
//! tables and rules drawn with terminal styles, wrapped to the pane's width with hanging
//! indents. It covers the CommonMark constructs requirement texts use and the GitHub and
//! GitLab extensions both forges share (alerts, footnotes, bare web addresses; math and
//! diagrams as their source, labelled); anything it does not recognise is shown
//! as written.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::markdown::{alert, fence, heading};
use tyr_core::scan::Item;

use super::view::Visualization;

const ACCENT: Color = Color::Cyan;

pub struct MarkdownView;

impl Visualization for MarkdownView {
    fn name(&self) -> &str {
        "markdown"
    }

    /// Item texts are Markdown: in Markdown files by definition, and in comments by tyr's
    /// convention (doc comments are Markdown, and tags in code spans are examples).
    fn applies(&self, _item: &Item) -> bool {
        true
    }

    fn render(&self, text: &str, width: u16) -> Vec<Line<'static>> {
        render(text, width.max(10) as usize)
    }
}

// ---------------------------------------------------------------------------------------------
// Blocks

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

fn code_style() -> Style {
    Style::new().fg(Color::Yellow)
}

/// A list item marker at the start of `line`: (indent, marker as written, rest).
fn list_marker(line: &str) -> Option<(usize, String, &str)> {
    let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
    let t = &line[indent..];
    let indent = line[..indent]
        .chars()
        .map(|c| if c == '\t' { 4 } else { 1 })
        .sum();
    let b = t.as_bytes();
    let n = if matches!(b.first(), Some(b'-' | b'*' | b'+')) {
        1
    } else {
        let d = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if d == 0 || d > 9 || !matches!(b.get(d), Some(b'.' | b')')) {
            return None;
        }
        d + 1
    };
    match b.get(n) {
        Some(b' ' | b'\t') => Some((indent, t[..n].to_string(), t[n..].trim_start())),
        None => Some((indent, t[..n].to_string(), "")),
        _ => None,
    }
}

fn is_rule(line: &str) -> bool {
    let t: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && line.len() - line.trim_start().len() <= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

fn table_row(line: &str) -> Option<Vec<String>> {
    let t = line.trim();
    if !t.starts_with('|') || t.len() < 2 {
        return None;
    }
    let inner = t.trim_start_matches('|');
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    // Split on pipes that are not escaped.
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cur.push('|');
                chars.next();
            }
            '|' => cells.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    cells.push(cur.trim().to_string());
    Some(cells)
}

#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Center,
    Right,
}

fn table_separator(cells: &[String]) -> Option<Vec<Align>> {
    cells
        .iter()
        .map(|c| {
            let c = c.trim();
            let core = c.trim_matches(':');
            if core.is_empty() || !core.chars().all(|x| x == '-') {
                return None;
            }
            Some(match (c.starts_with(':'), c.ends_with(':')) {
                (true, true) => Align::Center,
                (false, true) => Align::Right,
                _ => Align::Left,
            })
        })
        .collect()
}

thread_local! {
    /// While [`render_links`] runs: each link as it is rendered, (label, address).
    static LINKS: std::cell::RefCell<Option<Vec<(String, String)>>> =
        const { std::cell::RefCell::new(None) };
}

fn note_link(label: &str, url: &str) {
    LINKS.with(|l| {
        if let Some(v) = l.borrow_mut().as_mut() {
            v.push((label.to_string(), url.to_string()));
        }
    });
}

/// Like [`render`], also giving every link's label and address in the order they are
/// drawn, for a frontend that can make them clickable (the TUI cannot; a terminal can).
pub fn render_links(text: &str, width: usize) -> (Vec<Line<'static>>, Vec<(String, String)>) {
    LINKS.with(|l| *l.borrow_mut() = Some(Vec::new()));
    let lines = render(text, width);
    let links = LINKS.with(|l| l.borrow_mut().take()).unwrap_or_default();
    (lines, links)
}

/// Where each link of `links` ([`render_links`]) is drawn in `lines`: (line, first column,
/// column after it, index in `links`), a link wrapped over lines once per line.
pub fn link_spans(lines: &[Line], links: &[(String, String)]) -> Vec<(usize, u16, u16, usize)> {
    let squash = |t: &str| t.chars().filter(|c| !c.is_whitespace()).count();
    let mut out = Vec::new();
    let (mut at, mut seen) = (0, 0);
    for (row, line) in lines.iter().enumerate() {
        let mut col = 0u16;
        for span in &line.spans {
            let w = span.width() as u16;
            if is_link(span.style) && at < links.len() {
                match out.last_mut() {
                    // The same link going on in the next span of this line.
                    Some((r, _, end, k)) if *r == row && *k == at && *end == col => *end = col + w,
                    _ => out.push((row, col, col + w, at)),
                }
                seen += squash(&span.content);
                if seen >= squash(&links[at].0) {
                    at += 1;
                    seen = 0;
                }
            }
            col += w;
        }
    }
    out
}

/// The style [`render`] draws a link in.
pub fn link_style() -> Style {
    Style::new()
        .fg(Color::Blue)
        .add_modifier(Modifier::UNDERLINED)
}

/// Plain text, line by line, with the autolinks found in it drawn as links and wrapped at
/// `width` (a `text` field that names autolinks; ADR 0031).
pub fn linked_lines(
    text: &str,
    found: &[tyr_core::autolink::Found],
    width: usize,
) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    let mut start = 0;
    for raw in text.split('\n') {
        // A CRLF value's `\r` is no text.
        let l = raw.strip_suffix('\r').unwrap_or(raw);
        let end = start + l.len();
        let mut spans = Vec::new();
        let mut at = start;
        for f in found {
            if f.range.start < at || f.range.end > end {
                continue;
            }
            spans.push(Span::raw(text[at..f.range.start].to_string()));
            spans.push(Span::styled(f.text.clone(), link_style()));
            at = f.range.end;
        }
        spans.push(Span::raw(text[at..end].to_string()));
        out.extend(super::ui::wrap_line(Line::from(spans), width));
        start += raw.len() + 1;
    }
    out
}

/// Whether a span is a link as [`render`] draws it.
pub fn is_link(style: Style) -> bool {
    style.fg == Some(Color::Blue) && style.add_modifier.contains(Modifier::UNDERLINED)
}

thread_local! {
    /// While [`render`] runs: the footnote labels that have a definition, with their
    /// number (0 until first referenced).
    static FOOTNOTES: std::cell::RefCell<Option<Vec<(String, usize)>>> =
        const { std::cell::RefCell::new(None) };
}

/// A footnote definition `[^label]: text` at the start of `line`: (label, text).
fn footnote_def(line: &str) -> Option<(&str, &str)> {
    if line.len() - line.trim_start().len() > 3 {
        return None;
    }
    let rest = line.trim_start().strip_prefix("[^")?;
    let end = rest.find("]:")?;
    let label = &rest[..end];
    (!label.is_empty() && !label.contains(char::is_whitespace))
        .then(|| (label, rest[end + 2..].trim()))
}

/// The text without its footnote definitions (outside code blocks), and the definitions:
/// (label, text with its continuation lines).
fn take_footnotes(text: &str) -> (String, Vec<(String, String)>) {
    let mut body = String::new();
    let mut defs: Vec<(String, String)> = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut in_def = false;
    let lines: Vec<&str> = text.lines().collect();
    for (k, line) in lines.iter().enumerate() {
        if let Some((c, n)) = fence {
            if let Some((c2, n2, rest)) = self::fence(line)
                && c2 == c
                && n2 >= n
                && rest.is_empty()
            {
                fence = None;
            }
        } else if let Some((c, n, _)) = self::fence(line) {
            fence = Some((c, n));
            in_def = false;
        } else if let Some((label, t)) = footnote_def(line) {
            defs.push((label.to_string(), t.to_string()));
            in_def = true;
            continue;
        } else if in_def {
            let indented = line.starts_with("  ") || line.starts_with('\t');
            // A blank line goes on only if an indented line follows it.
            let next_indented = lines
                .get(k + 1)
                .is_some_and(|l| l.starts_with("  ") || l.starts_with('\t'));
            if indented || (line.trim().is_empty() && next_indented) {
                let d = &mut defs.last_mut().expect("in a definition").1;
                d.push('\n');
                d.push_str(line.trim());
                continue;
            }
            in_def = false;
        }
        body.push_str(line);
        body.push('\n');
    }
    (body, defs)
}

/// The number of footnote `label`, numbering it if it is referenced for the first time;
/// `None` if it has no definition.
fn footnote_number(label: &str) -> Option<usize> {
    FOOTNOTES.with(|f| {
        let mut f = f.borrow_mut();
        let notes = f.as_mut()?;
        let next = notes.iter().map(|(_, n)| *n).max().unwrap_or(0) + 1;
        let (_, n) = notes.iter_mut().find(|(l, _)| l == label)?;
        if *n == 0 {
            *n = next;
        }
        Some(*n)
    })
}

/// A width no rendered line reaches: [`render_unwrapped`].
const UNWRAPPED: usize = 1 << 20;
/// The widest a table's column is made to align its cells where there is no width: a longer
/// cell stands out of it, so that its length changes no other row of the table.
const COLUMN_UNWRAPPED: usize = 30;
/// How long a rule is drawn where there is no width to fill.
const RULE_UNWRAPPED: usize = 40;

/// Render Markdown `text` without wrapping: one line per paragraph, list item, heading,
/// quote paragraph and table row, for comparing what two versions show before they are
/// wrapped to a width.
pub fn render_unwrapped(text: &str) -> Vec<Line<'static>> {
    render(text, UNWRAPPED)
}

/// Render Markdown `text` as lines at most `width` columns wide (code blocks and wide
/// tables excepted). Footnotes are listed at the end, in the order they are referenced.
pub fn render(text: &str, width: usize) -> Vec<Line<'static>> {
    if FOOTNOTES.with(|f| f.borrow().is_some()) {
        // Inside an alert: the footnotes belong to the whole text.
        return render_blocks(text, width);
    }
    let (body, defs) = take_footnotes(text);
    if defs.is_empty() {
        return render_blocks(text, width);
    }
    FOOTNOTES.with(|f| *f.borrow_mut() = Some(defs.iter().map(|(l, _)| (l.clone(), 0)).collect()));
    let mut out = render_blocks(&body, width);
    // Referenced notes by number, then any that are never referenced.
    let mut order: Vec<(usize, &str)> = defs
        .iter()
        .filter_map(|(l, t)| footnote_number_if_used(l).map(|n| (n, t.as_str())))
        .collect();
    order.sort_by_key(|(n, _)| *n);
    let mut next = order.len();
    for (l, t) in &defs {
        if footnote_number_if_used(l).is_none() {
            next += 1;
            order.push((next, t.as_str()));
        }
    }
    if !out.is_empty() {
        out.push(Line::default());
    }
    out.push(Line::styled("─".repeat(8.min(width)), dim()));
    for (n, t) in order {
        let mark = format!("{n}. ");
        let first = vec![Span::styled(mark.clone(), Style::new().fg(ACCENT))];
        let rest = vec![Span::raw(" ".repeat(mark.len()))];
        // Rendered inline after the numbering of the text, so links and emphasis work.
        out.extend(wrap(
            inline(
                &join_para(&t.lines().map(String::from).collect::<Vec<_>>()),
                Style::new(),
            ),
            width,
            first,
            rest,
        ));
    }
    FOOTNOTES.with(|f| *f.borrow_mut() = None);
    out
}

/// A footnote reference `[^label]` at `i` whose label has a definition: (its number,
/// length of the reference).
fn footnote_ref(text: &str, i: usize) -> Option<(usize, usize)> {
    let rest = text[i..].strip_prefix("[^")?;
    let end = rest.find(']')?;
    Some((footnote_number(&rest[..end])?, end + 3))
}

/// The number footnote `label` was given in the text, if it was referenced.
fn footnote_number_if_used(label: &str) -> Option<usize> {
    FOOTNOTES.with(|f| {
        f.borrow()
            .as_ref()?
            .iter()
            .find(|(l, n)| l == label && *n > 0)
            .map(|(_, n)| *n)
    })
}

fn render_blocks(text: &str, width: usize) -> Vec<Line<'static>> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let blank = |out: &mut Vec<Line<'static>>| {
        if out.last().is_some_and(|l| l.width() > 0) {
            out.push(Line::default());
        }
    };
    let flush = |para: &mut Vec<String>, out: &mut Vec<Line<'static>>| {
        if !para.is_empty() {
            let spans = inline(&join_para(para), Style::new());
            out.extend(wrap(spans, width, vec![], vec![]));
            para.clear();
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        // Fenced code: shown as written, with a gutter.
        if let Some((c, n, info)) = fence(line) {
            flush(&mut para, &mut out);
            if !info.is_empty() {
                out.push(Line::styled(format!("  {}", fence_label(info)), dim()));
            }
            i += 1;
            while i < lines.len() {
                if let Some((c2, n2, rest)) = fence(lines[i])
                    && c2 == c
                    && n2 >= n
                    && rest.is_empty()
                {
                    break;
                }
                out.push(Line::from(vec![
                    Span::styled("▏ ", dim()),
                    Span::styled(lines[i].to_string(), code_style()),
                ]));
                i += 1;
            }
            i += 1;
            continue;
        }
        // A `$$` math block: shown as written, like ```math.
        if line.trim() == "$$" && lines[i + 1..].iter().any(|l| l.trim() == "$$") {
            flush(&mut para, &mut out);
            out.push(Line::styled(format!("  {}", fence_label("math")), dim()));
            i += 1;
            while lines[i].trim() != "$$" {
                out.push(Line::from(vec![
                    Span::styled("▏ ", dim()),
                    Span::styled(lines[i].to_string(), code_style()),
                ]));
                i += 1;
            }
            i += 1;
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut para, &mut out);
            blank(&mut out);
            i += 1;
            continue;
        }
        // Setext headings underline the paragraph before them.
        if !para.is_empty() {
            let t = line.trim();
            let level = if !t.is_empty() && t.chars().all(|c| c == '=') {
                Some(1)
            } else if t.len() >= 2 && t.chars().all(|c| c == '-') {
                Some(2)
            } else {
                None
            };
            if let Some(level) = level {
                let text = join_para(&para);
                para.clear();
                out.extend(heading_lines(level, &text, width));
                i += 1;
                continue;
            }
        }
        if let Some((level, h)) = heading(line) {
            flush(&mut para, &mut out);
            out.extend(heading_lines(level, h, width));
            i += 1;
            continue;
        }
        if is_rule(line) {
            flush(&mut para, &mut out);
            // As wide as the text; with no width to fill, a fixed length.
            // (Inside an alert the width is a little less.)
            let rule = if width >= UNWRAPPED / 2 {
                RULE_UNWRAPPED
            } else {
                width
            };
            out.push(Line::styled("─".repeat(rule), dim()));
            i += 1;
            continue;
        }
        // Tables: a header row, a separator row, then rows.
        if let Some(head) = table_row(line)
            && let Some(sep) = lines.get(i + 1).and_then(|l| table_row(l))
            && let Some(align) = table_separator(&sep)
        {
            flush(&mut para, &mut out);
            let mut rows = vec![head];
            i += 2;
            while i < lines.len() {
                match table_row(lines[i]) {
                    Some(r) => rows.push(r),
                    None => break,
                }
                i += 1;
            }
            out.extend(table(&rows, &align, width));
            continue;
        }
        if line.trim_start().starts_with('>') {
            flush(&mut para, &mut out);
            let mut quote: Vec<String> = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let t = lines[i].trim_start()[1..]
                    .strip_prefix(' ')
                    .unwrap_or(&lines[i].trim_start()[1..]);
                quote.push(t.to_string());
                i += 1;
            }
            if let Some((label, title)) = quote.first().and_then(|l| alert(l)) {
                out.extend(alert_lines(label, title, &quote[1..], width));
                continue;
            }
            let bar = || vec![Span::styled("▎ ", Style::new().fg(ACCENT))];
            for (k, p) in quote.split(|l| l.trim().is_empty()).enumerate() {
                if k > 0 {
                    out.push(Line::from(bar()));
                }
                let spans = inline(&join_para(p), Style::new().add_modifier(Modifier::ITALIC));
                out.extend(wrap(spans, width, bar(), bar()));
            }
            continue;
        }
        if let Some((indent, marker, rest)) = list_marker(line) {
            flush(&mut para, &mut out);
            let mut item = vec![rest.to_string()];
            i += 1;
            // Continuation lines: indented or lazy, until a blank line, a new item or a block.
            while i < lines.len() {
                let l = lines[i];
                if l.trim().is_empty()
                    || list_marker(l).is_some()
                    || heading(l).is_some()
                    || fence(l).is_some()
                    || l.trim_start().starts_with('>')
                    || table_row(l).is_some()
                {
                    break;
                }
                item.push(l.trim().to_string());
                i += 1;
            }
            let level = indent / 2;
            let mut text = join_para(&item);
            let bullet = if marker.ends_with(['.', ')']) {
                marker
            } else {
                let task = [("[ ] ", "☐"), ("[x] ", "☑"), ("[X] ", "☑")]
                    .iter()
                    .find(|(p, _)| text.starts_with(p));
                match task {
                    Some((p, b)) => {
                        text = text[p.len()..].to_string();
                        b.to_string()
                    }
                    None => ["•", "◦", "▪"][level.min(2)].to_string(),
                }
            };
            let pad = "  ".repeat(level);
            let first = vec![
                Span::raw(pad.clone()),
                Span::styled(format!("{bullet} "), Style::new().fg(ACCENT)),
            ];
            let rest_pad = vec![Span::raw(format!(
                "{pad}{}",
                " ".repeat(Span::raw(bullet).width() + 1)
            ))];
            out.extend(wrap(inline(&text, Style::new()), width, first, rest_pad));
            continue;
        }
        para.push(line.to_string());
        i += 1;
    }
    flush(&mut para, &mut out);
    while out.last().is_some_and(|l| l.width() == 0) {
        out.pop();
    }
    out
}

/// The colour of an alert type, as GitHub and GitLab draw them.
fn alert_color(label: &str) -> Color {
    match label {
        "Note" => Color::Blue,
        "Tip" => Color::Green,
        "Important" => Color::Magenta,
        "Warning" => Color::Yellow,
        _ => Color::Red,
    }
}

/// An alert: its label (and title) in bold and the type's colour, then the body rendered
/// as ordinary Markdown, not as a quotation, with a bar of that colour beside it all.
fn alert_lines(label: &str, title: &str, body: &[String], width: usize) -> Vec<Line<'static>> {
    let color = alert_color(label);
    let bar = || vec![Span::styled("▎ ", Style::new().fg(color))];
    let head = if title.is_empty() {
        label.to_string()
    } else {
        format!("{label}: {title}")
    };
    let style = Style::new().fg(color).add_modifier(Modifier::BOLD);
    let mut out = wrap(inline(&head, style), width, bar(), bar());
    for l in render(&body.join("\n"), width.saturating_sub(2).max(10)) {
        let mut spans = bar();
        spans.extend(l.spans);
        out.push(Line::from(spans));
    }
    out
}

/// Join paragraph lines with spaces, keeping hard breaks (two trailing spaces or a
/// backslash) as newlines.
fn join_para(lines: &[String]) -> String {
    let mut s = String::new();
    for (k, l) in lines.iter().enumerate() {
        let hard = l.ends_with("  ") || l.ends_with('\\');
        let t = l.trim();
        let t = if hard {
            t.trim_end_matches('\\').trim_end()
        } else {
            t
        };
        s.push_str(t);
        if k + 1 < lines.len() {
            s.push(if hard { '\n' } else { ' ' });
        }
    }
    s
}

fn heading_lines(level: usize, text: &str, width: usize) -> Vec<Line<'static>> {
    let base = match level {
        1 => Style::new()
            .fg(ACCENT)
            .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        2 => Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        _ => Style::new().add_modifier(Modifier::BOLD),
    };
    wrap(inline(text, base), width, vec![], vec![])
}

fn table(rows: &[Vec<String>], align: &[Align], width: usize) -> Vec<Line<'static>> {
    let cols = rows
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(0)
        .max(align.len());
    let cells: Vec<Vec<Vec<Span<'static>>>> = rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let base = if r == 0 {
                Style::new().add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            (0..cols)
                .map(|c| inline(row.get(c).map(String::as_str).unwrap_or(""), base))
                .collect()
        })
        .collect();
    let w = |spans: &[Span]| spans.iter().map(Span::width).sum::<usize>();
    let unwrapped = width >= UNWRAPPED;
    let widths: Vec<usize> = (0..cols)
        .map(|c| cells.iter().map(|r| w(&r[c])).max().unwrap_or(0))
        .map(|n| {
            if unwrapped {
                n.min(COLUMN_UNWRAPPED)
            } else {
                n
            }
        })
        .collect();
    let mut out = Vec::new();
    for (r, row) in cells.into_iter().enumerate() {
        let mut spans = Vec::new();
        for (c, cell) in row.into_iter().enumerate() {
            if c > 0 {
                spans.push(Span::styled(" │ ", dim()));
            }
            let gap = widths[c].saturating_sub(w(&cell));
            let (l, rgt) = match align.get(c).copied().unwrap_or(Align::Left) {
                Align::Left => (0, gap),
                Align::Right => (gap, 0),
                Align::Center => (gap / 2, gap - gap / 2),
            };
            spans.push(Span::raw(" ".repeat(l)));
            spans.extend(cell);
            // Blanks after the last cell align nothing; wrapped, they were empty rows.
            if !(unwrapped && c + 1 == cols) {
                spans.push(Span::raw(" ".repeat(rgt)));
            }
        }
        out.push(Line::from(spans));
        if r == 0 {
            let sep: Vec<String> = widths.iter().map(|&n| "─".repeat(n)).collect();
            out.push(Line::styled(sep.join("─┼─"), dim()));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Inline

#[derive(Clone, Copy, Default)]
struct Fmt {
    bold: bool,
    italic: bool,
    strike: bool,
}

impl Fmt {
    fn style(self, base: Style) -> Style {
        let mut s = base;
        if self.bold {
            s = s.add_modifier(Modifier::BOLD);
        }
        if self.italic {
            s = s.add_modifier(Modifier::ITALIC);
        }
        if self.strike {
            s = s.add_modifier(Modifier::CROSSED_OUT);
        }
        s
    }
}

/// Inline Markdown to styled spans. A newline in `text` is a hard line break.
fn inline(text: &str, base: Style) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut cur = String::new();
    let mut f = Fmt::default();
    let b = text.as_bytes();
    let mut i = 0;
    let flush = |cur: &mut String, out: &mut Vec<Span<'static>>, f: Fmt| {
        if !cur.is_empty() {
            out.push(Span::styled(std::mem::take(cur), f.style(base)));
        }
    };
    let prev_char = |i: usize| text[..i].chars().next_back();
    while i < b.len() {
        let c = b[i];
        match c {
            b'\\' if b.get(i + 1).is_some_and(|n| n.is_ascii_punctuation()) => {
                cur.push(b[i + 1] as char);
                i += 2;
            }
            // A `<` as text, as one before `tyr-` is written.
            b'&' if text[i..].starts_with("&lt;") => {
                cur.push('<');
                i += 4;
            }
            b'`' => {
                let n = b[i..].iter().take_while(|&&x| x == b'`').count();
                let open = i + n;
                let mut j = open;
                let mut close = None;
                while j < b.len() {
                    if b[j] == b'`' {
                        let m = b[j..].iter().take_while(|&&x| x == b'`').count();
                        if m == n {
                            close = Some(j);
                            break;
                        }
                        j += m;
                    } else {
                        j += 1;
                    }
                }
                match close {
                    Some(j) => {
                        flush(&mut cur, &mut out, f);
                        let mut code = &text[open..j];
                        if code.len() > 2 && code.starts_with(' ') && code.ends_with(' ') {
                            code = &code[1..code.len() - 1];
                        }
                        out.push(Span::styled(code.to_string(), base.patch(code_style())));
                        i = j + n;
                    }
                    None => {
                        cur.push_str(&text[i..open]);
                        i = open;
                    }
                }
            }
            b'*' | b'_' => {
                let n = b[i..].iter().take_while(|&&x| x == c).count();
                let before = prev_char(i);
                let after = text[i + n..].chars().next();
                let can_open = after.is_some_and(|a| !a.is_whitespace());
                let can_close = before.is_some_and(|p| !p.is_whitespace());
                // Intraword underscores (snake_case) are not emphasis.
                let intraword = c == b'_';
                let can_open =
                    can_open && !(intraword && before.is_some_and(char::is_alphanumeric));
                let can_close =
                    can_close && !(intraword && after.is_some_and(char::is_alphanumeric));
                let marker = &text[i..i + n];
                let rest = &text[i + n..];
                let mut used = 0;
                let toggle = |len: usize, on: &mut bool| -> bool {
                    let m = &marker[..len];
                    if (*on && can_close) || (!*on && can_open && rest.contains(m)) {
                        *on = !*on;
                        true
                    } else {
                        false
                    }
                };
                let mut nf = f;
                if n >= 2 && toggle(2, &mut nf.bold) {
                    used += 2;
                }
                if n - used >= 1 && toggle(1, &mut nf.italic) {
                    used += 1;
                }
                if used == 0 {
                    cur.push_str(marker);
                    i += n;
                } else {
                    flush(&mut cur, &mut out, f);
                    f = nf;
                    cur.push_str(&marker[used..]);
                    i += n;
                }
            }
            b'~' if b.get(i + 1) == Some(&b'~') => {
                if f.strike || text[i + 2..].contains("~~") {
                    flush(&mut cur, &mut out, f);
                    f.strike = !f.strike;
                } else {
                    cur.push_str("~~");
                }
                i += 2;
            }
            b'!' if b.get(i + 1) == Some(&b'[') => match link(text, i + 1) {
                Some((alt, _, end)) => {
                    flush(&mut cur, &mut out, f);
                    out.push(Span::styled(format!("[image: {alt}]"), dim()));
                    i = end;
                }
                None => {
                    cur.push('!');
                    i += 1;
                }
            },
            b'[' if footnote_ref(text, i).is_some() => {
                let (n, len) = footnote_ref(text, i).expect("checked");
                flush(&mut cur, &mut out, f);
                out.push(Span::styled(format!("[{n}]"), base.fg(ACCENT)));
                i += len;
            }
            b'[' => match link(text, i) {
                Some((label, url, end)) => {
                    flush(&mut cur, &mut out, f);
                    let style = f
                        .style(base)
                        .fg(Color::Blue)
                        .add_modifier(Modifier::UNDERLINED);
                    let label = if label.is_empty() { url.clone() } else { label };
                    let spans = inline(&label, Style::new());
                    let shown: String = spans.iter().map(|s| s.content.as_ref()).collect();
                    note_link(&shown, &url);
                    for s in spans {
                        out.push(Span::styled(s.content.into_owned(), s.style.patch(style)));
                    }
                    i = end;
                }
                None => {
                    cur.push('[');
                    i += 1;
                }
            },
            b'$' if inline_math(&text[i..]).is_some() => {
                let (formula, n) = inline_math(&text[i..]).expect("checked");
                flush(&mut cur, &mut out, f);
                out.push(Span::styled(
                    formula.to_string(),
                    base.patch(code_style()).add_modifier(Modifier::ITALIC),
                ));
                i += n;
            }
            b'h' | b'w'
                if prev_char(i).is_none_or(|p| p.is_whitespace() || "*_~(".contains(p))
                    && bare_url(&text[i..]).is_some() =>
            {
                let n = bare_url(&text[i..]).expect("checked");
                let shown = &text[i..i + n];
                let url = if shown.starts_with("www.") {
                    format!("http://{shown}")
                } else {
                    shown.to_string()
                };
                flush(&mut cur, &mut out, f);
                note_link(shown, &url);
                out.push(Span::styled(
                    shown.to_string(),
                    f.style(base)
                        .fg(Color::Blue)
                        .add_modifier(Modifier::UNDERLINED),
                ));
                i += n;
            }
            b'<' if text[i + 1..].starts_with("http") => match text[i..].find('>') {
                Some(e) => {
                    flush(&mut cur, &mut out, f);
                    note_link(&text[i + 1..i + e], &text[i + 1..i + e]);
                    out.push(Span::styled(
                        text[i + 1..i + e].to_string(),
                        f.style(base)
                            .fg(Color::Blue)
                            .add_modifier(Modifier::UNDERLINED),
                    ));
                    i += e + 1;
                }
                None => {
                    cur.push('<');
                    i += 1;
                }
            },
            _ => {
                let ch = text[i..].chars().next().unwrap_or(' ');
                cur.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    flush(&mut cur, &mut out, f);
    out
}

/// The label above a code block: its info string, saying for math and diagrams that the
/// source is shown where GitHub and GitLab draw it.
fn fence_label(info: &str) -> String {
    match info.split_whitespace().next().unwrap_or("") {
        "math" => "math (source)".to_string(),
        "mermaid" => "mermaid diagram (source; GitHub and GitLab draw it)".to_string(),
        "plantuml" => "plantuml diagram (source; GitLab draws it)".to_string(),
        _ => info.to_string(),
    }
}

/// Inline math at the start of `text` (a `$`), as GitHub and GitLab find it: `$…$` with no
/// space inside either `$` and no digit after the closing one, the closing one being the
/// next `$`, or GitLab's ``$`…`$``.
/// Gives (the formula, length with the delimiters).
fn inline_math(text: &str) -> Option<(&str, usize)> {
    if let Some(rest) = text.strip_prefix("$`") {
        let end = rest.find("`$")?;
        return (end > 0).then(|| (&rest[..end], end + 4));
    }
    let rest = text.strip_prefix('$')?;
    if rest.starts_with(|c: char| c.is_whitespace() || c == '$') {
        return None;
    }
    let b = rest.as_bytes();
    let mut j = 0;
    while j < b.len() {
        match b[j] {
            b'\\' => j += 1,
            // The next `$` closes the formula, or the `$` was not math.
            b'$' => {
                let closes = !(b[j - 1] as char).is_whitespace()
                    && !b.get(j + 1).is_some_and(u8::is_ascii_digit);
                return closes.then(|| (&rest[..j], j + 2));
            }
            _ => {}
        }
        j += 1;
    }
    None
}

/// The length of a bare web address at the start of `text`, as GitHub and GitLab find
/// them: `https://`, `http://` or `www.` and a name, up to a space or `<`, without the
/// punctuation that ends a sentence or an unbalanced closing parenthesis.
fn bare_url(text: &str) -> Option<usize> {
    let prefix = ["https://", "http://", "www."]
        .iter()
        .find(|p| text.starts_with(*p))?;
    if !text[prefix.len()..]
        .chars()
        .next()
        .is_some_and(char::is_alphanumeric)
    {
        return None;
    }
    let mut end = text
        .find(|c: char| c.is_whitespace() || c == '<')
        .unwrap_or(text.len());
    loop {
        let u = &text[..end];
        let last = u.chars().next_back()?;
        if "?!.,:*_~'\"".contains(last)
            || (last == ')' && u.matches(')').count() > u.matches('(').count())
        {
            end -= last.len_utf8();
        } else {
            break;
        }
    }
    (end > prefix.len()).then_some(end)
}

/// The byte of the `)` closing a link's address in `s` (what follows its `(`), counting
/// balanced parentheses in it (`x_(1).png`).
fn address_end(s: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (k, c) in s.bytes().enumerate() {
        match c {
            b'(' => depth += 1,
            b')' if depth == 0 => return Some(k),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// A link `[label](url)` starting at `start` (the `[`): (label, url, index after it).
fn link(text: &str, start: usize) -> Option<(String, String, usize)> {
    let b = text.as_bytes();
    let mut depth = 0;
    let mut j = start;
    let close = loop {
        match b.get(j)? {
            b'\\' => j += 1,
            // Brackets in code are text.
            b'`' => {
                let n = b[j..].iter().take_while(|&&c| c == b'`').count();
                let ends = text[j + n..].find(&text[j..j + n]);
                j += n - 1 + ends.map_or(0, |e| e + n);
            }
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    break j;
                }
            }
            _ => {}
        }
        j += 1;
    };
    if b.get(close + 1) != Some(&b'(') {
        return None;
    }
    let end = close + 2 + address_end(&text[close + 2..])?;
    let url = text[close + 2..end]
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_string();
    Some((text[start + 1..close].to_string(), url, end + 1))
}

// ---------------------------------------------------------------------------------------------
// Wrapping

/// Word-wrap styled spans to `width` columns. `first` starts the first line, `rest` the
/// following ones (for bullets and hanging indents). A `\n` in the text breaks the line.
fn wrap(
    spans: Vec<Span<'static>>,
    width: usize,
    first: Vec<Span<'static>>,
    rest: Vec<Span<'static>>,
) -> Vec<Line<'static>> {
    let pw = |p: &[Span]| p.iter().map(Span::width).sum::<usize>();
    let mut lines: Vec<Line<'static>> = Vec::new();
    let mut cur: Vec<Span<'static>> = first.clone();
    let mut cur_w = pw(&first);
    let mut has_text = false;
    let mut pending_space: Option<Style> = None;
    let mut newline = |cur: &mut Vec<Span<'static>>, cur_w: &mut usize, has_text: &mut bool| {
        lines.push(Line::from(merge(std::mem::take(cur))));
        *cur = rest.clone();
        *cur_w = pw(&rest);
        *has_text = false;
    };
    for span in spans {
        let style = span.style;
        let content = span.content.into_owned();
        for (k, segment) in content.split('\n').enumerate() {
            if k > 0 {
                newline(&mut cur, &mut cur_w, &mut has_text);
                pending_space = None;
            }
            let mut word = String::new();
            let mut chars = segment.chars().peekable();
            loop {
                let c = chars.next();
                let at_space = c.is_none_or(char::is_whitespace);
                if at_space && !word.is_empty() {
                    let ww = Span::raw(word.as_str()).width();
                    let sp = usize::from(pending_space.is_some() && has_text);
                    if has_text && cur_w + sp + ww > width {
                        newline(&mut cur, &mut cur_w, &mut has_text);
                    } else if let Some(s) = pending_space.filter(|_| has_text) {
                        cur.push(Span::styled(" ", s));
                        cur_w += 1;
                    }
                    pending_space = None;
                    // A word longer than a line is cut.
                    let mut w = std::mem::take(&mut word);
                    while cur_w + Span::raw(w.as_str()).width() > width && w.chars().count() > 1 {
                        let room = width.saturating_sub(cur_w).max(1);
                        let cut: String = w.chars().take(room).collect();
                        w = w.chars().skip(room).collect();
                        cur.push(Span::styled(cut, style));
                        newline(&mut cur, &mut cur_w, &mut has_text);
                    }
                    cur_w += Span::raw(w.as_str()).width();
                    cur.push(Span::styled(w, style));
                    has_text = true;
                }
                match c {
                    None => break,
                    Some(c) if c.is_whitespace() => pending_space = Some(style),
                    Some(c) => word.push(c),
                }
            }
        }
    }
    if has_text || lines.is_empty() {
        lines.push(Line::from(merge(cur)));
    }
    lines
}

/// Join neighbouring spans of the same style.
fn merge(spans: Vec<Span<'static>>) -> Vec<Span<'static>> {
    let mut out: Vec<Span<'static>> = Vec::new();
    for s in spans {
        match out.last_mut() {
            Some(l) if l.style == s.style => l.content.to_mut().push_str(&s.content),
            _ => out.push(s),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| {
                l.spans
                    .iter()
                    .map(|s| s.content.as_ref())
                    .collect::<String>()
            })
            .collect()
    }

    fn find<'a>(lines: &'a [Line<'static>], s: &str) -> &'a Span<'static> {
        lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .find(|sp| sp.content.contains(s))
            .unwrap_or_else(|| panic!("no span with {s:?} in {:?}", text(lines)))
    }

    /// <tyr-item id="2de5bdc5-4388-4d11-96ec-202d128e0d64" type="unittest">
    /// Markdown renders headings, emphasis, code, links, lists with hanging indents,
    /// quotes, tables and rules, wrapped to the width.
    /// <tyr-link type="verifies" target="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn renders_markdown() {
        let md = "# Brake latency\n\nThe controller **shall** apply the brakes *within* `20 ms`\nof a pedal press, see [the spec](http://x/y).\n\n- first item that is long enough to wrap around\n  continued here\n  - nested\n- [x] done\n1. one\n\n> quoted *text*\n\n| Signal | Max |\n|---|---:|\n| pedal | 20 |\n| light | 100 |\n\n---\n\n```rust\nlet a = **not bold**;\n```\nSetext\n======\nsnake_case_name and a_b stay plain, 2 * 3 * 4 too.";
        let lines = render(md, 40);
        let t = text(&lines);
        assert_eq!(t[0], "Brake latency");
        let h = find(&lines, "Brake latency");
        assert!(
            h.style
                .add_modifier
                .contains(Modifier::BOLD | Modifier::UNDERLINED)
        );
        assert!(
            find(&lines, "shall")
                .style
                .add_modifier
                .contains(Modifier::BOLD)
        );
        assert!(
            find(&lines, "within")
                .style
                .add_modifier
                .contains(Modifier::ITALIC)
        );
        assert_eq!(find(&lines, "20 ms").style.fg, Some(Color::Yellow));
        assert!(
            find(&lines, "spec")
                .style
                .add_modifier
                .contains(Modifier::UNDERLINED)
        );
        assert!(
            !t.iter()
                .filter(|l| !l.starts_with('▏'))
                .any(|l| l.contains("**") || l.contains("](")),
            "{t:#?}"
        );
        // Paragraph lines are joined and rewrapped; nothing is wider than the pane.
        assert!(
            t.iter()
                .filter(|l| !l.starts_with('▏'))
                .all(|l| Span::raw(l.as_str()).width() <= 40),
            "{t:#?}"
        );
        // Bullets with hanging indents.
        let b = t.iter().position(|l| l.starts_with("• first")).unwrap();
        assert!(
            t[b + 1].starts_with("  ") && !t[b + 1].trim().is_empty(),
            "{t:#?}"
        );
        assert!(t.iter().any(|l| l.contains("continued here")));
        assert!(t.iter().any(|l| l.starts_with("  ◦ nested")), "{t:#?}");
        assert!(t.iter().any(|l| l.starts_with("☑ done")), "{t:#?}");
        assert!(t.iter().any(|l| l.starts_with("1. one")), "{t:#?}");
        assert!(t.iter().any(|l| l.starts_with("▎ quoted text")), "{t:#?}");
        // Tables are aligned, the second column to the right.
        assert!(t.iter().any(|l| l == "Signal │ Max"), "{t:#?}");
        assert!(t.iter().any(|l| l == "pedal  │  20"), "{t:#?}");
        assert!(t.iter().any(|l| l.starts_with("───") && l.contains('┼')));
        assert!(t.iter().any(|l| l == &"─".repeat(40)));
        // Code blocks are shown as written.
        assert!(t.iter().any(|l| l == "▏ let a = **not bold**;"), "{t:#?}");
        assert!(
            find(&lines, "Setext")
                .style
                .add_modifier
                .contains(Modifier::UNDERLINED)
        );
        assert!(
            t.join(" ")
                .contains("snake_case_name and a_b stay plain, 2 * 3 * 4 too."),
            "{t:#?}"
        );
    }

    /// <tyr-item id="a277fcf4-cbdb-405b-9398-8bdf2535b7be" type="unittest">
    /// Alerts: each type in its colour, in any case, with a GitLab title, the body rendered
    /// as Markdown (a list) and not italic, beside a bar; an unknown type stays a quote.
    /// <tyr-link type="verifies" target="6aa6b00d-7adb-4937-ba28-cf19c78fad6d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn renders_alerts() {
        let md = "> [!WARNING] Safety review\n> Changes **need** a review:\n>\n> - one\n> - two\n\n> [!tip]\n> Lower case.\n\n> [!TODO]\n> Not an alert.";
        let lines = render(md, 40);
        let t = text(&lines);
        assert_eq!(t[0], "▎ Warning: Safety review", "{t:#?}");
        let head = find(&lines, "Warning: Safety review");
        assert_eq!(head.style.fg, Some(Color::Yellow));
        assert!(head.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(lines[0].spans[0].style.fg, Some(Color::Yellow));
        assert!(
            t.contains(&"▎ Changes need a review:".to_string()),
            "{t:#?}"
        );
        assert!(t.contains(&"▎ • one".to_string()), "{t:#?}");
        assert!(
            !find(&lines, "a review:")
                .style
                .add_modifier
                .contains(Modifier::ITALIC)
        );
        assert!(t.contains(&"▎ Tip".to_string()), "{t:#?}");
        assert_eq!(find(&lines, "Tip").style.fg, Some(Color::Green));
        for (kind, color) in [
            ("NOTE", Color::Blue),
            ("IMPORTANT", Color::Magenta),
            ("CAUTION", Color::Red),
        ] {
            let l = render(&format!("> [!{kind}]\n> x"), 40);
            assert_eq!(l[0].spans[1].style.fg, Some(color), "{kind}");
        }
        // Not an alert type: an ordinary, italic quote, shown as written.
        assert!(t.contains(&"▎ [!TODO] Not an alert.".to_string()), "{t:#?}");
        assert!(
            find(&lines, "Not an alert")
                .style
                .add_modifier
                .contains(Modifier::ITALIC)
        );
    }

    /// <tyr-item id="d6187212-034e-400f-879c-0161017555cf" type="unittest">
    /// Footnotes: references numbered in order of first use, the definitions (with their
    /// continuation lines and Markdown) listed at the end under a rule; a reference without
    /// a definition stays as written, a definition without a reference is still listed,
    /// and a definition inside a code block is code.
    /// <tyr-link type="verifies" target="18136c26-7321-408c-929d-56444739123f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn renders_footnotes() {
        let md = "Brakes shall engage[^x] within a time[^iso].\n\nSee[^iso] and [^nope].\n\n> [!NOTE]\n> In a note[^x].\n\n```\n[^code]: not a note\n```\n\n[^iso]: ISO 26262,\n  part 4.\n[^x]: Very *fast*, see [the spec](http://a).\n[^unused]: Never referenced.";
        let lines = render(md, 60);
        let t = text(&lines);
        assert_eq!(t[0], "Brakes shall engage[1] within a time[2].", "{t:#?}");
        assert_eq!(find(&lines, "[1]").style.fg, Some(ACCENT));
        assert!(t.contains(&"See[2] and [^nope].".to_string()), "{t:#?}");
        assert!(t.contains(&"▎ In a note[1].".to_string()), "{t:#?}");
        assert!(t.contains(&"▏ [^code]: not a note".to_string()), "{t:#?}");
        let rule = t.iter().position(|l| l == "────────").expect("a rule");
        assert_eq!(
            &t[rule + 1..],
            [
                "1. Very fast, see the spec.",
                "2. ISO 26262, part 4.",
                "3. Never referenced."
            ],
            "{t:#?}"
        );
        assert!(
            find(&lines, "fast")
                .style
                .add_modifier
                .contains(Modifier::ITALIC)
        );
        // No footnotes: nothing added; and the state does not leak into the next text.
        let t = text(&render("Plain [^x] text.", 60));
        assert_eq!(t, ["Plain [^x] text."]);
    }

    /// <tyr-item id="92378bea-0f70-4203-bd31-30eeebc24826" type="unittest">
    /// Bare web addresses are links, without trailing punctuation or an unbalanced
    /// parenthesis, also in emphasis; `www.` opens with `http://`; addresses in code, in
    /// the middle of a word or without a name stay text.
    /// <tyr-link type="verifies" target="bbd3e950-da7a-4ddb-b17c-029215dbca32"></tyr-link>
    /// </tyr-item>
    #[test]
    fn bare_web_addresses() {
        assert_eq!(bare_url("https://a.b/c."), Some(13));
        assert_eq!(bare_url("https://a.b/(c)"), Some(15));
        assert_eq!(bare_url("https://a.b/c)."), Some(13));
        assert_eq!(bare_url("www.a.b, more"), Some(7));
        assert_eq!(bare_url("http://a<b"), Some(8));
        assert_eq!(bare_url("https:// x"), None);
        assert_eq!(bare_url("www."), None);
        assert_eq!(bare_url("when"), None);
        let md = "See https://a.b/c. Or (www.d.e) and **https://f.g** but `https://h.i` and xhttps://j.k stay.";
        let (lines, links) = render_links(md, 200);
        assert_eq!(
            links,
            [
                ("https://a.b/c".to_string(), "https://a.b/c".to_string()),
                ("www.d.e".to_string(), "http://www.d.e".to_string()),
                ("https://f.g".to_string(), "https://f.g".to_string()),
            ]
        );
        assert!(is_link(find(&lines, "https://a.b/c").style));
        let bold = find(&lines, "https://f.g").style;
        assert!(is_link(bold) && bold.add_modifier.contains(Modifier::BOLD));
        assert_eq!(
            text(&lines),
            [
                "See https://a.b/c. Or (www.d.e) and https://f.g but https://h.i and xhttps://j.k stay."
            ]
        );
    }

    /// <tyr-item id="981fba2e-0688-4217-ae1f-908807b5d4ee" type="unittest">
    /// Math is shown as its source without delimiters, in code colour and italic, by the
    /// dollar rules that keep prices text; `$$` and ```math blocks, and Mermaid and
    /// PlantUML diagrams, are code blocks labelled as source.
    /// <tyr-link type="verifies" target="888cb8d6-80bd-45eb-ac2d-1073be2d751d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn math_and_diagrams() {
        assert_eq!(inline_math("$a+b$ x"), Some(("a+b", 5)));
        assert_eq!(inline_math("$`a $ b`$"), Some(("a $ b", 9)));
        assert_eq!(inline_math("$ a$"), None);
        assert_eq!(inline_math("$a $"), None);
        assert_eq!(inline_math("$5 and $10"), None);
        assert_eq!(inline_math("$$"), None);
        let md = "The time $t_{brake} \\le 150$ ms, costing $5 and $10, or $`x^2`$.\n\n$$\nt = d / v\n$$\n\n```math\na^2\n```\n\n```mermaid\nstateDiagram-v2\n```\n\n```plantuml\n@startuml\n```";
        let lines = render(md, 200);
        let t = text(&lines);
        assert_eq!(
            t[0],
            "The time t_{brake} \\le 150 ms, costing $5 and $10, or x^2."
        );
        let m = find(&lines, "t_{brake}").style;
        assert_eq!(m.fg, Some(Color::Yellow));
        assert!(m.add_modifier.contains(Modifier::ITALIC));
        let label = |l: &str| {
            t.iter()
                .position(|x| x == l)
                .unwrap_or_else(|| panic!("{l}: {t:#?}"))
        };
        let a = label("  math (source)");
        assert_eq!(t[a + 1], "▏ t = d / v");
        assert!(
            t.iter().filter(|l| *l == "  math (source)").count() == 2,
            "{t:#?}"
        );
        let d = label("  mermaid diagram (source; GitHub and GitLab draw it)");
        assert_eq!(t[d + 1], "▏ stateDiagram-v2");
        label("  plantuml diagram (source; GitLab draws it)");
        assert!(!t.iter().any(|l| l.contains("$$")), "{t:#?}");
    }

    /// <tyr-item id="693fcfd4-e21b-4c45-b133-b5788a12f2b8" type="unittest">
    /// Emphasis, code and link markers that are never closed are shown as the text they
    /// are, and `&lt;`, as a tyr tag is written that is text, as `<`.
    /// <tyr-link type="verifies" target="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unclosed_markers_are_text() {
        let t = text(&render("a **b and `c and [d", 80));
        assert_eq!(t, ["a **b and `c and [d"]);
        let t = text(&render("a &lt;tyr-item> `&lt;`", 80));
        assert_eq!(t, ["a <tyr-item> &lt;"]);
    }

    /// <tyr-item id="3581c8a1-9252-42f1-9c3f-f47dd6bb391e" type="unittest">
    /// A link's label with a bracket in a code span, as a title gives it, is read whole.
    /// <tyr-link type="verifies" target="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_label_with_a_bracket_in_code() {
        let lines = render(r"[R-1: Ends at `]` \[°C\]](r.md#x) now", 80);
        assert_eq!(text(&lines), ["R-1: Ends at ] [°C] now"]);
    }
}
