//! The Document perspective: one file read as a document, its items marked in the margin
//! with the fields its layout names beside them, and an outline of its headings and items.

use std::cell::Cell;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::api::Workspace;
use tyr_core::api::document::{Document, Part};
use tyr_core::graph::{ItemRef, value_text};
use tyr_core::model::{ItemLayout, WebLink};
use tyr_core::scan::Item;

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
    /// The item last scrolled into view, to notice when the focus moves.
    pub shown: Option<ItemRef>,
    /// The size of the document's text area as last drawn: (width, height).
    pub size: Cell<(u16, u16)>,
    /// Item pane below the document instead of beside it (`s`); `None`: by the width.
    pub below: Option<bool>,
    /// Whether the last draw, by the width alone, put the Item pane below.
    pub below_by_width: Cell<bool>,
}

/// A row of the outline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutlineRow {
    /// A file with items; the open one is unfolded.
    File {
        path: String,
        open: bool,
    },
    /// A heading of the open document's text, by its line in the file.
    Heading {
        level: usize,
        text: String,
        line: usize,
    },
    Item(ItemRef),
}

/// A document laid out for a width.
#[derive(Default)]
pub struct Laid {
    pub lines: Vec<Line<'static>>,
    /// Each item shown, with its first and last row.
    pub items: Vec<(ItemRef, usize, usize)>,
    /// Rows where text starting at a line of the file begins (for headings).
    pub anchors: Vec<(usize, usize)>,
}

impl DocView {
    pub fn open(ws: &Workspace, project: usize, file: &str) -> anyhow::Result<DocView> {
        let snap = ws.snapshot();
        let w = snap.world();
        let Some(m) = w.member(project) else {
            anyhow::bail!("the project of {file} is not available");
        };
        let doc = tyr_core::api::document::document(m.project, file)?;
        Ok(DocView {
            project,
            doc,
            items_only: false,
            scroll: 0,
            outline_sel: 0,
            shown: None,
            size: Cell::new((80, 20)),
            below: None,
            below_by_width: Cell::new(false),
        })
    }

    /// Read the file again (after a rescan), keeping how it is shown.
    pub fn reopen(&mut self, ws: &Workspace) -> anyhow::Result<()> {
        let mut fresh = DocView::open(ws, self.project, &self.doc.file)?;
        fresh.items_only = self.items_only;
        fresh.scroll = self.scroll;
        fresh.below = self.below;
        fresh.size.set(self.size.get());
        fresh.below_by_width.set(self.below_by_width.get());
        *self = fresh;
        Ok(())
    }

    /// The items of the document, in order.
    pub fn items(&self) -> Vec<ItemRef> {
        self.doc
            .parts
            .iter()
            .filter_map(|p| match p {
                Part::Item { index } => Some(ItemRef {
                    project: self.project,
                    item: *index,
                }),
                Part::Text { .. } => None,
            })
            .collect()
    }

