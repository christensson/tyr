//! The diff pane of the Log perspective: what changed between two versions, in one item
//! or in each item changed, side by side or inline.
//!
//! The comparison comes from `tyr_core::api::diff`, as for `tyr diff`; this module holds
//! the pane's state and lays the result out in terminal lines.

use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::api::Workspace;
use tyr_core::api::diff::{
    self, DiffArgs, DiffResult, FieldDiff, ItemChange, ItemDiff, LinkChange, TextDiff,
};
use tyr_core::diff::{Op, Options};

use super::{mddiff, worddiff};

use crate::difftext::{columns, pieces, rows, version, wrap};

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
    /// Shown in Review, whose pane names the versions: the item by its type and title alone,
    /// and a list that changed with all its values, since a review judges the whole item.
    pub in_review: bool,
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
            in_review: false,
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
                let there = tyr_core::api::Workspace::open_in(
                    &root,
                    tyr_core::api::Access::ReadOnly,
                    Default::default(),
                )?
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

pub fn heading(text: &str) -> Line<'static> {
    Line::styled(text.to_string(), Style::new().add_modifier(Modifier::BOLD))
}

/// In Review, wrap the lines from row `from` on, a long title among them, before the rows of
/// the changes below are counted (`n` `N`). The Log cuts them.
fn fold(out: &mut Vec<Line<'static>>, from: usize, v: &DiffView, width: u16) {
    if v.in_review {
        let lines = out.split_off(from);
        out.extend((lines.into_iter()).flat_map(|l| super::ui::wrap_line(l, width as usize)));
    }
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
    if !v.in_review {
        out.push(Line::styled(
            format!("{}  →  {}", version(&r.base), version(&r.head)),
            dim(),
        ));
    }
    if !v.note.is_empty() {
        out.push(Line::styled(v.note.clone(), Style::new().fg(Color::Yellow)));
    }
    for m in &r.model {
        out.push(Line::from(vec![
            Span::styled("model  ", Style::new().fg(Color::Yellow)),
            Span::raw(m.clone()),
        ]));
    }
    if let Some(line) = r.outside.as_ref().and_then(|o| o.line()) {
        out.extend(super::ui::wrap_line(Line::raw(line), width as usize));
    }
    for n in &r.notes {
        out.push(Line::styled(n.clone(), Style::new().fg(Color::Yellow)));
    }
    for n in r.not_kept.iter().flat_map(|n| &n.lines) {
        // Whole: it ends in the command that shows the change.
        let line = Line::styled(n.clone(), Style::new().fg(Color::Yellow));
        out.extend(super::ui::wrap_line(line, width as usize));
    }
    if r.items.is_empty() {
        out.push(Line::raw(match (v.item.is_some(), r.model.is_empty()) {
            (true, _) => "The item is in neither version.".to_string(),
            (false, true) => format!("{} between these versions.", r.nothing_changed().0),
            (false, false) => "No item changed.".to_string(),
        }));
    }
    // What `--field` or the whitespace setting hides, which must not read as no change.
    if let Some(line) = r.not_shown() {
        out.extend(super::ui::wrap_line(Line::raw(line), width as usize));
    }
    fold(&mut out, 0, v, width);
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

/// An item by its type, title and project, as Review heads the target.
pub fn typed_title(item: &tyr_core::api::ItemSummary) -> Line<'static> {
    let mut spans = vec![
        Span::styled(
            format!("{}  ", item.item_type),
            Style::new().fg(Color::Magenta),
        ),
        Span::styled(
            item.title.clone(),
            Style::new().add_modifier(Modifier::BOLD),
        ),
    ];
    if let Some(p) = &item.project {
        spans.push(Span::styled(format!("  [{p}]"), dim()));
    }
    Line::from(spans)
}

/// What became of an item compared, after its title: `now obsolete`, `in force again`.
pub fn became(d: &ItemDiff) -> Span<'static> {
    let words = d.became.map(|b| format!("  {}", b.words()));
    Span::styled(words.unwrap_or_default(), Style::new().fg(Color::Yellow))
}

