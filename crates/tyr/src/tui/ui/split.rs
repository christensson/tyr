//! The drawing of a split (`app/split.rs`): the pieces, or the links, with their answers, and
//! below them, or beside them on a wide terminal, both texts and the link's item.

use super::*;
use crate::tui::app::split::{Splitting, Step};
use crate::tui::document::plain_lines;
use tyr_core::api::split::Way;
use tyr_core::api::split::form::ShownLink;
use tyr_core::api::split::pieces::Answer;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// From this many columns the texts stand beside the list.
const BESIDE: u16 = 110;
/// The width of the mark and the answer before a row.
const MARK: usize = 9;

const FAINT: Style = Style::new().fg(Color::DarkGray);
const WARN: Style = Style::new().fg(Color::Yellow);

/// `text` in `width` columns, cut with `…`.
fn cut(text: &str, width: usize) -> String {
    if text.width() <= width {
        return text.to_string();
    }
    let (mut out, mut used) = (String::new(), 0);
    for c in text.chars() {
        used += c.width().unwrap_or(0);
        if used + 1 > width {
            break;
        }
        out.push(c);
    }
    out + "…"
}

/// `▶ NEW    ` before a row: told by the word, not by the colour alone.
fn mark(selected: bool, answer: Option<Answer>) -> Vec<Span<'static>> {
    let (word, style) = match answer {
        None => ("?", WARN),
        Some(Answer::Stays) => ("stays", Style::new()),
        Some(Answer::New) => ("NEW", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)),
        Some(Answer::Both) => ("both", Style::new().fg(ACCENT)),
    };
    let at = if selected { "▶ " } else { "  " };
    vec![Span::raw(at), Span::styled(format!("{word:<7}"), style)]
}

/// The boxes of link `k`, a mark before the one selected: `▸[x] SW-13   [ ] 1   [x] 2`.
fn boxes(s: &Splitting, k: usize) -> String {
    let mut parts = vec![(s.form.name(), None)];
    let ones = s.form.ones().into_iter().enumerate();
    parts.extend(ones.map(|(n, one)| ((n + 1).to_string(), Some(one))));
    let shown = parts.into_iter().enumerate().map(|(n, (name, one))| {
        let at = if n == s.part { "▸" } else { " " };
        let on = if s.form.is_about(k, one) { "x" } else { " " };
        // None of it is broken over two lines.
        format!("{at}[{on}]\u{a0}{name}").replace(' ', "\u{a0}")
    });
    shown.collect::<Vec<_>>().join("  ")
}

/// The rows of the list in `width` columns, and which of them are the selected one's: that is
/// written whole, any other on one line.
fn rows(s: &Splitting, width: usize) -> (Vec<Line<'static>>, std::ops::Range<usize>) {
    let wide = width.saturating_sub(MARK).max(10);
    // An own link is told by its type and target: its file gives way to them.
    let needs = |k: usize| match (s.step, s.form.shown.links.get(k)) {
        (Step::Links, Some(l)) if l.link.way != Way::To => l.words().width().max(20),
        _ => 20,
    };
    let ones = s.form.ones();
    let texts: Vec<(String, String)> = match s.step {
        Step::Links => (s.form.shown.links.iter().enumerate())
            .map(|(k, l)| {
                let from = &l.link.from;
                let (note, name) = match l.link.way {
                    Way::To => (format!("{}  {}", l.link.link_type, from.file), l.name()),
                    // Read from the item, as its own.
                    _ => (from.file.clone(), l.whole()),
                };
                let about = (ones.iter().enumerate())
                    .filter(|(_, one)| s.form.is_about(k, Some(**one)))
                    .map(|(n, _)| (n + 1).to_string());
                let about: Vec<String> = about.collect();
                match (s.form.each, k == s.at) {
                    (true, true) => (name, boxes(s, k)),
                    (true, false) if !about.is_empty() => {
                        (name, format!("new {}  {note}", about.join(", ")))
                    }
                    _ => (name, note),
                }
            })
            .collect(),
        _ => (s.form.pieces().iter().enumerate())
            .map(|(k, p)| {
                let text = s.form.shown.text[p.range.clone()].trim().to_string();
                let note = match ones.iter().position(|one| *one == k) {
                    Some(n) => format!("new item {}", n + 1),
                    None if p.leads => "leads the list".into(),
                    None => String::new(),
                };
                (text, note)
            })
            .collect(),
    };
    let answers: Vec<Option<Answer>> = match s.step {
        Step::Links => (0..texts.len()).map(|k| s.form.said(k)).collect(),
        _ => s.form.answers().into_iter().map(Some).collect(),
    };
    let (mut lines, mut at) = (Vec::new(), 0..0);
    let asked = |k: &usize| s.step != Step::Links || s.form.asks(*k);
    for (k, ((text, note), answer)) in texts.iter().zip(&answers).enumerate() {
        if !asked(&k) {
            continue;
        }
        let selected = k == s.at;
        let style = match selected {
            true => Style::new().add_modifier(Modifier::BOLD),
            false => Style::new(),
        };
        let beside = if note.is_empty() { 0 } else { note.width() + 2 };
        let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let from = lines.len();
        let room = wide.saturating_sub(beside);
        let first = mark(selected, *answer);
        let boxes = selected && s.step == Step::Links && s.form.each;
        if !selected || !boxes && one.width() <= room {
            // What does not fit of the note goes before what the row says.
            let (text, note) = match room < needs(k) {
                true => (cut(&one, wide), String::new()),
                false => (cut(&one, room), note.clone()),
            };
            let gap = wide.saturating_sub(text.width() + note.width());
            let mut spans = first;
            spans.push(Span::styled(text, style));
            if !note.is_empty() {
                spans.push(Span::raw(" ".repeat(gap)));
                spans.push(Span::styled(note, FAINT));
            }
            lines.push(Line::from(spans));
        } else {
            let mut whole = plain_lines(text, wide, style);
            if !note.is_empty() {
                let style = if boxes { Style::new() } else { FAINT };
                whole.extend(plain_lines(note, wide, style));
            }
            for (n, l) in whole.into_iter().enumerate() {
                let mut spans = match n {
                    0 => first.clone(),
                    _ => vec![Span::raw(" ".repeat(MARK))],
                };
                spans.extend(l.spans.into_iter().map(|x| x.patch_style(l.style)));
                lines.push(Line::from(spans));
            }
        }
        if selected {
            at = from..lines.len();
        }
    }
    (lines, at)
}

