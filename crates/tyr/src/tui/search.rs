//! The Search perspective: a search box (words, or a CEL query run on Enter), the matches
//! in a grid where several are chosen, and the chosen items read below as Document lays
//! them out. The same as the web UI's Search; the builder is a popup (`b`).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ratatui::Frame;
use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::layout::{Constraint, Layout, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use tyr_core::api::document::{lay_item, layout_of_file};
use tyr_core::api::list::{ListArgs, list};
use tyr_core::api::{Snapshot, Workspace};
use tyr_core::graph::{ItemRef, value_text};
use tyr_core::query::{Query, QueryMode, classify};
use tyr_core::query_builder::{self as qb, Builder, Catalog, Condition, Takes};

use super::app::{Action, App, Mode, Opt, Perspective, Picker};
use super::document::{Laid, One, Shown, lay_one, margin_label};

const ACCENT: Color = Color::Cyan;
/// The grid's share of the height, in percent: at first, least and most.
pub const SHARE: (u16, u16, u16) = (35, 15, 85);
/// How many chosen items are read at most, unless every one is asked for (`z a`).
pub const READ_MAX: usize = 50;
/// The widest left margin of the items read.
const MAX_MARGIN: usize = 18;
/// The width of an added column.
const COLUMN_W: usize = 14;
/// The properties offered as columns besides the model's fields.
const BUILT_IN_COLUMNS: [&str; 6] = ["type", "file", "line", "links", "linked_from", "obsolete"];

/// Where the keys go in Search.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Input,
    Grid,
    Read,
}

/// The Search perspective's state; kept when another perspective is shown.
pub struct SearchView {
    /// What is typed.
    pub text: String,
    /// Words or a query, as the user chose against `classify` (Ctrl+T), until the box is
    /// emptied.
    pub forced: Option<QueryMode>,
    pub part: Part,
    /// What the matches are of: how it was read, and the text.
    pub ran: Option<(QueryMode, String)>,
    /// The search run last on Enter or on leaving the box: shown while a query is typed.
    pub committed: Option<(QueryMode, String)>,
    pub matches: Vec<ItemRef>,
    /// The added columns' values of each match, as text.
    pub values: Vec<Vec<String>>,
    /// Why the query does not run.
    pub error: Option<String>,
    pub chosen: HashSet<ItemRef>,
    /// The row the keys are on, and the one Shift+↑↓ extend from.
    pub cursor: usize,
    pub anchor: Option<usize>,
    /// The first row of the grid shown, as last drawn.
    pub top: Cell<usize>,
    /// The first line of the items read shown.
    pub read_scroll: usize,
    /// The item last scrolled into view, to notice when the focus moves.
    pub shown: Option<ItemRef>,
    /// The grid's share of the height, in percent.
    pub share: u16,
    /// The columns added after Key and Title.
    pub columns: Vec<String>,
    /// Queries run, oldest first, and where ↑ ↓ are in them.
    pub history: Vec<String>,
    pub recall: Option<usize>,
    /// Every chosen item is read, not only the first [`READ_MAX`].
    pub show_all: bool,
    /// The divider is being dragged.
    pub dragging: bool,
    /// The area of the items read, as last drawn: (width, height).
    pub read_size: Cell<(u16, u16)>,
    /// Chosen items a narrower search let go, by id, with the search that last kept them:
    /// chosen again when the box returns to it (`query::returns_to`).
    pub let_go: HashMap<String, String>,
    /// The search the chosen items were last kept by.
    pub kept_at: String,
    /// The items read as last laid out, and what that depended on: laid out again only
    /// when one of those changed, not on every frame.
    read_cache: RefCell<Option<ReadCache>>,
}

struct ReadCache {
    /// The project as it was (a rescan makes a new snapshot).
    snap: Arc<Snapshot>,
    width: usize,
    read: Vec<ItemRef>,
    show_all: bool,
    focus: Option<ItemRef>,
    rendered: bool,
    laid: Laid,
    n: usize,
}

impl Default for SearchView {
    fn default() -> Self {
        SearchView {
            text: String::new(),
            forced: None,
            part: Part::Input,
            ran: None,
            committed: None,
            matches: Vec::new(),
            values: Vec::new(),
            error: None,
            chosen: HashSet::new(),
            cursor: 0,
            anchor: None,
            top: Cell::new(0),
            read_scroll: 0,
            shown: None,
            share: SHARE.0,
            columns: Vec::new(),
            history: Vec::new(),
            recall: None,
            show_all: false,
            dragging: false,
            read_size: Cell::new((80, 20)),
            let_go: HashMap::new(),
            kept_at: String::new(),
            read_cache: RefCell::new(None),
        }
    }
}

/// The first line of an error: the parser's message spans lines (source and caret).
fn first_line(e: &str) -> String {
    e.lines()
        .next()
        .unwrap_or_default()
        .replace("ERROR: <input>:", "at ")
        .trim()
        .to_string()
}

impl SearchView {
    /// How the box is read: as the user forced it, else as `classify` reads it.
    pub fn mode(&self) -> QueryMode {
        match classify(&self.text) {
            QueryMode::Empty => QueryMode::Empty,
            m => self.forced.unwrap_or(m),
        }
    }

    /// A query is typed that is not the one the matches are of.
    pub fn pending(&self) -> bool {
        self.mode() == QueryMode::Cel && self.ran != Some((QueryMode::Cel, self.text.clone()))
    }

    /// Find the matches of what is typed: words at once, a query only when `submit`. Chosen
    /// items no longer matched are let go only when `prune` (Enter, leaving the box), so
    /// that typing a query word by word does not lose them.
    pub fn run(&mut self, ws: &Workspace, submit: bool, prune: bool) {
        let mode = self.mode();
        let text = self.text.trim().to_string();
        match mode {
            QueryMode::Empty => {
                self.ran = None;
                self.matches.clear();
                self.values.clear();
                self.error = None;
                self.anchor = None;
                if prune {
                    self.committed = None;
                    // Let go, to come back when the words do.
                    for r in self.chosen.drain() {
                        if let Some(it) = ws.project().items.get(r.item) {
                            self.let_go.insert(it.id.clone(), self.kept_at.clone());
                        }
                    }
                }
                return;
            }
            QueryMode::Cel => {
                if let Err(e) = Query::compile(&text) {
                    self.error = Some(first_line(&e.message));
                    return;
                }
                self.error = None;
                if !submit {
                    // Until it runs, the matches of the search run last, not of the
                    // words typed on the way to the query.
                    if let Some((m, t)) = self.committed.clone()
                        && self.ran.as_ref() != Some(&(m, t.clone()))
                    {
                        self.find(ws, m, &t, false);
                    }
                    return;
                }
                self.history.retain(|h| *h != text);
                self.history.push(text.clone());
            }
            QueryMode::Text => {}
        }
        self.recall = None;
        self.find(ws, mode, &text, prune);
    }

