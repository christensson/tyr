//! A file read as a document: the text outside items and the items, in file order, without
//! any tyr tag, and the layout the document view shows its items with.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

mod parts;
pub use parts::{FromLine, in_parts};

use serde_json::Value;

use super::chapter::{Change, ChapterMove, LostLink, Step, Texts};
use crate::formats::Views;
use crate::graph::{ItemRef, World};
use crate::model::{ItemLayout, LayoutChoice, Model};
use crate::scan::{Item, LineIndex, Project};
use crate::{Result, bail};

/// One file as a document.
#[derive(Debug, Clone)]
pub struct Document {
    /// Project-relative path.
    pub file: String,
    /// The layout its items are shown with, and why.
    pub layout: LayoutChoice,
    /// Whether the file is Markdown (else the text outside items is code).
    pub markdown: bool,
    /// How many lines the file has.
    pub lines: usize,
    pub parts: Vec<Part>,
}

/// A part of a document, in file order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    /// Text outside every item, with the tags (and the blocks holding them) taken out. Its
    /// first line is line `line` of the file (1-based).
    Text { line: usize, text: String },
    /// An item, by its index in the project's items.
    Item { index: usize },
    /// A reference of a `<tyr-list>` in the text outside items, by its index in the
    /// project's references: the document view shows the item it names.
    Listed { r: usize },
    /// An item a `<tyr-query>` of such a list finds, with the query's index in the
    /// project's queries.
    Found { q: usize, item: ItemRef },
    /// A query of such a list that lists nothing, and why: no item matches, or it fails;
    /// or one of the table before it that fails.
    QueryNote { q: usize, text: String },
    /// A `<tyr-table>` in the text outside items, by its index in the project's lists, and
    /// its rows as they are now.
    Table {
        li: usize,
        rows: Vec<crate::refs::Row>,
    },
}

/// A document (a file with items, references, lists or a `<tyr-doc>` tag) and how many
/// items it holds.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct DocCount {
    /// Project-relative path.
    pub file: String,
    /// Its items, obsolete ones included.
    pub items: usize,
    pub obsolete: usize,
    /// Its references (`<tyr-ref>`), in items or not.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub refs: usize,
    /// Its lists (`<tyr-list>`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lists: usize,
    /// Its tables (`<tyr-table>`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tables: usize,
    /// The id of the project it belongs to, for a document of an external project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The id its `<tyr-doc>` gives, if any (else it is known by its path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Its fields, as its `<tyr-doc>` gives them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, serde_json::Value>,
    /// For a Markdown file without items (`all`): the item types that may be in it, empty
    /// where none may (a README outside every type's paths). Absent for a document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item_types: Option<Vec<String>>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// The documents of `project` that `scope` covers, in path order, each with its counts.
pub fn documents(project: &Project, scope: &crate::api::scope::Scope) -> Vec<DocCount> {
    project
        .documents()
        .filter(|f| scope.contains(f))
        .filter_map(|f| document_of(project, f))
        .collect()
}

/// `docs` (documents of `project`) with every other Markdown file of the walk, each with
/// `items: 0` and the item types that may be in it, in path order.
pub fn with_unitemized(project: &Project, mut docs: Vec<DocCount>) -> Vec<DocCount> {
    for (file, types) in crate::scan::markdown_files(&project.model) {
        if !docs.iter().any(|d| d.file == file) {
            docs.push(DocCount {
                file,
                items: 0,
                obsolete: 0,
                refs: 0,
                lists: 0,
                tables: 0,
                project: None,
                id: None,
                fields: BTreeMap::new(),
                item_types: Some(types),
            });
        }
    }
    docs.sort_by(|a, b| a.file.cmp(&b.file));
    docs
}

/// The file `file` (project-relative) of `project` with its counts, if it is a document.
pub fn document_of(project: &Project, file: &str) -> Option<DocCount> {
    let doc = project.doc(file)?;
    let mut d = DocCount {
        file: file.to_string(),
        items: 0,
        obsolete: 0,
        refs: project.refs.iter().filter(|r| r.file == file).count(),
        lists: project
            .lists
            .iter()
            .filter(|l| l.file == file && l.columns.is_none())
            .count(),
        tables: project
            .lists
            .iter()
            .filter(|l| l.file == file && l.columns.is_some())
            .count(),
        project: None,
        id: doc.raw_id.as_ref().map(|_| doc.id.clone()),
        fields: doc.fields.clone(),
        item_types: None,
    };
    for it in &project.items[doc.items.clone()] {
        d.items += 1;
        d.obsolete += usize::from(it.obsolete);
    }
    Some(d)
}

/// An item's values as its layout places them; names without a value are left out.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LaidItem {
    /// For the left margin of the first line.
    pub left: Vec<Value>,
    /// For the right edge of the first line.
    pub right: Vec<Value>,
    /// For a line before the text, by name.
    pub before: Vec<(String, Value)>,
    /// For a line after the text, by name.
    pub after: Vec<(String, Value)>,
    /// Nothing for the left margin and the id placed nowhere: the margin shows the short
    /// id.
    pub margin_id: bool,
}

/// The value a layout names `n` for `it`: a field, or a built-in property (`key` is the key,
/// else the short id).
fn layout_value(model: &Model, it: &Item, n: &str) -> Option<Value> {
    match n {
        "key" => Some(Value::from(
            crate::graph::key_in(model, it).unwrap_or_else(|| it.short_id().to_string()),
        )),
        _ => it.value(n),
    }
}

/// The layout a page shows its items with: `choice` among the layouts of `model`, the model of
/// the project the page belongs to. Which fields go where is the page's to say; what they are,
/// with the item's key and default layout, is said by the model of the item's own project,
/// which the functions below find by its [`ItemRef`](crate::graph::ItemRef) (ADR 0070).
#[derive(Clone, Copy)]
pub struct Page<'a> {
    pub model: &'a Model,
    pub choice: &'a LayoutChoice,
}

impl Page<'_> {
    /// The item `r`, its own project's model, and where this page puts its values.
    fn of<'w>(&self, w: &World<'w>, r: ItemRef) -> (&'w Item, &'w Model, ItemLayout) {
        let it = w.item(r);
        let own = &w.member(r.project).expect("a loaded project").project.model;
        (
            it,
            own,
            self.model.item_layout(self.choice, own, &it.item_type),
        )
    }
}

/// The values of the item `r` placed by its rules on `page`.
pub fn lay_item(page: Page, w: &World, r: ItemRef) -> LaidItem {
    lay(page, w, r, false)
}

/// [`lay_item`] for a reading view: the values of enum and bool fields as the model's
/// `display:` shows them (ADR 0037), a converted value a string. Names stay as written:
/// the view names them with [`Model::field_name`] of the item's own project.
pub fn lay_item_shown(page: Page, w: &World, r: ItemRef) -> LaidItem {
    lay(page, w, r, true)
}

fn lay(page: Page, w: &World, r: ItemRef, shown: bool) -> LaidItem {
    let (it, model, lay) = page.of(w, r);
    let value = |n: &str| {
        let v = layout_value(model, it, n)?;
        if !shown {
            return Some(v);
        }
        let text = model.value_shown(&it.item_type, n, &v);
        Some(if text == crate::graph::value_text(&v) {
            v
        } else {
            Value::String(text)
        })
    };
    let bare = |names: &[String]| names.iter().filter_map(|n| value(n)).collect::<Vec<_>>();
    let named = |names: &[String]| {
        names
            .iter()
            .filter_map(|n| Some((n.clone(), value(n)?)))
            .collect::<Vec<_>>()
    };
    let left = bare(&lay.left);
    LaidItem {
        margin_id: left.is_empty() && !lay.names("id"),
        left,
        right: bare(&lay.right),
        before: named(&lay.before),
        after: named(&lay.after),
    }
}

