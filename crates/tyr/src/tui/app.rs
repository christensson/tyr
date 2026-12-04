//! TUI state and key handling, free of terminal I/O so it can be tested.

use std::path::PathBuf;

use anyhow::Result;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use std::collections::HashSet;

use super::fuzzy;
use super::tree::Tree;
use tyr_core::api::create::CreateArgs;
use tyr_core::api::link::LinkArgs;
use tyr_core::api::scope::Scope;
use tyr_core::api::{Workspace, create, link};
use tyr_core::graph::item_key;
use tyr_core::model::{Direction, FieldKind};
use tyr_core::query::Query;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Up,
    Down,
}

/// Which pane arrow keys act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The tree of all items.
    Tree,
    /// The upstream and downstream lists (which one: [`App::active`]).
    Lists,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    /// Navigation on top, text below.
    Horizontal,
    /// Navigation left, text right.
    Vertical,
}

/// A neighbour of the focused item.
#[derive(Debug, Clone)]
pub struct Entry {
    pub item: usize,
    pub link: String,
    /// True if the link is written on the focused item.
    pub outgoing: bool,
}

/// One choice in a picker.
#[derive(Debug, Clone)]
pub struct Opt {
    pub label: String,
    /// Text searched by the fuzzy filter.
    pub search: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct Picker {
    pub title: String,
    pub input: String,
    pub options: Vec<Opt>,
    /// Indices into `options`, best match first.
    pub filtered: Vec<usize>,
    pub selected: usize,
}

impl Picker {
    pub fn new(title: impl Into<String>, options: Vec<Opt>) -> Picker {
        let mut p = Picker {
            title: title.into(),
            input: String::new(),
            filtered: Vec::new(),
            options,
            selected: 0,
        };
        p.refilter();
        p
    }

    pub fn refilter(&mut self) {
        let mut scored: Vec<(i64, usize)> = self
            .options
            .iter()
            .enumerate()
            .filter_map(|(i, o)| fuzzy::score(&self.input, &o.search).map(|s| (s, i)))
            .collect();
        // Stable: equal scores keep option order.
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.filtered = scored.into_iter().map(|(_, i)| i).collect();
        self.selected = 0;
    }

    pub fn current(&self) -> Option<&Opt> {
        self.filtered.get(self.selected).map(|&i| &self.options[i])
    }
}

#[derive(Debug, Clone)]
pub struct Input {
    pub title: String,
    pub hint: String,
    pub value: String,
}

#[derive(Debug, Clone)]
pub enum Prompt {
    Pick(Picker),
    Input(Input),
}

/// What a multi-step dialog builds.
#[derive(Debug, Clone)]
pub enum WizardKind {
    /// Add a link from the focused item.
    Link,
    /// New item downstream of the focused item.
    Child,
    /// New item of the same type after the focused item.
    Sibling,
}

#[derive(Debug, Clone)]
pub struct Wizard {
    pub kind: WizardKind,
    /// Id of the item the wizard started from.
    pub origin: String,
    pub answers: Vec<String>,
    pub prompt: Prompt,
}

/// The prompt for the tree filter: a CEL query, as in `tyr list`.
#[derive(Debug, Clone, Default)]
pub struct FilterPrompt {
    pub value: String,
    /// Why the last query was refused; the prompt stays open with it.
    pub error: Option<String>,
    /// Position in the query history while browsing it with ↑↓.
    pub recall: Option<usize>,
}

#[derive(Debug, Clone)]
pub enum Mode {
    Browse,
    Search(Picker),
    Wizard(Wizard),
    Filter(FilterPrompt),
    Help,
}

/// Something the event loop must do outside the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    None,
    Quit,
    /// Open the file in an editor at the line and column, then rescan.
    Edit(PathBuf, usize, usize),
}

pub struct App {
    pub ws: Workspace,
    pub focus: Option<usize>,
    pub history: Vec<String>,
    pub up: Vec<Entry>,
    pub down: Vec<Entry>,
    pub active: Side,
    pub sel_up: usize,
    pub sel_down: usize,
    pub split: Split,
    pub mode: Mode,
    pub status: String,
    pub scroll: u16,
    pub tree: Tree,
    pub pane: Pane,
    /// Show item text through a visualization (Markdown) instead of as plain text.
    pub rendered: bool,
    /// The CEL query the tree is filtered by.
    pub filter: Option<String>,
    /// The paths the tree is limited to (`tyr tui PATH…`).
    pub scope: Scope,
    /// Queries used in this session, oldest first.
    pub filter_history: Vec<String>,
}

