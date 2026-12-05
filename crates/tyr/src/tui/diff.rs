//! The diff view: what changed in one item between two versions, side by side or inline.
//!
//! The comparison comes from `tyr_core::api::diff`, as for `tyr diff`; this module holds
//! the view's state and lays the result out in terminal lines.

use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::api::Workspace;
use tyr_core::api::diff::{self, DiffArgs, DiffResult, ItemChange, LinkChange};
use tyr_core::api::history::{self, LogArgs};
use tyr_core::diff::Op;
use tyr_core::vcs::Commit;

use super::log::LogView;
use crate::difftext::{pieces, rows, version, wrap};

/// Narrower than this, the view starts inline.
pub const SIDE_BY_SIDE_MIN: u16 = 100;

/// The two versions the view compares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Versions {
    /// The last commit and the working tree.
    WorkingTree,
    /// What this commit changed.
    Commit(String),
    /// Two revisions; no head means the working tree.
    Range { base: String, head: Option<String> },
}

/// Which parts are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    pub fields: bool,
    pub links: bool,
    pub text: bool,
}

impl Default for Parts {
    fn default() -> Parts {
        Parts {
            fields: true,
            links: true,
            text: true,
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiffView {
    /// The item: its id, or a reference `tyr diff` takes.
    pub item: String,
    pub versions: Versions,
    /// Only these fields, when not empty (`tyr diff --field`).
    pub fields: Vec<String>,
    pub result: Option<DiffResult>,
    /// Old and new text side by side, or inline; `None` until chosen: by width.
    pub side_by_side: Option<bool>,
    pub ignore_whitespace: bool,
    pub show: Parts,
    pub scroll: u16,
    /// The versions `<` and `>` step through, newest first; `None` is the working tree.
    /// Read on first use.
    pub steps: Option<Vec<Option<Commit>>>,
    /// The log view the diff was opened from, to return to.
    pub back: Option<Box<LogView>>,
    /// Something to tell about what is shown.
    pub note: String,
    /// The comparison is still to be read (see `App::load`).
    pub loading: bool,
    /// The width the view was last drawn at, and how far it can scroll.
    pub seen: Cell<(u16, u16)>,
}

impl DiffView {
    pub fn new(item: impl Into<String>, versions: Versions) -> DiffView {
        DiffView {
            item: item.into(),
            versions,
            fields: Vec::new(),
            result: None,
            side_by_side: None,
            ignore_whitespace: false,
            show: Parts::default(),
            scroll: 0,
            steps: None,
            back: None,
            note: String::new(),
            loading: true,
            seen: Cell::new((0, 0)),
        }
    }

    fn args(&self) -> DiffArgs {
        let (base, head, commit) = match &self.versions {
            Versions::WorkingTree => (None, None, None),
            Versions::Commit(c) => (None, None, Some(c.clone())),
            Versions::Range { base, head } => (Some(base.clone()), head.clone(), None),
        };
        DiffArgs {
            item: Some(self.item.clone()),
            base,
            head,
            commit,
            fields: self.fields.clone(),
            // The whole text: a requirement is read in full when reviewed.
            context: Some(usize::MAX),
            ignore_whitespace: self.ignore_whitespace,
            ..DiffArgs::default()
        }
    }

    /// Compare. An item with no uncommitted change shows the last commit that changed it.
    pub fn load(&mut self, ws: &Workspace) -> tyr_core::Result<()> {
        let mut r = diff::diff(ws, &self.args())?;
        self.note.clear();
        if self.versions == Versions::WorkingTree
            && !r.differs()
            && let Some(c) = r.last_change.take()
        {
            self.versions = Versions::Commit(c.id);
            self.note = "no uncommitted changes: this is the last commit that changed it".into();
            r = diff::diff(ws, &self.args())?;
        }
        self.result = Some(r);
        self.scroll = 0;
        self.loading = false;
        Ok(())
    }

    /// Whether old and new are side by side at this width.
    pub fn is_side_by_side(&self, width: u16) -> bool {
        self.side_by_side.unwrap_or(width >= SIDE_BY_SIDE_MIN)
    }

    /// Move to the next older or newer version of the item. `Ok(None)` when the view
    /// must be read again, else why it did not move.
    pub fn step(&mut self, ws: &Workspace, older: bool) -> tyr_core::Result<Option<String>> {
        let current = match &self.versions {
            Versions::Range { .. } => {
                return Ok(Some(
                    "two chosen versions are shown: < and > step one commit at a time".into(),
                ));
            }
            Versions::WorkingTree => None,
            Versions::Commit(c) => Some(c.clone()),
        };
        if self.steps.is_none() {
            let r = history::log(
                ws,
                &LogArgs {
                    item: Some(self.item.clone()),
                    limit: Some(500),
                    ..LogArgs::default()
                },
            )?;
            let mut steps: Vec<Option<Commit>> = Vec::new();
            if r.uncommitted == Some(true) {
                steps.push(None);
            }
            steps.extend(r.commits.into_iter().map(|c| Some(c.commit)));
            self.steps = Some(steps);
        }
        let steps = self.steps.as_deref().unwrap_or_default();
        let at = steps.iter().position(|s| match (s, &current) {
            (None, None) => true,
            (Some(c), Some(id)) => c.id.starts_with(id.as_str()) || id.starts_with(&c.id),
            _ => false,
        });
        let next = match (at, older) {
            (Some(i), true) => Some(i + 1),
            (Some(i), false) => i.checked_sub(1),
            // Not one of the item's versions: start from the newest.
            (None, _) => Some(0),
        };
        let Some(step) = next.and_then(|i| steps.get(i)) else {
            return Ok(Some(
                if older {
                    "this is the oldest version of the item"
                } else {
                    "this is the newest version of the item"
                }
                .into(),
            ));
        };
        self.versions = match step {
            Some(c) => Versions::Commit(c.id.clone()),
            None => Versions::WorkingTree,
        };
        self.loading = true;
        Ok(None)
    }

    /// Scroll by `by` rows, within what was last drawn.
    pub fn scroll_by(&mut self, by: i32) {
        let max = self.seen.get().1;
        let to = (self.scroll.min(max) as i32 + by).clamp(0, max as i32);
        self.scroll = to as u16;
    }

    /// Scroll to the next or previous change. False when there is none that way.
    pub fn jump(&mut self, forward: bool) -> bool {
        let (width, max) = self.seen.get();
        let drawn = lines(self, width);
        let here = self.scroll.min(max);
        let to = if forward {
            drawn.changes.iter().find(|&&c| c > here && here < max)
        } else {
            drawn.changes.iter().rev().find(|&&c| c < here)
        };
        match to {
            Some(&c) => {
                self.scroll = c.min(max);
                true
            }
            None => false,
        }
    }
}

/// The view as lines, and the rows at which its changes start.
pub struct Drawn {
    pub lines: Vec<Line<'static>>,
    pub changes: Vec<u16>,
}

fn del() -> Style {
    Style::new().fg(Color::Red)
}

fn add() -> Style {
    Style::new().fg(Color::Green)
}

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

fn op_style(op: Op) -> Style {
    match op {
        Op::Equal => Style::new(),
        Op::Delete => del(),
        Op::Insert => add(),
    }
}

/// Pieces of a line as spans, the changed words standing out.
fn spans(op: Op, row: &[(bool, String)]) -> Vec<Span<'static>> {
    let style = op_style(op);
    row.iter()
        .map(|(changed, t)| {
            let st = if *changed && op != Op::Equal {
                style.add_modifier(Modifier::REVERSED)
            } else {
                style
            };
            Span::styled(t.clone(), st)
        })
        .collect()
}

fn heading(text: &str) -> Line<'static> {
    Line::styled(text.to_string(), Style::new().add_modifier(Modifier::BOLD))
}

/// Lay the view out for `width` columns.
pub fn lines(v: &DiffView, width: u16) -> Drawn {
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut changes: Vec<u16> = Vec::new();
    let Some(r) = &v.result else {
        return Drawn {
            lines: vec![Line::raw("comparing…")],
            changes,
        };
    };
    out.push(Line::styled(
        format!("{}  →  {}", version(&r.base), version(&r.head)),
        dim(),
    ));
    if !v.note.is_empty() {
        out.push(Line::styled(v.note.clone(), Style::new().fg(Color::Yellow)));
    }
    let Some(d) = r.items.first() else {
        out.push(Line::raw("The item is in neither version."));
        return Drawn {
            lines: out,
            changes,
        };
    };
    let (what, color) = match d.change {
        ItemChange::Added => ("added", Color::Green),
        ItemChange::Modified => ("modified", Color::Yellow),
        ItemChange::Removed => ("removed", Color::Red),
        ItemChange::Unchanged => ("unchanged", Color::DarkGray),
    };
    out.push(Line::from(vec![
        Span::styled(format!("{what}  "), Style::new().fg(color)),
        Span::styled(
            format!("{}  ", d.item.key.as_deref().unwrap_or(&d.item.short_id)),
            Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("{}  ", d.item.item_type),
            Style::new().fg(Color::Magenta),
        ),
        Span::raw(d.item.title.clone()),
    ]));
    if let Some(m) = &d.moved {
        out.push(Line::raw(format!("moved from {} to {}", m.from, m.to)));
    }
    if d.formatting_only {
        out.push(Line::raw(
            "only the way the item is written changed, not its content",
        ));
    }
    if d.change == ItemChange::Unchanged {
        out.push(Line::raw(""));
        out.push(Line::raw("No change between these versions."));
    }

    if v.show.fields && !d.fields.is_empty() {
        out.push(Line::raw(""));
        out.push(heading("Fields"));
        let one = |t: &str| t.replace('\n', " ⏎ ");
        for f in &d.fields {
            changes.push(out.len() as u16);
            out.push(match (&f.old, &f.new) {
                // A multiple field: the values it gained and lost.
                (Some(_), Some(_)) if !f.added.is_empty() || !f.removed.is_empty() => {
                    let mut spans = vec![Span::raw(format!("~ {}:", f.name))];
                    for v in &f.added {
                        spans.push(Span::styled(format!(" +{v}"), add()));
                    }
                    for v in &f.removed {
                        spans.push(Span::styled(format!(" -{v}"), del()));
                    }
                    Line::from(spans)
                }
                (Some(o), Some(n)) => Line::from(vec![
                    Span::raw(format!("~ {}: ", f.name)),
                    Span::styled(one(o), del()),
                    Span::raw(" → "),
                    Span::styled(one(n), add()),
                ]),
                (None, Some(n)) => Line::styled(format!("+ {}: {}", f.name, one(n)), add()),
                (Some(o), None) => Line::styled(format!("- {}: {}", f.name, one(o)), del()),
                (None, None) => Line::raw(""),
            });
        }
    }
    if v.show.links && !d.links.is_empty() {
        out.push(Line::raw(""));
        out.push(heading("Links"));
        for l in &d.links {
            changes.push(out.len() as u16);
            let (sign, style) = match l.change {
                LinkChange::Added => ("+", add()),
                LinkChange::Removed => ("-", del()),
                LinkChange::Reviewed => ("~", Style::default()),
            };
            let target = match &l.item {
                Some(it) => format!(
                    "{}  {}",
                    it.key.as_deref().unwrap_or(&it.short_id),
                    it.title
                ),
                None => format!("{} (not in the project now)", l.target),
            };
            let project = l
                .project
                .as_ref()
                .map(|p| format!("  [{p}]"))
                .unwrap_or_default();
            out.push(Line::from(vec![
                Span::styled(format!("{sign} {} → ", l.link_type), style),
                Span::raw(target),
                Span::styled(project, dim()),
                Span::styled(
                    if l.change == LinkChange::Reviewed {
                        "  (reviewed)"
                    } else {
                        ""
                    },
                    dim(),
                ),
            ]));
        }
    }
    if v.show.text
        && let Some(t) = &d.text
    {
        out.push(Line::raw(""));
        out.push(heading("Text"));
        let side = v.is_side_by_side(width);
        let width = (width as usize).max(20);
        for (n, h) in t.hunks.iter().enumerate() {
            if n > 0 {
                out.push(Line::styled("⋯", dim()));
            }
            let mut in_change = false;
            for (left, right) in rows(&h.lines) {
                let changed = !matches!((left, right), (Some(l), Some(_)) if l.op == Op::Equal);
                if changed && !in_change {
                    changes.push(out.len() as u16);
                }
                in_change = changed;
                if side {
                    side_rows(&mut out, left, right, width);
                } else {
                    // Inline: an unchanged line once, else the old line over the new.
                    let both = [left, right];
                    let shown = if changed { &both[..] } else { &both[..1] };
                    for l in shown.iter().flatten() {
                        let mark = match l.op {
                            Op::Equal => "  ",
                            Op::Delete => "- ",
                            Op::Insert => "+ ",
                        };
                        for (i, row) in wrap(&pieces(l), width - 2).iter().enumerate() {
                            let mut s = vec![Span::styled(
                                if i == 0 { mark } else { "  " },
                                op_style(l.op),
                            )];
                            s.extend(spans(l.op, row));
                            out.push(Line::from(s));
                        }
                    }
                }
            }
        }
    }
    Drawn {
        lines: out,
        changes,
    }
}

/// One old and one new line beside each other, wrapped in their columns.
fn side_rows(
    out: &mut Vec<Line<'static>>,
    left: Option<&tyr_core::diff::Line>,
    right: Option<&tyr_core::diff::Line>,
    width: usize,
) {
    // Each side: a mark, a blank, and the text; " │ " between them.
    let col = (width.saturating_sub(3) / 2).max(6);
    let text = col - 2;
    let l = left.map(|l| wrap(&pieces(l), text)).unwrap_or_default();
    let r = right.map(|l| wrap(&pieces(l), text)).unwrap_or_default();
    for i in 0..l.len().max(r.len()).max(1) {
        let mut s: Vec<Span<'static>> = Vec::new();
        let cell = |s: &mut Vec<Span<'static>>,
                    side: Option<&tyr_core::diff::Line>,
                    rows: &[Vec<(bool, String)>]| {
            let Some(line) = side else {
                s.push(Span::raw(" ".repeat(col)));
                return;
            };
            let row = rows.get(i).map(Vec::as_slice).unwrap_or_default();
            let used: usize = row.iter().map(|p| p.1.chars().count()).sum();
            let mark = match (line.op, i) {
                (Op::Delete, 0) => "- ",
                (Op::Insert, 0) => "+ ",
                _ => "  ",
            };
            s.push(Span::styled(mark, op_style(line.op)));
            s.extend(spans(line.op, row));
            s.push(Span::raw(" ".repeat(text.saturating_sub(used))));
        };
        cell(&mut s, left, &l);
        s.push(Span::styled(" │ ", dim()));
        cell(&mut s, right, &r);
        out.push(Line::from(s));
    }
}