/// One of the two texts under its name, whole or its first `most` lines.
fn text(name: String, text: &str, width: usize, most: Option<usize>) -> Vec<Line<'static>> {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut out = vec![Line::styled(cut(&name, width), bold)];
    let empty = text.trim().is_empty();
    let shown = if empty { "(nothing)" } else { text.trim() };
    let style = if empty { WARN } else { Style::new() };
    let mut lines = plain_lines(shown, width.saturating_sub(2), style);
    if let Some(most) = most.filter(|m| lines.len() > *m) {
        lines.truncate(most);
        if let Some(l) = lines.last_mut() {
            l.push_span(Span::raw(" …"));
        }
    }
    out.extend(lines.into_iter().map(|mut l| {
        l.spans.insert(0, Span::raw("  "));
        l
    }));
    out
}

/// What the item of a link says, with the code below it.
fn link(l: &ShownLink, width: usize) -> Vec<Line<'static>> {
    let from = &l.link.from;
    let mut out = vec![Line::styled(
        cut(&format!("{}  {}:{}", l.name(), from.file, from.line), width),
        Style::new().add_modifier(Modifier::BOLD),
    )];
    let body = l.text.trim();
    let plain = Style::new();
    if !body.is_empty() && body != from.title {
        out.extend(plain_lines(body, width, plain));
    }
    if let Some(c) = &l.code {
        let code = Style::new().fg(Color::Gray);
        out.extend((c.lines.iter()).map(|t| Line::styled(cut(&format!("  {t}"), width), code)));
        out.extend(c.more_lines().map(|m| Line::styled(m.to_string(), FAINT)));
    }
    out
}