    /// Run the search last run again (a rescan, columns added), not what is typed.
    pub fn rerun(&mut self, ws: &Workspace) {
        if let Some((m, t)) = self.ran.clone() {
            self.find(ws, m, &t, true);
        }
    }

    /// Find the matches of words or a query; `prune`: it counts as run, the chosen items
    /// it does not find are let go.
    fn find(&mut self, ws: &Workspace, mode: QueryMode, text: &str, prune: bool) {
        let mut args = ListArgs {
            select: std::iter::once("id".to_string())
                .chain(self.columns.iter().cloned())
                .collect(),
            ..Default::default()
        };
        if mode == QueryMode::Cel {
            args.query = Some(text.to_string());
        } else {
            args.search = Some(text.to_string());
        }
        let r = match list(ws, &args) {
            Ok(r) => r,
            Err(e) => {
                self.error = Some(first_line(&e.message));
                return;
            }
        };
        let p = ws.project();
        let at: HashMap<&str, usize> = (p.items.iter().enumerate())
            .map(|(i, it)| (it.id.as_str(), i))
            .collect();
        self.matches.clear();
        self.values.clear();
        self.anchor = None;
        for row in r.rows.unwrap_or_default() {
            let Some(&i) = row
                .first()
                .and_then(|v| v.as_str())
                .and_then(|id| at.get(id))
            else {
                continue;
            };
            self.matches.push(ItemRef::local(i));
            self.values.push(
                row.iter()
                    .skip(1)
                    .map(|v| {
                        if v.is_null() {
                            String::new()
                        } else {
                            value_text(v)
                        }
                    })
                    .collect(),
            );
        }
        self.error = None;
        self.ran = Some((mode, text.to_string()));
        self.cursor = self.cursor.min(self.matches.len().saturating_sub(1));
        // Items let go come back with the search that had them.
        let query = mode == QueryMode::Cel;
        let back: Vec<String> = (self.let_go.iter())
            .filter(|(_, then)| tyr_core::query::returns_to(text, then, query))
            .map(|(id, _)| id.clone())
            .collect();
        for id in back {
            if let Some(&i) = at.get(id.as_str())
                && self.matches.contains(&ItemRef::local(i))
            {
                self.let_go.remove(&id);
                self.chosen.insert(ItemRef::local(i));
            }
        }
        if prune {
            self.committed = self.ran.clone();
            self.prune(ws);
        }
    }

    /// Keep chosen only the items that match; those let go are remembered with the search
    /// that last kept them.
    pub fn prune(&mut self, ws: &Workspace) {
        let m: HashSet<ItemRef> = self.matches.iter().copied().collect();
        let p = ws.project();
        for r in self.chosen.iter().filter(|r| !m.contains(r)) {
            if let Some(it) = p.items.get(r.item) {
                self.let_go.insert(it.id.clone(), self.kept_at.clone());
            }
        }
        self.chosen.retain(|r| m.contains(r));
        if let Some((_, t)) = &self.ran {
            self.kept_at = t.clone();
        }
    }

    /// No item chosen, and none let go to come back.
    pub fn clear_choice(&mut self) {
        self.chosen.clear();
        self.let_go.clear();
    }

    /// The chosen items in the order of the matches; those no longer matched (while typing)
    /// after them.
    pub fn reading(&self) -> Vec<ItemRef> {
        let mut out: Vec<ItemRef> = (self.matches.iter())
            .filter(|r| self.chosen.contains(r))
            .copied()
            .collect();
        if out.len() < self.chosen.len() {
            let seen: HashSet<ItemRef> = out.iter().copied().collect();
            let mut rest: Vec<ItemRef> = (self.chosen.iter())
                .filter(|r| !seen.contains(r))
                .copied()
                .collect();
            rest.sort();
            out.extend(rest);
        }
        out
    }

    /// Choose row `i` as a click does: alone, or added or taken away (`toggle`), or the
    /// rows from the anchor to it (`range`).
    pub fn choose(&mut self, i: usize, toggle: bool, range: bool) {
        let Some(&r) = self.matches.get(i) else {
            return;
        };
        if range {
            let a = self
                .anchor
                .unwrap_or(self.cursor)
                .min(self.matches.len() - 1);
            let (lo, hi) = if a <= i { (a, i) } else { (i, a) };
            if !toggle {
                self.chosen.clear();
            }
            self.chosen.extend(self.matches[lo..=hi].iter().copied());
            self.anchor = Some(a);
        } else if toggle {
            if !self.chosen.remove(&r) {
                self.chosen.insert(r);
            }
            self.anchor = Some(i);
        } else {
            // One row alone is a new choice: what was let go stays let go.
            self.clear_choice();
            self.chosen.insert(r);
            self.anchor = Some(i);
        }
        if let Some((_, t)) = &self.ran {
            self.kept_at = t.clone();
        }
        self.cursor = i;
    }

    /// Choose every match, or none when every one is chosen.
    pub fn choose_all(&mut self) {
        if !self.matches.is_empty() && self.matches.iter().all(|r| self.chosen.contains(r)) {
            self.clear_choice();
        } else {
            self.chosen.extend(self.matches.iter().copied());
        }
    }

    /// Move the divider by `by` percent.
    pub fn resize(&mut self, by: i16) {
        self.share = (self.share as i16 + by).clamp(SHARE.1 as i16, SHARE.2 as i16) as u16;
    }
}

