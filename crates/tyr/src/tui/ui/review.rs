//! The Review perspective drawn: the list of links, the item the selected one is written in,
//! and its target.

use super::*;

/// The Review perspective: the links to review on the left; on the right the item a link
/// is written in, over what changed in its target since the link was reviewed.
pub(super) fn draw_review(f: &mut Frame, app: &App, r: &ReviewView, area: Rect) {
    let right = if app.tree.visible {
        let w = (area.width * 3 / 10).clamp(28.min(area.width), 48);
        let [left, right] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(area);
        draw_review_rows(f, app, r, left);
        right
    } else {
        area
    };
    let Some(l) = r.current() else {
        let dim = Style::new().fg(Color::DarkGray);
        f.render_widget(
            Paragraph::new(review_empty(r))
                .style(dim)
                .wrap(Wrap { trim: false })
                .block(block("", false)),
            right,
        );
        return;
    };
    // The list hidden: what waits for review in other projects goes below the panes.
    let others = r.elsewhere_lines();
    let right = if app.tree.visible || others.is_empty() {
        right
    } else {
        let h = (others.iter())
            .map(|l| wrapped_rows(l, right.width as usize))
            .sum::<usize>();
        let h = (h as u16).min(right.height / 4);
        let [panes, foot] =
            Layout::vertical([Constraint::Min(0), Constraint::Length(h)]).areas(right);
        let lines: Vec<Line> = others.into_iter().map(Line::from).collect();
        let dim = Style::new().fg(Color::DarkGray);
        f.render_widget(
            Paragraph::new(lines).style(dim).wrap(Wrap { trim: false }),
            foot,
        );
        panes
    };
    let [top, bottom] =
        Layout::vertical([Constraint::Percentage(40), Constraint::Percentage(60)]).areas(right);
    draw_review_item(f, app, r, l, top);
    let what = format!(
        "{} since {}, the reviewed version",
        review::name(&l.target),
        l.reviewed_version
            .as_ref()
            .map(|c| c.id[..c.id.len().min(8)].to_string())
            .unwrap_or_default()
    );
    match &r.diff {
        Some(d) => draw_diff(
            f,
            app,
            d,
            bottom,
            r.pane == RevPane::Diff,
            Some((what, review::name(&l.target))),
        ),
        None => draw_review_target(f, app, r, l, bottom),
    }
}

/// How many rows `text` takes wrapped at word boundaries to `width` columns, as a
/// wrapped `Paragraph` lays it out.
fn wrapped_rows(text: &str, width: usize) -> usize {
    if width == 0 {
        return 0;
    }
    let mut rows = 1;
    let mut at = 0;
    for w in text.split(' ') {
        let n = w.chars().count();
        let need = if at == 0 { n } else { at + 1 + n };
        if need <= width {
            at = need;
        } else {
            rows += 1 + (n.saturating_sub(1)) / width;
            at = if n % width == 0 && n > 0 {
                width
            } else {
                n % width
            };
        }
    }
    rows
}

/// Review with no link to show: reading, or nothing to review here, with what waits for
/// review in other projects below.
fn review_empty(r: &ReviewView) -> Vec<Line<'static>> {
    if r.loading {
        return vec![Line::from("reading links to review…")];
    }
    let mut out = vec![Line::from("Nothing to review.")];
    for l in r.elsewhere_lines() {
        out.push(Line::from(""));
        out.push(Line::from(l));
    }
    out
}