/// The lines of one item compared: a heading, then its text, long fields, short
/// fields and links.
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
    let from = out.len();
    if v.in_review {
        out.push(typed_title(&d.item));
    } else {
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
            became(d),
        ]));
    }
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
    if let Some(from) = &d.stood_in {
        out.push(Line::raw(from.words(&d.item)));
    }
    if d.change == ItemChange::Unchanged {
        out.push(Line::raw(""));
        out.push(Line::raw("No change between these versions."));
    }
    fold(out, from, v, width);

    let opts = Options {
        context: v.text_context(),
        ignore_whitespace: v.ignore_whitespace,
    };
    let room = (width as usize).max(20);
    let side = v.is_side_by_side(width);
    if v.show.text
        && let Some(t) = &d.text
    {
        out.push(Line::raw(""));
        out.push(heading("Text"));
        text_lines(out, changes, v, t, v.rendered, side, room);
    }
    // Then each long field, compared as the text is: as rendered only where it is Markdown.
    let fields: &[FieldDiff] = if v.show.fields { &d.fields } else { &[] };
    let mut short: Vec<&FieldDiff> = Vec::new();
    for f in fields {
        let Some(t) = f.text(&opts) else {
            short.push(f);
            continue;
        };
        out.push(Line::raw(""));
        out.push(heading(&f.name));
        text_lines(out, changes, v, &t, v.rendered && f.markdown, side, room);
    }
    // Short values on one line each, wrapped.
    if !short.is_empty() {
        out.push(Line::raw(""));
        out.push(heading("Fields"));
        let one = |t: &str| t.replace('\n', " ⏎ ");
        for f in short {
            changes.push(out.len() as u16);
            let line = match (&f.old, &f.new) {
                // A multiple field: the values it gained and lost.
                (Some(_), Some(_)) if !f.added.is_empty() || !f.removed.is_empty() => {
                    let mut spans = vec![Span::raw(format!("~ {}:", f.name))];
                    for a in &f.added {
                        spans.push(Span::styled(format!(" +{a}"), add()));
                    }
                    for r in &f.removed {
                        spans.push(Span::styled(format!(" -{r}"), del()));
                    }
                    if v.in_review {
                        let now = f.new.as_deref().unwrap_or_default();
                        spans.push(Span::styled(format!("  (now: {})", one(now)), dim()));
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
            };
            out.extend(mddiff::wrap(&line, room));
        }
    }
    // Of a document: what of its items reads these.
    if v.show.fields
        && let Some(x) = &d.derived
    {
        let line = Line::styled(format!("  {}", x.words()), dim());
        out.extend(mddiff::wrap(&line, room));
    }
    if v.show.links && !d.links.is_empty() {
        out.push(Line::raw(""));
        out.push(heading("Links"));
        for l in &d.links {
            changes.push(out.len() as u16);
            let (sign, style) = match l.change {
                LinkChange::Added => ("+", add()),
                LinkChange::Removed => ("-", del()),
                LinkChange::Reviewed | LinkChange::Unreviewed => ("~", Style::default()),
            };
            let target = match &l.item {
                Some(it) => format!(
                    "{}  {}",
                    it.key.as_deref().unwrap_or(&it.short_id),
                    it.title
                ),
                None => format!("{} (not in the project)", l.target),
            };
            let project = l
                .project
                .as_ref()
                .map(|p| format!("  [{p}]"))
                .unwrap_or_default();
            let line = Line::from(vec![
                Span::styled(format!("{sign} {} → ", l.link_type), style),
                Span::raw(target),
                Span::styled(project, dim()),
                match l.change {
                    LinkChange::Reviewed => Span::styled("  (reviewed)", dim()),
                    LinkChange::Unreviewed => {
                        Span::styled("  (review removed)", Style::new().fg(Color::Yellow))
                    }
                    LinkChange::Added | LinkChange::Removed => Span::raw(""),
                },
            ]);
            out.extend(mddiff::wrap(&line, room));
        }
    }
}

/// A text compared, as the view shows texts: `rendered` or as written, by lines or words.
fn text_lines(
    out: &mut Vec<Line<'static>>,
    changes: &mut Vec<u16>,
    v: &DiffView,
    t: &TextDiff,
    rendered: bool,
    side: bool,
    width: usize,
) {
    let from = out.len();
    let first = changes.len();
    if rendered || v.words {
        styled_text(out, changes, v, t, rendered, side, width);
    } else {
        written_text(out, changes, t, side, width);
    }
    far_changes(&out[from..], from, changes, first);
}

/// The rows below a stop that are still in sight of it.
const NEAR: u16 = 8;

/// Add stops to `changes` (from its `first`): a changed word far below the last stop, as at
/// the end of a long paragraph, is a stop of its own. `rows` are drawn from row `from` on.
fn far_changes(rows: &[Line], from: usize, changes: &mut Vec<u16>, first: usize) {
    let marked = |row: &Line| {
        // In one running text, added words are only coloured, among words that are not.
        let kept = |s: &Span| s.style.fg.is_none() && !s.content.trim().is_empty();
        row.spans.iter().any(|s| {
            let m = s.style.add_modifier;
            m.contains(Modifier::REVERSED)
                || m.contains(Modifier::CROSSED_OUT)
                || s.style.fg == add().fg && row.spans.iter().any(kept)
        })
    };
    let mut stops = changes.split_off(first).into_iter().peekable();
    let mut last: Option<u16> = None;
    for (k, row) in rows.iter().enumerate() {
        // The pane scrolls no further.
        let Ok(at) = u16::try_from(from + k) else {
            break;
        };
        let known = stops.next_if_eq(&at).is_some();
        let far = last.is_some_and(|l| at - l > NEAR);
        if known || far && marked(row) {
            changes.push(at);
            last = Some(at);
        }
    }
}

/// A text compared as written, by lines.
fn written_text(
    out: &mut Vec<Line<'static>>,
    changes: &mut Vec<u16>,
    t: &TextDiff,
    side: bool,
    width: usize,
) {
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
    as_rendered: bool,
    side: bool,
    width: usize,
) {
    let opts = Options {
        context: v.text_context(),
        ignore_whitespace: v.ignore_whitespace,
    };
    let rendered = || mddiff::compare(&t.old, &t.new, &opts);
    let hunks: Vec<Vec<worddiff::Row>> = if v.words {
        worddiff::compare(&t.old, &t.new, as_rendered, opts.context)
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
            let note = match (as_rendered, v.words) {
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
            let used: usize = row.iter().map(|p| columns(&p.1)).sum();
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

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::ItemSummary;
    use tyr_core::api::diff::Version;

    /// <tyr-item id="7e3b9d16-5f0a-4c82-b6d1-20c8f4a9e573" type="unittest">
    /// Where the terminal UI's diff is limited to a field or ignores white space, it says of an
    /// item what of it did not change and what did.
    /// <tyr-link type="verifies" target="f177fe2e-48e8-4a0b-8699-cf44a8a22a11"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_limited_diff_hides_is_said() {
        let mut v = view(Vec::new(), None);
        let r = v.result.as_mut().unwrap();
        r.items[0].change = ItemChange::Unchanged;
        r.beside = Some(tyr_core::api::diff::beside::Beside {
            asked: vec!["asil".into()],
            items: 1,
            also: 0,
            parts: [("text".to_string(), 1)].into(),
        });
        let shown = |v: &DiffView| -> Vec<String> {
            (lines(v, 100).lines.iter()).map(Line::to_string).collect()
        };
        let said = "No asil of REQ-1 changed (its text did).".to_string();
        assert!(shown(&v).contains(&said), "{:?}", shown(&v));
        v.result.as_mut().unwrap().items.clear();
        v.item = None;
        let all = shown(&v);
        for said in [
            "No asil of an item changed between these versions.",
            "Not shown: 1 item, changed only in text",
        ] {
            assert!(all.iter().any(|l| l == said), "{all:?}");
        }
    }

    /// A view of one item, its fields and text changed as given.
    fn view(fields: Vec<FieldDiff>, text: Option<(&str, &str)>) -> DiffView {
        let version = |label: &str| Version {
            label: label.into(),
            commit: None,
        };
        let mut v = DiffView::new(Some("id".into()), Versions::WorkingTree);
        v.result = Some(DiffResult {
            beside: None,
            narrowed: None,
            not_kept: None,
            test_code: Vec::new(),
            vcs: "git".into(),
            base: version("old"),
            head: version("new"),
            scope: Vec::new(),
            items: vec![ItemDiff {
                item: ItemSummary {
                    id: "id".into(),
                    short_id: "1a2b3c4d".into(),
                    key: Some("REQ-1".into()),
                    item_type: "req".into(),
                    title: "Title".into(),
                    file: "a.md".into(),
                    line: 3,
                    end_line: 5,
                    obsolete: false,
                    project: None,
                },
                change: ItemChange::Modified,
                became: None,
                moved: None,
                formatting_only: false,
                derived: None,
                in_query: None,
                because: None,
                fields,
                links: Vec::new(),
                text_changed: false,
                prose: None,
                stood_in: None,
                options: Options::default(),
                text: text.map(|(old, new)| TextDiff {
                    old: old.into(),
                    new: new.into(),
                    hunks: tyr_core::diff::hunks(old, new, &Options::default()),
                }),
            }],
            last_change: None,
            model: Vec::new(),
            outside: None,
            notes: Vec::new(),
        });
        v
    }

    fn field(name: &str, old: &str, new: &str, markdown: bool) -> FieldDiff {
        FieldDiff {
            name: name.into(),
            old: (!old.is_empty()).then(|| old.into()),
            new: (!new.is_empty()).then(|| new.into()),
            markdown,
            ..FieldDiff::default()
        }
    }

    fn drawn(v: &DiffView, width: u16) -> Vec<String> {
        (lines(v, width).lines.iter().map(mddiff::plain))
            .map(|l| l.trim_end().to_string())
            .collect()
    }

    /// <tyr-item id="9e49577f-19b0-478c-af67-018df8ff7ec2" type="unittest">
    /// The diff pane says of a link whether it was reviewed or its review was removed.
    /// <tyr-link type="verifies" target="fe646c77-3bc7-48a0-8f27-79fede5f5410"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_removed_review_is_drawn() {
        let mut v = view(Vec::new(), None);
        let link = |change, target: &str| tyr_core::api::diff::LinkDiff {
            change,
            link_type: "verifies".into(),
            target: target.into(),
            project: None,
            item: None,
        };
        v.result.as_mut().unwrap().items[0].links = vec![
            link(LinkChange::Reviewed, "a"),
            link(LinkChange::Unreviewed, "b"),
        ];
        let text = drawn(&v, 100).join("\n");
        for line in [
            "~ verifies → a (not in the project)  (reviewed)",
            "~ verifies → b (not in the project)  (review removed)",
        ] {
            assert!(text.contains(line), "{text}");
        }
    }

    /// <tyr-item id="9346e80e-def7-4476-8f57-8fa16fd66a5f" type="unittest">
    /// A long field in the diff pane: its last words are drawn at 160, 100 and 70
    /// columns, wide characters too, and nothing is wider than the pane; a point added to
    /// a list is one added line; the text comes first, then the long fields under their
    /// names, then the short ones, wrapped; hiding the fields hides them all.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
    /// </tyr-item>
    #[test]
    fn long_fields_are_drawn_whole() {
        let many = "The lamp goes out when the relay has opened. ".repeat(5);
        let wide = "水泵应在两秒钟内停止运行并且记录原因".repeat(4);
        let point = "- One.\n- Two *now*.\n- Three.";
        let mut v = view(
            vec![
                field("status", "draft", "approved", false),
                field(
                    "rule",
                    &format!("{many}before"),
                    &format!("{many}after"),
                    true,
                ),
                field(
                    "note",
                    &format!("{wide}开始"),
                    &format!("{wide}结束"),
                    false,
                ),
                field("acceptance", point, &format!("{point}\n- Four."), true),
                field("source", &"a b ".repeat(9), &"c d ".repeat(9), false),
            ],
            Some(("Old text.", "New text.")),
        );
        for width in [160, 100, 70, 40] {
            let d = lines(&v, width);
            assert!(
                d.lines.iter().all(|l| l.width() <= width as usize),
                "{width}"
            );
            let all = drawn(&v, width).join("\n");
            for end in ["before", "after", "开始", "结束", "Four.", "approved"] {
                assert!(all.contains(end), "{end} at {width}: {all}");
            }
            // A stop for each change; more where a value fills many rows.
            assert!(d.changes.len() >= 6, "{width}: {:?}", d.changes);
        }
        v.side_by_side = Some(false);
        let l = drawn(&v, 100);
        let at = |t: &str| {
            l.iter()
                .position(|x| x == t)
                .unwrap_or_else(|| panic!("{t}: {l:?}"))
        };
        let order = ["Text", "rule", "note", "acceptance", "Fields"].map(at);
        assert!(order.is_sorted(), "{order:?}");
        // Rendered where it is Markdown, the point added the only change.
        assert_eq!(
            l[at("acceptance") + 1..at("acceptance") + 5],
            ["  • One.", "  • Two now.", "  • Three.", "+ • Four."]
        );
        v.show.fields = false;
        let l = drawn(&v, 100).join("\n");
        assert!(!l.contains("Four.") && !l.contains("status"), "{l}");
    }

    /// <tyr-item id="6c0f226d-20eb-490a-ad65-dbb8ba64593b" type="unittest">
    /// Text that is not Markdown is drawn as written, also while the diff is rendered.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_plain_value_is_drawn_as_written() {
        let v = view(
            vec![field("note", "a *b*\nc_d_e", "a *b*\nc_d_f", false)],
            None,
        );
        let l = drawn(&v, 60);
        assert_eq!(l[l.len() - 3..], ["  a *b*", "- c_d_e", "+ c_d_f"]);
    }

    /// <tyr-item id="bfd537da-4a77-4438-b827-517d93101f9f" type="unittest">
    /// In a value of 3,000 characters the changed words are stops of their own, by lines
    /// and by words: one at the end, and two far apart; a value all new is one stop.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_far_down_are_stops() {
        let long = "and it goes on for a while ".repeat(111);
        // The word stands at a stop, or a few rows below one: in sight.
        let shows = |v: &DiffView, word: &str| {
            let d = lines(v, 70);
            d.changes.iter().any(|&c| {
                (d.lines[c as usize..].iter().take(NEAR as usize + 1))
                    .any(|l| mddiff::plain(l).contains(word))
            })
        };
        let (old, new) = (format!("{long}first"), format!("{long}last"));
        for words in [false, true] {
            for markdown in [false, true] {
                let mut v = view(vec![field("why", &old, &new, markdown)], None);
                v.words = words;
                assert!(
                    shows(&v, "first") && shows(&v, "last"),
                    "{words} {markdown}"
                );
                let two = (format!("alpha {long}omega"), format!("beta {long}psi"));
                let mut v = view(vec![field("why", &two.0, &two.1, markdown)], None);
                v.words = words;
                for w in ["alpha", "beta", "omega", "psi"] {
                    assert!(shows(&v, w), "{w} {words} {markdown}");
                }
            }
        }
        // More rows than the pane scrolls: no panic.
        let many = "- a point\n".repeat(70_000);
        assert!(
            !lines(&view(vec![field("why", "", &many, false)], None), 70)
                .lines
                .is_empty()
        );
        let added = view(vec![field("why", "", &long, true)], None);
        assert_eq!(lines(&added, 70).changes.len(), 1);
    }
}
