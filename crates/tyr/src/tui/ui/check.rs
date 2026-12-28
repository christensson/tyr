//! The drawing of the Check perspective.

use super::*;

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
    let rows = app.check.rows();
    if coverage && rows.is_empty() {
        let text = match &app.check.coverage_error {
            Some(e) => Line::styled(format!(" {e}"), Style::new().fg(Color::Yellow)),
            None => Line::styled(" No coverage rule applies.", faint),
        };
        f.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: false }).block(b),
            area,
        );
        return;
    }
    if rows.is_empty() {
        let p = Paragraph::new(vec![
            Line::styled(" ✓ No problems.", Style::new().fg(Color::Green)),
            Line::styled(
                " Every item is valid and every required link is there.",
                faint,
            ),
        ])
        .wrap(Wrap { trim: false })
        .block(b);
        f.render_widget(p, area);
        return;
    }
    let width = (b.inner(area).width as usize).saturating_sub(1);
    let p = app.ws.project();
    let lines: Vec<ListItem> = rows
        .iter()
        .map(|r| match r {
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
                // Met, and all of it checked: an unavailable project gets no ✓.
                let full = r.covered == r.total && r.unavailable.is_empty() && !r.none_needed();
                let color = if full {
                    Color::Green
                } else if r.covered == r.total
                    || r.severity == tyr_core::diagnostic::Severity::Warning
                {
                    Color::Yellow
                } else {
                    Color::Red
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
                    format!("{}/{}", r.covered, r.total)
                };
                let mut right = vec![Span::styled(count, Style::new().fg(color))];
                if full && r.total > 0 {
                    right.push(Span::styled(" ✓", Style::new().fg(color)));
                }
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
                        Style::new().fg(color).add_modifier(Modifier::BOLD),
                    )],
                    right,
                    width,
                ))
            }
            // What its exceptions excuse, dim under the rule.
            check::Row::NotNeeded(line) => ListItem::new(row(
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
            check::Row::Problem(k) => {
                let pr = &app.check.problems[*k];
                let mut left = vec![Span::raw("  ")];
                match pr.item {
                    Some(i) => left.extend(name_spans(
                        item_key(p, &p.items[i]),
                        &p.items[i],
                        false,
                        false,
                    )),
                    None => left.push(Span::styled(
                        format!("{}:{}", pr.diagnostic.file, pr.diagnostic.line),
                        faint,
                    )),
                }
                // A gap's message is its heading; other problems say what is wrong.
                if pr.kind != check::Kind::Gap {
                    left.push(Span::styled(format!("  {}", pr.diagnostic.message), faint));
                }
                ListItem::new(row(left, Vec::new(), width))
            }
        })
        .collect();
    let list = List::new(lines)
        .block(b)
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
    app.hits.borrow_mut().left = Some((area.inner(Margin::new(1, 1)), state.offset()));
}
