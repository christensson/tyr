//! The Model perspective (8): the model as a reading view, in the words of `tyr model` and
//! `tyr coverage` (ADR 0003). The trace of the item types, the most upstream first, each
//! with the links into it; the coverage rules as sentences with their counts; each item
//! type with its fields; then the link types, event types and sources, external projects, documents, layouts and
//! autolinks. `v` shows tyr-model.yaml as written, at the entry chosen. Nothing is written here: the model is
//! changed with `tyr model --replace` or in the web UI.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{List, ListItem, ListState, Paragraph};

use tyr_core::api::coverage::{self, CoverageArgs, RuleCoverage};
use tyr_core::api::{Snapshot, Workspace};
use tyr_core::diagnostic::Severity;
use tyr_core::model::describe::events::{EventWords, OUT_OF_SCOPE, SourceWords, judged_by};
use tyr_core::model::describe::{FieldMark, field_marks, wording};
use tyr_core::model::done::done_marks;
use tyr_core::model::lines;
use tyr_core::model::shared::Kind;
use tyr_core::model::trace::Part;
use tyr_core::model::{Direction, FieldDef, FieldKind, LinkRule, Model};

use super::app::{App, Mode};
use super::ui::{ACCENT, block};

/// Under this width the outline is hidden, unless `t` shows it (as the tree elsewhere).
pub const OUTLINE_MIN: u16 = 120;
/// From this width a gauge has 10 cells, else 5.
const WIDE_GAUGE: usize = 120;

/// What Enter does on a line of the reading pane.
#[derive(Debug, Clone, PartialEq)]
pub enum Stop {
    /// A coverage rule: Search with the query for its items without the link; `None` when
    /// no query says it (its items are another project's).
    Rule {
        sentence: String,
        query: Option<String>,
        /// How many of its items lack the link.
        missing: usize,
        /// What its row says where it has no items ([`none_words`]).
        none: Option<&'static str>,
        /// Nothing of it could be checked: a project is not available.
        unchecked: Option<String>,
        /// The link rule that asks for it, by its name and which of that name it is in the
        /// file; `None` when it is taken from another project.
        written: Option<(String, usize)>,
    },
    /// An item type's head, with how many items it has: Search with them.
    Type(String, usize),
}

/// An entry of the model's source: of the list `section`, the one of this name (which of
/// several, from 0), or its first.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    section: &'static str,
    name: Option<(String, usize)>,
}

/// A section of the reading pane, as the outline lists it.
#[derive(Debug, Clone)]
pub struct Section {
    pub label: String,
    /// 0 for a section, 1 for an item type under "Item types".
    pub depth: usize,
}

/// A line of the reading pane before it is wrapped to the width.
enum Block {
    Heading(String),
    /// Text wrapped with its later lines indented by `hang`.
    Text {
        spans: Vec<Span<'static>>,
        hang: usize,
    },
    /// The coverage rule at this index of [`Data::rules`].
    Rule(usize),
    /// Rows in aligned columns, indented: a name, a value and its marks.
    Grid(usize, Vec<GridRow>),
    Blank,
}

struct GridRow {
    name: Span<'static>,
    /// The name as written, after `name` when the model shows it otherwise (ADR 0037).
    written: Option<String>,
    value: String,
    marks: String,
}

impl GridRow {
    /// The name column's text: the name, and the written name after it.
    fn name_width(&self) -> usize {
        self.name.content.chars().count()
            + self.written.as_ref().map_or(0, |w| w.chars().count() + 1)
    }
}

struct Entry {
    section: usize,
    stop: Option<usize>,
    block: Block,
}

/// What the perspective shows, computed once per scan (not per frame).
pub struct Data {
    pub sections: Vec<Section>,
    entries: Vec<Entry>,
    pub stops: Vec<Stop>,
    /// The section of each stop.
    pub stop_section: Vec<usize>,
    rules: Vec<RuleCoverage>,
    /// tyr-model.yaml as written, or why it cannot be read.
    pub source: Result<String, String>,
    /// Where its entries stand: read when first asked for.
    lines: OnceCell<Vec<lines::Entry>>,
    /// The model file's name, for the titles.
    pub file: String,
    /// Paths limit the coverage counts.
    pub scoped: bool,
}

impl Data {
    /// What section `k` of the outline shows, with the cursor on `stop` among the coverage
    /// rules, as an entry of the source; `None` for the trace, which is no entry.
    pub fn place(&self, k: usize, stop: usize) -> Option<Place> {
        let s = self.sections.get(k)?;
        if s.depth > 0 {
            return Some(Place {
                section: "items",
                name: Some((s.label.clone(), 0)),
            });
        }
        let section = match s.label.as_str() {
            "Item types" => "items",
            "Coverage rules" | "Link types" => "links",
            "Event types" => "events",
            "Event sources" => "event_sources",
            "External projects" => "externals",
            "Documents" => "documents",
            "Layouts" => "layouts",
            "Autolinks" => "autolinks",
            _ => return None,
        };
        // The rule under the cursor, or the first where it is elsewhere.
        let is_rule = |s: &&Stop| matches!(s, Stop::Rule { .. });
        let rule = (self.stops.get(stop).filter(is_rule))
            .or_else(|| self.stops.iter().find(is_rule))
            .filter(|_| s.label == "Coverage rules");
        let name = match rule {
            Some(Stop::Rule { written, .. }) => Some(written.clone()?),
            _ => None,
        };
        Some(Place { section, name })
    }