/// The values of the item `r` placed by its rules on `page`, each with its name, as
/// `doc` gives them: the short id (named `id`) on the left when the layout puts nothing
/// there and places the id nowhere.
pub fn lay_item_named(page: Page, w: &World, r: ItemRef) -> DocLaid {
    let (it, model, lay) = page.of(w, r);
    let named = |names: &[String]| {
        names
            .iter()
            .filter_map(|n| {
                let kind = (model.item_type(&it.item_type))
                    .and_then(|t| t.field(n))
                    .and_then(|f| match f.kind {
                        crate::model::FieldKind::Text => Some("text".to_string()),
                        crate::model::FieldKind::Markdown => Some("markdown".to_string()),
                        _ => None,
                    });
                Some(DocValue {
                    name: n.clone(),
                    value: layout_value(model, it, n)?,
                    kind,
                })
            })
            .collect::<Vec<_>>()
    };
    let mut left = named(&lay.left);
    if left.is_empty() && !lay.names("id") {
        left.push(DocValue {
            name: "id".into(),
            value: Value::from(it.short_id()),
            kind: None,
        });
    }
    DocLaid {
        left,
        right: named(&lay.right),
        before: named(&lay.before),
        after: named(&lay.after),
    }
}

/// The layout the document `file` (project-relative) of `project` is shown with: the one
/// its `<tyr-doc>` names, else the first whose paths match, else the built-in one.
pub fn layout_of_file(project: &Project, file: &str) -> Result<LayoutChoice> {
    let model = &project.model;
    if model.file_type_for(&model.root.join(file)).is_none() {
        bail!(NotFound, "'{file}' is not a file type the model reads");
    }
    let tag = project
        .doc(file)
        .and_then(|d| d.tag.as_ref()?.layout.as_deref());
    Ok(model.layout_choice(file, tag))
}

/// The layout of an item that a `<tyr-list>` (or a query's list) shows: the one the list
/// names, when the model has it, else the document's.
pub fn listed_layout(model: &Model, list: Option<&str>, doc: &LayoutChoice) -> LayoutChoice {
    list.filter(|n| model.layout(n).is_some())
        .map_or_else(|| doc.clone(), |n| LayoutChoice::Tag(n.to_string()))
}

/// The text of `file`, a file of a type the model reads whose real path (links resolved)
/// lies inside the project (ADR 0039).
pub(super) fn read(project: &Project, file: &str) -> Result<String> {
    let model = &project.model;
    let path = model.root.join(file);
    if model.file_type_for(&path).is_none() {
        bail!(NotFound, "'{file}' is not a file type the model reads");
    }
    // A file that resolves is read only when the root resolves too and holds it; a file
    // that does not resolve is left to the read below (not found).
    if let Ok(real) = crate::store::canonical(&path)
        && !crate::store::canonical(&model.root).is_ok_and(|root| real.starts_with(root))
    {
        bail!(
            NotAllowed,
            "'{file}' is a link to a file outside the project at {}",
            model.root.display()
        );
    }
    match crate::scan::read_text(&path) {
        Ok(Some(t)) => Ok(t),
        Ok(None) => bail!(InvalidInput, "'{file}' is not valid UTF-8"),
        Err(e) => bail!(NotFound, "cannot read '{file}': {e}"),
    }
}

/// The document of `file` (project-relative) of project `k` of the world, read from disk,
/// with the items its lists' queries find now.
pub fn document(w: &World, k: usize, file: &str) -> Result<Document> {
    let Some(m) = w.member(k) else {
        bail!(NotFound, "the project of '{file}' is not loaded");
    };
    let project = m.project;
    let model = &project.model;
    let path = model.root.join(file);
    let text = read(project, file)?;
    let Some(ft) = model.file_type_for(&path) else {
        bail!(NotFound, "'{file}' is not a file type the model reads");
    };
    let views = ft.format.views(&text);
    let Some(scan) = crate::scan::scan_text(model, &path, file, &text) else {
        bail!(NotFound, "'{file}' is not a file type the model reads");
    };
    let idx = LineIndex::new(&text);
    let line_of = |offset: usize| idx.pos(&text, offset).0;
    let lines: Vec<&str> = text.lines().collect();
    // What each line holds: None for text, else an item, a list or a tag that is no item's
    // (the document's `<tyr-doc>`).
    #[derive(Clone, Copy, PartialEq)]
    enum Owner {
        Item(usize),
        List(usize),
        Tag,
    }
    let mut owner: Vec<Option<Owner>> = vec![None; lines.len() + 1];
    let mut mark = |from: usize, to: usize, who: Owner| {
        for o in owner
            .iter_mut()
            .take(to.min(lines.len()) + 1)
            .skip(from.max(1))
        {
            if o.is_none() {
                *o = Some(who);
            }
        }
    };
    for raw in &scan.raw {
        let line = line_of(raw.open.start);
        let Some(index) = project
            .items
            .iter()
            .position(|it| it.file == file && it.line == line)
        else {
            continue;
        };
        let end = raw.close.as_ref().map_or(raw.body.end, |c| c.end);
        let (from, to) = widen(&views, &text, raw.open.start, end.max(raw.open.end));
        mark(line_of(from), line_of(to), Owner::Item(index));
    }
    if let Some(doc) = &scan.doc {
        let (from, to) = widen(&views, &text, doc.span.start, doc.span.end);
        mark(line_of(from), line_of(to), Owner::Tag);
    }
    // Lists in the text outside items, as the project read them.
    for (k, l) in project.lists.iter().enumerate() {
        if l.file == file && l.item.is_none() {
            mark(l.line, l.end_line, Owner::List(k));
        }
    }
    let mut parts = Vec::new();
    let mut pending: Vec<(usize, &str)> = Vec::new();
    let flush = |pending: &mut Vec<(usize, &str)>, parts: &mut Vec<Part>| {
        let first = pending.iter().position(|(_, l)| !l.trim().is_empty());
        let last = pending.iter().rposition(|(_, l)| !l.trim().is_empty());
        if let (Some(a), Some(b)) = (first, last) {
            parts.push(Part::Text {
                line: pending[a].0,
                text: pending[a..=b]
                    .iter()
                    .map(|(_, l)| *l)
                    .collect::<Vec<_>>()
                    .join("\n"),
            });
        }
        pending.clear();
    };
    let mut last = None;
    for (row, l) in lines.iter().enumerate() {
        let n = row + 1;
        match owner[n] {
            None => pending.push((n, l)),
            Some(o @ Owner::Item(i)) => {
                flush(&mut pending, &mut parts);
                if last != Some(o) {
                    parts.push(Part::Item { index: i });
                    last = Some(o);
                }
            }
            Some(o @ Owner::List(li)) => {
                flush(&mut pending, &mut parts);
                if last != Some(o) {
                    if project.lists[li].columns.is_some() {
                        parts.push(Part::Table {
                            li,
                            rows: crate::refs::table_rows(w, k, li),
                        });
                        // Below it, why a query of it adds no rows.
                        parts.extend(
                            (project.queries.iter().enumerate())
                                .filter(|(_, x)| x.list == li)
                                .filter_map(|(q, x)| {
                                    let text = query_found(w, k, x).err()?;
                                    Some(Part::QueryNote { q, text })
                                }),
                        );
                    } else {
                        parts.extend(list_parts(w, k, li));
                    }
                    last = Some(o);
                }
            }
            Some(Owner::Tag) => flush(&mut pending, &mut parts),
        }
    }
    flush(&mut pending, &mut parts);
    Ok(Document {
        file: file.to_string(),
        layout: model.layout_choice(file, scan.doc.as_ref().and_then(|d| d.layout.as_deref())),
        markdown: ft.is_markdown(),
        lines: lines.len(),
        parts,
    })
}

/// The parts list `li` of project `k` shows: its references and the items its queries
/// find, in file order.
fn list_parts(w: &World, k: usize, li: usize) -> Vec<Part> {
    let project = w.member(k).expect("checked").project;
    // Each child by its place: a reference (`Ok`) or a query (`Err`).
    let mut children: Vec<((usize, usize), std::result::Result<usize, usize>)> = Vec::new();
    for (r, x) in project.refs.iter().enumerate() {
        if x.list == Some(li) {
            children.push(((x.line, x.col), Ok(r)));
        }
    }
    for (q, x) in project.queries.iter().enumerate() {
        if x.list == li {
            children.push(((x.line, x.col), Err(q)));
        }
    }
    children.sort();
    let mut parts = Vec::new();
    for (_, child) in children {
        let q = match child {
            Ok(r) => {
                parts.push(Part::Listed { r });
                continue;
            }
            Err(q) => q,
        };
        match query_found(w, k, &project.queries[q]) {
            Ok(rows) if rows.is_empty() => parts.push(Part::QueryNote {
                q,
                text: "no item matches the query".into(),
            }),
            Ok(rows) => parts.extend(rows.into_iter().map(|item| Part::Found { q, item })),
            Err(text) => parts.push(Part::QueryNote { q, text }),
        }
    }
    parts
}

