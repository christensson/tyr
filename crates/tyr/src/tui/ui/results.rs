//! The drawing of Results, the view of Check that shows a test run.

use super::*;
use tyr_core::api::activity::ago;
use tyr_core::api::events::results::{NOT_THE_EVIDENCE, THE_EVIDENCE};
use tyr_core::api::events::{EXCUSED, OpenRow};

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

fn color_of(word: &str) -> Color {
    match word {
        w if w.starts_with("fail") || w.starts_with("error") => Color::Red,
        w if w.starts_with("pass") => Color::Reset,
        _ => Color::Yellow,
    }
}

/// What stands above the rows, always: how sure it is, the verdict, the counts, what it was
/// judged by and when, and that it is not the evidence.
fn head(app: &App) -> Vec<(String, Style)> {
    let v = &app.results;
    let r = &v.shown;
    let (dim, yellow) = (
        Style::new().fg(Color::DarkGray),
        Style::new().fg(Color::Yellow),
    );
    let mut out = Vec::new();
    let judging = v.job.as_ref().is_some_and(|j| j.judges) || v.due;
    match (v.doubt(), v.at) {
        (Some(why), 0) => out.push((why.to_string(), yellow)),
        (None, 0) => out.push(("judging…".to_string(), dim)),
        (Some(why), _) => {
            let more = if judging && !app.project_unread {
                "; judging again…"
            } else {
                ""
            };
            out.push((format!("may be out of date: {why}{more}"), yellow));
        }
        (None, _) => {}
    }
    if v.at == 0 {
        return out;
    }
    // Before what a small terminal has no room for.
    let when = format!("judged {}; {NOT_THE_EVIDENCE}", ago_words(v.at));
    out.push((when, dim));
    if let Some(why) = &r.refused {
        out.push((why.clone(), yellow));
        return out;
    }
    let of_verdict = match r.failed {
        true => Style::new().fg(Color::Red),
        false => Style::new(),
    };
    out.push((r.verdict.clone(), of_verdict.add_modifier(Modifier::BOLD)));
    out.extend(r.alert.clone().map(|a| (a, yellow)));
    out.extend(r.counts.iter().map(|c| (c.clone(), Style::new())));
    out.push((r.against.clone(), dim));
    if !app.scope_paths.is_empty() {
        out.push((
            "the whole run, also outside the paths given".to_string(),
            yellow,
        ));
    }
    out.push((format!("{THE_EVIDENCE} `{}`", r.command), dim));
    out
}

fn ago_words(at: u64) -> String {
    match ago(at, crate::tui::app::tyr_server_now()) {
        now if now == "now" => now,
        t => format!("{t} ago"),
    }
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
            let (words, right) = row_spans(r, k < v.shown.open);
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
        let mut text = whole(r);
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

/// A row in one line, and what stands at its right end; `open`: of what is open.
fn row_spans(r: &OpenRow, open: bool) -> (Vec<Span<'static>>, Vec<Span<'static>>) {
    let dim = Style::new().fg(Color::DarkGray);
    let indent = Span::raw("  ".repeat(r.level.into()));
    let place = (!r.file.is_empty()).then(|| format!("{}:{}", r.file, r.line));
    let word = Style::new().fg(color_of(&r.word));
    let mut left = vec![indent];
    let mut say = |text: &str, style: Style| {
        if !text.is_empty() {
            left.push(Span::styled(format!("{text}  "), style));
        }
    };
    match r.level {
        0 => {
            let bold = match open || r.word.starts_with("problems") {
                true => word.add_modifier(Modifier::BOLD),
                false => Style::new().add_modifier(Modifier::BOLD),
            };
            debug_assert!(!open || r.word != EXCUSED);
            say(&r.word, bold);
            say(&r.title, dim);
            return (left, vec![Span::styled(r.text.clone(), bold)]);
        }
        3 => {
            say(&r.name, Style::new());
            say(&r.word, word);
            say(&r.text, dim);
        }
        _ => {
            say(&r.name, Style::new().fg(ACCENT));
            say(&r.word, word);
            match r.title.is_empty() {
                true => say(&r.text, Style::new()),
                false => {
                    // Why it is open, before a title that may be long.
                    say(&r.text, dim);
                    say(&r.title, Style::new());
                }
            }
        }
    }
    (
        left,
        place.into_iter().map(|p| Span::styled(p, dim)).collect(),
    )
}

/// A row, whole.
fn whole(r: &OpenRow) -> String {
    let place = match r.file.is_empty() {
        true => String::new(),
        false => format!("{}:{}", r.file, r.line),
    };
    let parts = [&place, &r.name, &r.word, &r.text, &r.title];
    let said: Vec<&str> = (parts.into_iter().map(String::as_str))
        .filter(|p| !p.is_empty())
        .collect();
    said.join(" · ")
}
