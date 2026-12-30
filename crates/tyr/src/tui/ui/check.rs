//! The drawing of the Check perspective.

use super::*;
use tyr_core::api::check::{rule_of, shown};

/// The Check pane: problems under group headings, each with its item.
pub(super) fn draw_check(f: &mut Frame, app: &App, area: Rect) {
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let faint = Style::new().fg(Color::DarkGray);
    let coverage = app.check.options.coverage;
    let b = block(
        if coverage {
            " Coverage: what tyr coverage finds "
        } else {
            " Check: what tyr check finds "
        },
        active,
    );
    let inner = b.inner(area);
    f.render_widget(b, area);
    let mut area = inner;
    // First what a write cut off left: what is listed below is of files half written.
    for said in app.cut_off.iter().chain(&app.not_kept) {
        area = above_rows(f, said, Color::Yellow, area);
    }
    let rows = app.check.rows();
    if coverage && rows.is_empty() {
        let text = match &app.check.coverage_error {
            Some(e) => Line::styled(format!(" {e}"), Style::new().fg(Color::Yellow)),
            None => Line::styled(" No coverage rule applies.", faint),
        };
        f.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
        return;
    }
    if !coverage {
        if app.check.problems.is_empty() {
            // A known gap is still a gap: nothing reads as done.
            let (said, color) = match app.check.known.is_empty() {
                true => (" ✓ No problems.", Color::Green),
                false => (" No problems.", Color::Reset),
            };
            area = above_rows(f, said, color, area);
            let more = match app.check.beside_no_problems() {
                None => " Every item is valid and every required link is there.".to_string(),
                Some(but) => format!(" {but}:"),
            };
            area = above_rows(f, &more, Color::DarkGray, area);
        }
        // What the groups after the problems are: of the two only one, for the list's room.
        let on_strict = matches!(
            rows.get(app.check_sel),
            Some(check::Row::OnlyStrict(_) | check::Row::Strict(_))
        );
        let about = if !app.check.known.is_empty() {
            Some(match on_strict {
                true => format!("{}: {}", shown::HEADING, shown::ABOUT),
                false => format!("{}: {}", shown::KNOWN_HEADING, shown::KNOWN_ABOUT),
            })
        } else {
            let both = !app.check.problems.is_empty() && !app.check.only_strict.is_empty();
            both.then(|| shown::ABOUT.to_string())
        };
        area = below_rows(f, about.into_iter().collect(), rows.len(), area);
    }
    if rows.is_empty() {
        return;
    }
    let width = (area.width as usize).saturating_sub(1);
    let p = app.ws.project();
    // On the selected row's dark gray, dark gray text could not be read.
    let on_selected = |n: usize| active && n == app.check_sel;
    let lines: Vec<ListItem> = (rows.iter().enumerate())
        .map(|(n, r)| match r {
            check::Row::Group { label, count } => {
                let color = if label == "Errors" {
                    Color::Red
                } else {
                    Color::Yellow
                };
                ListItem::new(row(
                    vec![Span::styled(
                        label.clone(),
                        Style::new().fg(color).add_modifier(Modifier::BOLD),
                    )],
                    vec![Span::styled(count.to_string(), Style::new().fg(color))],
                    width,
                ))
            }
            check::Row::Rule(k) => {
                let r = &app.check.coverage[*k];
                // Met, and all of it checked: nothing stands out, since it is no approval.
                let full = r.covered == r.total
                    && r.unavailable.is_empty()
                    && !r.none_needed()
                    && r.doubt_lines().is_empty();
                let style = if full {
                    Style::new()
                } else if r.covered == r.total
                    || r.severity == tyr_core::diagnostic::Severity::Warning
                    || r.known() == r.missing()
                {
                    Style::new().fg(Color::Yellow)
                } else {
                    Style::new().fg(Color::Red)
                };
                let count = if r.not_checked() {
                    "not checked".to_string()
                } else if r.none_needed() {
                    "no item needs it".to_string()
                } else if r.total == 0 {
                    if app.scope_paths.is_empty() {
                        "none written yet"
                    } else {
                        "none in scope"
                    }
                    .to_string()
                } else {
                    let linked = format!("{}/{}", r.covered, r.total);
                    let known = match r.known() {
                        0 => String::new(),
                        n => format!(", {}", tyr_core::api::known_gaps::counted(n)),
                    };
                    // Too narrow for both: the known ones are counted under the rule too.
                    match linked.len() + known.len() + 16 > width {
                        true => linked,
                        false => linked + &known,
                    }
                };
                let mut right = vec![Span::styled(count, style)];
                if !r.unavailable.is_empty() && !r.not_checked() {
                    // Part of it lies in a project that is not available.
                    right.push(Span::styled(
                        " (not all checked)",
                        Style::new().fg(Color::Yellow),
                    ));
                }
                ListItem::new(row(
                    vec![Span::styled(
                        r.sentence.clone(),
                        style.add_modifier(Modifier::BOLD),
                    )],
                    right,
                    width,
                ))
            }
            // What its exceptions excuse, and why gaps are accepted, dim under the rule.
            check::Row::Note(line) => ListItem::new(row(
                vec![Span::styled(format!("  {line}"), faint)],
                Vec::new(),
                width,
            )),
            check::Row::Uncovered(r) => {
                let sum = app.ws.summary_ref(*r);
                let it = app.ws.item_ref(*r);
                let mut left = vec![Span::raw("  ")];
                if sum.project.is_some() {
                    left.push(Span::styled("↗ ", faint));
                }
                left.extend(name_spans(sum.key.clone(), it, false, false));
                if let Some(p) = &sum.project {
                    left.push(Span::styled(format!("  [{p}]"), faint));
                }
                ListItem::new(row(left, Vec::new(), width))
            }
            // Dim, without a colour that says wrong: `tyr check` passes with them.
            check::Row::OnlyStrict(count) | check::Row::KnownGaps(count) => {
                let heading = match r {
                    check::Row::OnlyStrict(_) => shown::HEADING,
                    _ => shown::KNOWN_HEADING,
                };
                ListItem::new(row(
                    vec![Span::styled(heading, faint.add_modifier(Modifier::BOLD))],
                    vec![Span::styled(count.to_string(), faint)],
                    width,
                ))
            }
            check::Row::Accepted(e) => {
                let a = &app.check.known[*e];
                ListItem::new(row(
                    vec![Span::styled(format!("  without '{}':", a.missing), faint)],
                    vec![Span::styled(a.items.len().to_string(), faint)],
                    width,
                ))
            }
            check::Row::Why(e) => ListItem::new(row(
                vec![Span::styled(
                    format!("  {}", app.check.known[*e].reason),
                    faint,
                )],
                Vec::new(),
                width,
            )),
            check::Row::Known(e, k) => {
                let of = app.check.known[*e].items[*k];
                let sum = app.ws.summary_ref(of);
                let dim = !on_selected(n);
                let mut left = vec![Span::raw("    ")];
                left.extend(name_spans(sum.key, app.ws.item_ref(of), dim, false));
                if let Some(p) = &sum.project {
                    left.push(Span::raw(format!("  [{p}]")));
                }
                ListItem::new(row(left, Vec::new(), width))
            }
            check::Row::Problem(_) | check::Row::Strict(_) => {
                let Some(pr) = app.check.problem(r) else {
                    return ListItem::new("");
                };
                let dim = matches!(r, check::Row::Strict(_)) && !on_selected(n);
                let faint = match on_selected(n) {
                    true => Style::new(),
                    false => faint,
                };
                let mut left = vec![Span::raw("  ")];
                match pr.item {
                    Some(i) => left.extend(name_spans(
                        item_key(p, &p.items[i]),
                        &p.items[i],
                        dim,
                        false,
                    )),
                    None => left.push(Span::styled(
                        format!("{}:{}", pr.diagnostic.file, pr.diagnostic.line),
                        faint,
                    )),
                }
                // A gap's rule is its heading; what else is wrong is said beside each.
                let said = match pr.kind {
                    check::Kind::Gap => rule_of(&pr.diagnostic).map_or(String::new(), |r| r.1),
                    _ => pr.diagnostic.message.clone(),
                };
                if !said.is_empty() {
                    left.push(Span::styled(format!("  {said}"), faint));
                }
                ListItem::new(row(left, Vec::new(), width))
            }
        })
        .collect();
    let list = List::new(lines)
        .highlight_style(if active {
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        })
        .highlight_symbol(if active { "▶" } else { " " });
    // Nothing is selected where every rule is met: a heading is not a row to act on.
    let sel = check::Check::is_problem(&rows, app.check_sel).then_some(app.check_sel);
    let mut state = ListState::default().with_selected(sel);
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area, state.offset()));
}

/// Draw `text`, wrapped, at the top of a list's `area`, in at most half of it and never in its
/// last three rows, which stay the list's; the area left.
fn above_rows(f: &mut Frame, text: &str, color: Color, area: Rect) -> Rect {
    let style = Style::new().fg(color);
    let (width, height) = (area.width as usize, area.height as usize);
    let mut lines = crate::tui::document::plain_lines(text, width, style);
    cut_lines(
        &mut lines,
        (height / 2).min(height.saturating_sub(3)),
        width,
    );
    let h = lines.len() as u16;
    let [head, rest] = Layout::vertical([Constraint::Length(h), Constraint::Min(0)]).areas(area);
    f.render_widget(Paragraph::new(lines), head);
    rest
}