/// Whether a query of table `li` fails, as the notes among `parts` say.
pub fn table_fails(project: &Project, parts: &[Part], li: usize) -> bool {
    (parts.iter()).any(|p| matches!(p, Part::QueryNote { q, .. } if project.queries[*q].list == li))
}

/// The items query `x` of a list or table of project `k` finds, or why it fails, in words.
fn query_found(
    w: &World,
    k: usize,
    x: &crate::scan::RefQuery,
) -> std::result::Result<Vec<ItemRef>, String> {
    if !x.valid {
        return Err("a malformed query (see `tyr check`)".into());
    }
    crate::refs::rows_of(w, k, x).map_err(|e| format!("the query fails: {}", e.message()))
}

/// The range `start..end` widened to the fence lines of the tag blocks it starts and ends
/// in, so that a block's fences go with its tags.
fn widen(views: &Views, text: &str, start: usize, end: usize) -> (usize, usize) {
    let block = |o: usize| crate::formats::tag_block_at(&views.tag_blocks, o);
    let from = match block(start) {
        // The opening fence is the line before the block's content.
        Some(b) => text[..b.start.saturating_sub(1)]
            .rfind('\n')
            .map_or(0, |p| p + 1),
        None => start,
    };
    let to = match block(end.saturating_sub(1)) {
        // The closing fence is the line at the block's end.
        Some(b) if b.end < text.len() => b.end,
        Some(_) => text.len().saturating_sub(1),
        None => end.saturating_sub(1),
    };
    (from, to.max(from))
}

// ---------------------------------------------------------------------------------------------
// The `doc` and `edit_doc` operations: a document as an outline, and its prose changed.

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DocArgs {
    /// The file to read (any Markdown file in the project, or a document).
    #[serde(default)]
    pub file: Option<String>,
    /// With `file`: each item's id, text and placed values too, in order with the prose.
    #[serde(default)]
    pub item_text: bool,
    /// Without `file`: also every other Markdown file (`items: 0`).
    #[serde(default)]
    pub all: bool,
    /// With `file`: from this line on, or a part's `next_line`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_line: Option<FromLine>,
}

#[derive(Debug, Clone, Default, serde::Serialize, schemars::JsonSchema)]
pub struct DocResult {
    /// Without `file`: the documents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub documents: Option<Vec<DocCount>>,
    /// The file read, project-relative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The document's id, when its `<tyr-doc>` gives one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The layout its `<tyr-doc>` names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<String>,
    /// The document's fields, as its `<tyr-doc>` gives them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, serde_json::Value>,
    /// Its prose and its items, in file order. An item is given by key and title, and
    /// with `item_text` its text and the values its layout places too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<DocPart>,
    /// In a part of a document: where the next one starts, for `from_line`. Absent: this is
    /// the last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_line: Option<FromLine>,
    /// In a part of a document: how many lines the file has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<usize>,
    /// In the first part of a document too long for one answer, and in `tyr doc FILE --outline
    /// --format json`: its headings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub headings: Vec<DocHeading>,
    /// How many lower headings `headings` leaves out.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub headings_left_out: usize,
    /// The file's lines, whether Markdown, and the `from_line` asked for with how much of
    /// what starts there is passed over: for [`in_parts`].
    #[serde(skip)]
    total_lines: usize,
    #[serde(skip)]
    markdown: bool,
    #[serde(skip)]
    pub from: Option<FromLine>,
    #[serde(skip)]
    skipped: usize,
}

/// A heading of a document's prose.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct DocHeading {
    pub line: usize,
    pub level: usize,
    pub text: String,
    /// In `tyr doc FILE --outline --format json`: a hash of its chapter, for the `expected` of
    /// its move.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// Prose (`text`) or an item (`item`), with the line it starts on.
#[derive(Debug, Clone, Default, serde::Serialize, schemars::JsonSchema)]
pub struct DocPart {
    pub line: usize,
    /// Its last line in the file, where that is not its first. Not in the JSON.
    #[serde(skip)]
    pub end_line: usize,
    /// Its beginning is left out: an earlier part of the document gave it, or `from_line`
    /// is within it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub continued: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<DocItem>,
    /// The item is not held here: a `<tyr-ref>` in a `<tyr-list>` on this line names it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub listed: bool,
    /// With `listed`: the `<tyr-query>` on this line finds it, no reference names it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found: bool,
    /// A `<tyr-table>` starting on this line, its rows as they are now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<DocTable>,
    /// For prose: a hash of its text (all of it, also where only a part is given), for
    /// `edit_doc`'s `expected`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// For a table and each row of a list: a hash of that whole list or table as it is written,
    /// for `ref`'s `expected` when it is removed or a row is taken out of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_hash: Option<String>,
}

/// A table of a document: its columns and its rows.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
pub struct DocTable {
    /// The column names, as `tyr list --select` takes them.
    pub columns: Vec<String>,
    /// The columns' headings, as the table's text writes them.
    pub headings: Vec<String>,
    /// What its queries ask and how many items they find; left out without a query.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caption: Option<crate::refs::Caption>,
    pub rows: Vec<DocRow>,
    /// The `<tyr-ref>` written in the table, which removing it takes along.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub written: usize,
    /// A query of the table fails: the text parts after it say why.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fails: bool,
}

/// A row of a table: the item (or, for a reference to none, its target as `text`) and the
/// value of each column.
#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
pub struct DocRow {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<DocItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub cells: Vec<String>,
    /// A `<tyr-ref>` of the table names it, written in the file (taken out with `ref`'s
    /// `remove` and the item, and removed with the table); not one its query finds.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub named: bool,
}

#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
pub struct DocItem {
    /// Its key, or else its short id.
    pub item: String,
    /// With `item_text`: its full id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// The external project it is in, for an item listed from another project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(rename = "type")]
    pub item_type: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub obsolete: bool,
    /// With `item_text`: the file it is written in, in its project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// With `item_text`: the item's text, as `show` gives it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// With `item_text`: the values the document's layout places (a listed item: its
    /// list's layout, if it names one), each by name. Not for a table's rows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placed: Option<DocLaid>,
}

/// An item's values where its layout places them.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct DocLaid {
    /// The left margin: the short id (`id`) when the layout puts nothing there and places
    /// the id nowhere.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<DocValue>,
    /// The right edge of the first line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<DocValue>,
    /// A line before the text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub before: Vec<DocValue>,
    /// A line after the text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<DocValue>,
}