/// The neighbours of item `i` in one direction, sorted by link type, file and line.
pub fn neighbours(ws: &Workspace, i: usize, dir: Direction) -> Vec<Entry> {
    let items = &ws.project().items;
    let g = ws.graph();
    let mut v: Vec<Entry> = g
        .neighbours(ws.project(), i, dir)
        .into_iter()
        .map(|e| Entry {
            item: e.other,
            link: g.link_type(items, i, &e).to_string(),
            outgoing: e.outgoing,
        })
        .collect();
    v.sort_by(|a, b| {
        (&a.link, &items[a.item].file, items[a.item].line).cmp(&(
            &b.link,
            &items[b.item].file,
            items[b.item].line,
        ))
    });
    v
}

impl App {
    pub fn new(ws: Workspace, start: Option<&str>) -> Result<App> {
        let focus = match start {
            Some(r) => Some(ws.resolve(r)?),
            None => (!ws.project().items.is_empty()).then_some(0),
        };
        let mut app = App {
            ws,
            focus: None,
            history: Vec::new(),
            up: Vec::new(),
            down: Vec::new(),
            active: Side::Down,
            sel_up: 0,
            sel_down: 0,
            split: Split::Horizontal,
            mode: Mode::Browse,
            status: String::new(),
            scroll: 0,
            tree: Tree::new(),
            pane: Pane::Lists,
            rendered: true,
            filter: None,
            scope: Scope::all(),
            filter_history: Vec::new(),
        };
        app.tree.rebuild(&app.ws);
        if let Some(f) = focus {
            app.set_focus(f, false);
        }
        if app.focus.is_none() {
            app.status = "no items yet: press c to create one".into();
        } else if start.is_none() {
            app.status = "press / to search, ? for help".into();
        }
        Ok(app)
    }

    fn neighbours(&self, i: usize, dir: Direction) -> Vec<Entry> {
        let mut v = neighbours(&self.ws, i, dir);
        if !self.tree.show_obsolete {
            v.retain(|e| !self.ws.item(e.item).obsolete);
        }
        v
    }

    /// Show or hide obsolete items in the tree, the link panes and the pickers.
    pub fn toggle_obsolete(&mut self) {
        let on = !self.tree.show_obsolete;
        self.tree.set_show_obsolete(&self.ws, on);
        if let Some(i) = self.focus {
            self.focus_only(i, false);
        }
        self.status = if on {
            "showing obsolete items (o to hide)".into()
        } else {
            "obsolete items hidden (o to show)".into()
        };
    }

    /// Focus item `i`, and show it in the tree.
    pub fn set_focus(&mut self, i: usize, record: bool) {
        self.focus_only(i, record);
        if self.tree.visible {
            self.tree.reveal(&self.ws, i);
        }
    }

    /// Focus item `i` without moving the tree's selection (the tree itself asks).
    fn focus_only(&mut self, i: usize, record: bool) {
        if record && let Some(f) = self.focus {
            if f == i {
                return;
            }
            self.history.push(self.ws.item(f).id.clone());
        }
        self.focus = Some(i);
        self.up = self.neighbours(i, Direction::Up);
        self.down = self.neighbours(i, Direction::Down);
        self.sel_up = 0;
        self.sel_down = 0;
        self.scroll = 0;
        if self.up.is_empty() && !self.down.is_empty() {
            self.active = Side::Down;
        } else if self.down.is_empty() && !self.up.is_empty() {
            self.active = Side::Up;
        }
    }

    fn focus_id(&mut self, id: &str, record: bool) {
        if let Some(&i) = self.ws.graph().by_id.get(id) {
            self.set_focus(i, record);
        }
    }

    pub fn focused_id(&self) -> Option<String> {
        self.focus.map(|f| self.ws.item(f).id.clone())
    }

