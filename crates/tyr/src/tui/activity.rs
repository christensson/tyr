//! Activity in the terminal UI (`A`): the changes since `tyr tui` started, by you, by an
//! agent (with `--mcp`) and on disk, and the items changed by others marked ● until you
//! look at them. The rules are the web UI's ([`tyr_core::api::activity`]); this module
//! tells the changes apart at each rescan, and draws and drives the list.

use std::collections::HashSet;
use std::sync::Arc;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Wrap};

use super::app::{Action, App, Mode};
use tyr_core::api::Snapshot;
use tyr_core::api::activity::{Activity, By, Feed, KEPT, ago};
use tyr_core::api::delta::Delta;
use tyr_core::api::wire::Source;

/// The terminal UI's activity is of one project: rows carry no project's name.
const HERE: &str = "";

/// A change the MCP server reported (`tyr tui --mcp`): who made it and what it touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub source: Source,
    pub actor: String,
    /// The items it added, changed and removed, by id.
    pub ids: Vec<String>,
    pub files: Vec<String>,
}

/// The activity and what the next rescan is to put down to an agent.
#[derive(Default)]
pub struct Tracker {
    pub feed: Feed,
    /// The items and files the agent's writes touched since the last rescan.
    agent_ids: HashSet<String>,
    agent_files: HashSet<String>,
    actor: String,
    /// The project as last recorded: a write refreshes the workspace itself, so the scan
    /// before it is no base.
    base: Option<Arc<Snapshot>>,
}

impl Tracker {
    /// The server says what a change touched: an agent's is told apart at the next rescan.
    pub fn expect(&mut self, c: &Change) {
        if c.source == Source::Mcp {
            self.agent_ids.extend(c.ids.iter().cloned());
            self.agent_files.extend(c.files.iter().cloned());
            self.actor.clone_from(&c.actor);
        }
    }

    /// Start from the project as scanned first.
    pub fn start(&mut self, snapshot: &Arc<Snapshot>) {
        self.base = Some(snapshot.clone());
    }

    /// Note what changed since the last scan recorded, at `now` (seconds): made `outside`
    /// this UI (on disk, or by an agent) or by the user here. Returns what the status line
    /// says of a change made outside.
    pub fn record(&mut self, new: &Arc<Snapshot>, outside: bool, now: u64) -> Option<String> {
        let old = self.base.replace(new.clone())?;
        let (old, new) = (old.as_ref(), new.as_ref());
        let mut delta = Delta::between(old, new);
        // The model changes what every item means: it is told, though no item changed.
        let model = &new.project.model;
        if model.sha256 != old.project.model.sha256 {
            delta.files.insert(0, model.rel_path(&model.model_path));
        }
        let agent_ids = std::mem::take(&mut self.agent_ids);
        let agent_files = std::mem::take(&mut self.agent_files);
        self.feed.forget(&delta.removed);
        if delta == Delta::default() {
            return None;
        }
        // Changed items by their new name, removed ones by their old.
        let name = |id: &str| {
            [new, old]
                .iter()
                .find_map(|s| {
                    let &i = s.graph.by_id.get(id)?;
                    Some(tyr_core::graph::key_or_short(
                        &s.project,
                        &s.project.items[i],
                    ))
                })
                .unwrap_or_else(|| id[..8.min(id.len())].to_string())
        };
        // What the agent wrote meanwhile is its own, also in a rescan after your write.
        let files_of = |id: &str| -> Vec<String> {
            [new, old]
                .iter()
                .filter_map(|s| Some(s.project.items[*s.graph.by_id.get(id)?].file.clone()))
                .collect()
        };
        let (agent, rest) = split(&delta, &agent_ids, &agent_files, files_of);
        let rest_by = if outside { By::Disk } else { By::You };
        let mut said = Vec::new();
        for (by, d) in [(By::Agent, agent), (rest_by, rest)] {
            if d == Delta::default() {
                continue;
            }
            let actor = if by == By::Agent {
                self.actor.as_str()
            } else {
                ""
            };
            let row = Activity::from_delta(now, by, actor, HERE, &d, &d.files, name);
            if by == By::You {
                self.feed.record(row, HERE);
                continue;
            }
            said.push(format!(
                "{}: {}",
                by.who(),
                row.summary(|id| Some(name(id)))
            ));
            self.feed.record(row, HERE);
        }
        (!said.is_empty()).then(|| format!("{} — A activity", said.join(" · ")))
    }