    /// The line of the source (from 1) that `place` begins on; `None` when it is not written
    /// in this file, as what is taken from another project.
    pub fn line_of(&self, place: &Place) -> Option<usize> {
        let entries = (self.lines).get_or_init(|| match &self.source {
            Ok(text) => lines::entries(text),
            Err(_) => Vec::new(),
        });
        match &place.name {
            Some((name, nth)) => lines::of_entry(entries, place.section, name, *nth),
            None => (entries.iter().find(|e| e.section == place.section)).map(|e| e.line),
        }
    }
}

/// The Model perspective's state; kept when another perspective is shown.
#[derive(Default)]
pub struct ModelView {
    /// tyr-model.yaml as written instead of the summary (`v`).
    pub source: bool,
    /// The outline shown or hidden by `t`; `None`: by the width.
    pub outline: Option<bool>,
    /// The width last drawn had room for the outline.
    pub wide: Cell<bool>,
    /// The keys go to the outline (Tab), else to the reading pane.
    pub in_outline: bool,
    pub outline_sel: usize,
    /// The stop the cursor is on.
    pub stop: usize,
    /// The first line shown of the summary and of the source.
    pub scroll: Cell<usize>,
    pub source_scroll: Cell<usize>,
    /// The entry `v` opened the source at, marked there; found again after a scan.
    pub place: Option<Place>,
    /// Bring the cursor's stop into view at the next draw.
    pub follow: Cell<bool>,
    /// Show this section at the top at the next draw.
    pub jump: Cell<Option<usize>>,
    /// The reading pane's height and width, as last drawn.
    pub page: Cell<usize>,
    pub width: Cell<usize>,
    /// The stop of each line on screen, as last drawn.
    pub drawn: RefCell<Vec<Option<usize>>>,
    cache: RefCell<Option<(Arc<Snapshot>, Rc<Data>)>>,
}

impl ModelView {
    /// Whether the outline is shown.
    pub fn outline_shown(&self) -> bool {
        self.outline.unwrap_or(self.wide.get())
    }

    /// What to show, computed again only after a scan (a new snapshot).
    pub fn data(&self, ws: &Workspace, paths: &[String]) -> Rc<Data> {
        let mut c = self.cache.borrow_mut();
        if let Some((snap, d)) = c.as_ref()
            && Arc::ptr_eq(snap, ws.snapshot())
        {
            return d.clone();
        }
        let d = Rc::new(compute(ws, paths));
        *c = Some((ws.snapshot().clone(), d.clone()));
        d
    }
}

/// A field's marks as the terminal UI says them ("several" for `multiple`).
pub fn marks_of(f: &FieldDef) -> Vec<&'static str> {
    field_marks(f).into_iter().map(FieldMark::ui_word).collect()
}

fn dim() -> Style {
    Style::new().fg(Color::DarkGray)
}

fn ty(name: &str) -> Span<'static> {
    Span::styled(name.to_string(), Style::new().fg(ACCENT))
}

fn text(s: impl Into<String>) -> Span<'static> {
    Span::raw(s.into())
}

/// `required` or `wanted`.
fn need(s: Severity) -> &'static str {
    match s {
        Severity::Error => "required",
        Severity::Warning => "wanted",
    }
}

/// A field's value column: what it holds, or what it is derived from; a value with a
/// label followed by it in parentheses.
fn value_of(f: &FieldDef) -> String {
    let labelled = |v: &str| match f.labels.get(v) {
        Some(l) => format!("{v} ({l})"),
        None => v.to_string(),
    };
    match (&f.derive, &f.kind) {
        (Some(d), _) => format!("= {}", d.source),
        (None, FieldKind::Enum(v)) => v
            .iter()
            .map(|v| labelled(v))
            .collect::<Vec<_>>()
            .join(" · "),
        (None, FieldKind::Bool) if !f.labels.is_empty() => {
            format!("{} · {}", labelled("true"), labelled("false"))
        }
        (None, k) => k.describe(),
    }
}

/// `of_items`: the fields of an item type, whose items `done` may count.
fn field_rows(fields: &[FieldDef], m: &Model, of_items: bool) -> Vec<GridRow> {
    fields
        .iter()
        .map(|f| {
            let mut marks = marks_of(f);
            if f.derive.is_some() {
                marks.push("derived");
            }
            let mut marks = marks.join(" · ");
            if let Some(l) = &f.autolinks {
                let names = m.autolink_list(l);
                let names = if names.is_empty() {
                    "none".to_string()
                } else {
                    names.join(", ")
                };
                if !marks.is_empty() {
                    marks.push_str(" · ");
                }
                marks.push_str(&format!("autolinks: {names}"));
            }
            if let Some(c) = f.value_case {
                if !marks.is_empty() {
                    marks.push_str(" · ");
                }
                marks.push_str(&format!("values {}", c.name()));
            }
            for mark in done_marks(f, of_items) {
                if !marks.is_empty() {
                    marks.push_str(" · ");
                }
                marks.push_str(&mark);
            }
            // The name as the model shows it, the written name beside it (ADR 0037).
            let shown = f.shown_name(&m.display);
            GridRow {
                written: tyr_core::display::reads_apart(&f.name, &shown).then(|| f.name.clone()),
                name: text(shown.into_owned()),
                value: value_of(f),
                marks,
            }
        })
        .collect()
}

