//! Pinned items in the terminal UI (ADR 0032): `p` pins or unpins the focused item (or
//! the document of a file row, of any project), `'` lists the pins to go to one, and `/`
//! offers them first. The list is the user's, kept by the core ([`tyr_core::pins`]) and
//! written through its operations; another front end's change is found by a look at the
//! file when the files are looked at. With `--project`, the list is the opened project's,
//! whose workspace is kept open beside this one to name its pins.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use super::app::{Action, App, Mode, Opt, Perspective};
use tyr_core::api::pins::{Pin, PinArgs, PinResult, UnpinArgs};
use tyr_core::graph::ItemRef;

/// The pins as last read, and what is known of their file.
pub struct State {
    pub read: tyr_core::pins::Pins,
    watch: tyr_core::pins::Watch,
    /// The file's project root: the opened project's.
    root: std::path::PathBuf,
}

impl State {
    pub fn load(root: &std::path::Path) -> State {
        State {
            read: tyr_core::pins::read(root),
            watch: tyr_core::pins::Watch::new(root),
            root: root.to_path_buf(),
        }
    }
}

/// `ws`, opened as an external project of another (`--project`), with the opened
/// project's workspace beside it, whose list its pins are: opened once here and again when
/// the pins change ([`App::look_at_pins`]), not on every draw. Unchanged when it is not
/// one, or the opened project cannot be read (its own list then, with a note).
pub fn with_opened(ws: tyr_core::api::Workspace) -> tyr_core::api::Workspace {
    let Some(dir) = ws.home_dir().map(std::path::Path::to_path_buf) else {
        return ws;
    };
    let access = tyr_core::api::Access::ReadOnly;
    let opened = tyr_core::api::Workspace::open_in(&dir, access, ws.locations().clone());
    ws.with_home_workspace(opened.ok().map(std::sync::Arc::new))
}

/// The list open (`'`): the row selected.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub sel: usize,
}

/// What `p` pins or unpins: an item, or a document by its project (0 this one) and path.
enum Target {
    Item(ItemRef),
    Doc(usize, String),
}

impl App {
    /// The pins as they are in the workspace now, in the user's order.
    pub fn pinned(&self) -> Vec<Pin> {
        tyr_core::api::pins::describe(&self.ws, &self.pins.read.entries)
    }

    /// Whether the item `r` is pinned: by its id, unique across projects.
    pub fn is_pinned(&self, r: ItemRef) -> bool {
        let id = &self.ws.item_ref(r).id;
        !id.is_empty() && (self.pins.read.entries.iter()).any(|e| e.doc.is_none() && &e.id == id)
    }

    /// A look at the pins file (with the files, every 2 s): read again when another
    /// front end changed it, and the opened project read again to name them. Whether it
    /// changed.
    pub fn look_at_pins(&mut self) -> bool {
        if !self.pins.watch.changed() {
            return false;
        }
        if self.ws.home_workspace().is_some() {
            self.ws = with_opened(self.ws.clone());
        }
        self.pins.read = tyr_core::pins::read(&self.pins.root);
        if let Mode::Pins(v) = &mut self.mode {
            v.sel = v.sel.min(self.pins.read.entries.len().saturating_sub(1));
        }
        true
    }

    /// What `p` acts on: the document of a file row of the tree, else the focused item,
    /// else the document open in Document.
    fn pin_target(&self) -> Option<Target> {
        if let Some((k, path)) = self.tree_doc() {
            // Impact lists a document that is gone too.
            let w = self.ws.snapshot().world();
            w.member(k)?.project.doc(&path)?;
            return Some(Target::Doc(k, path));
        }
        if let Some(f) = self.focus {
            return Some(Target::Item(f));
        }
        let d = self
            .doc
            .as_ref()
            .filter(|_| self.perspective == Perspective::Document)?;
        Some(Target::Doc(d.project, d.doc.file.clone()))
    }

