//! Drawing.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use super::app::{App, Entry, Hits, Mode, NonItem, Pane, Perspective, Picker, Prompt, Side, Split};
use super::check;
use super::diff::{self, DiffView, Versions};
use super::log::{History, Pane as LogPane, Subject};
use super::review::{self, Pane as RevPane, ReviewView};
use super::tree::{Row, RowKind};
use super::view;
use tyr_core::api::diff::{ItemChange, ItemDiff};
use tyr_core::api::history::DocumentChange;
use tyr_core::api::place::{At, Place};
use tyr_core::graph::{item_key, value_text};

// `check` and `review` name the perspectives' states.
#[path = "ui/check.rs"]
mod ui_check;
#[path = "ui/header.rs"]
mod ui_header;
#[path = "ui/project.rs"]
mod ui_project;
#[path = "ui/results.rs"]
mod ui_results;
#[path = "ui/review.rs"]
mod ui_review;
#[path = "ui/split.rs"]
mod ui_split;
use ui_check::draw_check;
use ui_header::Part;
use ui_results::draw_beside_results;
use ui_review::draw_review;

pub(super) const ACCENT: Color = Color::Cyan;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    // Where things are drawn, for the mouse: filled in below.
    *app.hits.borrow_mut() = Hits::default();
    let said = status_rows(app, area);
    let [header, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(said.len().max(1) as u16),
    ])
    .areas(area);

    draw_header(f, app, header);
    if let Some(h) = app.history() {
        draw_history(f, app, h, body);
    } else if let Some(r) = app.review() {
        draw_review(f, app, r, body);
    } else if app.perspective == Perspective::Model {
        super::model::draw(f, app, body);
    } else {
        draw_body(f, app, body);
    }
    match said.is_empty() {
        true => draw_footer(f, app, footer),
        false => f.render_widget(Paragraph::new(said), footer),
    }
    draw_dialog(f, app, area);
}

/// The status in place of the footer, whole: wrapped onto up to three rows, which the panes
/// give, the last cut with `…`. Empty without one, and while the find bar is there.
fn status_rows(app: &App, area: Rect) -> Vec<Line<'static>> {
    if app.status.is_empty() || matches!(app.mode, Mode::Find(_)) {
        return Vec::new();
    }
    let style = Style::new().fg(Color::Yellow);
    let width = area.width as usize;
    // The header and three rows of the panes stay.
    let room = area.height.saturating_sub(4).clamp(1, 3) as usize;
    let text = app.status.lines().collect::<Vec<_>>().join(" ");
    let mut rows = wrap_line(Line::styled(format!(" {text}"), style), width);
    if rows.len() > room {
        rows.truncate(room);
        if let Some(last) = rows.pop() {
            let last: String = last.spans.iter().map(|s| s.content.as_ref()).collect();
            let kept: String = (last.trim_end().chars())
                .take(width.saturating_sub(1))
                .collect();
            rows.push(Line::styled(format!("{kept}…"), style));
        }
    }
    rows
}

/// The width under which the list of Check, Impact and Review stands above the panes, not
/// beside them.
const STACKED: u16 = 90;

/// The height under which the lists of Check and Impact stay beside the panes all the same:
/// above them they would leave the links no row.
const STACK_LEAST: u16 = 18;

/// The panes of every perspective but Log: the left pane, and the focused item.
fn draw_body(f: &mut Frame, app: &App, body: Rect) {
    let body = if app.tree.visible {
        // A third of the width, within reason, so titles stay readable on both sides.
        if app.results_shown() {
            return draw_beside_results(f, app, body);
        }
        // Check's and Impact's rows are sentences and notes: above the item they have the
        // whole width, as Review's list has.
        let listed = matches!(app.perspective, Perspective::Check | Perspective::Impact);
        if listed && body.width < STACKED && body.height >= STACK_LEAST {
            let part = if body.height < 30 { 50 } else { 40 };
            let [above, below] =
                Layout::vertical([Constraint::Percentage(part), Constraint::Min(0)]).areas(body);
            draw_tree(f, app, above);
            return draw_item(f, app, below);
        }
        let w = (body.width * 3 / 10).clamp(24.min(body.width), 48);
        let [tree, rest] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(body);
        draw_tree(f, app, tree);
        if let Some(k) = app.tree_project() {
            return ui_project::draw_project(f, app, k, rest);
        }
        rest
    } else {
        body
    };
    draw_item(f, app, body);
}

/// What stands beside the left pane.
fn draw_item(f: &mut Frame, app: &App, body: Rect) {
    match app.split {
        _ if app.perspective == Perspective::Document => draw_document(f, app, body),
        // Search, with the item pane at its right while there is room for both.
        _ if app.perspective == Perspective::Search => {
            if body.width >= 110 {
                let [search, data] =
                    Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)])
                        .areas(body);
                super::search::draw(f, app, search);
                draw_data(f, app, data);
            } else {
                super::search::draw(f, app, body);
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
}