/// The columns that can be added: the built-in ones and the model's fields.
pub fn columns_offered(ws: &Workspace) -> Vec<String> {
    let mut out: Vec<String> = BUILT_IN_COLUMNS.iter().map(|c| c.to_string()).collect();
    for t in &ws.project().model.items {
        for f in &t.fields {
            if !out.contains(&f.name) {
                out.push(f.name.clone());
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The builder

/// A cell of a condition row being changed.
#[derive(Debug, Clone)]
pub enum Sub {
    /// A choice for the cell in column `col`.
    Pick(Picker, usize),
    /// A value typed.
    Text(String),
}

/// The query builder (`b`): conditions as rows of field, comparison and value, with the
/// query they make.
#[derive(Debug, Clone)]
pub struct BuilderPopup {
    pub catalog: Catalog,
    pub b: Builder,
    /// The row: a condition, then "add a condition", then "apply".
    pub row: usize,
    /// The cell of a condition: field, comparison, value, link type.
    pub col: usize,
    pub sub: Option<Sub>,
    /// The search box held a query the builder cannot show: applying replaces it.
    pub by_hand: bool,
    /// The items a condition on links can name.
    pub items: Vec<Opt>,
}

/// What a key in the builder did.
pub enum Built {
    Open,
    Cancelled,
    Applied(String),
}

impl BuilderPopup {
    pub fn new(catalog: Catalog, text: &str, items: Vec<Opt>) -> BuilderPopup {
        // Words: each a condition on the title; a query: its conditions, if the builder
        // wrote it.
        let parsed = qb::from_words(text)
            .or_else(|| qb::from_cel(&catalog, text))
            .filter(flat);
        let by_hand = parsed.is_none();
        let mut b = parsed.unwrap_or_default();
        if b.root.rows.is_empty() {
            b.root.push(qb::Node::cond(fresh(&catalog)));
        }
        BuilderPopup {
            catalog,
            b,
            row: 0,
            col: 0,
            sub: None,
            by_hand,
            items,
        }
    }

    pub fn cel(&self) -> String {
        qb::to_cel(&self.catalog, &self.b)
    }

    /// The cells of condition `c`: field, comparison, then a value when it takes one, and
    /// the link type for reaching.
    pub fn cells(&self, c: &Condition) -> usize {
        let mut n = 2;
        if c.op.takes() != Takes::Nothing {
            n += 1;
        }
        if c.takes_link().is_some() {
            n += 1;
        }
        n
    }

    /// Change the cell the keys are on.
    fn open_cell(&mut self) {
        let Some(c) = self.condition(self.row) else {
            return;
        };
        let opt = |v: &str, label: String| Opt {
            search: label.clone(),
            label,
            value: v.to_string(),
        };
        let Some(field) = self.catalog.field(&c.field).cloned() else {
            return;
        };
        let pick = match self.col {
            0 => Picker::new(
                "Field",
                (self.catalog.fields.iter())
                    .map(|f| opt(&f.name, f.label.clone()))
                    .collect(),
            ),
            1 => Picker::new(
                "Comparison",
                (qb::ops_for(&field).into_iter())
                    .map(|o| opt(o.label(), o.label().to_string()))
                    .collect(),
            ),
            2 => {
                let values = qb::values_for(&self.catalog, &field, c.op);
                if c.names_item() {
                    Picker::new("Item", self.items.clone())
                } else if values.is_empty() {
                    self.sub = Some(Sub::Text(c.values.first().cloned().unwrap_or_default()));
                    return;
                } else if c.op.takes() == Takes::Several {
                    Picker::checklist(
                        "Values (space ticks)",
                        values.iter().map(|v| opt(v, v.clone())).collect(),
                        &c.values,
                    )
                } else {
                    Picker::new("Value", values.iter().map(|v| opt(v, v.clone())).collect())
                }
            }
            _ => Picker::new(
                "Link type",
                (c.takes_link() == Some(false))
                    .then(|| opt("", "any link type".into()))
                    .into_iter()
                    .chain(self.catalog.link_types.iter().map(|l| opt(l, l.clone())))
                    .collect(),
            ),
        };
        self.sub = Some(Sub::Pick(pick, self.col));
    }

    /// Set the cell in column `col` of the current condition to `v`.
    fn set_cell(&mut self, col: usize, v: String) {
        let catalog = self.catalog.clone();
        let Some(c) = self.b.condition_mut(&[self.row]) else {
            return;
        };
        match col {
            0 => {
                if c.field != v
                    && let Some(f) = catalog.field(&v)
                {
                    c.field = v;
                    c.op = qb::ops_for(f)[0];
                    c.values.clear();
                    c.link = None;
                }
            }
            1 => {
                if let Some(f) = catalog.field(&c.field)
                    && let Some(op) = qb::ops_for(f).into_iter().find(|o| o.label() == v)
                    && op != c.op
                {
                    c.op = op;
                    c.values.clear();
                    c.link = None;
                }
            }
            2 => {
                c.values = if c.op.takes() == Takes::Several {
                    v.split(',')
                        .filter(|x| !x.is_empty())
                        .map(str::to_string)
                        .collect()
                } else if v.is_empty() {
                    Vec::new()
                } else {
                    vec![v]
                };
            }
            _ => c.link = (!v.is_empty()).then_some(v),
        }
    }

    /// A key: what it did.
    pub fn key(&mut self, key: KeyEvent, picker_key: fn(&mut Picker, KeyEvent)) -> Built {
        if let Some(sub) = self.sub.take() {
            match sub {
                Sub::Pick(mut p, col) => match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(v) = p.answer() {
                            self.set_cell(col, v);
                            self.col = (col + 1).min(self.cells_here().saturating_sub(1));
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.sub = Some(Sub::Pick(p, col));
                    }
                },
                Sub::Text(mut t) => match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => self.set_cell(2, t.trim().to_string()),
                    KeyCode::Backspace => {
                        t.pop();
                        self.sub = Some(Sub::Text(t));
                    }
                    KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                        self.sub = Some(Sub::Text(String::new()))
                    }
                    KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                        t.push(c);
                        self.sub = Some(Sub::Text(t));
                    }
                    _ => self.sub = Some(Sub::Text(t)),
                },
            }
            return Built::Open;
        }
        let n = self.b.root.rows.len();
        match key.code {
            KeyCode::Esc => return Built::Cancelled,
            KeyCode::Up | KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.row = (self.row + 1).min(n + 1),
            KeyCode::Left | KeyCode::Char('h') => self.col = self.col.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => {
                self.col = (self.col + 1).min(self.cells_here().saturating_sub(1))
            }
            KeyCode::Tab => {
                let q = if self.all() {
                    qb::Quantifier::Any
                } else {
                    qb::Quantifier::All
                };
                self.b.root.set_quantifier(q);
            }
            KeyCode::Char('+') => self.add(),
            KeyCode::Char('d') | KeyCode::Delete if self.row < n => {
                self.b.remove(&[self.row]);
                self.row = self.row.min(self.b.root.rows.len());
            }
            KeyCode::Enter if self.row < n => self.open_cell(),
            KeyCode::Enter if self.row == n => self.add(),
            KeyCode::Enter => return Built::Applied(self.cel()),
            _ => {}
        }
        self.col = self.col.min(self.cells_here().saturating_sub(1));
        Built::Open
    }

    fn cells_here(&self) -> usize {
        self.condition(self.row).map_or(1, |c| self.cells(c))
    }

    fn add(&mut self) {
        self.b.root.push(qb::Node::cond(fresh(&self.catalog)));
        self.row = self.b.root.rows.len() - 1;
        self.col = 0;
    }

    /// The condition of row `k`.
    pub fn condition(&self, k: usize) -> Option<&Condition> {
        match self.b.node(&[k])? {
            qb::Node::Cond { cond, .. } => Some(cond),
            qb::Node::Group(_) => None,
        }
    }

    /// Whether every condition must hold.
    pub fn all(&self) -> bool {
        self.b.root.joiner() != Some(qb::Joiner::Or)
    }
}

