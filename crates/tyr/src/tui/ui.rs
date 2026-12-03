//! Drawing.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};

use super::app::{App, Entry, Mode, Picker, Prompt, Side, Split};
use tyr_core::graph::{item_key, value_text};

const ACCENT: Color = Color::Cyan;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(f, app, header);
    match app.split {
        Split::Horizontal => {
            let [nav, data] =
                Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)])
                    .areas(body);
            let [up, center, down] = Layout::horizontal([
                Constraint::Percentage(33),
                Constraint::Percentage(34),
                Constraint::Percentage(33),
            ])
            .areas(nav);
            draw_list(f, app, Side::Up, up);
            draw_center(f, app, center);
            draw_list(f, app, Side::Down, down);
            draw_data(f, app, data);
        }
        Split::Vertical => {
            let [nav, data] =
                Layout::horizontal([Constraint::Percentage(45), Constraint::Percentage(55)])
                    .areas(body);
            let [up, center, down] = Layout::vertical([
                Constraint::Percentage(35),
                Constraint::Percentage(30),
                Constraint::Percentage(35),
            ])
            .areas(nav);
            draw_list(f, app, Side::Up, up);
            draw_center(f, app, center);
            draw_list(f, app, Side::Down, down);
            draw_data(f, app, data);
        }
    }
    draw_footer(f, app, footer);

    match &app.mode {
        Mode::Browse => {}
        Mode::Help => draw_help(f, area),
        Mode::Search(p) => draw_picker(f, area, p),
        Mode::Wizard(w) => match &w.prompt {
            Prompt::Pick(p) => draw_picker(f, area, p),
            Prompt::Input(i) => draw_input(f, area, &i.title, &i.hint, &i.value),
        },
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.session.project;
    let name = p.model.name.clone().unwrap_or_else(|| "tyr".into());
    let line = Line::from(vec![
        Span::styled(
            " tyr ",
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(" {name}  ")),
        Span::styled(
            format!("{} items  {}", p.items.len(), p.model.root.display()),
            Style::new().fg(Color::DarkGray),
        ),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

fn block(title: impl Into<Line<'static>>, active: bool) -> Block<'static> {
    let b = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .title(title);
    if active {
        b.border_style(Style::new().fg(ACCENT))
    } else {
        b.border_style(Style::new().fg(Color::DarkGray))
    }
}

fn entry_line(app: &App, e: &Entry) -> Line<'static> {
    let it = app.session.item(e.item);
    let key = item_key(&app.session.project, it);
    // The arrow shows which item the link is written in.
    let arrow = if e.outgoing { "→" } else { "←" };
    let mut spans = vec![Span::styled(
        format!("{} {arrow} ", e.link),
        Style::new().fg(Color::Blue),
    )];
    match key {
        Some(k) => spans.push(Span::styled(
            format!("{k} "),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        )),
        None => spans.push(Span::styled(
            format!("{} ", it.short_id()),
            Style::new().fg(Color::Yellow),
        )),
    }
    spans.push(Span::raw(it.title.clone()));
    Line::from(spans)
}

fn draw_list(f: &mut Frame, app: &App, side: Side, area: Rect) {
    let (entries, sel, name) = match side {
        Side::Up => (&app.up, app.sel_up, "Upstream"),
        Side::Down => (&app.down, app.sel_down, "Downstream"),
    };
    let active = app.active == side && matches!(app.mode, Mode::Browse);
    let title = format!(" {name} ({}) ", entries.len());
    if entries.is_empty() {
        let p = Paragraph::new(Line::styled("  (none)", Style::new().fg(Color::DarkGray)))
            .block(block(title, active));
        f.render_widget(p, area);
        return;
    }
    let items: Vec<ListItem> = entries
        .iter()
        .map(|e| ListItem::new(entry_line(app, e)))
        .collect();
    let list = List::new(items)
        .block(block(title, active))
        .highlight_style(if active {
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        })
        .highlight_symbol(if active { "▶ " } else { "  " });
    let mut state = ListState::default().with_selected(Some(sel));
    f.render_stateful_widget(list, area, &mut state);
}

fn draw_center(f: &mut Frame, app: &App, area: Rect) {
    let Some(i) = app.focus else {
        f.render_widget(
            Paragraph::new("No items.").block(block(" Item ", false)),
            area,
        );
        return;
    };
    let p = &app.session.project;
    let it = &p.items[i];
    let mut lines = Vec::new();
    let mut head = Vec::new();
    if let Some(k) = item_key(p, it) {
        head.push(Span::styled(
            format!("{k}  "),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    }
    head.push(Span::styled(
        it.item_type.clone(),
        Style::new().fg(Color::Magenta),
    ));
    lines.push(Line::from(head));
    lines.push(Line::from(Span::styled(
        it.title.clone(),
        Style::new().add_modifier(Modifier::BOLD),
    )));
    lines.push(Line::styled(it.id.clone(), Style::new().fg(Color::Yellow)));
    lines.push(Line::styled(
        it.location(),
        Style::new().fg(Color::DarkGray),
    ));
    for (k, v) in &it.fields {
        lines.push(Line::from(vec![
            Span::styled(format!("{k}: "), Style::new().fg(Color::DarkGray)),
            Span::raw(value_text(v)),
        ]));
    }
    let para = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .block(block(" Item ", false));
    f.render_widget(para, area);
}

fn draw_data(f: &mut Frame, app: &App, area: Rect) {
    let (title, text) = match app.focus {
        Some(i) => {
            let it = app.session.item(i);
            (format!(" {} ", it.file), it.data.clone())
        }
        None => (" Text ".to_string(), String::new()),
    };
    let lines: Vec<Line> = text
        .lines()
        .map(|l| {
            if l.starts_with('#') {
                Line::styled(
                    l.to_string(),
                    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
                )
            } else {
                Line::raw(l.to_string())
            }
        })
        .collect();
    let para = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0))
        .block(block(title, false));
    f.render_widget(para, area);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let line = if !app.status.is_empty() {
        Line::styled(format!(" {}", app.status), Style::new().fg(Color::Yellow))
    } else {
        let keys = [
            ("↑↓", "select"),
            ("←→", "walk"),
            ("tab", "side"),
            ("⌫", "back"),
            ("/", "search"),
            ("a", "link"),
            ("c", "child"),
            ("n", "sibling"),
            ("e", "edit"),
            ("s", "split"),
            ("?", "help"),
            ("q", "quit"),
        ];
        let mut spans = vec![Span::raw(" ")];
        for (k, d) in keys {
            spans.push(Span::styled(
                k,
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
            ));
            spans.push(Span::styled(
                format!(" {d}  "),
                Style::new().fg(Color::DarkGray),
            ));
        }
        Line::from(spans)
    };
    f.render_widget(Paragraph::new(line), area);
}

fn popup(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2)).max(10);
    let h = h.min(area.height.saturating_sub(2)).max(3);
    Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 3,
        width: w,
        height: h,
    }
}