/// For each coverage rule, in the order `tyr coverage` has them, the link rule of the model
/// file that asks for it ([`Stop::Rule`]).
fn asked_by(m: &Model) -> Vec<Option<(String, usize)>> {
    let mut out = Vec::new();
    for (k, l) in m.links.iter().enumerate() {
        let same = |o: &&LinkRule| !o.taken && o.name == l.name;
        let nth = m.links[..k].iter().filter(same).count();
        for _ in [l.require_incoming, l.require_outgoing].iter().flatten() {
            out.push((!l.taken).then(|| (l.name.clone(), nth)));
        }
    }
    out
}

/// Build what the perspective shows from the project as scanned; the coverage counted over
/// `paths` (the TUI's scope), as Check counts it.
fn compute(ws: &Workspace, paths: &[String]) -> Data {
    let p = ws.project();
    let m = &p.model;
    let schema = m.trace();
    let events = EventWords::of(m);
    let mut d = Data {
        sections: Vec::new(),
        entries: Vec::new(),
        stops: Vec::new(),
        stop_section: Vec::new(),
        rules: Vec::new(),
        source: (ws.still_there())
            .and_then(|()| tyr_core::api::edit_model::raw(tyr_core::api::At::In(&m.root)))
            // Lines as an editor counts them, also with lone CR ends.
            .map(|r| tyr_core::diff::in_text_box(&r.text))
            .map_err(|e| e.message),
        lines: OnceCell::new(),
        file: m
            .model_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        scoped: !paths.is_empty(),
    };
    let section = |d: &mut Data, label: &str, depth: usize| {
        d.sections.push(Section {
            label: label.to_string(),
            depth,
        });
        d.sections.len() - 1
    };
    let push = |d: &mut Data, s: usize, block: Block| {
        d.entries.push(Entry {
            section: s,
            stop: None,
            block,
        })
    };
    let stop = |d: &mut Data, s: usize, stop: Stop, block: Block| {
        d.stops.push(stop);
        d.stop_section.push(s);
        d.entries.push(Entry {
            section: s,
            stop: Some(d.stops.len() - 1),
            block,
        })
    };
    let hang = |spans: Vec<Span<'static>>| Block::Text { spans, hang: 4 };

    // The trace: each type, the most upstream first, with the links into it.
    let s = section(&mut d, "Trace", 0);
    let mut about = vec![Span::styled(d.file.clone(), dim())];
    if let Some(id) = &m.id {
        about.push(Span::styled(format!(" · project {id}"), dim()));
    }
    about.push(Span::styled(
        format!(" · version control {}", m.vcs.map_or("none", |v| v.name())),
        dim(),
    ));
    if m.display != tyr_core::display::Display::default() {
        let mut shown = format!(
            " · names {}, values {}",
            m.display.names.name(),
            m.display.values.name()
        );
        if !m.display.words.is_empty() {
            shown.push_str(&format!(", words {}", m.display.words.join(", ")));
        }
        about.push(Span::styled(shown, dim()));
    }
    push(&mut d, s, hang(about));
    push(&mut d, s, Block::Blank);
    push(&mut d, s, Block::Heading("Trace (upstream first)".into()));
    if schema.edges.is_empty() {
        push(
            &mut d,
            s,
            hang(vec![Span::styled(
                "No link rule names types on both sides: nothing to trace.",
                dim(),
            )]),
        );
    }
    for i in schema.layers.order() {
        let t = &schema.types[i];
        push(&mut d, s, hang(vec![text("  "), ty(t)]));
        // The links into it: one line per link name and what the rules ask of it, with
        // the types that write it.
        let mut into: Vec<(&str, String, Vec<&str>)> = Vec::new();
        for e in schema.edges.iter().filter(|e| e.to == *t) {
            for l in &e.links {
                let mut marks: Vec<&str> = l.severity().map(need).into_iter().collect();
                if l.review {
                    marks.push("reviewed");
                }
                let marks = marks.join(" · ");
                match into
                    .iter_mut()
                    .find(|(n, m, _)| *n == l.name && *m == marks)
                {
                    Some((_, _, from)) => from.push(&e.from),
                    None => into.push((&l.name, marks, vec![&e.from])),
                }
            }
        }
        let judged = judged_by(&events, t);
        let n = into.len() + judged.iter().len();
        for (k, (name, marks, from)) in into.into_iter().enumerate() {
            let mut spans = vec![
                Span::styled(if k + 1 == n { "  └ " } else { "  ├ " }, dim()),
                Span::styled(name.to_string(), Style::new().add_modifier(Modifier::BOLD)),
                text(" ← "),
            ];
            for (i, f) in from.iter().enumerate() {
                if i > 0 {
                    spans.push(text(", "));
                }
                spans.push(ty(f));
            }
            if !marks.is_empty() {
                spans.push(Span::styled(format!("   {marks}"), dim()));
            }
            push(&mut d, s, Block::Text { spans, hang: 6 });
        }
        // The rule, no result: Check's Results has those.
        if let Some(by) = judged {
            let spans = vec![Span::styled("  └ ", dim()), text(by)];
            push(&mut d, s, Block::Text { spans, hang: 6 });
        }
    }
    let untraced = schema.untraced();
    if !untraced.is_empty() {
        let mut spans = vec![text("  ")];
        for (k, t) in untraced.iter().enumerate() {
            if k > 0 {
                spans.push(text(", "));
            }
            spans.push(ty(t));
        }
        spans.push(Span::styled("   not traced", dim()));
        push(&mut d, s, Block::Text { spans, hang: 2 });
    }
    // Events are also about types no rule traces, and another project's.
    let mut others: Vec<&str> = untraced.clone();
    for t in events.iter().flat_map(|e| &e.targets) {
        if !schema.types.contains(t) && !others.contains(&t.as_str()) {
            others.push(t);
        }
    }
    for t in others {
        if let Some(by) = judged_by(&events, t) {
            push(&mut d, s, hang(vec![text("  "), ty(t)]));
            let spans = vec![Span::styled("  └ ", dim()), text(by)];
            push(&mut d, s, Block::Text { spans, hang: 6 });
        }
    }
    let any: Vec<&str> = (m.links.iter())
        .filter(|l| l.from.is_empty() || l.to.is_empty())
        .map(|l| l.name.as_str())
        .fold(Vec::new(), |mut v, n| {
            if !v.contains(&n) {
                v.push(n);
            }
            v
        });
    if !any.is_empty() {
        push(
            &mut d,
            s,
            hang(vec![Span::styled(
                format!("  Links allowed from or to any type: {}", any.join(", ")),
                dim(),
            )]),
        );
    }

    // The coverage rules, with their counts.
    push(&mut d, s, Block::Blank);
    let s = section(&mut d, "Coverage rules", 0);
    push(&mut d, s, Block::Heading("Coverage rules".into()));
    let args = CoverageArgs {
        paths: paths.to_vec(),
        summary: true,
        ..CoverageArgs::default()
    };
    match coverage::run(ws, &args) {
        Err(e) => push(
            &mut d,
            s,
            hang(vec![Span::styled(
                format!("  {}", e.message),
                Style::new().fg(Color::Red),
            )]),
        ),
        Ok(r) if r.rules.is_empty() => push(
            &mut d,
            s,
            hang(vec![Span::styled(
                "  No coverage rules: `tyr check` reports no missing links.",
                dim(),
            )]),
        ),
        Ok(r) => {
            let asked = asked_by(m);
            for (k, rule) in r.rules.into_iter().enumerate() {
                let o = rule.obligation();
                stop(
                    &mut d,
                    s,
                    Stop::Rule {
                        sentence: rule.sentence.clone(),
                        query: (rule.uncovered_query.clone()).or_else(|| o.uncovered_query()),
                        missing: rule.total - rule.covered,
                        none: none_words(&rule, !paths.is_empty()),
                        written: asked.get(k).cloned().flatten(),
                        unchecked: rule.not_checked().then(|| rule.unavailable.join(", ")),
                    },
                    Block::Rule(k),
                );
                for line in rule.note_lines() {
                    push(&mut d, s, exception(line));
                }
                d.rules.push(rule);
            }
        }
    }
    for o in m.exceptions_only() {
        push(
            &mut d,
            s,
            hang(vec![Span::styled(
                format!(
                    "  {}: not required (off); `tyr events` reads its exceptions",
                    o.not_required()
                ),
                dim(),
            )]),
        );
        for (k, x) in o.exceptions.iter().enumerate() {
            push(&mut d, s, exception(x.line(k)));
        }
    }
    let mut reviewed: Vec<&str> = Vec::new();
    for l in m.links.iter().filter(|l| l.review) {
        if !reviewed.contains(&l.name.as_str()) {
            reviewed.push(&l.name);
        }
    }
    if !reviewed.is_empty() {
        let quiet: Vec<String> = (m.items.iter())
            .flat_map(|t| {
                (t.fields.iter())
                    .filter(|f| !f.suspect)
                    .map(move |f| format!("{}.{}", t.name, f.name))
            })
            .collect();
        let mut line = format!(
            "  Reviewed: {}. A change to a link's target makes it suspect until `tyr review` confirms it.",
            reviewed.join(", ")
        );
        if !quiet.is_empty() {
            line.push_str(&format!(" Changes to {} do not count.", quiet.join(", ")));
        }
        push(&mut d, s, hang(vec![Span::styled(line, dim())]));
    }

    // Each item type with its fields.
    push(&mut d, s, Block::Blank);
    let s = section(&mut d, "Item types", 0);
    push(&mut d, s, Block::Heading("Item types".into()));
    for t in &m.items {
        let s = section(&mut d, &t.name, 1);
        let n = (p.items.iter())
            .filter(|it| !it.obsolete && it.item_type == t.name)
            .count();
        let mut head = vec![
            Span::styled(
                t.name.clone(),
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
            text(format!("  {n} item{}", crate::render::plural(n))),
        ];
        let mut place = Vec::new();
        if !t.files.is_empty() {
            place.push(t.files.join(", "));
        }
        if !t.paths.is_empty() {
            place.push(format!("under {}", t.paths.join(", ")));
        }
        if !place.is_empty() {
            head.push(Span::styled(format!("  {}", place.join(" · ")), dim()));
        }
        stop(
            &mut d,
            s,
            Stop::Type(t.name.clone(), n),
            Block::Text {
                spans: [vec![text("  ")], head].concat(),
                hang: 4,
            },
        );
        // The links from and to it, as the trace has them: one per link name, direction
        // and what the rules ask, with the types at the other end.
        let mut links: Vec<(&str, &str, String, Vec<&str>)> = Vec::new();
        for e in &schema.edges {
            for l in &e.links {
                for (from, arrow) in [(true, "→"), (false, "←")] {
                    let (here, other) = if from {
                        (&e.from, &e.to)
                    } else {
                        (&e.to, &e.from)
                    };
                    if *here != t.name {
                        continue;
                    }
                    let mut marks: Vec<&str> = if from { l.outgoing } else { l.incoming }
                        .map(need)
                        .into_iter()
                        .collect();
                    if l.review {
                        marks.push("reviewed");
                    }
                    let marks = if marks.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", marks.join(", "))
                    };
                    match (links.iter_mut())
                        .find(|(n, a, m, _)| *n == l.name && *a == arrow && *m == marks)
                    {
                        Some((_, _, _, others)) => others.push(other),
                        None => links.push((&l.name, arrow, marks, vec![other])),
                    }
                }
            }
        }
        let links: Vec<String> = (links.into_iter())
            .map(|(n, a, m, others)| format!("{n} {a} {}{m}", others.join(", ")))
            .collect();
        let mut detail = Vec::new();
        if !links.is_empty() {
            detail.push(format!("links {}", links.join(" · ")));
        }
        if let Some(tp) = &t.template {
            detail.push(format!("template {}", m.rel_path(tp)));
        }
        if let Some(ti) = &t.title {
            detail.push(format!("title from {}", ti.describe()));
        }
        if let Some(w) = wording(t) {
            detail.push(format!("wording (--strict): {w}"));
        }
        if t.selection {
            detail.push("selection: the items its lists and tables name".into());
        }
        if t.test_function {
            detail.push("test_function: in source code each stands at a test function".into());
        }
        detail.extend(m.taken_words(Kind::Item, &t.name));
        for line in detail {
            push(
                &mut d,
                s,
                Block::Text {
                    spans: vec![Span::styled(format!("    {line}"), dim())],
                    hang: 6,
                },
            );
        }
        if !t.fields.is_empty() {
            push(&mut d, s, Block::Grid(4, field_rows(&t.fields, m, true)));
        }
    }

    // The link types.
    push(&mut d, s, Block::Blank);
    let s = section(&mut d, "Link types", 0);
    push(&mut d, s, Block::Heading("Link types".into()));
    let side = |v: &Vec<String>| {
        if v.is_empty() {
            "any".to_string()
        } else {
            v.join(", ")
        }
    };
    let rows = (m.links.iter())
        .map(|l| {
            let mut marks = vec![if l.direction == Direction::Up {
                "target upstream".to_string()
            } else {
                "target downstream".to_string()
            }];
            for (dir, req, incoming) in [
                ("incoming", l.require_incoming, true),
                ("outgoing", l.require_outgoing, false),
            ] {
                match req {
                    Some(r) => marks.push(format!("{dir} {}", need(r))),
                    None if l.exceptions(incoming).is_empty() => {}
                    None => marks.push(format!("{dir} not required (off)")),
                }
            }
            if l.review {
                marks.push("reviewed".into());
            }
            if l.outside_selection {
                marks.push("outside selection".into());
            }
            if l.taken {
                marks.extend(m.taken_words(Kind::Link, &l.name));
            }
            GridRow {
                name: Span::styled(l.name.clone(), Style::new().add_modifier(Modifier::BOLD)),
                written: None,
                value: format!("{} → {}", side(&l.from), side(&l.to)),
                marks: marks.join(" · "),
            }
        })
        .collect();
    push(&mut d, s, Block::Grid(2, rows));

    // What the model says of events, as `tyr model` does.
    let named = |name: &str, head: String| {
        let rest = head.strip_prefix(name).unwrap_or_default().to_string();
        let bold = Style::new().fg(ACCENT).add_modifier(Modifier::BOLD);
        hang(vec![
            text("  "),
            Span::styled(name.to_string(), bold),
            Span::styled(rest, dim()),
        ])
    };
    let detail = |line: String, by: usize| Block::Text {
        spans: vec![Span::styled(format!("{}{line}", " ".repeat(by)), dim())],
        hang: by + 2,
    };
    if !events.is_empty() {
        push(&mut d, s, Block::Blank);
        let s = section(&mut d, "Event types", 0);
        push(&mut d, s, Block::Heading("Event types".into()));
        for (e, def) in events.iter().zip(&m.events) {
            push(&mut d, s, named(&e.name, e.head()));
            if let Some(o) = e.outcome_words() {
                push(&mut d, s, detail(format!("outcome {o}"), 4));
            }
            if let Some(c) = e.counts() {
                push(&mut d, s, detail(c, 4));
            }
            push(&mut d, s, Block::Grid(4, field_rows(&def.fields, m, false)));
            if !e.out_of_scope.is_empty() {
                push(&mut d, s, detail(format!("{OUT_OF_SCOPE}:"), 4));
            }
            for l in e.scope_lines() {
                push(&mut d, s, detail(l, 6));
            }
        }
    }
    if !m.event_sources.is_empty() {
        push(&mut d, s, Block::Blank);
        let s = section(&mut d, "Event sources", 0);
        push(&mut d, s, Block::Heading("Event sources".into()));
        for (e, def) in SourceWords::of(m).iter().zip(&m.event_sources) {
            push(&mut d, s, named(&e.name, e.head()));
            if let Some(x) = e.expected() {
                push(&mut d, s, detail(x, 4));
            }
            push(&mut d, s, Block::Grid(4, field_rows(&def.fields, m, false)));
        }
    }

    if !m.externals.is_empty() {
        push(&mut d, s, Block::Blank);
        let s = section(&mut d, "External projects", 0);
        push(&mut d, s, Block::Heading("External projects".into()));
        let rows = (m.externals.iter())
            .map(|e| GridRow {
                name: ty(&e.id),
                written: None,
                value: e
                    .path
                    .as_ref()
                    .map(|p| format!("at {p}"))
                    .unwrap_or_default(),
                marks: {
                    let mut marks = Vec::new();
                    if e.readonly {
                        marks.push("read-only from here".to_string());
                    }
                    if let Some(u) = &e.url {
                        marks.push(format!("from {u}"));
                    }
                    if let Some(v) = &e.version {
                        marks.push(format!("at version {v}"));
                    }
                    let takes = m.takes_words(&e.id);
                    if !takes.is_empty() {
                        marks.push(format!("takes {takes}"));
                    }
                    marks.extend(m.left_out(&e.id));
                    marks.join(" · ")
                },
            })
            .collect();
        push(&mut d, s, Block::Grid(2, rows));
    }
    let docs = &m.documents;
    if !docs.fields.is_empty() {
        push(&mut d, s, Block::Blank);
        let s = section(&mut d, "Documents", 0);
        push(&mut d, s, Block::Heading("Documents (tyr-doc)".into()));
        if !docs.paths.is_empty() {
            push(
                &mut d,
                s,
                hang(vec![Span::styled(
                    format!("    required fields under {}", docs.paths.join(", ")),
                    dim(),
                )]),
            );
        }
        push(
            &mut d,
            s,
            Block::Grid(4, field_rows(&docs.fields, m, false)),
        );
    }
    if !m.layouts.is_empty() {
        push(&mut d, s, Block::Blank);
        let s = section(&mut d, "Layouts", 0);
        push(&mut d, s, Block::Heading("Layouts (document view)".into()));
        for l in &m.layouts {
            let mut spans = vec![
                text("  "),
                Span::styled(l.name.clone(), Style::new().add_modifier(Modifier::BOLD)),
            ];
            if !l.paths.is_empty() {
                spans.push(Span::styled(
                    format!("  default under {}", l.paths.join(", ")),
                    dim(),
                ));
            }
            push(&mut d, s, Block::Text { spans, hang: 4 });
            let rows = (l.items.iter())
                .map(|(t, r)| {
                    let places: Vec<String> = [
                        ("left", &r.left),
                        ("right", &r.right),
                        ("before", &r.before),
                        ("after", &r.after),
                    ]
                    .iter()
                    .filter(|(_, v)| !v.is_empty())
                    .map(|(p, v)| format!("{p}: {}", v.join(", ")))
                    .collect();
                    GridRow {
                        name: ty(t),
                        written: None,
                        value: places.join("; "),
                        marks: String::new(),
                    }
                })
                .collect();
            push(&mut d, s, Block::Grid(4, rows));
        }
    }
    if !m.autolinks.is_empty() {
        push(&mut d, s, Block::Blank);
        let s = section(&mut d, "Autolinks", 0);
        push(&mut d, s, Block::Heading("Autolinks".into()));
        let rows = (m.autolinks.specs())
            .map(|a| GridRow {
                name: text(a.name.clone()),
                written: None,
                value: format!("{} → {}", a.pattern, a.url),
                marks: a
                    .text
                    .as_ref()
                    .map(|t| format!("text {t}"))
                    .unwrap_or_default(),
            })
            .collect();
        push(&mut d, s, Block::Grid(2, rows));
    }
    d
}