/// A value a layout places, with the name of its field or property.
#[derive(Debug, Clone, PartialEq, serde::Serialize, schemars::JsonSchema)]
pub struct DocValue {
    pub name: String,
    pub value: Value,
    /// `text` or `markdown` for a value of several lines (ADR 0027): drawn as a block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

/// What the item `r` shows in a document of the opened project: its key or short id, title and
/// type; with `text` also its full id and text, and with `placed` the values that the layout
/// chosen there, one of the opened project's, places.
fn doc_item(w: &World, r: ItemRef, text: bool, placed: Option<LayoutChoice>) -> DocItem {
    let it = w.item(r);
    let project = w.member(r.project).expect("a found item").project;
    let external = (r.project != 0).then(|| project.model.id.clone()).flatten();
    let page = &w.own().project.model;
    DocItem {
        item: crate::graph::key_or_short(project, it),
        id: text.then(|| it.id.clone()),
        project: external,
        item_type: it.item_type.clone(),
        title: it.title.clone(),
        obsolete: it.obsolete,
        file: text.then(|| it.file.clone()),
        text: text.then(|| it.data.clone()),
        placed: placed.map(|choice| {
            let page = Page {
                model: page,
                choice: &choice,
            };
            lay_item_named(page, w, r)
        }),
    }
}

/// The project-relative path of `file`, given relative to the workspace's directory.
pub fn rel_file(ws: &crate::api::Workspace, file: &str) -> Result<(std::path::PathBuf, String)> {
    let model = &ws.project().model;
    let path = crate::edit::project_path(model, ws.cwd(), &ws.locate(file))?;
    let rel = model.rel_path(&path);
    Ok((path, rel))
}

/// The refusal `e` of the file `file`, with the listed projects that have it: a path that
/// leads into one, or one that `list` gave for an item of another project.
fn in_an_external(
    ws: &crate::api::Workspace,
    w: &World,
    file: &str,
    e: crate::Error,
) -> crate::Error {
    let path = crate::edit::normalize(&ws.locate(file));
    if crate::store::exists(&path) && path.starts_with(&ws.project().model.root) {
        return e;
    }
    let listed = crate::users::Listed::new(w);
    let commands: Vec<String> = (w.members.iter().zip(&w.ids).enumerate().skip(1))
        .filter(|(k, _)| listed.sees(*k))
        .filter_map(|(_, (m, id))| {
            let model = &m.as_ref()?.project.model;
            let root = crate::edit::normalize(&model.root);
            let there = match path.strip_prefix(&root) {
                Ok(rel) => root.join(rel),
                // Given from the root of that project, and in it.
                Err(_) => crate::edit::normalize(&root.join(file)),
            };
            let is_its = there.starts_with(&root)
                && model.file_type_for(&there).is_some()
                && crate::store::exists(&there);
            let there = is_its.then(|| model.rel_path(&there))?;
            Some(crate::hint!(
                "`{} doc {}`",
                ws.tyr_in((*id)?),
                crate::api::command_word(&there)
            ))
        })
        .collect();
    match commands.is_empty() {
        true => e,
        false => crate::Error::new(
            e.kind,
            format!(
                "{}; an external project has it: {}",
                e.message,
                commands.join(", ")
            ),
        ),
    }
}

/// The headings of the Markdown document `file` (project-relative), each with its chapter's hash.
pub fn hashed_headings(ws: &crate::api::Workspace, file: &str) -> Result<Vec<DocHeading>> {
    let model = &ws.project().model;
    let path = model.root.join(file);
    if !(model.file_type_for(&path)).is_some_and(|ft| ft.is_markdown()) {
        return Ok(Vec::new());
    }
    Ok(crate::edit::chapter_hashes(model, &path)?
        .into_iter()
        .map(|(line, level, text, hash)| DocHeading {
            line,
            level,
            text,
            hash: Some(hash),
        })
        .collect())
}

pub fn run_doc(ws: &crate::api::Workspace, args: &DocArgs) -> Result<DocResult> {
    let Some(file) = &args.file else {
        if args.from_line.is_some() {
            bail!(InvalidInput, "`from_line` needs `file`");
        }
        let scope = crate::api::scope::Scope::resolve(ws, &[])?;
        let mut docs = documents(ws.project(), &scope);
        if args.all {
            docs = with_unitemized(ws.project(), docs);
        }
        return Ok(DocResult {
            documents: Some(docs),
            ..DocResult::default()
        });
    };
    let snap = ws.snapshot();
    let project = ws.project();
    let world = snap.world();
    let (rel, doc) = rel_file(ws, file)
        .and_then(|(_, rel)| Ok((rel.clone(), document(&world, 0, &rel)?)))
        .map_err(|e| in_an_external(ws, &world, file, e))?;
    let model = &project.model;
    // With the text, each item's values as its layout places them: the document's layout,
    // or for an item a list shows, the list's.
    let list_hash = |l: Option<usize>| l.map(|k| project.lists[k].hash.clone());
    let list_name = |l: Option<usize>| l.and_then(|k| project.lists[k].layout.as_deref());
    let laid = |list: Option<&str>| {
        args.item_text
            .then(|| listed_layout(model, list, &doc.layout))
    };
    let failing: std::collections::HashSet<usize> = (doc.parts.iter())
        .filter_map(|p| match p {
            Part::QueryNote { q, .. } => Some(project.queries[*q].list),
            _ => None,
        })
        .collect();
    let parts = doc
        .parts
        .into_iter()
        .map(|p| match p {
            Part::Text { line, text } => DocPart {
                line,
                end_line: line + text.matches('\n').count(),
                hash: Some(crate::scan::text_hash(&text)),
                text: Some(text),
                ..DocPart::default()
            },
            Part::Item { index } => {
                let it = &project.items[index];
                DocPart {
                    line: it.line,
                    end_line: it.end_line,
                    item: Some(doc_item(
                        &world,
                        ItemRef::local(index),
                        args.item_text,
                        laid(None),
                    )),
                    ..DocPart::default()
                }
            }
            Part::Listed { r } => {
                let rf = &project.refs[r];
                match crate::refs::target_in(&world, 0, &rf.target, rf.project.as_deref()) {
                    crate::refs::Target::Found { item, .. } => DocPart {
                        line: rf.line,
                        item: Some(doc_item(
                            &world,
                            item,
                            args.item_text,
                            laid(list_name(rf.list)),
                        )),
                        listed: true,
                        list_hash: list_hash(rf.list),
                        ..DocPart::default()
                    },
                    _ => DocPart {
                        line: rf.line,
                        text: Some(crate::refs::broken(&rf.target, rf.project.as_deref())),
                        listed: true,
                        list_hash: list_hash(rf.list),
                        ..DocPart::default()
                    },
                }
            }
            Part::Found { q, item } => DocPart {
                line: project.queries[q].line,
                item: Some(doc_item(
                    &world,
                    item,
                    args.item_text,
                    laid(list_name(Some(project.queries[q].list))),
                )),
                listed: true,
                found: true,
                list_hash: list_hash(Some(project.queries[q].list)),
                ..DocPart::default()
            },
            Part::QueryNote { q, text } => DocPart {
                line: project.queries[q].line,
                text: Some(text),
                listed: true,
                list_hash: list_hash(Some(project.queries[q].list)),
                ..DocPart::default()
            },
            Part::Table { li, rows } => {
                let l = &project.lists[li];
                let columns = crate::refs::columns(&world, 0, li);
                let cells = crate::refs::table_cells(&world, &columns.names, &rows);
                let named = crate::refs::table_named(&world, 0, li);
                let rows = rows
                    .iter()
                    .zip(cells)
                    .zip(named.into_iter().chain(std::iter::repeat(false)))
                    .map(|((r, cells), named)| match r {
                        crate::refs::Row::Item(item) => DocRow {
                            item: Some(doc_item(&world, *item, args.item_text, None)),
                            text: None,
                            cells,
                            named,
                        },
                        crate::refs::Row::Broken(b) => DocRow {
                            item: None,
                            text: Some(b.clone()),
                            cells,
                            named,
                        },
                    })
                    .collect();
                DocPart {
                    line: l.line,
                    end_line: l.end_line,
                    listed: true,
                    list_hash: list_hash(Some(li)),
                    table: Some(DocTable {
                        columns: columns.names,
                        headings: columns.headings,
                        caption: crate::refs::caption(&world, 0, li),
                        rows,
                        written: crate::refs::written_in(project, li),
                        fails: failing.contains(&li),
                    }),
                    ..DocPart::default()
                }
            }
        })
        .collect();
    let d = project.doc(&rel);
    let whole = DocResult {
        id: d.and_then(|d| d.raw_id.as_ref().map(|_| d.id.clone())),
        layout: d.and_then(|d| d.tag.as_ref()?.layout.clone()),
        fields: d.map(|d| d.fields.clone()).unwrap_or_default(),
        file: Some(rel),
        parts,
        total_lines: doc.lines,
        markdown: doc.markdown,
        ..DocResult::default()
    };
    match args.from_line {
        Some(at) => parts::from_line(whole, at),
        None => Ok(whole),
    }
}

#[derive(Debug, Clone, Default, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EditDocArgs {
    /// The Markdown file (not needed with an item as `before`/`after`).
    #[serde(default)]
    pub file: Option<String>,
    /// Prose outside every item to replace, occurring once (see `line`).
    #[serde(default)]
    pub replace: Option<String>,
    /// The new text (empty: remove it).
    #[serde(default)]
    pub with: Option<String>,
    /// The first such text or heading from this line on.
    #[serde(default)]
    pub line: Option<usize>,
    /// Prose to add (heading, paragraph): at the end of `file` (created if missing), or by
    /// `before`/`after`.
    #[serde(default)]
    pub add: Option<String>,
    /// Add or move before this item, or this heading of `file` (its text, whole line with #s,
    /// or `TEXT:LINE`).
    #[serde(default)]
    pub before: Option<String>,
    /// Add or move after this item, or this heading's whole chapter.
    #[serde(default)]
    pub after: Option<String>,
    /// Add under this heading: after its own text, a heading or `move` as its last subchapter.
    #[serde(default)]
    pub under: Option<String>,
    /// Move this heading's chapter of `file`, removed if left empty; it takes its place's level.
    #[serde(default, rename = "move")]
    pub move_section: Option<String>,
    /// With `move`: the file it goes to (created if missing), at its end unless placed.
    #[serde(default)]
    pub to: Option<String>,
    /// With `replace`: its part's `hash` from `doc`; refused if changed.
    // Also with `move`, or of the whole file, from `chapter::look`, which only the UIs have: not described.
    #[serde(default)]
    pub expected: Option<String>,
    /// Several edits, in order, all or nothing; `file` outside applies to each.
    #[serde(default)]
    pub edits: Vec<EditDocArgs>,
}

