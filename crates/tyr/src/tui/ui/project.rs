//! The drawing of a project's page, beside its row in Browse.

use super::ui_results::style_of;
use super::*;
use crate::tui::project::places;
use tyr_core::api::how_far::HowFar;
use unicode_width::UnicodeWidthStr;

/// The width of the lines' names, with the space after them.
const NAMES: usize = 11;
/// Under this many columns a line's name stands above its rows.
const BESIDE: usize = 56;

/// Where a number stands in a row: from, width, which.
type At = (usize, usize, usize);
/// A row of the page, and where its numbers stand.
type Drawn = (Line<'static>, Vec<At>);

/// The page of project `k`.
pub(super) fn draw_project(f: &mut Frame, app: &App, k: usize, area: Rect) {
    let active = k == 0 && app.pane == Pane::Lists && matches!(app.mode, Mode::Browse);
    let b = block(" Project ", active).padding(ratatui::widgets::Padding::horizontal(1));
    let inner = b.inner(area);
    let width = inner.width as usize;
    let mut rows: Vec<Drawn> = Vec::new();
    let mut say = |text: &str, style: Style| {
        let lines = crate::tui::document::plain_lines(text, width, style);
        rows.extend(lines.into_iter().map(|l| (l, Vec::new())));
    };
    let faint = Style::new().fg(Color::DarkGray);
    for (n, text) in project_words(app, k).iter().enumerate() {
        match n {
            0 => say(text, Style::new().add_modifier(Modifier::BOLD)),
            _ => say(text, faint),
        }
    }
    let mut chosen = None;
    if k == 0 {
        say(" ", faint);
        match app.how_far() {
            Ok(h) => {
                chosen = app.project.chosen(&places(&h));
                rows.extend(page_rows(&h, width, chosen.filter(|_| active)));
            }
            Err(e) => say(&e, Style::new().fg(Color::Yellow)),
        }
    }
    let height = inner.height as usize;
    let max = rows.len().saturating_sub(height);
    let v = &app.project;
    v.max.set(max as u16);
    let mut top = usize::from(v.top.get()).min(max);
    let at = rows
        .iter()
        .position(|(_, ps)| ps.iter().any(|p| Some(p.2) == chosen));
    if v.follow.get()
        && height > 0
        && let Some(at) = at
    {
        top = match at {
            // With what stands above the first number.
            _ if chosen == Some(0) => 0,
            at if at < top => at,
            at if at >= top + height => at + 1 - height,
            _ => top,
        };
    }
    v.top.set(top as u16);
    let b = match (top > 0, top < max) {
        (false, false) => b,
        (above, below) => {
            let more = match (above, below) {
                (true, true) => "↑↓",
                (true, false) => "↑",
                _ => "↓",
            };
            b.title_bottom(Line::styled(format!(" {more} pgup/pgdn "), faint).right_aligned())
        }
    };
    let mut hits = app.hits.borrow_mut();
    hits.text = Some(inner);
    let mut lines = Vec::new();
    for (y, (line, ps)) in (rows.into_iter().skip(top).take(height)).enumerate() {
        hits.page.extend(ps.into_iter().map(|(x, w, n)| {
            let r = Rect::new(inner.x + x as u16, inner.y + y as u16, w as u16, 1);
            (r.intersection(inner), n)
        }));
        lines.push(line);
    }
    f.render_widget(Paragraph::new(lines).block(b), area);
}

/// What stands above the numbers of project `k`: its name, then which one it is; for another
/// project, all there is to say of it here.
fn project_words(app: &App, k: usize) -> Vec<String> {
    let snap = app.ws.snapshot();
    let world = snap.world();
    let Some(id) = world.ids.get(k).copied() else {
        return Vec::new();
    };
    if k == 0 {
        let mut out = vec![crate::tui::tree::project_name(&app.ws)];
        out.extend(id.map(str::to_string));
        if !app.scope.is_all() {
            out.push(format!("only {}", app.scope.labels().join(", ")));
        }
        return out;
    }
    let id = id.unwrap_or_default();
    let Some(m) = world.member(k) else {
        let why = world.problems[k].unwrap_or("not found");
        return vec![id.to_string(), format!("not available: {why}")];
    };
    // As its row counts them.
    let all = app.tree.show_obsolete;
    let items = (m.project.items.iter())
        .filter(|it| all || !it.obsolete)
        .count();
    vec![
        m.project.model.name.clone().unwrap_or_else(|| id.into()),
        id.to_string(),
        format!("{items} item{}", crate::render::plural(items)),
        tyr_core::hint!("its own page: `{} tui`", app.ws.tyr_in(id)),
    ]
}

/// The lines of `h` in rows of `width` columns, broken only between two parts (one that is
/// wider than a row between its words); the number `chosen` stands out.
fn page_rows(h: &HowFar, width: usize, chosen: Option<usize>) -> Vec<Drawn> {
    let beside = width >= BESIDE;
    let indent = if beside { NAMES } else { 2 };
    let room = width.saturating_sub(indent).max(8);
    let name_style = Style::new().fg(ACCENT);
    let mut out: Vec<Drawn> = Vec::new();
    let mut number = 0;
    for l in &h.lines {
        let mut name = l.kind.name();
        if !beside {
            out.push((Line::styled(name, name_style), Vec::new()));
            name = "";
        }
        for r in &l.rows {
            let mut rows: Vec<(Vec<Span<'static>>, usize, Vec<At>)> = vec![Default::default()];
            for (i, p) in r.parts.iter().enumerate() {
                let which = p.open.is_some().then(|| {
                    number += 1;
                    number - 1
                });
                let mut style = style_of(p.tone);
                if which.is_some() && which == chosen {
                    // On the dark gray of what is chosen, dark gray text could not be read.
                    if style.fg == Some(Color::DarkGray) {
                        style.fg = None;
                    }
                    style = style.bg(Color::DarkGray).add_modifier(Modifier::BOLD);
                }
                let comma = usize::from(i + 1 < r.parts.len());
                let texts = match p.text.width() + comma {
                    w if w <= room => vec![p.text.clone()],
                    // The rows it goes on in stand in, so as not to read as rows of their own.
                    _ => (crate::tui::document::plain_lines(&p.text, room - 3, style).iter())
                        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
                        .collect(),
                };
                let last = texts.len().saturating_sub(1);
                for (t, text) in texts.into_iter().enumerate() {
                    let w = text.width();
                    let comma = if t == last { comma } else { 0 };
                    let (_, used, _) = &rows[rows.len() - 1];
                    let space = usize::from(*used > 0);
                    if *used > 0 && (t > 0 || used + space + w + comma > room) {
                        rows.push(Default::default());
                    }
                    let Some((spans, used, at)) = rows.last_mut() else {
                        continue;
                    };
                    let space = if t > 0 { 2 } else { usize::from(*used > 0) };
                    spans.push(Span::raw(" ".repeat(space)));
                    *used += space;
                    at.extend(which.map(|n| (indent + *used, w, n)));
                    spans.push(Span::styled(text, style));
                    if comma > 0 {
                        spans.push(Span::raw(","));
                    }
                    *used += w + comma;
                }
            }
            for (spans, _, at) in rows {
                let mut line = vec![Span::styled(
                    format!("{:<indent$}", std::mem::take(&mut name)),
                    name_style,
                )];
                line.extend(spans);
                out.push((Line::from(line), at));
            }
        }
    }
    out
}
