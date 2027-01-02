//! The text of `tyr doc`: a document, a part of it or its outline, and what an edit of its
//! text did.

use super::*;

/// A document's own id, layout and fields on one line (`id=…  tyr-layout=…  owner=…`),
/// empty when it has none.
pub fn doc_about(d: &tyr_core::scan::Document) -> String {
    let mut about: Vec<String> = Vec::new();
    if d.raw_id.is_some() {
        about.push(format!("id={}", d.id));
    }
    if let Some(l) = d.tag.as_ref().and_then(|t| t.layout.as_ref()) {
        about.push(format!("tyr-layout={l}"));
    }
    about.extend(
        d.fields
            .iter()
            .map(|(k, v)| format!("{k}={}", value_text(v))),
    );
    about.join("  ")
}

/// [`doc_about`] for a reading view: the document's fields as `Name: value`, named and
/// valued as the model shows them (ADR 0037).
pub fn doc_about_shown(d: &tyr_core::scan::Document, model: &tyr_core::model::Model) -> String {
    let mut about: Vec<String> = Vec::new();
    if d.raw_id.is_some() {
        about.push(format!("id={}", d.id));
    }
    if let Some(l) = d.tag.as_ref().and_then(|t| t.layout.as_ref()) {
        about.push(format!("tyr-layout={l}"));
    }
    let t = tyr_core::model::DOC_TYPE;
    about.extend(
        d.fields
            .iter()
            .map(|(k, v)| format!("{}: {}", model.field_name(t, k), model.value_shown(t, k, v))),
    );
    about.join("  ")
}

impl Text for DocResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if let Some(docs) = &self.documents {
            for d in docs {
                out.push_str(&format!(
                    "{}  {} item{}\n",
                    d.file,
                    d.items,
                    plural(d.items)
                ));
            }
            return out;
        }
        if let Some(f) = &self.file {
            out.push_str(&format!("{}\n", s.bold(f)));
            let mut about: Vec<String> = Vec::new();
            if let Some(id) = &self.id {
                about.push(format!("id={id}"));
            }
            if let Some(l) = &self.layout {
                about.push(format!("tyr-layout={l}"));
            }
            about.extend(
                self.fields
                    .iter()
                    .map(|(k, v)| format!("{k}={}", value_text(v))),
            );
            if !about.is_empty() {
                out.push_str(&s.dim(&about.join("  ")));
                out.push('\n');
            }
            out.push('\n');
        }
        for p in &self.parts {
            out.push_str(&doc_part(p, s));
        }
        if self.lines.is_some() {
            out.push_str(&doc_lines(self));
        }
        out
    }
}

/// A part of a document as text, under the number of the line it starts on.
pub fn doc_part(p: &tyr_core::api::document::DocPart, s: &Styles) -> String {
    let mut out = String::new();
    if let Some(t) = &p.table {
        if t.columns.is_empty() {
            let note = "a table without valid columns (see `tyr check`)";
            return format!("{:>4}  {note}\n\n", p.line);
        }
        // The table as a grid, its rows as they are now.
        let cells: Vec<Vec<String>> = t.rows.iter().map(|r| r.cells.clone()).collect();
        let mut lines = tyr_core::refs::grid(&t.headings, &cells, false);
        if let Some(c) = &t.caption {
            if t.rows.is_empty() {
                lines.clear();
            }
            lines.insert(0, c.whole());
        }
        return format!("{:>4}  {}\n\n", p.line, lines.join("\n      "));
    }
    if let Some(t) = &p.text {
        out.push_str(&format!(
            "{:>4}  {}\n\n",
            p.line,
            t.replace('\n', "\n      ")
        ));
    }
    if let Some(it) = &p.item {
        let mark = if it.obsolete { " (obsolete)" } else { "" };
        let goes_on = if p.continued {
            " (its text goes on)"
        } else {
            ""
        };
        out.push_str(&format!(
            "{:>4}  [{} {}] {}{mark}{goes_on}\n",
            p.line,
            s.id(&it.item),
            s.dim(&it.item_type),
            it.title,
        ));
        if let Some(t) = &it.text {
            let t = t.trim_end().replace('\n', "\n      ");
            out.push_str(&format!("      {t}\n"));
        }
        out.push('\n');
    }
    out
}