pub(super) fn draw(f: &mut Frame, area: Rect, s: &Splitting) {
    let asked = Asked {
        error: s.error.as_deref(),
        other: Some("shift+tab: back"),
        back: s.step == Step::Look,
        ..Asked::default()
    };
    if s.leaving || !s.form.changed.is_empty() {
        return draw_said(f, area, s);
    }
    match &s.prompt {
        Some(Prompt::Pick(p)) => return draw_picker_at(f, area, p, &asked),
        Some(Prompt::Input(i)) => return draw_input_at(f, area, i, &asked),
        Some(Prompt::Look(l)) => return draw_look(f, area, l, &asked),
        None => {}
    }
    let links = s.step == Step::Links;
    let name = s.form.name();
    let title = match links {
        true => format!(" Split {name} {}: which part is each about? ", s.count()),
        false => format!(" Split {name} {}: what goes to the new one? ", s.count()),
    };
    let edit = if links { "" } else { "  e E: texts" };
    let back = if links { "  backspace: back" } else { "" };
    let more = if s.max.get() > 0 { "  pgdn: more" } else { "" };
    let give = match (s.form.each, links) {
        (true, true) => "← → space: tick  a all",
        (true, false) => "s stays  n new one  b both  o: one new item",
        (false, true) => "s stays  n new one  b both",
        (false, false) => "s stays  n new one  b both  o: one per piece",
    };
    let keys = format!(" {give}{edit}{more}  enter: ok{back}  esc: cancel ");
    let width = area.width.saturating_sub(2).min(170);
    let beside = width >= BESIDE;
    let inner = usize::from(width.saturating_sub(4));
    let (left, right) = match beside {
        true => (inner / 2 - 1, inner - inner / 2 - 1),
        false => (inner, inner),
    };
    let (mut list, at) = rows(s, left);
    let whole = (!beside && links).then_some(2);
    let mut below = Vec::new();
    let line = |t: String, style| plain_lines(&t, right, style);
    if links && !beside {
        below.extend((s.form.shown.links.get(s.at)).map_or(Vec::new(), |l| link(l, right)));
        below.push(Line::raw(""));
    }
    below.extend(text(format!("{name} keeps"), &s.form.keeps(), right, whole));
    let new = match s.new_name() {
        n if n == "the new one" => "The new one".to_string(),
        n => n,
    };
    if !s.form.each {
        below.extend(text(new, &s.form.takes(), right, whole));
    }
    for (n, k) in s.form.ones().into_iter().enumerate() {
        let name = format!("New item {} {}", n + 1, s.form.title_of(k));
        below.extend(text(name, &s.form.takes_of(k), right, whole));
    }
    if links && beside {
        below.push(Line::raw(""));
        below.extend((s.form.shown.links.get(s.at)).map_or(Vec::new(), |l| link(l, right)));
    }
    if !links {
        below.extend(s.form.notes().into_iter().flat_map(|n| line(n, WARN)));
    }
    // Always seen, under the list.
    let mut foot = error_lines(s.error.as_deref(), left as u16);
    if links {
        let lacks = s.form.lacks().into_iter();
        foot.extend(lacks.flat_map(|n| plain_lines(&n, left, WARN)));
        foot.extend((s.form.to_say()).map(|t| Line::styled(t, Style::new().fg(Color::Gray))));
        let elsewhere = s.form.elsewhere();
        foot.extend(
            elsewhere
                .into_iter()
                .flat_map(|e| plain_lines(&e, left, Style::new().fg(Color::Gray))),
        );
    }
    let room = usize::from(area.height.saturating_sub(4)).max(4);
    let most = match beside {
        true => room.saturating_sub(foot.len()),
        // The other half is for what the answer is about.
        false => (room.saturating_sub(foot.len()) / 2)
            .max(room.saturating_sub(foot.len() + 1 + below.len())),
    }
    .max(1);
    let shown = list.len().min(most);
    // The selected row whole, or from its start.
    let top = at.end.saturating_sub(shown).min(at.start);
    list = list.into_iter().skip(top).take(shown).collect();
    list.extend(foot);
    let height = match beside {
        true => list.len().max(below.len()).min(room),
        false => (list.len() + 1 + below.len()).min(room),
    };
    let r = popup(area, width, height as u16 + 2);
    f.render_widget(Clear, r);
    let b = block(cut(&title, usize::from(width).saturating_sub(4)), true)
        .title_bottom(Line::styled(cut(&keys, inner + 2), FAINT).right_aligned())
        .padding(ratatui::widgets::Padding::horizontal(1));
    let body = b.inner(r);
    f.render_widget(b, r);
    let part = match beside {
        true => {
            let [a, line, b] = Layout::horizontal([
                Constraint::Length(left as u16),
                Constraint::Length(2),
                Constraint::Min(1),
            ])
            .areas(body);
            let rule = vec![Line::styled("│", FAINT); usize::from(line.height)];
            f.render_widget(Paragraph::new(rule), line);
            f.render_widget(Paragraph::new(list), a);
            b
        }
        false => {
            let [a, line, b] = Layout::vertical([
                Constraint::Length(list.len() as u16),
                Constraint::Length(1),
                Constraint::Min(0),
            ])
            .areas(body);
            f.render_widget(Paragraph::new(list), a);
            let rule = "─".repeat(usize::from(line.width));
            f.render_widget(Paragraph::new(Line::styled(rule, FAINT)), line);
            b
        }
    };
    let max = (below.len() as u16).saturating_sub(part.height);
    s.max.set(max);
    f.render_widget(Paragraph::new(below).scroll((s.scroll.min(max), 0)), part);
}

/// What changed on disk, to be read first, or that Escape drops what was answered.
fn draw_said(f: &mut Frame, area: Rect, s: &Splitting) {
    let width = popup(area, (area.width * 3 / 5).max(60), 3).width;
    let inner = usize::from(width.saturating_sub(4)).max(1);
    let (lines, keys) = match s.leaving {
        true => (
            plain_lines("Escape again drops what you answered.", inner, WARN),
            " esc: drop it  any other key: go on ",
        ),
        false => {
            let mut lines = error_lines(s.error.as_deref(), inner as u16);
            for c in &s.form.changed {
                lines.extend(plain_lines(c, inner, Style::new()));
            }
            (lines, " enter: go on  esc: cancel ")
        }
    };
    let r = popup(area, width, lines.len() as u16 + 2);
    f.render_widget(Clear, r);
    let b = block(format!(" Split {} ", s.form.name()), true)
        .title_bottom(Line::styled(keys, FAINT).right_aligned())
        .padding(ratatui::widgets::Padding::horizontal(1));
    f.render_widget(Paragraph::new(lines).block(b), r);
}
