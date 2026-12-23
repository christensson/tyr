//! The diff pane of the Log perspective: what changed between two versions, in one item
//! or in each item changed, side by side or inline.
//!
//! The comparison comes from `tyr_core::api::diff`, as for `tyr diff`; this module holds
//! the pane's state and lays the result out in terminal lines.

use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::api::Workspace;
use tyr_core::api::diff::{self, DiffArgs, DiffResult, ItemChange, ItemDiff, LinkChange, TextDiff};
use tyr_core::diff::{Op, Options};

use super::{mddiff, worddiff};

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

impl Versions {
    /// `uncommitted changes`, `commit 1a2b3c4d`, `1a2b3c4d → working tree`.
    pub fn describe(&self) -> String {
        let short = |c: &str| c[..c.len().min(8)].to_string();
        match self {
            Versions::WorkingTree => "uncommitted changes".to_string(),
            Versions::Commit(c) => format!("commit {}", short(c)),
            Versions::Range { base, head } => format!(
                "{} → {}",
                short(base),
                head.as_deref().map_or("working tree".to_string(), short)
            ),
        }
    }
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
    /// One item: its id, or a reference `tyr diff` takes. `None`: every item changed in
    /// `paths`, or in the whole project.
    pub item: Option<String>,
    /// The files and directories compared when there is no item (the tree's scope).
    pub paths: Vec<String>,
    pub versions: Versions,
    /// Only these fields, when not empty (`tyr diff --field`).
    pub fields: Vec<String>,
    /// Unchanged lines around each change when several items are compared (`-U`).
    pub context: Option<usize>,
    pub result: Option<DiffResult>,
    /// Old and new text side by side, or inline; `None` until chosen: by width.
    pub side_by_side: Option<bool>,
    pub ignore_whitespace: bool,
    pub show: Parts,
    /// The text compared by words, not lines.
    pub words: bool,
    /// The text compared as rendered (Markdown), or as written: `App::rendered`.
    pub rendered: bool,
    pub scroll: u16,
    /// Something to tell about what is shown.
    pub note: String,
    /// The comparison is still to be read (see `App::load`).
    pub loading: bool,
    /// The width the view was last drawn at, and how far it can scroll.
    pub seen: Cell<(u16, u16)>,
    /// The external project to compare in, for a commit of its own repository.
    pub project: Option<String>,
}

impl DiffView {
    pub fn new(item: Option<String>, versions: Versions) -> DiffView {
        DiffView {
            item,
            paths: Vec::new(),
            versions,
            fields: Vec::new(),
            context: None,
            result: None,
            side_by_side: None,
            ignore_whitespace: false,
            show: Parts::default(),
            rendered: true,
            words: false,
            scroll: 0,
            note: String::new(),
            loading: true,
            seen: Cell::new((0, 0)),
            project: None,
        }
    }

    fn args(&self) -> DiffArgs {
        let (base, head, commit) = match &self.versions {
            Versions::WorkingTree => (None, None, None),
            Versions::Commit(c) => (None, None, Some(c.clone())),
            Versions::Range { base, head } => (Some(base.clone()), head.clone(), None),
        };
        DiffArgs {
            item: self.item.clone(),
            paths: if self.item.is_none() {
                self.paths.clone()
            } else {
                Vec::new()
            },
            base,
            head,
            commit,
            fields: self.fields.clone(),
            context: Some(self.text_context()),
            ignore_whitespace: self.ignore_whitespace,
            ..DiffArgs::default()
        }
    }

    /// The unchanged lines shown around each change of the text: one item's whole text,
    /// as a requirement is read in full when reviewed; of several items, a few lines, as
    /// `tyr diff`.
    fn text_context(&self) -> usize {
        match &self.item {
            Some(_) => usize::MAX,
            None => self.context.unwrap_or(Options::default().context),
        }
    }