/// Which lines of the file a part of a document gives, and how to read on.
fn doc_lines(r: &DocResult) -> String {
    let mut out = String::new();
    if !r.headings.is_empty() {
        out.push_str("Headings of the whole file, by line:\n");
        for h in &r.headings {
            out.push_str(&format!(
                "{:>4}  {} {}\n",
                h.line,
                "#".repeat(h.level),
                h.text
            ));
        }
        if r.headings_left_out > 0 {
            out.push_str(&format!("      and {} lower ones\n", r.headings_left_out));
        }
        out.push('\n');
    }
    let lines = r.lines.unwrap_or_default();
    let from = (r.from.map(|f| f.line))
        .or(r.parts.first().map(|p| p.line))
        .unwrap_or(1);
    out.push_str(&match r.next_line {
        Some(next) => {
            let to = match next.skip {
                0 => (next.line - 1).to_string(),
                _ => format!("{} (not all of that one)", next.line),
            };
            format!(
                "Lines {from} to {to} of {lines}. For the rest, make the same call with `from_line: {next}`.\n"
            )
        }
        None => format!("Lines {from} to {lines} of {lines}: the end of the file.\n"),
    });
    out
}

/// A Markdown file without items, read (`tyr doc FILE`): its path in bold, then its prose
/// rendered as `tyr show` renders an item's text (`shown`: as a reader sees it, keys and
/// autolinks as links) or, in plain mode, as written. No line numbers: `--outline` has
/// them.
pub fn prose_text(
    r: &DocResult,
    s: &Styles,
    mode: TextMode,
    shown: &dyn Fn(&str) -> String,
) -> String {
    let mut out = String::new();
    if let Some(f) = &r.file {
        out.push_str(&format!("{}\n\n", s.bold(f)));
    }
    for p in &r.parts {
        let Some(t) = p.text.as_deref() else {
            continue;
        };
        match mode {
            #[cfg(feature = "tui")]
            TextMode::Rendered { width } => {
                // Front matter, dim and as written, as the TUI's Document shows it.
                let front = tyr_core::markdown::front_matter_lines(t);
                let mut rest = t;
                if front > 0 {
                    let end = t.split_inclusive('\n').take(front).map(str::len).sum();
                    for l in t[..end].lines() {
                        out.push_str(&s.dim(l.trim_end()));
                        out.push('\n');
                    }
                    out.push('\n');
                    rest = t[end..].trim_start_matches(['\r', '\n']);
                }
                for l in rendered_markdown(&shown(rest), width.max(20), s) {
                    out.push_str(l.trim_end());
                    out.push('\n');
                }
            }
            _ => {
                let _ = shown;
                out.push_str(t.trim_end());
                out.push('\n');
            }
        }
        out.push('\n');
    }
    out.truncate(out.trim_end().len());
    out.push('\n');
    out
}

