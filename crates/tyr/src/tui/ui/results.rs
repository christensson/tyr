//! The drawing of Results, the view of Check that shows a test run, and of what the run says of
//! the item in the item pane.

use super::*;
use tyr_core::api::events::OpenRow;
use tyr_core::api::events::results::{Part, Tone};

/// The results, whose lines are long: half of the width with the panes beside them, or, on a
/// narrow terminal, all of it with one pane below.
pub(super) fn draw_beside_results(f: &mut Frame, app: &App, body: Rect) {
    if body.width >= 120 {
        let w = (body.width / 2).min(100);
        let [list, rest] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(body);
        draw_results(f, app, list);
        draw_item(f, app, rest);
        return;
    }
    let part = if body.height < 30 { 70 } else { 60 };
    let [list, rest] =
        Layout::vertical([Constraint::Percentage(part), Constraint::Min(0)]).areas(body);
    draw_results(f, app, list);
    // There is room for the item or for its links.
    if app.pane == Pane::Lists {
        let three = [Constraint::Ratio(1, 3); 3];
        let [up, center, down] = Layout::horizontal(three).areas(rest);
        draw_list(f, app, Side::Up, up);
        draw_center(f, app, center);
        draw_list(f, app, Side::Down, down);
    } else {
        draw_data(f, app, rest);
    }
}

/// How the terminal shows what the core says stands out.
pub(super) fn style_of(tone: Tone) -> Style {
    match tone {
        Tone::Plain => Style::new(),
        Tone::Muted => Style::new().fg(Color::DarkGray),
        Tone::Warn => Style::new().fg(Color::Yellow),
        Tone::Strong => Style::new().add_modifier(Modifier::BOLD),
        Tone::Failed => Style::new().fg(Color::Red),
    }
}

/// What stands above the rows, always.
fn head(app: &App) -> Vec<(String, Style)> {
    let v = &app.results;
    let judging = v.job.as_ref().is_some_and(|j| j.judges) || v.due;
    let lines = v.shown.head(
        v.at,
        crate::tui::app::tyr_server_now(),
        v.doubt(),
        judging && !app.project_unread,
        !app.scope_paths.is_empty(),
    );
    (lines.into_iter())
        .map(|(tone, l)| {
            let style = match tone {
                Tone::Failed => style_of(tone).add_modifier(Modifier::BOLD),
                _ => style_of(tone),
            };
            (l, style)
        })
        .collect()
}

/// The Results pane.
fn draw_results(f: &mut Frame, app: &App, area: Rect) {
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let b = block(" Results: what tyr events finds ", active);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let width = inner.width as usize;
    let mut lines: Vec<Line> = (head(app).into_iter())
        .flat_map(|(l, style)| crate::tui::document::plain_lines(&l, width, style))
        .collect();
    let v = &app.results;
    let rows = &v.shown.rows;
    // The lines at the foot that say the selected row whole, below a line.
    let foot: u16 = match inner.height {
        _ if rows.is_empty() => 0,
        0..10 => 0,
        10..20 => 3,
        _ => 4,
    };
    // The rows keep some lines, whatever is said above them.
    let room = (inner.height as usize).saturating_sub(foot as usize + 4);
    cut_lines(&mut lines, room.max(3), width);
    let [above, list, below] = Layout::vertical([
        Constraint::Length(lines.len() as u16),
        Constraint::Min(0),
        Constraint::Length(foot),
    ])
    .areas(inner);
    f.render_widget(Paragraph::new(lines), above);
    if rows.is_empty() {
        return;
    }
    // Only the rows in sight are made: a run has thousands.
    let height = list.height as usize;
    let mut from = v.offset.get().min(rows.len().saturating_sub(height));
    if v.sel < from {
        from = v.sel;
        // With its heading, when that is just above.
        if from > 0 && rows[from - 1].level == 0 {
            from -= 1;
        }
    } else if height > 0 && v.sel >= from + height {
        from = v.sel + 1 - height;
    }
    v.offset.set(from);
    let stale = v.doubt().is_some();
    let lines: Vec<Line> = (rows.iter().enumerate())
        .skip(from)
        .take(height)
        .map(|(k, r)| {
            let here = k == v.sel;
            let mark = if here && active { "▶" } else { " " };
            let mut left = vec![Span::raw(mark)];
            let (words, right) = row_spans(r, v.shown.tone(k));
            left.extend(words);
            let mut line = row(left, right, width);
            if here {
                line = line.style(match active {
                    true => (Style::new().bg(Color::DarkGray)).add_modifier(Modifier::BOLD),
                    false => Style::new().add_modifier(Modifier::BOLD),
                });
                // On the selected row's dark gray, dark gray text could not be read.
                for s in &mut line.spans {
                    if active && s.style.fg == Some(Color::DarkGray) {
                        s.style.fg = None;
                    }
                }
            } else if stale {
                line = line.style(Style::new().add_modifier(Modifier::DIM));
            }
            line
        })
        .collect();
    f.render_widget(Paragraph::new(lines), list);
    app.hits.borrow_mut().left = Some((list, from));
    if foot > 0
        && let Some(r) = v.row(v.sel)
    {
        let mut text = r.whole();
        if app.result_item_gone() {
            text = format!("not in the project now: {text}");
        }
        let mut lines =
            crate::tui::document::plain_lines(&text, width, Style::new().fg(Color::Gray));
        cut_lines(&mut lines, foot as usize - 1, width);
        lines.insert(
            0,
            Line::styled("─".repeat(width), Style::new().fg(Color::DarkGray)),
        );
        f.render_widget(Paragraph::new(lines), below);
    }
}