    /// A rescan found nothing new: what the server reported was read already (by a
    /// write's rescan, or `r`), and is not to be put down to the agent later.
    pub fn expected_read(&mut self) {
        self.agent_ids.clear();
        self.agent_files.clear();
    }

    /// Item `id` was looked at: its mark goes.
    pub fn looked_at(&mut self, id: &str) {
        self.feed.looked_at(id);
    }

    pub fn is_fresh(&self, id: &str) -> bool {
        self.feed.is_fresh(id)
    }

    /// How many items are marked ●.
    pub fn marked(&self) -> usize {
        self.feed.fresh.len()
    }

    /// How many rows are new.
    pub fn new_count(&self) -> usize {
        self.feed.new_count(HERE)
    }
}

/// `delta` in two: what the agent touched (its items, and its files where they changed),
/// and the rest. A file goes with the items in it (`files_of`: an item's old and new
/// file), to both parts when each has some.
fn split(
    delta: &Delta,
    ids: &HashSet<String>,
    files: &HashSet<String>,
    files_of: impl Fn(&str) -> Vec<String>,
) -> (Delta, Delta) {
    let part = |v: &[String], set: &HashSet<String>| -> (Vec<String>, Vec<String>) {
        v.iter().cloned().partition(|x| set.contains(x))
    };
    let (aa, da) = part(&delta.added, ids);
    let (ac, dc) = part(&delta.changed, ids);
    let (ar, dr) = part(&delta.removed, ids);
    let of = |items: [&Vec<String>; 3]| -> HashSet<String> {
        items
            .into_iter()
            .flatten()
            .flat_map(|id| files_of(id))
            .collect()
    };
    let mut agent_files = files.clone();
    agent_files.extend(of([&aa, &ac, &ar]));
    let rest_files = of([&da, &dc, &dr]);
    let af: Vec<String> = (delta.files.iter())
        .filter(|f| agent_files.contains(*f))
        .cloned()
        .collect();
    let df: Vec<String> = (delta.files.iter())
        .filter(|f| !agent_files.contains(*f) || rest_files.contains(*f))
        .cloned()
        .collect();
    (
        Delta {
            added: aa,
            changed: ac,
            removed: ar,
            files: af,
        },
        Delta {
            added: da,
            changed: dc,
            removed: dr,
            files: df,
        },
    )
}

/// The list open: the row selected, by its number, so that a change coming meanwhile
/// leaves it selected.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub n: Option<u64>,
    /// The list was emptied (Delete): it says how many items stay marked.
    pub cleared: bool,
}

impl View {
    fn sel(&self, feed: &Feed) -> usize {
        (self.n)
            .and_then(|n| feed.rows.iter().position(|a| a.n == n))
            .unwrap_or(0)
    }
}

impl App {
    /// `A`: the list of changes.
    pub(super) fn open_activity(&mut self) {
        self.mode = Mode::Activity(View::default());
    }