    /// Compare the two versions.
    pub fn load(&mut self, ws: &Workspace) -> tyr_core::Result<()> {
        self.loading = false;
        let r = match &self.project {
            None => diff::diff(ws, &self.args())?,
            Some(pid) => {
                let w = ws.snapshot().world();
                let root = w
                    .index_of(pid)
                    .and_then(|k| w.member(k))
                    .map(|m| m.project.model.root.clone())
                    .ok_or_else(|| tyr_core::err!(NotFound, "project '{pid}' is not available"))?;
                // Its history is read through this project's version control when its own
                // model names none, as the log read it.
                let here = &ws.project().model;
                let there = tyr_core::api::Workspace::open(&root, tyr_core::api::Access::ReadOnly)?
                    .with_home(Some(tyr_core::api::Home {
                        dir: here.root.clone(),
                        vcs: here.vcs,
                        id: pid.clone(),
                        read_only: None,
                    }));
                let mut r = diff::diff(&there, &self.args())?;
                for d in &mut r.items {
                    d.item.project = Some(pid.clone());
                }
                r
            }
        };
        self.result = Some(r);
        Ok(())
    }

    /// Whether old and new are side by side at this width.
    pub fn is_side_by_side(&self, width: u16) -> bool {
        self.side_by_side.unwrap_or(width >= SIDE_BY_SIDE_MIN)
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

    /// Scroll to the heading of the `n`th item compared.
    pub fn scroll_to_item(&mut self, n: usize) {
        let (width, max) = self.seen.get();
        if let Some(&row) = lines(self, width).starts.get(n) {
            self.scroll = row.min(max);
        }
    }
}

/// The view as lines, the rows at which its changes start, and those of each item's
/// heading.
pub struct Drawn {
    pub lines: Vec<Line<'static>>,
    pub changes: Vec<u16>,
    pub starts: Vec<u16>,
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
    let mut starts: Vec<u16> = Vec::new();
    let Some(r) = &v.result else {
        let text = if v.note.is_empty() {
            "comparing…".to_string()
        } else {
            v.note.clone()
        };
        return Drawn {
            lines: vec![Line::raw(text)],
            changes,
            starts,
        };
    };
    out.push(Line::styled(
        format!("{}  →  {}", version(&r.base), version(&r.head)),
        dim(),
    ));
    if !v.note.is_empty() {
        out.push(Line::styled(v.note.clone(), Style::new().fg(Color::Yellow)));
    }
    for m in &r.model {
        out.push(Line::from(vec![
            Span::styled("model  ", Style::new().fg(Color::Yellow)),
            Span::raw(m.clone()),
        ]));
    }
    for n in &r.notes {
        out.push(Line::styled(n.clone(), Style::new().fg(Color::Yellow)));
    }
    if r.items.is_empty() {
        out.push(Line::raw(match (v.item.is_some(), r.model.is_empty()) {
            (true, _) => "The item is in neither version.",
            (false, true) => "No item changed between these versions.",
            (false, false) => "No item changed.",
        }));
    }
    for (n, d) in r.items.iter().enumerate() {
        // Between items, a rule: where one ends and the next begins.
        if n > 0 {
            out.push(Line::raw(""));
            out.push(Line::styled("─".repeat(width as usize), dim()));
        }
        starts.push(out.len() as u16);
        item_lines(&mut out, &mut changes, v, d, width);
    }
    Drawn {
        lines: out,
        changes,
        starts,
    }
}

/// The lines of one item compared: a heading, then its fields, links and text.
fn item_lines(
    out: &mut Vec<Line<'static>>,
    changes: &mut Vec<u16>,
    v: &DiffView,
    d: &ItemDiff,
    width: u16,
) {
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
    if let Some(p) = &d.prose {
        out.push(Line::raw(p.describe(d.change == ItemChange::Added)));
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
        if v.rendered || v.words {
            styled_text(out, changes, v, t, side, width);
            return;
        }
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
                    side_rows(out, left, right, width);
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
}

/// When only the Markdown changed and the text is rendered.
const ONLY_MARKDOWN: &str =
    "only the Markdown changed, not what it shows: press v for the plain text";
/// When only line breaks or blanks changed and the text is compared by words.
const ONLY_SPACING: &str = "only line breaks or spacing changed: press z W to compare by lines";
/// When the text is rendered and compared by words, and neither shows a change.
const ONLY_WRITING: &str =
    "only the Markdown or line breaks changed: press v for the plain text, z W to compare by lines";

/// The text compared as rendered, or by words, or both: in styled lines, each wrapped to
/// its column after comparing.
fn styled_text(
    out: &mut Vec<Line<'static>>,
    changes: &mut Vec<u16>,
    v: &DiffView,
    t: &TextDiff,
    side: bool,
    width: usize,
) {
    let opts = Options {
        context: v.text_context(),
        ignore_whitespace: v.ignore_whitespace,
    };
    let rendered = || mddiff::compare(&t.old, &t.new, &opts);
    let hunks: Vec<Vec<worddiff::Row>> = if v.words {
        worddiff::compare(&t.old, &t.new, v.rendered, opts.context)
    } else {
        rendered()
            .into_iter()
            .map(|h| {
                h.into_iter()
                    .map(|r| worddiff::Row {
                        old: r.old.map(|l| vec![l]),
                        new: r.new.map(|l| vec![l]),
                        merged: None,
                        changed: r.changed,
                    })
                    .collect()
            })
            .collect()
    };
    if hunks.is_empty() {
        if !t.hunks.is_empty() {
            let note = match (v.rendered, v.words) {
                (true, false) => ONLY_MARKDOWN,
                (true, true) if rendered().is_empty() => ONLY_WRITING,
                _ => ONLY_SPACING,
            };
            // Wrapped, so that the key to press is never cut off.
            out.extend(mddiff::wrap(&Line::styled(note, dim()), width));
        }
        return;
    }
    let col = (width.saturating_sub(3) / 2).max(6);
    let text = col - 2;
    let wrapped = |lines: &[Line<'static>], w: usize| -> Vec<Line<'static>> {
        lines.iter().flat_map(|l| mddiff::wrap(l, w)).collect()
    };
    for (n, h) in hunks.iter().enumerate() {
        if n > 0 {
            out.push(Line::styled("⋯", dim()));
        }
        let mut in_change = false;
        for row in h {
            if row.changed && !in_change {
                changes.push(out.len() as u16);
            }
            in_change = row.changed;
            let mark = |sign: &'static str, style: Style, first: bool| {
                if row.changed && first {
                    Span::styled(sign, style)
                } else {
                    Span::raw("  ")
                }
            };
            if side {
                let l = row.old.as_deref().map(|l| wrapped(l, text));
                let r = row.new.as_deref().map(|l| wrapped(l, text));
                let len = |s: &Option<Vec<Line<'static>>>| s.as_ref().map_or(0, Vec::len);
                for i in 0..len(&l).max(len(&r)).max(1) {
                    let mut s: Vec<Span<'static>> = Vec::new();
                    for (k, cell) in [&l, &r].into_iter().enumerate() {
                        if k == 1 {
                            s.push(Span::styled(" │ ", dim()));
                        }
                        match cell {
                            None => s.push(Span::raw(" ".repeat(col))),
                            Some(rows) => {
                                s.push(if k == 0 {
                                    mark("- ", del(), i == 0)
                                } else {
                                    mark("+ ", add(), i == 0)
                                });
                                let line = rows.get(i);
                                let used = line.map_or(0, Line::width);
                                if let Some(line) = line {
                                    s.extend(line.spans.iter().cloned());
                                }
                                s.push(Span::raw(" ".repeat(text.saturating_sub(used))));
                            }
                        }
                    }
                    out.push(Line::from(s));
                }
            } else {
                // Inline: an unchanged paragraph once; a changed pair by words as one
                // running text; else the old over the new.
                let shown: Vec<(&'static str, Style, &[Line<'static>])> =
                    match (&row.merged, row.changed) {
                        (Some(m), _) => {
                            vec![("~ ", Style::new().fg(Color::Yellow), m.as_slice())]
                        }
                        (None, true) => [("- ", del(), &row.old), ("+ ", add(), &row.new)]
                            .into_iter()
                            .filter_map(|(m, st, l)| l.as_deref().map(|l| (m, st, l)))
                            .collect(),
                        (None, false) => row
                            .new
                            .as_deref()
                            .map(|l| ("  ", Style::new(), l))
                            .into_iter()
                            .collect(),
                    };
                for (sign, style, lines) in shown {
                    for (i, r) in wrapped(lines, width - 2).into_iter().enumerate() {
                        let mut s = vec![mark(sign, style, i == 0)];
                        s.extend(r.spans);
                        out.push(Line::from(s));
                    }
                }
            }
        }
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