    /// The outline: the project's files with items, the open one unfolded into its
    /// headings and items, in document order.
    pub fn outline(&self, ws: &Workspace, hidden: &dyn Fn(ItemRef) -> bool) -> Vec<OutlineRow> {
        let mut files: Vec<String> = Vec::new();
        if self.project == 0 {
            for it in &ws.project().items {
                if !files.contains(&it.file) {
                    files.push(it.file.clone());
                }
            }
        }
        if !files.contains(&self.doc.file) {
            files.push(self.doc.file.clone());
        }
        let mut rows = Vec::new();
        for f in files {
            let open = f == self.doc.file;
            rows.push(OutlineRow::File {
                path: f.clone(),
                open,
            });
            if !open {
                continue;
            }
            for p in &self.doc.parts {
                match p {
                    Part::Text { line, text } if self.doc.markdown => {
                        for (k, level, t) in tyr_core::markdown::headings(text) {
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

/// The values of `names` on `it`: bare, or as `name value`.
fn values(it: &Item, names: &[String], named: bool) -> Vec<String> {
    names
        .iter()
        .filter_map(|n| {
            let v = it.value(n)?;
            Some(if named {
                format!("{n} {}", bare(&v))
            } else {
                bare(&v)
            })
        })
        .collect()
}

/// Lines of `text` as written, wrapped at spaces to `width` columns (a word longer than
/// that is cut).
fn plain_lines(text: &str, width: usize, style: Style) -> Vec<Line<'static>> {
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

/// Lay out the document for `width` columns.
pub fn lay_out(v: &DocView, s: &Shown, width: usize) -> Laid {
    let snap = s.ws.snapshot();
    let w = snap.world();
    let model = &w.member(v.project).unwrap_or(w.own()).project.model;
    let layout_of = |it: &Item| -> ItemLayout { model.item_layout(&v.doc.layout, &it.item_type) };
    let left_label = |r: ItemRef| -> String {
        let it = s.ws.item_ref(r);
        let lay = layout_of(it);
        let l = values(it, &lay.left, false).join(" · ");
        // The short id by default, unless the layout shows the id elsewhere.
        if l.is_empty() && !lay.names("id") {
            s.ws.summary_ref(r).short_id
        } else {
            l
        }
    };
    let items = v.items();
    let margin = items
        .iter()
        .filter(|&&r| !(s.hidden)(r))
        .map(|&r| left_label(r).chars().count())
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
                    "{}{n} obsolete item{} hidden (o)",
                    " ".repeat(gutter),
                    if *n == 1 { "" } else { "s" }
                ),
                dim,
            ));
            out.lines.push(Line::default());
            *n = 0;
        }
    };
    for p in &v.doc.parts {
        match p {
            Part::Text { line, text } => {
                if v.items_only {
                    continue;
                }
                flush_hidden(&mut hidden_run, &mut out);
                // Split at headings so that each heading has a row to scroll to.
                let lines: Vec<&str> = text.lines().collect();
                let mut cuts: Vec<usize> = if v.doc.markdown {
                    tyr_core::markdown::headings(text)
                        .into_iter()
                        .map(|(k, _, _)| k)
                        .collect()
                } else {
                    Vec::new()
                };
                cuts.insert(0, 0);
                cuts.dedup();
                cuts.push(lines.len());
                for win in cuts.windows(2) {
                    let chunk = lines[win[0]..win[1]].join("\n");
                    if chunk.trim().is_empty() {
                        continue;
                    }
                    out.anchors.push((line + win[0], out.lines.len()));
                    let rendered = if v.doc.markdown && s.rendered {
                        super::markdown::render(&chunk, width.max(10))
                    } else {
                        plain_lines(
                            &chunk,
                            width,
                            if v.doc.markdown { Style::new() } else { dim },
                        )
                    };
                    out.lines.extend(rendered);
                    out.lines.push(Line::default());
                }
            }
            Part::Item { index } => {
                let r = ItemRef {
                    project: v.project,
                    item: *index,
                };
                if (s.hidden)(r) {
                    hidden_run += 1;
                    continue;
                }
                flush_hidden(&mut hidden_run, &mut out);
                let it = s.ws.item_ref(r);
                let lay = layout_of(it);
                let selected = s.focus == Some(r);
                let faded = it.obsolete || (s.unmatched)(r);
                let bar = Span::styled(
                    "▌ ",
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
                let before = values(it, &lay.before, true);
                if !before.is_empty() {
                    out.lines.push(Line::from(vec![
                        pad(),
                        bar.clone(),
                        Span::styled(before.join(" · "), dim),
                    ]));
                }
                let right = values(it, &lay.right, false).join(" · ");
                let mut right_w = right.chars().count();
                if it.obsolete {
                    right_w += if right_w > 0 { 11 } else { 8 };
                }
                let text_width = if right_w > 0 {
                    body_width.saturating_sub(right_w + 1).max(10)
                } else {
                    body_width
                };
                let mut body = if s.rendered && v.doc.markdown {
                    super::markdown::render(&it.data, text_width)
                } else {
                    plain_lines(&it.data, text_width, Style::new())
                };
                if body.is_empty() {
                    body.push(Line::styled("(no text)", dim));
                }
                for (k, l) in body.into_iter().enumerate() {
                    let mut spans = Vec::new();
                    if k == 0 {
                        let label: String = left_label(r).chars().take(margin).collect();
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
                let after = values(it, &lay.after, true);
                if !after.is_empty() {
                    out.lines.push(Line::from(vec![
                        pad(),
                        bar.clone(),
                        Span::styled(after.join(" · "), dim),
                    ]));
                }
                out.items.push((r, start, out.lines.len() - 1));
                out.lines.push(Line::default());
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

    #[test]
    fn plain_text_wraps_at_spaces() {
        assert_eq!(rows("one two three", 8), ["one two", "three"]);
        assert_eq!(rows("abcdefghij x", 4), ["abcd", "efgh", "ij x"]);
        assert_eq!(rows("a\n\n  b", 10), ["a", "", "  b"]);
    }
}