/// A line about an exception, under its rule.
fn exception(line: String) -> Block {
    Block::Text {
        spans: vec![Span::styled(format!("    {line}"), dim())],
        hang: 8,
    }
}

/// Spans wrapped to `width` columns, the later lines indented by `hang`: whole words where
/// they fit, a word longer than a line cut.
fn wrap(spans: &[Span<'static>], width: usize, hang: usize) -> Vec<Vec<Span<'static>>> {
    let width = width.max(hang + 8);
    let mut lines: Vec<Vec<Span<'static>>> = vec![Vec::new()];
    let mut used = 0;
    for sp in spans {
        for piece in sp.content.split_inclusive(' ') {
            let mut piece = piece.to_string();
            let start = if lines.len() == 1 { 0 } else { hang };
            let word = piece.trim_end().chars().count();
            // To the next line when it does not fit and the line holds something.
            if used + word > width && used > start {
                lines.push(vec![Span::raw(" ".repeat(hang))]);
                used = hang;
                piece = piece.trim_start().to_string();
            }
            // Longer than a whole line: cut.
            while used + piece.trim_end().chars().count() > width {
                let room = width.saturating_sub(used).max(1);
                let head: String = piece.chars().take(room).collect();
                piece = piece.chars().skip(room).collect();
                if let Some(l) = lines.last_mut() {
                    l.push(Span::styled(head, sp.style));
                }
                lines.push(vec![Span::raw(" ".repeat(hang))]);
                used = hang;
            }
            if !piece.is_empty() {
                used += piece.chars().count();
                if let Some(l) = lines.last_mut() {
                    l.push(Span::styled(piece, sp.style));
                }
            }
        }
    }
    // A line's last space is not part of its width.
    for l in &mut lines {
        if let Some(last) = l.last_mut() {
            let t = last.content.trim_end().to_string();
            last.content = t.into();
        }
    }
    lines
}

/// The width of spans, in characters.
fn chars(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.content.chars().count()).sum()
}

/// What is said of a rule without items, in Check and Model; `None` where it has some.
/// `scoped`: they are counted in the paths given.
pub(super) fn none_words(r: &RuleCoverage, scoped: bool) -> Option<&'static str> {
    (r.total == 0).then(|| match (r.none_needed(), scoped) {
        (true, _) => "no item needs it",
        (_, true) => "none in scope",
        _ => "none written yet",
    })
}