#[derive(Debug, Clone, serde::Serialize, schemars::JsonSchema)]
pub struct EditDocResult {
    /// The file changed, project-relative.
    pub file: String,
    /// False when `replace` and `with` were the same.
    pub changed: bool,
    /// With `edits`: how many edits were applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edits: Option<usize>,
    /// With `edits` (or `move` to another file): every file changed, in order (`file` is
    /// the first).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// With `move`: files the chapter left empty, which were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
    /// What the edit changed in the check about the document (with `move`, about the
    /// chapter's items), one line each as `check` prints it without the place, such as
    /// references out of date (`check --fix` rewrites them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
    /// With `add` or `move`: the line the text starts on now, in the last of `files`, else
    /// `file`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Where that is: under which heading, after what.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<crate::edit::places::Place>,
    /// With `move`: what went along, from where and at which level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<ChapterMove>,
    /// With `edits`: the same of each chapter moved, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moves: Vec<ChapterMove>,
    /// Ordinary links that led to a heading or file and lead nowhere now, or to another
    /// heading. They are not rewritten.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LostLink>,
    /// The items and headings that stand under another heading now, by that heading; of a
    /// chapter's move, `moved` says it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub now_under: Vec<super::chapter::NowUnder>,
    /// With `links`, where the model has `check` look for none: how to have it name them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

/// Where the text that starts on `line` of `rel` stands, the workspace read again.
pub(super) fn text_place(
    ws: &crate::api::Workspace,
    rel: &str,
    line: usize,
) -> Option<crate::edit::places::Place> {
    let p = ws.project();
    let outline = crate::edit::places::outline(&p.model, &p.model.root.join(rel)).ok()?;
    Some(outline.text_at(line, &items_of(p, rel)))
}

/// The items of the file `rel` as [`crate::edit::places::Outline::text_at`] takes them: name
/// and last line.
pub(super) fn items_of(p: &Project, rel: &str) -> Vec<(String, usize)> {
    (p.items.iter())
        .filter(|it| it.file == rel)
        .map(|it| (crate::graph::key_or_short(p, it), it.end_line))
        .collect()
}

/// Refuse a `replace` in `rel` when `expected` is given and no prose of the file that
/// holds the text to replace has that hash any more (ADR 0022). Of a look
/// (`chapter::look`) it is the hash of the whole file: a line taken away above one of two
/// equal headings would have the other one replaced.
pub(crate) fn check_prose_expected(
    ws: &crate::api::Workspace,
    rel: &str,
    replace: &str,
    line: Option<usize>,
    expected: Option<&str>,
) -> Result<()> {
    let Some(e) = expected.filter(|e| !e.is_empty()) else {
        return Ok(());
    };
    let whole = crate::store::read_string(&ws.project().model.root.join(rel));
    if whole.is_ok_and(|t| crate::scan::text_hash(&t) == e) {
        return Ok(());
    }
    let snap = ws.snapshot();
    let world = snap.world();
    let doc = document(&world, 0, rel)?;
    // The prose the edit changes: with `line`, the first part holding the text that does
    // not end before that line.
    let mut held = doc.parts.iter().filter_map(|p| match p {
        Part::Text { text, line: at }
            if text.contains(replace) && line.is_none_or(|l| at + text.lines().count() > l) =>
        {
            Some(text)
        }
        _ => None,
    });
    let same = match line {
        Some(_) => held.next().is_some_and(|t| crate::scan::text_hash(t) == e),
        None => held.any(|t| crate::scan::text_hash(t) == e),
    };
    if !same {
        bail!(
            Conflict,
            "{}",
            crate::hint!(
                "the text in {rel} changed since it was read (no prose there has the hash {e} any more); read it again with `tyr doc {} --outline --format json`",
                super::name_word(rel)
            )
        );
    }
    Ok(())
}

/// Refuse a file that a list of edits names and that is there but cannot be read as text, or
/// that is not written ([`crate::edit::writable`]).
fn can_change(model: &Model, path: &Path) -> Result<()> {
    let rel = model.rel_path(path);
    if crate::store::is_dir(path) {
        bail!(InvalidInput, "'{rel}' is a folder, not a file");
    }
    match crate::store::read(path) {
        Ok(bytes) if std::str::from_utf8(&bytes).is_err() => {
            bail!(InvalidInput, "'{rel}' is not valid UTF-8")
        }
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            bail!(Io, "cannot read '{rel}': {e}")
        }
        _ => crate::edit::writable(model, path),
    }
}

/// The files the edit `p` of a list names: the one it changes, else that of the item it
/// goes next to, and the one a chapter moves to.
fn files_of(ws: &crate::api::Workspace, p: &EditDocArgs) -> Result<Vec<PathBuf>> {
    let mut out = vec![match (&p.file, p.before.as_ref().or(p.after.as_ref())) {
        (Some(f), _) => rel_file(ws, f)?.0,
        (None, Some(r)) => {
            let i = ws.resolve_own(r, "add prose next to")?;
            ws.item(i).path.clone()
        }
        (None, None) => bail!(
            InvalidInput,
            "give the file, or an item to add prose next to"
        ),
    }];
    if let Some(t) = &p.to {
        out.push(rel_file(ws, t)?.0);
    }
    Ok(out)
}

/// `edit_doc` with `edits`: each edit in turn, once every file they name can be read; when
/// one fails, every file is put back.
fn run_edit_many(ws: &mut crate::api::Workspace, args: &EditDocArgs) -> Result<EditDocResult> {
    ws.require_write("change documents")?;
    if args.replace.is_some()
        || args.with.is_some()
        || args.add.is_some()
        || args.before.is_some()
        || args.after.is_some()
        || args.under.is_some()
    {
        bail!(
            InvalidInput,
            "with `edits`, give the changes in each edit; only `file` applies to all"
        );
    }
    if args.edits.iter().any(|p| !p.edits.is_empty()) {
        bail!(
            InvalidInput,
            "an edit of `edits` cannot have `edits` itself"
        );
    }
    if args.expected.is_some() {
        bail!(
            InvalidInput,
            "with `edits`, give `expected` in the edit it belongs to"
        );
    }
    let edits: Vec<EditDocArgs> = (args.edits.iter().cloned())
        .map(|mut p| {
            if p.file.is_none()
                && (p.move_section.is_some() || (p.before.is_none() && p.after.is_none()))
            {
                p.file = args.file.clone();
            }
            p
        })
        .collect();
    let what = |n: usize| format!("edit {} of {}", n + 1, edits.len());
    for (n, p) in edits.iter().enumerate() {
        let kept = (|| {
            for f in p.file.iter().chain(&p.to) {
                can_change(&ws.project().model, &rel_file(ws, f)?.0)?;
            }
            // An item may get the name used here from an edit before: refused below, if not.
            if p.file.is_none()
                && let Some(r) = p.before.as_ref().or(p.after.as_ref())
                && let Ok(i) = ws.resolve_own(r, "add prose next to")
            {
                can_change(&ws.project().model, &ws.item(i).path)?;
            }
            Ok(())
        })();
        kept.map_err(|e| crate::edit::nothing_changed(&what(n), e))?;
    }
    let mut files: Vec<String> = Vec::new();
    let mut files_removed: Vec<String> = Vec::new();
    let mut findings: Vec<String> = Vec::new();
    let mut moves: Vec<ChapterMove> = Vec::new();
    let mut steps: Vec<Step> = Vec::new();
    ws.together(|ws| {
        let mut held = Vec::new();
        for (n, p) in edits.iter().enumerate() {
            let outcome = (files_of(ws, p))
                .and_then(|files| {
                    (files.iter()).try_for_each(|path| can_change(&ws.project().model, path))
                })
                .and_then(|()| {
                    let (done, hides) = crate::edit::holding(|| run_edit_one(ws, p));
                    held.extend(hides.into_iter().map(|h| (n, h)));
                    done.map_err(|e| {
                        crate::Error::new(e.kind, super::flags_as_arguments(&e.message))
                    })
                });
            let (r, step) = outcome.map_err(|e| crate::edit::nothing_changed(&what(n), e))?;
            steps.extend(step);
            moves.extend(r.moved.filter(|_| r.changed));
            let changed = if r.files.is_empty() {
                vec![r.file]
            } else {
                r.files
            };
            for f in changed {
                if r.changed && !files.contains(&f) {
                    files.push(f);
                }
            }
            files_removed.extend(r.files_removed);
            for f in r.findings {
                if !findings.contains(&f) {
                    findings.push(f);
                }
            }
        }
        if let Some((n, h)) = held.into_iter().find(|(_, h)| h.stands()) {
            return Err(crate::edit::nothing_changed(&what(n), h.error));
        }
        crate::edit::written();
        Ok(())
    })?;
    let links = super::chapter::lost_links(ws, &steps, true);
    let now_under = super::chapter::now_under(ws, &steps, None);
    let mut out = EditDocResult {
        file: files.first().cloned().unwrap_or_default(),
        changed: !files.is_empty(),
        edits: Some(args.edits.len()),
        files,
        files_removed,
        findings,
        line: None,
        place: None,
        moved: None,
        moves,
        links,
        now_under,
        hint: None,
    };
    out.said_once(ws);
    Ok(out)
}

