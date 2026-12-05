//! Drawing.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};

use super::app::{App, Entry, Hits, Mode, Pane, Perspective, Picker, Prompt, Side, Split};
use super::audit;
use super::diff::{self, DiffView, Versions};
use super::log::{History, Pane as LogPane, Subject};
use super::tree::RowKind;
use super::view;
use tyr_core::api::diff::{ItemChange, ItemDiff};
use tyr_core::graph::{item_key, value_text};

const ACCENT: Color = Color::Cyan;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    // Where things are drawn, for the mouse: filled in below.
    *app.hits.borrow_mut() = Hits::default();
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
    ])
    .areas(area);

    draw_header(f, app, header);
    if let Some(h) = app.history() {
        draw_history(f, app, h, body);
    } else {
        draw_body(f, app, body);
    }
    draw_footer(f, app, footer);
    draw_dialog(f, app, area);
}

/// The panes of every perspective but Log: the left pane, and the focused item.
fn draw_body(f: &mut Frame, app: &App, body: Rect) {
    let body = if app.tree.visible {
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
        _ if app.perspective == Perspective::Document => draw_document(f, app, body),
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
}

/// The dialog over the panes, if any.
fn draw_dialog(f: &mut Frame, app: &App, area: Rect) {
    match &app.mode {
        Mode::Browse => {}
        Mode::Help => draw_help(f, app, area),
        Mode::Actions(m) => draw_actions(f, area, m),
        Mode::QuickFilter(p) | Mode::BasePicker(p) | Mode::LinkPicker(p) => draw_picker(f, area, p),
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
    // The project by its id, else its name, else its directory: never just "tyr" twice.
    let name = p
        .model
        .id
        .clone()
        .or_else(|| p.model.name.clone())
        .or_else(|| {
            p.model
                .root
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    let faint = Style::new().fg(Color::DarkGray);
    let mut spans = vec![
        Span::styled(
            " tyr ",
            Style::new()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ];
    // The perspectives, the current one standing out.
    let problems = app.audit.problems.len();
    let mut tabs = vec![
        (Perspective::Browse, "1 Browse".to_string()),
        (Perspective::Document, "2 Document".to_string()),
        (
            Perspective::Audit,
            if problems == 0 {
                "3 Audit".to_string()
            } else {
                format!("3 Audit ({problems})")
            },
        ),
    ];
    // Review and Log only with version control.
    if let Some(r) = &app.review {
        let n = r.changes();
        tabs.push((
            Perspective::Review,
            if n == 0 {
                "4 Review".to_string()
            } else {
                format!("4 Review ({n})")
            },
        ));
        tabs.push((Perspective::Log, "5 Log".to_string()));
    }
    for (p, label) in tabs {
        let style = if app.perspective == p {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Gray)
                .add_modifier(Modifier::BOLD)
        } else {
            faint
        };
        let x = area.x + spans.iter().map(|s| s.width() as u16).sum::<u16>();
        let tab = Span::styled(format!(" {label} "), style);
        app.hits
            .borrow_mut()
            .tabs
            .push((Rect::new(x, area.y, tab.width() as u16, 1), p));
        spans.push(tab);
    }
    spans.push(Span::styled(" │ ", faint));
    spans.push(Span::styled(
        format!("{name}  "),
        Style::new().add_modifier(Modifier::BOLD),
    ));
    // The focused item's project, when it is another: whose item the panes show.
    if let Some(r) = app.focus.filter(|r| !r.is_local())
        && let Some(id) = app.ws.summary_ref(r).project
    {
        spans.push(Span::styled(format!("↗ {id}  "), faint));
    }
    if app.ws.access() == tyr_core::api::Access::ReadOnly {
        spans.push(Span::styled(
            "read-only  ",
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD),
        ));
    }
    if !app.mouse {
        spans.push(Span::styled("mouse off  ", faint));
    }
    // The state of the project: errors and gaps, or that there are none.
    let errors = app.audit.count(audit::Kind::Error);
    let gaps = app.audit.count(audit::Kind::Gap);
    let warnings = app.audit.count(audit::Kind::Warning);
    if errors + gaps + warnings == 0 {
        spans.push(Span::styled(
            "✓ no problems  ",
            Style::new().fg(Color::Green),
        ));
    } else {
        let mut add = |n: usize, one: &str, many: &str, color: Color| {
            if n > 0 {
                spans.push(Span::styled(
                    format!("{n} {}  ", if n == 1 { one } else { many }),
                    Style::new().fg(color),
                ));
            }
        };
        add(errors, "error", "errors", Color::Red);
        add(gaps, "gap", "gaps", Color::Yellow);
        add(warnings, "warning", "warnings", Color::Yellow);
    }
    spans.push(Span::styled(
        format!("{} items  {}", p.items.len(), p.model.root.display()),
        faint,
    ));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn block(title: impl Into<Line<'static>>, active: bool) -> Block<'static> {
    let b = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded);
    if active {
        // Not by colour alone: the active pane's title is bold too.
        b.title(title.into().patch_style(Modifier::BOLD))
            .border_style(Style::new().fg(ACCENT))
    } else {
        b.title(title)
            .border_style(Style::new().fg(Color::DarkGray))
    }
}

fn chars(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.content.chars().count()).sum()
}

/// A row of `width` columns: `left`, cut with `…` when it is too long, and `right` at the
/// right edge. On a row too narrow for both, `right` is left out.
fn row(mut left: Vec<Span<'static>>, right: Vec<Span<'static>>, width: usize) -> Line<'static> {
    let r = chars(&right);
    // The left part matters more: the right one is shown only with room for both.
    let right = if r > 0 && width >= r + 16 {
        right
    } else {
        Vec::new()
    };
    let r = chars(&right);
    let room = width.saturating_sub(if r > 0 { r + 1 } else { 0 });
    if chars(&left) > room {
        let mut used = 0;
        let mut kept: Vec<Span<'static>> = Vec::new();
        for sp in left {
            let n = sp.content.chars().count();
            if used + n < room {
                used += n;
                kept.push(sp);
            } else {
                let take = room.saturating_sub(used + 1);
                let text: String = sp.content.chars().take(take).collect();
                kept.push(Span::styled(format!("{text}…"), sp.style));
                break;
            }
        }
        left = kept;
    }
    if r > 0 {
        let pad = width.saturating_sub(chars(&left) + r);
        left.push(Span::raw(" ".repeat(pad)));
        left.extend(right);
    }
    Line::from(left)
}

/// The name of the field shown as an item's status: its type's field called `status`.
fn status_field(project: &tyr_core::scan::Project, item_type: &str) -> Option<String> {
    let def = project.model.item_type(item_type)?;
    def.fields
        .iter()
        .find(|f| f.name.eq_ignore_ascii_case("status"))
        .map(|f| f.name.clone())
}

/// An item's status, when its type has a `status` field and the item sets it.
fn status_of(project: &tyr_core::scan::Project, it: &tyr_core::scan::Item) -> Option<String> {
    let name = status_field(project, &it.item_type)?;
    it.fields.get(&name).map(value_text)
}

/// The mark beside an item with a problem: ✗ for an error, ! for a gap or warning.
fn mark_span(app: &App, r: tyr_core::graph::ItemRef) -> Option<Span<'static>> {
    if !r.is_local() {
        return None;
    }
    let bold = |c: Color| Style::new().fg(c).add_modifier(Modifier::BOLD);
    match app.audit.mark(r.item) {
        Some(audit::Mark::Error) => Some(Span::styled("✗", bold(Color::Red))),
        Some(audit::Mark::Gap) => Some(Span::styled("!", bold(Color::Yellow))),
        // Changed since the Review's base, when there is nothing worse to say.
        None => {
            let id = &app.ws.project().items[r.item].id;
            app.review
                .as_ref()
                .filter(|rv| rv.changed.contains(id))
                .map(|_| Span::styled("~", bold(ACCENT)))
        }
    }
}

/// What an item is called in a row: its key and title, else its title, else its short id.
fn name_spans(
    key: Option<String>,
    it: &tyr_core::scan::Item,
    dim: bool,
    bold: bool,
) -> Vec<Span<'static>> {
    let faint = Style::new().fg(Color::DarkGray);
    let mut title = if dim { faint } else { Style::new() };
    if bold {
        title = title.add_modifier(Modifier::BOLD);
    }
    let mut spans = Vec::new();
    match key {
        Some(k) => spans.push(Span::styled(
            format!("{k} "),
            if dim {
                faint
            } else {
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
            },
        )),
        // An id says nothing to a reader: shown only for an item with no title either.
        None if it.title.trim().is_empty() => spans.push(Span::styled(
            it.short_id().to_string(),
            if dim {
                faint
            } else {
                Style::new().fg(Color::Yellow)
            },
        )),
        None => {}
    }
    spans.push(Span::styled(it.title.clone(), title));
    if it.obsolete {
        spans.push(Span::styled(" (obsolete)", faint));
    }
    spans
}