/// Whether the builder is one group of conditions, as this popup shows it.
fn flat(b: &Builder) -> bool {
    !b.root.not
        && b.root.joiner().is_some()
        && (b.root.rows.iter()).all(|r| matches!(r.node, qb::Node::Cond { not: false, .. }))
}

/// A new condition on the first field (the type).
fn fresh(catalog: &Catalog) -> Condition {
    let f = &catalog.fields[0];
    Condition {
        field: f.name.clone(),
        op: qb::ops_for(f)[0],
        values: Vec::new(),
        link: None,
    }
}

// ---------------------------------------------------------------------------------------------
// Drawing

/// Text cut to `w` columns with `…`, padded to `w`.
fn cell(s: &str, w: usize) -> String {
    let n = s.chars().count();
    if n > w {
        let mut c: String = s.chars().take(w.saturating_sub(1)).collect();
        c.push('…');
        c
    } else {
        format!("{s:<w$}")
    }
}

/// Draw the perspective in `area`: the box, the grid, the divider and the items read.
pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let s = &app.search;
    let [input, rest] = Layout::vertical([Constraint::Length(3), Constraint::Min(4)]).areas(area);
    draw_box(f, app, input);
    let grid_h = (rest.height.saturating_sub(1) as u32 * s.share as u32 / 100).max(2) as u16;
    let [grid, divider, read] = Layout::vertical([
        Constraint::Length(grid_h),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(rest);
    draw_grid(f, app, grid);
    let faint = Style::new().fg(Color::DarkGray);
    let chosen = s.chosen.len();
    let label = if chosen == 0 {
        " ─ nothing chosen: m chooses a row ".to_string()
    } else {
        format!(" ─ {chosen} chosen ")
    };
    let line = format!(
        "{label}{}",
        "─".repeat((divider.width as usize).saturating_sub(label.chars().count() + 12))
    );
    f.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(line, faint),
            Span::styled(" + − resize ", faint),
        ])),
        divider,
    );
    app.hits.borrow_mut().search_divider = Some(divider);
    draw_read(f, app, read);
}

fn draw_box(f: &mut Frame, app: &App, area: Rect) {
    let s = &app.search;
    let active = s.part == Part::Input;
    let mode = s.mode();
    let chip = match mode {
        QueryMode::Cel => " CEL ",
        _ => " Words ",
    };
    let faint = Style::new().fg(Color::DarkGray);
    let said = if let Some(e) = &s.error {
        Span::styled(format!(" {e} "), Style::new().fg(Color::Red))
    } else if s.pending() {
        Span::styled(" Enter runs the query ", Style::new().fg(Color::Yellow))
    } else if s.ran.is_some() {
        let n = s.matches.len();
        Span::styled(
            format!(
                " {n} item{}{} ",
                if n == 1 { "" } else { "s" },
                if s.chosen.is_empty() {
                    String::new()
                } else {
                    format!(" · {} chosen", s.chosen.len())
                }
            ),
            faint,
        )
    } else {
        Span::styled(" words from titles or keys, or a query ", faint)
    };
    let title = Line::from(vec![Span::raw(" Search "), said]);
    let b = super::ui::block(title, active);
    let inner = b.inner(area);
    f.render_widget(b, area);
    let chip_style = Style::new().fg(Color::Black).bg(if mode == QueryMode::Cel {
        Color::Yellow
    } else {
        Color::Gray
    });
    let room = (inner.width as usize).saturating_sub(chip.len() + 4);
    // The end of a long text, where it is typed.
    let n = s.text.chars().count();
    let shown: String = s.text.chars().skip(n.saturating_sub(room)).collect();
    let mut spans = vec![
        Span::styled(chip, chip_style),
        Span::styled(" › ", Style::new().fg(ACCENT)),
        Span::raw(shown),
    ];
    if active {
        spans.push(Span::styled("█", Style::new().fg(ACCENT)));
    }
    f.render_widget(Paragraph::new(Line::from(spans)), inner);
}

fn draw_grid(f: &mut Frame, app: &App, area: Rect) {
    let s = &app.search;
    let faint = Style::new().fg(Color::DarkGray);
    if s.ran.is_none() || s.matches.is_empty() {
        let note = if s.ran.is_none() {
            "Type words from titles or keys, or a query such as type == \"…\" and press Enter. b builds a query, ? helps."
        } else {
            "No items match: try fewer words, or another query."
        };
        f.render_widget(
            Paragraph::new(Line::styled(note, faint)).wrap(ratatui::widgets::Wrap { trim: true }),
            area,
        );
        // Kept for dragging the divider.
        app.hits.borrow_mut().search_grid = Some((
            Rect::new(
                area.x,
                area.y + 1,
                area.width,
                area.height.saturating_sub(1),
            ),
            0,
        ));
        return;
    }
    let p = app.ws.project();
    let rows = (area.height as usize).saturating_sub(1).max(1);
    // The cursor row in view.
    let mut top = s.top.get().min(s.matches.len().saturating_sub(1));
    if s.cursor < top {
        top = s.cursor;
    } else if s.cursor >= top + rows {
        top = s.cursor + 1 - rows;
    }
    s.top.set(top);
    let shown = &s.matches[top..(top + rows).min(s.matches.len())];
    let key_of = |r: &ItemRef| tyr_core::graph::key_or_short(p, &p.items[r.item]);
    let key_w = shown
        .iter()
        .map(|r| key_of(r).chars().count())
        .max()
        .unwrap_or(3)
        .clamp(3, 18);
    let width = area.width as usize;
    // Added columns while the title keeps 16 columns.
    let fit = (width.saturating_sub(4 + key_w + 1 + 16) / (COLUMN_W + 1)).min(s.columns.len());
    let title_w = width.saturating_sub(4 + key_w + 1 + fit * (COLUMN_W + 1));
    let mut head = format!("    {}", cell("Key", key_w + 1));
    head.push_str(&cell("Title", title_w));
    for c in &s.columns[..fit] {
        head.push(' ');
        head.push_str(&cell(c, COLUMN_W));
    }
    let mut lines = vec![Line::styled(head, faint.add_modifier(Modifier::BOLD))];
    for (k, r) in shown.iter().enumerate() {
        let i = top + k;
        let it = &p.items[r.item];
        let chosen = s.chosen.contains(r);
        let mut spans = vec![Span::styled(
            if chosen { "[x] " } else { "[ ] " },
            if chosen {
                Style::new().fg(ACCENT)
            } else {
                faint
            },
        )];
        spans.push(Span::styled(
            cell(&key_of(r), key_w + 1),
            Style::new().fg(ACCENT),
        ));
        spans.push(Span::raw(cell(&it.title, title_w)));
        for v in s.values.get(i).into_iter().flatten().take(fit) {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(cell(v, COLUMN_W), faint));
        }
        let mut style = Style::new();
        if it.obsolete {
            style = style.fg(Color::DarkGray);
        }
        if app.focus == Some(*r) {
            style = style.add_modifier(Modifier::BOLD);
        }
        if i == s.cursor {
            style = if s.part == Part::Grid {
                style.add_modifier(Modifier::REVERSED)
            } else {
                style.bg(Color::DarkGray)
            };
        }
        lines.push(Line::from(spans).style(style));
    }
    f.render_widget(Paragraph::new(lines), area);
    app.hits.borrow_mut().search_grid = Some((
        Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(1),
        ),
        top,
    ));
}