pub fn run_edit_doc(ws: &mut crate::api::Workspace, args: &EditDocArgs) -> Result<EditDocResult> {
    if !args.edits.is_empty() {
        return run_edit_many(ws, args);
    }
    let (mut out, step) = run_edit_one(ws, args)?;
    out.links = super::chapter::lost_links(ws, step.as_slice(), true);
    out.now_under = super::chapter::now_under(ws, step.as_slice(), None);
    out.said_once(ws);
    Ok(out)
}

impl EditDocResult {
    /// Each link that leads nowhere now said once: in `links`, not in `findings` too. Where the
    /// check does not look for such links, how to have it look.
    fn said_once(&mut self, ws: &crate::api::Workspace) {
        let nowhere = || self.links.iter().filter(|l| l.now.is_none());
        let lost: Vec<(&str, &str, usize)> =
            nowhere().map(|l| (&*l.file, &*l.link, l.line)).collect();
        let p = ws.project();
        self.findings = match p.model.broken_links {
            Some(_) => {
                let findings = std::mem::take(&mut self.findings);
                crate::check::not_said_twice(findings, p, ws.graph(), &lost)
            }
            None => {
                // Only of a document that it would look at.
                let looked =
                    |(file, ..): &(&str, &str, usize)| p.items.iter().any(|it| it.file == *file);
                if lost.iter().any(looked) {
                    self.hint = Some(
                        "with `broken_links: warn` in the model, `tyr check` names such a link in a Markdown file that holds items until it is mended".to_string(),
                    );
                }
                return;
            }
        };
    }
}

/// One edit, without the links it loses: the change that says which, none if it changed
/// nothing.
fn run_edit_one(
    ws: &mut crate::api::Workspace,
    args: &EditDocArgs,
) -> Result<(EditDocResult, Option<Step>)> {
    ws.require_write("change documents")?;
    if let Some(heading) = &args.move_section {
        return super::chapter::run(ws, args, heading);
    }
    let (path, rel, edit) = prose_edit(ws, args)?;
    let before = if crate::store::exists(&path) {
        crate::api::set::doc_findings(ws, &rel)?
    } else {
        Vec::new()
    };
    let was = crate::store::read_string(&path).ok();
    let line = crate::edit::edit_prose(&ws.project().model, &path, &edit)?;
    let changed = line.is_some();
    let mut findings = Vec::new();
    let mut step = None;
    if changed {
        ws.refresh_written()?;
        findings = crate::api::new_findings(&before, crate::api::set::doc_findings(ws, &rel)?);
        if let (Some(under), Some(text), Some(was)) = (&args.under, &args.add, &was) {
            let model = &ws.project().model;
            let at = (under.as_str(), args.line);
            findings.extend(crate::edit::said_of_ended(model, &path, was, at, text)?);
        }
        step = Some(Step {
            texts: vec![Texts {
                file: rel.clone(),
                was,
                now: crate::store::read_string(&path).ok(),
            }],
            change: Change::Edited,
        });
    }
    let line = line.filter(|_| args.add.is_some());
    let mut place = line.and_then(|l| text_place(ws, &rel, l));
    // Below other text, under no heading and after no item.
    if let Some(p) = &mut place
        && matches!(edit, crate::edit::ProseEdit::Append { .. })
        && p.under.is_none()
        && p.after.is_none()
        && line.is_some_and(|l| l > 1)
    {
        p.text = "at the end".to_string();
    }
    let out = EditDocResult {
        file: rel,
        changed,
        edits: None,
        files: Vec::new(),
        files_removed: Vec::new(),
        line,
        place,
        moved: None,
        moves: Vec::new(),
        links: Vec::new(),
        now_under: Vec::new(),
        hint: None,
        findings,
    };
    Ok((out, step))
}

/// The file and the edit of its prose the arguments ask for, checked against `expected`.
pub(super) fn prose_edit(
    ws: &crate::api::Workspace,
    args: &EditDocArgs,
) -> Result<(std::path::PathBuf, String, crate::edit::ProseEdit)> {
    use crate::edit::{ProseEdit, Side};
    if args.to.is_some() {
        bail!(InvalidInput, "`to` goes with `move`, the chapter to move");
    }
    // Next to an item, or (in `file`) a heading: before it, after its chapter or under it.
    super::place::check_args(
        args.under.as_deref(),
        false,
        &[
            ("before", args.before.is_some()),
            ("after", args.after.is_some()),
        ],
    )?;
    let mut heading: Option<String> = args.under.clone();
    let anchor = match (&args.before, &args.after) {
        (Some(_), Some(_)) => bail!(InvalidInput, "give `before` or `after`, not both"),
        (Some(r), None) | (None, Some(r)) => match ws.resolve_own(r, "add prose next to") {
            Ok(i) => Some(ws.item(i).clone()),
            Err(e)
                if e.kind == crate::ErrorKind::NotFound
                    && args.file.is_some()
                    && args.add.is_some() =>
            {
                heading = Some(r.clone());
                None
            }
            Err(e) => return Err(e),
        },
        (None, None) => None,
    };
    let (path, rel) = match (&args.file, &anchor) {
        (Some(f), Some(a)) => {
            let (p, rel) = rel_file(ws, f)?;
            if p != a.path {
                bail!(
                    InvalidInput,
                    "item {} is in {}, not in {rel}",
                    a.short_id(),
                    a.file
                );
            }
            (p, rel)
        }
        (Some(f), None) => rel_file(ws, f)?,
        (None, Some(a)) => (a.path.clone(), a.file.clone()),
        (None, None) => bail!(
            InvalidInput,
            "give the file, or an item to add prose next to"
        ),
    };
    crate::edit::writable(&ws.project().model, &path)?;
    let edit = match (&args.replace, &args.with, &args.add, &anchor) {
        (Some(old), Some(new), None, None) => ProseEdit::Replace {
            old: old.clone(),
            new: new.clone(),
            line: args.line,
        },
        (None, None, Some(text), None) if heading.is_some() => ProseEdit::AtHeading {
            heading: heading.clone().unwrap_or_default(),
            side: match (&args.under, &args.after) {
                (Some(_), _) => Side::Under,
                (_, Some(_)) => Side::After,
                _ => Side::Before,
            },
            line: args.line,
            text: text.clone(),
        },
        (None, None, Some(_), _) if args.line.is_some() => bail!(
            InvalidInput,
            "`line` goes with `replace`, or with a heading as `before`, `after` or `under`: which of several"
        ),
        (None, None, Some(text), None) => ProseEdit::Append { text: text.clone() },
        (None, None, Some(text), Some(a)) if args.before.is_some() => ProseEdit::Before {
            id: a.id.clone(),
            text: text.clone(),
        },
        (None, None, Some(text), Some(a)) => ProseEdit::After {
            id: a.id.clone(),
            text: text.clone(),
        },
        _ => bail!(
            InvalidInput,
            "give `replace` with `with`, or `add` (with `before`, `after`, `under` or alone to append)"
        ),
    };
    match (&edit, &args.expected) {
        (ProseEdit::Replace { old, .. }, e) => {
            check_prose_expected(ws, &rel, old, args.line, e.as_deref())?;
        }
        (_, Some(_)) => bail!(
            InvalidInput,
            "`expected` goes with `replace` or `move`: the hash of what it changes"
        ),
        (_, None) => {}
    }
    super::chapter::inside(ws, &rel)?;
    Ok((path, rel, edit))
}

