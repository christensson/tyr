//! The query builder of Search (`b`, ADR 0028): the conditions of
//! `tyr_core::query_builder` as a tree of rows, a group a header with its quantifier and
//! its rows indented under `│ ├ └` guides, each row its joiner, `not`, field, comparison
//! and value. Everything is done by keys: Tab the group's quantifier, `n` not, `+` a
//! condition, `g` a group, `w` wrap, `J` `K` move, `>` into the group above, `v` into the
//! one below, `<` out, `d` remove. The query is shown in plain words and as CEL.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};
use tyr_core::query_builder::{
    self as qb, Builder, Catalog, Condition, Joiner, MAX_DEPTH, Node, Path, Section, Takes,
};

use super::app::{Opt, Picker};

const ACCENT: Color = Color::Cyan;

/// A cell of a row the keys can be on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    /// And or or, before every row but a group's first.
    Joiner,
    /// The condition negated.
    Not,
    /// A group's quantifier (All of, Any of, None of, Not all of).
    Quant,
    Field,
    Op,
    Value,
    /// The link type a count needs or reaching may take.
    Link,
}

/// A cell being changed.
#[derive(Debug, Clone)]
pub enum Sub {
    /// A choice for the cell.
    Pick(Picker, Slot),
    /// A value typed.
    Text(String),
}

/// A line of the builder the keys can be on.
#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// The whole query's quantifier.
    Root,
    /// A row: a condition, or a group's header.
    Row(Path),
    /// "+ add a condition".
    Add,
    Apply,
}

/// The query builder popup.
#[derive(Debug, Clone)]
pub struct BuilderPopup {
    pub catalog: Catalog,
    pub b: Builder,
    /// The line the keys are on, in [`BuilderPopup::entries`].
    pub row: usize,
    /// The cell of the row.
    pub slot: Slot,
    pub sub: Option<Sub>,
    /// The search box held a query the builder cannot show: applying replaces it.
    pub by_hand: bool,
    /// The search box held a query the builder shows but would write otherwise.
    pub rewrite: Option<String>,
    /// The items a condition on links can name.
    pub items: Vec<Opt>,
    /// A group with rows asked to be removed: `d` again removes it.
    pub confirm: Option<Path>,
    /// What the last key could not do.
    pub note: Option<String>,
}

/// What a key in the builder did.
pub enum Built {
    Open,
    Cancelled,
    Applied(String),
}

impl BuilderPopup {
    pub fn new(catalog: Catalog, text: &str, items: Vec<Opt>) -> BuilderPopup {
        // Words: a group for each; a query of the builder's parts: its tree.
        let parsed = qb::from_words(text).or_else(|| qb::from_cel(&catalog, text));
        let by_hand = parsed.is_none();
        let rewrite = parsed
            .as_ref()
            .filter(|b| qb::rewrites(&catalog, b, text))
            .map(|b| qb::to_cel(&catalog, b));
        let mut b = parsed.unwrap_or_default();
        if b.root.rows.is_empty() {
            b.root.push(Node::cond(fresh(&catalog)));
        }
        BuilderPopup {
            catalog,
            b,
            row: 1,
            slot: Slot::Field,
            sub: None,
            by_hand,
            rewrite,
            items,
            confirm: None,
            note: None,
        }
    }

    pub fn cel(&self) -> String {
        qb::to_cel(&self.catalog, &self.b)
    }

    /// Every line the keys can be on: the root, each row (a group before its rows), add,
    /// apply.
    pub fn entries(&self) -> Vec<Entry> {
        std::iter::once(Entry::Root)
            .chain(self.b.paths().into_iter().map(Entry::Row))
            .chain([Entry::Add, Entry::Apply])
            .collect()
    }

    fn entry(&self) -> Entry {
        self.entries()
            .get(self.row)
            .cloned()
            .unwrap_or(Entry::Apply)
    }

    /// The condition of the row at `path`.
    pub fn condition(&self, path: &[usize]) -> Option<&Condition> {
        match self.b.node(path)? {
            Node::Cond { cond, .. } => Some(cond),
            Node::Group(_) => None,
        }
    }