/// The items read, laid out for `width` columns.
pub fn lay_read(app: &App, width: usize) -> (Laid, usize) {
    let s = &app.search;
    let all = s.reading();
    let n = all.len();
    let read: Vec<ItemRef> = all
        .into_iter()
        .take(if s.show_all { usize::MAX } else { READ_MAX })
        .collect();
    if let Some(c) = s.read_cache.borrow().as_ref()
        && Arc::ptr_eq(&c.snap, app.ws.snapshot())
        && c.width == width
        && c.read == read
        && c.show_all == s.show_all
        && c.focus == app.focus
        && c.rendered == app.rendered
    {
        return (c.laid.clone(), c.n);
    }
    let laid = lay_items(app, &read, width);
    *s.read_cache.borrow_mut() = Some(ReadCache {
        snap: app.ws.snapshot().clone(),
        width,
        read,
        show_all: s.show_all,
        focus: app.focus,
        rendered: app.rendered,
        laid: laid.clone(),
        n,
    });
    (laid, n)
}

/// The items laid out as Document lays them out, each by its own document's layout.
fn lay_items(app: &App, read: &[ItemRef], width: usize) -> Laid {
    let snap = app.ws.snapshot();
    let w = snap.world();
    let p = app.ws.project();
    let model = &p.model;
    let markdown = |file: &str| {
        model
            .file_type_for(&model.root.join(file))
            .is_some_and(|t| t.is_markdown())
    };
    let ones: Vec<One> = read
        .iter()
        .map(|&r| {
            let it = &p.items[r.item];
            let choice =
                layout_of_file(p, &it.file).unwrap_or_else(|_| model.layout_choice(&it.file, None));
            let laid = lay_item(model, &choice, it);
            One {
                r,
                label: margin_label(&app.ws, r, &laid),
                laid,
                held: None,
                markdown: markdown(&it.file),
            }
        })
        .collect();
    let margin = ones
        .iter()
        .map(|o| o.label.chars().count())
        .max()
        .unwrap_or(0)
        .min(MAX_MARGIN);
    let body_width = width.saturating_sub(margin + 3).max(10);
    let hidden = |_| false;
    let unmatched = |_| false;
    let shown = Shown {
        ws: &app.ws,
        focus: app.focus,
        rendered: app.rendered,
        hidden: &hidden,
        unmatched: &unmatched,
    };
    let mut out = Laid::default();
    for one in &ones {
        lay_one(&mut out, &w, &shown, one, margin, body_width);
    }
    out
}

fn draw_read(f: &mut Frame, app: &App, area: Rect) {
    let s = &app.search;
    let faint = Style::new().fg(Color::DarkGray);
    s.read_size.set((area.width, area.height));
    if s.chosen.is_empty() {
        f.render_widget(
            Paragraph::new(Line::styled(
                "Nothing chosen: m chooses the row, Enter that row alone, * every match; the chosen items are read here.",
                faint,
            ))
            .wrap(ratatui::widgets::Wrap { trim: true }),
            area,
        );
        let mut h = app.hits.borrow_mut();
        h.search_read = None;
        h.search_items.clear();
        return;
    }
    let (mut laid, n) = lay_read(app, area.width as usize);
    if n > READ_MAX && !s.show_all {
        laid.lines.push(Line::default());
        laid.lines.push(Line::styled(
            format!(
                "{} more chosen, not shown: z a reads every one",
                n - READ_MAX
            ),
            faint,
        ));
    }
    let max = laid.lines.len().saturating_sub(area.height as usize);
    let scroll = s.read_scroll.min(max);
    let lines: Vec<Line> = laid
        .lines
        .into_iter()
        .skip(scroll)
        .take(area.height as usize)
        .collect();
    f.render_widget(Paragraph::new(lines), area);
    let mut h = app.hits.borrow_mut();
    h.search_read = Some((area, scroll));
    h.search_items = laid.items;
}