#[cfg(test)]
#[path = "../../tests/common/contradicting.rs"]
pub(crate) mod contradicting;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Graph;
    use std::sync::Arc;

    fn project(files: &[(&str, &str)], model: &str) -> (tempfile::TempDir, Arc<Project>) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        for (f, t) in files {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, t).unwrap();
        }
        let p = Arc::new(Project::load(d.path()).unwrap());
        (d, p)
    }

    const MODEL: &str = "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: status, type: {type: enum, values: [draft, done]}}\nlayouts:\n  - name: spec\n    paths: [specs/**]\n    items:\n      req: {left: [key], after: [status]}\n  - name: other\n    items:\n      \"*\": {right: [key]}\n";

    const DOC: &str = "# Spec\n\nIntro text.\n\n```xml tyr\n<tyr-doc tyr-layout=\"other\"/>\n```\n\n## Part\n\n```xml tyr\n<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\" key=\"R-1\">\n```\n\n### First\n\nThe system shall work.\n\n```xml tyr\n</tyr-item>\n```\n\nBetween.\n\n<tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"req\" key=\"R-2\">\n\n### Second\n\n</tyr-item>\n\nEnd.\n";

    /// <tyr-item id="5f0e8a3e-6b8c-4f5e-9a51-2d7f3c1b9e40" type="unittest">
    /// A document is its text outside items and its items, in file order, with no tag, no
    /// tag block and no `<tyr-doc>` left; its layout is the one its tag names, else the
    /// first whose paths match, else the built-in one. An item gives a layout its fields
    /// and its id, type, file and line.
    /// <tyr-link type="verifies" target="0ce1465f-f8ce-4256-afb6-9d33d78c0715"></tyr-link>
    /// <tyr-link type="verifies" target="5a3e391c-1d42-4539-882e-a48699479e60"></tyr-link>
    /// </tyr-item>
    #[test]
    fn parts_and_layout() {
        let (_d, p) = project(
            &[
                ("specs/a.md", DOC),
                (
                    "other/b.md",
                    &DOC.replace("```xml tyr\n<tyr-doc tyr-layout=\"other\"/>\n```\n\n", ""),
                ),
            ],
            MODEL,
        );
        let d = document(
            &World::single(&p, &Arc::new(Graph::new(&p))),
            0,
            "specs/a.md",
        )
        .unwrap();
        assert_eq!(d.layout, LayoutChoice::Tag("other".into()));
        assert!(d.markdown);
        let shown: Vec<String> = d
            .parts
            .iter()
            .map(|x| match x {
                Part::Text { line, text } => format!("{line}: {text}"),
                Part::Item { index } => format!("item {}", p.items[*index].fields["key"]),
                Part::Listed { r } => format!("listed {}", p.refs[*r].target),
                Part::Found { item, .. } => format!("found {}", p.items[item.item].title),
                Part::QueryNote { text, .. } => format!("query: {text}"),
                Part::Table { rows, .. } => format!("table of {}", rows.len()),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "1: # Spec\n\nIntro text.",
                "9: ## Part",
                "item \"R-1\"",
                "23: Between.",
                "item \"R-2\"",
                "31: End."
            ]
        );
        // The values a layout can name: fields and the built-in properties.
        let r1 = &p.items[0];
        assert_eq!(
            ["id", "type", "file", "line", "key", "nope"].map(|n| r1.value(n)),
            [
                Some("11111111-1111-4111-8111-111111111111".into()),
                Some("req".into()),
                Some("other/b.md".into()),
                Some(8.into()),
                Some("R-1".into()),
                None
            ]
        );
        let all = format!("{shown:?}");
        assert!(!all.contains("tyr-") && !all.contains("```"), "{all}");

        // Without a tag: the paths decide; elsewhere: the built-in layout.
        let (_d, p) = project(
            &[
                (
                    "specs/a.md",
                    &DOC.replace("```xml tyr\n<tyr-doc tyr-layout=\"other\"/>\n```\n\n", ""),
                ),
                ("other/b.md", "Text.\n"),
            ],
            MODEL,
        );
        assert_eq!(
            document(
                &World::single(&p, &Arc::new(Graph::new(&p))),
                0,
                "specs/a.md"
            )
            .unwrap()
            .layout,
            LayoutChoice::Paths("spec".into())
        );
        let b = document(
            &World::single(&p, &Arc::new(Graph::new(&p))),
            0,
            "other/b.md",
        )
        .unwrap();
        assert_eq!(b.layout, LayoutChoice::Builtin);
        assert_eq!(
            b.parts,
            [Part::Text {
                line: 1,
                text: "Text.".into()
            }]
        );
        assert!(
            document(
                &World::single(&p, &Arc::new(Graph::new(&p))),
                0,
                "missing.md"
            )
            .is_err()
        );

        // The rules for an item type under each choice.
        let m = &p.model;
        let spec = m.item_layout(&LayoutChoice::Paths("spec".into()), m, "req");
        assert_eq!(
            (spec.left, spec.after),
            (vec!["key".to_string()], vec!["status".to_string()])
        );
        let other = m.item_layout(&LayoutChoice::Tag("other".into()), m, "req");
        assert_eq!(other.right, ["key"]);
        let builtin = m.item_layout(&LayoutChoice::Builtin, m, "req");
        assert_eq!(
            (builtin.left, builtin.right),
            (vec!["key".to_string()], vec!["status".to_string()])
        );
    }

    /// <tyr-item id="2c5394ea-2adf-42bb-b7ca-245d158ec855" type="unittest">
    /// An item's values as its layout places them: by place, a missing value left out, the
    /// short id in the margin only when nothing is there and the id is placed nowhere; a
    /// file's layout from its tag, else its paths, else the built-in one.
    /// <tyr-link type="verifies" target="5a3e391c-1d42-4539-882e-a48699479e60"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_laid_out() {
        let model = format!(
            "{MODEL}  - name: ids\n    items:\n      req: {{before: [id, key], right: [status], after: [nope_free]}}\n"
        )
        .replace("nope_free", "type");
        let (_d, p) = project(
            &[
                ("specs/a.md", DOC),
                (
                    "specs/b.md",
                    &DOC.replace("tyr-layout=\"other\"", "tyr-layout=\"ids\""),
                ),
                ("c.md", "Text.\n"),
            ],
            &model,
        );
        assert_eq!(
            layout_of_file(&p, "specs/a.md").unwrap(),
            LayoutChoice::Tag("other".into())
        );
        assert_eq!(layout_of_file(&p, "c.md").unwrap(), LayoutChoice::Builtin);
        let r1 = p
            .items
            .iter()
            .position(|it| it.file == "specs/b.md" && it.fields["key"] == "R-1")
            .unwrap();
        let graph = Arc::new(Graph::new(&p));
        let w = World::single(&p, &graph);
        let lay = |choice: LayoutChoice| {
            let page = Page {
                model: &p.model,
                choice: &choice,
            };
            lay_item(page, &w, ItemRef::local(r1))
        };
        let ids = lay(layout_of_file(&p, "specs/b.md").unwrap());
        assert_eq!(
            ids,
            LaidItem {
                left: vec![],
                right: vec![],
                before: vec![
                    ("id".into(), Value::from(p.items[r1].id.clone())),
                    ("key".into(), Value::from("R-1"))
                ],
                after: vec![("type".into(), Value::from("req"))],
                margin_id: false,
            }
        );
        let spec = lay(LayoutChoice::Tag("spec".into()));
        assert_eq!(
            (spec.left, spec.margin_id),
            (vec![Value::from("R-1")], false)
        );
        // Nothing on the left and the id not placed: the margin shows the short id.
        let other = lay(LayoutChoice::Tag("other".into()));
        assert_eq!(
            (other.right, other.margin_id),
            (vec![Value::from("R-1")], true)
        );
    }

    /// <tyr-item id="646fd365-64f4-4050-be93-f5b2ad55e772" type="unittest">
    /// The documents of a scope: each file with items once, in path order, with its count
    /// of items and of obsolete ones; files outside the scope are left out.
    /// <tyr-link type="verifies" target="c90344fb-5997-41fd-ba31-ede180a5dc95"></tyr-link>
    /// </tyr-item>
    #[test]
    fn documents_with_counts() {
        let old = DOC.replace("key=\"R-2\"", "key=\"R-3\" obsolete=\"true\"");
        let (_d, p) = project(
            &[
                ("specs/a.md", DOC),
                ("specs/b.md", &old.replace("R-1", "R-4")),
                ("c.md", "Text.\n"),
            ],
            MODEL,
        );
        let all = crate::api::scope::Scope::default();
        let docs = documents(&p, &all);
        let row = |f: &str, items, obsolete| DocCount {
            file: f.into(),
            items,
            obsolete,
            refs: 0,
            lists: 0,
            tables: 0,
            project: None,
            id: None,
            fields: BTreeMap::new(),
            item_types: None,
        };
        assert_eq!(docs, [row("specs/a.md", 2, 0), row("specs/b.md", 2, 1)]);
        let a = crate::api::scope::Scope::resolve_in(
            &p.model.root,
            &[&p.model.root],
            &["specs/a.md".to_string()],
        )
        .unwrap();
        assert_eq!(documents(&p, &a), [row("specs/a.md", 2, 0)]);
        assert_eq!(document_of(&p, "specs/b.md"), Some(row("specs/b.md", 2, 1)));
        assert_eq!(document_of(&p, "c.md"), None);
    }

    /// <tyr-item id="0b6f1d52-7a43-4c8e-9e1f-5d2a8c3b7e91" type="unittest" runs_on="linux, macos">
    /// A document is read by name only when its real path lies inside the project: a link
    /// to a file outside is refused as not allowed, one to a file inside is read.
    /// <tyr-link type="verifies" target="77f1ed84-59fe-4617-95ba-c5dcceadd85c"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn document_refuses_a_link_out_of_the_project() {
        let (d, p) = project(&[("notes.md", "Inside.\n")], MODEL);
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.md"), "Secret.\n").unwrap();
        let root = d.path();
        std::os::unix::fs::symlink(outside.path().join("secret.md"), root.join("out.md")).unwrap();
        std::os::unix::fs::symlink(root.join("notes.md"), root.join("in.md")).unwrap();
        let g = Arc::new(Graph::new(&p));
        let w = World::single(&p, &g);
        let e = document(&w, 0, "out.md").unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotAllowed, "{e}");
        assert!(
            e.to_string()
                .contains("'out.md' is a link to a file outside the project"),
            "{e}"
        );
        assert!(!e.to_string().contains("Secret"), "{e}");
        let inside = document(&w, 0, "in.md").unwrap();
        assert!(
            matches!(&inside.parts[..], [Part::Text { text, .. }] if text == "Inside."),
            "{:?}",
            inside.parts
        );
    }

    /// <tyr-item id="6c59b764-a6f9-48e2-af59-c995e63c8d58" type="unittest">
    /// An added text with a comment or a code fence it does not close is refused where a heading
    /// below it would then be hidden, and nothing is written; at the end of a document, where
    /// nothing is hidden, it is written, and the answer says that it is at the end. A tyr tag
    /// is made text outside code, references stay.
    /// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_added_text_hides_no_heading() {
        let text = "Intro.\n\n## A\n\nWords.\n\n## B\n";
        let (d, _) = project(&[("a.md", text), ("b.md", "Only text.\n")], MODEL);
        let mut ws = crate::api::Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
        let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
        let add = |file: &str, under: Option<&str>, text: &str| EditDocArgs {
            file: Some(d.path().join(file).to_string_lossy().into_owned()),
            add: Some(text.to_string()),
            under: under.map(str::to_string),
            ..Default::default()
        };
        for open in ["<!-- not closed", "```\ncode", "~~~\ncode\n```"] {
            let e = run_edit_doc(&mut ws, &add("a.md", Some("A"), open)).unwrap_err();
            assert_eq!(e.kind, crate::ErrorKind::InvalidInput);
            assert!(
                e.message.contains("the heading 'B' below it"),
                "{open}: {}",
                e.message
            );
        }
        assert_eq!(read("a.md"), text);
        run_edit_doc(&mut ws, &add("a.md", Some("A"), "<!-- closed -->\n\n### C")).unwrap();
        assert_eq!(
            read("a.md"),
            text.replace("## B", "<!-- closed -->\n\n### C\n\n## B")
        );
        let r = run_edit_doc(&mut ws, &add("b.md", None, "```\ncode")).unwrap();
        assert_eq!(r.place.unwrap().text, "at the end");
        assert_eq!(read("b.md"), "Only text.\n\n```\ncode\n");

        assert_eq!(
            crate::edit::structure_tags_as_text(
                "é <tyr-item> `<tyr-doc>` </tyr-field> <tyr-ref target=\"a\"/>\n\n```\n<tyr-link>\n```\n"
            ),
            "é &lt;tyr-item> `<tyr-doc>` &lt;/tyr-field> <tyr-ref target=\"a\"/>\n\n```\n<tyr-link>\n```\n"
        );
    }

    /// <tyr-item id="900a8a36-790c-4af9-b0e6-9440a6d98b99" type="unittest">
    /// An item of another project that a list or its query shows is placed with its key, its
    /// fields' kinds and its default layout by its own project's model, where the document's
    /// project has a type of that name with other fields and where it has none, in both
    /// directions; the document's layout for a type of that name goes on applying; the
    /// project's own items are placed by its own model.
    /// <tyr-link type="verifies" target="bddbb086-978a-4e8f-9e4b-274d2abc0ee1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn listed_items_by_their_own_model() {
        let d = tempfile::tempdir().unwrap();
        super::contradicting::contradicting(d.path());
        let placed = |dir: &str, file: &str| -> Vec<String> {
            let ws = crate::api::Workspace::open(&d.path().join(dir), crate::api::Access::ReadOnly)
                .unwrap();
            let args = DocArgs {
                file: Some(file.into()),
                item_text: true,
                ..DocArgs::default()
            };
            let r = run_doc(&ws, &args).unwrap();
            let line = |vs: &[DocValue]| -> String {
                (vs.iter())
                    .map(|v| {
                        let kind = v
                            .kind
                            .as_deref()
                            .map_or(String::new(), |k| format!(" ({k})"));
                        format!("{}={}{kind}", v.name, crate::graph::value_text(&v.value))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            (r.parts.iter())
                .filter_map(|p| p.item.as_ref())
                .map(|i| {
                    let l = i.placed.as_ref().unwrap();
                    let at = [&l.left, &l.right, &l.before, &l.after].map(|v| line(v));
                    format!("{}: {}", i.item, at.join(" | "))
                })
                .collect()
        };
        let prd = "PRD-4: key=PRD-4 | status=in_review |  | ";
        let rig = "RIG-7: code=RIG-7 | status=new |  | ";
        let bay = "bay nine: site=bay nine | status=in_review |  | ";
        let note = "NOTE-1: key=NOTE-1 | status=new |  | ";
        for dir in ["vehicle", "platform"] {
            assert_eq!(placed(dir, "list.md"), [prd, rig, bay, note], "{dir}");
        }
        // A query's list with a layout for every type.
        assert_eq!(
            placed("vehicle", "found.md"),
            [
                "PRD-4: status=in_review | key=PRD-4 |  | ",
                "RIG-7: status=new | key=RIG-7 |  | "
            ]
        );
        assert_eq!(
            placed("platform", "found.md"),
            [
                "bay nine: status=in_review | key=bay nine |  | ",
                "NOTE-1: status=new | key=NOTE-1 |  | "
            ]
        );
        // The page's layout for `prd_req`, whose items' values are their own.
        assert_eq!(
            placed("vehicle", "full.md"),
            [
                "PRD-4: key=PRD-4 | status=in_review | grade=asil_b | test_field=Some **bold** text (markdown), notes=Plain **stars** kept (text)",
                rig,
                "bay nine: key=bay nine | status=in_review | grade=asil_b | test_field=on, notes=Own **bold** notes (markdown)",
                note,
            ]
        );
        assert_eq!(
            placed("platform", "full.md"),
            [
                "PRD-4: id=aaaaaaaa-0000-4000-8000-000000000001 | grade=asil_b |  | key=PRD-4",
                rig,
                "bay nine: id=bbbbbbbb-0000-4000-8000-000000000001 | grade=asil_b |  | key=bay nine",
                note,
            ]
        );
    }
}