fn entry_line(app: &App, e: &Entry, width: usize) -> Line<'static> {
    let sum = app.ws.summary_ref(e.item);
    let it = app.ws.item_ref(e.item);
    let snap = app.ws.snapshot();
    let world = snap.world();
    let faint = Style::new().fg(Color::DarkGray);
    let mut left = Vec::new();
    // An item of another project: marked first, where a narrow pane still shows it, and
    // named in full after the title.
    if sum.project.is_some() {
        left.push(Span::styled("↗ ", faint));
    }
    left.extend(name_spans(sum.key.clone(), it, it.obsolete, false));
    if let Some(p) = &sum.project {
        left.push(Span::styled(format!("  [{p}]"), faint));
    }
    // At the right edge: the status, then the link with an arrow showing which item it is
    // written in (→ in the focused item, ← in the other).
    let arrow = if e.outgoing { "→" } else { "←" };
    let link = Span::styled(format!("{arrow} {}", e.link), Style::new().fg(Color::Blue));
    // A link to review is marked before its type, in the words of `tyr show`.
    let review = e.review.map(|r| {
        let style = if r == "suspect" {
            Style::new().fg(Color::Yellow)
        } else {
            faint
        };
        Span::styled(format!("({r}) "), style)
    });
    let status = world
        .member(e.item.project)
        .and_then(|m| status_of(m.project, it));
    // In a narrow pane the status gives way first, so that the link type stays.
    let mut right = Vec::new();
    if let Some(st) = status
        && width
            >= chars(std::slice::from_ref(&link))
                + review.as_ref().map_or(0, |r| r.content.chars().count())
                + st.chars().count()
                + 24
    {
        right.push(Span::styled(format!("{st}  "), faint));
    }
    right.extend(review);
    right.push(link);
    if let Some(m) = mark_span(app, e.item) {
        right.push(Span::raw(" "));
        right.push(m);
    }
    row(left, right, width)
}

fn draw_list(f: &mut Frame, app: &App, side: Side, area: Rect) {
    let (entries, sel, name) = match side {
        Side::Up => (&app.up, app.sel_up, "Upstream"),
        Side::Down => (&app.down, app.sel_down, "Downstream"),
    };
    let active = app.active == side && app.pane == Pane::Lists && matches!(app.mode, Mode::Browse);
    // The key that walks to this side, in both splits.
    let title = match side {
        Side::Up => format!(" ← {name} ({}) ", entries.len()),
        Side::Down => format!(" {name} ({}) → ", entries.len()),
    };
    // Links a rule requires on this side and the item lacks, where they would be.
    let missing: Vec<Line> = app
        .focus
        .filter(|r| r.is_local())
        .map(|r| {
            app.audit
                .missing(r.item, side == Side::Up)
                .map(|m| {
                    Line::styled(
                        format!("  ! missing: {}", m.what),
                        Style::new().fg(Color::Yellow),
                    )
                })
                .collect()
        })
        .unwrap_or_default();
    if entries.is_empty() {
        let mut lines = vec![Line::styled("  (none)", Style::new().fg(Color::DarkGray))];
        lines.extend(missing);
        let p = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block(title, active));
        f.render_widget(p, area);
        return;
    }
    // Inside the border, after the selection mark.
    let width = (area.width as usize).saturating_sub(4);
    let items: Vec<ListItem> = entries
        .iter()
        .map(|e| ListItem::new(entry_line(app, e, width)))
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
        // The inactive list keeps its selection visible: ← or → walks there.
        .highlight_symbol(if active { "▶ " } else { "› " });
    let mut state = ListState::default().with_selected(Some(sel));
    f.render_stateful_widget(list, area, &mut state);
    let hit = Some((area.inner(Margin::new(1, 1)), state.offset()));
    match side {
        Side::Up => app.hits.borrow_mut().up = hit,
        Side::Down => app.hits.borrow_mut().down = hit,
    }
}

