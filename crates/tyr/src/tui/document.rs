//! The Document perspective: one file read as a document, its items marked in the margin
//! with the fields its layout names beside them, and an outline of its headings and items.

use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::api::Workspace;
use tyr_core::api::document::{Document, LaidItem, Page, Part, lay_item, lay_item_shown};
use tyr_core::graph::{ItemRef, value_text};
use tyr_core::model::WebLink;
use tyr_core::refs::Row;

const ACCENT: Color = Color::Cyan;
/// The widest left margin; longer values are cut.
const MAX_MARGIN: usize = 18;

/// The open document and how it is shown.
pub struct DocView {
    /// The project the file belongs to (0: this one).
    pub project: usize,
    pub doc: Document,
    /// Hide the text outside items (`i`).
    pub items_only: bool,
    /// The first row shown.
    pub scroll: usize,
    /// The selected row of the outline.
    pub outline_sel: usize,
    /// Which of the focused item's places in the document is meant, where several lists or
    /// tables show it: 0 the first ([`DocView::row_of`]).
    pub nth: usize,
    /// The item last scrolled into view, to notice when the focus moves.
    pub shown: Option<ItemRef>,
    /// Opened though it holds no item to focus: it stays open until the focus moves.
    pub kept: bool,
    /// The size of the document's text area as last drawn: (width, height).
    pub size: Cell<(u16, u16)>,
    /// Item pane below the document instead of beside it (`s`); `None`: by the width.
    pub below: Option<bool>,
    /// Whether the last draw, by the width alone, put the Item pane below.
    pub below_by_width: Cell<bool>,
    /// The item each reference of a `<tyr-list>` in the text names, by the reference's
    /// index in the project's references (`None`: no such item).
    pub listed: Vec<(usize, Option<ItemRef>)>,
    /// The file's path and when it last changed as read, so that a change to a file the
    /// walk does not watch (one without items) shows within a look (ADR 0030).
    pub stamp: (std::path::PathBuf, Option<(std::time::SystemTime, u64)>),
}

/// When `path` last changed and its length, `None` when it cannot be looked at.
pub fn file_stamp(path: &std::path::Path) -> Option<(std::time::SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// What following a link written in the prose of `from` (project-relative, of project
/// `project`) does, as an address [`crate::tui::app::App::follow`] takes: a web address
/// (http, https, mailto) as it is, a Markdown file of the project as `tyr-doc:ANCHOR#PATH`,
/// a reference's `tyr:` as it is; anything else `tyr-none:WHY`.
pub fn link_value(ws: &Workspace, project: usize, from: &str, url: &str) -> String {
    let url = url.trim();
    if url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("mailto:")
        || url.starts_with("tyr:")
    {
        return url.to_string();
    }
    let Some((path, anchor)) = tyr_core::markdown::link_target(from, url) else {
        let address = url.split(['#', '?']).next().unwrap_or_default();
        let scheme = address
            .find(':')
            .is_some_and(|c| !address[..c].contains('/'));
        return match () {
            _ if address.is_empty() => "tyr-none:the link has no address".to_string(),
            _ if scheme => format!(
                "tyr-none:{url} is not a web address or a file: tyr opens http, https and mailto"
            ),
            _ => format!("tyr-none:{url} leads out of the project"),
        };
    };
    let snap = ws.snapshot();
    let w = snap.world();
    let Some(m) = w.member(project) else {
        return format!("tyr-none:the project of {from} is not available");
    };
    let model = &m.project.model;
    let full = model.root.join(&path);
    if full.is_dir() {
        return format!("tyr-none:{path} is a folder: tyr opens Markdown files");
    }
    if !full.is_file() {
        return format!("tyr-none:no file {path}");
    }
    if !model
        .file_type_for(&full)
        .is_some_and(|ft| ft.is_markdown())
    {
        return format!("tyr-none:{path} is not a Markdown file: tyr opens only those");
    }
    // The anchor first: a slug holds no `#`, a file name may.
    format!("tyr-doc:{}#{path}", anchor.unwrap_or_default())
}

/// A row of the outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutlineRow {
    /// A file tyr reads as a document; the open one is unfolded. `refs`: for a file that
    /// holds no items, the references in it.
    File {
        path: String,
        open: bool,
        refs: Option<usize>,
    },
    /// A heading of the open document's text, by its line in the file.
    Heading {
        level: usize,
        text: String,
        line: usize,
    },
    Item(ItemRef),
    /// An item a `<tyr-list>` of the open document shows: not held there.
    Listed(ItemRef),
}