    /// The id of project `k` (0 this one: none), as pins name it.
    pub(super) fn project_id(&self, k: usize) -> Option<String> {
        let w = self.ws.snapshot().world();
        (k != 0).then(|| w.ids[k].unwrap_or("_").to_string())
    }

    /// Whether the document at `path` of project `k` is pinned.
    pub(super) fn doc_pinned(&self, k: usize, path: &str) -> bool {
        let project = self.project_id(k);
        (self.pinned().iter()).any(|p| p.doc && p.item.file == path && p.item.project == project)
    }

    /// `p` on a place of a request: pin it (an item, or a document), left where it is
    /// when pinned already.
    pub(super) fn pin_place(&mut self, reference: &str) {
        self.pin_write(reference, true, None);
    }

    /// `p`: pin the focused item, or unpin it when it is pinned.
    pub(super) fn toggle_pin(&mut self) {
        let Some(target) = self.pin_target() else {
            self.status = "nothing to pin here: focus an item, or a document's file row".into();
            return;
        };
        let (reference, pinned) = match target {
            Target::Item(r) => {
                let sum = self.ws.summary_ref(r);
                let pinned = self.is_pinned(r);
                match sum.project {
                    Some(p) => (format!("{p}:{}", sum.id), pinned),
                    None => (sum.id, pinned),
                }
            }
            Target::Doc(k, path) => {
                let pinned = self.doc_pinned(k, &path);
                match self.project_id(k) {
                    Some(p) => (format!("{p}:{path}"), pinned),
                    None => (path, pinned),
                }
            }
        };
        self.pin_write(&reference, !pinned, None);
    }

    /// Pin (`pin`) or unpin `reference` through the core's operation, at `at` (1 the
    /// first); the status says what changed, as `tyr pin` does.
    fn pin_write(&mut self, reference: &str, pin: bool, at: Option<usize>) {
        let items = vec![reference.to_string()];
        let r: tyr_core::Result<PinResult> = match pin {
            true => tyr_core::api::pins::pin(&self.ws, &PinArgs { items, at }),
            false => tyr_core::api::pins::unpin(&self.ws, &UnpinArgs { items, all: false }),
        };
        match r {
            Ok(r) => {
                // Seen before it is read: a write landing between the two is read now, or
                // found by the next look.
                self.pins.watch.seen();
                self.pins.read = tyr_core::pins::read(&self.pins.root);
                let n = self.pins.read.entries.len();
                let what = match (r.pinned.first(), r.unpinned.first()) {
                    (Some(p), _) if at.is_some() => format!("moved {p}"),
                    (Some(p), _) => format!("pinned {p}"),
                    (None, Some(u)) => format!("unpinned {u}"),
                    _ => match pin {
                        true => format!("already pinned {}", r.unchanged.join(", ")),
                        false => format!("not pinned: {}", r.unchanged.join(", ")),
                    },
                };
                self.status = match &r.list.note {
                    Some(note) => format!("{what} ({n} pinned): {note}"),
                    None => format!("{what} ({n} pinned)"),
                };
            }
            Err(e) => self.status = format!("error: {}", e.message),
        }
    }

    /// `'`: the pinned items, the focused one selected.
    pub(super) fn open_pins(&mut self) {
        self.look_at_pins();
        if self.pins.read.entries.is_empty() {
            self.status = match &self.pins.read.note {
                Some(note) => format!("no pinned items: {note}"),
                None => "no pinned items: p pins the focused item".into(),
            };
            return;
        }
        let id = self.focused_id();
        let sel = (self.pins.read.entries.iter())
            .position(|e| e.doc.is_none() && Some(&e.id) == id.as_ref())
            .unwrap_or(0);
        self.mode = Mode::Pins(View { sel });
    }