/// A rule's count, gauge and what is not linked, as `tyr coverage` says them.
fn rule_stats(r: &RuleCoverage, cells: usize, scoped: bool) -> Vec<Span<'static>> {
    let o = r.obligation();
    let warn = r.severity == Severity::Warning;
    let mut out = vec![Span::styled(format!("{:<8}  ", o.severity_word()), dim())];
    if r.not_checked() {
        out.push(Span::styled("not checked", Style::new().fg(Color::Yellow)));
        return out;
    }
    if let Some(none) = none_words(r, scoped) {
        out.push(Span::styled(none, dim()));
        return out;
    }
    let accepted = r.known() == r.missing();
    let short = Style::new().fg(match warn || accepted {
        true => Color::Yellow,
        false => Color::Red,
    });
    let full = r.covered == r.total;
    out.push(Span::styled(
        format!("{}/{} ", r.covered, r.total),
        if full { Style::new() } else { short },
    ));
    let on = if full {
        cells
    } else {
        (r.covered * cells / r.total).min(cells - 1)
    };
    out.push(Span::raw("█".repeat(on)));
    out.push(Span::styled("░".repeat(cells - on), short));
    if !full {
        out.push(Span::styled(
            format!(
                " {} not linked{}",
                r.missing(),
                tyr_core::api::known_gaps::of_missing(r.missing(), r.known())
            ),
            short,
        ));
    }
    out
}