/// The rows of the outline `rows` that show `r`, held or listed.
pub fn places_of(rows: &[OutlineRow], r: ItemRef) -> impl Iterator<Item = usize> {
    let at = move |row: &OutlineRow| *row == OutlineRow::Item(r) || *row == OutlineRow::Listed(r);
    (rows.iter().enumerate()).filter_map(move |(k, row)| at(row).then_some(k))
}

/// A document laid out for a width.
#[derive(Default, Clone)]
pub struct Laid {
    pub lines: Vec<Line<'static>>,
    /// Each item shown, with its first and last row.
    pub items: Vec<(ItemRef, usize, usize)>,
    /// Rows where text starting at a line of the file begins (for headings).
    pub anchors: Vec<(usize, usize)>,
    /// The blocks of prose shown (a Markdown document's), in order: what choose mode
    /// (`V`) chooses from.
    pub blocks: Vec<LaidBlock>,
    /// The links of the prose as drawn: row, first and last column (exclusive), and the
    /// address a click follows ([`link_value`]).
    pub links: Vec<(usize, u16, u16, String)>,
}

/// A top-level block of a document's prose as laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LaidBlock {
    /// The text part it is in (an index into the document's parts).
    pub part: usize,
    /// Its index among the part's blocks ([`DocView::blocks`]).
    pub block: usize,
    /// Its first row and last row.
    pub rows: (usize, usize),
}