    /// Rescan the project and keep the focus on the same item when it still exists.
    pub fn reload(&mut self) -> Result<()> {
        let keep = self.focused_id();
        self.ws.refresh()?;
        self.focus = None;
        // Item indices changed: run the filter again.
        if let Err(e) = self.refilter() {
            self.filter = None;
            self.tree.set_filter(&self.ws, None);
            self.status = format!("filter removed: {e}");
        }
        self.tree.rebuild(&self.ws);
        match keep.and_then(|id| self.ws.graph().by_id.get(&id).copied()) {
            Some(i) => self.set_focus(i, false),
            None => {
                self.up.clear();
                self.down.clear();
                if !self.ws.project().items.is_empty() {
                    self.set_focus(0, false);
                }
            }
        }
        Ok(())
    }

    fn list_mut(&mut self) -> (&Vec<Entry>, &mut usize) {
        match self.active {
            Side::Up => (&self.up, &mut self.sel_up),
            Side::Down => (&self.down, &mut self.sel_down),
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            return Action::Quit;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Browse);
        match mode {
            Mode::Browse => self.browse_key(key),
            Mode::Help => Action::None, // any key closes help
            Mode::Search(mut p) => {
                match key.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(o) = p.current() {
                            let id = o.value.clone();
                            self.focus_id(&id, true);
                        }
                    }
                    _ => {
                        picker_key(&mut p, key);
                        self.mode = Mode::Search(p);
                    }
                }
                Action::None
            }
            Mode::Filter(fp) => {
                self.filter_key(fp, key);
                Action::None
            }
            Mode::Wizard(mut w) => {
                match key.code {
                    KeyCode::Esc => self.status = "cancelled".into(),
                    KeyCode::Enter => {
                        let answer = match &w.prompt {
                            Prompt::Pick(p) => p.current().map(|o| o.value.clone()),
                            Prompt::Input(i) => Some(i.value.trim().to_string()),
                        };
                        match answer {
                            Some(a) => {
                                w.answers.push(a);
                                self.advance(w);
                            }
                            None => self.mode = Mode::Wizard(w),
                        }
                    }
                    _ => {
                        match &mut w.prompt {
                            Prompt::Pick(p) => picker_key(p, key),
                            Prompt::Input(i) => input_key(&mut i.value, key),
                        }
                        self.mode = Mode::Wizard(w);
                    }
                }
                Action::None
            }
        }
    }

    fn browse_key(&mut self, key: KeyEvent) -> Action {
        self.status.clear();
        if self.pane == Pane::Tree && self.tree.visible && self.tree_key(key) {
            return Action::None;
        }
        match key.code {
            KeyCode::Char('q') => return Action::Quit,
            KeyCode::Char('?') => self.mode = Mode::Help,
            KeyCode::Up | KeyCode::Char('k') => {
                let (_, sel) = self.list_mut();
                *sel = sel.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let (list, sel) = self.list_mut();
                let len = list.len();
                if *sel + 1 < len {
                    *sel += 1;
                }
            }
            KeyCode::Tab => self.next_pane(true),
            KeyCode::BackTab => self.next_pane(false),
            KeyCode::Char('t') => self.toggle_tree(),
            KeyCode::Char('v') => {
                self.rendered = !self.rendered;
                self.status = if self.rendered {
                    "text: rendered"
                } else {
                    "text: plain"
                }
                .into();
            }
            KeyCode::Left | KeyCode::Char('h') => self.walk(Side::Up),
            KeyCode::Right | KeyCode::Char('l') => self.walk(Side::Down),
            KeyCode::Enter => self.walk(self.active),
            KeyCode::Backspace => match self.history.pop() {
                Some(id) => self.focus_id(&id, false),
                None => self.status = "no earlier item".into(),
            },
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::Char('s') => {
                self.split = match self.split {
                    Split::Horizontal => Split::Vertical,
                    Split::Vertical => Split::Horizontal,
                }
            }
            KeyCode::Char('/') => self.mode = Mode::Search(self.item_picker("Search", None)),
            KeyCode::Char('f') => {
                self.mode = Mode::Filter(FilterPrompt {
                    value: self.filter.clone().unwrap_or_default(),
                    ..FilterPrompt::default()
                })
            }
            KeyCode::Char('o') => self.toggle_obsolete(),
            KeyCode::Char('F') => {
                if self.filter.is_some() {
                    self.clear_filter();
                } else {
                    self.status = "no filter to clear".into();
                }
            }
            KeyCode::Char('r') => match self.reload() {
                Ok(()) => {
                    self.status = format!("rescanned: {} items", self.ws.project().items.len())
                }
                Err(e) => self.status = format!("rescan failed: {e:#}"),
            },
            KeyCode::Char('e') => {
                if let Some(f) = self.focus {
                    let it = self.ws.item(f);
                    return Action::Edit(it.path.clone(), it.line, it.col);
                }
            }
            KeyCode::Char('a') => self.start(WizardKind::Link),
            KeyCode::Char('c') => self.start(WizardKind::Child),
            KeyCode::Char('n') => self.start(WizardKind::Sibling),
            _ => {}
        }
        Action::None
    }

    /// Keys of the tree pane. Returns false for keys the tree does not use, which then
    /// work as everywhere else.
    fn tree_key(&mut self, key: KeyEvent) -> bool {
        let ws = &self.ws;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => self.tree.up(1),
            KeyCode::Down | KeyCode::Char('j') => self.tree.down(1),
            KeyCode::Home | KeyCode::Char('g') => self.tree.first(),
            KeyCode::End | KeyCode::Char('G') => self.tree.last(),
            KeyCode::Right | KeyCode::Char('l') => self.tree.right(ws),
            KeyCode::Left | KeyCode::Char('h') => self.tree.left(ws),
            KeyCode::Enter | KeyCode::Char(' ') => self.tree.toggle(ws),
            KeyCode::Char('m') => {
                self.tree.switch_mode(ws, self.focus);
                self.status = format!("tree by {}", self.tree.mode.label());
            }
            _ => return false,
        }
        // The rest of the screen follows the tree's selection.
        if let Some(i) = self.tree.selected().and_then(|r| r.item())
            && self.focus != Some(i)
        {
            self.focus_only(i, false);
        }
        true
    }

    /// Keys of the filter prompt.
    fn filter_key(&mut self, mut fp: FilterPrompt, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => return,
            KeyCode::Enter => {
                let q = fp.value.trim().to_string();
                if q.is_empty() {
                    if self.filter.is_some() {
                        self.clear_filter();
                    }
                    return;
                }
                match self.apply_filter(&q) {
                    Ok(()) => return,
                    // The parser's message spans lines (source and caret): its first line
                    // says enough in a one-line prompt.
                    Err(e) => {
                        let first = e.lines().next().unwrap_or_default();
                        fp.error = Some(first.replace("ERROR: <input>:", "at ").trim().to_string());
                    }
                }
            }
            KeyCode::Up | KeyCode::Down if !self.filter_history.is_empty() => {
                let n = self.filter_history.len();
                let pos = match (fp.recall, key.code) {
                    (None, KeyCode::Up) => Some(n - 1),
                    (None, _) => None,
                    (Some(p), KeyCode::Up) => Some(p.saturating_sub(1)),
                    (Some(p), _) => (p + 1 < n).then_some(p + 1),
                };
                fp.recall = pos;
                fp.value = pos
                    .map(|p| self.filter_history[p].clone())
                    .unwrap_or_default();
                fp.error = None;
            }
            _ => {
                input_key(&mut fp.value, key);
                fp.error = None;
            }
        }
        self.mode = Mode::Filter(fp);
    }

    /// The items the scope and the filter let through, or `None` when neither is set.
    fn filter_matches(&self) -> std::result::Result<Option<HashSet<usize>>, String> {
        if self.filter.is_none() && self.scope.is_all() {
            return Ok(None);
        }
        let p = self.ws.project();
        let mut found: Vec<usize> = (0..p.items.len())
            .filter(|&i| self.scope.contains(&p.items[i].file))
            .collect();
        if let Some(q) = &self.filter {
            found = Query::compile(q)
                .and_then(|q| q.filter(p, self.ws.graph(), &found))
                .map_err(|e| e.message)?;
        }
        Ok(Some(found.into_iter().collect()))
    }

    /// Limit the tree to `paths` (relative to the workspace's directory).
    pub fn set_scope(&mut self, paths: &[String]) -> Result<()> {
        self.scope = Scope::resolve(&self.ws, paths)?;
        self.refilter().map_err(|e| anyhow::anyhow!(e))?;
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, false);
        }
        Ok(())
    }

    /// Recompute the tree's filter from the app's settings.
    fn refilter(&mut self) -> std::result::Result<(), String> {
        let m = self.filter_matches()?;
        self.tree.set_filter(&self.ws, m);
        Ok(())
    }

    /// Filter the tree by the CEL query `q`. On error nothing changes.
    pub fn apply_filter(&mut self, q: &str) -> std::result::Result<(), String> {
        let old = self.filter.replace(q.to_string());
        if let Err(e) = self.refilter() {
            self.filter = old;
            return Err(e);
        }
        self.filter_history.retain(|h| h != q);
        self.filter_history.push(q.to_string());
        if !self.tree.visible {
            self.tree.visible = true;
        }
        self.pane = Pane::Tree;
        let n = self.tree.match_count().unwrap_or(0);
        self.status = match n {
            0 => "no items match the filter".into(),
            1 => "1 item matches".into(),
            n => format!("{n} items match"),
        };
        if let Some(i) = self.tree.selected().and_then(|r| r.item()) {
            self.focus_only(i, true);
        }
        Ok(())
    }

    fn clear_filter(&mut self) {
        self.filter = None;
        // The scope, if any, stays.
        let _ = self.refilter();
        if let Some(f) = self.focus {
            self.tree.reveal(&self.ws, f);
        }
        self.status = "filter cleared".into();
    }

    /// Show or hide the tree; showing it moves the keys there.
    fn toggle_tree(&mut self) {
        self.tree.visible = !self.tree.visible;
        if self.tree.visible {
            self.pane = Pane::Tree;
            self.tree.rebuild(&self.ws);
            if let Some(f) = self.focus {
                self.tree.reveal(&self.ws, f);
            }
        } else {
            self.pane = Pane::Lists;
        }
    }

    /// `Tab`: tree → upstream → downstream → tree (`Shift+Tab` goes back). Without the tree,
    /// it switches between the two lists.
    fn next_pane(&mut self, forward: bool) {
        let order = [
            (Pane::Tree, Side::Up),
            (Pane::Lists, Side::Up),
            (Pane::Lists, Side::Down),
        ];
        let at = match (self.pane, self.active) {
            (Pane::Tree, _) => 0,
            (Pane::Lists, Side::Up) => 1,
            (Pane::Lists, Side::Down) => 2,
        };
        let mut next = at;
        loop {
            next = if forward {
                (next + 1) % 3
            } else {
                (next + 2) % 3
            };
            if order[next].0 == Pane::Lists || self.tree.visible {
                break;
            }
        }
        self.pane = order[next].0;
        if self.pane == Pane::Lists {
            self.active = order[next].1;
        }
    }

    /// Focus the selected item of one side's list.
    fn walk(&mut self, side: Side) {
        let (list, sel) = match side {
            Side::Up => (&self.up, self.sel_up),
            Side::Down => (&self.down, self.sel_down),
        };
        let Some(e) = list.get(sel) else {
            self.status = format!(
                "nothing {}stream",
                if side == Side::Up { "up" } else { "down" }
            );
            return;
        };
        let target = e.item;
        let from = self.focus;
        self.set_focus(target, true);
        // Select where we came from on the other side, so the opposite key walks back.
        self.active = side;
        if let Some(from) = from {
            match side {
                Side::Up => {
                    if let Some(p) = self.down.iter().position(|e| e.item == from) {
                        self.sel_down = p;
                    }
                }
                Side::Down => {
                    if let Some(p) = self.up.iter().position(|e| e.item == from) {
                        self.sel_up = p;
                    }
                }
            }
        }
    }

    /// Picker over items, optionally limited to some.
    pub fn item_picker(&self, title: &str, only: Option<&[usize]>) -> Picker {
        let p = &self.ws.project();
        let all: Vec<usize> = (0..p.items.len()).collect();
        let options = only
            .unwrap_or(&all)
            .iter()
            .filter(|&&i| {
                !p.items[i].id.is_empty() && (self.tree.show_obsolete || !p.items[i].obsolete)
            })
            .map(|&i| {
                let it = &p.items[i];
                let key = item_key(p, it).unwrap_or_default();
                Opt {
                    label: format!(
                        "{}{}  {}  {}",
                        if key.is_empty() {
                            String::new()
                        } else {
                            format!("{key}  ")
                        },
                        it.short_id(),
                        it.item_type,
                        it.title
                    ),
                    search: format!(
                        "{key} {} {} {} {}",
                        it.title,
                        it.item_type,
                        it.short_id(),
                        it.data
                    ),
                    value: it.id.clone(),
                }
            })
            .collect();
        Picker::new(title, options)
    }

    // -----------------------------------------------------------------------------------------
    // Wizards

    fn start(&mut self, kind: WizardKind) {
        let origin = self.focused_id().unwrap_or_default();
        if origin.is_empty() && !matches!(kind, WizardKind::Child) {
            self.status = "no item in focus".into();
            return;
        }
        let w = Wizard {
            kind,
            origin,
            answers: Vec::new(),
            prompt: Prompt::Input(Input {
                title: String::new(),
                hint: String::new(),
                value: String::new(),
            }),
        };
        self.advance(w);
    }

    fn origin(&self, w: &Wizard) -> Option<usize> {
        self.ws.graph().by_id.get(&w.origin).copied()
    }

    /// Ask the next question, or run the wizard when all answers are in.
    fn advance(&mut self, mut w: Wizard) {
        match self.next_prompt(&w) {
            Ok(Some(p)) => {
                w.prompt = p;
                self.mode = Mode::Wizard(w);
            }
            Ok(None) => match self.finish(&w) {
                Ok(msg) => self.status = msg,
                Err(e) => self.status = format!("error: {e:#}"),
            },
            Err(e) => self.status = format!("error: {e:#}"),
        }
    }

    fn next_prompt(&self, w: &Wizard) -> Result<Option<Prompt>> {
        let model = &self.ws.project().model;
        let items = &self.ws.project().items;
        let a = &w.answers;
        match w.kind {
            WizardKind::Link => {
                let from = self
                    .origin(w)
                    .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                let ft = &items[from].item_type;
                match a.len() {
                    0 => {
                        let targets: Vec<usize> = (0..items.len())
                            .filter(|&t| {
                                t != from
                                    && !model.links_between(ft, &items[t].item_type).is_empty()
                            })
                            .collect();
                        if targets.is_empty() {
                            anyhow::bail!("the model allows no links from {ft}");
                        }
                        Ok(Some(Prompt::Pick(
                            self.item_picker("Link to", Some(&targets)),
                        )))
                    }
                    1 => {
                        let to = self.ws.resolve(&a[0])?;
                        let allowed = model.links_between(ft, &items[to].item_type);
                        if allowed.len() == 1 {
                            return Ok(None);
                        }
                        let default = model.default_link(ft, &items[to].item_type).ok();
                        let mut names: Vec<&str> = allowed.clone();
                        names.sort_by_key(|n| Some(n.to_string()) != default);
                        Ok(Some(Prompt::Pick(Picker::new(
                            "Link type",
                            names
                                .iter()
                                .map(|n| Opt {
                                    label: n.to_string(),
                                    search: n.to_string(),
                                    value: n.to_string(),
                                })
                                .collect(),
                        ))))
                    }
                    _ => Ok(None),
                }
            }
            WizardKind::Child | WizardKind::Sibling => {
                // answers: [choice, file, title, field values...] for Child,
                //          [title, field values...] for Sibling.
                let (item_type, base) = match w.kind {
                    WizardKind::Sibling => {
                        let o = self
                            .origin(w)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        (items[o].item_type.clone(), 0)
                    }
                    _ => {
                        if a.is_empty() {
                            let choices = self.child_choices(w);
                            if choices.is_empty() {
                                anyhow::bail!("the model allows no item type to link to this one");
                            }
                            return Ok(Some(Prompt::Pick(Picker::new(
                                "New item: type and link",
                                choices,
                            ))));
                        }
                        let ty = a[0].split('\t').next().unwrap_or("").to_string();
                        if a.len() == 1 {
                            return Ok(Some(Prompt::Input(Input {
                                title: "File".into(),
                                hint: format!("relative to {}", model.root.display()),
                                value: self.suggest_file(w, &ty),
                            })));
                        }
                        (ty, 2)
                    }
                };
                let def = model
                    .item_type(&item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type {item_type}"))?;
                if a.len() == base {
                    return Ok(Some(Prompt::Input(Input {
                        title: "Title".into(),
                        hint: String::new(),
                        value: String::new(),
                    })));
                }
                let required: Vec<_> = def.fields.iter().filter(|f| f.required).collect();
                let k = a.len() - base - 1;
                if let Some(f) = required.get(k) {
                    return Ok(Some(match &f.kind {
                        FieldKind::Enum(values) => Prompt::Pick(Picker::new(
                            format!("{} ({})", f.name, def.name),
                            values
                                .iter()
                                .map(|v| Opt {
                                    label: v.clone(),
                                    search: v.clone(),
                                    value: v.clone(),
                                })
                                .collect(),
                        )),
                        FieldKind::Bool => Prompt::Pick(Picker::new(
                            format!("{} ({})", f.name, def.name),
                            ["true", "false"]
                                .iter()
                                .map(|v| Opt {
                                    label: v.to_string(),
                                    search: v.to_string(),
                                    value: v.to_string(),
                                })
                                .collect(),
                        )),
                        kind => Prompt::Input(Input {
                            title: format!("{} ({})", f.name, def.name),
                            hint: kind.describe(),
                            // A unique key: the next free one after the sibling's prefix,
                            // else after the prefix most items of the type use.
                            value: if f.unique {
                                let like = match w.kind {
                                    WizardKind::Sibling => self.origin(w),
                                    _ => None,
                                };
                                create::suggest_key(self.ws.project(), &def.name, &f.name, like)
                                    .unwrap_or_default()
                            } else {
                                String::new()
                            },
                        }),
                    }));
                }
                Ok(None)
            }
        }
    }

    /// Options for a new child: (item type, link, which side writes the link).
    /// Value: "type\tlink\tup" (new item links to the focused one) or "type\tlink\tdown"
    /// (the focused item links to the new one).
    fn child_choices(&self, w: &Wizard) -> Vec<Opt> {
        let model = &self.ws.project().model;
        let mut out = Vec::new();
        let Some(o) = self.origin(w) else {
            // No focus (empty project): any type, no link.
            return model
                .items
                .iter()
                .map(|t| Opt {
                    label: t.name.clone(),
                    search: t.name.clone(),
                    value: format!("{}\t\t", t.name),
                })
                .collect();
        };
        let ot = &self.ws.item(o).item_type;
        for rule in &model.links {
            match rule.direction {
                Direction::Up if rule.allows_to(ot) => {
                    for t in &model.items {
                        if rule.allows_from(&t.name) && !rule.from.is_empty() {
                            out.push(Opt {
                                label: format!("{}  —{}→  this", t.name, rule.name),
                                search: format!("{} {}", t.name, rule.name),
                                value: format!("{}\t{}\tup", t.name, rule.name),
                            });
                        }
                    }
                }
                Direction::Down if rule.allows_from(ot) => {
                    for t in &model.items {
                        if rule.allows_to(&t.name) && !rule.to.is_empty() {
                            out.push(Opt {
                                label: format!("{}  ←{}—  this", t.name, rule.name),
                                search: format!("{} {}", t.name, rule.name),
                                value: format!("{}\t{}\tdown", t.name, rule.name),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// File for a new child: next to the last existing child of that type, else the focused
    /// item's file if that type may live there.
    fn suggest_file(&self, w: &Wizard, ty: &str) -> String {
        let model = &self.ws.project().model;
        if let Some(c) = self
            .down
            .iter()
            .rev()
            .find(|e| self.ws.item(e.item).item_type == ty)
        {
            return self.ws.item(c.item).file.clone();
        }
        if let Some(o) = self.origin(w) {
            let it = self.ws.item(o);
            if model
                .item_type(ty)
                .is_some_and(|d| d.allows_file_type(&it.file_type) && d.allows_path(&it.file))
            {
                return it.file.clone();
            }
        }
        String::new()
    }

    fn finish(&mut self, w: &Wizard) -> Result<String> {
        let a = &w.answers;
        let model = &self.ws.project().model;
        match w.kind {
            WizardKind::Link => {
                let args = LinkArgs {
                    from: w.origin.clone(),
                    link_type: a.get(1).cloned(),
                    to: a[0].clone(),
                };
                let r = link::link(&self.ws, &args)?;
                self.reload()?;
                Ok(format!(
                    "{} {} {}",
                    if r.changed {
                        "linked"
                    } else {
                        "already linked:"
                    },
                    r.link_types.join(","),
                    r.to.key.unwrap_or(r.to.short_id)
                ))
            }
            WizardKind::Child | WizardKind::Sibling => {
                let mut args = CreateArgs::default();
                let mut link_down: Option<String> = None;
                let base;
                match w.kind {
                    WizardKind::Sibling => {
                        let o = self
                            .origin(w)
                            .ok_or_else(|| anyhow::anyhow!("item not found"))?;
                        let it = self.ws.item(o);
                        args.item_type = it.item_type.clone();
                        args.after = Some(it.id.clone());
                        // The sibling shares the focused item's upstream links.
                        for l in &it.links {
                            if let Some(&t) = self.ws.graph().by_id.get(&l.target)
                                && model.direction(
                                    &l.link_type,
                                    &it.item_type,
                                    &self.ws.item(t).item_type,
                                ) == Direction::Up
                            {
                                args.link.push(format!("{}={}", l.link_type, l.target));
                            }
                        }
                        base = 0;
                    }
                    _ => {
                        let mut parts = a[0].split('\t');
                        args.item_type = parts.next().unwrap_or("").to_string();
                        let lt = parts.next().unwrap_or("").to_string();
                        let side = parts.next().unwrap_or("");
                        if !lt.is_empty() {
                            if side == "up" {
                                args.link.push(format!("{lt}={}", w.origin));
                            } else {
                                link_down = Some(lt);
                            }
                        }
                        let file = a[1].trim();
                        if file.is_empty() {
                            anyhow::bail!("no file given");
                        }
                        let path = tyr_core::edit::project_path(
                            model,
                            &model.root,
                            std::path::Path::new(file),
                        )?;
                        // Next to the last child of this type when it is in the same file.
                        let last = self
                            .down
                            .iter()
                            .rev()
                            .map(|e| self.ws.item(e.item))
                            .find(|it| it.item_type == args.item_type && it.path == path);
                        match last {
                            Some(it) => args.after = Some(it.id.clone()),
                            None => args.file = Some(path),
                        }
                        base = 2;
                    }
                }
                let def = model
                    .item_type(&args.item_type)
                    .ok_or_else(|| anyhow::anyhow!("unknown type"))?;
                let title = a.get(base).cloned().unwrap_or_default();
                args.title = (!title.is_empty()).then_some(title);
                for (f, v) in def
                    .fields
                    .iter()
                    .filter(|f| f.required)
                    .zip(a.iter().skip(base + 1))
                {
                    args.field.push(format!("{}={v}", f.name));
                }
                let r = create::run(&self.ws, &args)?;
                if let Some(lt) = link_down {
                    self.ws.refresh()?;
                    link::link(
                        &self.ws,
                        &LinkArgs {
                            from: w.origin.clone(),
                            link_type: Some(lt),
                            to: r.id.clone(),
                        },
                    )?;
                }
                self.reload()?;
                self.focus_id(&r.id, true);
                Ok(format!(
                    "created {} in {}:{}",
                    tyr_core::scan::short_id(&r.id),
                    r.file.unwrap_or_default(),
                    r.line.unwrap_or(0)
                ))
            }
        }
    }
}

fn picker_key(p: &mut Picker, key: KeyEvent) {
    match key.code {
        KeyCode::Up => p.selected = p.selected.saturating_sub(1),
        KeyCode::Down => {
            if p.selected + 1 < p.filtered.len() {
                p.selected += 1;
            }
        }
        KeyCode::PageUp => p.selected = p.selected.saturating_sub(10),
        KeyCode::PageDown => p.selected = (p.selected + 10).min(p.filtered.len().saturating_sub(1)),
        _ => {
            let before = p.input.clone();
            input_key(&mut p.input, key);
            if p.input != before {
                p.refilter();
            }
        }
    }
}

fn input_key(value: &mut String, key: KeyEvent) {
    match key.code {
        KeyCode::Backspace => {
            value.pop();
        }
        KeyCode::Char('u') if key.modifiers.contains(KeyModifiers::CONTROL) => value.clear(),
        KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => value.push(c),
        _ => {}
    }
}