/// The builder popup.
pub fn draw_builder(f: &mut Frame, area: Rect, b: &BuilderPopup) {
    let tall = 11 + b.b.root.rows.len() as u16 + u16::from(b.by_hand);
    let r = super::ui::popup(area, (area.width * 4 / 5).clamp(50, 110), tall);
    f.render_widget(Clear, r);
    let outer = super::ui::block(" Build a query ", true);
    let inner = outer.inner(r);
    f.render_widget(outer, r);
    let faint = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut lines = Vec::new();
    if b.by_hand {
        lines.push(Line::styled(
            "The search box holds a query written by hand: applying replaces it.",
            Style::new().fg(Color::Yellow),
        ));
    }
    lines.push(Line::from(vec![
        Span::raw("Match "),
        Span::styled(
            if b.all() { "[all]" } else { " all " },
            if b.all() { bold } else { faint },
        ),
        Span::raw(" "),
        Span::styled(
            if b.all() { " any " } else { "[any]" },
            if b.all() { faint } else { bold },
        ),
        Span::styled(" of the conditions (Tab switches)", faint),
    ]));
    lines.push(Line::default());
    let w = (inner.width as usize).saturating_sub(4) / 4;
    for (k, c) in (0..b.b.root.rows.len()).filter_map(|k| Some((k, b.condition(k)?))) {
        let here = k == b.row;
        let value = if c.values.is_empty() {
            match c.op.takes() {
                Takes::Nothing => String::new(),
                _ => "(choose)".to_string(),
            }
        } else {
            c.values.join(", ")
        };
        let link = c.link.clone().unwrap_or_else(|| match c.takes_link() {
            Some(true) => "(choose)".into(),
            _ => "any link type".into(),
        });
        let mut cells = vec![
            b.catalog.label(&c.field).to_string(),
            c.op.label().to_string(),
        ];
        if c.op.takes() != Takes::Nothing {
            cells.push(value);
        }
        if c.takes_link().is_some() {
            cells.push(link);
        }
        let mut spans = vec![Span::styled(
            if here { "▶ " } else { "  " },
            Style::new().fg(ACCENT),
        )];
        for (j, t) in cells.iter().enumerate() {
            let style = if here && j == b.col {
                Style::new().add_modifier(Modifier::REVERSED)
            } else if qb::complete(c) {
                Style::new()
            } else {
                Style::new().fg(Color::Yellow)
            };
            spans.push(Span::styled(cell(t, w.max(6)), style));
            spans.push(Span::raw(" "));
        }
        lines.push(Line::from(spans));
    }
    let n = b.b.root.rows.len();
    for (k, label) in [(n, "+ add a condition"), (n + 1, "Apply")] {
        let here = b.row == k;
        lines.push(Line::from(vec![
            Span::styled(if here { "▶ " } else { "  " }, Style::new().fg(ACCENT)),
            Span::styled(
                label,
                if here {
                    Style::new().add_modifier(Modifier::REVERSED)
                } else {
                    Style::new().fg(ACCENT)
                },
            ),
        ]));
    }
    lines.push(Line::default());
    let cel = b.cel();
    lines.push(Line::from(vec![
        Span::styled("query: ", faint),
        Span::raw(if cel.is_empty() {
            "(no whole condition yet)".to_string()
        } else {
            cel
        }),
    ]));
    lines.push(Line::default());
    lines.push(Line::styled(
        "↑↓ ←→ move   Enter change the cell   + add   d delete   Tab all/any   Esc cancel",
        faint,
    ));
    f.render_widget(
        Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }),
        inner,
    );
    match &b.sub {
        Some(Sub::Pick(p, _)) => super::ui::draw_picker(f, area, p),
        Some(Sub::Text(t)) => {
            super::ui::draw_input(f, area, "Value", "Enter sets it   Esc cancels", t, None)
        }
        None => {}
    }
}