impl DocView {
    pub fn open(ws: &Workspace, project: usize, file: &str) -> anyhow::Result<DocView> {
        let snap = ws.snapshot();
        let w = snap.world();
        let Some(m) = w.member(project) else {
            anyhow::bail!("the project of {file} is not available");
        };
        let doc = tyr_core::api::document::document(&w, project, file)?;
        let listed = doc
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Listed { r } => Some(*r),
                _ => None,
            })
            .map(|r| {
                let rf = &m.project.refs[r];
                let target =
                    match tyr_core::refs::target_in(&w, project, &rf.target, rf.project.as_deref())
                    {
                        tyr_core::refs::Target::Found { item, .. } => Some(item),
                        _ => None,
                    };
                (r, target)
            })
            .collect();
        Ok(DocView {
            listed,
            project,
            doc,
            items_only: false,
            scroll: 0,
            outline_sel: 0,
            nth: 0,
            shown: None,
            kept: false,
            size: Cell::new((80, 20)),
            below: None,
            below_by_width: Cell::new(false),
            stamp: {
                let path = m.project.model.root.join(file);
                let stamp = file_stamp(&path);
                (path, stamp)
            },
        })
    }

    /// Read the file again (after a rescan), keeping how it is shown.
    pub fn reopen(&mut self, ws: &Workspace) -> anyhow::Result<()> {
        let mut fresh = DocView::open(ws, self.project, &self.doc.file)?;
        fresh.items_only = self.items_only;
        fresh.kept = self.kept;
        fresh.scroll = self.scroll;
        fresh.below = self.below;
        fresh.size.set(self.size.get());
        fresh.below_by_width.set(self.below_by_width.get());
        *self = fresh;
        Ok(())
    }

    /// The top-level blocks of text part `part` that may be chosen (front matter may not),
    /// by [`tyr_core::markdown::blocks`]; none in a file that is not Markdown.
    pub fn blocks(&self, part: usize) -> Vec<tyr_core::markdown::Block> {
        match self.doc.parts.get(part) {
            Some(Part::Text { text, .. }) if self.doc.markdown => {
                (tyr_core::markdown::blocks(text).into_iter())
                    .filter(|b| b.kind != tyr_core::markdown::BlockKind::FrontMatter)
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The item reference `r` of a list names, if there is one.
    pub fn listed_item(&self, r: usize) -> Option<ItemRef> {
        self.listed
            .iter()
            .find(|(x, _)| *x == r)
            .and_then(|(_, t)| *t)
    }

    /// The items the document shows, in order: those it holds and those its lists name.
    pub fn items(&self) -> Vec<ItemRef> {
        self.doc
            .parts
            .iter()
            .flat_map(|p| match p {
                Part::Item { index } => vec![ItemRef {
                    project: self.project,
                    item: *index,
                }],
                Part::Listed { r } => self.listed_item(*r).into_iter().collect(),
                Part::Found { item, .. } => vec![*item],
                Part::Table { rows, .. } => table_items(rows).collect(),
                Part::Text { .. } | Part::QueryNote { .. } => Vec::new(),
            })
            .collect()
    }

    /// The row of the outline `rows` that shows `r`, in its place [`DocView::nth`], or the
    /// first where it has not as many.
    pub fn row_of(&self, rows: &[OutlineRow], r: ItemRef) -> Option<usize> {
        let mut at = places_of(rows, r);
        let first = at.next()?;
        Some(match self.nth {
            0 => first,
            n => at.nth(n - 1).unwrap_or(first),
        })
    }

    /// The outline: the documents of the open document's project (files with items, and
    /// those with only references or lists), the open one unfolded into its headings and
    /// items, in document order.
    pub fn outline(&self, ws: &Workspace, hidden: &dyn Fn(ItemRef) -> bool) -> Vec<OutlineRow> {
        let mut files: Vec<(String, Option<usize>)> = Vec::new();
        let snap = ws.snapshot();
        let w = snap.world();
        if let Some(m) = w.member(self.project) {
            let p = m.project;
            for it in &p.items {
                if !files.iter().any(|(f, _)| *f == it.file) {
                    files.push((it.file.clone(), None));
                }
            }
            for f in p.documents() {
                if !files.iter().any(|(x, _)| x == f) {
                    let n = p.refs.iter().filter(|r| r.file == f).count();
                    files.push((f.to_string(), (n > 0).then_some(n)));
                }
            }
            files.sort_by(|a, b| a.0.cmp(&b.0));
        }
        if !files.iter().any(|(f, _)| *f == self.doc.file) {
            files.push((self.doc.file.clone(), None));
        }
        let mut rows = Vec::new();
        for (f, refs) in files {
            let open = f == self.doc.file;
            rows.push(OutlineRow::File {
                path: f.clone(),
                open,
                refs,
            });
            if !open {
                continue;
            }
            for p in &self.doc.parts {
                match p {
                    Part::Text { line, text } if self.doc.markdown => {
                        let hidden = tyr_core::markdown::comments(text);
                        let shown = |k: &usize| !hidden.iter().any(|h| h.contains(k));
                        for (k, level, t) in (tyr_core::markdown::headings(text).into_iter())
                            .filter(|(k, ..)| shown(k))
                        {
                            rows.push(OutlineRow::Heading {
                                level,
                                text: t,
                                line: line + k,
                            });
                        }
                    }
                    Part::Text { .. } => {}
                    Part::Item { index } => {
                        let r = ItemRef {
                            project: self.project,
                            item: *index,
                        };
                        if !hidden(r) {
                            rows.push(OutlineRow::Item(r));
                        }
                    }
                    Part::Listed { r } => {
                        if let Some(t) = self.listed_item(*r).filter(|&t| !hidden(t)) {
                            rows.push(OutlineRow::Listed(t));
                        }
                    }
                    Part::Found { item, .. } => {
                        if !hidden(*item) {
                            rows.push(OutlineRow::Listed(*item));
                        }
                    }
                    Part::Table { rows: trows, .. } => {
                        rows.extend(
                            table_items(trows)
                                .filter(|&t| !hidden(t))
                                .map(OutlineRow::Listed)
                                .collect::<Vec<_>>(),
                        );
                    }
                    Part::QueryNote { .. } => {}
                }
            }
        }
        rows
    }
}

/// How the document is drawn: what to show and what stands out.
pub struct Shown<'a> {
    pub ws: &'a Workspace,
    pub focus: Option<ItemRef>,
    pub rendered: bool,
    /// Items left out (obsolete ones unless shown).
    pub hidden: &'a dyn Fn(ItemRef) -> bool,
    /// Items an active filter does not match: dimmed.
    pub unmatched: &'a dyn Fn(ItemRef) -> bool,
}

/// A field's value as the margins show it: a web link by its title.
fn bare(v: &serde_json::Value) -> String {
    match WebLink::from_json(v) {
        Some(l) if l.title.is_empty() => l.url,
        Some(l) => l.title,
        None => value_text(v),
    }
}

/// Values as the margins show them.
fn bare_all(vs: &[serde_json::Value]) -> Vec<String> {
    vs.iter().map(bare).collect()
}

/// Values by name, as the lines before and after an item show them: `name value`, each
/// name as `name` gives it.
fn named_all(vs: &[(String, serde_json::Value)], name: &dyn Fn(&str) -> String) -> Vec<String> {
    vs.iter()
        .map(|(n, v)| format!("{} {}", name(n), bare(v)))
        .collect()
}

/// Lines of `text` as written, wrapped at spaces to `width` columns (a word longer than
/// that is cut).
pub(super) fn plain_lines(text: &str, width: usize, style: Style) -> Vec<Line<'static>> {
    let width = width.max(1);
    let mut out = Vec::new();
    for l in text.lines() {
        let mut row = String::new();
        let mut n = 0;
        for word in l.split_inclusive(' ') {
            let mut chars: Vec<char> = word.chars().collect();
            if n > 0 && n + chars.len() > width && n + word.trim_end().chars().count() > width {
                out.push(Line::styled(
                    std::mem::take(&mut row).trim_end().to_string(),
                    style,
                ));
                n = 0;
            }
            while n + chars.len() > width && chars.len() > width {
                let rest = chars.split_off(width - n);
                row.extend(chars);
                out.push(Line::styled(std::mem::take(&mut row), style));
                n = 0;
                chars = rest;
            }
            n += chars.len();
            row.extend(chars);
        }
        out.push(Line::styled(row.trim_end().to_string(), style));
    }
    out
}