/// The links to review, grouped by the target that changed; the unreviewed ones last.
fn draw_review_rows(f: &mut Frame, app: &App, r: &ReviewView, area: Rect) {
    let dim = Style::new().fg(Color::DarkGray);
    let n = r.links.len();
    let title = if r.loading && r.links.is_empty() {
        " Review ".to_string()
    } else {
        format!(" {n} link{} to review ", if n == 1 { "" } else { "s" })
    };
    let active = r.pane == RevPane::List && matches!(app.mode, Mode::Browse);
    let b = block(title, active);
    if r.rows.is_empty() {
        // What waits in other projects is said once, beside it (`review_empty`).
        let text = if r.loading {
            "reading links to review…"
        } else {
            "Nothing to review."
        };
        f.render_widget(Paragraph::new(text).style(dim).block(b), area);
        return;
    }
    // Below the rows, what waits for review in other projects, wrapped, as long as the
    // rows keep most of the pane.
    let inner = b.inner(area);
    f.render_widget(b, area);
    let area = below_rows(f, r.elsewhere_lines(), r.rows.len(), inner);
    let width = area.width.saturating_sub(2) as usize;
    let rows: Vec<ListItem> = r
        .rows
        .iter()
        .map(|kind| match kind {
            review::Row::Group { label, count } => ListItem::new(row(
                vec![Span::styled(
                    label.clone(),
                    Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                )],
                vec![Span::styled(count.to_string(), dim)],
                width,
            )),
            review::Row::Link(i) => {
                let l = &r.links[*i];
                let mut left = vec![
                    Span::styled(review::name(&l.item), Style::new().fg(ACCENT)),
                    Span::raw("  "),
                    Span::styled(l.link_type.clone(), Style::new().fg(Color::Magenta)),
                ];
                // An unreviewed link's target: the group does not name it.
                if l.state != "suspect" {
                    left.push(Span::styled(" → ", dim));
                    left.push(Span::raw(review::name(&l.target)));
                }
                ListItem::new(row(left, vec![], width))
            }
        })
        .collect();
    let list = List::new(rows)
        .highlight_style(if active {
            highlight()
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        })
        .highlight_symbol(if active { "▶ " } else { "  " });
    let mut state = ListState::default().with_selected(Some(r.sel));
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area, state.offset()));
}

/// The item the selected link is written in, the one that claims to refine, satisfy or
/// verify its target: as the item pane shows it, its text below.
fn draw_review_item(
    f: &mut Frame,
    app: &App,
    r: &ReviewView,
    l: &tyr_core::api::review::ReviewLink,
    area: Rect,
) {
    let dim = Style::new().fg(Color::DarkGray);
    let title = Line::from(vec![
        Span::raw(format!(" {}  ", review::name(&l.item))),
        Span::styled(format!("{} → ", l.link_type), dim),
        Span::raw(format!("{} ", review::name(&l.target))),
    ]);
    let active = r.pane == RevPane::Item;
    let b = block(title, active);
    let inner = b.inner(area);
    let Some(i) = app.focus.filter(|i| app.ws.item_ref(*i).id == l.item.id) else {
        f.render_widget(Paragraph::new("").block(b), area);
        return;
    };
    let (mut lines, links) = item_lines(app, i);
    lines.push(Line::raw(""));
    let (text, _) = text_lines(app, i, inner.width.max(1));
    lines.extend(text);
    let top = r.item_scroll.min(r.item_max.get()) as usize;
    let rows = wrap_with_links(app, lines, &links, inner, top);
    app.hits.borrow_mut().text = Some(inner);
    scrolled(f, rows, b, area, r.item_scroll, &r.item_max);
}

/// The selected link's target as it is now, when what changed in it cannot be shown,
/// under a note saying why.
fn draw_review_target(
    f: &mut Frame,
    app: &App,
    r: &ReviewView,
    l: &tyr_core::api::review::ReviewLink,
    area: Rect,
) {
    let active = r.pane == RevPane::Diff;
    let title = format!(" Target: {} ", review::name(&l.target));
    let b = block(title, active);
    let inner = b.inner(area);
    let why = match r.no_diff_reason() {
        _ if r.version_pending => Line::styled(
            "finding the version reviewed…",
            Style::new().fg(Color::DarkGray),
        ),
        _ if r.version_error.is_some() => Line::styled(
            format!(
                "cannot find the version reviewed: {}",
                r.version_error.as_deref().unwrap_or_default()
            ),
            Style::new().fg(Color::Yellow),
        ),
        why => Line::styled(
            match &r.diff_error {
                Some(e) => format!("cannot show what changed: {e}"),
                None => why.unwrap_or_default().to_string(),
            },
            Style::new().fg(Color::Yellow),
        ),
    };
    let mut lines = vec![
        why,
        Line::styled("The target as it is now:", Style::new().fg(Color::DarkGray)),
        Line::raw(""),
    ];
    match app.by_id(&l.target.id) {
        Some(t) => {
            let (head, _) = item_lines(app, t);
            lines.extend(head);
            lines.push(Line::raw(""));
            lines.extend(text_lines(app, t, inner.width.max(1)).0);
        }
        None => lines.push(Line::raw(l.target.title.clone())),
    }
    let rows: Vec<Line> = lines
        .into_iter()
        .flat_map(|line| wrap_line(line, inner.width as usize))
        .collect();
    app.hits.borrow_mut().diff = Some(inner);
    scrolled(f, rows, b, area, r.target_scroll, &r.target_max);
}