    /// A key in the list of changes.
    pub(super) fn activity_key(&mut self, mut v: View, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let rows = self.activity.feed.rows.len();
        let sel = v.sel(&self.activity.feed);
        let to = match key.code {
            KeyCode::Up | KeyCode::Char('k') if !ctrl => Some(sel.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') if !ctrl => Some(sel + 1),
            KeyCode::PageUp => Some(sel.saturating_sub(10)),
            KeyCode::PageDown => Some(sel + 10),
            KeyCode::Char('u') if ctrl => Some(sel.saturating_sub(10)),
            KeyCode::Char('d') if ctrl => Some(sel + 10),
            KeyCode::Home | KeyCode::Char('g') => Some(0),
            KeyCode::End | KeyCode::Char('G') => Some(usize::MAX),
            _ => None,
        };
        if let Some(to) = to {
            v.n = (self.activity.feed.rows)
                .get(to.min(rows.saturating_sub(1)))
                .map(|a| a.n);
            self.mode = Mode::Activity(v);
            return Action::None;
        }
        match key.code {
            KeyCode::Esc | KeyCode::Char('A') | KeyCode::Char('q') => return Action::None,
            KeyCode::Enter => {
                let Some(n) = self.activity.feed.rows.get(sel).map(|a| a.n) else {
                    self.mode = Mode::Activity(v);
                    return Action::None;
                };
                match self.activity.feed.open(n) {
                    Some(id) => match self.by_id(&id) {
                        Some(r) => self.set_focus_ref(r, true),
                        None => self.status = "its item is gone".into(),
                    },
                    None => {
                        let files = &self.activity.feed.rows[sel].files;
                        self.status = format!("it names no item: {}", files.join(", "));
                    }
                }
                return Action::None;
            }
            KeyCode::Char('s') => {
                self.activity.feed.mark_all_seen();
                self.status = "every change marked seen".into();
            }
            KeyCode::Delete | KeyCode::Backspace => {
                let still = self.activity.feed.clear();
                v = View {
                    n: None,
                    cleared: true,
                };
                self.status = cleared(still);
            }
            _ => {}
        }
        self.mode = Mode::Activity(v);
        Action::None
    }
}

/// What Delete says: the list is empty, and how many items stay marked.
fn cleared(still: usize) -> String {
    match still {
        0 => "Cleared.".into(),
        1 => "Cleared. 1 item is still marked ●".into(),
        n => format!("Cleared. {n} items are still marked ●"),
    }
}

/// The list of changes, over the panes.
pub fn draw(f: &mut Frame, app: &App, area: Rect, v: &View) {
    let feed = &app.activity.feed;
    let faint = Style::new().fg(Color::DarkGray);
    let width = area.width.saturating_sub(4).min(100);
    let inner = usize::from(width.saturating_sub(2));
    let now = super::app::tyr_server_now();
    let sel = v.sel(feed);
    let name = |id: &str| {
        let &i = app.ws.graph().by_id.get(id)?;
        Some(tyr_core::graph::key_or_short(
            app.ws.project(),
            &app.ws.project().items[i],
        ))
    };
    let mut lines: Vec<Line<'static>> = Vec::new();
    if feed.rows.is_empty() {
        let text = if v.cleared {
            format!("{} New changes show here.", cleared(feed.fresh.len()))
        } else if app.mcp.is_some() {
            "Nothing yet: changes by agents (MCP), on disk and here are listed as they happen."
                .to_string()
        } else {
            "Nothing yet: changes by agents (MCP), on disk and here are listed as they \
             happen (agents count as on disk; tyr tui --mcp tells them apart)."
                .to_string()
        };
        lines.push(Line::raw(text));
    }
    for (k, a) in feed.rows.iter().enumerate() {
        let new = feed.is_new(a, HERE);
        let text = if new {
            Style::new().add_modifier(Modifier::BOLD)
        } else {
            Style::new()
        };
        let mark = if new {
            Span::styled(
                "● ",
                Style::new()
                    .fg(super::ui::ACCENT)
                    .add_modifier(Modifier::BOLD),
            )
        } else {
            Span::raw("  ")
        };
        let left = vec![
            mark,
            Span::styled(format!("{:>6}  ", ago(a.at, now)), faint),
            Span::styled(format!("{:<6} ", a.by.word()), faint),
            Span::styled(a.summary(name), text),
        ];
        let mut line = super::ui::row(left, Vec::new(), inner);
        if k == sel {
            line = line.patch_style(Style::new().bg(Color::DarkGray));
        }
        lines.push(line);
    }
    if !feed.rows.is_empty() {
        lines.push(Line::styled(
            format!("the last {KEPT} changes since tyr tui started"),
            faint,
        ));
    }
    // Wrapped, the empty list's sentence takes more lines.
    let text_lines = if feed.rows.is_empty() {
        lines[0].width() / inner.max(1) + 1
    } else {
        lines.len()
    };
    let height = (text_lines as u16 + 2).min(area.height.saturating_sub(2));
    let rect = super::ui::popup(area, width, height);
    f.render_widget(Clear, rect);
    let visible = usize::from(rect.height.saturating_sub(2));
    // The selected row in view; the foot line when there is room.
    let scroll = (sel + 1).saturating_sub(visible) as u16;
    let n = feed.new_count(HERE);
    let title = if n > 0 {
        format!(" Activity · {n} new ")
    } else {
        " Activity ".to_string()
    };
    let b = super::ui::block(title, true).title_bottom(
        Line::styled(" enter open · s seen · del clear · esc ", faint).right_aligned(),
    );
    let p = Paragraph::new(lines).block(b).scroll((scroll, 0));
    let p = if feed.rows.is_empty() {
        p.wrap(Wrap { trim: true })
    } else {
        p
    };
    f.render_widget(p, rect);
}