/// The items of a table's rows.
pub(super) fn table_items(rows: &[Row]) -> impl Iterator<Item = ItemRef> + '_ {
    rows.iter().filter_map(|r| match r {
        Row::Item(t) => Some(*t),
        Row::Broken(_) => None,
    })
}

/// Draw table `li`: a heading row, a rule and a row per item (each selectable), as the
/// table's columns give them, behind the dashed bar of items held elsewhere. Rows too wide
/// for the view are cut with `…`. Above them what its queries ask and find; without rows as its
/// queries fail (`fails`), only that is drawn: the notes that follow say why.
#[allow(clippy::too_many_arguments)]
fn lay_table(
    out: &mut Laid,
    w: &tyr_core::graph::World,
    s: &Shown,
    k: usize,
    li: usize,
    rows: &[Row],
    fails: bool,
    margin: usize,
    width: usize,
) {
    let dim = Style::new().fg(Color::DarkGray);
    let tyr_core::refs::Columns {
        names: columns,
        headings,
        ..
    } = tyr_core::refs::columns(w, k, li);
    let pad = || Span::raw(" ".repeat(margin + 1));
    let bar = || Span::styled("╎ ", dim);
    let all = rows.len();
    let rows: Vec<Row> = rows
        .iter()
        .filter(|r| !matches!(r, Row::Item(t) if (s.hidden)(*t)))
        .cloned()
        .collect();
    let hidden = all - rows.len();
    let room = width.saturating_sub(margin + 3).max(10);
    let note = |out: &mut Laid, text: &str| {
        for l in plain_lines(text, room, dim) {
            let l = Span::styled(l.to_string(), dim);
            out.lines.push(Line::from(vec![pad(), bar(), l]));
        }
    };
    let caption = tyr_core::refs::caption(w, k, li).filter(|_| !columns.is_empty());
    if let Some(c) = &caption {
        note(out, &c.line(room));
    }
    let hidden = |out: &mut Laid| {
        if hidden > 0 {
            let s = if hidden == 1 { "" } else { "s" };
            note(out, &format!("{hidden} obsolete item{s} hidden (z o)"));
        }
    };
    if columns.is_empty() || rows.is_empty() {
        // Why it has no rows follows where a query fails (`Part::QueryNote`).
        if columns.is_empty() {
            note(out, "a table without valid columns (see `tyr check`)");
        } else if all > 0 {
            hidden(out);
        } else if caption.is_none() && !fails {
            note(out, "no item matches the table");
        }
        out.lines.push(Line::default());
        return;
    }
    let cells = tyr_core::refs::table_cells(w, &columns, &rows);
    let lines = tyr_core::refs::grid(&headings, &cells, false);
    let clip = |l: &str| -> String {
        if l.chars().count() > room {
            let mut c: String = l.chars().take(room - 1).collect();
            c.push('…');
            c
        } else {
            l.to_string()
        }
    };
    out.lines.push(Line::from(vec![
        pad(),
        bar(),
        Span::styled(clip(&lines[0]), Style::new().add_modifier(Modifier::BOLD)),
    ]));
    out.lines.push(Line::from(vec![
        pad(),
        bar(),
        Span::styled(clip(&lines[1].replace('-', "─")), dim),
    ]));
    for (r, l) in rows.iter().zip(&lines[2..]) {
        let row = out.lines.len();
        let style = match r {
            Row::Item(t) if s.focus == Some(*t) => {
                Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            }
            Row::Item(t) if s.ws.item_ref(*t).obsolete || (s.unmatched)(*t) => dim,
            Row::Item(_) => Style::new(),
            Row::Broken(_) => Style::new().fg(Color::Red),
        };
        out.lines
            .push(Line::from(vec![pad(), bar(), Span::styled(clip(l), style)]));
        if let Row::Item(t) = r {
            out.items.push((*t, row, row));
        }
    }
    hidden(out);
    out.lines.push(Line::default());
}