/// The sentence of a rule, its types and links styled.
fn sentence_spans(r: &RuleCoverage) -> Vec<Span<'static>> {
    r.obligation()
        .parts()
        .into_iter()
        .map(|p| match p {
            Part::Text(t) => text(t),
            Part::Type(t) => ty(&t),
            Part::Link(l) => Span::styled(l, Style::new().add_modifier(Modifier::BOLD)),
        })
        .collect()
}

/// A line laid out: its spans, its stop and its section.
pub struct Laid {
    pub line: Line<'static>,
    pub stop: Option<usize>,
    pub section: usize,
}

/// The summary laid out for a pane `width` columns wide.
pub fn lay(d: &Data, width: usize) -> Vec<Laid> {
    let cells = if width >= WIDE_GAUGE { 10 } else { 5 };
    let stats: Vec<Vec<Span<'static>>> = d
        .rules
        .iter()
        .map(|r| rule_stats(r, cells, d.scoped))
        .collect();
    let stats_w = stats.iter().map(|s| chars(s)).max().unwrap_or(0);
    let sentence_w = (d.rules.iter())
        .map(|r| r.sentence.chars().count())
        .max()
        .unwrap_or(0);
    // The sentences in a column, the counts beside them while 30 columns are left.
    let beside = width >= stats_w + 2 + 2 + 50;
    let col = if beside {
        sentence_w.min(width - stats_w - 4)
    } else {
        width.saturating_sub(2)
    };
    let mut out = Vec::new();
    for e in &d.entries {
        let mut add = |spans: Vec<Span<'static>>| {
            out.push(Laid {
                line: Line::from(spans),
                stop: e.stop,
                section: e.section,
            })
        };
        match &e.block {
            Block::Blank => add(Vec::new()),
            Block::Heading(h) => add(vec![Span::styled(
                h.clone(),
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD),
            )]),
            Block::Text { spans, hang } => {
                for l in wrap(spans, width, *hang) {
                    add(l);
                }
            }
            Block::Rule(k) => {
                let lines = wrap(&sentence_spans(&d.rules[*k]), col, 2);
                let n = lines.len();
                for (i, mut l) in lines.into_iter().enumerate() {
                    l.insert(0, text("  "));
                    if beside && i == 0 {
                        let pad = (col + 2).saturating_sub(chars(&l)) + 2;
                        l.push(text(" ".repeat(pad)));
                        l.extend(stats[*k].clone());
                    }
                    add(l);
                    if !beside && i + 1 == n {
                        add([vec![text("      ")], stats[*k].clone()].concat());
                    }
                }
            }
            Block::Grid(indent, rows) => {
                let name_w = rows.iter().map(GridRow::name_width).max().unwrap_or(0);
                // The values' column as wide as the longest value up to 40 columns: a longer
                // one has its marks under it.
                let value_w = (rows.iter())
                    .map(|r| r.value.chars().count())
                    .filter(|&n| n <= 40)
                    .max()
                    .unwrap_or(0);
                let at = indent + name_w + 2;
                let room = width.saturating_sub(at).max(12);
                // The marks in a column of their own where the row fits on one line; else
                // under the value.
                for r in rows {
                    let one_line = r.value.chars().count() <= value_w
                        && at + value_w + 3 + r.marks.chars().count() <= width;
                    let pad = " ".repeat(name_w - r.name_width() + 2);
                    let value = wrap(&[text(r.value.clone())], room, 2);
                    for (i, mut l) in value.into_iter().enumerate() {
                        let mut line = if i == 0 {
                            let mut l = vec![text(" ".repeat(*indent)), r.name.clone()];
                            if let Some(w) = &r.written {
                                l.push(Span::styled(format!(" {w}"), dim()));
                            }
                            l.push(text(pad.clone()));
                            l
                        } else {
                            vec![text(" ".repeat(at))]
                        };
                        let last = i == 0 && one_line;
                        line.append(&mut l);
                        if last && !r.marks.is_empty() {
                            let gap = value_w.saturating_sub(r.value.chars().count()) + 3;
                            line.push(Span::styled(
                                format!("{}{}", " ".repeat(gap), r.marks),
                                dim(),
                            ));
                        }
                        add(line);
                    }
                    if !one_line && !r.marks.is_empty() {
                        for l in wrap(&[Span::styled(r.marks.clone(), dim())], room, 0) {
                            add([vec![text(" ".repeat(at))], l].concat());
                        }
                    }
                }
            }
        }
    }
    out
}

