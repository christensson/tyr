//! Drawing.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};

use super::app::{App, Entry, Mode, Pane, Picker, Prompt, Side, Split};
use super::diff::{self, DiffView, Versions};
use super::log::{LogView, Subject};
use super::tree::RowKind;
use super::view;
use tyr_core::api::history::{Change, ChangedItem};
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
    // A diff takes the whole width: two texts side by side need it.
    let body = if let Some(v) = app.diff_view() {
        draw_diff(f, v, body);
        Rect::default()
    } else if app.tree.visible {
        // A third of the width, within reason, so titles stay readable on both sides.
        let w = (body.width * 3 / 10).clamp(24.min(body.width), 48);
        let [tree, rest] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(body);
        draw_tree(f, app, tree);
        rest
    } else {
        body
    };
    match app.split {
        _ if app.diff_view().is_some() => {}
        _ if app.log_view().is_some() => {
            if let Some(v) = app.log_view() {
                draw_log(f, v, body);
            }
        }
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
        Mode::Browse | Mode::Log(_) | Mode::Diff(_) => {}
        Mode::Help => draw_help(f, area, app.help_scroll),
        Mode::Search(p) => draw_picker(f, area, p),
        Mode::Wizard(w) => match &w.prompt {
            Prompt::Pick(p) => draw_picker(f, area, p),
            Prompt::Input(i) => draw_input(f, area, &i.title, &i.hint, &i.value, None),
        },
        Mode::Filter(fp) => draw_input(
            f,
            area,
            "Filter the tree (CEL query)",
            "↑↓: earlier queries   empty: remove filter",
            &fp.value,
            fp.error.as_deref(),
        ),
    }
}

fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    let p = &app.ws.project();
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
    let sum = app.ws.summary_ref(e.item);
    let it = app.ws.item_ref(e.item);
    let key = sum.key.clone();
    // The arrow shows which item the link is written in.
    let arrow = if e.outgoing { "→" } else { "←" };
    let mut spans = vec![Span::styled(
        format!("{} {arrow} ", e.link),
        Style::new().fg(Color::Blue),
    )];
    // An item of another project: marked first, where a narrow pane still shows it, and
    // named in full after the title.
    if sum.project.is_some() {
        spans.push(Span::styled("↗ ", Style::new().fg(Color::DarkGray)));
    }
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
    if it.obsolete {
        let dim = Style::new().fg(Color::DarkGray);
        spans.push(Span::styled(it.title.clone(), dim));
        spans.push(Span::styled(" (obsolete)", dim));
    } else {
        spans.push(Span::raw(it.title.clone()));
    }
    if let Some(p) = &sum.project {
        spans.push(Span::styled(
            format!("  [{p}]"),
            Style::new().fg(Color::DarkGray),
        ));
    }
    Line::from(spans)
}