/// One item to lay out as Document draws it.
pub struct One {
    pub r: ItemRef,
    /// Its values placed by the layout.
    pub laid: LaidItem,
    /// The left margin of its first line.
    pub label: String,
    /// Held elsewhere (shown by a list): where, drawn above it behind a dashed bar.
    pub held: Option<String>,
    /// Its text is Markdown (rendered when `s.rendered`).
    pub markdown: bool,
}

/// The left margin of an item laid as `laid`: its values, else its short id.
pub fn margin_label(ws: &Workspace, r: ItemRef, laid: &LaidItem) -> String {
    if laid.margin_id {
        ws.summary_ref(r).short_id
    } else {
        bare_all(&laid.left).join(" · ")
    }
}

/// Lay out one item: its margin label, bar, values before, text with values at the right,
/// values after, and an empty line; records its rows in `out.items`. Document and Search
/// draw items with it.
pub fn lay_one(
    out: &mut Laid,
    w: &tyr_core::graph::World,
    s: &Shown,
    one: &One,
    margin: usize,
    body_width: usize,
) {
    let r = one.r;
    let it = s.ws.item_ref(r);
    let laid = &one.laid;
    let dim = Style::new().fg(Color::DarkGray);
    let selected = s.focus == Some(r);
    let faded = it.obsolete || (s.unmatched)(r);
    let bar = Span::styled(
        // Dashed for an item a list shows: it is held elsewhere.
        if one.held.is_some() { "╎ " } else { "▌ " },
        if selected {
            Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)
        } else if faded {
            dim
        } else {
            Style::new().fg(ACCENT)
        },
    );
    let pad = || Span::raw(" ".repeat(margin + 1));
    let start = out.lines.len();
    if let Some(at) = &one.held {
        out.lines.push(Line::from(vec![
            pad(),
            bar.clone(),
            Span::styled(at.clone(), dim),
        ]));
    }
    // Values of several lines are blocks under their names, not part of the line of
    // values (ADR 0027).
    let def =
        (w.member(r.project).map(|m| &m.project.model)).and_then(|m| m.item_type(&it.item_type));
    let kind = |n: &str| {
        def.and_then(|d| d.field(n))
            .filter(|f| f.kind.is_long())
            .map(|f| matches!(f.kind, tyr_core::model::FieldKind::Markdown))
    };
    // Rendered, names read as the model shows them (ADR 0037).
    let name_of = |n: &str| -> String {
        match (s.rendered, w.member(r.project)) {
            (true, Some(m)) => m.project.model.field_name(&it.item_type, n).into_owned(),
            _ => n.to_string(),
        }
    };
    let split = |vs: &[(String, serde_json::Value)]| {
        let (long, short): (Vec<_>, Vec<_>) =
            vs.iter().cloned().partition(|(n, _)| kind(n).is_some());
        (short, long)
    };
    let blocks = |out: &mut Laid, vs: &[(String, serde_json::Value)]| {
        for (n, v) in vs {
            out.lines.push(Line::from(vec![
                pad(),
                bar.clone(),
                Span::styled(name_of(n), dim.add_modifier(Modifier::BOLD)),
            ]));
            let text = v.as_str().unwrap_or("").to_string();
            let width = body_width.saturating_sub(2).max(10);
            // Rendered, with the autolinks the field takes (ADR 0031).
            let links = || tyr_core::refs::field_autolinks(w, r, n, &text);
            let rows = if s.rendered && kind(n) == Some(true) {
                super::markdown::render(&tyr_core::refs::display_field(w, r, n, &text), width)
            } else if let Some(found) = s.rendered.then(links).filter(|f| !f.is_empty()) {
                super::markdown::linked_lines(&text, &found, width)
            } else {
                plain_lines(&text, width, Style::new())
            };
            for l in rows {
                let mut spans = vec![pad(), bar.clone(), Span::raw("  ")];
                spans.extend(l.spans);
                out.lines.push(Line::from(spans));
            }
        }
    };
    let (before_line, before_blocks) = split(&laid.before);
    let before = named_all(&before_line, &name_of);
    if !before.is_empty() {
        out.lines.push(Line::from(vec![
            pad(),
            bar.clone(),
            Span::styled(before.join(" · "), dim),
        ]));
    }
    blocks(out, &before_blocks);
    let right = bare_all(&laid.right).join(" · ");
    let mut right_w = right.chars().count();
    if it.obsolete {
        right_w += if right_w > 0 { 11 } else { 8 };
    }
    let text_width = if right_w > 0 {
        body_width.saturating_sub(right_w + 1).max(10)
    } else {
        body_width
    };
    let mut body = if s.rendered && one.markdown {
        super::markdown::render(&tyr_core::refs::display_item(w, r), text_width)
    } else {
        plain_lines(&it.data, text_width, Style::new())
    };
    if body.is_empty() {
        body.push(Line::styled("(no text)", dim));
    }
    for (k, l) in body.into_iter().enumerate() {
        let mut spans = Vec::new();
        if k == 0 {
            let label: String = one.label.chars().take(margin).collect();
            let style = if selected {
                Style::new().add_modifier(Modifier::REVERSED | Modifier::BOLD)
            } else if faded {
                dim
            } else {
                Style::new().fg(ACCENT).add_modifier(Modifier::BOLD)
            };
            spans.push(Span::styled(format!("{label:<margin$}"), style));
            spans.push(Span::raw(" "));
        } else {
            spans.push(pad());
        }
        spans.push(bar.clone());
        let used: usize = l.spans.iter().map(|x| x.width()).sum();
        spans.extend(l.spans.into_iter().map(|x| {
            if faded {
                Span::styled(x.content, x.style.patch(dim))
            } else {
                x
            }
        }));
        if k == 0 && right_w > 0 {
            let mut r = right.clone();
            if it.obsolete {
                r = if r.is_empty() {
                    "obsolete".into()
                } else {
                    format!("{r} · obsolete")
                };
            }
            let gap = body_width.saturating_sub(used + right_w).max(1);
            spans.push(Span::raw(" ".repeat(gap)));
            spans.push(Span::styled(r, dim.add_modifier(Modifier::BOLD)));
        }
        out.lines.push(Line::from(spans));
    }
    let (after_line, after_blocks) = split(&laid.after);
    let after = named_all(&after_line, &name_of);
    if !after.is_empty() {
        out.lines.push(Line::from(vec![
            pad(),
            bar.clone(),
            Span::styled(after.join(" · "), dim),
        ]));
    }
    blocks(out, &after_blocks);
    out.items.push((r, start, out.lines.len() - 1));
    out.lines.push(Line::default());
}