/// The Model perspective: the outline at the left, while shown, and the summary or the
/// source.
pub fn draw(f: &mut Frame, app: &App, area: Rect) {
    let m = &app.model;
    let d = app.model_data();
    m.wide.set(area.width >= OUTLINE_MIN);
    let area = if m.outline_shown() {
        let w = (area.width * 22 / 100).clamp(20.min(area.width), 30);
        let [o, rest] =
            Layout::horizontal([Constraint::Length(w), Constraint::Min(20)]).areas(area);
        draw_outline(f, app, &d, o);
        rest
    } else {
        area
    };
    if m.source {
        draw_source(f, app, &d, area);
    } else {
        draw_summary(f, app, &d, area);
    }
}

fn browsing(app: &App) -> bool {
    matches!(app.mode, Mode::Browse)
}

fn draw_outline(f: &mut Frame, app: &App, d: &Data, area: Rect) {
    let m = &app.model;
    let active = m.in_outline && browsing(app);
    let b = block(" Outline ", active);
    let width = (b.inner(area).width as usize).saturating_sub(1);
    let rows: Vec<ListItem> = (d.sections.iter())
        .map(|s| {
            let label = format!("{}{}", "  ".repeat(s.depth), s.label);
            let label: String = if label.chars().count() > width {
                let t: String = label.chars().take(width.saturating_sub(1)).collect();
                format!("{t}…")
            } else {
                label
            };
            ListItem::new(Line::styled(
                label,
                if s.depth == 0 {
                    Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(ACCENT)
                },
            ))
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
    let sel = m.outline_sel.min(d.sections.len().saturating_sub(1));
    let mut state = ListState::default().with_selected(Some(sel));
    f.render_stateful_widget(list, area, &mut state);
    app.hits.borrow_mut().left = Some((area.inner(Margin::new(1, 1)), state.offset()));
}

fn draw_summary(f: &mut Frame, app: &App, d: &Data, area: Rect) {
    let m = &app.model;
    let active = !m.in_outline && browsing(app);
    let b = block(
        vec![
            Span::raw(" Model "),
            Span::styled(format!("· {} · v source ", d.file), dim()),
        ],
        active,
    );
    let inner = b.inner(area);
    f.render_widget(b, area);
    // One column at the left for the cursor's mark.
    let width = (inner.width as usize).saturating_sub(1);
    // Reflowed to another width: the cursor's rule or type stays in view.
    if m.width.replace(width) != width {
        m.follow.set(true);
    }
    let laid = lay(d, width);
    let h = inner.height as usize;
    m.page.set(h);
    let max = laid.len().saturating_sub(h);
    let mut top = m.scroll.get().min(max);
    // After a scan that took rules or types away: on the last one left.
    let cur = m.stop.min(d.stops.len().saturating_sub(1));
    if let Some(s) = m.jump.take() {
        top = laid
            .iter()
            .position(|l| l.section >= s)
            .unwrap_or(0)
            .min(max);
    } else if m.follow.get() {
        let at: Vec<usize> = (0..laid.len())
            .filter(|&i| laid[i].stop == Some(cur))
            .collect();
        if let (Some(&first), Some(&last)) = (at.first(), at.last()) {
            if first < top {
                top = first;
            } else if last >= top + h {
                top = (last + 1 - h).min(first);
            }
        }
    }
    m.follow.set(false);
    m.scroll.set(top);
    let shown: Vec<&Laid> = laid.iter().skip(top).take(h).collect();
    *m.drawn.borrow_mut() = shown.iter().map(|l| l.stop).collect();
    let lines: Vec<Line> = shown
        .iter()
        .map(|l| {
            let on = l.stop.is_some() && l.stop == Some(cur);
            let mut spans = vec![if on {
                Span::styled("›", Style::new().fg(ACCENT).add_modifier(Modifier::BOLD))
            } else {
                Span::raw(" ")
            }];
            spans.extend(l.line.spans.iter().cloned());
            let line = Line::from(spans);
            if on && active {
                line.patch_style(Style::new().bg(Color::DarkGray))
            } else {
                line
            }
        })
        .collect();
    f.render_widget(Paragraph::new(lines), inner);
    app.hits.borrow_mut().text = Some(inner);
}

fn draw_source(f: &mut Frame, app: &App, d: &Data, area: Rect) {
    let m = &app.model;
    let active = !m.in_outline && browsing(app);
    let b = block(
        vec![
            Span::raw(format!(" {} as written ", d.file)),
            Span::styled("· read-only · v summary ", dim()),
        ],
        active,
    );
    let inner = b.inner(area);
    let text = match &d.source {
        Ok(t) => t.clone(),
        Err(e) => e.clone(),
    };
    let h = inner.height as usize;
    m.page.set(h);
    let n = text.lines().count();
    let top = m.source_scroll.get().min(n.saturating_sub(h));
    m.source_scroll.set(top);
    let at = m.place.as_ref().and_then(|p| d.line_of(p));
    let lines: Vec<Line> = text
        .lines()
        .enumerate()
        .skip(top)
        .take(h)
        .map(|(i, l)| {
            let line = Line::from(vec![
                Span::styled(format!("{:>4} ", i + 1), dim()),
                Span::raw(l.to_string()),
            ]);
            match at == Some(i + 1) {
                true => line.patch_style(Style::new().bg(Color::DarkGray).fg(Color::Reset)),
                false => line,
            }
        })
        .collect();
    f.render_widget(Paragraph::new(lines).block(b), area);
    app.hits.borrow_mut().text = Some(inner);
}