/// The Audit pane: problems under group headings, each with its item.
fn draw_audit(f: &mut Frame, app: &App, area: Rect) {
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let faint = Style::new().fg(Color::DarkGray);
    let b = block(" Audit: what check finds ", active);
    let rows = app.audit.rows();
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
            audit::Row::Group { label, count } => {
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
            audit::Row::Problem(k) => {
                let pr = &app.audit.problems[*k];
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
                if pr.kind != audit::Kind::Gap {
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
    let mut state = ListState::default().with_selected(Some(app.audit_sel));
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area.inner(Margin::new(1, 1)), state.offset()));
}

/// The Review pane: the items changed since the base, and those to look at again.
fn draw_review(f: &mut Frame, app: &App, area: Rect) {
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let faint = Style::new().fg(Color::DarkGray);
    let Some(r) = &app.review else {
        return;
    };
    let base = r.base.as_deref().unwrap_or("the last commit");
    let b = block(format!(" Review: changes since {base} (b) "), active);
    if let Some(e) = &r.error {
        let p = Paragraph::new(Line::styled(
            format!(" {e}"),
            Style::new().fg(Color::Yellow),
        ))
        .wrap(Wrap { trim: false })
        .block(b);
        f.render_widget(p, area);
        return;
    }
    if r.rows.is_empty() {
        let p = Paragraph::new(vec![
            Line::styled(format!(" No item changed since {base}."), faint),
            Line::styled(" Press b to compare with another version.", faint),
        ])
        .wrap(Wrap { trim: false })
        .block(b);
        f.render_widget(p, area);
        return;
    }
    let width = (b.inner(area).width as usize).saturating_sub(1);
    let p = app.ws.project();
    let heading = Style::new().fg(ACCENT).add_modifier(Modifier::BOLD);
    let lines: Vec<ListItem> = r
        .rows
        .iter()
        .map(|line| match line {
            super::review::Row::Group { label, count } => ListItem::new(row(
                vec![Span::styled(label.clone(), heading)],
                vec![Span::styled(count.to_string(), Style::new().fg(ACCENT))],
                width,
            )),
            super::review::Row::Item { item, local, note } => {
                let mut left = vec![Span::raw("  ")];
                match local {
                    Some(i) => {
                        let it = &p.items[*i];
                        left.extend(name_spans(item_key(p, it), it, false, false));
                    }
                    // Removed: as it was.
                    None => {
                        if let Some(k) = &item.key {
                            left.push(Span::styled(format!("{k} "), faint));
                        }
                        left.push(Span::styled(item.title.clone(), faint));
                    }
                }
                let right = if note.is_empty() {
                    Vec::new()
                } else {
                    vec![Span::styled(note.clone(), faint)]
                };
                ListItem::new(row(left, right, width))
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
    let mut state = ListState::default().with_selected(Some(r.selected));
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area.inner(Margin::new(1, 1)), state.offset()));
}

fn draw_tree(f: &mut Frame, app: &App, area: Rect) {
    match app.perspective {
        Perspective::Document => return draw_outline(f, app, area),
        Perspective::Audit => return draw_audit(f, app, area),
        Perspective::Review => return draw_review(f, app, area),
        Perspective::Browse | Perspective::Log => {}
    }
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
    if let Some(q) = app.filter_label() {
        heads.push((" filter ", q));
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
    let rows_area = b.inner(area);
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
    let snap = app.ws.snapshot();
    let world = snap.world();
    let guide = Style::new().fg(Color::DarkGray);
    // Inside the block, after the selection mark.
    let width = (b.inner(area).width as usize).saturating_sub(1);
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
            let mut right = Vec::new();
            match &r.kind {
                RowKind::Project {
                    project,
                    name,
                    items,
                    note,
                } => {
                    // Another project: marked as its items are in the link panes.
                    if *project > 0 {
                        spans.push(Span::styled("↗ ", guide));
                    }
                    let style = if note.is_some() {
                        guide
                    } else {
                        Style::new().add_modifier(Modifier::BOLD)
                    };
                    spans.push(Span::styled(name.clone(), style));
                    if let Some(n) = note {
                        spans.push(Span::styled(format!("  {n}"), guide));
                    } else if !r.expanded {
                        let what = match (items, app.tree.limits(*project)) {
                            (1, false) => "1 item".to_string(),
                            (n, false) => format!("{n} items"),
                            (1, true) => "1 match".to_string(),
                            (n, true) => format!("{n} matches"),
                        };
                        spans.push(Span::styled(format!("  {what}"), guide));
                    }
                }
                RowKind::Item { item, cycle, .. } => {
                    let Some(m) = world.member(item.project) else {
                        return ListItem::new(Line::default());
                    };
                    let p = m.project;
                    let it = &p.items[item.item];
                    let here = app.focus == Some(*item);
                    // Context for a filter's matches is dimmed, and so are obsolete items;
                    // the matches read as usual.
                    let dim = r.context || it.obsolete;
                    spans.extend(name_spans(item_key(p, it), it, dim, here));
                    if *cycle {
                        spans.push(Span::styled(" ↺ cycle", guide));
                    }
                    let mark = mark_span(app, *item);
                    // The status only where the title keeps room enough to be read.
                    if let Some(m) = mark {
                        right.push(m);
                    }
                    if let Some(st) = status_of(p, it) {
                        let left = chars(&spans);
                        if width > left.min(r.guides.chars().count() + 30) + st.chars().count() {
                            right.insert(0, Span::styled(format!("{st} "), guide));
                        }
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
            ListItem::new(row(spans, right, width))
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
    app.hits.borrow_mut().left = Some((rows_area, state.offset()));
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
    let snap = app.ws.snapshot();
    let world = snap.world();
    let project = world.member(i.project).unwrap_or(world.own()).project;
    let faint = Style::new().fg(Color::DarkGray);
    let mut lines = Vec::new();
    // What it is: key and type, with the status when it has one.
    let mut head = Vec::new();
    if let Some(k) = sum.key.clone() {
        head.push(Span::styled(
            k,
            Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
        ));
        head.push(Span::styled(" · ", faint));
    }
    head.push(Span::styled(
        it.item_type.clone(),
        Style::new().fg(Color::Magenta),
    ));
    let status = status_of(project, it);
    if let Some(st) = &status {
        head.push(Span::styled(" · ", faint));
        head.push(Span::styled(st.clone(), Style::new().fg(Color::Green)));
    }
    if it.obsolete {
        head.push(Span::styled("  obsolete", Style::new().fg(Color::Yellow)));
    }
    lines.push(Line::from(head));
    lines.push(Line::from(Span::styled(
        it.title.clone(),
        Style::new().add_modifier(Modifier::BOLD),
    )));
    if let Some(p) = &sum.project {
        lines.push(Line::styled(
            format!("in project {p} (read-only here)"),
            Style::new().fg(Color::Yellow),
        ));
    }
    // The other fields: the key and the status are in the heading already.
    let def = project.model.item_type(&it.item_type);
    let shown = |name: &str| {
        let f = def.and_then(|d: &tyr_core::model::ItemType| d.field(name));
        let is_key = f.is_some_and(|f| f.unique) && sum.key.is_some();
        let is_status =
            status.is_some() && status_field(project, &it.item_type).as_deref() == Some(name);
        !is_key && !is_status
    };
    // Links: the title alone, underlined (the address when there is no title); they open
    // with u or a click (see `links` below), so the address need not take room.
    let mut links: Vec<(usize, String)> = Vec::new();
    for (k, v) in it.fields.iter().filter(|(k, _)| shown(k)) {
        if let Some(l) = tyr_core::model::WebLink::from_json(v) {
            links.push((lines.len(), l.url.clone()));
            let spans = vec![
                Span::styled(format!("{k}: "), faint),
                Span::styled(
                    l.title.clone(),
                    Style::new()
                        .fg(Color::Blue)
                        .add_modifier(Modifier::UNDERLINED),
                ),
            ];
            lines.push(Line::from(spans));
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{k}: "), faint),
            Span::raw(value_text(v)),
        ]));
    }
    // What check finds in it, where it is looked at.
    if i.is_local() {
        for p in app.audit.of(i.item) {
            let (mark, color) = match p.kind {
                audit::Kind::Error => ("✗ ", Color::Red),
                _ => ("! ", Color::Yellow),
            };
            lines.push(Line::styled(
                format!("{mark}{}", p.diagnostic.message),
                Style::new().fg(color),
            ));
        }
    }
    // Wrapped here, not by the paragraph, to know on which rows the links end up.
    let b = block(" Item ", false);
    let inner = b.inner(area);
    let mut rows: Vec<Line> = Vec::new();
    let mut hits = app.hits.borrow_mut();
    for (k, line) in lines.into_iter().enumerate() {
        let wrapped = wrap_line(line, inner.width as usize);
        if let Some((_, url)) = links.iter().find(|(at, _)| *at == k) {
            for r in rows.len()..rows.len() + wrapped.len() {
                if r < inner.height as usize {
                    let y = inner.y + r as u16;
                    hits.links
                        .push((Rect::new(inner.x, y, inner.width, 1), url.clone()));
                }
            }
        }
        rows.extend(wrapped);
    }
    f.render_widget(Paragraph::new(rows).block(b), area);
}

/// A line wrapped to `width` columns, at a blank where there is one, its styles kept.
fn wrap_line(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let chars: Vec<(char, Style)> = line
        .spans
        .iter()
        .flat_map(|s| s.content.chars().map(move |c| (c, s.style)))
        .collect();
    if chars.len() <= width {
        return vec![line];
    }
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + width).min(chars.len());
        if end < chars.len()
            && let Some(b) = chars[start..end].iter().rposition(|c| c.0 == ' ')
            && b > 0
        {
            end = start + b + 1;
        }
        let mut spans: Vec<Span<'static>> = Vec::new();
        let mut text = String::new();
        let mut style = chars[start].1;
        for &(c, st) in &chars[start..end] {
            if st != style {
                spans.push(Span::styled(std::mem::take(&mut text), style));
                style = st;
            }
            text.push(c);
        }
        spans.push(Span::styled(text, style));
        out.push(Line::from(spans));
        start = end;
    }
    out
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
    let faint = Style::new().fg(Color::DarkGray);
    // Where the item is and its id: needed now and then, so out of the item pane's way.
    let title = Line::from(vec![
        Span::raw(format!(" {}:{}  ", it.file, it.line)),
        Span::styled(
            format!("{}  ", it.short_id()),
            Style::new().fg(Color::Yellow),
        ),
        Span::styled(format!("{mode} (v) "), faint),
    ]);
    let b = block(title, false);
    let inner = b.inner(area);
    let width = inner.width.max(1) as usize;
    let (para, total) = match view {
        // A visualization wraps to the width itself (hanging indents, tables).
        Some(v) => {
            let lines = v.render(&it.data, inner.width);
            let n = lines.len();
            (Paragraph::new(lines), n)
        }
        // Plain text: exactly as tyr read it. Its height is estimated from the width.
        None => {
            let n = it
                .data
                .lines()
                .map(|l| l.chars().count().div_ceil(width).max(1))
                .sum();
            (
                Paragraph::new(it.data.clone()).wrap(Wrap { trim: false }),
                n,
            )
        }
    };
    let height = inner.height as usize;
    let max = total.saturating_sub(height);
    app.text_max.set(max as u16);
    let top = (app.scroll as usize).min(max);
    // Say so when the text does not fit: which lines are shown, and where there is more.
    let b = if total > height {
        let more = match (top > 0, top < max) {
            (true, true) => "↑↓",
            (true, false) => "↑",
            (false, _) => "↓",
        };
        b.title_bottom(
            Line::styled(
                format!(" {}–{} of {total} {more} pgup/pgdn ", top + 1, top + height),
                faint,
            )
            .right_aligned(),
        )
    } else {
        b
    };
    app.hits.borrow_mut().text = Some(inner);
    f.render_widget(para.scroll((top as u16, 0)).block(b), area);
}

/// The Document perspective beside the outline: the document, and the focused item with
/// its links beside it (or below, on a narrow screen or with `s`).
fn draw_document(f: &mut Frame, app: &App, area: Rect) {
    let by_width = area.width < 100;
    if let Some(d) = &app.doc {
        d.below_by_width.set(by_width);
    }
    let below = app.doc.as_ref().and_then(|d| d.below).unwrap_or(by_width);
    if below {
        let [doc, rest] =
            Layout::vertical([Constraint::Percentage(60), Constraint::Percentage(40)]).areas(area);
        let [up, center, down] = Layout::horizontal([
            Constraint::Percentage(33),
            Constraint::Percentage(34),
            Constraint::Percentage(33),
        ])
        .areas(rest);
        draw_doc_text(f, app, doc);
        draw_list(f, app, Side::Up, up);
        draw_center(f, app, center);
        draw_list(f, app, Side::Down, down);
    } else {
        let side = (area.width * 35 / 100).clamp(30, 56);
        let [doc, rest] =
            Layout::horizontal([Constraint::Min(30), Constraint::Length(side)]).areas(area);
        let [center, up, down] = Layout::vertical([
            Constraint::Percentage(50),
            Constraint::Percentage(25),
            Constraint::Percentage(25),
        ])
        .areas(rest);
        draw_doc_text(f, app, doc);
        draw_center(f, app, center);
        draw_list(f, app, Side::Up, up);
        draw_list(f, app, Side::Down, down);
    }
}

/// The document: its text and items, each item marked in the margin.
fn draw_doc_text(f: &mut Frame, app: &App, area: Rect) {
    let faint = Style::new().fg(Color::DarkGray);
    let active = app.pane == Pane::Doc && matches!(app.mode, Mode::Browse);
    let Some(d) = &app.doc else {
        f.render_widget(
            Paragraph::new(" No document: no item to open one with.")
                .block(block(" Document ", active)),
            area,
        );
        return;
    };
    let mut title = vec![
        Span::raw(format!(" {}  ", d.doc.file)),
        Span::styled(
            format!(
                "{} (v)  {}  ",
                if app.rendered { "rendered" } else { "plain" },
                d.doc.layout.describe()
            ),
            faint,
        ),
    ];
    if d.items_only {
        title.push(Span::styled(
            "items only (i) ",
            Style::new().fg(Color::Yellow),
        ));
    }
    let b = block(Line::from(title), active);
    let inner = b.inner(area);
    d.size.set((inner.width, inner.height));
    let laid = app.doc_laid(inner.width as usize).unwrap_or_default();
    let total = laid.lines.len();
    let height = inner.height as usize;
    let max = total.saturating_sub(height);
    let top = d.scroll.min(max);
    let b = if total > height {
        b.title_bottom(
            Line::styled(
                format!(
                    " {}–{} of {total} pgup/pgdn ",
                    top + 1,
                    (top + height).min(total)
                ),
                faint,
            )
            .right_aligned(),
        )
    } else {
        b
    };
    {
        let mut hits = app.hits.borrow_mut();
        hits.doc = Some((inner, top));
        hits.doc_items = laid.items.clone();
    }
    f.render_widget(
        Paragraph::new(laid.lines).scroll((top as u16, 0)).block(b),
        area,
    );
}

/// The outline of the Document perspective: files, the open one with its headings and items.
fn draw_outline(f: &mut Frame, app: &App, area: Rect) {
    use super::document::OutlineRow;
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let faint = Style::new().fg(Color::DarkGray);
    // An external project's document: the outline names the project, as its tree row does.
    let title = match app.doc.as_ref().filter(|d| d.project > 0).and_then(|d| {
        app.ws
            .snapshot()
            .world()
            .ids
            .get(d.project)
            .copied()
            .flatten()
    }) {
        Some(id) => format!(" Outline of ↗ {id} "),
        None => " Outline ".to_string(),
    };
    let b = block(title, active);
    let width = (b.inner(area).width as usize).saturating_sub(1);
    let rows = app.outline();
    let p = app.ws.project();
    let lines: Vec<ListItem> = rows
        .iter()
        .map(|r| match r {
            OutlineRow::File { path, open } => ListItem::new(row(
                vec![Span::styled(
                    format!("{} {path}", if *open { "▾" } else { "▸" }),
                    if *open {
                        Style::new().add_modifier(Modifier::BOLD)
                    } else {
                        faint
                    },
                )],
                Vec::new(),
                width,
            )),
            OutlineRow::Heading { level, text, .. } => ListItem::new(row(
                vec![Span::styled(
                    format!("{}{text}", "  ".repeat(*level)),
                    if *level <= 2 {
                        Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
                    } else {
                        Style::new().fg(ACCENT)
                    },
                )],
                Vec::new(),
                width,
            )),
            OutlineRow::Item(r) => {
                let it = app.ws.item_ref(*r);
                let key = if r.is_local() {
                    item_key(p, it)
                } else {
                    app.ws.summary_ref(*r).key
                };
                let mut left = vec![
                    Span::raw("   "),
                    Span::styled("● ", Style::new().fg(ACCENT)),
                ];
                left.extend(name_spans(key, it, it.obsolete, false));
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
    let sel = app.doc.as_ref().map_or(0, |d| d.outline_sel);
    let mut state = ListState::default().with_selected(Some(sel));
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area.inner(Margin::new(1, 1)), state.offset()));
}

/// `2026-12-03  1019174a  summary`, or the row of changes not committed yet.
fn commit_row(c: Option<&tyr_core::vcs::Commit>) -> Line<'static> {
    let Some(c) = c else {
        return Line::styled("Uncommitted changes", Style::new().fg(Color::Yellow));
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
        Span::raw(c.summary.clone()),
    ])
}

/// `modified  SW-VCS-2  sw-req  Title`, for an item compared.
fn compared_row(d: &ItemDiff) -> Line<'static> {
    let (what, color) = match d.change {
        ItemChange::Added => ("added    ", Color::Green),
        ItemChange::Modified => ("modified ", Color::Yellow),
        ItemChange::Removed => ("removed  ", Color::Red),
        ItemChange::Unchanged => ("unchanged", Color::DarkGray),
    };
    let it = &d.item;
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

/// The Log perspective: the commits on the left; on the right the commit, or the two
/// versions, compared, over what changed.
fn draw_history(f: &mut Frame, app: &App, h: &History, area: Rect) {
    let right = if app.tree.visible {
        // Wider than the tree: a commit row holds a date, an id and a summary.
        let w = (area.width * 35 / 100).clamp(30.min(area.width), 60);
        let [left, right] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(area);
        draw_log_rows(f, app, h, left);
        right
    } else {
        area
    };
    // The commit pane as high as what it holds, within a third of the height.
    let (head, items) = commit_lines(h);
    let want = (head.len() + items.len().max(1)) as u16 + 2;
    let high = (right.height / 3).max(4);
    let height = want.clamp(4, high).min(right.height.saturating_sub(3));
    let [top, bottom] =
        Layout::vertical([Constraint::Length(height), Constraint::Min(3)]).areas(right);
    draw_commit(f, app, h, head, items, top);
    draw_diff(f, app, &h.diff, bottom, h.pane == LogPane::Diff);
}

/// The commits, newest first, the selected one and the marked one standing out.
fn draw_log_rows(f: &mut Frame, app: &App, h: &History, area: Rect) {
    let v = &h.log;
    let dim = Style::new().fg(Color::DarkGray);
    let (what, other) = match v.subject {
        Subject::Item(_) => (format!(" Log of {} ", v.heading), "· m: all items "),
        Subject::Project => (format!(" Log: {} ", v.heading), "· m: this item "),
    };
    let mut title = vec![Span::raw(what)];
    if v.subject != Subject::Project || v.item.is_some() {
        title.push(Span::styled(other, dim));
    }
    let b = block(Line::from(title), h.pane == LogPane::Log);
    if v.rows.is_empty() {
        let text = if v.loading {
            "reading history…"
        } else if v.subject == Subject::Project {
            "No commit changed an item here."
        } else {
            "No commit changed this item yet."
        };
        f.render_widget(Paragraph::new(text).block(b), area);
        return;
    }
    // The row's width inside the borders, after the selection mark.
    let width = area.width.saturating_sub(4) as usize;
    let mut rows: Vec<ListItem> = v
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            // The version marked to be compared with the selected one.
            let mark = if v.mark == Some(i) { "● " } else { "  " };
            let mut left = vec![Span::styled(mark, Style::new().fg(ACCENT))];
            left.extend(commit_row(r.commit.as_ref()).spans);
            // How many items the commit changed, else who made it, at the right edge.
            let right = match &r.commit {
                _ if v.subject == Subject::Project => {
                    let n = r.changed.len();
                    format!("{n} item{}", if n == 1 { "" } else { "s" })
                }
                Some(c) => c.author.clone(),
                None => String::new(),
            };
            ListItem::new(row(left, vec![Span::styled(right, dim)], width))
        })
        .collect();
    if v.more {
        rows.push(ListItem::new(Line::styled("  ↓ older commits", dim)));
    }
    let l = List::new(rows)
        .highlight_style(highlight())
        .highlight_symbol("▶ ")
        .block(b);
    let mut state = ListState::default().with_selected(Some(v.selected));
    f.render_stateful_widget(l, area, &mut state);
    app.hits.borrow_mut().left = Some((area.inner(Margin::new(1, 1)), state.offset()));
}