    /// A key in the list of pins.
    pub(super) fn pins_key(&mut self, mut v: View, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let pins = self.pinned();
        let n = pins.len();
        let last = n.saturating_sub(1);
        match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('\'') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') if !ctrl => v.sel = v.sel.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') if !ctrl => v.sel = (v.sel + 1).min(last),
            KeyCode::Char('p') if ctrl => v.sel = v.sel.saturating_sub(1),
            KeyCode::Char('n') if ctrl => v.sel = (v.sel + 1).min(last),
            KeyCode::Home | KeyCode::Char('g') => v.sel = 0,
            KeyCode::End | KeyCode::Char('G') => v.sel = last,
            KeyCode::Enter => {
                let Some(p) = pins.get(v.sel) else {
                    return Action::None;
                };
                return self.go_to_pin(p);
            }
            KeyCode::Char('p') | KeyCode::Delete => {
                if let Some(p) = pins.get(v.sel) {
                    self.pin_write(&pin_reference(p), false, None);
                    if self.pins.read.entries.is_empty() {
                        return Action::None;
                    }
                    v.sel = v.sel.min(self.pins.read.entries.len() - 1);
                }
            }
            // Move the selected pin down or up the list.
            KeyCode::Char('J') | KeyCode::Char('K') => {
                let down = key.code == KeyCode::Char('J');
                let to = match down {
                    true => (v.sel + 1).min(last),
                    false => v.sel.saturating_sub(1),
                };
                match pins.get(v.sel) {
                    Some(p) if to != v.sel && (p.gone || p.unavailable) => {
                        self.status = format!("{} cannot be moved: it is not here now", p.name());
                    }
                    Some(p) if to != v.sel => {
                        self.pin_write(&pin_reference(p), true, Some(to + 1));
                        v.sel = to;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.mode = Mode::Pins(v);
        Action::None
    }

    /// Enter on a pin: its item focused, or its document opened, as `/` goes there.
    pub(super) fn go_to_pin(&mut self, p: &Pin) -> Action {
        if p.gone || p.unavailable {
            let why = match p.gone {
                true => "is no longer in the project",
                false => "is in a project not available now",
            };
            self.status = format!("{} {why}: p unpins it", p.name());
            self.mode = Mode::Pins(View {
                sel: (self.pinned().iter()).position(|x| x == p).unwrap_or(0),
            });
            return Action::None;
        }
        if p.doc {
            let Some(project) = &p.item.project else {
                return self.open_document(&p.item.file.clone());
            };
            // Another project's document: its first item focused, the document shown.
            let w = self.ws.snapshot().world();
            let Some(k) = w.index_of(project).filter(|&k| w.member(k).is_some()) else {
                self.status = format!("{} is in a project not shown here", p.name());
                self.mode = Mode::Pins(View {
                    sel: (self.pinned().iter()).position(|x| x == p).unwrap_or(0),
                });
                return Action::None;
            };
            let m = w.member(k).expect("checked");
            let first = (m.project.items.iter().enumerate())
                .filter(|(_, i)| i.file == p.item.file)
                .min_by_key(|(_, i)| i.line)
                .map(|(i, _)| ItemRef {
                    project: k,
                    item: i,
                });
            drop(w);
            if let Some(r) = first {
                self.set_focus_ref(r, true);
            }
            let a = self.set_perspective(Perspective::Document);
            if self
                .doc
                .as_ref()
                .is_none_or(|d| d.project != k || d.doc.file != p.item.file)
            {
                self.open_doc(k, &p.item.file.clone());
            }
            return a;
        }
        match self.by_id(&p.item.id) {
            Some(r) => self.set_focus_ref(r, true),
            None => return Action::None,
        }
        // The Log, the Review and the Model show no item of their own: as `/` does.
        if matches!(
            self.perspective,
            Perspective::Log | Perspective::Review | Perspective::Model
        ) {
            return self.set_perspective(Perspective::Browse);
        }
        Action::None
    }

    /// The choices `/` offers first while nothing is typed: the pins here now, in the
    /// user's order (a pin no longer in the project is left out).
    pub(super) fn pin_opts(&self) -> Vec<Opt> {
        (self.pinned().iter().enumerate())
            .filter(|(_, p)| !p.gone && !p.unavailable)
            .map(|(n, p)| {
                let s = &p.item;
                let (label, value) = match p.doc {
                    // Another project's document: gone to as Enter in `'` goes.
                    true if s.project.is_some() => (
                        format!("doc  {}", p.name()),
                        format!("{}{n}", super::app::PIN_OPT),
                    ),
                    true => (
                        format!("doc  {}", s.file),
                        format!("{}{}", super::app::DOC_OPT, s.file),
                    ),
                    false => (
                        format!("{}  {}  {}", p.name(), s.item_type, s.title),
                        s.id.clone(),
                    ),
                };
                // Found by no words: shown only while nothing is typed, the items
                // themselves are below.
                Opt {
                    aside: String::new(),
                    names: Vec::new(),
                    label,
                    search: String::new(),
                    value,
                }
            })
            .collect()
    }
}

/// What names a pin to `tyr pin` and `tyr unpin`: an item by its id (`PROJECT:ID` in
/// another project), a document by its path (`PROJECT:path`).
fn pin_reference(p: &Pin) -> String {
    match (&p.item.project, p.doc) {
        (_, true) => p.name(),
        (Some(project), false) => format!("{project}:{}", p.item.id),
        (None, false) => p.item.id.clone(),
    }
}

/// The list of pins, over the panes.
pub fn draw(f: &mut Frame, app: &App, area: Rect, v: &View) {
    let faint = Style::new().fg(Color::DarkGray);
    let pins = app.pinned();
    let width = area.width.saturating_sub(4).min(100);
    let inner = usize::from(width.saturating_sub(2));
    let number = pins.len().to_string().len();
    let mut lines: Vec<Line<'static>> = Vec::new();
    for (k, p) in pins.iter().enumerate() {
        let s = &p.item;
        let mut left = vec![Span::styled(format!("{:>number$}  ", k + 1), faint)];
        let key_style = Style::new()
            .fg(super::ui::ACCENT)
            .add_modifier(Modifier::BOLD);
        if p.gone || p.unavailable {
            let why = match p.gone {
                true => "— no longer in the project",
                false => "— its project is not available",
            };
            let muted = faint.add_modifier(Modifier::ITALIC);
            left.push(Span::styled(format!("{}  ", p.name()), muted));
            left.push(Span::styled(format!("{}  {why}", s.title), muted));
        } else if p.doc {
            left.push(Span::styled("doc  ", faint));
            left.push(Span::styled(p.name(), key_style));
            if !s.title.is_empty() {
                left.push(Span::raw(format!("  {}", s.title)));
            }
        } else {
            left.push(Span::styled(format!("{}  ", p.name()), key_style));
            let title = match s.obsolete {
                true => Span::styled(format!("{} (obsolete)", s.title), faint),
                false => Span::raw(s.title.clone()),
            };
            left.push(title);
        }
        let right = match p.doc || p.gone || p.unavailable {
            true => Vec::new(),
            false => vec![Span::styled(s.item_type.clone(), faint)],
        };
        let mut line = super::ui::row(left, right, inner);
        if k == v.sel {
            line = line.patch_style(Style::new().bg(Color::DarkGray));
        }
        lines.push(line);
    }
    if let Some(note) = &app.pins.read.note {
        lines.push(Line::styled(note.clone(), Style::new().fg(Color::Yellow)));
    }
    let height = (lines.len() as u16 + 2).min(area.height.saturating_sub(2));
    let rect = super::ui::popup(area, width, height);
    f.render_widget(Clear, rect);
    let visible = usize::from(rect.height.saturating_sub(2));
    let scroll = (v.sel + 1).saturating_sub(visible) as u16;
    let title = format!(" Pinned · {} ", pins.len());
    let b = super::ui::block(title, true)
        .title_bottom(Line::styled(" enter go · p unpin · J K move · esc ", faint).right_aligned());
    f.render_widget(Paragraph::new(lines).block(b).scroll((scroll, 0)), rect);
}