/// The dialog over the panes, if any.
fn draw_dialog(f: &mut Frame, app: &App, area: Rect) {
    match &app.mode {
        Mode::Browse | Mode::Find(_) => {}
        Mode::Help => draw_help(f, app, area),
        Mode::Reader(r) => draw_reader(f, r, area),
        Mode::Activity(v) => super::activity::draw(f, app, area, v),
        Mode::Pins(v) => super::pins::draw(f, app, area, v),
        Mode::Actions(m) => draw_actions(f, area, m),
        Mode::View(m) => draw_actions(f, area, m),
        Mode::QuickFilter(p) | Mode::BasePicker(p) | Mode::LinkPicker(p) | Mode::Requests(p) => {
            draw_picker(f, area, p)
        }
        Mode::Search(p) | Mode::Columns(p) | Mode::Sort(p) | Mode::Narrow(p) => {
            draw_picker(f, area, p)
        }
        Mode::MarkGroup(q) => draw_look(f, area, &q.look, &Asked::default()),
        Mode::Split(s) => ui_split::draw(f, area, s),
        Mode::Builder(b) => super::builder::draw(f, area, b),
        Mode::Request(v) => draw_request(f, app, area, v),
        Mode::Wizard(w) => match &w.prompt {
            Prompt::Pick(p) => draw_picker_at(f, area, p, &Asked::of(w)),
            Prompt::Input(i) => draw_input_at(f, area, i, &Asked::of(w)),
            Prompt::Look(l) => draw_look(f, area, l, &Asked::of(w)),
        },
        Mode::ResultFiles(p) => {
            let judging = app.results.trial.is_some();
            draw_input(
                f,
                area,
                "Files of a test run, quoted as in a shell",
                match judging {
                    true => "judging…   esc: leave the files as they were",
                    false => "a path or pattern, or several   empty: those tyr was started with",
                },
                &p.value,
                p.error.as_deref(),
            )
        }
        Mode::Filter(fp) => draw_input(
            f,
            area,
            match fp.review {
                true => "Show only links written in what a CEL query finds",
                false => "Filter the tree (CEL query)",
            },
            match fp.review {
                true => "empty: show all links",
                false => "↑↓: earlier queries   empty: remove filter",
            },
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
    let problems = app.check.problems.len();
    let mut tabs = vec![
        (Perspective::Browse, "1 Browse".to_string()),
        (Perspective::Document, "2 Document".to_string()),
        (Perspective::Search, "3 Search".to_string()),
        (
            Perspective::Check,
            if problems == 0 {
                "4 Check".to_string()
            } else {
                format!("4 Check ({problems})")
            },
        ),
    ];
    // Review only with a link type that is reviewed.
    if app.reviews_links() {
        let n = app.to_review;
        tabs.push((
            Perspective::Review,
            if n == 0 {
                "5 Review".to_string()
            } else {
                format!("5 Review ({n})")
            },
        ));
    }
    // Impact and Log only with version control.
    if let Some(r) = &app.impact {
        let n = r.changes();
        tabs.push((
            Perspective::Impact,
            if n == 0 {
                "6 Impact".to_string()
            } else {
                format!("6 Impact ({n})")
            },
        ));
        tabs.push((Perspective::Log, "7 Log".to_string()));
    }
    tabs.push((Perspective::Model, "8 Model".to_string()));
    // Beside the tabs: the project, whose item the panes show, marks and counts, the state of
    // the project at their end. What `keep` is lowest goes first where there is no room; the
    // errors last, since the Check tab's number holds the others too.
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let yellow = Style::new().fg(Color::Yellow);
    let mut parts = vec![Part::new(name, bold, u8::MAX).name()];
    // The focused item's project, when it is another.
    if let Some(r) = app.focus.filter(|r| !r.is_local())
        && let Some(id) = app.ws.summary_ref(r).project
    {
        parts.push(Part::new(format!("↗ {id}"), faint, 7).name());
    }
    if app.ws.access() == tyr_core::api::Access::ReadOnly {
        parts.push(Part::new(
            "read-only",
            yellow.add_modifier(Modifier::BOLD),
            8,
        ));
    }
    if !app.mouse {
        parts.push(Part::new("mouse off", faint, 1));
    }
    // What agents point at and the user has not answered: `!` shows it.
    let waiting = app.waiting_requests();
    if waiting > 0 {
        let style = yellow.add_modifier(Modifier::BOLD);
        parts.push(Part::new(format!("⚑ {waiting}"), style, 6));
    }
    // Items changed by agents or on disk since the user looked: `A` lists the changes.
    let marked = app.activity.marked();
    if marked > 0 {
        let style = Style::new().fg(ACCENT).add_modifier(Modifier::BOLD);
        parts.push(Part::new(format!("● {marked}"), style, 5));
    }
    let errors = app.check.count(check::Kind::Error);
    let gaps = app.check.count(check::Kind::Gap);
    let warnings = app.check.count(check::Kind::Warning);
    let known = app.check.known_gaps();
    // Neither problems nor done, and counted all the same.
    let known_gaps =
        (known > 0).then(|| Part::new(tyr_core::api::known_gaps::counted(known), faint, 4));
    if errors + gaps + warnings == 0 {
        // With known gaps, their number first and no ✓.
        match known_gaps {
            Some(k) => parts.extend([k, Part::new("no problems", Style::new(), 2)]),
            None => parts.push(Part::new("✓ no problems", Style::new().fg(Color::Green), 2)),
        }
    } else {
        for (n, one, color, keep) in [
            (errors, "error", Color::Red, 9),
            (gaps, "gap", Color::Yellow, 3),
            (warnings, "warning", Color::Yellow, 2),
        ] {
            if n > 0 {
                let said = format!("{n} {one}{}", crate::render::plural(n));
                parts.push(Part::new(said, Style::new().fg(color), keep));
            }
        }
        parts.extend(known_gaps.map(|k| k.or(format!("{known} known"))));
    }
    // No problems, so not among the counts: a gate with `--strict` fails on them.
    let only_strict = app.check.only_strict.len();
    if only_strict > 0 {
        let said = tyr_core::api::check::shown::counted(only_strict);
        parts.push(Part::new(said, faint, 0).or(format!("{only_strict} --strict")));
    }
    // Too narrow for every tab's name and all of that: the other tabs keep their number (and
    // count), so that no key and no count is cut and the project stays named.
    let wide: usize = 6
        + tabs
            .iter()
            .map(|(_, l)| l.chars().count() + 2)
            .sum::<usize>()
        + 3
        + ui_header::width(&parts);
    let width = area.width as usize;
    let shorten = |label: &mut String| {
        let n = label.split(' ').next().unwrap_or_default().to_string();
        *label = match label.find('(') {
            Some(i) => format!("{n} {}", &label[i..]),
            None => n,
        };
    };
    if wide > width {
        for (p, label) in &mut tabs {
            if *p != app.perspective {
                shorten(label);
            }
        }
        let all: usize = tabs.iter().map(|(_, l)| l.chars().count() + 2).sum();
        if 6 + all > width {
            // Its colours still say which one is open.
            (tabs.iter_mut().filter(|(p, _)| *p == app.perspective))
                .for_each(|(_, label)| shorten(label));
        }
    }
    let n = tabs.len();
    let mut drawn = 0;
    for (i, (p, label)) in tabs.into_iter().enumerate() {
        let style = if app.perspective == p {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Gray)
                .add_modifier(Modifier::BOLD)
        } else {
            faint
        };
        let x = chars(&spans);
        let tab = Span::styled(format!(" {label} "), style);
        // A tab whose count would be cut goes with those after it (under 60 columns).
        if x + tab.width() + usize::from(i + 1 < n) > width {
            break;
        }
        app.hits.borrow_mut().tabs.push((
            Rect::new(area.x + x as u16, area.y, tab.width() as u16, 1),
            p,
        ));
        spans.push(tab);
        drawn += 1;
    }
    let (mut shown, mut all) = (vec![Span::styled("…", faint)], false);
    if drawn == n && chars(&spans) + 4 <= width {
        spans.push(Span::styled(" │ ", faint));
        (shown, all) = ui_header::fitted(parts, width - chars(&spans));
    } else if chars(&spans) == width
        && let Some(tab) = spans.last_mut()
    {
        // Room for the `…`: the blank after the last tab's number.
        *tab = Span::styled(tab.content.trim_end().to_string(), tab.style);
    }
    spans.extend(shown);
    if all {
        // The end that gives way first: the number of items whole or `…`, the path as it fits.
        let n = p.items.len();
        let items = format!("{n} item{}", crate::render::plural(n));
        if chars(&spans) + items.len() > width {
            spans.push(Span::styled("…", faint));
        } else {
            let root = p.model.root.display();
            spans.push(Span::styled(format!("{items}  {root}"), faint));
        }
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

pub(super) fn block(title: impl Into<Line<'static>>, active: bool) -> Block<'static> {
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

/// What stands back: marks and words beside what is read.
fn faint() -> Style {
    Style::new().fg(Color::DarkGray)
}

/// The columns `spans` take: a wide character two.
fn chars(spans: &[Span]) -> usize {
    spans.iter().map(Span::width).sum()
}

/// As much of `text` as fits in `width` columns, and `…`.
fn cut(text: &str, width: usize) -> String {
    // The string's width, as it is drawn: a character and its variation selector may take
    // more than both of them alone.
    let ends = text.char_indices().map(|(i, c)| i + c.len_utf8());
    let fits = ends.take_while(|end| text[..*end].width() < width);
    format!("{}…", &text[..fits.last().unwrap_or(0)])
}

/// `text`, cut where it does not fit in `width` columns.
fn fitted(text: &str, width: usize) -> String {
    if text.width() <= width {
        text.to_string()
    } else {
        cut(text, width)
    }
}

/// A row of `width` columns: `left`, cut with `…` when it is too long, and `right` at the
/// right edge. On a row too narrow for both, `right` is left out.
pub(super) fn row(
    mut left: Vec<Span<'static>>,
    right: Vec<Span<'static>>,
    width: usize,
) -> Line<'static> {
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
            let n = sp.width();
            if used + n < room {
                used += n;
                kept.push(sp);
            } else {
                kept.push(Span::styled(cut(&sp.content, room - used), sp.style));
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

/// An item's status, when its type has a `status` field and the item sets it; `rendered`,
/// as the model shows the value (ADR 0037).
fn status_of(
    project: &tyr_core::scan::Project,
    it: &tyr_core::scan::Item,
    rendered: bool,
) -> Option<String> {
    let name = status_field(project, &it.item_type)?;
    let v = it.fields.get(&name)?;
    Some(match rendered {
        true => project.model.value_shown(&it.item_type, &name, v),
        false => value_text(v),
    })
}

/// The mark beside an item changed by an agent or on disk since the user looked at it.
fn fresh_span(app: &App, r: tyr_core::graph::ItemRef) -> Option<Span<'static>> {
    (r.is_local() && app.activity.is_fresh(&app.ws.project().items[r.item].id))
        .then(|| Span::styled("●", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)))
}

/// The mark beside an item with a problem: ✗ for an error, a missing required link
/// included, ! for a warning, a missing link the model only wants included.
fn mark_span(app: &App, r: tyr_core::graph::ItemRef) -> Option<Span<'static>> {
    if !r.is_local() {
        return None;
    }
    let bold = |c: Color| Style::new().fg(c).add_modifier(Modifier::BOLD);
    match app.check.mark(r.item) {
        Some(check::Mark::Error) => Some(Span::styled("✗", bold(Color::Red))),
        Some(check::Mark::Gap) => Some(Span::styled("!", bold(Color::Yellow))),
        // Changed since Impact's base, when there is nothing worse to say.
        None => {
            let id = &app.ws.project().items[r.item].id;
            app.impact
                .as_ref()
                .filter(|rv| rv.changed.contains(id))
                .map(|_| Span::styled("~", bold(ACCENT)))
        }
    }
}

/// The mark of a problem listed for the focused item, as [`mark_span`] marks the item.
fn problem_mark(error: bool) -> (&'static str, Color) {
    match error {
        true => ("✗", Color::Red),
        false => ("!", Color::Yellow),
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

/// The widest link type a list pads its type column to; a longer one pushes its item name
/// further.
const LINK_COLUMN: usize = 12;

/// The width of the type column of a list of links.
fn link_column(entries: &[Entry]) -> usize {
    entries
        .iter()
        .map(|e| e.link.chars().count())
        .max()
        .unwrap_or(0)
        .min(LINK_COLUMN)
}

/// A row of the upstream or downstream list. It reads from the focused item, as in
/// `tyr show`: first the link type and an arrow telling which item the link is written in
/// (→ the focused item, ← the other), so `refines → SYS-1` is "the focused item refines
/// SYS-1" and `verifies ← T-1` "T-1 verifies it"; then the other item; at the right edge
/// its status, the review word and the mark. `pad` is the list's type column width.
fn entry_line(app: &App, e: &Entry, pad: usize, width: usize) -> Line<'static> {
    let sum = app.ws.summary_ref(e.item);
    let it = app.ws.item_ref(e.item);
    let snap = app.ws.snapshot();
    let world = snap.world();
    let faint = Style::new().fg(Color::DarkGray);
    let arrow = if e.outgoing { "→" } else { "←" };
    let link = format!("{:<pad$} {arrow} ", e.link);
    let link_w = link.chars().count();
    let mut left = vec![Span::styled(link, Style::new().fg(Color::Blue))];
    // An item of another project: marked first, where a narrow pane still shows it, and
    // named in full after the title.
    if sum.project.is_some() {
        left.push(Span::styled("↗ ", faint));
    }
    left.extend(name_spans(sum.key.clone(), it, it.obsolete, false));
    if let Some(p) = &sum.project {
        left.push(Span::styled(format!("  [{p}]"), faint));
    }
    // A link to review is marked after the item, in the words of `tyr show`.
    let review = e.review.map(|r| {
        let style = if r == "suspect" {
            Style::new().fg(Color::Yellow)
        } else {
            faint
        };
        Span::styled(format!("({r})"), style)
    });
    // Of an obsolete item `(obsolete)` says enough, and needs the room.
    let status = world
        .member(e.item.project)
        .filter(|_| !it.obsolete)
        .and_then(|m| status_of(m.project, it, app.rendered));
    // In a narrow pane the status gives way first, so that the review word stays.
    let mut right = Vec::new();
    if let Some(st) = status
        && width
            >= link_w
                + review.as_ref().map_or(0, |r| r.content.chars().count() + 1)
                + st.chars().count()
                + 24
    {
        right.push(Span::styled(st, faint));
    }
    if let Some(r) = review {
        if !right.is_empty() {
            right.push(Span::raw(" "));
        }
        right.push(r);
    }
    let mut marks = Vec::new();
    for m in [fresh_span(app, e.item), mark_span(app, e.item)]
        .into_iter()
        .flatten()
    {
        if !marks.is_empty() {
            marks.push(Span::raw(" "));
        }
        marks.push(m);
    }
    if !right.is_empty() && !marks.is_empty() {
        right.push(Span::raw(" "));
    }
    right.extend(marks.iter().cloned());
    // The right edge gives way before the key is cut, the marks last: the key comes
    // after the link type here, so `row`'s own margin does not keep it whole.
    let key_w = sum.key.as_deref().map_or(8, |k| k.chars().count())
        + if sum.project.is_some() { 2 } else { 0 };
    if width < link_w + key_w + 4 + chars(&right) {
        right = marks;
        if width < link_w + key_w + 4 + chars(&right) {
            right.clear();
        }
    }
    row(left, right, width)
}

fn draw_list(f: &mut Frame, app: &App, side: Side, area: Rect) {
    let (entries, sel, name) = match side {
        Side::Up => (&app.up, app.sel_up, "Upstream"),
        Side::Down => (&app.down, app.sel_down, "Downstream"),
    };
    let active = app.active == side && app.pane == Pane::Lists && matches!(app.mode, Mode::Browse);
    // A document in the item pane has no links: documents are not linked.
    if app.tree_doc().is_some() {
        let p = Paragraph::new(Line::styled(
            "  (documents have no links)",
            Style::new().fg(Color::DarkGray),
        ))
        .block(block(format!(" {name} "), false));
        f.render_widget(p, area);
        return;
    }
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
            app.check
                .missing(r.item, side == Side::Up)
                .map(|m| {
                    if m.known {
                        // Its reason stands in the item pane.
                        return Line::styled(
                            format!("  · missing: {} (known gap)", m.what),
                            Style::new().fg(Color::DarkGray),
                        );
                    }
                    let (mark, color) = problem_mark(m.required);
                    Line::styled(
                        format!("  {mark} missing: {}", m.what),
                        Style::new().fg(color),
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
    let pad = link_column(entries);
    let items: Vec<ListItem> = entries
        .iter()
        .map(|e| ListItem::new(entry_line(app, e, pad, width)))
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

/// The Impact pane: the items changed since the base, and those affected downstream.
fn draw_impact(f: &mut Frame, app: &App, area: Rect) {
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let faint = Style::new().fg(Color::DarkGray);
    let Some(r) = &app.impact else {
        return;
    };
    let base = r.base.as_deref().unwrap_or("the last commit");
    let b = block(format!(" Impact: changes since {base} (b) "), active);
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
    let inner = b.inner(area);
    f.render_widget(b, area);
    // Below the rows, what the comparison leaves out.
    let area = below_rows(f, r.notes.clone(), r.rows.len().max(2), inner);
    if r.rows.is_empty() {
        let mut lines = vec![
            Line::styled(format!(" No item changed since {base}."), faint),
            Line::styled(" Press b to compare with another version.", faint),
        ];
        lines.extend((r.note.iter()).map(|n| Line::styled(format!(" {n}"), faint)));
        let p = Paragraph::new(lines).wrap(Wrap { trim: false });
        f.render_widget(p, area);
        return;
    }
    let width = (area.width as usize).saturating_sub(1);
    let w = app.ws.snapshot().world();
    let known: Vec<String> = w.ids.iter().flatten().map(|p| p.to_string()).collect();
    let heading = Style::new().fg(ACCENT).add_modifier(Modifier::BOLD);
    let lines: Vec<ListItem> = r
        .rows
        .iter()
        .map(|line| match line {
            super::impact::Row::Group { label, count, .. } => ListItem::new(row(
                vec![Span::styled(label.clone(), heading)],
                vec![Span::styled(count.to_string(), Style::new().fg(ACCENT))],
                width,
            )),
            super::impact::Row::Said(text) => ListItem::new(row(
                vec![Span::styled(format!("  {text}"), faint)],
                vec![],
                width,
            )),
            super::impact::Row::Item {
                item,
                at,
                note,
                mark,
            } => {
                let mut left = vec![Span::raw("  ")];
                let document = item.item_type == tyr_core::model::DOC_TYPE;
                // Another project's item says which: a customer's, say.
                let mut named = item.key.as_ref().map_or(8, |k| k.chars().count()) + 5;
                if let Some(p) = &item.project {
                    let name = tyr_core::api::current::project_name(p, &known);
                    named += name.chars().count();
                    left.push(Span::styled(format!("{name}:"), faint));
                }
                // `row` leaves the right end out unless 16 columns are left beside it: in a
                // narrow pane a sign stands for the word.
                let done = mark.as_deref() == Some("reviewed since");
                let sign = if done { "✓" } else { "!" };
                let marks = match &mark {
                    Some(m) => vec![Some(format!("({m})")), Some(sign.to_string())],
                    None => vec![None],
                };
                // The project and key keep the room, then the mark, which says what is to
                // do: the note gives way to the item it names, to its link, then the word to
                // its sign, and only then the note altogether (the panes beside show both).
                let room = |mark: &Option<String>| {
                    let taken = mark.as_ref().map_or(0, |m| m.chars().count() + 1);
                    width.checked_sub(named.max(16) + taken)
                };
                let (via, link) = match note.rsplit_once(' ') {
                    Some((via, link)) if note.starts_with("via ") => (via, link),
                    _ => ("", ""),
                };
                let whole = note;
                let notes = [note.as_str(), via, link];
                let notes = || notes.into_iter().filter(|n| !n.is_empty());
                let (note, mark) = (marks.iter())
                    .flat_map(|m| notes().map(move |n| (n, m)))
                    .chain(marks.iter().map(|m| ("", m)))
                    .find(|(n, m)| room(m).is_some_and(|r| n.chars().count() <= r))
                    .or(marks.last().map(|m| ("", m)))
                    .map_or(("", None), |(n, m)| (n, m.clone()));
                let room = room(&mark).unwrap_or(0);
                // A document's new values are what is looked for: cut, not left out.
                let cut = match document && note.is_empty() && room > 8 {
                    true => format!("{}…", whole.chars().take(room - 1).collect::<String>()),
                    false => note.to_string(),
                };
                let note = cut.as_str();
                match at.and_then(|r| Some((w.member(r.project)?.project, w.item(r)))) {
                    Some((p, it)) => left.extend(name_spans(item_key(p, it), it, false, false)),
                    None if document => {
                        left.push(Span::styled(
                            format!("{} ", item.file),
                            Style::new().fg(ACCENT),
                        ));
                        left.push(Span::raw(item.title.clone()));
                    }
                    // Removed: as it was.
                    None => {
                        if let Some(k) = &item.key {
                            left.push(Span::styled(format!("{k} "), faint));
                        }
                        left.push(Span::styled(item.title.clone(), faint));
                    }
                }
                let mut right = Vec::new();
                if !note.is_empty() {
                    right.push(Span::styled(note.to_string(), faint));
                }
                if let Some(m) = mark {
                    let style = match m.as_str() {
                        "(suspect)" | "!" => Style::new().fg(Color::Yellow),
                        _ => faint,
                    };
                    let gap = if note.is_empty() { "" } else { " " };
                    right.push(Span::styled(format!("{gap}{m}"), style));
                }
                ListItem::new(row(left, right, width))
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
    let mut state = ListState::default().with_selected(Some(r.selected));
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area, state.offset()));
}

fn draw_tree(f: &mut Frame, app: &App, area: Rect) {
    match app.perspective {
        Perspective::Document => return draw_outline(f, app, area),
        Perspective::Check => return draw_check(f, app, area),
        Perspective::Impact => return draw_impact(f, app, area),
        Perspective::Browse
        | Perspective::Log
        | Perspective::Review
        | Perspective::Search
        | Perspective::Model => {}
    }
    let active = app.pane == Pane::Tree && matches!(app.mode, Mode::Browse);
    let mut title = if app.tree.mode == super::tree::TreeMode::Current {
        // The trace of one item: named after it.
        let of = app
            .tree
            .rows
            .iter()
            .find(|r| r.key == super::tree::CUR_ROOT)
            .and_then(Row::item);
        let mut t = vec![Span::styled(
            " Current",
            Style::new().add_modifier(Modifier::BOLD),
        )];
        if let Some(r) = of {
            let s = app.ws.summary_ref(r);
            t.push(Span::raw(format!(": {}", s.key.unwrap_or(s.short_id))));
        }
        t.push(Span::styled(" (z m) ", Style::new().fg(Color::DarkGray)));
        t
    } else {
        vec![
            Span::raw(" Tree by "),
            Span::styled(
                app.tree.mode.label(),
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Span::styled(" (z m) ", Style::new().fg(Color::DarkGray)),
        ]
    };
    // Current shows the trace whole: the filter and obsolete items are the tree's.
    let current = app.tree.mode == super::tree::TreeMode::Current;
    if app.tree.show_obsolete && !current {
        title.push(Span::styled(
            "with obsolete (z o) ",
            Style::new().fg(Color::DarkGray),
        ));
    }
    if let Some(n) = app.tree.match_count().filter(|_| !current) {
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
    let area = if heads.is_empty() || !app.tree.filtered() || current {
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
        let msg = if app.tree.mode == super::tree::TreeMode::Current {
            match &app.tree.current {
                // The item traced is gone (deleted, or its file moved away).
                Some(_) => " The item traced is gone. Press . to trace from the focused item.",
                None => " Choose an item: its trace shows here (z m for the tree).",
            }
        } else if app.filter.is_some() {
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
    // The projects known, for another project's name in the layout current.
    let known: Vec<String> = world.ids.iter().flatten().map(|s| s.to_string()).collect();
    let rows: Vec<ListItem> = app
        .tree
        .rows
        .iter()
        .map(|r| {
            let current = app.tree.mode == super::tree::TreeMode::Current;
            let marker = match (r.expandable, r.expanded) {
                // The layout current's item.
                _ if current && r.key == super::tree::CUR_ROOT => "◉ ",
                (true, true) => "▾ ",
                (true, false) => "▸ ",
                (false, _) if r.depth == 0 || matches!(r.kind, RowKind::More { .. }) => "  ",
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
                RowKind::Item { item, cycle, link } => {
                    let Some(m) = world.member(item.project) else {
                        return ListItem::new(Line::default());
                    };
                    let p = m.project;
                    let it = &p.items[item.item];
                    let here = app.focus == Some(*item);
                    // Context for a filter's matches is dimmed, and so are obsolete items;
                    // the matches read as usual.
                    let dim = r.context || it.obsolete;
                    let mut key = item_key(p, it);
                    if current {
                        // The link to the row it hangs under, and another project's
                        // item as PROJECT:KEY, as the web UI's Current.
                        // Under 40 columns the key and title keep the room: the item pane
                        // names the link.
                        if let Some(l) = link.as_ref().filter(|_| width >= 40) {
                            spans.push(Span::styled(format!("{l} "), guide));
                        }
                        if let (Some(id), Some(k)) =
                            (world.ids[item.project].filter(|_| item.project > 0), &key)
                        {
                            // Named as the web UI names it (`current::project_name`).
                            let name = tyr_core::api::current::project_name(id, &known);
                            key = Some(format!("{name}:{k}"));
                        }
                    }
                    spans.extend(name_spans(key, it, dim, here));
                    if *cycle {
                        spans.push(Span::styled(" ↺ cycle", guide));
                    }
                    // The status only where the title keeps room enough to be read.
                    if let Some(m) = fresh_span(app, *item) {
                        right.push(m);
                    }
                    if let Some(m) = mark_span(app, *item) {
                        if !right.is_empty() {
                            right.push(Span::raw(" "));
                        }
                        right.push(m);
                    }
                    if let Some(st) = status_of(p, it, app.rendered) {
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
                RowKind::File { path, items, .. } => {
                    let name = path.rsplit('/').next().unwrap_or(path);
                    spans.push(Span::raw(name.to_string()));
                    spans.push(Span::styled(format!(" {items}"), guide));
                }
                // After "Fold all" (z M): Enter shows them.
                RowKind::More { n, .. } => spans.push(Span::styled(format!("{n} more"), guide)),
                // The layout current: a broken link's target, or no links.
                RowKind::Note(t) => spans.push(Span::styled(t.clone(), guide)),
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
    let mut state = ListState::default()
        .with_selected(Some(app.tree.sel))
        .with_offset(app.tree.view_offset(rows_area.height as usize));
    f.render_stateful_widget(list, area, &mut state);
    app.tree.offset.set(state.offset());
    app.hits.borrow_mut().left = Some((rows_area, state.offset()));
}

fn draw_center(f: &mut Frame, app: &App, area: Rect) {
    // A broken link that is in no item: its row is too short for what is wrong and the command.
    if let Some(p) = app.broken_link().filter(|p| p.item.is_none()) {
        let b = block(" Broken link ", false);
        let d = &p.diagnostic;
        let faint = Style::new().fg(Color::DarkGray);
        let lines = vec![
            Line::styled(format!("{}:{}", d.file, d.line), faint),
            Line::raw(d.message.clone()),
        ];
        let width = b.inner(area).width as usize;
        let rows: Vec<Line> = (lines.into_iter())
            .flat_map(|l| wrap_line(l, width))
            .collect();
        f.render_widget(Paragraph::new(rows).block(b), area);
        return;
    }
    if let Some((k, path)) = app.tree_doc() {
        let lines = doc_lines(app, k, &path);
        let b = block(" Document ", false);
        let inner = b.inner(area);
        let rows: Vec<Line> = (lines.into_iter())
            .flat_map(|l| wrap_line(l, inner.width as usize))
            .collect();
        f.render_widget(Paragraph::new(rows).block(b), area);
        return;
    }
    let Some(i) = app.focus else {
        f.render_widget(
            Paragraph::new("No items.").block(block(" Item ", false)),
            area,
        );
        return;
    };
    let (lines, links) = item_lines(app, i);
    // Wrapped here, not by the paragraph, to know on which rows the links end up.
    let b = block(" Item ", false);
    let inner = b.inner(area);
    let results = ui_results::of_item(app, i, inner);
    let own = Rect {
        height: inner.height - results.least,
        ..inner
    };
    let mut rows = wrap_with_links(app, lines, &links, own, 0);
    if results.least > 0 && rows.len() > own.height as usize {
        // What is cut off, such as half a message, is seen to be.
        rows.truncate((own.height as usize).saturating_sub(1));
        rows.push(Line::raw("…"));
    }
    rows.truncate(inner.height as usize);
    let room = inner.height as usize - rows.len();
    rows.extend(results.within(room));
    f.render_widget(Paragraph::new(rows).block(b), area);
}

/// `lines` wrapped to the width of `inner`, with the rows the web links in `links` end up
/// on recorded for the mouse; `top` rows are scrolled away.
fn wrap_with_links(
    app: &App,
    lines: Vec<Line<'static>>,
    links: &[(usize, String)],
    inner: Rect,
    top: usize,
) -> Vec<Line<'static>> {
    let mut rows: Vec<Line> = Vec::new();
    let mut hits = app.hits.borrow_mut();
    for (k, line) in lines.into_iter().enumerate() {
        let wrapped = wrap_line(line, inner.width as usize);
        if let Some((_, url)) = links.iter().find(|(at, _)| *at == k) {
            for r in rows.len()..rows.len() + wrapped.len() {
                if (top..top + inner.height as usize).contains(&r) {
                    let y = inner.y + (r - top) as u16;
                    hits.links
                        .push((Rect::new(inner.x, y, inner.width, 1), url.clone()));
                }
            }
        }
        rows.extend(wrapped);
    }
    rows
}

/// What the item pane says about the document at `path` of project `k`: its title and
/// type, path, id, layout and fields, and how many items it holds.
fn doc_lines(app: &App, k: usize, path: &str) -> Vec<Line<'static>> {
    let snap = app.ws.snapshot();
    let world = snap.world();
    let Some(project) = world.member(k).map(|m| m.project) else {
        return Vec::new();
    };
    let Some(d) = project.doc(path) else {
        return vec![Line::raw(format!("{path}: not a document any more"))];
    };
    let faint = Style::new().fg(Color::DarkGray);
    let mut lines = vec![
        Line::from(vec![
            Span::styled(
                d.key.clone(),
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            Span::styled(" · ", faint),
            Span::styled(
                tyr_core::model::DOC_TYPE.to_string(),
                Style::new().fg(Color::Magenta),
            ),
        ]),
        Line::styled(d.title.clone(), Style::new().add_modifier(Modifier::BOLD)),
    ];
    let field =
        |k: &str, v: String| Line::from(vec![Span::styled(format!("{k}: "), faint), Span::raw(v)]);
    lines.push(field("items", d.items.len().to_string()));
    if d.raw_id.is_some() {
        lines.push(field("id", d.id.clone()));
    }
    if let Some(l) = d.tag.as_ref().and_then(|t| t.layout.clone()) {
        lines.push(field("tyr-layout", l));
    }
    let t = tyr_core::model::DOC_TYPE;
    for (k, v) in &d.fields {
        lines.push(match app.rendered {
            true => field(
                &project.model.field_name(t, k),
                project.model.value_shown(t, k, v),
            ),
            false => field(k, value_text(v)),
        });
    }
    // The fields the model declares and this document leaves unset, to be set with Space s
    // (which names them alike).
    let unset: Vec<std::borrow::Cow<str>> = (project.model.documents.fields.iter())
        .filter(|f| !d.fields.contains_key(&f.name))
        .map(|f| match app.rendered {
            true => f.shown_name(&project.model.display),
            false => std::borrow::Cow::Borrowed(f.name.as_str()),
        })
        .collect();
    if !unset.is_empty() {
        lines.push(Line::styled(
            format!("not set: {}", unset.join(", ")),
            faint,
        ));
    }
    lines
}

/// What the item pane says about item `i`: key, type and status, title, fields, and what
/// check finds in it; with the lines that hold a web link, and its address.
/// How many lines of a value of several lines the item pane shows (ADR 0027).
const LONG_SHOWN: usize = 4;

fn item_lines(
    app: &App,
    i: tyr_core::graph::ItemRef,
) -> (Vec<Line<'static>>, Vec<(usize, String)>) {
    item_lines_for(app, i, false)
}

/// [`item_lines`]; `judged`, for Review: its file beside its type, and nothing said of the
/// links that wait for review, which is what the view is about.
fn item_lines_for(
    app: &App,
    i: tyr_core::graph::ItemRef,
    judged: bool,
) -> (Vec<Line<'static>>, Vec<(usize, String)>) {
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
    let status = status_of(project, it, app.rendered);
    if let Some(st) = &status {
        head.push(Span::styled(" · ", faint));
        head.push(Span::styled(st.clone(), Style::new().fg(Color::Green)));
    }
    if it.obsolete {
        head.push(Span::styled("  obsolete", Style::new().fg(Color::Yellow)));
    }
    if app.is_pinned(i) {
        head.push(Span::styled("  (pinned)", faint));
    }
    if judged {
        head.push(Span::styled(format!("  {}", it.file), faint));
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
    // Its document, with the document's own fields.
    if let Some(d) = project.docs.get(it.doc).filter(|_| !judged) {
        let mut spans = vec![Span::styled("document: ", faint), Span::raw(d.key.clone())];
        let about = match app.rendered {
            true => crate::render::doc_about_shown(d, &project.model),
            false => crate::render::doc_about(d),
        };
        if !about.is_empty() {
            spans.push(Span::styled(format!("  {about}"), faint));
        }
        lines.push(Line::from(spans));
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
    // Rendered, names and fixed values read as the model shows them (ADR 0037).
    let model = &project.model;
    let value_of = |k: &str, v: &serde_json::Value| match app.rendered {
        true => model.value_shown(&it.item_type, k, v),
        false => value_text(v),
    };
    for (k, v) in it.fields.iter().filter(|(k, _)| shown(k)) {
        let name: &str = &match app.rendered {
            true => model.field_name(&it.item_type, k),
            false => std::borrow::Cow::Borrowed(k.as_str()),
        };
        if let Some(l) = tyr_core::model::WebLink::from_json(v) {
            links.push((lines.len(), l.url.clone()));
            let spans = vec![
                Span::styled(format!("{name}: "), faint),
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
        let fd = def.and_then(|d| d.field(k));
        // A derived value reads `name = value`: computed, never set (ADR 0026).
        if fd.is_some_and(|f| f.derive.is_some()) {
            lines.push(Line::from(vec![
                Span::styled(format!("{name} = "), faint),
                Span::raw(value_of(k, v)),
            ]));
            continue;
        }
        // A value of several lines: its first lines below its name, then how many more
        // there are and where they are read (ADR 0027).
        if fd.is_some_and(|f| f.kind.is_long()) {
            let text = value_text(v);
            let all: Vec<&str> = text.lines().collect();
            lines.push(Line::styled(format!("{name}:"), faint));
            for l in all.iter().take(LONG_SHOWN) {
                lines.push(Line::raw(format!("  {l}")));
            }
            if all.len() > LONG_SHOWN {
                lines.push(Line::styled(
                    format!("  … {} more lines (space v reads)", all.len() - LONG_SHOWN),
                    faint,
                ));
            }
            continue;
        }
        lines.push(Line::from(vec![
            Span::styled(format!("{name}: "), faint),
            Span::raw(value_of(k, v)),
        ]));
    }
    // Its references, both ways; they go to the item (or document) with u or a click.
    if app.focus == Some(i) {
        for (label, url) in app.ref_links() {
            if url.is_empty() {
                lines.push(Line::styled(label, Style::new().fg(Color::Red)));
                continue;
            }
            links.push((lines.len(), url));
            // `ref → `, `ref ← `, `query ← `: the words before the target.
            let cut = label.find(['→', '←']).map_or(0, |i| i + '→'.len_utf8() + 1);
            let (head, rest) = label.split_at(cut.min(label.len()));
            lines.push(Line::from(vec![
                Span::styled(head.to_string(), faint),
                Span::styled(
                    rest.to_string(),
                    Style::new()
                        .fg(Color::Blue)
                        .add_modifier(Modifier::UNDERLINED),
                ),
            ]));
        }
    }
    // What check finds in it, where it is looked at.
    if i.is_local() {
        use tyr_core::diagnostic::Code;
        for p in app.check.of(i.item) {
            if judged && matches!(p.diagnostic.code, Code::SuspectLink | Code::UnreviewedLink) {
                continue;
            }
            let error = p.diagnostic.severity == tyr_core::diagnostic::Severity::Error;
            let (mark, color) = problem_mark(error);
            lines.push(Line::styled(
                format!("{mark} {}", p.diagnostic.message),
                Style::new().fg(color),
            ));
        }
    }
    // Dim and without a mark: no problem of it.
    for a in app.check.known_of(i) {
        let said = tyr_core::api::known_gaps::without(&a.missing, &a.reason);
        lines.push(Line::styled(format!("· known gap: {said}"), faint));
    }
    if i.is_local() {
        // Last, dim too.
        for (n, p) in app.check.only_strict_of(i.item).enumerate() {
            if n == 0 {
                let heading = tyr_core::api::check::shown::HEADING;
                lines.push(Line::styled(format!("{heading}:"), faint));
            }
            lines.push(Line::styled(format!("· {}", p.diagnostic.message), faint));
        }
    }
    (lines, links)
}

/// An item's text as the text pane shows it, `width` columns wide: rendered when `v` is
/// on and a visualization applies, else as tyr read it; with the mode for a title.
fn text_lines(app: &App, r: tyr_core::graph::ItemRef, width: u16) -> (Vec<Line<'static>>, String) {
    let it = app.ws.item_ref(r);
    match app.rendered.then(|| view::for_item(it)).flatten() {
        Some(v) => (
            v.render(&shown_text(app, r), width),
            format!("rendered {}", v.name()),
        ),
        None => (
            it.data
                .lines()
                .flat_map(|l| wrap_line(Line::raw(l.to_string()), width as usize))
                .collect(),
            "plain text".to_string(),
        ),
    }
}

/// An item's text as rendered views show it: each reference a link to the item it names,
/// as it is now, and each autolink a link.
fn shown_text(app: &App, r: tyr_core::graph::ItemRef) -> String {
    tyr_core::refs::display_item(&app.ws.snapshot().world(), r)
}

/// A line wrapped to `width` columns, at a blank where there is one, its styles kept, a tab
/// as four blanks (a terminal's cell holds none).
pub(super) fn wrap_line(line: Line<'static>, width: usize) -> Vec<Line<'static>> {
    let width = width.max(1);
    let chars: Vec<(char, Style)> = line
        .spans
        .iter()
        .flat_map(|s| s.content.chars().map(move |c| (c, s.style)))
        .flat_map(|(c, st)| match c {
            '\t' => std::iter::repeat_n((' ', st), 4),
            _ => std::iter::repeat_n((c, st), 1),
        })
        .collect();
    let columns = |c: char| c.width().unwrap_or(0);
    let tabs = line.spans.iter().any(|s| s.content.contains('\t'));
    if !tabs && chars.iter().map(|c| columns(c.0)).sum::<usize>() <= width {
        return vec![line];
    }
    // A hanging indent: rows after the first continue under the line's own leading
    // spaces, at most half the width so that a narrow pane still shows text.
    let indent = (chars.iter().take_while(|c| c.0 == ' ').count()).min(width / 2);
    let mut out = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let pad = if out.is_empty() { 0 } else { indent };
        let room = width - pad;
        let mut used = 0;
        let fit = chars[start..].iter().take_while(|c| {
            used += columns(c.0);
            used <= room
        });
        // One at least, however narrow the pane.
        let mut end = start + fit.count().max(1);
        if end < chars.len()
            && let Some(b) = chars[start..end].iter().rposition(|c| c.0 == ' ')
            && chars[start..start + b].iter().any(|c| c.0 != ' ')
        {
            end = start + b + 1;
        }
        let mut spans: Vec<Span<'static>> = Vec::new();
        if pad > 0 {
            spans.push(Span::raw(" ".repeat(pad)));
        }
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
        // Each row keeps the line's own style (a finding's colour, a faint note).
        let mut row = Line::from(spans).style(line.style);
        row.alignment = line.alignment;
        out.push(row);
        start = end;
    }
    out
}

/// The focused item's text as the Text pane shows it, as rows `width` columns wide.
pub fn focused_text_rows(app: &App, width: u16) -> Vec<Line<'static>> {
    app.focus
        .map(|r| text_lines(app, r, width).0)
        .unwrap_or_default()
}

fn draw_data(f: &mut Frame, app: &App, area: Rect) {
    // A document on the tree's file row: read in Document.
    if let Some((_, path)) = app.tree_doc() {
        let p = Paragraph::new(Line::styled(
            "2 reads the document",
            Style::new().fg(Color::DarkGray),
        ))
        .block(block(format!(" {path} "), false));
        f.render_widget(p, area);
        return;
    }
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
    let mut lines = focused_text_rows(app, inner.width);
    let total = lines.len();
    if let Mode::Find(fd) = &app.mode
        && app.perspective == Perspective::Browse
    {
        let hits = super::find::hits(&lines, &fd.query);
        lines = super::find::mark(lines, &hits, Some(fd.current));
    }
    let para = Paragraph::new(lines);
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
            Paragraph::new(" No document is open: / opens one.").block(block(" Document ", active)),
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
    // The document's own fields.
    let snap = app.ws.snapshot();
    let world = snap.world();
    let fields = (world.member(d.project))
        .and_then(|m| m.project.doc(&d.doc.file))
        .map(|doc| {
            (doc.fields.iter())
                .map(|(k, v)| format!("{k}={}  ", value_text(v)))
                .collect::<String>()
        })
        .unwrap_or_default();
    if d.items_only {
        title.push(Span::styled(
            "items only (z i) ",
            Style::new().fg(Color::Yellow),
        ));
    }
    // Last, and at most a third of the width: what the title says before stays whole.
    let room = (area.width as usize / 3).max(8);
    if !fields.is_empty() {
        let fields = fields.trim_end();
        let shown = if fields.chars().count() > room {
            let cut: String = fields.chars().take(room - 1).collect();
            format!("{cut}… ")
        } else {
            format!("{fields} ")
        };
        title.push(Span::styled(shown, Style::new().fg(ACCENT)));
    }
    let b = block(Line::from(title), active);
    let inner = b.inner(area);
    d.size.set((inner.width, inner.height));
    let mut laid = app.doc_laid(inner.width as usize).unwrap_or_default();
    if let Mode::Find(fd) = &app.mode {
        let hits = super::find::hits(&laid.lines, &fd.query);
        laid.lines = super::find::mark(std::mem::take(&mut laid.lines), &hits, Some(fd.current));
    }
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
        hits.doc_blocks = laid.blocks.clone();
        // A click on a link of the prose follows it (the clicks on items come after).
        for (row, c0, c1, url) in &laid.links {
            if (top..top + height).contains(row) && *c0 < inner.width {
                let y = inner.y + (row - top) as u16;
                let w = c1.min(&inner.width) - c0;
                hits.links
                    .push((Rect::new(inner.x + c0, y, w, 1), url.clone()));
            }
        }
    }
    // The chosen text (V) stands out, row by row across the pane.
    if let Some(c) = app.choice() {
        let chosen =
            || (laid.blocks.iter()).filter(|b| b.part == c.part && c.range().contains(&b.block));
        let first = chosen().map(|b| b.rows.0).min();
        let last = chosen().map(|b| b.rows.1).max();
        if let (Some(first), Some(last)) = (first, last) {
            let tint = Style::new().bg(Color::DarkGray);
            for l in laid.lines.iter_mut().take(last + 1).skip(first) {
                let pad = (inner.width as usize).saturating_sub(l.width());
                let mut line = std::mem::take(l).patch_style(tint);
                line.spans.push(Span::styled(" ".repeat(pad), tint));
                *l = line;
            }
        }
    }
    // An empty file: what makes something in it, where an item may be.
    if d.doc.parts.is_empty() && app.new_item_hint().is_some() {
        let hint = " Nothing here yet: n makes an item";
        laid.lines = vec![Line::styled(hint, faint)];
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
            OutlineRow::File { path, open, refs } => ListItem::new(row(
                vec![Span::styled(
                    format!("{} {path}", if *open { "▾" } else { "▸" }),
                    if *open {
                        Style::new().add_modifier(Modifier::BOLD)
                    } else {
                        faint
                    },
                )],
                // A document with references and no items of its own.
                match refs {
                    Some(n) => vec![Span::styled(
                        format!("╎ {n} reference{}", if *n == 1 { "" } else { "s" }),
                        faint,
                    )],
                    None => Vec::new(),
                },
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
            OutlineRow::Item(x) | OutlineRow::Listed(x) => {
                let listed = matches!(r, OutlineRow::Listed(_));
                let it = app.ws.item_ref(*x);
                // An item of another file or project, by the name it has there.
                let key = if x.is_local() && !listed {
                    item_key(p, it)
                } else {
                    app.ws.summary_ref(*x).key
                };
                let mut left = vec![
                    Span::raw("   "),
                    // Dashed, as in the document: the item is held elsewhere.
                    if listed {
                        Span::styled("╎ ", faint)
                    } else {
                        Span::styled("● ", Style::new().fg(ACCENT))
                    },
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

/// `2026-12-03  1019174a  summary`, or the row of uncommitted changes.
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
pub(super) fn compared_row(d: &ItemDiff) -> Line<'static> {
    let (what, color) = match d.change {
        ItemChange::Added => ("added    ", Color::Green),
        ItemChange::Modified => ("modified ", Color::Yellow),
        ItemChange::Removed => ("removed  ", Color::Red),
        ItemChange::Unchanged => ("unchanged", Color::DarkGray),
    };
    let it = &d.item;
    let mut spans = vec![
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
        super::diff::became(d),
    ];
    // Made from the text, or turned back into it, after the title as in `tyr log`: cut
    // first on a narrow pane, where the diff below says it.
    if d.prose.is_some() {
        let p = tyr_core::api::from_text::Prose::row(d.change == ItemChange::Added);
        spans.push(Span::styled(
            format!("  {p}"),
            Style::new().fg(Color::DarkGray),
        ));
    }
    // Of a document the new values, as in `tyr log`.
    let words = DocumentChange::of(d).words(d.change == ItemChange::Modified);
    if !words.is_empty() {
        spans.push(Span::styled(
            format!("  {words}"),
            Style::new().fg(Color::DarkGray),
        ));
    }
    Line::from(spans)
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

/// Draw `lines`, wrapped, at the foot of a list's `area`, at most half of it or what its
/// `rows` leave, cut with `…`; the area left for the rows.
fn below_rows(f: &mut Frame, lines: Vec<String>, rows: usize, area: Rect) -> Rect {
    if lines.is_empty() {
        return area;
    }
    let dim = Style::new().fg(Color::DarkGray);
    let width = area.width as usize;
    let mut lines: Vec<Line> = (lines.iter())
        .flat_map(|l| super::document::plain_lines(l, width, dim))
        .collect();
    let height = area.height as usize;
    let room = (height / 2).max(height.saturating_sub(rows));
    cut_lines(&mut lines, room, width);
    let h = lines.len() as u16;
    let [list, foot] = Layout::vertical([Constraint::Min(0), Constraint::Length(h)]).areas(area);
    f.render_widget(Paragraph::new(lines), foot);
    list
}

/// Keep `room` of the lines, the last one ending in `…` where some are left out.
fn cut_lines(lines: &mut Vec<Line>, room: usize, width: usize) {
    if lines.len() <= room {
        return;
    }
    lines.truncate(room);
    if let Some(last) = lines.last_mut() {
        let mut text: String = last.to_string();
        if text.chars().count() >= width {
            text = text.chars().take(width.saturating_sub(1)).collect();
        }
        // A line holds its style itself or in its words.
        let style = (last.spans.first()).map_or(last.style, |s| last.style.patch(s.style));
        *last = Line::styled(text + "…", style);
    }
}

/// A project's id without what stands before its last `/`: what tells it from the others of one
/// owner, where there is no room for all of it.
fn last_part(id: &str) -> &str {
    id.rsplit('/').next().unwrap_or(id)
}

/// The commits, newest first, the selected one and the marked one standing out.
fn draw_log_rows(f: &mut Frame, app: &App, h: &History, area: Rect) {
    let v = &h.log;
    let dim = Style::new().fg(Color::DarkGray);
    let (what, other) = match v.subject {
        Subject::Item(_) => (format!(" Log of {} ", v.heading), "· z a: all items "),
        Subject::Project => (format!(" Log: {} ", v.heading), "· z a: this item "),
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
                    let items = format!("{n} item{}", if n == 1 { "" } else { "s" });
                    match (r.model, n) {
                        (true, 0) => "model".to_string(),
                        (true, _) => format!("model, {items}"),
                        (false, _) => items,
                    }
                }
                Some(c) => match r.merged {
                    Some(what) => format!("{what} · {}", c.author),
                    None => c.author.clone(),
                },
                None => String::new(),
            };
            // Before the subject: whose it is, when it is not this project's. Both are cut
            // where they do not fit, so that some of each is read; without the room for that,
            // the name alone, instead of the number of items.
            if let Some(p) = &r.whose {
                let subject = left.pop().unwrap_or_default();
                let used: usize = left.iter().map(|s| s.width()).sum();
                let room = width.saturating_sub(used + right.width() + 4);
                let most = (room.saturating_sub(subject.width())).max(room / 2);
                if most < 6 {
                    let name = format!("[{}]", fitted(last_part(p), 10));
                    return ListItem::new(row(left, vec![Span::styled(name, dim)], width));
                }
                let name = if p.width() > most { last_part(p) } else { p };
                left.push(Span::styled(format!("[{}] ", fitted(name, most)), dim));
                left.push(subject);
            }
            ListItem::new(row(left, vec![Span::styled(right, dim)], width))
        })
        .collect();
    if v.more() {
        let text = if v.loading && v.older {
            "  reading older history…".to_string()
        } else {
            match &v.read_to {
                Some(d) => format!("  ↓ older history (read back to {})", &d[..d.len().min(10)]),
                None => "  ↓ older history".to_string(),
            }
        };
        rows.push(ListItem::new(Line::styled(text, dim)));
    }
    let left_out = tyr_core::api::history::unlisted_words(v.unlisted.0 + v.unlisted.1, v.asked);
    rows.extend(left_out.map(|w| {
        let text = wrap_line(Line::styled(w, dim), width.saturating_sub(2));
        let indented = text.into_iter().map(|mut l| {
            l.spans.insert(0, Span::raw("  "));
            l
        });
        ListItem::new(indented.collect::<Vec<_>>())
    }));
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
            "Uncommitted changes, since the last commit",
            bold,
        )],
        Versions::Commit(c) => match log
            .row_of(Some(c))
            .and_then(|r| Some((log.rows[r].commit.as_ref()?, &log.rows[r].whose)))
        {
            Some((c, whose)) => vec![
                Line::styled(c.summary.clone(), bold),
                Line::from(vec![
                    Span::styled(
                        format!("{}  ", short(&c.id)),
                        Style::new().fg(Color::Yellow),
                    ),
                    // Whose it is, when it is not this project's: before what gives way.
                    Span::raw(whose.as_ref().map_or(String::new(), |p| format!("[{p}]  "))),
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
            for m in &r.model {
                head.push(Line::from(vec![
                    Span::styled("model  ", Style::new().fg(Color::Yellow)),
                    Span::raw(m.clone()),
                ]));
            }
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
    // Too narrow for all of it: the versions give way (the diff's first line names them, and
    // the commit pane the commit).
    let heads = [
        (format!(" Diff: {}  ", v.versions.describe()), true),
        (" Diff  ".to_string(), true),
    ];
    let b = block(diff_title(v, &heads, inner.width), active);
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

/// The title of a diff `width` columns wide: the first of `heads` with room for the diff's
/// settings behind it, else the last. Those the user chose always stand there; `false` beside
/// a head leaves out whether lines or words are compared.
fn diff_title(v: &DiffView, heads: &[(String, bool)], width: u16) -> Line<'static> {
    let side = v.is_side_by_side(width);
    let mut chosen = Vec::new();
    if v.ignore_whitespace {
        chosen.push(Span::styled(
            "whitespace ignored (z w) ",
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
        chosen.push(Span::styled(
            format!("hidden: {} (z) ", hidden.join(", ")),
            Style::new().fg(Color::Yellow),
        ));
    }
    let with = |head: &str, words: bool| {
        let mut title = vec![Span::raw(head.to_string())];
        if v.loading {
            title.push(Span::styled("comparing… ", Style::new().fg(Color::Yellow)));
        }
        title.push(Span::styled(
            format!(
                "{} (s)  {}{} (v) ",
                if side { "side by side" } else { "inline" },
                match (words, v.words) {
                    (false, _) => "",
                    (true, true) => "words (z W)  ",
                    (true, false) => "lines (z W)  ",
                },
                if v.rendered { "rendered" } else { "plain" }
            ),
            Style::new().fg(Color::DarkGray),
        ));
        title.extend(chosen.iter().cloned());
        title
    };
    let mut title = Vec::new();
    for (head, words) in heads {
        title = with(head, *words);
        if title.iter().map(Span::width).sum::<usize>() <= width as usize {
            break;
        }
    }
    Line::from(title)
}

fn draw_footer(f: &mut Frame, app: &App, area: Rect) {
    let width = area.width as usize;
    let vcs = app.ws.project().model.vcs.is_some();
    // While changes by others are new: an empty key is left out.
    let activity = if app.activity.new_count() > 0 {
        ("A", "activity")
    } else {
        ("", "")
    };
    let line = if let Mode::Find(fd) = &app.mode {
        let (hits, _, _) = app.find_hits(&fd.query);
        let place = match (&app.doc, app.perspective) {
            (Some(d), Perspective::Document) => d.doc.file.clone(),
            _ => app
                .focus
                .map(|r| app.ws.summary_ref(r).name())
                .unwrap_or_default(),
        };
        let count = match (fd.query.is_empty(), hits.len()) {
            (true, _) => String::new(),
            (false, 0) => "no matches".into(),
            (false, n) => format!("{} of {n}", fd.current.min(n - 1) + 1),
        };
        let faint = Style::new().fg(Color::DarkGray);
        Line::from(vec![
            Span::styled(
                format!(" Find in {place}: "),
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Span::raw(fd.query.clone()),
            Span::styled("▏", Style::new().fg(ACCENT)),
            Span::styled(format!("  {count}"), Style::new().fg(Color::Yellow)),
            Span::styled("   enter/↓ next · ↑ previous · esc close", faint),
        ])
    } else if app.perspective == Perspective::Document
        && let Some(c) = app.choice()
    {
        // Text chosen to make items of (V).
        let blocks = app
            .doc
            .as_ref()
            .map(|d| d.blocks(c.part))
            .unwrap_or_default();
        let words = tyr_core::api::create::prose::chosen_words(&blocks[c.range()]);
        // One heading alone is a place for an item, not the text of one.
        let make = match app.chosen_heading() {
            Some(_) => app.new_item_hint().map_or(("", ""), |n| ("n", n)),
            None => ("c", "make items"),
        };
        let mut l = key_hints(
            &[
                make,
                ("↑↓", "block"),
                ("shift+↑↓", "more"),
                ("esc", "let go"),
            ],
            width.saturating_sub(words.chars().count() + 10),
        );
        l.spans.insert(
            0,
            Span::styled(format!(" {words} chosen ·"), Style::new().fg(ACCENT)),
        );
        l
    } else if let Some(h) = app.history() {
        // Empty: nothing to go back to, and the hint is left out.
        let esc = if h.esc_clears() {
            "remove mark"
        } else if app.back.is_empty() {
            ""
        } else {
            "back"
        };
        let log = if app.tree.visible {
            "hide log"
        } else {
            "show log"
        };
        let keys: Vec<(&str, &str)> = match h.pane {
            LogPane::Log => vec![
                ("↑↓", "version"),
                ("m", "mark"),
                ("J K", "move mark"),
                ("tab", "commit, diff"),
                ("enter", "diff"),
                ("z", "view"),
                ("t", log),
                ("esc", esc),
                ("q", "quit"),
            ],
            LogPane::Commit => vec![
                ("↑↓", "item"),
                ("enter", "go to item"),
                ("< >", "older/newer"),
                ("z", "view"),
                ("t", log),
                ("tab", "diff"),
                ("esc", esc),
                ("q", "quit"),
            ],
            LogPane::Diff => vec![
                ("↑↓", "scroll"),
                ("n N", "next/prev change"),
                ("< >", "older/newer"),
                ("s", "side by side/inline"),
                ("z", "view"),
                ("t", log),
                ("tab", if app.tree.visible { "log" } else { "commit" }),
                ("esc", esc),
                ("q", "quit"),
                // Its state is in the title: this hint can give way first.
                ("v", if app.rendered { "plain" } else { "rendered" }),
            ],
        };
        let keys: Vec<(&str, &str)> = keys.into_iter().filter(|(_, d)| !d.is_empty()).collect();
        key_hints(&keys, width)
    } else if let Some(r) = app.review() {
        let list = if r.list { "hide list" } else { "show list" };
        // Tab names the pane it goes to.
        let next = match r.pane {
            RevPane::List if r.small().is_some() => "items",
            RevPane::List => "item",
            RevPane::Item if r.small().is_none() => "target",
            _ if r.list => "list",
            _ => "item",
        };
        let first = match r.pane {
            RevPane::List => ("↑↓", "link"),
            _ => ("↑↓", "scroll"),
        };
        let group = r.small().map(|k| (r.is_open(k), r.groups[k].links));
        let mark = match group {
            Some((_, n)) => format!("mark {n} reviewed"),
            None => "mark reviewed".into(),
        };
        let mut keys: Vec<(&str, &str)> = vec![("R", &mark), ("x", "no…"), first];
        match group {
            Some((false, _)) if r.pane == RevPane::List => keys.push(("→", "its links")),
            Some((true, _)) if r.pane == RevPane::List => keys.push(("←", "close")),
            _ => {}
        }
        let diff = r.diff.as_ref().filter(|_| r.pane == RevPane::Diff);
        if diff.is_some() {
            keys.extend([("n N", "next/prev change"), ("s", "side by side/inline")]);
        }
        // On a narrow screen the way to the other panes comes before the rest.
        let narrow = width < 90;
        if narrow {
            keys.push(("tab", next));
        }
        if group.is_none() {
            let enter = match r.none_waits() {
                true => "reviewed links",
                false => "go to item",
            };
            keys.extend([("enter", enter), ("d", "log"), ("space", "actions")]);
        }
        if app.marks_made.last().is_some() {
            keys.push(("U", "take back"));
        }
        let only = match r.narrow {
            Some(_) => ("F", "show all"),
            None => ("f", "show only…"),
        };
        keys.extend([
            ("tab", if narrow { "" } else { next }),
            only,
            ("z", "view"),
            ("t", list),
        ]);
        if !app.back.is_empty() {
            keys.push(("esc", "back"));
        }
        keys.push(("q", "quit"));
        if diff.is_some() {
            // Its state is in the title: this hint can give way first.
            keys.push(("v", if app.rendered { "plain" } else { "rendered" }));
        }
        let asked = match (r.current(), group) {
            (Some(l), _) => Some(tyr_core::api::review::holds(
                l.first.is_some(),
                l.state == "suspect",
                narrow,
            )),
            (None, Some(_)) => Some(tyr_core::api::review::all_hold(narrow)),
            (None, None) => None,
        };
        match asked {
            // What is asked, before the answers.
            Some(asked) => {
                let mut line = key_hints(&keys, width.saturating_sub(asked.len() + 2));
                line.spans.insert(0, Span::raw(format!(" {asked} ")));
                line
            }
            None => key_hints(&keys, width),
        }
    } else if app.perspective == Perspective::Model {
        model_keys(app, width)
    } else if app.perspective == Perspective::Search
        && !(app.pane == Pane::Tree && app.tree.visible)
    {
        use super::search::Part;
        let s = &app.search;
        // Several rows chosen: the actions are for them.
        let several = s.chosen.len() > 1;
        let together = match several {
            true => format!("{} chosen items", s.chosen.len()),
            false => String::new(),
        };
        match s.part {
            Part::Input => key_hints(
                &[
                    (
                        "enter",
                        if s.mode() == tyr_core::query::QueryMode::Cel {
                            "run"
                        } else {
                            "to the matches"
                        },
                    ),
                    ("ctrl+t", "words / query"),
                    ("↑", "earlier"),
                    ("tab", "matches"),
                    ("esc", "leave the box"),
                ],
                width,
            ),
            Part::Grid => key_hints(
                &[
                    ("↑↓", "item"),
                    ("space", &together),
                    ("m", "choose"),
                    ("shift+↑↓", "choose more"),
                    ("*", "all"),
                    ("enter", "only this"),
                    ("f", "search box"),
                    ("b", "build"),
                    ("tab", "read"),
                    ("+-", "resize"),
                    ("z", "view"),
                    ("q", "quit"),
                ],
                width,
            ),
            Part::Read => key_hints(
                &[
                    ("↑↓", "item"),
                    ("pgup pgdn", "scroll"),
                    ("tab", "search box"),
                    ("space", if several { &together } else { "actions" }),
                    ("2", "document"),
                    ("z", "view"),
                    ("q", "quit"),
                ],
                width,
            ),
        }
    } else if app.perspective == Perspective::Document && app.pane == Pane::Tree && app.tree.visible
    {
        // On a heading or a document: what makes an item there, first.
        let new = app.new_item_hint().map_or(("", ""), |n| ("n", n));
        let heading = matches!(app.selected_row(), Some(NonItem::Heading { .. }));
        key_hints(
            &[
                new,
                ("↑↓", if new.0.is_empty() { "move" } else { "" }),
                ("enter", if heading { "document" } else { "open" }),
                ("space", "actions"),
                ("tab", "document"),
                ("z", "view"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.perspective == Perspective::Document && app.pane == Pane::Doc {
        let u = u_hint(app);
        // While the selected item is out of view: the way back to it, first.
        let back = app.selected_away().map(|above| {
            let name = app
                .focus
                .map(|r| app.ws.summary_ref(r).name())
                .unwrap_or_default();
            format!("back to {name} {}", if above { "↑" } else { "↓" })
        });
        with_targets(
            app,
            &[
                back.as_deref().map_or(("", ""), |b| ("L", b)),
                // A document without items.
                app.new_item_hint().map_or(("", ""), |n| ("n", n)),
                ("↑↓", "item"),
                ("pgup pgdn", "scroll"),
                u.map_or(("", ""), |w| ("u", w)),
                ("v", if app.rendered { "plain" } else { "rendered" }),
                ("enter", "links"),
                ("space", "actions"),
                ("/", "go to"),
                ("z", "view"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible && app.perspective == Perspective::Impact {
        key_hints(
            &[
                ("↑↓", "item"),
                ("d", "diff"),
                ("b", "another base"),
                (
                    "enter",
                    match app.impact.as_ref().and_then(|r| r.document()) {
                        Some(_) => "read it",
                        None => "to its links",
                    },
                ),
                ("space", "actions"),
                ("z", "view"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible && app.results_shown() {
        key_hints(
            &[
                ("↑↓", "row"),
                ("e", "open the file at the line"),
                ("enter", "to the item's links"),
                ("z e", "problems"),
                ("z f", "files"),
                ("z c", "coverage"),
                ("space", "actions"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible && app.perspective == Perspective::Check {
        let coverage = app.check.options.coverage;
        key_hints(
            &[
                ("↑↓", if coverage { "item" } else { "problem" }),
                (
                    "enter",
                    match app.broken_link() {
                        Some(_) => "to its line",
                        None => "to its links",
                    },
                ),
                ("z c", if coverage { "problems" } else { "coverage" }),
                ("space", "actions"),
                ("1", "browse"),
                ("q", "quit"),
            ],
            width,
        )
    } else if let Some(k) = app.tree_project() {
        // Without the keys that act on an item.
        let in_page = app.pane == Pane::Lists;
        let numbers = if k == 0 { "its numbers" } else { "" };
        key_hints(
            &[
                ("↑↓", if in_page { "number" } else { "move" }),
                ("enter", if in_page { "open its list" } else { numbers }),
                ("esc", if in_page { "tree" } else { "" }),
                activity,
                ("/", "go to"),
                ("f", "filter"),
                ("z", "view"),
                ("4", "check"),
                ("q", "quit"),
            ],
            width,
        )
    } else if app.pane == Pane::Tree && app.tree.visible {
        key_hints(
            &[
                app.new_item_hint().map_or(("", ""), |n| ("n", n)),
                ("↑↓", "move"),
                ("←→", "fold"),
                ("space", "actions"),
                activity,
                ("/", "go to"),
                ("f", "filter"),
                ("z", "view"),
                ("tab", "links"),
                ("q", "quit"),
            ],
            width,
        )
    } else {
        // The most used first; history only where there is any.
        let mut keys = vec![("space", "actions")];
        if let Some(what) = u_hint(app) {
            keys.push(("u", what));
        }
        keys.extend([("⌫", "back"), activity, ("/", "go to"), ("4", "check")]);
        if app.reviews_links() {
            keys.push(("5", "review"));
        }
        if vcs {
            keys.extend([("6", "impact"), ("7", "log"), ("d", "diff")]);
        }
        keys.extend([
            ("a", "link"),
            ("c", "new child"),
            ("z", "view"),
            ("t", "tree"),
            ("p", "pin"),
        ]);
        if !app.pins.read.entries.is_empty() {
            keys.push(("'", "pinned"));
        }
        if !app.back.is_empty() {
            keys.push(("esc", "back"));
        }
        keys.push(("q", "quit"));
        with_targets(app, &keys, width)
    };
    f.render_widget(Paragraph::new(line), area);
}

/// The Model's keys: on the outline, the source or the summary.
fn model_keys(app: &App, width: usize) -> Line<'static> {
    let m = &app.model;
    let esc = if app.back.is_empty() { "" } else { "back" };
    let outline = if m.outline_shown() {
        "hide outline"
    } else {
        "outline"
    };
    let keys: Vec<(&str, &str)> = if m.in_outline && m.outline_shown() {
        vec![
            ("↑↓", "move"),
            ("enter", "show"),
            ("tab", "text"),
            ("t", outline),
            ("esc", esc),
            ("q", "quit"),
        ]
    } else if m.source {
        vec![
            ("↑↓", "scroll"),
            ("v", "summary"),
            ("t", outline),
            ("/", "go to"),
            ("esc", esc),
            ("q", "quit"),
        ]
    } else {
        vec![
            ("↑↓", "rule, type"),
            ("enter", "search its items"),
            ("v", "source"),
            ("t", outline),
            ("/", "go to"),
            ("z", "view"),
            ("1", "browse"),
            ("esc", esc),
            ("q", "quit"),
        ]
    };
    let keys: Vec<(&str, &str)> = keys.into_iter().filter(|(_, d)| !d.is_empty()).collect();
    key_hints(&keys, width)
}

/// Key hints led by where ← and → go, when the line has room for it and some keys.
/// What `u` does for the focused item, for the footer: `None` when it does nothing.
fn u_hint(app: &App) -> Option<&'static str> {
    let web = app.links().is_empty() && app.autolinks().is_empty();
    match (web, app.references().is_empty()) {
        (true, true) => None,
        (false, true) => Some("open link"),
        (true, false) => Some("go to ref"),
        (false, false) => Some("links/refs"),
    }
}

fn with_targets(app: &App, keys: &[(&str, &str)], width: usize) -> Line<'static> {
    // An empty key is a hint left out here.
    let keys: Vec<(&str, &str)> = keys
        .iter()
        .copied()
        .filter(|(k, _)| !k.is_empty())
        .collect();
    let keys = keys.as_slice();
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
    // An empty key is a hint left out here.
    for &(k, d) in (keys.iter()).filter(|(k, d)| !k.is_empty() && !d.is_empty()) {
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

pub(super) fn popup(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width.saturating_sub(2)).max(10);
    let h = h.min(area.height.saturating_sub(2)).max(3);
    Rect {
        x: area.x + (area.width.saturating_sub(w)) / 2,
        y: area.y + (area.height.saturating_sub(h)) / 3,
        width: w,
        height: h,
    }
}

pub(super) fn draw_picker(f: &mut Frame, area: Rect, p: &Picker) {
    draw_picker_at(f, area, p, &Asked::default());
}

/// [`draw_picker`] with, above what is typed, where the new item goes and why the last
/// answer was refused.
fn draw_picker_at(f: &mut Frame, area: Rect, p: &Picker, asked: &Asked) {
    let r = popup(
        area,
        (area.width * 4 / 5).max(40),
        (area.height * 3 / 4).max(8),
    );
    f.render_widget(Clear, r);
    let (found, all) = p.counts();
    let count = format!("({found}/{all})");
    let room = (r.width as usize).saturating_sub(count.len() + 5);
    // The file a list of places is of keeps both its ends.
    let title = match p.places.is_empty() {
        true => p.title.clone(),
        false => cut_middle(&p.title, room),
    };
    let mut outer = block(format!(" {title} {count} "), true);
    // The last row may be far down.
    let last = (p.keep_last.then(|| p.options.last()).flatten())
        .map(|o| format!("end: {}", o.label.trim().trim_end_matches('…')));
    let other = asked.other.map(str::to_string).or(last);
    if other.is_some() || asked.back {
        let enter = match !p.places.is_empty() && !asked.many {
            true => "enter: move",
            false => "enter: ok",
        };
        let keys = |back: bool| -> String {
            let back = back.then(|| "backspace: back".to_string());
            let all: Vec<String> = [Some(enter.to_string()), other.clone(), back]
                .into_iter()
                .chain([Some("esc: cancel".to_string())])
                .flatten()
                .collect();
            format!(" {} ", all.join("  "))
        };
        let whole = keys(asked.back);
        let fits = whole.chars().count() + 2 <= r.width as usize;
        let keys = if fits { whole } else { keys(false) };
        let faint = Style::new().fg(Color::DarkGray);
        outer = outer.title_bottom(Line::styled(keys, faint).right_aligned());
    }
    let inner = outer.inner(r);
    f.render_widget(outer, r);
    let mut head = place_lines(asked.place, inner.width);
    head.extend(error_lines(asked.error, inner.width));
    let [above, input, list] = Layout::vertical([
        Constraint::Length(head.len() as u16),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(inner);
    f.render_widget(Paragraph::new(head), above);
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("› ", Style::new().fg(ACCENT)),
            Span::raw(p.input.clone()),
            Span::styled("█", Style::new().fg(ACCENT)),
        ])),
        input,
    );
    if let Some(why) = &p.typed.why_none {
        let faint = Style::new().fg(Color::DarkGray);
        let why = Paragraph::new(why.as_str()).style(faint);
        f.render_widget(why.wrap(Wrap { trim: true }), list);
        return;
    }
    // Below the matches: what is typed is also in items that are not offered.
    let hidden = p.typed.hidden;
    let faint = Style::new().fg(Color::DarkGray);
    let mut note = Vec::new();
    if let Some(said) = &p.typed.below {
        note = super::document::plain_lines(said, list.width as usize, faint);
        // The options keep the most of a low window.
        note.truncate((list.height / 2).into());
    }
    let [list, below] = Layout::vertical([
        Constraint::Min(1),
        Constraint::Length(u16::from(hidden > 0) + note.len() as u16),
    ])
    .areas(list);
    f.render_widget(Paragraph::new(note), below);
    if hidden > 0 {
        let said = match hidden {
            1 => "1 obsolete item matches (z o shows obsolete items)".to_string(),
            n => format!("{n} obsolete items match (z o shows obsolete items)"),
        };
        let faint = Style::new().fg(Color::DarkGray);
        f.render_widget(Paragraph::new(format!("  {said}")).style(faint), below);
    }
    // Section headers, while nothing is typed (the options are then in their order).
    let headed = p.input.is_empty() && !p.headers.is_empty();
    let mut items: Vec<ListItem> = Vec::new();
    let mut selected = p.selected;
    for (k, &i) in p.filtered.iter().enumerate() {
        for (_, h) in p.headers.iter().filter(|(at, _)| headed && *at == i) {
            items.push(ListItem::new(Line::styled(
                format!("── {h} "),
                Style::new()
                    .fg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD),
            )));
            if k <= p.selected {
                selected += 1;
            }
        }
        items.push(picker_row(p, i, list.width as usize, k == p.selected));
    }
    let l = List::new(items)
        .highlight_style(
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ")
        // Its column also with nothing chosen: the rows do not jump at the first ↓.
        .highlight_spacing(ratatui::widgets::HighlightSpacing::Always)
        // Places have a before and an after: the one chosen stands in the middle.
        .scroll_padding(match p.places.is_empty() {
            true => 0,
            false => list.height as usize / 2,
        });
    let mut state = ListState::default()
        .with_selected((!p.filtered.is_empty() && !p.unchosen).then_some(selected));
    f.render_stateful_widget(l, list, &mut state);
}

/// Option `i` of a picker: its label, with its box in a checklist, and the text as written
/// faint after it where it fits whole in `width` columns (the selected row's in a lighter
/// grey, on the highlight).
fn picker_row(p: &Picker, i: usize, width: usize, selected: bool) -> ListItem<'static> {
    let o = &p.options[i];
    let mut spans = Vec::new();
    if let Some(c) = &p.checked {
        spans.push(Span::styled(
            if c[i] { "[x] " } else { "[ ] " },
            Style::new().fg(if c[i] { ACCENT } else { Color::DarkGray }),
        ));
    }
    // The highlight symbol, the box and the label come first; the aside goes whole or not.
    let before = 2 + if p.checked.is_some() { 4 } else { 0 };
    let room = width.saturating_sub(before);
    if let Some(row) = p.place(i) {
        return place_row(row, room, selected);
    }
    let mut label = o.label.clone();
    if label.chars().count() > room {
        label = label.chars().take(room.saturating_sub(1)).collect();
        label.push('…');
    }
    let used = before + label.chars().count();
    spans.push(Span::raw(label));
    if !o.aside.is_empty() && used + 2 + o.aside.chars().count() <= width {
        let aside = format!("  {}", o.aside);
        spans.push(Span::styled(aside, beside_label(selected)));
    }
    ListItem::new(Line::from(spans))
}

/// The style of what stands faint after a picker row's label.
fn beside_label(selected: bool) -> Style {
    Style::new().fg(if selected {
        Color::Gray
    } else {
        Color::DarkGray
    })
}

/// A place in a picker, in `room` columns: its words, the title of the item they name faint
/// after them, cut at its end, and whether the item stands there, which is never cut.
fn place_row(row: &super::app::place::PlaceRow, room: usize, selected: bool) -> ListItem<'static> {
    let here = if row.here { "  (here now)" } else { "" };
    let step = "  ".repeat(row.step);
    let room = room.saturating_sub(here.len() + step.len());
    let mut words = place_text(&row.place, room);
    if words.chars().count() > room {
        words = words.chars().take(room.saturating_sub(1)).collect();
        words.push('…');
    }
    let left = room.saturating_sub(words.chars().count() + 2);
    let mut title: String = row.title.chars().take(left).collect();
    if row.title.chars().count() > left {
        title.pop();
        title.push('…');
    }
    let mut spans = vec![Span::raw(step), Span::raw(words)];
    // Less than a few letters say nothing.
    if !title.is_empty() && (title.chars().count() > 6 || title == row.title) {
        spans.push(Span::styled(format!("  {title}"), beside_label(selected)));
    }
    spans.push(Span::raw(here));
    ListItem::new(Line::from(spans))
}

/// The actions menu: each action with its key; one that cannot be used now is dimmed and
/// says why.
fn draw_actions(f: &mut Frame, area: Rect, m: &super::app::ActionsMenu) {
    let faint = Style::new().fg(Color::DarkGray);
    let width = m
        .items
        .iter()
        .map(|i| {
            i.label.chars().count()
                + i.blocked.as_ref().map_or(0, |w| w.chars().count() + 4)
                + if i.on.is_some() { 4 } else { 0 }
                + 8
        })
        .max()
        .unwrap_or(30)
        .max(m.title.chars().count() + 6) as u16;
    // What fits in the box: a reason that does not stands on lines of its own.
    let inner = popup(area, width, 3).width.saturating_sub(2) as usize;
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
            let mut spans = vec![Span::styled(format!(" {}  ", i.key), key)];
            // A setting of the view menu: whether it is on.
            if let Some(on) = i.on {
                spans.push(Span::styled(
                    if on { "[x] " } else { "[ ] " },
                    if on && i.blocked.is_none() {
                        Style::new().fg(ACCENT)
                    } else {
                        faint
                    },
                ));
            }
            spans.push(Span::styled(i.label.clone(), label));
            let mut lines = vec![Line::from(spans)];
            if let Some(why) = &i.blocked {
                let after = Span::styled(format!("  ({why})"), faint);
                if lines[0].width() + after.width() <= inner {
                    lines[0].push_span(after);
                } else {
                    let room = inner.saturating_sub(4);
                    for mut l in super::document::plain_lines(&format!("({why})"), room, faint) {
                        l.spans.insert(0, Span::raw("    "));
                        lines.push(l);
                    }
                }
            }
            ListItem::new(lines)
        })
        .collect();
    let r = popup(
        area,
        width,
        lines.iter().map(ListItem::height).sum::<usize>() as u16 + 2,
    );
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

/// A request from an agent: its message and its places, the selected one to go to.
fn draw_request(f: &mut Frame, app: &App, area: Rect, v: &super::app::RequestView) {
    let Some(r) = app.requests.iter().find(|r| r.request == v.id) else {
        return;
    };
    let faint = Style::new().fg(Color::DarkGray);
    let width = (area.width * 4 / 5).clamp(40, 100);
    let inner = width.saturating_sub(4) as usize;
    let mut lines: Vec<Line> = Vec::new();
    if let Some(m) = &r.message {
        for l in super::markdown::render(m, inner) {
            lines.push(l);
        }
        lines.push(Line::raw(""));
    }
    let n = r.targets.len();
    lines.push(Line::styled(
        if n == 1 {
            "The place:".to_string()
        } else {
            format!("The places ({n}), in order:")
        },
        Style::new().add_modifier(Modifier::BOLD),
    ));
    let first_place = lines.len();
    for (k, t) in r.targets.iter().enumerate() {
        let mark = r.marks.get(k);
        let seen = mark.is_some_and(|m| m.seen);
        let tick = if seen {
            Span::styled(" ✓ ", Style::new().fg(Color::Green))
        } else if mark.is_some_and(|m| m.settled) {
            Span::styled(" – ", faint)
        } else {
            Span::styled(" · ", faint)
        };
        let style = if k == v.sel {
            Style::new()
                .bg(Color::DarkGray)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        let mut spans = vec![tick, Span::styled(t.place.label(), style)];
        if let Some(since) = mark.and_then(|m| m.since.as_ref()) {
            spans.push(Span::styled(
                format!("  ({since})"),
                Style::new().fg(Color::Yellow),
            ));
        }
        lines.push(Line::from(spans));
        if let Some(note) = &t.note {
            lines.push(Line::styled(format!("   {note}"), faint));
        }
    }
    if !r.answer.waiting() {
        lines.push(Line::raw(""));
        lines.push(Line::styled(
            format!("Answered: {}", r.answer.name()),
            faint,
        ));
    }
    let height = (lines.len() as u16 + 2).min(area.height.saturating_sub(2));
    let rect = popup(area, width, height);
    f.render_widget(Clear, rect);
    // Keep the selected place in view below the message.
    let visible = rect.height.saturating_sub(2) as usize;
    let sel_line = first_place
        + v.sel
        + r.targets[..v.sel.min(n)]
            .iter()
            .filter(|t| t.note.is_some())
            .count();
    let auto = (sel_line + 1).saturating_sub(visible) as u16;
    let most = lines.len().saturating_sub(visible) as u16;
    let scroll = v.scroll.min(most).max(auto);
    let title = format!(
        " ⚑ {} · {} ",
        r.from,
        tyr_core::api::activity::ago(r.asked, super::app::tyr_server_now())
    );
    let b = block(title, true).title_bottom(
        Line::styled(
            " enter go · n next · d done · l later · del dismiss · esc back ",
            faint,
        )
        .right_aligned(),
    );
    f.render_widget(Paragraph::new(lines).block(b).scroll((scroll, 0)), rect);
}

pub(super) fn draw_input(
    f: &mut Frame,
    area: Rect,
    title: &str,
    hint: &str,
    value: &str,
    error: Option<&str>,
) {
    let i = super::app::Input {
        title: title.into(),
        hint: hint.into(),
        value: value.into(),
    };
    let asked = Asked {
        error,
        ..Default::default()
    };
    draw_input_at(f, area, &i, &asked);
}

/// What a question of a wizard says besides what it asks.
#[derive(Default)]
struct Asked<'a> {
    /// Where the new item goes.
    place: Option<&'a Place>,
    /// Why the last answer was refused.
    error: Option<&'a str>,
    /// The key for the other place under the same heading, where there is one.
    other: Option<&'static str>,
    /// It shows it before it writes: Enter leads to what would change.
    many: bool,
    /// Backspace goes back to the question before.
    back: bool,
}

impl<'a> Asked<'a> {
    fn of(w: &'a super::app::Wizard) -> Asked<'a> {
        // Only a new item: a move lists both places.
        let new = w.kind == super::app::WizardKind::Under;
        let other = (w.spot.as_ref().filter(|_| new)).and_then(|s| s.other());
        Asked {
            place: w.place.as_deref(),
            error: w.error.as_deref(),
            other: other.map(|at| match at {
                At::Under { first: true, .. } => "ctrl+t: first",
                _ => "ctrl+t: last",
            }),
            many: w.kind.shows_first(),
            back: match &w.prompt {
                Prompt::Input(_) => w.goes_back(),
                _ => w.has_before(),
            },
        }
    }
}

/// Where the new item of a wizard goes, on one line of `width`: a long heading is cut in
/// its middle, never the words before and after it; wrapped where that is not enough.
fn place_lines(place: Option<&Place>, width: u16) -> Vec<Line<'static>> {
    let style = Style::new().fg(Color::Gray);
    place.map_or(Vec::new(), |p| {
        let text = place_text(p, width as usize);
        super::document::plain_lines(&text, width as usize, style)
    })
}

/// `text` in at most `width` characters, `…` for what is left out of its middle.
fn cut_middle(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return text.to_string();
    }
    let keep = width.saturating_sub(1);
    let (head, tail) = (keep.div_ceil(2), keep / 2);
    (chars[..head].iter())
        .chain(&['…'])
        .chain(&chars[chars.len() - tail..])
        .collect()
}

/// The words of `place` in `width` columns, its heading cut in the middle for them, but
/// not below 12 characters.
fn place_text(place: &Place, width: usize) -> String {
    let over = place.text.chars().count().saturating_sub(width);
    let Some(h) = place.under.as_ref().filter(|_| over > 0) else {
        return place.text.clone();
    };
    let cut = cut_middle(h, h.chars().count().saturating_sub(over).max(12));
    let side = ["under", "after", "before"];
    let side = side
        .iter()
        .find(|s| place.text.contains(&format!("{s} {h}")));
    let side = side.unwrap_or(&"under");
    (place.text).replacen(&format!("{side} {h}"), &format!("{side} {cut}"), 1)
}

/// Why an answer was refused, in red, wrapped to `width`.
fn error_lines(error: Option<&str>, width: u16) -> Vec<Line<'static>> {
    let red = Style::new().fg(Color::Red);
    error.map_or(Vec::new(), |e| {
        super::document::plain_lines(e, width as usize, red)
    })
}

/// The popup of one typed answer: where the new item goes, what is typed, why it was
/// refused, and the keys, each over as many lines as it needs.
fn draw_input_at(f: &mut Frame, area: Rect, i: &super::app::Input, asked: &Asked) {
    let width = popup(area, (area.width * 3 / 5).max(40), 3).width;
    let inner = width.saturating_sub(2).max(1);
    let mut lines = place_lines(asked.place, inner);
    let placed = lines.len();
    let mut row = String::new();
    let mut used = 0;
    for c in i.value.chars() {
        let w = Span::raw(c.to_string()).width();
        if used + w > inner as usize {
            lines.push(Line::raw(std::mem::take(&mut row)));
            used = 0;
        }
        row.push(c);
        used += w;
    }
    // The cursor needs a column after the last character.
    if used >= inner as usize {
        lines.push(Line::raw(std::mem::take(&mut row)));
    }
    lines.push(Line::raw(row));
    if let Some(last) = lines.last_mut() {
        last.push_span(Span::styled("█", Style::new().fg(ACCENT)));
    }
    lines.extend(error_lines(asked.error, inner));
    let faint = Style::new().fg(Color::DarkGray);
    let back = asked.back.then_some("backspace: back");
    let keys = [Some("enter: ok"), asked.other, back, Some("esc: cancel")];
    let keys = keys.into_iter().flatten().collect::<Vec<_>>().join("  ");
    let hints = if i.hint.is_empty() {
        vec![keys.to_string()]
    } else if i.hint.chars().count() + 3 + keys.len() <= inner as usize {
        vec![format!("{}   {keys}", i.hint)]
    } else {
        vec![i.hint.clone(), keys.to_string()]
    };
    for h in hints {
        lines.extend(super::document::plain_lines(&h, inner as usize, faint));
    }
    // On a low terminal what is typed and the error come before the place.
    let room = area.height.saturating_sub(4).max(1) as usize;
    if lines.len() > room {
        lines.drain(..placed.min(lines.len() - room));
    }
    let r = popup(area, width, lines.len() as u16 + 2);
    f.render_widget(Clear, r);
    let title = cut_middle(&i.title, usize::from(width).saturating_sub(4));
    let b = block(format!(" {title} "), true);
    f.render_widget(Paragraph::new(lines).block(b), r);
}

/// What a change of several items would do, and the keys that write it or go back.
fn draw_look(f: &mut Frame, area: Rect, l: &super::app::many::Look, asked: &Asked) {
    use super::app::many::Tone;
    let width = popup(area, (area.width * 3 / 5).max(60), 3).width;
    let inner = width.saturating_sub(4).max(1);
    let faint = Style::new().fg(Color::DarkGray);
    let mut lines = error_lines(asked.error, inner);
    for (tone, text) in &l.lines {
        let (step, style) = match tone {
            Tone::Main => (0, Style::new().add_modifier(Modifier::BOLD)),
            Tone::Row => (2, Style::new()),
            Tone::Faint => (0, Style::new().fg(Color::Gray)),
            Tone::Warn => (0, Style::new().fg(Color::Yellow)),
        };
        let wide = usize::from(inner).saturating_sub(step).max(1);
        for line in super::document::plain_lines(text, wide, style) {
            let mut spans = vec![Span::raw(" ".repeat(step))];
            spans.extend(line.spans.into_iter().map(|s| s.patch_style(line.style)));
            lines.push(Line::from(spans));
        }
    }
    let r = popup(area, width, lines.len() as u16 + 2);
    f.render_widget(Clear, r);
    let max = (lines.len() as u16).saturating_sub(r.height.saturating_sub(2));
    l.max.set(max);
    let enter = (l.go.as_ref()).map_or(String::new(), |go| format!("enter: {go}  "));
    let more = if max > 0 { "↑↓: scroll  " } else { "" };
    let back = if asked.back { "backspace: back  " } else { "" };
    let own = l.keys.map_or(String::new(), |k| format!("{k}  "));
    let keys = format!(" {enter}{own}{more}{back}esc: cancel ");
    let title = cut_middle(&l.title, usize::from(width).saturating_sub(4));
    let b = block(format!(" {title} "), true)
        .title_bottom(Line::styled(keys, faint).right_aligned())
        .padding(ratatui::widgets::Padding::horizontal(1));
    f.render_widget(
        Paragraph::new(lines)
            .scroll((l.scroll.min(max), 0))
            .block(b),
        r,
    );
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
            "                (tree, Check, Impact): go to the item's links, in Check from\n",
            "                a broken link to where it is written\n",
            "  the top row   this project: how far it is, beside the tree. enter: to its\n",
            "                numbers, ↑↓ one of them, enter the list of what it counts, esc\n",
            "                back; keys for an item do nothing there. The tested line needs\n",
            "                test results: tyr events FILE… --tui, or z f in Check\n",
            "  g G           first / last row (also home end)\n",
            "  backspace     back to the previous item (also ctrl+o, alt+←); alt+→ forward\n",
            "\n",
            "  The footer shows where ← and → go; the list that is not active marks its\n",
            "  selection with ›.",
        ),
    ),
    (
        "Everywhere",
        concat!(
            "  1 … 8         perspective: Browse, Document, Search, Check, Review,\n",
            "                Impact, Log, Model\n",
            "  space         actions for the focused item\n",
            "  z             view: what this perspective shows and how ([x]: on)\n",
            "  /             fuzzy search all items and documents (also every other\n",
            "                Markdown file), your pinned ones first\n",
            "  p             pin the focused item (on a file row of the tree: its\n",
            "                document, of any project), or unpin it: your own list, kept\n",
            "                outside the project (tyr pins); the item pane says (pinned)\n",
            "  '             your pinned items: enter goes to one, p or delete unpins,\n",
            "                J K move it down / up, esc closes; a pin made in another UI\n",
            "                or with tyr pin shows within 2 s\n",
            "  ctrl+f        find in the item's text (Browse) or the document (Document), as\n",
            "                shown: enter or ↓ next, ↑ previous, esc closes\n",
            "  esc           back: close a menu, remove a mark you set in the Log, the\n",
            "                document a link of its text left, else the perspective you\n",
            "                came from\n",
            "  q             quit (ctrl+c too)\n",
            "  ?             this help; / in it finds a word: enter or ↓ next, ↑ previous\n",
            "  ctrl+d ctrl+u a page down / up in the active pane\n",
            "  pgdn pgup     scroll the text (item text, document, diff) from any pane;\n",
            "                ctrl+e ctrl+y (or ctrl+↓ ctrl+↑) a line\n",
            "  t             show / hide the left pane (tree, outline, list, log)\n",
            "  s             the layout: panes side by side or stacked; in Document the\n",
            "                item beside or below; in a diff side by side or inline\n",
            "  v             show the text rendered (Markdown) or plain; rendered, field\n",
            "                names and values as the model's display: shows them\n",
            "  y Y           copy the focused item's key / its id\n",
            "  e             open the item, or the heading or document selected, in your\n",
            "                editor at its line (tyr config); not when read-only\n",
            "  u             open a web link of the focused item in your browser (a url\n",
            "                field, or an autolink in its text), or go to a\n",
            "                reference: an item it refers to, one that refers to it, the\n",
            "                document a reference stands in, a list whose query finds it;\n",
            "                in Document, also where a listed item is held (several: pick\n",
            "                one)\n",
            "  a             add a link from this item\n",
            "  c             create a new item downstream of this one\n",
            "  n             create a sibling after this one (same type; its upstream links\n",
            "                are asked for, this one's first); on a heading a new item\n",
            "                under it, on a document's row one at its end (Document,\n",
            "                below); in a source file, as by c, its place is asked for\n",
            "                first: above the next test function without an item, or\n",
            "                another; in the Log and Review: the next change\n",
            "  d             what changed: the focused item in the Log; in Impact the\n",
            "                selected item, in Review the target\n",
            "  r             rescan files\n",
            "  A             activity: the last 100 changes since tyr tui started, by you,\n",
            "                an agent (with --mcp) or on disk, newest first; one by an agent\n",
            "                or on disk is new (bold, ●) and marks its items ● until you\n",
            "                move to them; enter opens a change (its first item), s marks all\n",
            "                seen, delete empties the list (the marks stay), esc closes\n",
            "  P             the project's row in the tree (the focused item's project);\n",
            "                with --mcp, also the MCP address and token\n",
            "  !             what agents point you at (tyr tui --mcp), or back to the one you\n",
            "                are going through: its message and places; enter goes to a\n",
            "                place, n to the next not seen, p pins it, d done, l later,\n",
            "                delete dismisses; a web UI open beside it gets them too, and an\n",
            "                answer in either counts in both\n",
            "  M             mouse on / off: click links, rows and tabs, the wheel scrolls;\n",
            "                while it is on, hold Shift (Option on macOS) to select text\n",
            "\n",
            "  In a list of choices, type to filter; ↑ ↓ or ctrl+p ctrl+n select, enter\n",
            "  takes it, esc cancels; ctrl+w deletes a word, ctrl+u the whole input.\n",
            "  In a question of several, backspace where nothing is typed goes back to\n",
            "  the one before.",
        ),
    ),
    (
        "View (z)",
        concat!(
            "  z t z s z v   the left pane, the layout, rendered text (as t s v)\n",
            "  z o           show / hide obsolete items (tree, lists, search, document)\n",
            "  z m           the tree by trace (top-level items first), by files, or\n",
            "                current: the focused item's trace (. traces from it)\n",
            "  z R z M       unfold the whole tree / fold it around the focused item\n",
            "  z c           in Check: the coverage of each rule, or the problems\n",
            "  z e           in Check: the results of a test run (--events), or the problems\n",
            "  z f           in Check: name the files of a test run, in one line\n",
            "  z S           in Search: sort the matches (z c: their columns)\n",
            "  z i           in Document: items only, the text around them hidden\n",
            "  z a           in the Log: the log of this item or of all items\n",
            "  z f z l z x   in a diff: show / hide fields, links, text\n",
            "  z W           in a diff: compare the text by words or by lines\n",
            "  z w           in a diff: ignore changes in whitespace only",
        ),
    ),
    (
        "Perspectives",
        concat!(
            "  1             Browse: the tree of all items in the left pane\n",
            "  2             Document: the focused item's file read as a document, its\n",
            "                items marked in the margin with the fields its layout names,\n",
            "                its own fields in the title; on a file row of the tree by files\n",
            "                (Browse), that document, also one without items\n",
            "  3             Search: items found by words from their titles, keys, text or\n",
            "                fields, or by a query (CEL, as in tyr list) run with enter;\n",
            "                choose several and read them together, laid out as Document\n",
            "                lays them out\n",
            "  4             Check: what tyr check finds, grouped: errors, gaps (links a\n",
            "                rule requires or wants and an item lacks), warnings; ↑↓ goes\n",
            "                from problem to problem with the item beside it, enter goes to\n",
            "                its links;\n",
            "                z c shows the coverage of each rule instead, as tyr coverage:\n",
            "                its sentence, linked/total, how many of its items have the\n",
            "                link (none written yet without items, not checked when it\n",
            "                lies in an external project that is not available), the\n",
            "                projects whose links cover its items, the items without it\n",
            "                below, and z c again the problems\n",
            "  5             Review (with review: true on a link type): the links to\n",
            "                review, grouped by the target that changed, each beside the item\n",
            "                it is written in and what changed in the target since review;\n",
            "                with none, enter shows the reviewed links, each with its commit\n",
            "  6             Impact (with vcs: in the model): the items now obsolete, in\n",
            "                force again, modified, added or removed since a version, and\n",
            "                those only reviewed (b picks it\n",
            "                from a list of commits, or lets you type one; default: the last\n",
            "                commit), then the items affected downstream of them, each with\n",
            "                whether its link needs a review: (suspect), (unreviewed), or\n",
            "                (reviewed since) the change (! and ✓ in a narrow pane), and what\n",
            "                refers to a modified item in its text; d shows what changed in\n",
            "                the selected item, in the Log. A document whose own fields\n",
            "                changed is listed too: enter opens it in Document. Below, which\n",
            "                files with items or events changed outside of items; not\n",
            "                code without any: git status and git diff show that\n",
            "  7             Log (with vcs: in the model): the commits that changed the\n",
            "                focused item, the one selected, and what changed\n",
            "  8             Model: the model in the words of tyr model, read-only: the\n",
            "                trace of the types, the coverage rules with their counts, the\n",
            "                types with their fields\n",
            "\n",
            "  Under 90 columns the lists of Check, Review and Impact stand above the panes.\n",
            "  The focused item is the same in each perspective, and so are the keys;\n",
            "  the Review, the Log and the Model have panes of their own and a few keys more.\n",
            "  Search, Check and Impact select the focused item's row when it has\n",
            "  one; else the row selected there last stays, and its item is focused.\n",
            "  ✗ marks an item with an error or without a link the model requires, ! one\n",
            "  with a warning or without a link the model only wants, ~ one changed since\n",
            "  Impact's base, ● one changed by an agent or on disk since you looked at it\n",
            "  (A lists the changes).",
        ),
    ),
    (
        "Search (3)",
        concat!(
            "  The search box on top, the matches below it, then the chosen items read\n",
            "  as Document lays them out; the tree is hidden (t shows it).\n",
            "  typing        words match titles, keys, text and fields as you type, each\n",
            "                word must occur (title and key matches first, those in fields\n",
            "                only last, saying in which); a query\n",
            "                (type == \"…\", && …) runs with enter\n",
            "  ctrl+t        read the box as words or as a query (the chip says which)\n",
            "  ↑ ↓           in the box: earlier queries; ↓ or tab to the matches\n",
            "  esc           leave the box for the matches (the keys typed there go\n",
            "                into the box, ? too once something is typed)\n",
            "  ↑ ↓ j k       the next match, its item focused; shift+↑↓ or J K choose\n",
            "                the rows on the way\n",
            "  m             choose the row or let it go; * every match, again none\n",
            "  enter         choose only this row; esc lets every chosen row go\n",
            "  (a narrower search lets chosen rows go; delete its words and they come back)\n",
            "  tab           the box, the matches, the items read in turn; f the box\n",
            "  ↑ ↓ j k       in the items read: the next one, focused\n",
            "  + -           more or less room for the matches (or drag the line)\n",
            "  b             build a query: rows of field, comparison, value in groups;\n",
            "                enter changes a cell (and/or, not too), + a condition,\n",
            "                g a group, tab the group's all of / any of / none of /\n",
            "                not all of, n not, J K move a row, > into the group above,\n",
            "                v into the group below, < out of its group, w into a new\n",
            "                group, d delete (a group with rows: d twice); four levels\n",
            "                at most\n",
            "  z c           the columns of the matches, in the order ticked\n",
            "  z S           sort the matches by Key, Title or a field; again: the\n",
            "                other way (list --sort)\n",
            "  z a           read every chosen item, not only the first 50\n",
            "  space         with several rows chosen, for all of them: s set a field,\n",
            "                a add a link, p point links at another item, x remove a link, m\n",
            "                move; what would change is shown before it is written\n",
            "                (backspace: back a question); i the focused item alone\n",
            "  A new search keeps the chosen items that still match, once it runs or\n",
            "  the box is left. A query finds obsolete items when it names obsolete.",
        ),
    ),
    (
        "Check (4)",
        concat!(
            "  4             what tyr check finds: left, the problems under a heading for\n",
            "                each kind; beside them, the item of the selected one\n",
            "  ↑ ↓  k j      previous / next problem (over the headings), its item focused\n",
            "  g G           first / last problem\n",
            "  enter         to the item's links, to fix what is missing\n",
            "  z c           the coverage of each rule, the items without its link below;\n",
            "                again the problems\n",
            "  z e           Results: what the files of a test run leave open and why, as\n",
            "                tyr events says it (tyr events PATH… --tui); again the problems\n",
            "  z f           name the files of a run, quoted as in a shell; what they say of\n",
            "                an item then also stands in its item pane; an empty line: those\n",
            "                tyr was started with\n",
            "  e             in Results: open the file a row names at its line\n",
            "  space         actions for the item, such as set a field or add a link\n",
            "  tab           next pane: list, the item's links (shift+tab: back)\n",
            "  t             hide or show the list\n",
            "  esc           back to the perspective you came from",
        ),
    ),
    (
        "Tree (left pane)",
        concat!(
            "  ← →  h l      fold / unfold; on a folded row ← goes to the parent\n",
            "  enter         to the item's links (a folder row: fold or unfold)\n",
            "  enter → click on a row N more: show the rows it stands for\n",
            "  g G           first / last row\n",
            "  z m           tree by trace (top-level items first), by files, or current;\n",
            "                by files every document shows, and on a file row the item pane\n",
            "                shows the document: its id, layout and fields (space s sets one,\n",
            "                2 reads it); an item's pane names its document and its fields\n",
            "  .             current: the focused item's trace, upstream with the roots at\n",
            "                the top, the item (◉), downstream; each row names its link.\n",
            "                A row chosen in it keeps the trace, a focus from elsewhere\n",
            "                traces from that item; z R unfolds a level, z M as first shown\n",
            "  z R z M       unfold all / fold all but the focused item's rows (N more)\n",
            "  z o           show / hide obsolete items (here, in the lists and in search)",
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
        "Actions (space)",
        concat!(
            "  space         actions for the focused item: set a field (one of several\n",
            "                lines in your editor; a derived one, ref = …, is never set),\n",
            "                read its fields of several lines whole (v), add or remove a\n",
            "                link, point one at another item (i), which then needs a review,\n",
            "                new child or sibling, or one like this one (N: its type, short\n",
            "                fields and links upstream; e on its last page writes the text),\n",
            "                mark obsolete or bring back, move\n",
            "                it (m) to a place in its document or in another; turn it back\n",
            "                into text (b), refer to an item the text mentions or list one,\n",
            "                list or tabulate the items a query finds (tyr ref), show its\n",
            "                links in Review (review: true in the model), open in the editor,\n",
            "                copy its key or id; what cannot be done says why. Each has its\n",
            "                key; a, c, n, e, u, y and Y also work without space. On a\n",
            "                heading or a document: a new item there, a new chapter (h),\n",
            "                a new name (T), text (i), or your editor; on a heading also\n",
            "                m, which moves its chapter.\n",
            "  space W       when the item's links, and those to it, were reviewed: the day\n",
            "                and the commit of each (review: true in the model)\n",
            "  space T       change the item's title, or rename the heading selected\n",
            "  space D       delete the item from its file (a test: only its comment),\n",
            "                after showing what goes and where it is named; not one that\n",
            "                others link to\n",
            "  space S       split the focused item in two: each sentence and list entry,\n",
            "                and each link to it, stays (s), goes to the new one (n) or\n",
            "                both (b); space goes round them. e E: your editor on the new\n",
            "                text, on what the item keeps; shift+tab: the question before;\n",
            "                o: one new item for each piece, or one for all\n",
            "  space U       undo the split, on either item, until a file it wrote is\n",
            "                changed; every file is then as it was, reviews included",
        ),
    ),
    (
        "Document",
        concat!(
            "  ↑ ↓  k j      in the document: previous / next item, scrolled into view\n",
            "  g G           first / last item (also home end)\n",
            "  pgdn pgup     scroll the document a page (ctrl+e ctrl+y: a line)\n",
            "  L             the selected item back into view, from any pane (the\n",
            "                footer names it while it is out of view)\n",
            "  tab           next pane: outline, document, upstream, downstream\n",
            "  ← →  h l      walk to the selected upstream / downstream item; in another\n",
            "                file, that document opens (backspace comes back)\n",
            "  enter         to the item's links; in the outline: open a file, or go to\n",
            "                the document\n",
            "  z i           items only: hide or show the text around the items\n",
            "  v             the text rendered (Markdown) or plain, without tyr's tags\n",
            "  z o           show or hide obsolete items\n",
            "  s             the item pane beside or below the document\n",
            "  t             show or hide the outline\n",
            "  V             choose text to make items of (a Markdown document's): the\n",
            "                block after the selected item, else the first in view; ↑ ↓\n",
            "                k j the previous / next block alone, shift+↑ ↓ (J K) the\n",
            "                range up to it (never past an item), g G the first / last;\n",
            "                a click chooses a block, shift+click extends; esc lets go\n",
            "  c             with text chosen (enter too): make items of it: the type,\n",
            "                how to split it (one item, one per section, paragraph\n",
            "                or list entry, every paragraph), a title, the key (the numbers\n",
            "                in the text first), the required fields (a choice has none\n",
            "                chosen until you choose), the links; a list says what\n",
            "                becomes of each paragraph, then make them (tyr\n",
            "                create --prose); the wording stays byte for byte\n",
            "  n             on a heading of the outline, or one chosen with V: a new item\n",
            "                under it, last in its own text; on a document's row, or in one\n",
            "                without items: at its end. Every question says where. In the\n",
            "                document ↑ ↓ stop at items: choose an empty chapter in the\n",
            "                outline (shift+tab) or with V\n",
            "  ctrl+t        in those questions: right below the heading, above its text\n",
            "                and items, or last again\n",
            "  space m       move the item: the list opens on its place in the document,\n",
            "                ↑ ↓ choose another, enter moves it there; type a heading's\n",
            "                words, a key or a title to get there faster; the last row\n",
            "                (end), another document…, leads to the other files\n",
            "  space m       on a heading: move its chapter, the items and subchapters with\n",
            "                it, to a place of the list or another document; its headings\n",
            "                take the level there, no item changes. What it does is shown\n",
            "                first, with the links that lose the heading; enter moves\n",
            "  space h       on a heading or a document: a new chapter; choose its place,\n",
            "                then type its heading, without #\n",
            "  space T       on a heading: rename it, on a document its title; links that\n",
            "                lose it are shown first, and not rewritten\n",
            "  space i       on a heading: write text under it in your editor, on a\n",
            "                document at its end; a text refused is kept, and i there\n",
            "                goes on with it\n",
            "  space b       turn the item back into text (tyr delete --keep-text)\n",
            "  u             also the links of the text: one to a Markdown file of the\n",
            "                project opens it here at its heading, esc comes back; a\n",
            "                click on a link does the same; a web address opens in the\n",
            "                browser\n",
            "\n",
            "  The margin shows each item's key, its status at the right edge, and the\n",
            "  fields its layout names before and after it: a document picks a layout\n",
            "  of the model with <tyr-doc tyr-layout=\"…\"/>, else one whose paths match it.\n",
            "  The items a <tyr-list> names or its <tyr-query> finds have a dashed bar ╎\n",
            "  and say where they are held; a query that finds nothing says so. A\n",
            "  <tyr-table> is drawn as a table whose rows ↑ ↓ reach like items. A file\n",
            "  with only references is in the outline with their count. On an item\n",
            "  shown that way, space d takes it out of the list or table that names it,\n",
            "  or, after asking, removes the list or table whose query finds it whole\n",
            "  (tyr ref --remove).",
        ),
    ),
    (
        "Review (needs review: true on a link type)",
        concat!(
            "  5             the links to review: left (above, under 90 columns), first the\n",
            "                groups whose targets have only the same small change, a row\n",
            "                each (needs vcs:), then the others under the target that\n",
            "                changed (unreviewed links last); beside\n",
            "                them the item the selected link is written in, a test with the\n",
            "                code below its comment; below it the target: what changed since\n",
            "                the link was reviewed (with vcs: in the model), what did not,\n",
            "                and the other links to it; links another project writes to\n",
            "                items here are counted below the list: they are reviewed there\n",
            "  ↑ ↓  k j      in the list: the link; in the other panes: scroll\n",
            "  R             mark the selected link reviewed (as tyr review ITEM --to\n",
            "                TARGET --link TYPE) and go to the next one; not when the target\n",
            "                or the item changed while you read it: the new text is shown,\n",
            "                look again\n",
            "  U             take the last review made in this window back (as tyr review\n",
            "                ITEM --to TARGET --link TYPE --undo), a group's whole; again:\n",
            "                the one before it\n",
            "  x             the link does not hold: change the item or the target, point\n",
            "                the link at another item, remove it, or leave it suspect and go\n",
            "                on (writes nothing)\n",
            "  → ←  l h      on a group: show or hide its links, to judge one by one\n",
            "                (enter: either); ← on one of its links hides them too\n",
            "  R  x          on a group: R marks all its links reviewed after asking, only\n",
            "                as they were shown; x opens it, or leaves it and goes on\n",
            "  f             show only links written in a type, a folder, a document, or\n",
            "                what a query finds; F shows all again\n",
            "  enter         go to the item the link is written in, in Browse\n",
            "  d             the target in the Log, the version it was reviewed against\n",
            "                marked\n",
            "  tab           next pane: list, item, target (shift+tab: back)\n",
            "  n N  s        in the target, as in the Log: next / previous change, side by\n",
            "                side; z for the rest\n",
            "  t             hide or show the list\n",
            "  esc           back to the perspective you came from\n",
            "\n",
            "  Without the reviewed version (no vcs, not found in the history, or an\n",
            "  unreviewed link) the target is shown as it is now, with a note saying why.",
        ),
    ),
    (
        "Impact (needs vcs: in the model)",
        concat!(
            "  6             left, the items changed since a version, then those a change\n",
            "                reaches; beside them, the selected item\n",
            "  ↑ ↓  k j      previous / next item (over the headings), focused\n",
            "  g G           first / last item\n",
            "  b             the version to compare with: a commit, tag or branch, or typed\n",
            "                (default: the last commit)\n",
            "  d             what changed in the item since then, in the Log\n",
            "  enter         to the item's links\n",
            "  tab           next pane: list, the item's links (shift+tab: back)\n",
            "  t             hide or show the list\n",
            "  esc           back to the perspective you came from",
        ),
    ),
    (
        "Log (needs vcs: in the model)",
        concat!(
            "  7             the log of the focused item, or of all items when none is\n",
            "                focused: commits left, the one selected top right, what\n",
            "                changed below it\n",
            "  d             the focused item's uncommitted changes, else the last commit\n",
            "                that changed it, in the Log\n",
            "  ↑ ↓  k j      in the log: the version shown; what that commit changed;\n",
            "                past the last row, older history a page at a time\n",
            "  m             mark the selected version (●); the diff then compares the\n",
            "                marked and the selected ones, the older as the old version\n",
            "  J K           move the mark (also shift+↓ shift+↑)\n",
            "  < >  , .      the next older / newer version, from any pane\n",
            "  z a           the log of this item or of all items\n",
            "  tab           next pane: log, commit, diff (shift+tab: back)\n",
            "  enter         in the log: to the diff\n",
            "  enter         in the commit pane: go to the item; ↑↓ there scrolls the\n",
            "                diff to an item\n",
            "  d             in the log of all items: the commit pane's item in its own log\n",
            "  s             old and new side by side, or inline\n",
            "  v             the text rendered (Markdown) or plain, as in the item pane,\n",
            "                from any pane\n",
            "  n N           next / previous change\n",
            "  z W           the text by words or by lines: by words, a paragraph only\n",
            "                re-wrapped (as written) is unchanged, and inline is one running\n",
            "                text, the removed words struck through\n",
            "  z w           ignore changes in whitespace only\n",
            "  z f z l z x   hide or show fields, links, text\n",
            "  t             hide or show the log (as the tree elsewhere)\n",
            "  esc           remove a mark you set; else back to the perspective you came\n",
            "                from (also when the Log opened with a version marked)\n",
            "\n",
            "  The diff shows one item's whole text; of all items, each changed item\n",
            "  with a few lines around its changes. The text is compared as it is\n",
            "  shown, rendered or plain.",
        ),
    ),
    (
        "Model (8)",
        concat!(
            "  8             the model, read-only (tyr model --tui): the trace of the\n",
            "                types, upstream first, with the links into each; the coverage\n",
            "                rules as tyr coverage says them, each with its count and a\n",
            "                gauge; each item type with its items, links and fields; then\n",
            "                the link types, external projects, documents and layouts\n",
            "  ↑ ↓  k j      the cursor from rule to type (g G the first / last)\n",
            "  enter         on a rule: Search with its items without the link; on a\n",
            "                type: Search with its items\n",
            "  v             tyr-model.yaml as written, at the rule, type or section\n",
            "                chosen, or the summary\n",
            "  t             show / hide the outline (hidden under 120 columns)\n",
            "  tab           the outline or the text; enter in the outline shows a section\n",
            "\n",
            "  The model is changed with tyr model --replace or in the web UI.",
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
            "  A row of the link lists reads from this item: the link type, then → when\n",
            "  the link is written in this item, ← when in the other. refines → SYS-1:\n",
            "  this item refines SYS-1; verifies ← T-1: T-1 verifies it.\n",
            "  The status shown beside an item is its field called status, when it has one.\n",
            "  With review: true on a link type, a link whose target changed since it was\n",
            "  reviewed is marked (suspect), one with no review recorded (unreviewed):\n",
            "  review it with space, or tyr review.",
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
    out.push_str(
        "↑ ↓ j k scroll this help, g G to the top / end, / finds in it; esc, q or ? closes it",
    );
    out
}

/// The focused item's fields of several lines, whole (space v): each under its name,
/// Markdown drawn as Document draws text, plain text with its line breaks.
fn draw_reader(f: &mut Frame, r: &super::app::Reader, area: Rect) {
    // As tall as the values, within the screen.
    let wide = popup(area, 96, 3);
    let width = usize::from(wide.width.saturating_sub(4)).max(10);
    let lines = reader_lines(&r.fields, width);
    let tall = (lines.len() as u16 + 2).min(area.height.saturating_sub(4));
    let pop = popup(area, 96, tall);
    f.render_widget(Clear, pop);
    let max = (lines.len() as u16).saturating_sub(pop.height.saturating_sub(2));
    r.max.set(max);
    let title = format!(" {} · fields of several lines (j k, esc) ", r.name);
    f.render_widget(
        Paragraph::new(lines)
            .scroll((r.scroll.min(max), 0))
            .block(block(title, true).padding(ratatui::widgets::Padding::horizontal(1))),
        pop,
    );
}

/// The lines [`draw_reader`] shows, at `width`.
pub(super) fn reader_lines(fields: &[super::app::LongValue], width: usize) -> Vec<Line<'static>> {
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (k, f) in fields.iter().enumerate() {
        let (name, value) = (&f.name, &f.value);
        if k > 0 {
            lines.push(Line::raw(""));
        }
        lines.push(Line::styled(
            name.clone(),
            Style::new()
                .fg(Color::DarkGray)
                .add_modifier(Modifier::BOLD),
        ));
        if f.markdown {
            lines.extend(super::markdown::render(value, width));
        } else if !f.links.is_empty() {
            lines.extend(super::markdown::linked_lines(value, &f.links, width));
        } else {
            for l in value.lines() {
                lines.extend(wrap_line(Line::raw(l.to_string()), width));
            }
        }
    }
    lines
}

/// The lines of the help as opened over the current view.
pub(super) fn help_lines(app: &App) -> Vec<Line<'static>> {
    let first = if app.perspective == Perspective::Search {
        "Search"
    } else if app.perspective == Perspective::Check {
        "Check"
    } else if app.perspective == Perspective::Impact {
        "Impact"
    } else if app.perspective == Perspective::Log {
        "Log"
    } else if app.perspective == Perspective::Review {
        "Review"
    } else if app.perspective == Perspective::Document {
        "Document"
    } else if app.perspective == Perspective::Model {
        "Model"
    } else if app.pane == Pane::Tree && app.tree.visible {
        "Tree"
    } else {
        "Browse"
    };
    let mut text = help_text(first);
    // In Search, the help on searching, from the model, after Search's keys.
    if first == "Search"
        && let Some(at) = text.find("\n\n")
    {
        let mut more = String::new();
        for (term, means) in super::search::help_lines(app) {
            if means.is_empty() {
                more.push_str(&format!("\n{term}\n"));
            } else {
                more.push_str(&format!("  {term:<28} {means}\n"));
            }
        }
        text.insert_str(at + 1, &more);
    }
    text.lines().map(|l| Line::raw(l.to_string())).collect()
}

fn draw_help(f: &mut Frame, app: &App, area: Rect) {
    let mut lines = help_lines(app);
    let r = popup(area, 84, 60);
    f.render_widget(Clear, r);
    // Never scroll past the last line.
    let max = (lines.len() as u16).saturating_sub(r.height.saturating_sub(2));
    app.help_max.set(max);
    let faint = Style::new().fg(Color::DarkGray);
    let keys = match &app.help_find {
        None => Line::styled(" /: find  ↑↓: scroll  esc: close ", faint),
        Some(find) => {
            let hits = super::find::hits(&lines, &find.query);
            lines = super::find::mark(lines, &hits, Some(find.current));
            let count = match (find.query.is_empty(), hits.len()) {
                (true, _) => String::new(),
                (_, 0) => "  no match".into(),
                (_, n) => format!("  {}/{n}", find.current + 1),
            };
            Line::from(vec![
                Span::styled(" find: ", Style::new().fg(ACCENT)),
                Span::raw(find.query.clone()),
                Span::styled("█", Style::new().fg(ACCENT)),
                Span::styled(
                    format!("{count}  enter: next  ↑: previous  esc: done "),
                    faint,
                ),
            ])
        }
    };
    let scroll = app.help_scroll.min(max);
    let b = block(" Help ", true).title_bottom(keys);
    f.render_widget(Paragraph::new(lines).scroll((scroll, 0)).block(b), r);
}