/// What the commit pane says about the versions compared, and the items compared.
fn commit_lines(h: &History) -> (Vec<Line<'static>>, Vec<ListItem<'static>>) {
    let dim = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let short = |c: &str| c[..c.len().min(8)].to_string();
    let log = &h.log;
    let mut head = match &h.diff.versions {
        Versions::WorkingTree => vec![Line::styled(
            "In the working tree, since the last commit",
            bold,
        )],
        Versions::Commit(c) => match log
            .row_of(Some(c))
            .and_then(|r| log.rows[r].commit.as_ref())
        {
            Some(c) => vec![
                Line::styled(c.summary.clone(), bold),
                Line::from(vec![
                    Span::styled(
                        format!("{}  ", short(&c.id)),
                        Style::new().fg(Color::Yellow),
                    ),
                    Span::styled(format!("{}  ", c.author), dim),
                    // `2026-12-03T10:15:07+01:00` as `2026-12-03 10:15`.
                    Span::styled(
                        c.date
                            .chars()
                            .take(16)
                            .collect::<String>()
                            .replace('T', " "),
                        dim,
                    ),
                ]),
            ],
            None => vec![Line::styled(format!("commit {}", short(c)), bold)],
        },
        Versions::Range { base, head } => {
            let mut lines = vec![Line::styled(
                format!(
                    "{}  →  {}",
                    short(base),
                    head.as_deref().map_or("working tree".to_string(), short)
                ),
                bold,
            )];
            let rows = (log.row_of(Some(base)), log.row_of(head.as_deref()));
            lines.push(match rows {
                (Some(older), Some(newer)) => {
                    // The commits after the base, up to the head.
                    let n =
                        older.saturating_sub(newer) - usize::from(log.rows[newer].commit.is_none());
                    Line::styled(
                        match n {
                            0 => "the uncommitted changes since this commit".to_string(),
                            n => format!(
                                "{n} commit{} after the old version",
                                if n == 1 { "" } else { "s" }
                            ),
                        },
                        dim,
                    )
                }
                (None, _) => Line::styled(
                    format!("the old version, {}, is not in this log", short(base)),
                    dim,
                ),
                _ => Line::styled("", dim),
            });
            lines
        }
    };
    let mut items = Vec::new();
    match &h.diff.result {
        _ if h.diff.loading => head.push(Line::styled("comparing…", dim)),
        None => {}
        Some(r) => {
            let n = r
                .items
                .iter()
                .filter(|d| d.change != ItemChange::Unchanged)
                .count();
            head.push(Line::styled(
                match (n, h.log.subject == Subject::Project) {
                    (0, true) => "no item changed".to_string(),
                    (0, false) => "the item did not change".to_string(),
                    (n, _) => format!("{n} item{} changed:", if n == 1 { "" } else { "s" }),
                },
                dim,
            ));
            items = r
                .items
                .iter()
                .map(|d| ListItem::new(compared_row(d)))
                .collect();
        }
    }
    (head, items)
}