    /// The cells of the line `e`.
    pub fn slots(&self, e: &Entry) -> Vec<Slot> {
        let Entry::Row(path) = e else {
            return match e {
                Entry::Root => vec![Slot::Quant],
                _ => Vec::new(),
            };
        };
        let mut out = Vec::new();
        if path.last().is_some_and(|&i| i > 0) {
            out.push(Slot::Joiner);
        }
        match self.b.node(path) {
            Some(Node::Group(_)) => out.push(Slot::Quant),
            Some(Node::Cond { cond: c, .. }) => {
                out.extend([Slot::Not, Slot::Field]);
                if c.takes_link() == Some(true) {
                    out.push(Slot::Link);
                }
                let ops = self
                    .catalog
                    .field(&c.field)
                    .map_or(0, |f| qb::ops_for(f).len());
                if ops > 1 {
                    out.push(Slot::Op);
                }
                if c.op.takes() != Takes::Nothing {
                    out.push(Slot::Value);
                }
                if c.takes_link() == Some(false) {
                    out.push(Slot::Link);
                }
            }
            None => {}
        }
        out
    }

    /// The group the keys act on: the root on its line, a group on its header, else the
    /// row's own group.
    fn group_here(&self) -> Path {
        match self.entry() {
            Entry::Row(p) if matches!(self.b.node(&p), Some(Node::Group(_))) => p,
            Entry::Row(p) => p[..p.len() - 1].to_vec(),
            _ => Vec::new(),
        }
    }

    /// Puts the keys on the row at `path`, on the cell `slot` where it has one.
    fn go_to(&mut self, path: &[usize], slot: Slot) {
        let entries = self.entries();
        if let Some(i) = entries.iter().position(|e| *e == Entry::Row(path.to_vec())) {
            self.row = i;
        }
        self.slot = slot;
        self.fit_slot();
    }

    /// Keeps the cell on one the line has: the same kind, else the field, else the first.
    fn fit_slot(&mut self) {
        let slots = self.slots(&self.entry());
        if !slots.contains(&self.slot) {
            self.slot = [Slot::Field, Slot::Quant]
                .into_iter()
                .find(|s| slots.contains(s))
                .or_else(|| slots.first().copied())
                .unwrap_or(Slot::Field);
        }
    }