/// Lay out the document for `width` columns.
pub fn lay_out(v: &DocView, s: &Shown, width: usize) -> Laid {
    let snap = s.ws.snapshot();
    let w = snap.world();
    let Some(project) = w.member(v.project).map(|m| m.project) else {
        return Laid::default();
    };
    let model = &project.model;
    // An item a list shows takes the list's layout when it names one the model has. `from`
    // is the list's index.
    let choice_of = |from: Option<usize>| -> tyr_core::model::LayoutChoice {
        let list = from.and_then(|l| project.lists[l].layout.as_deref());
        tyr_core::api::document::listed_layout(model, list, &v.doc.layout)
    };
    // Rendered, names and fixed values read as the model shows them (ADR 0037).
    let laid_of = |r: ItemRef, from: Option<usize>| -> LaidItem {
        let choice = &choice_of(from);
        let page = Page { model, choice };
        match s.rendered {
            true => lay_item_shown(page, &w, r),
            false => lay_item(page, &w, r),
        }
    };
    let shown_text = |k: usize, data: &str| -> String {
        if s.rendered && v.doc.markdown {
            tyr_core::refs::display_in(&w, k, data)
        } else {
            data.to_string()
        }
    };
    let left_label = |r: ItemRef, from: Option<usize>| -> String {
        // The short id by default, unless the layout shows the id elsewhere.
        margin_label(s.ws, r, &laid_of(r, from))
    };
    let shown_items: Vec<(ItemRef, Option<usize>)> = v
        .doc
        .parts
        .iter()
        .filter_map(|p| match p {
            Part::Item { index } => Some((
                ItemRef {
                    project: v.project,
                    item: *index,
                },
                None,
            )),
            Part::Listed { r } => v
                .listed_item(*r)
                .map(|t| (t, Some(project.refs[*r].list.unwrap_or_default()))),
            Part::Found { q, item } => Some((*item, Some(project.queries[*q].list))),
            // Rows of a table: drawn in the table, without a margin label.
            Part::Text { .. } | Part::QueryNote { .. } | Part::Table { .. } => None,
        })
        .collect();
    let margin = shown_items
        .iter()
        .filter(|&&(r, _)| !(s.hidden)(r))
        .map(|&(r, from)| left_label(r, from).chars().count())
        .max()
        .unwrap_or(0)
        .min(MAX_MARGIN);
    let gutter = margin + 3;
    let body_width = width.saturating_sub(gutter).max(10);
    let dim = Style::new().fg(Color::DarkGray);
    let mut out = Laid::default();
    let mut hidden_run = 0usize;
    let flush_hidden = |n: &mut usize, out: &mut Laid| {
        if *n > 0 {
            out.lines.push(Line::styled(
                format!(
                    "{}{n} obsolete item{} hidden (z o)",
                    " ".repeat(gutter),
                    if *n == 1 { "" } else { "s" }
                ),
                dim,
            ));
            out.lines.push(Line::default());
            *n = 0;
        }
    };
    for (pk, p) in v.doc.parts.iter().enumerate() {
        match p {
            Part::Text { line, text } => {
                if v.items_only {
                    continue;
                }
                flush_hidden(&mut hidden_run, &mut out);
                if v.doc.markdown {
                    // Block by block: each has rows to choose (`V`), a heading one to
                    // scroll to.
                    // Front matter is drawn as written, not chosen: `bk` counts the rest.
                    let lines: Vec<&str> = text.lines().collect();
                    let mut bk = 0;
                    for b in tyr_core::markdown::blocks(text) {
                        let chunk = lines[b.lines.clone()].join("\n");
                        let start = out.lines.len();
                        out.anchors.push((line + b.lines.start, start));
                        let front = b.kind == tyr_core::markdown::BlockKind::FrontMatter;
                        let rendered = if front {
                            plain_lines(&chunk, width, dim)
                        } else if s.rendered {
                            let (lines, links) = super::markdown::render_links(
                                &shown_text(v.project, &chunk),
                                width.max(10),
                            );
                            for (row, c0, c1, k) in super::markdown::link_spans(&lines, &links) {
                                let url = link_value(s.ws, v.project, &v.doc.file, &links[k].1);
                                out.links.push((out.lines.len() + row, c0, c1, url));
                            }
                            lines
                        } else {
                            plain_lines(&chunk, width, Style::new())
                        };
                        out.lines.extend(rendered);
                        if front {
                            out.lines.push(Line::default());
                            continue;
                        }
                        bk += 1;
                        let bk = bk - 1;
                        if out.lines.len() > start {
                            out.blocks.push(LaidBlock {
                                part: pk,
                                block: bk,
                                rows: (start, out.lines.len() - 1),
                            });
                        }
                        out.lines.push(Line::default());
                    }
                    continue;
                }
                // A source file's text outside items, dimmed, as written.
                if !text.trim().is_empty() {
                    out.anchors.push((*line, out.lines.len()));
                    out.lines.extend(plain_lines(text.trim_end(), width, dim));
                    out.lines.push(Line::default());
                }
            }
            Part::QueryNote { text, .. } => {
                // A query that lists nothing says why, where its items would stand.
                flush_hidden(&mut hidden_run, &mut out);
                let style = match text.starts_with("no item") {
                    true => dim,
                    false => Style::new().fg(Color::Red),
                };
                // Without the lines that point into the query, which wrapping would move.
                let why = text.lines().next().unwrap_or_default();
                let room = width.saturating_sub(margin + 3).max(10);
                for l in plain_lines(why, room, style) {
                    let mut row = vec![Span::raw(" ".repeat(margin + 1)), Span::styled("╎ ", dim)];
                    row.push(Span::styled(l.to_string(), style));
                    out.lines.push(Line::from(row));
                }
                out.lines.push(Line::default());
            }
            Part::Table { li, rows } => {
                flush_hidden(&mut hidden_run, &mut out);
                let fails = tyr_core::api::document::table_fails(project, &v.doc.parts, *li);
                lay_table(&mut out, &w, s, v.project, *li, rows, fails, margin, width);
            }
            Part::Item { .. } | Part::Listed { .. } | Part::Found { .. } => {
                let (r, from) = match p {
                    Part::Found { q, item } => (*item, Some(project.queries[*q].list)),
                    Part::Listed { r } => match v.listed_item(*r) {
                        Some(t) => (t, Some(project.refs[*r].list.unwrap_or_default())),
                        None => {
                            // A reference to no item: its target, as `tyr show` gives it.
                            flush_hidden(&mut hidden_run, &mut out);
                            out.lines.push(Line::from(vec![
                                Span::raw(" ".repeat(margin + 1)),
                                Span::styled("╎ ", dim),
                                Span::styled(
                                    tyr_core::refs::broken(
                                        &project.refs[*r].target,
                                        project.refs[*r].project.as_deref(),
                                    ),
                                    Style::new().fg(Color::Red),
                                ),
                            ]));
                            out.lines.push(Line::default());
                            continue;
                        }
                    },
                    Part::Item { index } => (
                        ItemRef {
                            project: v.project,
                            item: *index,
                        },
                        None,
                    ),
                    Part::Text { .. } | Part::QueryNote { .. } | Part::Table { .. } => {
                        unreachable!("matched above")
                    }
                };
                if (s.hidden)(r) {
                    hidden_run += 1;
                    continue;
                }
                flush_hidden(&mut hidden_run, &mut out);
                let it = s.ws.item_ref(r);
                // Where the item is held, as `tyr doc FILE` says it.
                let held = from.map(|_| {
                    match w.member(r.project).and_then(|m| m.project.model.id.clone()) {
                        Some(p) if r.project != v.project => {
                            format!("from {p}: {}:{}", it.file, it.line)
                        }
                        _ => format!("from {}:{}", it.file, it.line),
                    }
                });
                let one = One {
                    r,
                    laid: laid_of(r, from),
                    label: left_label(r, from),
                    held,
                    markdown: v.doc.markdown,
                };
                lay_one(&mut out, &w, s, &one, margin, body_width);
            }
        }
    }
    flush_hidden(&mut hidden_run, &mut out);
    while out.lines.last().is_some_and(|l| l.width() == 0) {
        out.lines.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &str, width: usize) -> Vec<String> {
        plain_lines(text, width, Style::new())
            .into_iter()
            .map(|l| l.to_string())
            .collect()
    }

    /// <tyr-item id="90875b56-f8dc-4c90-a60f-eae7e032338c" type="unittest">
    /// Plain text wraps at spaces to the pane's width, a word longer than that cut, and
    /// keeps its empty lines and leading spaces.
    /// <tyr-link type="verifies" target="4d106c83-307a-4953-b54e-bcde1ed145cc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn plain_text_wraps_at_spaces() {
        assert_eq!(rows("one two three", 8), ["one two", "three"]);
        assert_eq!(rows("abcdefghij x", 4), ["abcd", "efgh", "ij x"]);
        assert_eq!(rows("a\n\n  b", 10), ["a", "", "  b"]);
    }
}