/// The commit pane: the versions compared, and the items compared, one of them to scroll
/// the diff to.
fn draw_commit(
    f: &mut Frame,
    app: &App,
    h: &History,
    head: Vec<Line<'static>>,
    items: Vec<ListItem<'static>>,
    area: Rect,
) {
    let title = match &h.diff.versions {
        Versions::WorkingTree => " Uncommitted changes ",
        Versions::Commit(_) => " Commit ",
        Versions::Range { .. } => " Two versions ",
    };
    let active = h.pane == LogPane::Commit;
    let b = block(title, active);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let n = (head.len() as u16).min(inner.height);
    let [top, list] = Layout::vertical([Constraint::Length(n), Constraint::Min(0)]).areas(inner);
    f.render_widget(Paragraph::new(head), top);
    let l = List::new(items)
        .highlight_style(if active { highlight() } else { Style::new() })
        .highlight_symbol(if active { "▶ " } else { "  " });
    let mut state = ListState::default().with_selected(Some(h.item_sel));
    f.render_stateful_widget(l, list, &mut state);
    app.hits.borrow_mut().commit = Some((list, state.offset()));
}

/// The diff pane: what changed between the two versions.
fn draw_diff(f: &mut Frame, app: &App, v: &DiffView, area: Rect, active: bool) {
    let inner = block("", active).inner(area);
    let side = v.is_side_by_side(inner.width);
    let mut title = vec![Span::raw(format!(" Diff: {}  ", v.versions.describe()))];
    if v.loading {
        title.push(Span::styled("comparing… ", Style::new().fg(Color::Yellow)));
    }
    title.push(Span::styled(
        format!(
            "{} (s)  {} (W)  {} (v) ",
            if side { "side by side" } else { "inline" },
            if v.words { "words" } else { "lines" },
            if v.rendered { "rendered" } else { "plain" }
        ),
        Style::new().fg(Color::DarkGray),
    ));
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
    // Too narrow for all of it: the choices the user made stay, the versions give way
    // (the diff's first line names them, and the commit pane the commit).
    let wide: usize = title.iter().map(Span::width).sum();
    if wide > inner.width as usize {
        title[0] = Span::raw(" Diff  ");
    }
    let b = block(Line::from(title), active);
    let drawn = diff::lines(v, inner.width);
    let max = (drawn.lines.len() as u16).saturating_sub(inner.height);
    v.seen.set((inner.width, max));
    f.render_widget(
        Paragraph::new(drawn.lines)
            .scroll((v.scroll.min(max), 0))
            .block(b),
        area,
    );
    app.hits.borrow_mut().diff = Some(inner);
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let width = area.width as usize;
    let vcs = app.ws.project().model.vcs.is_some();
    let line = if !app.status.is_empty() {
        Line::styled(format!(" {}", app.status), Style::new().fg(Color::Yellow))
    } else if let Some(h) = app.history() {
        let esc = if h.esc_clears() {
            "remove mark"
        } else {
            "back"
        };
        let other = match h.log.subject {
            Subject::Item(_) => "all items",
            Subject::Project => "this item",
        };
        let log = if app.tree.visible {
            "hide log"
        } else {
            "show log"
        };
        let keys: Vec<(&str, &str)> = match h.pane {
            LogPane::Log => vec![
                ("↑↓", "version"),
                ("space", "mark"),
                ("J K", "move mark"),
                ("m", other),
                ("tab", "commit, diff"),
                ("enter", "diff"),
                ("t", log),
                ("esc", esc),
            ],
            LogPane::Commit => vec![
                ("↑↓", "item"),
                ("enter", "go to item"),
                ("< >", "older/newer"),
                ("m", other),
                ("t", log),
                ("tab", "diff"),
                ("esc", esc),
            ],
            LogPane::Diff => vec![
                ("↑↓", "scroll"),
                ("n p", "next/prev change"),
                ("< >", "older/newer"),
                ("s", "side by side/inline"),
                ("f l x", "fields, links, text"),
                ("t", log),
                ("tab", if app.tree.visible { "log" } else { "commit" }),
                ("esc", esc),
                // Their state is in the title: these hints can give way first.
                ("W", if h.diff.words { "lines" } else { "words" }),
                ("v", if app.rendered { "plain" } else { "rendered" }),
            ],
        };
        key_hints(&keys, width)
    } else if app.perspective == Perspective::Document && app.pane == Pane::Tree && app.tree.visible
    {
        key_hints(
            &[
                ("↑↓", "move"),
                ("enter", "open"),
                ("tab", "document"),
                ("i", "items only"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.perspective == Perspective::Document && app.pane == Pane::Doc {
        let items_only = app.doc.as_ref().is_some_and(|d| d.items_only);
        with_targets(
            app,
            &[
                ("↑↓", "item"),
                ("pgup pgdn", "scroll"),
                ("i", if items_only { "all text" } else { "items only" }),
                ("v", if app.rendered { "plain" } else { "rendered" }),
                ("enter", "links"),
                ("space", "actions"),
                ("/", "search"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible && app.perspective == Perspective::Review {
        key_hints(
            &[
                ("↑↓", "item"),
                ("d", "diff"),
                ("b", "base from the log"),
                ("enter", "to its links"),
                ("space", "actions"),
                ("1", "browse"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible && app.perspective == Perspective::Audit {
        key_hints(
            &[
                ("↑↓", "problem"),
                ("enter", "to its links"),
                ("space", "actions"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible {
        key_hints(
            &[
                ("↑↓", "move"),
                ("←→", "fold"),
                ("space", "actions"),
                ("/", "search"),
                ("f", "filter"),
                ("m", "trace/files"),
                ("tab", "links"),
                ("q", "quit"),
            ],
            width,
        )
    } else {
        // The most used first; history only where there is any.
        let mut keys = vec![("space", "actions")];
        if !app.links().is_empty() {
            keys.push(("u", "open link"));
        }
        keys.extend([("⌫", "back"), ("/", "search"), ("3", "audit")]);
        if vcs {
            keys.extend([("4", "review"), ("5", "log"), ("d", "diff")]);
        }
        keys.extend([
            ("a", "link"),
            ("c", "new child"),
            ("t", "tree"),
            ("q", "quit"),
        ]);
        with_targets(app, &keys, width)
    };
    f.render_widget(Paragraph::new(line), area);
}

/// Key hints led by where ← and → go, when the line has room for it and some keys.
fn with_targets(app: &App, keys: &[(&str, &str)], width: usize) -> Line<'static> {
    // Where ← and → go, first, when the line has room for it and some keys.
    let name = |e: Option<&Entry>| {
        e.map(|e| {
            // The key, else the start of the title: what the row shows first.
            let sum = app.ws.summary_ref(e.item);
            sum.key.unwrap_or_else(|| {
                let t: String = sum.title.chars().take(24).collect();
                if t.chars().count() < sum.title.chars().count() {
                    format!("{}…", t.trim_end())
                } else {
                    t
                }
            })
        })
    };
    let mut targets = Vec::new();
    if let Some(n) = name(app.up.get(app.sel_up)) {
        targets.push(format!("← {n}"));
    }
    if let Some(n) = name(app.down.get(app.sel_down)) {
        targets.push(format!("→ {n}"));
    }
    let lead = format!(" {}  ", targets.join("  "));
    if !targets.is_empty() && width > lead.chars().count() + 40 {
        let mut line = key_hints(keys, width - lead.chars().count());
        line.spans[0] = Span::styled(
            lead,
            Style::new().fg(Color::Blue).add_modifier(Modifier::BOLD),
        );
        line
    } else {
        key_hints(keys, width)
    }
}

/// Key hints in the order given, as many as fit in `width`, always ending in `? help` so
/// that the rest can be found.
fn key_hints(keys: &[(&str, &str)], width: usize) -> Line<'static> {
    let len = |k: &str, d: &str| k.chars().count() + d.chars().count() + 3;
    let help = len("?", "help");
    let mut room = width.saturating_sub(1 + help);
    let mut shown: Vec<(&str, &str)> = Vec::new();
    for &(k, d) in keys {
        let n = len(k, d);
        if n > room {
            break;
        }
        room -= n;
        shown.push((k, d));
    }
    shown.push(("?", "help"));
    let mut spans = vec![Span::raw(" ")];
    for (k, d) in shown {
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
        .map(|&i| match &p.checked {
            Some(c) => ListItem::new(Line::from(vec![
                Span::styled(
                    if c[i] { "[x] " } else { "[ ] " },
                    Style::new().fg(if c[i] { ACCENT } else { Color::DarkGray }),
                ),
                Span::raw(p.options[i].label.clone()),
            ])),
            None => ListItem::new(p.options[i].label.clone()),
        })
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

/// The actions menu: each action with its key; one that cannot be used now is dimmed and
/// says why.
fn draw_actions(f: &mut Frame, area: Rect, m: &super::app::ActionsMenu) {
    let faint = Style::new().fg(Color::DarkGray);
    let lines: Vec<ListItem> = m
        .items
        .iter()
        .map(|i| {
            let (key, label) = match &i.blocked {
                None => (
                    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
                    Style::new(),
                ),
                Some(_) => (faint, faint),
            };
            let mut spans = vec![
                Span::styled(format!(" {}  ", i.key), key),
                Span::styled(i.label.clone(), label),
            ];
            if let Some(why) = &i.blocked {
                spans.push(Span::styled(format!("  ({why})"), faint));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();
    let width = m
        .items
        .iter()
        .map(|i| {
            i.label.chars().count() + i.blocked.as_ref().map_or(0, |w| w.chars().count() + 4) + 8
        })
        .max()
        .unwrap_or(30)
        .max(m.title.chars().count() + 6) as u16;
    let r = popup(area, width, m.items.len() as u16 + 2);
    f.render_widget(Clear, r);
    let b = block(format!(" {} ", m.title), true)
        .title_bottom(Line::styled(" key, or ↑↓ enter   esc close ", faint).right_aligned());
    let list = List::new(lines).block(b).highlight_style(
        Style::new()
            .bg(Color::DarkGray)
            .add_modifier(Modifier::BOLD),
    );
    let mut state = ListState::default().with_selected(Some(m.selected));
    f.render_stateful_widget(list, r, &mut state);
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

/// The help's sections: a heading, and its lines. Each line starts with its own indent:
/// a key line has its key at column 2 and its description at column 16.
pub(super) const HELP: &[(&str, &str)] = &[
    (
        "Browse",
        concat!(
            "  ↑ ↓  k j      select in the active pane\n",
            "  tab           next pane: tree, upstream, downstream (shift+tab: back)\n",
            "  ← →  h l      walk to the selected upstream / downstream item\n",
            "  enter         walk to the selected item of the active list; in a left pane\n",
            "                (tree, Audit, Review): go to the item's links\n",
            "  home end      first / last item of the active list\n",
            "  backspace     back to the previous item (also alt+←); alt+→ forward again\n",
            "  pgup pgdn     scroll the text\n",
            "  v             show the text rendered (Markdown) or plain\n",
            "  esc q         back one level; q quits when browsing\n",
            "\n",
            "  The footer shows where ← and → go; the list that is not active marks its\n",
            "  selection with ›.",
        ),
    ),
    (
        "Perspectives",
        concat!(
            "  1             Browse: the tree of all items in the left pane\n",
            "  2             Document: the focused item's file read as a document, its\n",
            "                items marked in the margin with the fields its layout names\n",
            "  3             Audit: what check finds, grouped: errors, gaps (links a rule\n",
            "                requires and an item lacks), warnings; ↑↓ goes from problem to\n",
            "                problem with the item beside it, enter goes to its links\n",
            "  4             Review (with vcs: in the model): the items added, modified or\n",
            "                removed since a version (b picks it from a list of commits,\n",
            "                or lets you type one; default: the last commit), then the items\n",
            "                downstream of them to look at again; d shows what changed in\n",
            "                the selected item, in the Log\n",
            "  5             Log (with vcs: in the model): the commits that changed the\n",
            "                focused item, the one selected, and what changed\n",
            "\n",
            "  The focused item is the same in each perspective, and so are the keys,\n",
            "  except in the Log, which has its own panes and keys.\n",
            "  ✗ marks an item with an error, ! one with a gap or warning, ~ one changed\n",
            "  since the Review's version.",
        ),
    ),
    (
        "Tree (left pane)",
        concat!(
            "  t             show / hide the tree\n",
            "  ← →  h l      fold / unfold; on a folded row ← goes to the parent\n",
            "  enter         to the item's links (a folder row: fold or unfold)\n",
            "  g G           first / last row\n",
            "  m             tree by trace (top-level items first) or by files\n",
            "  o             show / hide obsolete items (here, in the lists and in search)",
        ),
    ),
    (
        "Filter (CEL query, as in tyr list)",
        concat!(
            "  f             filter the tree: by type, by status, items with a problem,\n",
            "                items changed, links to review, or a query you write, e.g.\n",
            "                type == \"sw-req\" && status == \"draft\";\n",
            "                matches keep the items above them as dimmed context\n",
            "  F             clear the filter",
        ),
    ),
    (
        "Actions",
        concat!(
            "  space         actions for the focused item: set a field, add or remove a\n",
            "                link, new child or sibling, mark obsolete or bring back, review\n",
            "                its links (with review: true in the model), open in the editor,\n",
            "                copy its key or id; what cannot be done says why\n",
            "  /             fuzzy search all items\n",
            "  a             add a link from this item\n",
            "  c             create a new item downstream of this one\n",
            "  n             create a sibling after this one (same type, same upstream\n",
            "                links)\n",
            "  e             open the item in your editor at its line (tyr config)\n",
            "  s             switch between horizontal and vertical split\n",
            "  r             rescan files\n",
            "  P             the projects in the tree, the focused item's project selected\n",
            "  u             open a link of the focused item in your browser (several:\n",
            "                pick one)\n",
            "  M             mouse on / off: click links, rows and tabs, the wheel scrolls;\n",
            "                while it is on, hold Shift (Option on macOS) to select text",
        ),
    ),
    (
        "Document",
        concat!(
            "  ↑ ↓  k j      in the document: previous / next item, scrolled into view\n",
            "  pgup pgdn     scroll the document a page (ctrl+↑ ctrl+↓: a line)\n",
            "  home end      first / last item\n",
            "  tab           next pane: outline, document, upstream, downstream\n",
            "  ← →  h l      walk to the selected upstream / downstream item; in another\n",
            "                file, that document opens (backspace comes back)\n",
            "  enter         to the item's links; in the outline: open a file, or go to\n",
            "                the document\n",
            "  i             items only: hide or show the text around the items\n",
            "  v             the text rendered (Markdown) or plain, without tyr's tags\n",
            "  o             show or hide obsolete items\n",
            "  s             the item pane beside or below the document\n",
            "  t             show or hide the outline\n",
            "\n",
            "  The margin shows each item's key, its status at the right edge, and the\n",
            "  fields its layout names before and after it: a document picks a layout\n",
            "  of the model with <tyr-doc layout=\"…\"/>, else one whose paths match it.",
        ),
    ),
    (
        "Log (needs vcs: in the model)",
        concat!(
            "  5             the log of the focused item, or of all items when none is\n",
            "                focused: commits left, the one selected top right, what\n",
            "                changed below it\n",
            "  d             the focused item's uncommitted changes, else the last commit\n",
            "                that changed it, in the Log\n",
            "  ↑ ↓  k j      in the log: the version shown; what that commit changed\n",
            "  space         mark the selected version (●); the diff then compares the\n",
            "                marked and the selected ones, the older as the old version\n",
            "  J K           move the mark (also shift+↓ shift+↑)\n",
            "  < >  , .      the next older / newer version, from any pane\n",
            "  m             the log of this item or of all items\n",
            "  tab           next pane: log, commit, diff (shift+tab: back)\n",
            "  enter         in the log: to the diff\n",
            "  enter         in the commit pane: go to the item; ↑↓ there scrolls the\n",
            "                diff to an item\n",
            "  d             in the log of all items: the commit pane's item in its own log\n",
            "  s             old and new side by side, or inline\n",
            "  v             the text rendered (Markdown) or plain, as in the item pane,\n",
            "                from any pane\n",
            "  n p           next / previous change\n",
            "  W             the text by words or by lines, from any pane: by words, a\n",
            "                paragraph only re-wrapped (as written) is unchanged, and inline\n",
            "                is one running text, the removed words struck through\n",
            "  w             ignore changes in whitespace only\n",
            "  f l x         hide or show fields, links, text, from any pane\n",
            "  t             hide or show the log (as the tree elsewhere)\n",
            "  esc q         remove a mark you set; else back to the perspective the Log\n",
            "                was opened from (also when it opened with a version marked)\n",
            "\n",
            "  The diff shows one item's whole text; of all items, each changed item\n",
            "  with a few lines around its changes. The text is compared as it is\n",
            "  shown, rendered or plain.",
        ),
    ),
    (
        "About the panes",
        concat!(
            "  Items of external projects are marked ↗ and [project id]. They can be walked\n",
            "  to, searched, linked to and opened in the editor, but not changed from here.\n",
            "  With external projects, the tree's top rows are the projects; it follows the\n",
            "  focused item into its project. A query filter runs in each project; the quick\n",
            "  filters and the paths are this project's (other projects then show whole, or\n",
            "  not at all under a quick filter).\n",
            "  Upstream and downstream follow each link type's direction in the model.\n",
            "  → means the link is written in this item, ← that it is written in the other.\n",
            "  The status shown beside an item is its field called status, when it has one.\n",
            "  With review: true on a link type, a link whose target changed since it was\n",
            "  reviewed is marked (suspect), one never reviewed (unreviewed): review it\n",
            "  with space, or tyr review.",
        ),
    ),
];

/// The help text, with the section of the view it was opened from first.
pub fn help_text(first: &str) -> String {
    let mut sections: Vec<&(&str, &str)> = HELP.iter().collect();
    if let Some(i) = sections.iter().position(|(h, _)| h.starts_with(first)) {
        let s = sections.remove(i);
        sections.insert(0, s);
    }
    let mut out = String::new();
    for (h, body) in sections {
        out.push_str(&format!("{h}\n{body}\n\n"));
    }
    out.push_str("↑ ↓ scroll this help; any other key closes it");
    out
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let first = if app.perspective == Perspective::Log {
        "Log"
    } else if app.perspective == Perspective::Document {
        "Document"
    } else if app.pane == Pane::Tree && app.tree.visible {
        "Tree"
    } else {
        "Browse"
    };
    let text = help_text(first);
    let r = popup(area, 84, 60);
    f.render_widget(Clear, r);
    // Never scroll past the last line.
    let lines = text.lines().count() as u16;
    let scroll = app
        .help_scroll
        .min(lines.saturating_sub(r.height.saturating_sub(2)));
    f.render_widget(
        Paragraph::new(text)
            .scroll((scroll, 0))
            .block(block(" Help ", true)),
        r,
    );
}