impl Text for EditDocResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = edit_doc_changed(self);
        if let (Some(line), Some(p)) = (self.line, &self.place) {
            let file = self.files.last().unwrap_or(&self.file);
            let at = s.dim(&format!("{file}:{line}"));
            let what = match &self.moved {
                Some(m) => format!("the chapter {}", m.heading),
                None => "the text".to_string(),
            };
            out.push_str(&format!("  {what} is {}, {at}\n", p.text));
        }
        if let Some(m) = self.moved.as_ref().filter(|_| self.changed) {
            for l in m.lines(true) {
                out.push_str(&format!("  {l}\n"));
            }
            let at = s.dim(&format!("{}:{}", self.file, m.was_line));
            out.push_str(&format!("  it was {}, {at}\n", m.was.text));
        }
        for m in &self.moves {
            let lines = m.lines(true);
            if !lines.is_empty() {
                out.push_str(&format!(
                    "  the chapter {}: {}\n",
                    m.heading,
                    lines.join("; ")
                ));
            }
        }
        for u in &self.now_under {
            out.push_str(&format!("  {}\n", u.line(true)));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        for l in &self.links {
            out.push_str(&format!("  {}\n", s.warn(&l.line(true))));
        }
        if let Some(h) = &self.hint {
            out.push_str(&format!("  {h}\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

/// The files an `edit_doc` changed, or that it changed none.
fn edit_doc_changed(r: &EditDocResult) -> String {
    if let Some(n) = r.edits {
        if r.files.is_empty() {
            format!("unchanged ({n} edit{})\n", plural(n))
        } else {
            format!("changed: {} ({n} edit{})\n", r.files.join(", "), plural(n))
        }
    } else if r.changed && r.files.len() > 1 {
        format!("changed: {}\n", r.files.join(", "))
    } else if r.changed {
        format!("changed: {}\n", r.file)
    } else {
        format!("unchanged: {}\n", r.file)
    }
}

/// A value by name, as an item's layout places it before or after its text.
#[derive(Debug, Clone, serde::Serialize)]
pub struct NamedValue {
    pub name: String,
    pub value: serde_json::Value,
}

impl From<(String, serde_json::Value)> for NamedValue {
    fn from((name, value): (String, serde_json::Value)) -> Self {
        NamedValue { name, value }
    }
}

/// An item as `tyr show --use-layout` shows it: the values its file's layout places, and its
/// text (see `tyr_core::api::document::lay_item`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct LayoutItem {
    #[serde(flatten)]
    pub summary: ItemSummary,
    /// The layout and where it comes from: `sw-spec (paths)`.
    pub layout: String,
    /// The left margin of the first line (the short id when the layout puts nothing there
    /// and places the id nowhere).
    pub left: Vec<serde_json::Value>,
    /// The right edge of the first line.
    pub right: Vec<serde_json::Value>,
    pub before: Vec<NamedValue>,
    pub after: Vec<NamedValue>,
    pub text: String,
    /// The text with each reference shown as the item it names now, for rendering (which
    /// needs the TUI's Markdown renderer).
    #[serde(skip)]
    #[cfg_attr(not(feature = "tui"), allow(dead_code))]
    pub display: String,
    /// For an item a `<tyr-list>` shows: the file the list is written in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed_in: Option<String>,
}

/// The widest left margin, as in the TUI's document view.
const MAX_MARGIN: usize = 18;

/// Items as the TUI's document view shows them, without the text around them: under a line
/// naming each file and its layout, each item with its bar, its values where its layout
/// puts them (the right edge at column `width`), and its text plain or rendered.
pub fn layout_text(items: &[LayoutItem], s: &Styles, mode: TextMode, width: usize) -> String {
    let rendered = matches!(mode, TextMode::Rendered { .. });
    let value = |v: &serde_json::Value| -> (String, usize) {
        match tyr_core::model::WebLink::from_json(v) {
            Some(l) if rendered => {
                let n = l.title.chars().count();
                (hyperlink(s, &l.url, &s.paint(link_style(), &l.title)), n)
            }
            _ => {
                let t = value_text(v);
                let n = t.chars().count();
                (t, n)
            }
        }
    };
    // Plain text: what it shows, and its width.
    let join = |vs: &[(String, usize)]| -> (String, usize) {
        let text = vs
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        let n = vs.iter().map(|(_, n)| n).sum::<usize>() + 3 * vs.len().saturating_sub(1);
        (text, n)
    };
    let named = |vs: &[NamedValue]| -> String {
        vs.iter()
            .map(|nv| format!("{} {}", nv.name, value(&nv.value).0))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let mut out = String::new();
    let mut k = 0;
    while k < items.len() {
        // An item a list shows belongs to the list's document.
        let group_of = |it: &LayoutItem| match &it.listed_in {
            Some(f) => (None, f.clone()),
            None => (it.summary.project.clone(), it.summary.file.clone()),
        };
        let end = items[k..]
            .iter()
            .position(|it| group_of(it) != group_of(&items[k]))
            .map_or(items.len(), |n| k + n);
        let group = &items[k..end];
        if k > 0 {
            out.push('\n');
        }
        let head = &group[0];
        let (_, head_file) = group_of(head);
        out.push_str(&s.bold(&head_file));
        out.push_str(&format!("  {}", s.dim(&head.layout)));
        if let (Some(p), None) = (&head.summary.project, &head.listed_in) {
            out.push_str(&format!("  {}", s.dim(&format!("in project {p}"))));
        }
        out.push_str("\n\n");
        let lefts: Vec<String> = group
            .iter()
            .map(|it| {
                let l = it
                    .left
                    .iter()
                    .map(value_text)
                    .collect::<Vec<_>>()
                    .join(" · ");
                l.chars().take(MAX_MARGIN).collect()
            })
            .collect();
        let margin = lefts.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let gutter = margin + 3;
        for (n, (it, left)) in group.iter().zip(&lefts).enumerate() {
            if n > 0 {
                out.push('\n');
            }
            // An item a list shows: a dashed bar, under where it is written.
            let mark = if it.listed_in.is_some() { "╎" } else { "▌" };
            let bar = if it.summary.obsolete {
                s.dim(mark)
            } else {
                s.paint(AnsiColor::Cyan.on_default(), mark)
            };
            let pad = " ".repeat(margin + 1);
            if it.listed_in.is_some() {
                let place = match &it.summary.project {
                    Some(p) => format!("from {p}: {}:{}", it.summary.file, it.summary.line),
                    None => format!("from {}:{}", it.summary.file, it.summary.line),
                };
                out.push_str(&format!("{pad}{bar} {}\n", s.dim(&place)));
            }
            // One-line values on one line; a value of several lines as a block under its
            // name (ADR 0027).
            let placed = |vals: &[NamedValue], out: &mut String| {
                let (long, short): (Vec<&NamedValue>, Vec<&NamedValue>) = vals
                    .iter()
                    .partition(|v| v.value.as_str().is_some_and(|t| t.contains('\n')));
                if !short.is_empty() {
                    let short: Vec<NamedValue> = short.into_iter().cloned().collect();
                    out.push_str(&format!("{pad}{bar} {}\n", s.dim(&named(&short))));
                }
                for v in long {
                    out.push_str(&format!("{pad}{bar} {}\n", s.dim(&v.name)));
                    for line in v.value.as_str().unwrap_or("").lines() {
                        out.push_str(format!("{pad}{bar}   {line}").trim_end());
                        out.push('\n');
                    }
                }
            };
            placed(&it.before, &mut out);
            let mut right: Vec<(String, usize)> = it.right.iter().map(value).collect();
            if it.summary.obsolete {
                right.push(("obsolete".into(), 8));
            }
            let (right, right_w) = join(&right);
            let body_width = width.saturating_sub(gutter).max(20);
            let text_width = if right_w > 0 {
                body_width.saturating_sub(right_w + 1).max(20)
            } else {
                body_width
            };
            // Each line as shown, and its width.
            let lines: Vec<(String, usize)> = match mode {
                #[cfg(feature = "tui")]
                TextMode::Rendered { .. } => rendered_markdown(&it.display, text_width, s)
                    .into_iter()
                    .zip(rendered_markdown(&it.display, text_width, &Styles::PLAIN))
                    .map(|(l, p)| (l, p.trim_end().chars().count()))
                    .collect(),
                _ => {
                    let _ = text_width;
                    it.text
                        .lines()
                        .map(|l| (l.to_string(), l.chars().count()))
                        .collect()
                }
            };
            let lines = if lines.is_empty() {
                vec![(s.dim("(no text)"), 9)]
            } else {
                lines
            };
            for (i, (line, used)) in lines.iter().enumerate() {
                if i == 0 {
                    let label = format!("{left:<margin$}");
                    out.push_str(&format!("{} {bar} ", s.key(&label)));
                } else {
                    out.push_str(&format!("{pad}{bar} "));
                }
                let mut row = line.clone();
                if i == 0 && right_w > 0 {
                    let gap = body_width.saturating_sub(used + right_w).max(2);
                    row = format!("{}{}{}", row.trim_end(), " ".repeat(gap), s.bold(&right));
                }
                out.push_str(row.trim_end());
                out.push('\n');
            }
            placed(&it.after, &mut out);
        }
        k = end;
    }
    out
}

/// `tyr doc` for a directory: the documents it covers, with their counts.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DocList {
    /// What was listed: `./`, `requirements/` or a pattern.
    pub scope: String,
    pub documents: Vec<tyr_core::api::document::DocCount>,
    /// All their items.
    pub items: usize,
    /// With `--containing`: the other documents that refer to the items.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub referring: Vec<tyr_core::api::document::DocCount>,
    /// With `--containing`: the items, by key, for the heading of `referring`.
    #[serde(skip)]
    pub named: String,
}

/// `3 items`, `1 item (1 obsolete)`, `0 items, 2 references, 1 list`,
/// `2 items  in project ID`.
fn doc_count(d: &tyr_core::api::document::DocCount) -> String {
    // A Markdown file listed with `--all`: "no items" where no item type may be.
    if let Some(types) = &d.item_types {
        return if types.is_empty() {
            "no items"
        } else {
            "no items yet"
        }
        .to_string();
    }
    let mut t = count_of(d.items, "item");
    if d.obsolete > 0 {
        t.push_str(&format!(" ({} obsolete)", d.obsolete));
    }
    if d.refs > 0 {
        t.push_str(&format!(", {}", count_of(d.refs, "reference")));
    }
    if d.lists > 0 {
        t.push_str(&format!(", {}", count_of(d.lists, "list")));
    }
    if d.tables > 0 {
        t.push_str(&format!(", {}", count_of(d.tables, "table")));
    }
    if let Some(p) = &d.project {
        t.push_str(&format!("  in project {p}"));
    }
    for (k, v) in &d.fields {
        t.push_str(&format!("  {k}={}", value_text(v)));
    }
    t
}

impl DocList {
    /// The line after the documents, or what says there are none.
    fn summary(&self, s: &Styles) -> String {
        // Files without items (`--all`) are not documents: counted apart.
        let fresh = (self.documents.iter())
            .filter(|d| d.item_types.is_some())
            .count();
        let more = if fresh > 0 {
            format!(", {} without items", count_of(fresh, "Markdown file"))
        } else {
            String::new()
        };
        let mut out = format!(
            "\n{}\n",
            s.dim(&format!(
                "{} in {}{more}",
                count_of(self.items, "item"),
                count_of(self.documents.len() - fresh, "document")
            ))
        );
        if !self.referring.is_empty() {
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("Documents that refer to {}", self.named))
            ));
            let w = self
                .referring
                .iter()
                .map(|d| d.file.chars().count())
                .max()
                .unwrap_or(0);
            for d in &self.referring {
                out.push_str(&format!(
                    "{}{}  {}\n",
                    d.file,
                    " ".repeat(w - d.file.chars().count()),
                    s.dim(&doc_count(d))
                ));
            }
        }
        out
    }

    fn empty(&self) -> Option<String> {
        self.documents
            .is_empty()
            .then(|| format!("No documents in {}\n", self.scope))
    }

    /// The documents as a tree of their directories, below a row naming the scope; the
    /// counts in one column.
    pub fn tree_text(&self, s: &Styles) -> String {
        if let Some(e) = self.empty() {
            return e;
        }
        // Below the scope's directory; a pattern shows whole paths below the root.
        let root = if self.scope.ends_with('/') && self.scope != "./" {
            self.scope.clone()
        } else {
            String::new()
        };
        #[derive(Default)]
        struct Dir<'a> {
            dirs: Vec<(String, Dir<'a>)>,
            docs: Vec<(String, &'a tyr_core::api::document::DocCount)>,
        }
        let mut top = Dir::default();
        for d in &self.documents {
            let rel = d.file.strip_prefix(&root).unwrap_or(&d.file);
            let mut parts: Vec<&str> = rel.split('/').collect();
            let name = parts.pop().unwrap_or_default().to_string();
            let mut at = &mut top;
            for p in parts {
                let k = match at.dirs.iter().position(|(n, _)| n == p) {
                    Some(k) => k,
                    None => {
                        at.dirs.push((p.to_string(), Dir::default()));
                        at.dirs.len() - 1
                    }
                };
                at = &mut at.dirs[k].1;
            }
            at.docs.push((name, d));
        }
        // The widest document row, for the column of counts.
        fn width(d: &Dir, depth: usize) -> usize {
            let docs = d.docs.iter().map(|(n, _)| 3 * depth + n.chars().count());
            let dirs = d.dirs.iter().map(|(_, sub)| width(sub, depth + 1));
            docs.chain(dirs).max().unwrap_or(0)
        }
        let col = width(&top, 1);
        fn draw(d: &Dir, indent: &str, depth: usize, col: usize, s: &Styles, out: &mut String) {
            let n = d.dirs.len() + d.docs.len();
            let mut k = 0;
            for (name, sub) in &d.dirs {
                k += 1;
                let last = k == n;
                out.push_str(&format!(
                    "{indent}{} {}\n",
                    if last { "└─" } else { "├─" },
                    s.bold(&format!("{name}/"))
                ));
                let deeper = format!("{indent}{}", if last { "   " } else { "│  " });
                draw(sub, &deeper, depth + 1, col, s, out);
            }
            for (name, doc) in &d.docs {
                k += 1;
                let pad = col.saturating_sub(3 * depth + name.chars().count());
                out.push_str(&format!(
                    "{indent}{} {name}{}  {}\n",
                    if k == n { "└─" } else { "├─" },
                    " ".repeat(pad),
                    s.dim(&doc_count(doc))
                ));
            }
        }
        let mut out = format!(
            "{}\n",
            s.bold(if root.is_empty() { &self.scope } else { &root })
        );
        draw(&top, "", 1, col, s, &mut out);
        out.push_str(&self.summary(s));
        out
    }
}

impl Text for DocList {
    /// One row per document: its path, the counts in one column, then the totals.
    fn text(&self, s: &Styles) -> String {
        if let Some(e) = self.empty() {
            return e;
        }
        let w = self
            .documents
            .iter()
            .map(|d| d.file.chars().count())
            .max()
            .unwrap_or(0);
        let mut out = String::new();
        for d in &self.documents {
            out.push_str(&format!(
                "{}{}  {}\n",
                d.file,
                " ".repeat(w - d.file.chars().count()),
                s.dim(&doc_count(d))
            ));
        }
        out.push_str(&self.summary(s));
        out
    }
}