fn draw_list(f: &mut Frame, app: &App, side: Side, area: Rect) {
    let (entries, sel, name) = match side {
        Side::Up => (&app.up, app.sel_up, "Upstream"),
        Side::Down => (&app.down, app.sel_down, "Downstream"),
    };
    let active = app.active == side && app.pane == Pane::Lists && matches!(app.mode, Mode::Browse);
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

fn draw_tree(f: &mut Frame, app: &App, area: Rect) {
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let mut title = vec![
        Span::raw(" Tree by "),
        Span::styled(
            app.tree.mode.label(),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled(" (m) ", Style::new().fg(Color::DarkGray)),
    ];
    if app.tree.show_obsolete {
        title.push(Span::styled(
            "with obsolete (o) ",
            Style::new().fg(Color::DarkGray),
        ));
    }
    if let Some(n) = app.tree.match_count() {
        title.push(Span::styled(
            if n == 1 {
                "1 match ".to_string()
            } else {
                format!("{n} matches ")
            },
            Style::new().fg(ACCENT),
        ));
    }
    let title = Line::from(title);
    // With a filter, its query heads the pane (cut to the width), above the rows.
    let outer = block(title.clone(), active);
    // With a scope or a filter, they head the pane (cut to the width), above the rows.
    let mut heads: Vec<(&str, String)> = Vec::new();
    if !app.scope.is_all() {
        heads.push((" in ", app.scope.labels().join(", ")));
    }
    if let Some(q) = &app.filter {
        heads.push((" filter ", q.clone()));
    }
    let area = if heads.is_empty() || !app.tree.filtered() {
        area
    } else {
        let inner = outer.clone().inner(area);
        f.render_widget(outer, area);
        let [head, rest] =
            Layout::vertical([Constraint::Length(heads.len() as u16), Constraint::Min(0)])
                .areas(inner);
        let lines: Vec<Line> = heads
            .into_iter()
            .map(|(label, text)| {
                let room = (head.width as usize).saturating_sub(label.len()).max(1);
                let text = if text.chars().count() > room {
                    format!(
                        "{}…",
                        text.chars()
                            .take(room.saturating_sub(1))
                            .collect::<String>()
                    )
                } else {
                    text
                };
                Line::from(vec![
                    Span::styled(label, Style::new().fg(Color::DarkGray)),
                    Span::styled(text, Style::new().fg(ACCENT)),
                ])
            })
            .collect();
        f.render_widget(Paragraph::new(lines), head);
        return draw_tree_rows(f, app, rest, Block::new(), active);
    };
    draw_tree_rows(f, app, area, outer, active);
}

/// The tree's rows (or its empty state) in `area`, inside `b`.
fn draw_tree_rows(f: &mut Frame, app: &App, area: Rect, b: Block<'static>, active: bool) {
    if app.tree.rows.is_empty() {
        let msg = if app.filter.is_some() {
            " No items match. Press f to change the filter, F to clear it."
        } else if app.tree.filtered() {
            " No items here."
        } else {
            " No items yet. Press c to create one."
        };
        let p = Paragraph::new(Line::styled(msg, Style::new().fg(Color::DarkGray)))
            .wrap(Wrap { trim: false })
            .block(b);
        f.render_widget(p, area);
        return;
    }
    let p = app.ws.project();
    let guide = Style::new().fg(Color::DarkGray);
    let rows: Vec<ListItem> = app
        .tree
        .rows
        .iter()
        .map(|r| {
            let marker = match (r.expandable, r.expanded) {
                (true, true) => "▾ ",
                (true, false) => "▸ ",
                (false, _) if r.depth == 0 => "  ",
                (false, _) => "─ ",
            };
            let mut spans = vec![
                Span::styled(r.guides.clone(), guide),
                Span::styled(marker, Style::new().fg(ACCENT)),
            ];
            match &r.kind {
                RowKind::Item { item, cycle, .. } => {
                    let it = &p.items[*item];
                    let here = app.local_focus() == Some(*item);
                    // Context for a filter's matches is dimmed, and so are obsolete items;
                    // the matches read as usual.
                    let dim = r.context || it.obsolete;
                    match item_key(p, it) {
                        Some(k) => spans.push(Span::styled(
                            format!("{k} "),
                            if dim {
                                guide
                            } else {
                                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
                            },
                        )),
                        None => spans.push(Span::styled(
                            format!("{} ", it.short_id()),
                            if dim {
                                guide
                            } else {
                                Style::new().fg(Color::Yellow)
                            },
                        )),
                    }
                    let title = if dim { guide } else { Style::new() };
                    spans.push(Span::styled(
                        it.title.clone(),
                        if here {
                            title.add_modifier(Modifier::BOLD)
                        } else {
                            title
                        },
                    ));
                    if it.obsolete {
                        spans.push(Span::styled(" (obsolete)", guide));
                    }
                    if *cycle {
                        spans.push(Span::styled(" ↺ cycle", guide));
                    }
                }
                RowKind::Dir(d) => {
                    let name = d.trim_end_matches('/').rsplit('/').next().unwrap_or(d);
                    spans.push(Span::styled(
                        format!("{name}/"),
                        Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
                    ));
                }
                RowKind::File { path, items } => {
                    let name = path.rsplit('/').next().unwrap_or(path);
                    spans.push(Span::raw(name.to_string()));
                    spans.push(Span::styled(format!(" {items}"), guide));
                }
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let list = List::new(rows)
        .block(b)
        .highlight_style(if active {
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new().add_modifier(Modifier::BOLD)
        })
        .highlight_symbol(if active { "▶" } else { " " });
    let mut state = ListState::default().with_selected(Some(app.tree.sel));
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
    let it = app.ws.item_ref(i);
    let sum = app.ws.summary_ref(i);
    let mut lines = Vec::new();
    let mut head = Vec::new();
    if let Some(k) = sum.key.clone() {
        head.push(Span::styled(
            format!("{k}  "),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
    }
    head.push(Span::styled(
        it.item_type.clone(),
        Style::new().fg(Color::Magenta),
    ));
    if it.obsolete {
        head.push(Span::styled("  obsolete", Style::new().fg(Color::Yellow)));
    }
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
    if let Some(p) = &sum.project {
        lines.push(Line::styled(
            format!("in project {p} (read-only here)"),
            Style::new().fg(Color::Yellow),
        ));
    }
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
    let Some(i) = app.focus else {
        f.render_widget(Paragraph::new("").block(block(" Text ", false)), area);
        return;
    };
    let it = app.ws.item_ref(i);
    let view = app.rendered.then(|| view::for_item(it)).flatten();
    let mode = match &view {
        Some(v) => format!("rendered {}", v.name()),
        None => "plain text".to_string(),
    };
    let title = Line::from(vec![
        Span::raw(format!(" {}  ", it.file)),
        Span::styled(format!("{mode} (v) "), Style::new().fg(Color::DarkGray)),
    ]);
    let b = block(title, false);
    let inner = b.inner(area);
    let para = match view {
        // A visualization wraps to the width itself (hanging indents, tables).
        Some(v) => Paragraph::new(v.render(&it.data, inner.width)),
        // Plain text: exactly as tyr read it.
        None => Paragraph::new(it.data.clone()).wrap(Wrap { trim: false }),
    };
    f.render_widget(para.scroll((app.scroll, 0)).block(b), area);
}

/// `2026-12-03  1019174a  summary  author`, or the row of changes not committed yet.
fn commit_row(c: Option<&tyr_core::vcs::Commit>) -> Line<'static> {
    let Some(c) = c else {
        return Line::styled("Not committed yet", Style::new().fg(Color::Yellow));
    };
    Line::from(vec![
        Span::styled(
            format!("{}  ", &c.date[..c.date.len().min(10)]),
            Style::new().fg(Color::DarkGray),
        ),
        Span::styled(
            format!("{}  ", &c.id[..c.id.len().min(8)]),
            Style::new().fg(Color::Yellow),
        ),
        Span::raw(format!("{}  ", c.summary)),
        Span::styled(c.author.clone(), Style::new().fg(Color::DarkGray)),
    ])
}

/// `modified  SW-VCS-2  sw-req  Title`.
fn changed_row(c: &ChangedItem) -> Line<'static> {
    let (what, color) = match c.change {
        Change::Added => ("added   ", Color::Green),
        Change::Modified => ("modified", Color::Yellow),
        Change::Removed => ("removed ", Color::Red),
    };
    let it = &c.item;
    Line::from(vec![
        Span::styled(format!("{what}  "), Style::new().fg(color)),
        Span::styled(
            format!("{}  ", it.key.as_deref().unwrap_or(&it.short_id)),
            Style::new().fg(ACCENT),
        ),
        Span::styled(
            format!("{}  ", it.item_type),
            Style::new().fg(Color::Magenta),
        ),
        Span::raw(it.title.clone()),
    ])
}

fn highlight() -> Style {
    Style::new()
        .bg(Color::DarkGray)
        .add_modifier(Modifier::BOLD)
}

/// The log view: commits on the left, the selected one on the right.
fn draw_log(f: &mut Frame, v: &LogView, area: Rect) {
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(area);
    let what = match v.subject {
        Subject::Item(_) => "Log of",
        Subject::Project => "Log:",
    };
    let b = block(format!(" {what} {} ", v.heading), !v.in_items);
    if v.rows.is_empty() {
        let text = if v.loading {
            "reading history…"
        } else if v.subject == Subject::Project {
            "No commit changed an item here."
        } else {
            "No commit changed this item yet."
        };
        f.render_widget(Paragraph::new(text).block(b), left);
    } else {
        let mut rows: Vec<ListItem> = v
            .rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let mut line = commit_row(r.commit.as_ref());
                // A version marked to be compared with another.
                let mark = if v.mark == Some(i) { "● " } else { "  " };
                line.spans
                    .insert(0, Span::styled(mark, Style::new().fg(ACCENT)));
                ListItem::new(line)
            })
            .collect();
        if v.more {
            rows.push(ListItem::new(Line::styled(
                "↓ older commits",
                Style::new().fg(Color::DarkGray),
            )));
        }
        let l = List::new(rows)
            .highlight_style(highlight())
            .highlight_symbol("▶ ")
            .block(b);
        let mut state = ListState::default().with_selected(Some(v.selected));
        f.render_stateful_widget(l, left, &mut state);
    }

    let b = block(" Commit ", v.in_items);
    let Some(row) = v.current() else {
        f.render_widget(Paragraph::new("").block(b), right);
        return;
    };
    let dim = Style::new().fg(Color::DarkGray);
    let mut head = match &row.commit {
        Some(c) => vec![
            Line::styled(c.summary.clone(), Style::new().add_modifier(Modifier::BOLD)),
            Line::styled(c.id.clone(), Style::new().fg(Color::Yellow)),
            Line::from(vec![
                Span::styled("author: ", dim),
                Span::raw(c.author.clone()),
            ]),
            Line::from(vec![Span::styled("date: ", dim), Span::raw(c.date.clone())]),
        ],
        None => vec![Line::styled(
            "Changes in the working tree, not committed yet",
            Style::new().add_modifier(Modifier::BOLD),
        )],
    };
    if !row.changed.is_empty() {
        head.push(Line::raw(""));
        head.push(Line::styled(
            format!(
                "{} item{} changed:",
                row.changed.len(),
                if row.changed.len() == 1 { "" } else { "s" }
            ),
            dim,
        ));
    }
    let inner = b.inner(right);
    f.render_widget(b, right);
    let h = (head.len() as u16).min(inner.height);
    let [top, items] = Layout::vertical([Constraint::Length(h), Constraint::Min(0)]).areas(inner);
    f.render_widget(Paragraph::new(head).wrap(Wrap { trim: false }), top);
    let rows: Vec<ListItem> = row
        .changed
        .iter()
        .map(|c| ListItem::new(changed_row(c)))
        .collect();
    let l = List::new(rows)
        .highlight_style(highlight())
        .highlight_symbol("▶ ");
    let mut state = ListState::default().with_selected(v.in_items.then_some(v.item_sel));
    f.render_stateful_widget(l, items, &mut state);
}

/// The diff view: one item between two versions.
fn draw_diff(f: &mut Frame, v: &DiffView, area: Rect) {
    let b = block("", true);
    let inner = b.inner(area);
    let side = v.is_side_by_side(inner.width);
    let what = match &v.versions {
        Versions::WorkingTree => "uncommitted changes".to_string(),
        Versions::Commit(c) => format!("commit {}", &c[..c.len().min(8)]),
        Versions::Range { .. } => "two versions".to_string(),
    };
    let mut title = vec![
        Span::raw(format!(" Diff: {what}  ")),
        Span::styled(
            format!("{} (s) ", if side { "side by side" } else { "inline" }),
            Style::new().fg(Color::DarkGray),
        ),
    ];
    if v.ignore_whitespace {
        title.push(Span::styled(
            "whitespace ignored (w) ",
            Style::new().fg(Color::Yellow),
        ));
    }
    let hidden: Vec<&str> = [
        (v.show.fields, "fields"),
        (v.show.links, "links"),
        (v.show.text, "text"),
    ]
    .iter()
    .filter(|(shown, _)| !shown)
    .map(|(_, name)| *name)
    .collect();
    if !hidden.is_empty() {
        title.push(Span::styled(
            format!("hidden: {} ", hidden.join(", ")),
            Style::new().fg(Color::Yellow),
        ));
    }
    let b = b.title(Line::from(title));
    let drawn = diff::lines(v, inner.width);
    let max = (drawn.lines.len() as u16).saturating_sub(inner.height);
    v.seen.set((inner.width, max));
    f.render_widget(
        Paragraph::new(drawn.lines)
            .scroll((v.scroll.min(max), 0))
            .block(b),
        area,
    );
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let line = if !app.status.is_empty() {
        Line::styled(format!(" {}", app.status), Style::new().fg(Color::Yellow))
    } else if app.diff_view().is_some() {
        key_hints(&[
            ("↑↓", "scroll"),
            ("n p", "next/previous change"),
            ("< >", "older/newer version"),
            ("s", "side by side/inline"),
            ("w", "whitespace"),
            ("f l t", "fields/links/text"),
            ("?", "help"),
            ("esc", "back"),
            ("q", "quit"),
        ])
    } else if let Some(v) = app.log_view() {
        let other = match v.subject {
            Subject::Item(_) => "all items",
            Subject::Project => "this item",
        };
        let mut keys = vec![("↑↓", "select"), ("tab", other)];
        if v.subject == Subject::Project {
            keys.push(("→", "items"));
            keys.push(("enter", "go to item"));
            keys.push(("d", "diff of item"));
        } else {
            keys.push(("enter", "diff"));
            keys.push(("space", "mark two versions"));
        }
        if v.more {
            keys.push(("↓ at end", "older commits"));
        }
        keys.extend([("?", "help"), ("esc", "back")]);
        key_hints(&keys)
    } else if app.pane == Pane::Tree && app.tree.visible {
        key_hints(&[
            ("↑↓", "move"),
            ("←→", "fold/unfold"),
            ("enter", "toggle"),
            ("m", "trace/files"),
            ("f", "filter"),
            ("o", "obsolete"),
            ("tab", "pane"),
            ("t", "hide tree"),
            ("/", "search"),
            ("?", "help"),
            ("q", "quit"),
        ])
    } else {
        let keys = [
            ("↑↓", "select"),
            ("←→", "walk"),
            ("tab", "pane"),
            ("⌫", "back"),
            ("/", "search"),
            ("?", "help"),
            ("f", "filter"),
            ("a", "link"),
            ("c", "child"),
            ("n", "sibling"),
            ("e", "edit"),
            ("s", "split"),
            ("t", "tree"),
            ("v", "plain/rendered"),
            ("q", "quit"),
        ];
        key_hints(&keys)
    };
    f.render_widget(Paragraph::new(line), area);
}

fn key_hints(keys: &[(&str, &str)]) -> Line<'static> {
    let mut spans = vec![Span::raw(" ")];
    for (k, d) in keys {
        spans.push(Span::styled(
            k.to_string(),
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
        spans.push(Span::styled(
            format!(" {d}  "),
            Style::new().fg(Color::DarkGray),
        ));
    }
    Line::from(spans)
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

fn draw_input(
    f: &mut Frame,
    area: Rect,
    title: &str,
    hint: &str,
    value: &str,
    error: Option<&str>,
) {
    let width = (area.width * 3 / 5).max(40);
    // The error wraps over as many lines as it needs.
    let error_lines = error.map_or(0, |e| {
        e.chars().count() as u16 / width.saturating_sub(2).max(1) + 1
    });
    let r = popup(area, width, 4 + error_lines);
    f.render_widget(Clear, r);
    let b = block(format!(" {title} "), true);
    let mut lines = vec![Line::from(vec![
        Span::raw(value.to_string()),
        Span::styled("█", Style::new().fg(ACCENT)),
    ])];
    if let Some(e) = error {
        lines.push(Line::styled(e.to_string(), Style::new().fg(Color::Red)));
    }
    lines.push(Line::styled(
        if hint.is_empty() {
            "enter: ok  esc: cancel".to_string()
        } else {
            format!("{hint}   enter: ok  esc: cancel")
        },
        Style::new().fg(Color::DarkGray),
    ));
    f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }).block(b), r);
}

fn draw_help(f: &mut Frame, area: Rect, scroll: u16) {
    let text = "\
Browse
  ↑ ↓  k j      select in the active pane
  tab           next pane: tree, upstream, downstream (shift+tab: back)
  ← →  h l      walk to the selected upstream / downstream item
  enter         walk to the selected item of the active list
  backspace     back to the previous item
  pgup pgdn     scroll the text
  v             show the text rendered (Markdown) or plain

Tree (left pane)
  t             show / hide the tree
  ← →  h l      fold / unfold; on a folded row ← goes to the parent
  enter space   fold or unfold
  g G           first / last row
  m             tree by trace (top-level items first) or by files
  o             show / hide obsolete items (here, in the lists and in search)

Filter (CEL query, as in tyr list)
  f             filter the tree, e.g. type == \"sw-req\" && status == \"draft\";
                matches keep the items above them as dimmed context
  F             clear the filter

Actions
  /             fuzzy search all items
  a             add a link from this item
  c             create a new item downstream of this one
  n             create a sibling after this one (same type, same upstream links)
  e             open the item in your editor at its line (tyr config)
  s             switch between horizontal and vertical split
  r             rescan files
  P             show the external projects and whether they are available
  q             quit

History (needs vcs: in the model)
  L             log of the focused item: the commits that changed it
  tab           in the log: switch between this item and all items
  enter d       in the log of an item: what the selected commit changed in it
  space         in the log of an item: mark a version; on a second one, compare the two
  → enter       in the log of all items: to the commit's items, and to an item
  d             in the log of all items: what the commit changed in the selected item
  esc           leave the log

Diff (needs vcs: in the model)
  d             what changed in the focused item: its uncommitted changes, else the
                last commit that changed it
  s             old and new side by side, or inline
  n p           next / previous change
  < >           the next older / newer version of the item
  w             ignore changes in whitespace only
  f l t         hide or show fields, links, text
  esc           back to where the diff was opened

Items of external projects are marked ↗ and [project id]. They can be walked to, searched,
linked to and opened in the editor, but not changed from here.

Upstream and downstream follow each link type's direction in the model.
→ means the link is written in this item, ← that it is written in the other.

↑ ↓ scroll this help; any other key closes it";
    let r = popup(area, 84, 60);
    f.render_widget(Clear, r);
    // Never scroll past the last line.
    let lines = text.lines().count() as u16;
    let scroll = scroll.min(lines.saturating_sub(r.height.saturating_sub(2)));
    f.render_widget(
        Paragraph::new(text)
            .scroll((scroll, 0))
            .block(block(" Help ", true)),
        r,
    );
}