    /// Change the cell the keys are on: toggle it, or open its choice.
    fn open_cell(&mut self) {
        let Entry::Row(path) = self.entry() else {
            if self.slot == Slot::Quant {
                self.cycle(&[]);
            }
            return;
        };
        match self.slot {
            Slot::Joiner => {
                if let Some(j) = self
                    .b
                    .group(&path[..path.len() - 1])
                    .map(|g| g.rows[path[path.len() - 1]].joiner)
                {
                    self.b.set_joiner(&path, j.other());
                }
                return;
            }
            Slot::Not => {
                self.b.toggle_not(&path);
                return;
            }
            Slot::Quant => {
                self.cycle(&path);
                return;
            }
            _ => {}
        }
        let Some(c) = self.condition(&path).cloned() else {
            return;
        };
        let opt = |v: &str, label: String| Opt::new(label, v.to_string());
        let Some(field) = self.catalog.field(&c.field).cloned() else {
            return;
        };
        let on = |mut p: Picker, value: &str| {
            p.choose(value);
            p
        };
        let now = c.values.first().map_or("", String::as_str);
        let pick = match self.slot {
            Slot::Field => {
                let mut p = Picker::new(
                    "Field",
                    (self.catalog.fields.iter())
                        .map(|f| {
                            // A field of the model, or of its documents: found by its name
                            // as written too, shown beside it where it reads otherwise.
                            let written = match f.section {
                                Section::Item | Section::Document => f.name.as_str(),
                                _ => f.label.as_str(),
                            };
                            Opt {
                                search: format!("{} {}", f.label, f.section.label()),
                                ..Opt::new(f.label.clone(), f.name.clone())
                            }
                            .written(&f.label, written)
                        })
                        .collect(),
                );
                p.headers = section_headers(&self.catalog);
                if let Some(i) = p
                    .filtered
                    .iter()
                    .position(|&i| p.options[i].value == c.field)
                {
                    p.selected = i;
                }
                p
            }
            // The choices open on what the line has, so that Enter alone changes nothing.
            Slot::Op => {
                let ops = (qb::ops_for(&field).into_iter())
                    .map(|o| opt(o.label(), o.label().to_string()))
                    .collect();
                on(Picker::new("Comparison", ops), c.op.label())
            }
            Slot::Value => {
                let values = qb::values_for(&self.catalog, &field, c.op);
                if c.names_item() {
                    on(Picker::new("Item", self.items.clone()), now)
                } else if values.is_empty() {
                    self.sub = Some(Sub::Text(c.values.first().cloned().unwrap_or_default()));
                    return;
                } else {
                    // In plain words, found and shown beside them as written.
                    let options = (values.iter())
                        .map(|v| {
                            let shown = self.catalog.value_label(&c.field, v);
                            opt(v, shown.to_string()).written(shown, v)
                        })
                        .collect();
                    match c.op.takes() {
                        Takes::Several => {
                            Picker::checklist("Values (space ticks)", options, &c.values)
                        }
                        _ => on(Picker::new("Value", options), now),
                    }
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
        self.sub = Some(Sub::Pick(pick, self.slot));
    }

    /// The next quantifier of the group at `path`: All of, Any of, None of, Not all of.
    fn cycle(&mut self, path: &[usize]) {
        if let Some(g) = self.b.group_mut(path) {
            let q = g.quantifier().next();
            g.set_quantifier(q);
        }
    }

    /// Set the cell `slot` of the current condition to `v`.
    fn set_cell(&mut self, slot: Slot, v: String) {
        let catalog = self.catalog.clone();
        let Entry::Row(path) = self.entry() else {
            return;
        };
        let Some(c) = self.b.condition_mut(&path) else {
            return;
        };
        match slot {
            Slot::Field => {
                if c.field != v
                    && let Some(f) = catalog.field(&v)
                {
                    c.field = v;
                    c.op = qb::ops_for(f)[0];
                    c.values.clear();
                    c.link = None;
                }
            }
            Slot::Op => {
                if let Some(f) = catalog.field(&c.field)
                    && let Some(op) = qb::ops_for(f).into_iter().find(|o| o.label() == v)
                    && op != c.op
                {
                    c.op = op;
                    c.values.clear();
                    if c.takes_link() != Some(true) {
                        c.link = None;
                    }
                }
            }
            Slot::Value => {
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
            Slot::Link => c.link = (!v.is_empty()).then_some(v),
            Slot::Joiner | Slot::Not | Slot::Quant => {}
        }
    }

    /// A key: what it did.
    pub fn key(&mut self, key: KeyEvent, picker_key: fn(&mut Picker, KeyEvent)) -> Built {
        if let Some(sub) = self.sub.take() {
            match sub {
                Sub::Pick(mut p, slot) => match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(v) = p.answer() {
                            self.set_cell(slot, v);
                            // On to the next cell.
                            let slots = self.slots(&self.entry());
                            if let Some(i) = slots.iter().position(|s| *s == slot) {
                                self.slot = slots.get(i + 1).copied().unwrap_or(slot);
                            }
                            self.fit_slot();
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.sub = Some(Sub::Pick(p, slot));
                    }
                },
                Sub::Text(mut t) => match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => self.set_cell(Slot::Value, t.trim().to_string()),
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
        let confirm = self.confirm.take();
        self.note = None;
        let entry = self.entry();
        let path = match &entry {
            Entry::Row(p) => Some(p.clone()),
            _ => None,
        };
        let n = self.entries().len();
        match key.code {
            KeyCode::Esc => return Built::Cancelled,
            KeyCode::Up | KeyCode::Char('k') => self.row = self.row.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.row = (self.row + 1).min(n - 1),
            KeyCode::Left | KeyCode::Char('h') => {
                let slots = self.slots(&entry);
                if let Some(i) = slots.iter().position(|s| *s == self.slot) {
                    self.slot = slots[i.saturating_sub(1)];
                }
            }
            KeyCode::Right | KeyCode::Char('l') => {
                let slots = self.slots(&entry);
                if let Some(i) = slots.iter().position(|s| *s == self.slot) {
                    self.slot = slots[(i + 1).min(slots.len() - 1)];
                }
            }
            KeyCode::Tab => {
                let g = self.group_here();
                self.cycle(&g);
            }
            KeyCode::Char('n') => match &path {
                Some(p) => self.b.toggle_not(p),
                None if entry == Entry::Root => self.b.root.not = !self.b.root.not,
                None => {}
            },
            KeyCode::Char('+') => self.add(false),
            KeyCode::Char('g') => self.add(true),
            KeyCode::Char('w') => {
                if let Some(p) = &path {
                    match self.b.wrap(p) {
                        Some(to) => self.go_to(&to, self.slot),
                        None => self.note = Some(limit()),
                    }
                }
            }
            KeyCode::Char('J') | KeyCode::Char('K') => {
                if let Some(p) = &path {
                    let by = if key.code == KeyCode::Char('J') {
                        1
                    } else {
                        -1
                    };
                    if let Some(to) = self.b.shift(p, by) {
                        self.go_to(&to, self.slot);
                    }
                }
            }
            KeyCode::Char('>') => {
                if let Some(p) = &path {
                    self.into(p, true);
                }
            }
            KeyCode::Char('v') => {
                if let Some(p) = &path {
                    self.into(p, false);
                }
            }
            KeyCode::Char('<') => {
                if let Some(p) = &path {
                    match self.b.move_out(p) {
                        Some(to) => self.go_to(&to, self.slot),
                        None => self.note = Some("The row is not in a group".into()),
                    }
                }
            }
            KeyCode::Char('d') | KeyCode::Delete => {
                if let Some(p) = &path {
                    let rows = match self.b.node(p) {
                        Some(Node::Group(g)) => g.rows.len(),
                        _ => 0,
                    };
                    if rows > 0 && confirm.as_ref() != Some(p) {
                        self.confirm = Some(p.clone());
                        self.note = Some(format!(
                            "d again removes the group and its {rows} row{}",
                            if rows == 1 { "" } else { "s" }
                        ));
                    } else {
                        self.b.remove(p);
                        self.row = self.row.min(self.entries().len() - 1);
                    }
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => match entry {
                Entry::Add => self.add(false),
                Entry::Apply if key.code == KeyCode::Enter => return Built::Applied(self.cel()),
                Entry::Apply => {}
                _ => self.open_cell(),
            },
            _ => {}
        }
        self.fit_slot();
        Built::Open
    }

    /// `>` the row into the group just above it (as its last row), `v` into the one just
    /// below (as its first); a note when there is none or it would go too deep.
    fn into(&mut self, p: &[usize], above: bool) {
        let (&i, up) = p.split_last().expect("a row's path");
        let beside = if above { i.checked_sub(1) } else { Some(i + 1) };
        let group = beside
            .and_then(|s| self.b.node(&[up, &[s]].concat()))
            .is_some_and(|n| matches!(n, Node::Group(_)));
        match self.b.move_into(p, above) {
            Some(to) => self.go_to(&to, self.slot),
            None if group => self.note = Some(limit()),
            None if above => self.note = Some("No group just above this row".into()),
            None => self.note = Some("No group just below this row".into()),
        }
    }

    /// `+` a condition, `g` a group with one: after the row in its group, at the end of
    /// a group on its header (the root on the other lines).
    fn add(&mut self, group: bool) {
        let (at, index) = match self.entry() {
            Entry::Row(p) if matches!(self.b.node(&p), Some(Node::Group(_))) => {
                let n = self.b.group(&p).map_or(0, |g| g.rows.len());
                (p, n)
            }
            Entry::Row(p) => {
                let (&i, up) = p.split_last().expect("a row's path");
                (up.to_vec(), i + 1)
            }
            _ => (Vec::new(), self.b.root.rows.len()),
        };
        let c = Node::cond(fresh(&self.catalog));
        let to = if group {
            if at.len() + 2 > MAX_DEPTH {
                self.note = Some(limit());
                return;
            }
            let g = qb::Group::default();
            self.b
                .insert(&at, index, Node::Group(g))
                .and_then(|p| self.b.insert(&p, 0, c))
        } else {
            self.b.insert(&at, index, c)
        };
        if let Some(to) = to {
            self.go_to(&to, Slot::Field);
        }
    }
}

fn limit() -> String {
    format!("Groups go {MAX_DEPTH} levels deep at most")
}

/// The section headers of the field picker: the option each comes before.
fn section_headers(catalog: &Catalog) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut last: Option<Section> = None;
    for (i, f) in catalog.fields.iter().enumerate() {
        if last != Some(f.section) {
            out.push((i, f.section.label().to_string()));
            last = Some(f.section);
        }
    }
    out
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

/// The guides before the row at `path`: `│ ` where an enclosing group goes on, `├ ` or
/// `└ ` before the row itself.
fn guides(b: &Builder, path: &[usize]) -> String {
    let mut out = String::new();
    for d in 1..path.len() {
        let up = &path[..d];
        let (&i, g) = up.split_last().expect("not empty");
        let more = b.group(g).is_some_and(|g| i + 1 < g.rows.len());
        out.push_str(if more { "│ " } else { "  " });
    }
    let (&i, up) = path.split_last().expect("a row");
    let last = b.group(up).is_none_or(|g| i + 1 >= g.rows.len());
    out.push_str(if last { "└ " } else { "├ " });
    out
}

/// The precedence bracket before the row at `path`: `┌` `│` `└` for the rows of one
/// and-run in a group that mixes and with or.
fn bracket(b: &Builder, path: &[usize]) -> &'static str {
    let (&i, up) = path.split_last().expect("a row");
    let Some(g) = b.group(up) else { return " " };
    if g.joiner().is_some() {
        return " ";
    }
    match g.runs().into_iter().find(|r| r.contains(&i)) {
        Some(r) if r.len() > 1 && i == r.start => "┌",
        Some(r) if r.len() > 1 && i + 1 == r.end => "└",
        Some(r) if r.len() > 1 => "│",
        _ => " ",
    }
}

/// The builder popup.
pub fn draw(f: &mut Frame, area: Rect, b: &BuilderPopup) {
    // Narrow terminals give the rows all the room there is.
    let width = if area.width < 100 {
        area.width.saturating_sub(2)
    } else {
        (area.width * 4 / 5).clamp(50, 120)
    };
    let inner_w = width.saturating_sub(2) as usize;
    let faint = Style::new().fg(Color::DarkGray);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let rev = Style::new().add_modifier(Modifier::REVERSED);
    let yellow = Style::new().fg(Color::Yellow);
    let entries = b.entries();
    let mut lines = Vec::new();
    if b.by_hand {
        lines.push(Line::styled(
            "The search box holds a query written by hand: applying replaces it.",
            yellow,
        ));
    }
    if let Some(r) = &b.rewrite {
        lines.push(Line::from(vec![
            Span::styled("Applying rewrites it as: ", yellow),
            Span::raw(r.clone()),
        ]));
    }
    let here_mark =
        |here: bool| Span::styled(if here { "▶ " } else { "  " }, Style::new().fg(ACCENT));
    for (k, e) in entries.iter().enumerate() {
        let here = k == b.row;
        let cell_style = |s: Slot, base: Style| if here && b.slot == s { rev } else { base };
        match e {
            Entry::Root => {
                let q = b.b.root.quantifier();
                lines.push(Line::from(vec![
                    here_mark(here),
                    Span::styled(format!("[{}]", q.label()), cell_style(Slot::Quant, bold)),
                    Span::raw(" the following"),
                    Span::styled("  (Tab changes)", faint),
                ]));
            }
            Entry::Row(p) => {
                let mut spans = vec![
                    here_mark(here),
                    Span::styled(guides(&b.b, p), faint),
                    Span::styled(bracket(&b.b, p), Style::new().fg(ACCENT)),
                    Span::raw(" "),
                ];
                let first = p.last() == Some(&0);
                let joiner =
                    b.b.group(&p[..p.len() - 1])
                        .and_then(|g| g.rows.get(p[p.len() - 1]))
                        .map_or(Joiner::And, |r| r.joiner);
                spans.push(if first {
                    Span::styled("where ", faint)
                } else {
                    Span::styled(
                        format!("{:<5}", joiner.label()),
                        cell_style(Slot::Joiner, Style::new()),
                    )
                });
                if !first {
                    spans.push(Span::raw(" "));
                }
                let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
                match b.b.node(p) {
                    Some(Node::Group(g)) => {
                        spans.push(Span::styled(
                            format!("[{}]", g.quantifier().label()),
                            cell_style(Slot::Quant, bold),
                        ));
                        spans.push(Span::raw(" the following"));
                    }
                    Some(Node::Cond { cond: c, not }) => {
                        spans.push(Span::styled(
                            if *not { "not" } else { "   " },
                            cell_style(
                                Slot::Not,
                                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
                            ),
                        ));
                        spans.push(Span::raw(" "));
                        let slots = b.slots(e);
                        let texts: Vec<(Slot, String)> = (slots.iter())
                            .filter(|s| !matches!(s, Slot::Joiner | Slot::Not))
                            .map(|s| {
                                let t = match s {
                                    Slot::Field => b.catalog.label(&c.field).to_string(),
                                    Slot::Op => c.op.label().to_string(),
                                    Slot::Value if c.values.is_empty() => "(choose)".into(),
                                    Slot::Value => (c.values.iter())
                                        .map(|v| b.catalog.value_label(&c.field, v))
                                        .collect::<Vec<_>>()
                                        .join(", "),
                                    Slot::Link => match (&c.link, c.takes_link()) {
                                        (Some(l), _) => l.clone(),
                                        (None, Some(true)) => "(choose a link type)".into(),
                                        (None, _) => "any link type".into(),
                                    },
                                    _ => String::new(),
                                };
                                (*s, t)
                            })
                            .collect();
                        let room = inner_w.saturating_sub(used + 4);
                        let w = (room / texts.len().max(1)).saturating_sub(1).max(6);
                        let style = if qb::complete(c) {
                            Style::new()
                        } else {
                            yellow
                        };
                        for (s, t) in texts {
                            spans.push(Span::styled(cell(&t, w), cell_style(s, style)));
                            spans.push(Span::raw(" "));
                        }
                    }
                    None => {}
                }
                lines.push(Line::from(spans));
            }
            Entry::Add | Entry::Apply => {
                let label = if *e == Entry::Add {
                    "+ add a condition"
                } else {
                    "Apply"
                };
                lines.push(Line::from(vec![
                    here_mark(here),
                    Span::styled(label, if here { rev } else { Style::new().fg(ACCENT) }),
                ]));
            }
        }
    }
    lines.push(Line::default());
    let words = qb::describe(&b.catalog, &b.b);
    lines.push(Line::from(vec![
        Span::styled("finds: ", faint),
        Span::raw(if words.is_empty() {
            "every item (no whole condition yet)".to_string()
        } else {
            words
        }),
    ]));
    let cel = b.cel();
    lines.push(Line::from(vec![
        Span::styled("query: ", faint),
        Span::raw(if cel.is_empty() {
            "(no whole condition yet)".to_string()
        } else {
            cel
        }),
    ]));
    if let Some(n) = &b.note {
        lines.push(Line::styled(n.clone(), yellow));
    }
    lines.push(Line::default());
    lines.push(Line::styled(
        "↑↓ ←→ move  Enter change  + add  g group  w wrap  n not  J K move  > v into the group above / below  < out  d delete  Tab all/any/none  Esc cancel",
        faint,
    ));
    // Each line's rows once wrapped.
    let tall: u16 = lines
        .iter()
        .map(|l| (l.width().max(1).div_ceil(inner_w.max(1))) as u16)
        .sum::<u16>()
        + 2;
    let r = super::ui::popup(area, width, tall.min(area.height));
    f.render_widget(Clear, r);
    let outer = super::ui::block(" Build a query ", true);
    let inner = outer.inner(r);
    f.render_widget(outer, r);
    // The line the keys are on stays in view.
    let before: usize = (b.by_hand as usize) + (b.rewrite.is_some() as usize) + b.row;
    let scroll = before.saturating_sub(inner.height.saturating_sub(6) as usize) as u16;
    f.render_widget(
        Paragraph::new(lines)
            .wrap(ratatui::widgets::Wrap { trim: false })
            .scroll((scroll, 0)),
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