/// The help on searching, from the core: the lines the help page shows in Search.
pub fn help_lines(app: &App) -> Vec<(String, String)> {
    let catalog = Catalog::from_model(&app.ws.project().model);
    let mut out = Vec::new();
    for s in qb::help(&catalog) {
        out.push((format!("{}:", s.title), String::new()));
        out.extend(s.lines);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Keys and the mouse

impl App {
    /// Show Search: the tree hidden (its earlier state comes back on leaving), the box
    /// taking the keys when nothing is searched yet.
    pub fn enter_search(&mut self) {
        if self.perspective != Perspective::Search {
            self.tree_before_search = Some(self.tree.visible);
        }
        self.perspective = Perspective::Search;
        self.tree.visible = false;
        let s = &mut self.search;
        s.part = if s.ran.is_none() {
            Part::Input
        } else {
            Part::Grid
        };
        // After a change elsewhere the matches are found again.
        s.rerun(&self.ws);
        // The focused item's row, when it matches; else the row's item is focused, so
        // that the row highlighted and the item shown agree.
        match self
            .focus
            .and_then(|f| self.search.matches.iter().position(|r| *r == f))
        {
            Some(i) => self.search.cursor = i,
            None if self.search.part == Part::Grid => self.search_follow(),
            None => {}
        }
        self.search.shown = None;
    }

    /// The tree as it was before Search.
    pub fn leave_search(&mut self) {
        if let Some(v) = self.tree_before_search.take() {
            self.tree.visible = v;
        }
    }

    /// The chosen items and the cursor row's item, by id: item indices change on a rescan.
    pub fn search_ids(&self) -> (Vec<String>, Option<String>) {
        let p = self.ws.project();
        let id = |r: &ItemRef| p.items.get(r.item).map(|it| it.id.clone());
        let s = &self.search;
        (
            s.chosen.iter().filter_map(id).collect(),
            s.matches.get(s.cursor).and_then(id),
        )
    }

    /// After a rescan: the matches found again, the chosen ones kept that still match.
    pub fn rerun_search(&mut self, (chosen, cursor): (Vec<String>, Option<String>)) {
        let p = self.ws.project();
        let at: HashMap<&str, usize> = (p.items.iter().enumerate())
            .map(|(i, it)| (it.id.as_str(), i))
            .collect();
        let s = &mut self.search;
        s.chosen = (chosen.iter())
            .filter_map(|id| at.get(id.as_str()).map(|&i| ItemRef::local(i)))
            .collect();
        let cursor = cursor.and_then(|id| at.get(id.as_str()).copied());
        s.matches.clear();
        s.rerun(&self.ws);
        if let Some(c) = cursor.and_then(|i| s.matches.iter().position(|r| r.item == i)) {
            s.cursor = c;
        }
        s.anchor = None;
        s.shown = None;
    }

    /// Focus the item of the cursor row.
    fn search_follow(&mut self) {
        if let Some(&r) = self.search.matches.get(self.search.cursor) {
            self.focus_only(r, false);
        }
    }

    /// After the chosen items changed: the focus stays on a chosen item.
    fn search_keep_focus(&mut self) {
        if let Some(f) = self.focus
            && let Some(i) = self.search.matches.iter().position(|r| *r == f)
        {
            self.search.cursor = i;
        }
        let read = self.search.reading();
        if let Some(f) = self.focus
            && !read.contains(&f)
            && let Some(&first) = read.first()
            && !self.search.matches.contains(&f)
        {
            self.focus_only(first, false);
        }
    }

    /// A key in Search; `None`: not Search's, the usual meaning applies.
    pub fn search_key(&mut self, key: KeyEvent) -> Option<Action> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match self.search.part {
            Part::Input => {
                let s = &mut self.search;
                match key.code {
                    KeyCode::Enter => {
                        s.run(&self.ws, true, true);
                        if !s.matches.is_empty() && s.error.is_none() {
                            s.part = Part::Grid;
                            self.search_keep_focus();
                            self.search_follow();
                        }
                    }
                    KeyCode::Esc | KeyCode::Tab => {
                        s.run(&self.ws, false, true);
                        s.part = Part::Grid;
                        self.search_keep_focus();
                        self.search_follow();
                    }
                    KeyCode::BackTab => {
                        s.part = Part::Read;
                    }
                    KeyCode::Char('t') if ctrl => {
                        s.forced = Some(match s.mode() {
                            QueryMode::Cel => QueryMode::Text,
                            _ => QueryMode::Cel,
                        });
                        s.run(&self.ws, false, false);
                        self.status = format!(
                            "read as {}",
                            if s.mode() == QueryMode::Cel {
                                "a query: Enter runs it"
                            } else {
                                "words"
                            }
                        );
                    }
                    KeyCode::Up | KeyCode::Down
                        if s.recall.is_some() || key.code == KeyCode::Up =>
                    {
                        let n = s.history.len();
                        if n == 0 {
                            return Some(Action::None);
                        }
                        let pos = match (s.recall, key.code) {
                            (None, _) => Some(n - 1),
                            (Some(p), KeyCode::Up) => Some(p.saturating_sub(1)),
                            (Some(p), _) => (p + 1 < n).then_some(p + 1),
                        };
                        s.text = pos.map(|p| s.history[p].clone()).unwrap_or_default();
                        s.forced = None;
                        s.run(&self.ws, false, false);
                        s.recall = pos;
                    }
                    KeyCode::Down => {
                        s.run(&self.ws, false, true);
                        s.part = Part::Grid;
                        self.search_keep_focus();
                        self.search_follow();
                    }
                    // Help, when nothing is typed yet; else a question mark.
                    KeyCode::Char('?') if s.text.is_empty() => return None,
                    // No walking unseen while typing.
                    KeyCode::Left | KeyCode::Right => {}
                    KeyCode::Backspace | KeyCode::Char(_) => {
                        if ctrl && !matches!(key.code, KeyCode::Char('u' | 'w')) {
                            return None;
                        }
                        super::app::input_key(&mut s.text, key);
                        if s.text.trim().is_empty() {
                            s.forced = None;
                        }
                        // Words are matched as typed; a query waits for Enter.
                        s.run(&self.ws, false, false);
                    }
                    _ => return None,
                }
                Some(Action::None)
            }
            Part::Grid => {
                let n = self.search.matches.len();
                let s = &mut self.search;
                let by = |d: isize, s: &SearchView| {
                    (s.cursor as isize + d).clamp(0, n.saturating_sub(1) as isize) as usize
                };
                let to = match key.code {
                    KeyCode::Up | KeyCode::Char('k') if !ctrl => Some(by(-1, s)),
                    KeyCode::Down | KeyCode::Char('j') if !ctrl => Some(by(1, s)),
                    KeyCode::Char('K') => Some(by(-1, s)),
                    KeyCode::Char('J') => Some(by(1, s)),
                    KeyCode::Char('u') if ctrl => Some(by(-10, s)),
                    KeyCode::Char('d') if ctrl => Some(by(10, s)),
                    KeyCode::Home | KeyCode::Char('g') => Some(0),
                    KeyCode::End | KeyCode::Char('G') => Some(n.saturating_sub(1)),
                    _ => None,
                };
                if let Some(i) = to {
                    if n == 0 {
                        return Some(Action::None);
                    }
                    // Shift (or J K) extends the chosen rows.
                    if shift || matches!(key.code, KeyCode::Char('J' | 'K')) {
                        if s.anchor.is_none() {
                            s.anchor = Some(s.cursor);
                        }
                        s.choose(i, true, true);
                    } else {
                        s.cursor = i;
                    }
                    self.search_follow();
                    return Some(Action::None);
                }
                match key.code {
                    KeyCode::Char('m') => {
                        let c = s.cursor;
                        s.choose(c, true, false);
                        self.search_follow();
                    }
                    KeyCode::Char('*') => s.choose_all(),
                    // Esc lets the chosen items go first; again, it goes back.
                    KeyCode::Esc if !s.chosen.is_empty() => {
                        s.clear_choice();
                        self.status = "selection cleared".into();
                    }
                    KeyCode::Enter => {
                        let c = s.cursor;
                        s.choose(c, false, false);
                        self.search_follow();
                    }
                    KeyCode::Tab => s.part = Part::Read,
                    KeyCode::BackTab | KeyCode::Char('f') => s.part = Part::Input,
                    // The focus moves with the rows here, not along links.
                    KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => {}
                    _ => return self.search_common(key),
                }
                Some(Action::None)
            }
            Part::Read => {
                let read = self.search.reading();
                let at = self.focus.and_then(|f| read.iter().position(|r| *r == f));
                let to = match key.code {
                    KeyCode::Up | KeyCode::Char('k') if !ctrl => {
                        Some(at.map_or(0, |i| i.saturating_sub(1)))
                    }
                    KeyCode::Down | KeyCode::Char('j') if !ctrl => {
                        Some(at.map_or(0, |i| (i + 1).min(read.len().saturating_sub(1))))
                    }
                    KeyCode::Home | KeyCode::Char('g') => Some(0),
                    KeyCode::End | KeyCode::Char('G') => Some(read.len().saturating_sub(1)),
                    _ => None,
                };
                if let Some(i) = to {
                    if let Some(&r) = read.get(i) {
                        self.focus_only(r, false);
                        if let Some(row) = self.search.matches.iter().position(|m| *m == r) {
                            self.search.cursor = row;
                        }
                    }
                    return Some(Action::None);
                }
                match key.code {
                    KeyCode::Tab => self.search.part = Part::Input,
                    KeyCode::BackTab => self.search.part = Part::Grid,
                    KeyCode::Char('f') => self.search.part = Part::Input,
                    KeyCode::Enter | KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => {}
                    _ => return self.search_common(key),
                }
                Some(Action::None)
            }
        }
    }

    /// Keys of the grid and the items read alike.
    fn search_common(&mut self, key: KeyEvent) -> Option<Action> {
        match key.code {
            KeyCode::Char('+') => self.search.resize(5),
            KeyCode::Char('-') => self.search.resize(-5),
            KeyCode::Char('b') => self.open_builder(),
            _ => return None,
        }
        Some(Action::None)
    }

    /// `b`: the builder, from the query in the box.
    pub fn open_builder(&mut self) {
        let p = self.ws.project();
        let catalog = Catalog::from_model(&p.model);
        let items = (0..p.items.len())
            .filter(|&i| !p.items[i].obsolete)
            .map(|i| {
                let it = &p.items[i];
                let key = tyr_core::graph::key_or_short(p, it);
                Opt {
                    label: format!("{key}  {}", it.title),
                    search: format!("{key} {}", it.title),
                    value: key,
                }
            })
            .collect();
        // Words start it as title conditions, a query as its conditions.
        let text = self.search.text.clone();
        self.mode = Mode::Builder(Box::new(BuilderPopup::new(catalog, &text, items)));
    }

    /// A key in the builder.
    pub fn builder_key(&mut self, mut b: Box<BuilderPopup>, key: KeyEvent) -> Action {
        match b.key(key, super::app::picker_key) {
            Built::Open => self.mode = Mode::Builder(b),
            Built::Cancelled => self.status = "cancelled".into(),
            Built::Applied(cel) => {
                let s = &mut self.search;
                s.text = cel;
                s.forced = (!s.text.is_empty()).then_some(QueryMode::Cel);
                s.run(&self.ws, true, true);
                s.part = if s.matches.is_empty() {
                    Part::Input
                } else {
                    Part::Grid
                };
                self.search_keep_focus();
                self.search_follow();
            }
        }
        Action::None
    }

    /// The mouse in Search: a row clicked (Ctrl adds or takes away, Shift a range), an
    /// item read clicked, the divider dragged, the wheel. Whether it was Search's.
    pub fn search_mouse(&mut self, ev: MouseEvent) -> bool {
        let at = Position::new(ev.column, ev.row);
        let hits = self.hits.borrow().clone();
        let row_in = |r: Option<(Rect, usize)>| {
            r.filter(|(rect, _)| rect.contains(at))
                .map(|(rect, offset)| (offset + (at.y - rect.y) as usize, rect))
        };
        match ev.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let ours = [hits.search_grid, hits.search_read]
                    .iter()
                    .flatten()
                    .any(|(r, _)| r.contains(at))
                    || hits.search_divider.is_some_and(|d| d.contains(at));
                if ours {
                    self.pane = super::app::Pane::Lists;
                }
                if hits.search_divider.is_some_and(|d| d.contains(at)) {
                    self.search.dragging = true;
                    return true;
                }
                if let Some((i, _)) = row_in(hits.search_grid) {
                    if i < self.search.matches.len() {
                        let s = &mut self.search;
                        s.part = Part::Grid;
                        s.choose(
                            i,
                            ev.modifiers.contains(KeyModifiers::CONTROL),
                            ev.modifiers.contains(KeyModifiers::SHIFT),
                        );
                        self.search_follow();
                    }
                    return true;
                }
                if let Some((line, _)) = row_in(hits.search_read) {
                    self.search.part = Part::Read;
                    if let Some(&(r, _, _)) = hits
                        .search_items
                        .iter()
                        .find(|(_, a, b)| (*a..=*b).contains(&line))
                    {
                        self.focus_only(r, false);
                        if let Some(row) = self.search.matches.iter().position(|m| *m == r) {
                            self.search.cursor = row;
                        }
                    }
                    return true;
                }
                false
            }
            MouseEventKind::Drag(MouseButton::Left) if self.search.dragging => {
                if let (Some((g, _)), Some(d)) = (hits.search_grid, hits.search_divider) {
                    // The grid starts a row above its rows (the heading).
                    let top = g.y.saturating_sub(1);
                    // As `draw` shares the rows: all but the divider's.
                    let whole = (d.y + self.search.read_size.get().1).saturating_sub(top);
                    if whole > 0 {
                        let pct = (at.y.saturating_sub(top) as u32 * 100 / whole as u32) as u16;
                        self.search.share = pct.clamp(SHARE.1, SHARE.2);
                    }
                }
                true
            }
            MouseEventKind::Up(_) if self.search.dragging => {
                self.search.dragging = false;
                true
            }
            MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
                let up = ev.kind == MouseEventKind::ScrollUp;
                if hits.search_read.is_some_and(|(r, _)| r.contains(at)) {
                    self.search.read_scroll = if up {
                        self.search.read_scroll.saturating_sub(3)
                    } else {
                        self.search.read_scroll + 3
                    };
                    return true;
                }
                if hits.search_grid.is_some_and(|(r, _)| r.contains(at)) {
                    let n = self.search.matches.len();
                    let s = &mut self.search;
                    s.cursor = if up {
                        s.cursor.saturating_sub(1)
                    } else {
                        (s.cursor + 1).min(n.saturating_sub(1))
                    };
                    self.search_follow();
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Scroll the items read so that the focused item shows, when the focus moved.
    pub fn sync_search(&mut self) {
        if self.perspective != Perspective::Search || self.search.shown == self.focus {
            return;
        }
        self.search.shown = self.focus;
        let Some(f) = self.focus else {
            return;
        };
        let (w, h) = self.search.read_size.get();
        let (laid, _) = lay_read(self, w as usize);
        if let Some(&(_, a, b)) = laid.items.iter().find(|(r, _, _)| *r == f) {
            let h = h as usize;
            let s = &mut self.search;
            if a < s.read_scroll || b >= s.read_scroll + h {
                s.read_scroll = a.saturating_sub(1);
            }
        }
    }

    /// Scroll the items read by `by` lines.
    pub fn scroll_search(&mut self, by: isize) {
        let s = &mut self.search;
        s.read_scroll = s.read_scroll.saturating_add_signed(by);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(n: usize) -> SearchView {
        SearchView {
            matches: (0..n).map(ItemRef::local).collect(),
            ran: Some((QueryMode::Text, "x".into())),
            ..Default::default()
        }
    }

    /// <tyr-item id="fa90656d-d229-48c8-a49d-2ca0492133e9" type="unittest">
    /// Rows are chosen as in a file manager: Enter alone, m adds or takes away, a range from
    /// the anchor, `*` every match and again none; the items read follow the matches' order.
    /// <tyr-link type="verifies" target="ae2767f0-b08a-4549-a492-ddad24e75d5e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_are_chosen_and_read_in_order() {
        let mut s = view(5);
        s.choose(3, false, false);
        s.choose(1, true, false);
        assert_eq!(s.reading(), [ItemRef::local(1), ItemRef::local(3)]);
        s.choose(4, false, true);
        assert_eq!(
            s.reading(),
            [
                ItemRef::local(1),
                ItemRef::local(2),
                ItemRef::local(3),
                ItemRef::local(4)
            ]
        );
        s.choose(3, true, false);
        assert_eq!(s.chosen.len(), 3);
        s.choose_all();
        assert_eq!(s.chosen.len(), 5);
        s.choose_all();
        assert!(s.chosen.is_empty());
        s.resize(100);
        assert_eq!(s.share, SHARE.2);
    }
}