/// A row in one line, its word standing out as `tone` says, and what stands at its right end.
fn row_spans(r: &OpenRow, tone: Tone) -> (Vec<Span<'static>>, Vec<Span<'static>>) {
    let dim = style_of(Tone::Muted);
    let word = match r.level {
        0 => style_of(tone).add_modifier(Modifier::BOLD),
        _ => style_of(tone),
    };
    let mut left = vec![Span::raw("  ".repeat(r.level.into()))];
    left.extend(r.line().into_iter().map(|(part, text)| {
        let style = match (part, r.level) {
            (Part::Word, _) => word,
            (Part::Name, 1 | 2) => Style::new().fg(ACCENT),
            (Part::Title, 0) => dim,
            // A line of its own, where there is no title.
            (Part::Text, 1 | 2) if r.title.is_empty() => Style::new(),
            (Part::Text, _) => dim,
            _ => Style::new(),
        };
        Span::styled(format!("{text}  "), style)
    }));
    let right = match r.level {
        0 => Some(Span::styled(r.text.clone(), word)),
        _ => r.place().map(|p| Span::styled(p, dim)),
    };
    (left, right.into_iter().collect())
}

/// What the run named says of an item, as rows of the item pane.
#[derive(Default)]
pub(super) struct OfItem {
    rows: Vec<Line<'static>>,
    /// How many more there are than the pane could hold.
    more: usize,
    /// The rows it takes from the item's own when there is not room for all: how sure it is,
    /// before its status, and how much more there is.
    pub least: u16,
}

impl OfItem {
    /// The rows as far as there is room, the last one then saying how many more there are.
    pub fn within(mut self, room: usize) -> Vec<Line<'static>> {
        let all = self.rows.len() + self.more;
        if all > room {
            self.rows.truncate(room.saturating_sub(1));
            let more = all - self.rows.len();
            let said = format!("… {more} more rows: 4, z e shows the run");
            self.rows.push(Line::styled(said, style_of(Tone::Muted)));
            self.rows.truncate(room);
        }
        self.rows
    }
}

/// The results of item `i`, for a pane of `inner`; nothing where no files are named.
pub(super) fn of_item(app: &App, i: tyr_core::graph::ItemRef, inner: Rect) -> OfItem {
    let v = &app.results;
    if !v.named() {
        return OfItem::default();
    }
    let project = app.ws.summary_ref(i).project;
    let r = v.item(project, &app.ws.item_ref(i).id);
    let judging = v.job.as_ref().is_some_and(|j| j.judges) || v.due;
    let now = crate::tui::app::tyr_server_now();
    let head = r.brief(v.at, now, v.doubt(), judging && !app.project_unread);
    let width = inner.width as usize;
    let mut rows = Vec::new();
    for (k, (tone, l)) in head.into_iter().enumerate() {
        let l = if k == 0 { format!("results: {l}") } else { l };
        rows.extend(crate::tui::document::plain_lines(&l, width, style_of(tone)));
    }
    let above = rows.len();
    let fit = inner.height as usize;
    if v.at > 0 {
        rows.extend(r.rows.iter().enumerate().take(fit).map(|(k, x)| {
            let line = item_row(x, r.tone(k), width);
            match v.doubt() {
                Some(_) => line.style(Style::new().add_modifier(Modifier::DIM)),
                None => line,
            }
        }));
    }
    let least = rows.len().min(above + 2).min(inner.height as usize * 2 / 3);
    OfItem {
        rows,
        more: match v.at {
            0 => 0,
            _ => r.rows.len().saturating_sub(fit),
        },
        least: least as u16,
    }
}

/// A row of the item pane, which is narrow: what came of it first, the line of the log last.
fn item_row(r: &OpenRow, tone: Tone, width: usize) -> Line<'static> {
    let own = r.name.is_empty() && r.level < 3;
    let indent = match r.level {
        _ if own => 0,
        3 => 4,
        _ => 2,
    };
    let dim = style_of(Tone::Muted);
    let word = match own {
        true => style_of(tone).add_modifier(Modifier::BOLD),
        false => style_of(tone),
    };
    let parts = [
        (&r.word, word),
        (
            &r.name,
            if r.level < 3 {
                Style::new().fg(ACCENT)
            } else {
                Style::new()
            },
        ),
        (&r.text, if own { Style::new() } else { dim }),
        (&r.title, dim),
    ];
    let mut left = vec![Span::raw(" ".repeat(indent))];
    left.extend(
        (parts.into_iter().filter(|(t, _)| !t.is_empty()))
            .map(|(t, style)| Span::styled(format!("{t}  "), style)),
    );
    let right = r.place().map(|p| Span::styled(p, dim));
    row(left, right.into_iter().collect(), width)
}