fn draw_picker(f: &mut Frame, area: Rect, p: &Picker) {
    let r = popup(
        area,
        (area.width * 4 / 5).max(40),
        (area.height * 3 / 4).max(8),
    );
    f.render_widget(Clear, r);
    let outer = block(
        format!(" {} ({}/{}) ", p.title, p.filtered.len(), p.options.len()),
        true,
    );
    let inner = outer.inner(r);
    f.render_widget(outer, r);
    let [input, list] = Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(inner);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("› ", Style::new().fg(ACCENT)),
            Span::raw(p.input.clone()),
            Span::styled("█", Style::new().fg(ACCENT)),
        ])),
        input,
    );
    let items: Vec<ListItem> = p
        .filtered
        .iter()
        .map(|&i| ListItem::new(p.options[i].label.clone()))
        .collect();
    let l = List::new(items)
        .highlight_style(
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");
    let mut state =
        ListState::default().with_selected((!p.filtered.is_empty()).then_some(p.selected));
    f.render_stateful_widget(l, list, &mut state);
}

fn draw_input(f: &mut Frame, area: Rect, title: &str, hint: &str, value: &str) {
    let r = popup(area, (area.width * 3 / 5).max(40), 4);
    f.render_widget(Clear, r);
    let b = block(format!(" {title} "), true);
    let mut lines = vec![Line::from(vec![
        Span::raw(value.to_string()),
        Span::styled("█", Style::new().fg(ACCENT)),
    ])];
    lines.push(Line::styled(
        if hint.is_empty() {
            "enter: ok  esc: cancel".to_string()
        } else {
            format!("{hint}   enter: ok  esc: cancel")
        },
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines).block(b), r);
}

fn draw_help(f: &mut Frame, area: Rect) {
    let text = "\
Browse
  ↑ ↓  k j      select in the active list (upstream or downstream)
  tab           switch between the upstream and downstream list
  ← →  h l      walk to the selected upstream / downstream item
  enter         walk to the selected item of the active list
  backspace     back to the previous item
  pgup pgdn     scroll the text

Actions
  /             fuzzy search all items
  a             add a link from this item
  c             create a new item downstream of this one
  n             create a sibling after this one (same type, same upstream links)
  e             open the item in $VISUAL / $EDITOR
  s             switch between horizontal and vertical split
  r             rescan files
  q             quit

Upstream and downstream follow each link type's direction in the model.
→ means the link is written in this item, ← that it is written in the other.

press any key to close";
    let r = popup(area, 78, 26);
    f.render_widget(Clear, r);
    f.render_widget(Paragraph::new(text).block(block(" Help ", true)), r);
}
