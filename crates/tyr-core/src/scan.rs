//! Walk the project, parse every relevant file and build the item list.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::Result;
use serde::Serialize;
use serde_json::Value;

pub use crate::diagnostic::{Code, Diagnostic, Severity, sort_diagnostics};
use crate::model::{Model, WrittenStyle};
use crate::parse::{self, RawItem};

mod broken_links;
mod conflict;
pub(crate) use conflict::yaml as yaml_conflict;
mod example;
mod in_string;
mod near;
mod unread;
mod unscanned;
pub use broken_links::{Broken, Edit, Lead, Prose, Why};
use broken_links::{Targets, Tree};
pub(crate) use conflict::{conflicts, in_neither};
pub(crate) use example::{OLD_MAC, old_mac};
pub use unread::Unread;
pub(crate) use unread::may_be as may_be_selection;
pub(crate) use unscanned::unscanned_tags;
pub use unscanned::{files_for_items, item_types_for, markdown_files};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
    /// The id of the project the target is in (`project="…"`); `None` for this project.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// The fingerprint of the target as last reviewed (`reviewed="v2:sha256:…"`), for links
    /// of a reviewed type (see [`crate::review`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reviewed: Option<String>,
    /// The text between the link's tags: with `link_text: true`, the target's key, written
    /// by tyr (ADR 0016).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// Its attributes tyr does not know, as written: `check` warns of them and every edit
    /// keeps them.
    #[serde(skip)]
    pub unknown: Vec<(String, String)>,
    /// Its index among the item's `<tyr-link>` tags as written (`RawItem::links`).
    #[serde(skip)]
    pub nth: usize,
    #[serde(skip)]
    pub line: usize,
    #[serde(skip)]
    pub col: usize,
}

/// A field as written in the file, before validation.
#[derive(Debug, Clone, PartialEq)]
pub struct RawFieldValue {
    pub name: String,
    pub value: String,
    pub line: usize,
    pub col: usize,
    /// True if written as `<tyr-field>`, false if as an attribute.
    pub node: bool,
    /// The attributes of its `<tyr-field>` tyr does not know, as [`Link::unknown`].
    pub unknown: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Raw `id` attribute as written.
    pub raw_id: Option<String>,
    /// Canonical id (lower-case hyphenated UUID) when the raw id is a valid UUID, otherwise
    /// the raw id. Empty when missing.
    pub id: String,
    pub item_type: String,
    /// Relative to the project root, `/`-separated.
    pub file: String,
    pub path: PathBuf,
    pub file_type: String,
    pub line: usize,
    pub col: usize,
    /// The line of the closing tag (or of the item's last text when it has none).
    pub end_line: usize,
    pub raw_fields: Vec<RawFieldValue>,
    /// Retired with `obsolete="true"`: hidden from listings by default, still checked.
    pub obsolete: bool,
    /// Typed field values (string when the model does not know the field or the value is
    /// invalid).
    pub fields: BTreeMap<String, Value>,
    pub links: Vec<Link>,
    pub data: String,
    pub title: String,
    pub terminated: bool,
    /// For a Markdown item whose tags can be rewritten: how they are written. `None` for
    /// other items.
    pub tag_style: Option<WrittenStyle>,
    /// Shortest unique prefix of the id (at least 8 characters), set after the scan.
    pub short: String,
    /// For a Markdown item with a heading: the anchor of its first heading, as rendered
    /// Markdown names it (`#brake-on-pedal`), for links to the item.
    pub anchor: Option<String>,
    /// What each reference in the item's text names, in order: `project:target:show`. In a
    /// project's scan the target is the id, also for a reference naming its target by key
    /// or short id in this project; in a single file's scan it is as written.
    /// Counted in the review fingerprint in place of the references as written.
    pub ref_targets: Vec<String>,
    /// The document the item is written in: an index into [`Project::docs`]. Set by
    /// [`Project::scan`]; 0 in a single file's scan.
    pub doc: usize,
    /// For an item in source code whose type shall stand at a test function
    /// (`test_function: true`): where it stands instead, when it does not.
    pub no_test: Option<Box<crate::edit::places::NoTest>>,
    /// Its hash, once computed ([`Item::hash`]).
    hashed: Hashed,
}

/// An item's hash once computed: of fields a project's items keep as they were read, so
/// it stays true for the item and its clones. Two items compare by their other fields,
/// whether or not it was computed for either, and show the same.
#[derive(Clone, Default)]
struct Hashed(std::sync::OnceLock<String>);

impl PartialEq for Hashed {
    fn eq(&self, _: &Hashed) -> bool {
        true
    }
}

impl std::fmt::Debug for Hashed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hashed")
    }
}

/// A `<tyr-ref>` (ADR 0015): a reference to an item, written in an item's text or in a
/// document's text outside items.
#[derive(Debug, Clone, PartialEq)]
pub struct Ref {
    /// Relative to the project root, `/`-separated.
    pub file: String,
    pub line: usize,
    pub col: usize,
    /// The target as written: an id (canonical when it is a UUID), else a key.
    pub target: String,
    /// The id of the project the target is in (`project="…"`); `None` for this project.
    pub project: Option<String>,
    pub show: crate::refs::Show,
    /// The text between the tags, as written; `None` when self-closing.
    pub content: Option<String>,
    /// The item it is written in (an index into [`Project::items`]).
    pub item: Option<usize>,
    /// The list it is a child of (an index into [`Project::lists`]).
    pub list: Option<usize>,
}

/// A `<tyr-list>`: the items of its `<tyr-ref>` and `<tyr-query>` children shown as
/// blocks; or a `<tyr-table>`, which shows them as rows.
#[derive(Debug, Clone, PartialEq)]
pub struct RefList {
    /// For a table: its columns, as `tyr list --select` names them.
    pub columns: Option<crate::refs::ColumnNames>,
    /// For a table: the lines of its text (the rows tyr writes), trimmed, without comment
    /// markers, a blockquote's `>` or empty lines.
    pub content: Vec<String>,
    /// For a table: the width of the prefix its rows are written with (a comment marker,
    /// indentation), for fitting it to the line width.
    pub indent: usize,
    /// For a table in a documentation comment: its rows go in a text fence, so that
    /// rendered documentation keeps them as written.
    pub fenced: bool,
    pub file: String,
    pub line: usize,
    pub col: usize,
    /// The line of the closing tag.
    pub end_line: usize,
    /// The item it is written in (an index into [`Project::items`]).
    pub item: Option<usize>,
    /// The layout it shows its items by, when it names one.
    pub layout: Option<String>,
    /// A hash of all that is written from its tag to its closing tag, its text too, without
    /// comment markers: whether it still reads as it was shown.
    pub hash: String,
}

/// A `<tyr-query>`: the items a CEL query finds, as rows of the `<tyr-list>` it is in.
#[derive(Debug, Clone, PartialEq)]
pub struct RefQuery {
    pub file: String,
    pub line: usize,
    pub col: usize,
    /// Its attributes.
    pub spec: crate::refs::QuerySpec,
    /// The lines between the tags, trimmed and without comment markers or empty lines;
    /// `None` when self-closing.
    pub content: Option<Vec<String>>,
    /// Whether the attributes are well formed (else it lists nothing and is not checked).
    pub valid: bool,
    /// The item it is written in (an index into [`Project::items`]).
    pub item: Option<usize>,
    /// The list it is a child of (an index into [`Project::lists`]).
    pub list: usize,
}

/// A hash of a text, as [`Item::hash`] gives one for an item: 16 hex digits. The model
/// file and a document's prose are compared by it for `expected` (ADR 0022).
pub fn text_hash(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

impl Item {
    /// A hash of what the item holds as read: its type, fields, links (with their review
    /// state), text, the attributes tyr does not know, and whether it is obsolete; not
    /// where it stands. A write given an `expected` hash is refused when the item's hash
    /// differs (ADR 0022). 16 hex digits.
    /// Computed once per item: a parse kept for a rescan keeps it (ADR 0030).
    pub fn hash(&self) -> String {
        self.hashed.0.get_or_init(|| self.compute_hash()).clone()
    }

    /// Whether `other`, another version of the item, is the same but for the reviews its links
    /// record.
    pub(crate) fn same_but_reviews(&self, other: &Item) -> bool {
        let without = |it: &Item| {
            let mut it = it.clone();
            it.links.iter_mut().for_each(|l| l.reviewed = None);
            it.compute_hash()
        };
        self.hash() == other.hash() || without(self) == without(other)
    }

    /// The item, its fields and its links are taken apart by name, without `..`: a new part
    /// does not compile until it is decided here whether it counts. One that few items have
    /// is added at the end and only where it is there, as `unknown` is, so that the hash of
    /// every other item stays as it was.
    fn compute_hash(&self) -> String {
        use sha2::{Digest, Sha256};
        let Item {
            item_type,
            raw_fields,
            obsolete,
            links,
            data,
            // What it is called, which whoever compares items looks at itself.
            raw_id: _,
            id: _,
            short: _,
            // Where it stands and how it is written.
            file: _,
            path: _,
            file_type: _,
            line: _,
            col: _,
            end_line: _,
            terminated: _,
            tag_style: _,
            doc: _,
            no_test: _,
            // Read from the parts above, by the model or the project.
            fields: _,
            title: _,
            anchor: _,
            ref_targets: _,
            hashed: _,
        } = self;
        let mut h = Sha256::new();
        let mut put = |s: &str| {
            h.update((s.len() as u64).to_le_bytes());
            h.update(s.as_bytes());
        };
        put(item_type);
        put(if *obsolete { "obsolete" } else { "" });
        // For each that has some: which field or link it is, how many, and each of them.
        let mut last: Vec<String> = Vec::new();
        let mut keep = |what: &str, n: usize, unknown: &[(String, String)]| {
            if !unknown.is_empty() {
                last.extend([what.to_string(), n.to_string(), unknown.len().to_string()]);
                last.extend(unknown.iter().flat_map(|(k, v)| [k.clone(), v.clone()]));
            }
        };
        for (n, f) in raw_fields.iter().enumerate() {
            let RawFieldValue {
                name,
                value,
                line: _,
                col: _,
                node: _,
                unknown,
            } = f;
            put(name);
            put(value);
            keep("field", n, unknown);
        }
        for (n, l) in links.iter().enumerate() {
            let Link {
                link_type,
                target,
                project,
                reviewed,
                text,
                unknown,
                nth: _,
                line: _,
                col: _,
            } = l;
            put(link_type);
            put(target);
            put(project.as_deref().unwrap_or(""));
            put(reviewed.as_deref().unwrap_or(""));
            put(text.as_deref().unwrap_or(""));
            keep("link", n, unknown);
        }
        put(data);
        last.iter().for_each(|s| put(s));
        h.finalize()
            .iter()
            .take(8)
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The title as its Markdown is written in the text (`Keep \#3`), which reads back as
    /// [`Item::title`]; the title itself when the model takes it from elsewhere.
    pub fn title_as_written(&self, model: &Model) -> String {
        let Some(ft) = model.file_type(&self.file_type) else {
            return self.title.clone();
        };
        let text = crate::refs::without_tags(&self.data);
        (ft.format.title_as_written(&text))
            .map(|t| t.split_whitespace().collect::<Vec<_>>().join(" "))
            // From a pattern or a field, the title is something else.
            .filter(|t| ft.format.plain_title(t) == self.title)
            .unwrap_or_else(|| self.title.clone())
    }

    /// The value a layout names: a field's, or a built-in property's (see
    /// [`crate::model::LAYOUT_PROPERTIES`]).
    pub fn value(&self, name: &str) -> Option<Value> {
        match name {
            "id" => Some(Value::from(self.id.clone())),
            "type" => Some(Value::from(self.item_type.clone())),
            "file" => Some(Value::from(self.file.clone())),
            "line" => Some(Value::from(self.line)),
            _ => self.fields.get(name).cloned(),
        }
    }

    pub fn short_id(&self) -> &str {
        if self.short.is_empty() {
            short_id(&self.id)
        } else {
            &self.short
        }
    }

    pub fn location(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

pub fn short_id(id: &str) -> &str {
    if id.is_empty() {
        return "-";
    }
    id.get(..8).unwrap_or(id)
}

pub fn canonical_id(raw: &str) -> String {
    match uuid::Uuid::parse_str(raw.trim()) {
        Ok(u) => u.hyphenated().to_string(),
        Err(_) => raw.trim().to_string(),
    }
}

#[derive(Clone)]
pub struct Project {
    pub model: Model,
    pub items: Vec<Item>,
    /// Every `<tyr-ref>`, by file and then in file order.
    pub refs: Vec<Ref>,
    pub lists: Vec<RefList>,
    /// Every `<tyr-query>`, by file and then in file order.
    pub queries: Vec<RefQuery>,
    /// The files tyr tracks as documents: those with items, references, lists or a
    /// `<tyr-doc>` tag, in path order.
    pub docs: Vec<Document>,
    /// Problems found while reading and parsing files.
    pub diagnostics: Vec<Diagnostic>,
    /// Where an item is not read that may be of a selection type (ADR 0047), by file and line.
    pub unread: Vec<Unread>,
    /// The files with the marker lines of a merge conflict in code, by path: an example, unless
    /// a merge left it there ([`crate::api::check::in_code`]).
    pub(crate) marked: Vec<String>,
    /// The files the scan found `<tyr-` in, documents or not, and those it could not read
    /// (not UTF-8, unreadable): project-relative with `/`, sorted. A long-running front end
    /// looks at these often and walks the tree for the others rarely (ADR 0030).
    pub known_files: Vec<String>,
    pub files_scanned: usize,
    /// Bytes read from the scanned files.
    pub bytes_scanned: u64,
    /// The links between documents that lead nowhere, where the model asks for them
    /// (`broken_links:`; ADR 0067), in the order of files and lines.
    pub broken_links: Vec<Broken>,
    /// Derived values that could not be computed (ADR 0026).
    pub derive_errors: Vec<crate::derive::DeriveError>,
    /// Time spent computing derived values, part of the scan.
    pub derive_time: std::time::Duration,
    /// Each tagged file's parse, by project-relative path, with the stamp it was read at,
    /// for a rescan to reuse (ADR 0030). Empty unless the scan was asked to keep them
    /// ([`Project::scan_with`], [`Keep`]); shared by the clones of a project.
    pub parses: std::sync::Arc<Parses>,
    /// What stands where a problem of a tag was found ([`near`]), by file, line and column.
    pub(crate) near: std::collections::HashMap<(String, usize, usize), String>,
}

/// What a scan keeps of each tagged file's parse ([`Project::parses`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Keep {
    /// Nothing: the project is read once.
    #[default]
    Nothing,
    /// For a front end that keeps running and watches the disk (ADR 0030): each parse
    /// without its raw tags, with the time and length its file was read at, its items'
    /// hashes computed; a rescan reuses it when the file's stamp is the same and settled.
    /// A file a write just wrote keeps the edit's parse whole, with its text: a rescan
    /// reading the file compares the bytes and reuses it when they are the same, and the
    /// next write's edit takes it ([`Parsed::for_edit`]). It stays whole while the file
    /// holds that text, so that the files kept whole are at most those written since the
    /// workspace was opened (or last scanned in full).
    Stamped,
    /// For a one-shot write (the command line, MCP over standard input): each parse
    /// whole, with its raw tags and the text it was made of, so that the write's edit
    /// takes the parse of the file it edits, and the read after the write the parses of
    /// the files it did not change, while each file holds that text. No stamp is trusted.
    Whole,
}

impl Keep {
    /// What the external projects of a workspace keeping `self` keep: they are not
    /// written, so a one-shot write keeps nothing of theirs.
    pub fn for_externals(self) -> Keep {
        match self {
            Keep::Whole => Keep::Nothing,
            k => k,
        }
    }
}

/// The parses a scan kept, by project-relative path.
pub type Parses = std::collections::HashMap<String, Parsed>;

/// How long a file's time must lie before the moment a scan started reading for its parse
/// to be reused: a file rewritten within a coarse clock's tick of being read can keep
/// its time and length (FAT and some file servers count in 2 s).
pub const SETTLED: std::time::Duration = std::time::Duration::from_secs(2);

/// A file's parse kept for the next rescan (ADR 0030): as [`scan_text`] gave it, before a
/// project was assembled from it, without the raw tags, which only edits use, unless it is
/// kept whole with its text ([`Keep`]).
#[derive(Clone)]
pub struct Parsed {
    /// The time and length of the file it was read from, from the open file.
    stamp: crate::disk::Stamp,
    /// Its time lay at least [`SETTLED`] before the scan started reading: a later rewrite
    /// changes the time.
    settled: bool,
    scan: std::sync::Arc<FileScan>,
    /// The file's text, when the model asks the check to read prose (`plain_keys`): a
    /// rescan keeps a state only when it is the same ([`Project::reads_as`]).
    text: Option<std::sync::Arc<str>>,
    /// When `scan` is whole, with its raw tags: the text it was made of, which a file
    /// read is compared with to reuse it, and an edit to take it.
    whole: Option<std::sync::Arc<str>>,
    /// The file has no tag: it is read for its anchors, which a document's link names.
    anchors_only: bool,
}

impl Parsed {
    /// Whether it may stand for the file stamped `stamp` now, instead of reading it.
    pub fn reusable(&self, stamp: &crate::disk::Stamp) -> bool {
        self.settled && stamp.is_some() && *stamp == self.stamp
    }

    /// Whether its file had the stamp `stamp` when it was read.
    pub(crate) fn read_at(&self, stamp: &crate::disk::Stamp) -> bool {
        self.stamp == *stamp
    }

    /// The parse whole, with its raw tags, when it was made of exactly `text`: what
    /// [`scan_text`] gives for it.
    pub(crate) fn for_edit(&self, text: &str) -> Option<std::sync::Arc<FileScan>> {
        (self.whole.as_deref() == Some(text)).then(|| self.scan.clone())
    }

    /// The file's text as it was read, when the model has the check read prose.
    pub fn text(&self) -> Option<&str> {
        self.text.as_deref()
    }
}

/// A document: a file with items, references, lists or a `<tyr-doc>` tag. An item of the
/// built-in type [`crate::model::DOC_TYPE`], kept apart from [`Project::items`]: it has no
/// tag of its own to edit, and links cannot point to it.
#[derive(Debug, Clone)]
pub struct Document {
    /// The id its `<tyr-doc id="…">` gives (canonical), else its key.
    pub id: String,
    /// The `id` attribute as written, if any.
    pub raw_id: Option<String>,
    /// Project-relative, `/`-separated: the document's key.
    pub key: String,
    /// The file name, the key's last part.
    pub name: String,
    /// The directory the document is in, project-relative (`""` at the root).
    pub dir: String,
    /// Its `<tyr-doc>` tag, if it has one.
    pub tag: Option<crate::parse::RawDoc>,
    /// Its items: a range of [`Project::items`].
    pub items: std::ops::Range<usize>,
    /// Its fields as its `<tyr-doc>` writes them.
    pub raw_fields: Vec<RawFieldValue>,
    /// Typed field values (string when the model does not know the field or the value is
    /// invalid).
    pub fields: BTreeMap<String, Value>,
    /// Its first heading (Markdown), else its name.
    pub title: String,
    /// How its `<tyr-doc>` is written (Markdown, a tag that can be rewritten).
    pub tag_style: Option<WrittenStyle>,
    /// Line and column of its `<tyr-doc>`, else 1, 1.
    pub line: usize,
    pub col: usize,
}

impl Document {
    /// The document at `key` as `fs`, its file's scan, gives it; takes what it needs of it.
    pub(crate) fn new(
        model: &Model,
        key: String,
        fs: &mut FileScan,
        items: std::ops::Range<usize>,
    ) -> Self {
        let (dir, name) = match key.rsplit_once('/') {
            Some((d, n)) => (d.to_string(), n.to_string()),
            None => (String::new(), key.clone()),
        };
        let tag = fs.doc.take();
        let raw_id = tag
            .as_ref()
            .and_then(|t| t.attrs.iter().find(|(k, _)| k == "id"))
            .map(|(_, v)| v.clone());
        let raw_fields = std::mem::take(&mut fs.doc_fields);
        let mut fields = BTreeMap::new();
        for f in &raw_fields {
            // A blank value is no value (ADR 0038); `raw_fields` keeps it as written.
            if fields.contains_key(&f.name) || f.value.trim().is_empty() {
                continue;
            }
            let v = (model.documents.field(&f.name))
                .and_then(|d| d.parse(&f.value).ok())
                .unwrap_or_else(|| Value::String(f.value.clone()));
            fields.insert(f.name.clone(), v);
        }
        Document {
            id: raw_id.as_deref().map_or_else(|| key.clone(), canonical_id),
            raw_id,
            title: fs.doc_title.take().unwrap_or_else(|| name.clone()),
            key,
            name,
            dir,
            tag,
            items,
            raw_fields,
            fields,
            tag_style: fs.doc_style,
            line: fs.doc_line.0,
            col: fs.doc_line.1,
        }
    }

    /// The value of a built-in field (`name`, `key`, `dir`, `id`, `type`, `title`) or of
    /// one of its fields.
    pub fn value(&self, name: &str) -> Option<Value> {
        Some(match name {
            "name" => Value::String(self.name.clone()),
            "key" | "file" => Value::String(self.key.clone()),
            "dir" => Value::String(self.dir.clone()),
            "id" => Value::String(self.id.clone()),
            "type" => Value::String(crate::model::DOC_TYPE.to_string()),
            "title" => Value::String(self.title.clone()),
            _ => return self.fields.get(name).cloned(),
        })
    }
}

/// The byte offset each line of `text` starts at; after a last `\n`, also the text's end.
pub(crate) fn line_starts(text: &str) -> Vec<usize> {
    std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect()
}

/// Line and column (both 1-based, column in characters) of a byte offset. It remembers the
/// line it found last, so it is not shared between threads (not `Sync`).
pub struct LineIndex {
    starts: Vec<usize>,
    /// The line last found (1-based): a scan asks for offsets mostly in order.
    last: std::cell::Cell<usize>,
    /// The offset last asked for and its column: many items can stand on one line.
    column: std::cell::Cell<(usize, usize)>,
}

impl LineIndex {
    pub fn new(text: &str) -> LineIndex {
        LineIndex {
            starts: line_starts(text),
            last: std::cell::Cell::new(1),
            column: std::cell::Cell::new((0, 1)),
        }
    }

    pub fn pos(&self, text: &str, offset: usize) -> (usize, usize) {
        let line = self.line(offset);
        let (start, offset) = (self.starts[line - 1], offset.min(text.len()));
        let (from, before) = match self.column.get() {
            (at, col) if start < at && at <= offset => (at, col),
            _ => (start, 1),
        };
        #[cfg(test)]
        crate::growth::step_by(offset.saturating_sub(from));
        let mut part = &text[from..offset];
        if from == start {
            part = part.trim_start_matches('\u{feff}');
        }
        let col = before + part.chars().count();
        self.column.set((offset, col));
        (line, col)
    }

    /// The 1-based line of `offset`: the number of lines starting at or before it. Looked
    /// for a few lines on from the line last found, else by bisection, which for every tag
    /// of a large file would jump about its many line starts.
    fn line(&self, offset: usize) -> usize {
        let s = &self.starts;
        let mut line = self.last.get();
        if s[line - 1] <= offset {
            let near = (line + 16).min(s.len());
            while line < near && s[line] <= offset {
                #[cfg(test)]
                crate::growth::step();
                line += 1;
            }
        }
        if s[line - 1] > offset || s.get(line).is_some_and(|&n| n <= offset) {
            line = s.partition_point(|&n| {
                #[cfg(test)]
                crate::growth::step();
                n <= offset
            });
        }
        self.last.set(line);
        line
    }
}

/// Result of parsing one file.
#[derive(PartialEq)]
pub struct FileScan {
    pub items: Vec<Item>,
    pub raw: Vec<RawItem>,
    /// The document's `<tyr-doc>` tag, if it has one.
    pub doc: Option<crate::parse::RawDoc>,
    /// The fields its `<tyr-doc>` gives.
    pub doc_fields: Vec<RawFieldValue>,
    /// Line and column of its `<tyr-doc>`, else 1, 1.
    pub doc_line: (usize, usize),
    /// How its `<tyr-doc>` is written, in Markdown when it can be rewritten.
    pub doc_style: Option<WrittenStyle>,
    /// Its first heading, for a Markdown document.
    pub doc_title: Option<String>,
    /// References and lists; their `item` indexes `items`.
    pub refs: Vec<Ref>,
    pub raw_refs: Vec<crate::parse::RawRef>,
    pub raw_lists: Vec<crate::parse::RawList>,
    pub lists: Vec<RefList>,
    pub queries: Vec<RefQuery>,
    pub raw_queries: Vec<crate::parse::RawQuery>,
    pub diagnostics: Vec<Diagnostic>,
    /// [`Project::unread`], of this file.
    pub unread: Vec<Unread>,
    /// Whether it is of [`Project::marked`].
    pub(crate) marked: bool,
    /// The links and anchors of a Markdown file, where the model has them judged
    /// (`broken_links:`; ADR 0067).
    pub prose: Option<std::sync::Arc<Prose>>,
    /// [`Project::near`], of this file: by line and column.
    pub(crate) near: Vec<(usize, usize, String)>,
}

impl FileScan {
    /// Whether tyr tracks the file as a document: it has items, references, lists or a
    /// `<tyr-doc>` tag.
    pub fn is_document(&self) -> bool {
        !self.items.is_empty()
            || !self.refs.is_empty()
            || !self.lists.is_empty()
            || self.doc.is_some()
    }

    /// Whether it parses as `other` but for the raw tags: what a project assembled
    /// from it takes ([`FileScan::kept`]).
    pub(crate) fn same_kept(&self, other: &FileScan) -> bool {
        // Every field named, so that a new one is not forgotten.
        let FileScan {
            items,
            raw: _,
            doc,
            doc_fields,
            doc_line,
            doc_style,
            doc_title,
            refs,
            raw_refs: _,
            raw_lists: _,
            lists,
            queries,
            raw_queries: _,
            diagnostics,
            unread,
            marked,
            prose,
            near,
        } = self;
        *items == other.items
            && *doc == other.doc
            && *doc_fields == other.doc_fields
            && *doc_line == other.doc_line
            && *doc_style == other.doc_style
            && *doc_title == other.doc_title
            && *refs == other.refs
            && *lists == other.lists
            && *queries == other.queries
            && *diagnostics == other.diagnostics
            && *unread == other.unread
            && *marked == other.marked
            && *prose == other.prose
            && *near == other.near
    }

    /// What assembling a project takes of it ([`Parsed`]): all but the raw tags, left
    /// empty.
    pub(crate) fn kept(&self) -> FileScan {
        FileScan {
            items: self.items.clone(),
            raw: Vec::new(),
            doc: self.doc.clone(),
            doc_fields: self.doc_fields.clone(),
            doc_line: self.doc_line,
            doc_style: self.doc_style,
            doc_title: self.doc_title.clone(),
            refs: self.refs.clone(),
            raw_refs: Vec::new(),
            raw_lists: Vec::new(),
            lists: self.lists.clone(),
            queries: self.queries.clone(),
            raw_queries: Vec::new(),
            diagnostics: self.diagnostics.clone(),
            unread: self.unread.clone(),
            marked: self.marked,
            prose: self.prose.clone(),
            near: self.near.clone(),
        }
    }

    /// Of a file that is one line to tyr ([`old_mac`]): nothing of it is read.
    fn of_old_mac(model: &Model, rel: &str, text: &str) -> FileScan {
        let d = Diagnostic {
            item: None,
            file: rel.to_string(),
            line: 1,
            col: 1,
            severity: Severity::Error,
            code: Code::ItemNotRead,
            message: OLD_MAC.to_string(),
        };
        FileScan {
            unread: (unread::in_bytes(model, text.as_bytes(), &d).into_iter()).collect(),
            diagnostics: vec![d],
            ..FileScan::nothing()
        }
    }

    /// Of a file without tags, read for its anchors alone.
    fn of_anchors(prose: std::sync::Arc<Prose>) -> FileScan {
        FileScan {
            prose: Some(prose),
            ..FileScan::nothing()
        }
    }

    fn nothing() -> FileScan {
        FileScan {
            items: Vec::new(),
            raw: Vec::new(),
            doc: None,
            doc_fields: Vec::new(),
            doc_line: (1, 1),
            doc_style: None,
            doc_title: None,
            refs: Vec::new(),
            raw_refs: Vec::new(),
            raw_lists: Vec::new(),
            lists: Vec::new(),
            queries: Vec::new(),
            raw_queries: Vec::new(),
            diagnostics: Vec::new(),
            unread: Vec::new(),
            marked: false,
            prose: None,
            near: Vec::new(),
        }
    }
}

/// Attributes of `<tyr-item>` that tyr itself defines; the others are fields.
pub const BUILTIN_ATTRIBUTES: [&str; 3] = ["id", "type", "obsolete"];

/// Attributes of `<tyr-doc>` that tyr itself defines; the others are the document's fields.
pub const DOC_ATTRIBUTES: [&str; 2] = ["id", "tyr-layout"];

/// Parse one file's text. `rel` is its project-relative path.
pub fn scan_text(model: &Model, path: &Path, rel: &str, text: &str) -> Option<FileScan> {
    if old_mac(text) {
        model.file_type_for(path)?;
        return Some(FileScan::of_old_mac(model, rel, text));
    }
    scan_text_views(model, path, rel, text).map(|(fs, _)| fs)
}

/// The values of the fields written in an item of type `ty`, as its model types them: the
/// first of a name counts; `check` reports the others.
pub(crate) fn typed_fields(
    ty: Option<&crate::model::ItemType>,
    raw: &[RawFieldValue],
) -> BTreeMap<String, Value> {
    let mut fields = BTreeMap::new();
    for f in raw {
        // A blank value is no value (ADR 0038); `raw_fields` keeps it as written.
        if fields.contains_key(&f.name) || f.value.trim().is_empty() {
            continue;
        }
        let v = ty
            .and_then(|d| d.field(&f.name))
            .and_then(|d| d.parse(&f.value).ok())
            .unwrap_or_else(|| Value::String(f.value.clone()));
        fields.insert(f.name.clone(), v);
    }
    fields
}

/// [`scan_text`], with the views of the text it was parsed from, for an edit, which reads
/// them too.
pub(crate) fn scan_text_views(
    model: &Model,
    path: &Path,
    rel: &str,
    text: &str,
) -> Option<(FileScan, crate::formats::Views)> {
    let ft = model.file_type_for(path)?;
    #[cfg(test)]
    counted(&PARSES, &model.root.join(rel));
    let views = ft.format.views(text);
    let markdown = ft.is_markdown();
    let parsed = parse::parse(&views);
    let idx = LineIndex::new(text);
    let mut diagnostics: Vec<Diagnostic> = parsed
        .issues
        .iter()
        .map(|i| {
            let (line, col) = idx.pos(text, i.offset);
            Diagnostic {
                item: None,
                file: rel.to_string(),
                line,
                col,
                // Another tool's attribute is kept (SW-EDIT-2): only a warning.
                severity: if i.code == Code::UnknownAttribute {
                    Severity::Warning
                } else {
                    Severity::Error
                },
                code: i.code,
                message: i.message.clone(),
            }
        })
        .collect();
    let open = conflicts(text, Some(&views.scan), &*ft.format);
    let marked = conflict::in_code(text, &open);
    let multiple =
        |name: &str| (model.items.iter()).any(|t| t.field(name).is_some_and(|f| f.multiple));
    let remedies = conflict::remedies(text, &*ft.format, &open, &multiple);
    for (r, remedy) in open.iter().zip(remedies) {
        let (line, col) = idx.pos(text, r.start);
        let (to, _) = idx.pos(text, r.end);
        diagnostics.push(Diagnostic {
            item: None,
            file: rel.to_string(),
            line,
            col,
            severity: Severity::Error,
            code: Code::ConflictMarker,
            message: format!("a merge conflict is not resolved (to line {to}): {remedy}"),
        });
    }
    // Tags after a region never closed are hidden in it (ADR 0038).
    if let Some(u) = views.unclosed
        && let Some(found) = memchr::memmem::find(&text.as_bytes()[u.at..], b"<tyr-item")
    {
        let (line, col) = idx.pos(text, u.at);
        let (tag, _) = idx.pos(text, u.at + found);
        let (what, fix) = match u.fence {
            true => ("code fence", "close the fence"),
            false => ("string literal", "close it"),
        };
        diagnostics.push(Diagnostic {
            item: None,
            file: rel.to_string(),
            line,
            col,
            severity: Severity::Error,
            code: Code::UnclosedCode,
            message: format!(
                "this {what} is never closed: the `<tyr-item` at line {tag} and any after it \
                 are not read; {fix}"
            ),
        });
    }

    if markdown {
        diagnostics.extend(example::not_read(rel, text, &views, &parsed.items, &idx));
    } else {
        diagnostics.extend(in_string::not_read(rel, text, &views, &*ft.format, &idx));
    }
    let hidden = views.unclosed.map(|u| u.at);
    let read = (text, views.scan.as_str());
    let unread = unread::in_text(model, rel, read, &parsed, &diagnostics, &open, hidden);

    let mut items = Vec::new();
    for raw in &parsed.items {
        let (line, col) = idx.pos(text, raw.open.start);
        if markdown && raw.in_quote(text) {
            diagnostics.push(Diagnostic {
                item: None,
                file: rel.to_string(),
                line,
                col,
                severity: Severity::Warning,
                code: Code::ItemInQuote,
                message: format!("the item is {}", parse::IN_QUOTE),
            });
        }
        let raw_id = raw.written_id().map(str::to_string);
        let item_type = raw.attr("type").unwrap_or("").to_string();
        let obsolete = match raw.attr("obsolete").map(str::trim) {
            None | Some("false") => false,
            Some("true") => true,
            Some(other) => {
                diagnostics.push(Diagnostic {
                    item: None,
                    file: rel.to_string(),
                    line,
                    col,
                    severity: Severity::Error,
                    code: Code::InvalidObsolete,
                    message: format!("obsolete=\"{other}\" must be \"true\" or \"false\""),
                });
                false
            }
        };
        let mut raw_fields = Vec::new();
        for (k, v) in &raw.attrs {
            if !BUILTIN_ATTRIBUTES.contains(&k.as_str()) {
                raw_fields.push(RawFieldValue {
                    name: k.clone(),
                    value: v.clone(),
                    line,
                    col,
                    node: false,
                    unknown: Vec::new(),
                });
            }
        }
        for f in &raw.fields {
            let (fl, fc) = idx.pos(text, f.span.start);
            match &f.name {
                Some(n) => raw_fields.push(RawFieldValue {
                    name: n.clone(),
                    value: f.value.clone(),
                    line: fl,
                    col: fc,
                    node: true,
                    unknown: f.unknown.clone(),
                }),
                None => diagnostics.push(Diagnostic {
                    item: None,
                    file: rel.to_string(),
                    line: fl,
                    col: fc,
                    severity: Severity::Error,
                    code: Code::MalformedTag,
                    message: "<tyr-field> has no name attribute".into(),
                }),
            }
        }
        let mut links = Vec::new();
        for (nth, l) in raw.links.iter().enumerate() {
            let (ll, lc) = idx.pos(text, l.span.start);
            match (&l.link_type, &l.target) {
                (Some(t), Some(target)) => links.push(Link {
                    link_type: t.clone(),
                    target: canonical_id(target),
                    project: l
                        .project
                        .as_ref()
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty()),
                    reviewed: l.reviewed.as_ref().map(|r| r.trim().to_string()),
                    text: l.text.clone(),
                    unknown: l.unknown.clone(),
                    nth,
                    line: ll,
                    col: lc,
                }),
                _ => diagnostics.push(Diagnostic {
                    item: None,
                    file: rel.to_string(),
                    line: ll,
                    col: lc,
                    severity: Severity::Error,
                    code: Code::MalformedTag,
                    message: "<tyr-link> needs both a type and a target attribute".into(),
                }),
            }
        }

        let it_def = model.item_type(&item_type);
        let fields = typed_fields(it_def, &raw_fields);

        // The item type's title source, else the file type's, else the format's default;
        // from the text without reference and list tags (their content stays).
        let text_only = crate::refs::without_tags(&raw.data);
        let title = it_def
            .and_then(|d| d.title.as_ref())
            .or(ft.title.as_ref())
            .and_then(|src| src.title(&text_only, &fields))
            .or_else(|| ft.format.title(&text_only))
            .unwrap_or_default();

        items.push(Item {
            id: raw_id.as_deref().map(canonical_id).unwrap_or_default(),
            raw_id,
            item_type,
            file: rel.to_string(),
            path: path.to_path_buf(),
            file_type: ft.name.clone(),
            line,
            col,
            end_line: idx
                .pos(text, raw.close.as_ref().map_or(raw.body.end, |c| c.start))
                .0
                .max(line),
            raw_fields,
            obsolete,
            fields,
            links,
            data: raw.data.clone(),
            title,
            terminated: raw.close.is_some(),
            // Only Markdown items have a tag style; check.rs compares it with the model.
            tag_style: (markdown && raw.convertible(text, &views, ft.tags))
                .then(|| raw.written_style(text, &views)),
            short: String::new(),
            anchor: None,
            ref_targets: Vec::new(),
            doc: 0,
            no_test: None,
            hashed: Hashed::default(),
        });
    }
    if markdown {
        crate::refs::set_anchors(&mut items, text, ft.anchors);
    }
    let (refs, mut lists, queries) =
        crate::refs::scan_refs(&parsed, &views, text, rel, &idx, &mut diagnostics);
    // Tables: the prefix their rows take. Whether their columns are right takes the projects
    // they ask, which one file does not know (`refs::check_tables`).
    if parsed.lists.iter().any(|l| l.columns.is_some()) {
        let styles = ft.format.comment_styles();
        let lines = crate::edit::TextLines::new(text, &views, &styles, &*ft.format);
        for (l, raw) in lists.iter_mut().zip(&parsed.lists) {
            let Some(columns) = &l.columns else { continue };
            if views.in_tag_block(raw.open.start) {
                // Misplaced (reported as such): rows written there would show as code.
                l.columns = Some(crate::refs::ColumnNames::none());
                continue;
            }
            let ls = text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
            let first = views.scan[ls..raw.open.start]
                .find("<tyr-")
                .map_or(raw.open.start, |p| ls + p);
            l.indent = lines.continuation_prefix(first).chars().count();
            l.fenced = lines.style_at(first).is_some_and(|s| s.is_doc());
            if columns.is_empty() {
                let (line, col) = idx.pos(text, raw.open.start);
                diagnostics.push(Diagnostic {
                    item: None,
                    file: rel.to_string(),
                    line,
                    col,
                    severity: Severity::Error,
                    code: Code::MalformedTag,
                    message: crate::refs::NO_COLUMNS.to_string(),
                });
            }
        }
    }
    // As written; `Project::scan` resolves keys and short ids.
    for r in &refs {
        if let Some(i) = r.item {
            let project = r
                .project
                .as_deref()
                .filter(|p| model.id.as_deref() != Some(*p))
                .unwrap_or("");
            items[i]
                .ref_targets
                .push(format!("{project}:{}:{}", r.target, r.show.name()));
        }
    }
    // Opening tags longer than the file type's line width.
    if let Some(width) = ft.line_width {
        let styles = ft.format.comment_styles();
        let lines = crate::edit::TextLines::new(text, &views, &styles, &*ft.format);
        let nl = crate::edit::line_ending(text);
        for raw in &parsed.items {
            // One in a blockquote is not wrapped: it has a finding of its own.
            let quoted = markdown && raw.in_quote(text);
            if !quoted && lines.wrap_edit(raw.open.clone(), width, nl).is_some() {
                let (line, col) = idx.pos(text, raw.open.start);
                diagnostics.push(Diagnostic {
 item: None,
                    file: rel.to_string(),
                    line,
                    col,
                    severity: Severity::Warning,
                    code: Code::LongTag,
                    message: format!(
                        "the opening tag is longer than line_width ({width}); `tyr check --fix` puts each attribute on a line of its own"
                    ),
                });
            }
        }
    }
    // Self-closing tags in documentation comments, which rustdoc warns about, and items whose
    // test function is gone.
    {
        let styles = ft.format.comment_styles();
        let lines = crate::edit::TextLines::new(text, &views, &styles, &*ft.format);
        let asked = |n: usize| {
            let it: &Item = &items[n];
            !it.obsolete && (model.item_type(&it.item_type)).is_some_and(|t| t.test_function)
        };
        for (n, why) in crate::edit::places::no_test(&lines, &parsed.items, asked) {
            items[n].no_test = Some(Box::new(why));
        }
        for r in lines.self_closing_in_doc(&parsed) {
            let (line, col) = idx.pos(text, r.start);
            diagnostics.push(Diagnostic {
                item: None,
                file: rel.to_string(),
                line,
                col,
                severity: Severity::Warning,
                code: Code::SelfClosingTag,
                message: format!(
                    "<{}> is self-closing in a documentation comment, which documentation tools such as rustdoc warn about; `tyr check --fix` writes it paired",
                    crate::edit::tag_name(&text[r.clone()])
                ),
            });
        }
    }
    // Only tags belong in an `xml tyr` block: report the first other text in each.
    let mut tags: Vec<Range<usize>> = parsed.items.iter().flat_map(|r| r.tags()).collect();
    tags.extend(parsed.doc.iter().map(|d| d.span.clone()));
    // References and lists in a tag block are reported as misplaced, not as stray text.
    tags.extend(parsed.refs.iter().map(|r| r.span.clone()));
    tags.extend(parsed.queries.iter().map(|q| q.span.clone()));
    tags.extend(
        parsed
            .lists
            .iter()
            .flat_map(|l| [l.open.clone(), l.close.clone()]),
    );
    // Neither is an unknown tag, reported as such; nor the text between it and the tag it
    // makes a pair with in one block (`<tyr-comment>text</tyr-comment>`).
    for u in &parsed.unknown {
        tags.push(u.span.clone());
        let Some(partner) = &u.partner else { continue };
        tags.push(partner.clone());
        let block = |at| crate::formats::tag_block_at(&views.tag_blocks, at);
        if block(u.span.start).is_some() && block(u.span.start) == block(partner.start) {
            tags.push(u.span.start.min(partner.start)..u.span.end.max(partner.end));
        }
    }
    // In the order they start (a stable sort keeps the order above for equal starts), with
    // the furthest end so far: the first tag whose running end passes `pos` is the first
    // to start of those ending after `pos`, found by walking on from the last one found
    // rather than by comparing every tag for every block and tag.
    tags.sort_by_key(|t| t.start);
    let reach: Vec<usize> = tags
        .iter()
        .scan(0, |m, t| {
            *m = (*m).max(t.end);
            Some(*m)
        })
        .collect();
    // Blocks come in order and `pos` only grows.
    let mut first = 0;
    for block in &views.tag_blocks {
        let mut pos = block.start;
        let stray = loop {
            first += reach[first..].iter().take_while(|&&e| e <= pos).count();
            let next = tags.get(first).filter(|t| t.start < block.end);
            // A field of several lines may run on past the block (ADR 0027).
            let gap_end = next.map_or(block.end, |t| t.start.max(pos)).min(block.end);
            if let Some(o) = text[pos..gap_end.max(pos)].find(|c: char| !c.is_whitespace()) {
                break Some(pos + o);
            }
            match next {
                Some(t) if t.end < block.end => pos = t.end.max(pos),
                _ => break None,
            }
        };
        if let Some(o) = stray {
            let (line, col) = idx.pos(text, o);
            diagnostics.push(Diagnostic {
 item: None,
                file: rel.to_string(),
                line,
                col,
                severity: Severity::Warning,
                code: Code::TextInTagBlock,
                message: format!(
                    "{}only tyr tags belong in an ```xml tyr block; rendered Markdown shows this text as code",
                    cut_off_attributes(&text[block.start..block.end], o - block.start)
                        .map_or(String::new(), |a| format!(
                            "`{a}` stands after the `>` that ends the tag, so it is not read: put it before; "
                        ))
                ),
            });
        }
    }
    if let Some(doc) = &parsed.doc {
        let (line, col) = idx.pos(text, doc.span.start);
        let problem = match doc.layout.as_deref() {
            None => None,
            Some(l) if model.layout(l).is_none() => Some((
                Code::UnknownLayout,
                if model.layouts.is_empty() {
                    format!("layout '{l}' is not defined: the model has no layouts")
                } else {
                    format!(
                        "layout '{l}' is not defined (the model has: {})",
                        model
                            .layouts
                            .iter()
                            .map(|x| x.name.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                },
            )),
            Some(_) => None,
        };
        if let Some((code, message)) = problem {
            diagnostics.push(Diagnostic {
                item: None,
                file: rel.to_string(),
                line,
                col,
                severity: Severity::Error,
                code,
                message,
            });
        }
    }
    let doc_fields = parsed.doc.as_ref().map_or_else(Vec::new, |d| {
        let (line, col) = idx.pos(text, d.span.start);
        (d.attrs.iter())
            .filter(|(k, _)| !DOC_ATTRIBUTES.contains(&k.as_str()))
            .map(|(k, v)| RawFieldValue {
                name: k.clone(),
                value: v.clone(),
                line,
                col,
                node: false,
                unknown: Vec::new(),
            })
            .collect()
    });
    let doc_line = parsed
        .doc
        .as_ref()
        .map_or((1, 1), |d| idx.pos(text, d.span.start));
    // As for items: Markdown only, and only a tag that can be rewritten.
    let doc_style = (parsed.doc.as_ref())
        .filter(|d| markdown && d.convertible(text, ft.tags))
        .map(|d| d.written_style(text, &views));
    let doc_title = markdown
        .then(|| {
            // The lines before the first tag's are the same without tags: a heading there is
            // also the first heading of the text without tags, found without copying it. Front
            // matter goes first, which a tag in it would end.
            let text = text.trim_start_matches('\u{feff}');
            let front = crate::markdown::front_matter_lines(text);
            let body = match text.split_inclusive('\n').take(front).map(str::len).sum() {
                0 => text,
                n => &text[n..],
            };
            let first = (body.find("<tyr-").into_iter())
                .chain(body.find("</tyr-"))
                .min();
            let head = first.map_or(body, |f| {
                &body[..body[..f].rfind('\n').map_or(0, |p| p + 1)]
            });
            crate::formats::document_heading(head)
                .or_else(|| crate::formats::document_title(&crate::refs::without_tags(body)))
        })
        .flatten();
    let prose = (markdown && model.broken_links.is_some())
        .then(|| broken_links::read(model, rel, text, &parsed.items).into());
    let near = near::near(text, &diagnostics);
    let fs = FileScan {
        prose,
        near,
        items,
        raw: parsed.items,
        doc: parsed.doc,
        doc_fields,
        doc_line,
        doc_style,
        doc_title,
        refs,
        raw_refs: parsed.refs,
        raw_lists: parsed.lists,
        lists,
        queries,
        raw_queries: parsed.queries,
        diagnostics,
        unread,
        marked,
    };
    Some((fs, views))
}

/// The attributes that the line at `at` of the tag block `block` holds, as written, when they
/// follow an opening tag and so are text: as after a merge that joined two ends of one tag.
fn cut_off_attributes(block: &str, at: usize) -> Option<&str> {
    let above = block[..at].trim_end();
    let tag = above.rfind('<')?;
    if !(above.ends_with('>') && above[tag..].starts_with("<tyr-")) {
        return None;
    }
    let line = block[at..].lines().next()?.trim();
    let written = line.strip_suffix('>').unwrap_or(line);
    let written = written.strip_suffix('/').unwrap_or(written).trim_end();
    let read = parse::parse_attrs(&format!("{written}>"), 0, false).ok()?;
    (!read.0.is_empty()).then_some(written)
}

/// A count per file, kept by the tests, by the file's path as its project's root joined
/// with its project-relative path: each test's copy has paths of its own, so tests
/// running at once do not mix, and the threads of a scan are counted too.
#[cfg(test)]
pub(crate) type Counts = std::sync::LazyLock<Mutex<std::collections::HashMap<PathBuf, usize>>>;

/// How many times [`scan_text`] parsed each file, for the tests that count the parses a
/// write makes ([`counted_of`]).
#[cfg(test)]
pub(crate) static PARSES: Counts = std::sync::LazyLock::new(Default::default);

/// How many times a read took a parse made before instead of parsing the file.
#[cfg(test)]
pub(crate) static TAKEN: Counts = std::sync::LazyLock::new(Default::default);

#[cfg(test)]
fn counted(counts: &Counts, path: &Path) {
    *counts
        .lock()
        .unwrap()
        .entry(path.to_path_buf())
        .or_insert(0) += 1;
}

/// The count `counts` holds of the file `rel` of the project at `root`.
#[cfg(test)]
pub(crate) fn counted_of(counts: &Counts, root: &Path, rel: &str) -> usize {
    (counts.lock().unwrap().get(&root.join(rel)).copied()).unwrap_or(0)
}

/// The extensions of the file types the model scans, as `.md`.
pub(crate) fn scanned_extensions(model: &Model) -> Vec<String> {
    model
        .scanned_file_types()
        .iter()
        .flat_map(|f| f.extensions.iter().cloned())
        .collect()
}

pub(crate) use crate::store::walker;

/// Whether `path` has the extension of a scanned file type (`exts` as
/// [`scanned_extensions`] gives them).
pub(crate) fn is_scanned(exts: &[String], path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| exts.contains(&format!(".{}", e.to_lowercase())))
}

/// The `unreadable` diagnostics of an error the walk met (ADR 0038): a directory it could
/// not list (or an entry it could not look at) is an error, since its files are not
/// scanned; an ignore file it could not read or a line of one that is not a pattern is a
/// warning (more is read, not less). `ignore_file`: the error came with an entry, as
/// `ignore` reports an ignore file it could not apply.
pub(crate) fn walk_diagnostics(
    model: &Model,
    e: &ignore::Error,
    ignore_file: bool,
) -> Vec<Diagnostic> {
    let model_file = model.rel_path(&model.model_path);
    (crate::store::walk_problems(e).into_iter())
        .map(|p| {
            let file = p
                .path
                .as_deref()
                .map_or(model_file.clone(), |p| model.rel_path(p));
            let name = (p.path.as_deref().and_then(Path::file_name)).map_or_else(
                || "an ignore file".into(),
                |n| n.to_string_lossy().into_owned(),
            );
            let why = p.why;
            let (severity, message) = match (ignore_file, p.io, &p.path) {
                (false, true, Some(path)) if crate::store::is_file(path) => {
                    (Severity::Error, format!("cannot read file: {why}"))
                }
                (false, true, Some(_)) => (
                    Severity::Error,
                    format!("cannot read directory, its files are not scanned: {why}"),
                ),
                (_, true, _) => (
                    Severity::Warning,
                    format!("cannot read {name}, so it is not applied: {why}"),
                ),
                (_, false, _) => (
                    Severity::Warning,
                    format!("a line of {name} is not a valid pattern, so it is not applied: {why}"),
                ),
            };
            Diagnostic {
                item: None,
                file,
                line: p.line.map_or(1, |l| l as usize),
                col: 1,
                severity,
                code: Code::Unreadable,
                message,
            }
        })
        .collect()
}

/// The `not-utf8` diagnostic of the file `rel`, whose `bytes` are not UTF-8 (ADR 0038):
/// an error when they hold `<tyr-` (in ASCII or UTF-16), since its items are not read,
/// else a warning; at the first byte that is not UTF-8.
fn not_utf8(rel: &str, bytes: &[u8]) -> Diagnostic {
    let utf16 = bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff");
    let tag = |pattern: &[u8]| memchr::memmem::find(bytes, pattern).is_some();
    let tagged = tag(b"<tyr-") || tag(b"<\0t\0y\0r\0-\0") || tag(b"\0<\0t\0y\0r\0-");
    let valid = std::str::from_utf8(bytes).map_or_else(|e| e.valid_up_to(), |_| bytes.len());
    // Valid up to there: lines and characters counted as the scan counts them.
    let before = std::str::from_utf8(&bytes[..valid]).unwrap_or_default();
    let line = before.matches('\n').count() + 1;
    let col = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    let what = if utf16 {
        "file is UTF-16, not UTF-8,"
    } else {
        "file is not valid UTF-8"
    };
    let (severity, message) = if tagged {
        (
            Severity::Error,
            format!("{what} and holds `<tyr-`: its items are not read; save it as UTF-8"),
        )
    } else {
        (
            Severity::Warning,
            format!("{what} and holds no tyr tag; it was skipped"),
        )
    };
    Diagnostic {
        item: None,
        file: rel.to_string(),
        line,
        col,
        severity,
        code: Code::NotUtf8,
        message,
    }
}

/// Another version's files over the walk ([`Project::scan_overlaid`]): the texts given,
/// the files that version holds, what was found outside the walk, and where its links lead.
type Overlay<'a> = (
    &'a std::collections::HashMap<String, Option<String>>,
    Option<&'a std::collections::HashSet<String>>,
    Found,
    Tree<'a>,
);

/// What a scan found in the files it read, gathered from several threads.
#[derive(Default)]
struct Found {
    results: Mutex<Vec<(String, FileScan)>>,
    errors: Mutex<Vec<Diagnostic>>,
    /// The files that are not UTF-8 and may hold a selection.
    unread: Mutex<Vec<Unread>>,
    /// The files with a tag, or that could not be read ([`Project::known_files`]).
    known: Mutex<Vec<String>>,
    count: std::sync::atomic::AtomicUsize,
    /// Files gone before they could be read.
    gone: std::sync::atomic::AtomicUsize,
    bytes: std::sync::atomic::AtomicU64,
    /// What it keeps of the parses ([`Project::parses`]).
    keep: Keep,
    /// The moment the scan started reading, which a parse's time must lie [`SETTLED`]
    /// before to be reused.
    started: Option<std::time::SystemTime>,
    kept: Mutex<Vec<(String, Parsed)>>,
    /// Parses of files just written, made by the edits that wrote them, by path
    /// ([`crate::edit::take_handed`]): a file reading as the text parsed is not parsed again.
    handed: Mutex<std::collections::HashMap<PathBuf, crate::edit::Handed>>,
    /// The parses the last scan kept, by project-relative path: a file reading as the
    /// text of one kept whole is not parsed again ([`Parsed::for_edit`]).
    before: std::sync::Arc<Parses>,
    /// Files without tags, whose anchors the last scan read and that did not change.
    targets: Mutex<Targets>,
    /// Files as an operation in memory wrote them ([`crate::store::in_memory`]).
    in_memory: std::collections::HashMap<PathBuf, Vec<u8>>,
}

impl Found {
    /// Ready to read, keeping what `keep` says of the parses.
    fn new(keep: Keep) -> Found {
        Found {
            keep,
            // Only a parse kept for its stamp is reused by it.
            started: (keep == Keep::Stamped).then(std::time::SystemTime::now),
            in_memory: crate::store::written_in_memory(),
            ..Found::default()
        }
    }

    /// Take a parse kept of the file `rel` instead of reading it again.
    fn reuse(&self, rel: String, p: &Parsed) {
        if p.anchors_only {
            // Known again only where a link still names it.
            self.targets.lock().unwrap().insert(rel, p.clone());
            return;
        }
        // Counted as scanned, but not its bytes: none were read.
        self.count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.known.lock().unwrap().push(rel.clone());
        self.results
            .lock()
            .unwrap()
            .push((rel.clone(), p.scan.kept()));
        if self.keep != Keep::Nothing {
            self.kept.lock().unwrap().push((rel, p.clone()));
        }
    }

    /// Parse one file of a scanned type from `text`, its text in another version, as
    /// [`Found::read`] parses what it reads; nothing is kept.
    fn read_given(&self, model: &Model, path: &Path, rel: String, text: &str) {
        use std::sync::atomic::Ordering::Relaxed;
        self.count.fetch_add(1, Relaxed);
        self.bytes.fetch_add(text.len() as u64, Relaxed);
        if !parse::may_hold_tags(text) {
            return;
        }
        self.known.lock().unwrap().push(rel.clone());
        let Some(fs) = scan_text(model, path, &rel, text) else {
            return;
        };
        if model.plain_keys.is_some() {
            // The check reads prose for plain keys from the text kept, not the file here.
            self.kept.lock().unwrap().push((
                rel.clone(),
                Parsed {
                    stamp: None,
                    settled: false,
                    scan: std::sync::Arc::new(fs.kept()),
                    text: Some(text.into()),
                    whole: None,
                    anchors_only: false,
                },
            ));
        }
        self.results.lock().unwrap().push((rel, fs));
    }

    /// Read and parse one file of a scanned type.
    fn read(&self, model: &Model, path: &Path) {
        use std::sync::atomic::Ordering::Relaxed;
        let rel = model.rel_path(path);
        let problem = |code, message: String| Diagnostic {
            item: None,
            file: rel.clone(),
            line: 1,
            col: 1,
            severity: Severity::Warning,
            code,
            message,
        };
        let read = match self.in_memory.get(path) {
            Some(b) => Ok((
                String::from_utf8(b.clone()).map_err(|e| e.into_bytes()),
                None,
            )),
            None => read_stamped(path),
        };
        let diagnostic = match read {
            Ok((Ok(text), stamp)) => {
                self.count.fetch_add(1, Relaxed);
                self.bytes.fetch_add(text.len() as u64, Relaxed);
                // Cheap pre-filter: most files contain no tyr tag at all.
                if !parse::may_hold_tags(&text) {
                    return;
                }
                self.known.lock().unwrap().push(rel.clone());
                // A parse made before of this very text, whole: the edit's that wrote it,
                // else one the last scan kept whole.
                let handed = self.handed.lock().unwrap().remove(path);
                let made = handed
                    .filter(|h| h.text == text && h.model_path == model.model_path)
                    .map(|h| h.scan)
                    .or_else(|| self.before.get(&rel).and_then(|p| p.for_edit(&text)));
                #[cfg(test)]
                if made.is_some() {
                    counted(&TAKEN, &model.root.join(&rel));
                }
                let made_before = made.is_some();
                let fs = match made {
                    Some(fs) => fs,
                    None => match scan_text(model, path, &rel, &text) {
                        Some(fs) => std::sync::Arc::new(fs),
                        None => return,
                    },
                };
                // Kept, and whether whole with its text.
                let whole = match self.keep {
                    Keep::Nothing => None,
                    Keep::Whole => Some(true),
                    // Needs a stamp; whole when made before: a file a write just wrote.
                    Keep::Stamped => stamp.is_some().then_some(made_before),
                };
                let unshared = |fs: std::sync::Arc<FileScan>| {
                    std::sync::Arc::try_unwrap(fs).unwrap_or_else(|s| s.kept())
                };
                let part = match whole {
                    None => unshared(fs),
                    Some(whole) => {
                        if self.keep == Keep::Stamped {
                            // Hashed once, for every rescan that reuses the parse.
                            for it in &fs.items {
                                it.hash();
                            }
                        }
                        let (scan, part) = match whole {
                            true => (fs.clone(), fs.kept()),
                            false => {
                                let fs = unshared(fs);
                                (std::sync::Arc::new(fs.kept()), fs)
                            }
                        };
                        let plain = model.plain_keys.is_some();
                        let text: Option<std::sync::Arc<str>> =
                            (whole || plain).then(|| text.into());
                        let settled = self.settled(&stamp);
                        let kept = Parsed {
                            stamp,
                            settled,
                            scan,
                            text: text.clone().filter(|_| plain),
                            whole: text.filter(|_| whole),
                            anchors_only: false,
                        };
                        self.kept.lock().unwrap().push((rel.clone(), kept));
                        part
                    }
                };
                self.results.lock().unwrap().push((rel, part));
                return;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.gone.fetch_add(1, Relaxed);
                return;
            }
            Ok((Err(bytes), _)) => {
                let d = not_utf8(&rel, &bytes);
                (self.unread.lock().unwrap()).extend(unread::in_bytes(model, &bytes, &d));
                d
            }
            // Nothing can be said of a file that cannot be read: an error (ADR 0038).
            Err(e) => Diagnostic {
                severity: Severity::Error,
                ..problem(Code::Unreadable, format!("cannot read file: {e}"))
            },
        };
        self.count.fetch_add(1, Relaxed);
        self.known.lock().unwrap().push(rel);
        self.errors.lock().unwrap().push(diagnostic);
    }

    /// Whether a file of the stamp `stamp` lay long enough before this scan began reading.
    fn settled(&self, stamp: &crate::disk::Stamp) -> bool {
        (stamp.zip(self.started))
            .and_then(|((t, _), started)| Some(t.checked_add(SETTLED)? <= started))
            .unwrap_or(false)
    }

    /// The links of `results` that lead nowhere in `tree`, where the model asks for them. A file
    /// without tags whose anchors they name is known from here on, as one with tags is.
    fn broken_links(
        &self,
        model: &Model,
        tree: &Tree,
        results: &[(String, FileScan)],
    ) -> Vec<Broken> {
        if model.broken_links.is_none() {
            return Vec::new();
        }
        let before = std::mem::take(&mut *self.targets.lock().unwrap());
        let (broken, read) = broken_links::find(model, tree, results, &self.in_memory, before);
        for (rel, (prose, stamp)) in read {
            // One read from another version is no file here.
            let Some(stamp) = stamp else { continue };
            self.known.lock().unwrap().push(rel.clone());
            if self.keep != Keep::Nothing {
                let kept = Parsed {
                    stamp,
                    settled: self.settled(&stamp),
                    scan: std::sync::Arc::new(FileScan::of_anchors(prose)),
                    text: None,
                    whole: None,
                    anchors_only: true,
                };
                self.kept.lock().unwrap().push((rel, kept));
            }
        }
        broken
    }

    /// The project made of what was found, `files` files of a scanned type in all, its links
    /// between documents looked for in `tree`.
    fn into_project(self, model: Model, files: usize, tree: &Tree) -> Project {
        let mut results = std::mem::take(&mut *self.results.lock().unwrap());
        results.sort_by(|a, b| a.0.cmp(&b.0));
        let broken_links = self.broken_links(&model, tree, &results);
        let mut known_files = self.known.into_inner().unwrap();
        known_files.sort();
        let mut items = Vec::new();
        let mut refs = Vec::new();
        let mut lists = Vec::new();
        let mut queries = Vec::new();
        let mut docs = Vec::new();
        let mut diagnostics = self.errors.into_inner().unwrap();
        let mut unread = self.unread.into_inner().unwrap();
        unread.extend((diagnostics.iter()).filter_map(|d| unread::of_path(&model, d)));
        let mut marked = Vec::new();
        let mut near = std::collections::HashMap::new();
        for (rel, mut fs) in results {
            for (line, col, text) in std::mem::take(&mut fs.near) {
                near.insert((rel.clone(), line, col), text);
            }
            if fs.marked {
                marked.push(rel.clone());
            }
            let (base, list_base) = (items.len(), lists.len());
            if fs.is_document() {
                let range = base..base + fs.items.len();
                for it in &mut fs.items {
                    it.doc = docs.len();
                }
                docs.push(Document::new(&model, rel, &mut fs, range));
            }
            refs.extend(fs.refs.into_iter().map(|mut r| {
                r.item = r.item.map(|i| i + base);
                r.list = r.list.map(|l| l + list_base);
                r
            }));
            queries.extend(fs.queries.into_iter().map(|mut q| {
                q.item = q.item.map(|i| i + base);
                q.list += list_base;
                q
            }));
            lists.extend(fs.lists.into_iter().map(|mut l| {
                l.item = l.item.map(|i| i + base);
                l
            }));
            items.extend(fs.items);
            diagnostics.extend(fs.diagnostics);
            unread.extend(fs.unread);
        }
        unread.sort_by(|a, b| (&a.file, a.line, a.col).cmp(&(&b.file, b.line, b.col)));
        sort_diagnostics(&mut diagnostics);
        assign_short_ids(&mut items);
        let mut project = Project {
            model,
            items,
            refs,
            lists,
            queries,
            docs,
            diagnostics,
            unread,
            marked,
            known_files,
            files_scanned: files,
            bytes_scanned: self.bytes.into_inner(),
            broken_links,
            derive_errors: Vec::new(),
            derive_time: std::time::Duration::ZERO,
            parses: std::sync::Arc::new(self.kept.into_inner().unwrap().into_iter().collect()),
            near,
        };
        // Derived values first: a reference may name an item by a derived key.
        if project.model.derives() {
            let t = std::time::Instant::now();
            project.derive_errors = crate::derive::run(&mut project);
            project.derive_time = t.elapsed();
        }
        project.resolve_ref_targets();
        project
    }
}

use crate::store::read_stamped;
pub use crate::store::read_utf8 as read_text;

impl Project {
    /// The documents' paths, in path order.
    pub fn documents(&self) -> impl Iterator<Item = &str> {
        self.docs.iter().map(|d| d.key.as_str())
    }

    /// The document `file` (project-relative), if it is one.
    pub fn doc(&self, file: &str) -> Option<&Document> {
        self.docs
            .binary_search_by(|d| d.key.as_str().cmp(file))
            .ok()
            .map(|i| &self.docs[i])
    }

    pub fn load(start: &Path) -> Result<Project> {
        Ok(Project::scan(Model::discover(start)?))
    }

    pub fn scan(model: Model) -> Project {
        Project::scan_with(model, Keep::Nothing)
    }

    /// [`Project::scan`], keeping what `keep` says of each tagged file's parse in
    /// [`Project::parses`], for a rescan to reuse ([`Project::scan_files`]).
    pub fn scan_with(model: Model, keep: Keep) -> Project {
        Project::scan_walking(model, keep, None)
    }

    /// The project as another version holds it, read from the files here (ADR 0041): as
    /// [`Project::scan`] walks it with `model` (that version's), each file `over` names
    /// read as it gives it, `Some(text)` for its text in that version, `None` for a file
    /// that version does not have; and the files of `extra` (in that version, not here)
    /// added with their text. With `known`, the files that version holds, a file the walk
    /// finds that it neither holds nor `over` names is left out (one that version control
    /// ignores here and the walk does not). `nested`: the repositories nested in it. Nothing is
    /// kept.
    pub(crate) fn scan_overlaid(
        model: Model,
        over: &std::collections::HashMap<String, Option<String>>,
        extra: &[(String, String)],
        known: Option<&std::collections::HashSet<String>>,
        nested: Vec<String>,
    ) -> Project {
        let exts = scanned_extensions(&model);
        let found_extra = Found::new(Keep::Nothing);
        for (rel, text) in extra {
            if is_scanned(&exts, Path::new(rel)) {
                found_extra.read_given(&model, &model.root.join(rel), rel.clone(), text);
            }
        }
        let tree = match known {
            Some(known) => Tree::Version {
                known,
                over,
                extra,
                nested,
            },
            None => Tree::Nowhere,
        };
        let overlay = (over, known, found_extra, tree);
        Project::scan_walking(model, Keep::Nothing, Some(overlay))
    }

    /// A version written out into a directory of its own, which stands for the project at `root`,
    /// without the repositories `nested` in it: read as [`Keep::Whole`] says.
    pub(crate) fn scan_written_out(
        model: Model,
        root: std::path::PathBuf,
        nested: Vec<String>,
    ) -> Project {
        let none = std::collections::HashMap::new();
        let tree = Tree::Written { nested, root };
        let overlay = (&none, None, Found::new(Keep::Whole), tree);
        Project::scan_walking(model, Keep::Whole, Some(overlay))
    }

    /// A project of only these files (project-relative, each with its text), read with
    /// `model` as [`Project::scan`] reads them, derived fields too: what an edit's texts say
    /// before they are written.
    pub(crate) fn of_texts<'a>(
        model: Model,
        texts: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Project {
        let found = Found::new(Keep::Nothing);
        for (rel, text) in texts {
            found.read_given(&model, &model.root.join(rel), rel.to_string(), text);
        }
        found.into_project(model, 0, &Tree::Nowhere)
    }

    /// [`Project::scan_with`], with the files of `overlay` read as it gives them, and what
    /// was found outside the walk added ([`Project::scan_overlaid`]).
    fn scan_walking(model: Model, keep: Keep, overlay: Option<Overlay<'_>>) -> Project {
        let exts = scanned_extensions(&model);
        let builder = walker(&model);
        let (over, known, found, tree) = match overlay {
            Some((over, known, found, tree)) => (Some(over), known, found, tree),
            None => (None, None, Found::new(keep), Tree::Disk),
        };
        builder.build_parallel().run(|| {
            Box::new(|entry| {
                let entry = match entry {
                    Ok(entry) => entry,
                    Err(e) => {
                        let d = walk_diagnostics(&model, &e, false);
                        found.errors.lock().unwrap().extend(d);
                        return ignore::WalkState::Continue;
                    }
                };
                if let Some(e) = entry.error() {
                    let d = walk_diagnostics(&model, e, true);
                    found.errors.lock().unwrap().extend(d);
                }
                if entry.file_type().is_some_and(|t| t.is_file()) && is_scanned(&exts, entry.path())
                {
                    let rel = model.rel_path(entry.path());
                    let given = over.and_then(|o| o.get(&rel));
                    match given {
                        None if known.is_some_and(|k| !k.contains(&rel)) => {}
                        None => found.read(&model, entry.path()),
                        Some(Some(text)) => found.read_given(
                            &model,
                            entry.path(),
                            model.rel_path(entry.path()),
                            text,
                        ),
                        Some(None) => {}
                    }
                }
                ignore::WalkState::Continue
            })
        });
        let count = found.count.load(std::sync::atomic::Ordering::Relaxed);
        found.into_project(model, count, &tree)
    }

    /// The project as [`Project::scan`] would find it, reading only `files` instead of
    /// every file the walk finds (ADR 0030): those of a scanned type that may hold tags,
    /// the known ones and those changed since the last scan, each with its stamp as the
    /// caller found it. A file that is gone is left out. `total` is the number of files of
    /// a scanned type the walk found, for [`Project::files_scanned`]; those gone are taken
    /// off it.
    ///
    /// The parses are kept as `keep` says for the next rescan, and those `kept` (the last
    /// scan's [`Project::parses`]) reused: with [`Keep::Stamped`], a file whose parse
    /// there [`Parsed::reusable`] at its stamp is not read again; a file read holding the
    /// text a parse there was kept whole with takes that parse ([`Parsed::for_edit`]).
    /// With [`Keep::Nothing`] nothing is reused or kept. A file holding the text an edit
    /// parsed before writing it (`handed`, [`crate::edit::take_handed`]) takes that parse.
    /// `walked`: what the walk could not read ([`walk_diagnostics`]), reported as the full
    /// scan reports it.
    pub(crate) fn scan_files(
        model: Model,
        files: &[(PathBuf, crate::disk::Stamp)],
        total: usize,
        keep: Keep,
        kept: &std::sync::Arc<Parses>,
        handed: std::collections::HashMap<PathBuf, crate::edit::Handed>,
        walked: &[Diagnostic],
    ) -> Project {
        let found = Found {
            errors: Mutex::new(walked.to_vec()),
            handed: Mutex::new(handed),
            before: match keep {
                Keep::Nothing => Default::default(),
                #[cfg(test)]
                _ if !crate::edit::REUSE.with(std::cell::Cell::get) => Default::default(),
                _ => kept.clone(),
            },
            ..Found::new(keep)
        };
        let files: Vec<&Path> = match keep {
            Keep::Stamped => {
                let mut read = Vec::new();
                for (f, stamp) in files {
                    let rel = model.rel_path(f);
                    match kept.get(&rel) {
                        // Written in memory, it has the stamp it has on disk.
                        Some(p) if p.reusable(stamp) && !found.in_memory.contains_key(f) => {
                            found.reuse(rel, p)
                        }
                        _ => read.push(f.as_path()),
                    }
                }
                read
            }
            Keep::Nothing | Keep::Whole => files.iter().map(|(f, _)| f.as_path()).collect(),
        };
        // Only the files read are split over threads: one edited file is read here.
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let chunk = files
            .len()
            .div_ceil(threads.min(files.len() / 32).max(1))
            .max(1);
        if files.len() <= chunk {
            for f in &files {
                found.read(&model, f);
            }
        } else {
            std::thread::scope(|s| {
                for part in files.chunks(chunk) {
                    let (found, model) = (&found, &model);
                    s.spawn(move || {
                        for f in part {
                            found.read(model, f);
                        }
                    });
                }
            });
        }
        let gone = found.gone.load(std::sync::atomic::Ordering::Relaxed);
        found.into_project(model, total.saturating_sub(gone), &Tree::Disk)
    }

    /// Whether this project, scanned keeping its parses, was read from files holding what
    /// `old`'s held: the same files with tags, each parsed the same (and the same text,
    /// where the check reads prose for plain keys), every one of them with a parse kept on
    /// both sides, as many files scanned, and the same paths it could not read. It is then `old` but for what a scan counts
    /// of its own work (bytes read, time) and the parses' stamps. The parses are compared
    /// whole, not by a hash (a collision would keep a wrong state), but for the raw tags,
    /// which a parse kept whole has and others not ([`FileScan::same_kept`]).
    pub fn reads_as(&self, old: &Project) -> bool {
        let unreadable = |p: &Project| -> Vec<(String, usize, String)> {
            (p.diagnostics.iter())
                .filter(|d| d.code == Code::Unreadable)
                .map(|d| (d.file.clone(), d.line, d.message.clone()))
                .collect()
        };
        self.files_scanned == old.files_scanned
            && self.known_files == old.known_files
            && unreadable(self) == unreadable(old)
            && self.broken_links == old.broken_links
            && self.parses.len() == self.known_files.len()
            && old.parses.len() == old.known_files.len()
            && self.parses.iter().all(|(rel, p)| {
                (old.parses.get(rel)).is_some_and(|q| {
                    std::sync::Arc::ptr_eq(&p.scan, &q.scan)
                        || (p.scan.same_kept(&q.scan) && p.text == q.text)
                })
            })
    }

    /// Whether the parses kept of this project and of `old` were made of the same files read
    /// at the same times.
    pub(crate) fn same_times(&self, old: &Project) -> bool {
        self.parses.len() == old.parses.len()
            && (self.parses.iter())
                .all(|(rel, p)| old.parses.get(rel).is_some_and(|q| p.stamp == q.stamp))
    }

    /// What the walk could not read ([`walk_diagnostics`]): the `unreadable` diagnostics
    /// of paths other than the files it found.
    pub(crate) fn walk_unreadable(&self) -> Vec<Diagnostic> {
        (self.diagnostics.iter())
            .filter(|d| d.code == Code::Unreadable)
            .filter(|d| self.known_files.binary_search(&d.file).is_err())
            .cloned()
            .collect()
    }

    /// Set each item's [`Item::ref_targets`]: what its references name, keys and short ids
    /// of this project resolved to ids. (A single file's scan leaves them as written.)
    pub fn resolve_ref_targets(&mut self) {
        if !self.refs.iter().any(|r| r.item.is_some()) {
            return;
        }
        let graph = crate::graph::Graph::new(self);
        let own = self.model.id.clone();
        let mut targets: Vec<(usize, String)> = Vec::new();
        for r in &self.refs {
            let Some(i) = r.item else { continue };
            let local = r.project.is_none() || r.project == own;
            let id = local
                .then(|| crate::refs::resolve(&graph, &r.target))
                .flatten()
                .map_or_else(|| r.target.clone(), |(t, _)| self.items[t].id.clone());
            let project = if local {
                ""
            } else {
                r.project.as_deref().unwrap_or("")
            };
            targets.push((i, format!("{project}:{id}:{}", r.show.name())));
        }
        for it in &mut self.items {
            it.ref_targets.clear();
        }
        for (i, t) in targets {
            self.items[i].ref_targets.push(t);
        }
    }
}

/// Give every item the shortest prefix of its id that no other id shares, at least 8
/// characters long, like abbreviated git hashes.
pub fn assign_short_ids(items: &mut [Item]) {
    let mut ids: Vec<&str> = items
        .iter()
        .map(|i| i.id.as_str())
        .filter(|i| !i.is_empty())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    let lcp = |a: &str, b: &str| a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let mut len: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (n, id) in ids.iter().enumerate() {
        let mut need = 8;
        if n > 0 {
            need = need.max(lcp(id, ids[n - 1]) + 1);
        }
        if n + 1 < ids.len() {
            need = need.max(lcp(id, ids[n + 1]) + 1);
        }
        len.insert(id.to_string(), need.min(id.len()));
    }
    for it in items.iter_mut() {
        if let Some(&l) = len.get(&it.id) {
            it.short = it.id.get(..l).unwrap_or(&it.id).to_string();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::Code;
    use crate::growth::{LIMIT, growth};

    const MODEL: &str = "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: notes, type: markdown}\nlinks:\n  - name: refines\n";

    /// The scan of `text` as the file `r.md` of a project with `MODEL`.
    fn scan(text: &str) -> FileScan {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        scan_text(&model, &d.path().join("r.md"), "r.md", text).unwrap()
    }

    /// Where `text-in-tag-block` is reported, as (line, column).
    fn stray(fs: &FileScan) -> Vec<(usize, usize)> {
        (fs.diagnostics.iter())
            .filter(|d| d.code == Code::TextInTagBlock)
            .map(|d| (d.line, d.col))
            .collect()
    }

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// A fenced item with a heading, a key and a link.
    fn item(n: usize) -> String {
        format!(
            "```xml tyr\n<tyr-item id=\"{}\" type=\"req\">\n```\n\n### Requirement {n}\n\nThe system shall do thing {n}.\n\n```xml tyr\n<tyr-field name=\"key\">R-{n}</tyr-field>\n<tyr-link type=\"refines\" target=\"{}\"/>\n</tyr-item>\n```\n\n",
            id(n),
            id(0)
        )
    }

    /// <tyr-item id="4f8d5cd6-97d0-4f80-a881-b2ece0ab27a9" type="unittest">
    /// A Markdown document's title is its first heading, references left out, wherever tags
    /// stand: before the first tag, after it, on the heading's line, in an item, as a setext
    /// heading's text under a tag. One in front matter, in a comment or in code is none;
    /// without a heading it is the first line outside these and outside tags, and where there
    /// is none, the file's name.
    /// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_document_is_titled_by_its_first_heading() {
        let item = format!(
            "<tyr-item id=\"{}\" type=\"req\">\nText.\n</tyr-item>\n",
            id(1)
        );
        let r = "<tyr-ref target=\"R-1\"/>";
        for (text, title) in [
            (
                format!("# Top\r\n\r\nIntro.\r\n\r\n{item}\n# Later\n"),
                "Top",
            ),
            (format!("Intro.\n\n{item}\n# After\n"), "After"),
            (format!("Plan\n====\n\n{item}\n# After\n"), "Plan"),
            (format!("Intro.\n\n# Plan {r} `x`\n\n{item}"), "Plan `x`"),
            (
                format!(
                    "{item}\n<tyr-item id=\"{}\" type=\"req\">\n## In\n</tyr-item>\n",
                    id(2)
                ),
                "In",
            ),
            (format!("{r}\nShown\n---\n\n{item}"), "Shown"),
            (format!("Intro\n{r}\n---\n\n{item}"), "Intro"),
            (format!("Words first.\n\n{item}"), "Words first."),
            (format!("---\nt: x\n---\n# Real\n\n{item}"), "Real"),
            (
                format!("---\r\nt: x\r\n---\r\n\r\n{item}\r\n# Real\r\n"),
                "Real",
            ),
            (format!("---\nt: x\n---\n\nWords.\n\n{item}"), "Words."),
            (format!("\u{feff}---\nt: x\n---\n# Real\n\n{item}"), "Real"),
            (format!("\u{feff}# Real\n\n{item}"), "Real"),
            // No front matter: a rule, and one that nothing closes.
            (format!("---\n\n# Real\n\n{item}"), "Real"),
            (format!("<!--\n# c\n-->\n\n# Real\n\n{item}"), "Real"),
            (format!("<!-- a licence -->\n\nWords.\n\n{item}"), "Words."),
            (format!("```\n# c\n```\n\n# Real\n\n{item}"), "Real"),
            (format!("```\nc\n```\n\nWords.\n\n{item}"), "Words."),
            (
                format!("<tyr-doc owner=\"me\"/>\n\nWords.\n\n{item}"),
                "Words.",
            ),
            (
                format!("<tyr-doc owner=\"me\"/>\n\n# Real\n\n{item}"),
                "Real",
            ),
            (
                "<tyr-doc owner=\"me\"\n  note=\"a > b\n c\"\n  state=\"x\"/>\n\nWords.\n".into(),
                "Words.",
            ),
            (item.replace(">\nText.", ">Text."), "Text."),
            (
                format!("See <!-- c --> this.\n\n{item}"),
                "See <!-- c --> this.",
            ),
        ] {
            assert_eq!(scan(&text).doc_title.as_deref(), Some(title), "{text:?}");
        }
        for text in [
            "<tyr-doc owner=\"me\"/>\n",
            "---\nt: x\n---\n",
            "<!-- c -->\n",
            "\n",
        ] {
            assert_eq!(scan(text).doc_title, None, "{text:?}");
        }
    }

    /// <tyr-item id="4eacce21-2866-4e21-bb88-d678ff91b705" type="unittest">
    /// An unknown tag in an `xml tyr` block is an error by its own name and no text in the
    /// block, alone, with text up to its closing tag, or with the tag of its pair in another
    /// block; text beside it still is. A file with nothing but `<tyr_item>` is read too.
    /// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unknown_tags_in_tag_blocks() {
        let block = |t: &str| format!("```xml tyr\n{t}\n```\n\n");
        let open = format!("<tyr-item id=\"{}\" type=\"req\">", id(1));
        for (text, unknown, texts) in [
            (
                block(&format!("{open}\n<tyr-lnik type=\"a\"/>\n</tyr-item>")),
                1,
                0,
            ),
            (
                block(&format!("{open}\n<tyr-note>a b</tyr-note>\n</tyr-item>")),
                1,
                0,
            ),
            (
                block(&format!(
                    "{open}\n<tyr-field name=\"key\">A</tyr-feild>\n</tyr-item>"
                )),
                1,
                0,
            ),
            (
                block("<tyr-itme id=\"a\">") + "Text.\n\n" + &block("</tyr-item>"),
                1,
                0,
            ),
            (
                block("<tyr-itme id=\"a\">") + "Text.\n\n" + &block("</tyr-itme>"),
                1,
                0,
            ),
            (block(&open) + "Text.\n\n" + &block("</tyr-itme>"), 1, 0),
            (
                block(&format!(
                    "{open}\n<tyr-lnik\n  type=a\n  target=\"b\"/>\n</tyr-item>"
                )),
                1,
                0,
            ),
            (
                block(&format!("{open}\n<tyr-note/> a b\n</tyr-item>")),
                1,
                1,
            ),
        ] {
            for text in [text.clone(), text.replace('\n', "\r\n")] {
                let fs = scan(&text);
                assert_eq!(stray(&fs).len(), texts, "{text}");
                assert_eq!(
                    fs.diagnostics.len(),
                    unknown + texts,
                    "{text}: {:?}",
                    fs.diagnostics
                );
                let d = (fs.diagnostics.iter()).find(|d| d.code == Code::UnknownTag);
                assert_eq!(d.unwrap().severity, Severity::Error);
            }
        }
        let held = |t: &str| parse::may_hold_tags(t);
        assert!(held("a <tyr_item>") && held("</tyr_link>") && held("<tyr-x") && held("</tyr-x"));
        assert!(!held("<tyr_core::Item> tyr-item <a>tyr- /tyr-item <tyr") && !held("tyr-item"));
    }

    /// <tyr-item id="62817cbd-144a-414c-9b7e-6c51d39c5124" type="unittest">
    /// The line and column of an offset do not depend on the offsets asked for before it:
    /// in order, in reverse or at random, at line starts and ends, near and far, with CRLF
    /// line ends and a byte-order mark, they are those counted from the start of the text.
    /// <tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"></tyr-link>
    /// </tyr-item>
    #[test]
    fn line_and_column_do_not_depend_on_the_order_asked() {
        let mut text = String::from("\u{feff}first\r\n\r\nä b\n");
        for n in 0..200 {
            text += &"x".repeat(n % 7);
            text += if n % 3 == 0 { "\r\n" } else { "\n" };
        }
        let counted = |o: usize| {
            let before = &text[..o];
            let line = before.matches('\n').count() + 1;
            let start = before.rfind('\n').map_or(0, |p| p + 1);
            (
                line,
                before[start..]
                    .trim_start_matches('\u{feff}')
                    .chars()
                    .count()
                    + 1,
            )
        };
        let offsets: Vec<usize> = (0..=text.len())
            .filter(|&o| text.is_char_boundary(o))
            .collect();
        let mut seed = 1u64;
        let random: Vec<usize> = (0..2000)
            .map(|_| {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                offsets[(seed >> 33) as usize % offsets.len()]
            })
            .collect();
        let idx = LineIndex::new(&text);
        for o in (offsets.iter().chain(offsets.iter().rev()))
            .chain(&random)
            .chain(offsets.iter().step_by(37))
        {
            assert_eq!(idx.pos(&text, *o), counted(*o), "offset {o}");
        }
    }

    /// <tyr-item id="45412964-b462-4dfc-9348-2fc3c8795df2" type="unittest">
    /// Finding the lines of 16 times as many offsets in a text 16 times as long takes less
    /// than 64 times the counted steps (quadratic: 256 times), asked in order or in reverse:
    /// it does not go through all the lines for each.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn lines_are_found_in_linear_time() {
        let text = "a line\n".repeat(16_000);
        let look = |lines: usize, back: bool| {
            let text = &text[..lines * 7];
            let idx = LineIndex::new(text);
            for n in 0..lines {
                let line = if back { lines - 1 - n } else { n };
                assert_eq!(idx.pos(text, line * 7 + 1), (line + 1, 2));
            }
        };
        for back in [false, true] {
            let g = crate::growth::growth(1000, || look(1000, back), || look(16_000, back));
            assert!(g.ratio() < crate::growth::LIMIT, "back {back}: {g}");
        }
    }

    /// <tyr-item id="20e8b74f-0a7d-4773-9acb-da378aad6b5b" type="unittest">
    /// Scanning one file of 4,000 items takes less than 64 times the allocations and
    /// counted steps of one of 250 (16 times as many; quadratic: 256 times): finding the
    /// next tag, and the line, the tag block and the heading of each, does not go through
    /// all of them, which made it grow with the square of the items.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_large_file_scans_in_linear_time() {
        // The model is read once, so that only the scan is counted.
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let path = d.path().join("r.md");
        let [small, large] = [250, 4000].map(|n| (0..n).map(item).collect::<String>());
        let count = |text: &str| scan_text(&model, &path, "r.md", text).unwrap().items.len();
        let g = growth(
            250,
            || assert_eq!(count(&small), 250),
            || assert_eq!(count(&large), 4000),
        );
        assert!(g.ratio() < LIMIT, "250 items, 4000 items: {g}");
    }

    /// <tyr-item id="e8c18169-1fbc-4a6c-9984-2bedc9f8568a" type="unittest">
    /// Scanning a C file of 4,000 items in `/** … */` comments, each with a self-closing
    /// link, takes less than 64 times the allocations and counted steps of one of 250:
    /// finding the comment that holds each tag does not search the text before it
    /// (quadratic: 256).
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn block_comments_are_found_in_linear_time() {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let path = d.path().join("t.c");
        let item = |n: usize| {
            format!(
                "/**\n * <tyr-item id=\"{}\" type=\"req\">\n * Case {n}, `x < y`.\n * <tyr-link type=\"refines\" target=\"{}\"/>\n * </tyr-item>\n */\nvoid case_{n}(void) {{ /* <b> */ }}\n\n",
                id(n),
                id(0)
            )
        };
        let [small, large] = [250, 4000].map(|n| (0..n).map(item).collect::<String>());
        let self_closing = |text: &str| {
            let fs = scan_text(&model, &path, "t.c", text).unwrap();
            (fs.diagnostics.iter())
                .filter(|d| d.code == Code::SelfClosingTag)
                .count()
        };
        let g = growth(
            250,
            || assert_eq!(self_closing(&small), 250),
            || assert_eq!(self_closing(&large), 4000),
        );
        assert!(
            g.ratio() < LIMIT,
            "self-closing tags in block comments: {g}"
        );
    }

    /// <tyr-item id="cf94cba3-6d57-4169-b20f-c47f6cc3ffd2" type="unittest">
    /// Scanning a Markdown file of 1,000 items, each with a heading, a key and a link,
    /// allocates fewer than 60 times per item, and a Rust file of 1,000 items in `///`
    /// comments fewer than 40: a guard on the work per item that does not depend on load
    /// (measured 44 and 28; a new toolchain or dependency may call for measuring again).
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_scan_allocates_little_per_item() {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let rust = |n: usize| {
            format!(
                "/// <tyr-item id=\"{}\" type=\"req\">\n/// Case {n} holds, `x < y`.\n/// <tyr-link type=\"refines\" target=\"{}\"></tyr-link>\n/// </tyr-item>\nfn case_{n}() {{\n    let s = \"<b>\"; // see\n}}\n\n",
                id(n),
                id(0)
            )
        };
        for (file, text, limit) in [
            ("r.md", (0..1000).map(item).collect::<String>(), 60),
            ("r.rs", (0..1000).map(rust).collect(), 40),
        ] {
            let path = d.path().join(file);
            let (fs, n) =
                crate::alloc_count::allocations(|| scan_text(&model, &path, file, &text).unwrap());
            assert_eq!(fs.items.len(), 1000);
            assert!(fs.diagnostics.is_empty(), "{:?}", fs.diagnostics);
            let per_item = n / 1000;
            eprintln!("{file}: {per_item} allocations per item");
            assert!(per_item < limit, "{file}: {per_item} allocations per item");
        }
    }

    /// <tyr-item id="f4e5584e-fa70-46b2-af68-90b6f337f2a0" type="unittest">
    /// Each lookup a scan makes per tag or item grows with the file, not with its square:
    /// for 16 times as many items (quadratic: 256 times), asking for the tag block of every
    /// tag and giving every item its heading's anchor each take less than 64 times the
    /// steps and allocations (a bisection each: 16 times as many, each a little dearer).
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn each_lookup_grows_linearly() {
        let [small, large] = [500, 8000].map(|n| (0..n).map(item).collect::<String>());
        let views = [&small, &large].map(|t| crate::formats::views("markdown", t));
        let tags =
            [&small, &large].map(|t| t.match_indices("<tyr-").map(|(o, _)| o).collect::<Vec<_>>());
        let blocks = |k: usize| {
            let n = tags[k]
                .iter()
                .filter(|&&o| views[k].in_tag_block(o))
                .count();
            assert_eq!(n, tags[k].len());
        };
        let g = growth(500, || blocks(0), || blocks(1));
        // A bisection each: 16 log 8000 / log 500 = 23.
        assert!(g.ratio() < LIMIT, "tag blocks: {g}");

        let [mut a, mut b] = [&small, &large].map(|t| scan(t).items);
        let anchors = |items: &mut Vec<Item>, text: &str| {
            crate::refs::set_anchors(items, text, Default::default());
            assert!(items.iter().all(|i| i.anchor.is_some()));
        };
        let g = growth(500, || anchors(&mut a, &small), || anchors(&mut b, &large));
        assert!(g.ratio() < LIMIT, "anchors: {g}");
    }

    /// <tyr-item id="6ffee02c-fc1e-4144-b259-050bb1d3c427" type="unittest">
    /// An item takes the anchor of the first heading between its tags: none for an item
    /// without a heading, not one that follows its end, and repeated anchors numbered in
    /// the order of the file; the same with CRLF line endings.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anchors_are_the_first_heading_inside_an_item() {
        let text = format!(
            "# Intro\n\n<tyr-item id=\"{}\" type=\"req\">\n\nNo heading.\n\n</tyr-item>\n\n## Intro\n\n<tyr-item id=\"{}\" type=\"req\">\n\n### Intro\n\nText.\n\n### Later\n\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\">\n\n### Intro\n\n</tyr-item>\n",
            id(1),
            id(2),
            id(3)
        );
        for text in [text.clone(), text.replace('\n', "\r\n")] {
            let anchors: Vec<Option<String>> =
                scan(&text).items.into_iter().map(|i| i.anchor).collect();
            assert_eq!(
                anchors,
                [None, Some("intro-2".into()), Some("intro-3".into())],
                "CRLF: {}",
                text.contains('\r')
            );
        }
    }

    /// <tyr-item id="65855f17-e6a6-476b-9b46-38456b2b6908" type="unittest">
    /// `text-in-tag-block` names the first text that is not a tag in each `xml tyr` block:
    /// after hundreds of tags in one block, before the first tag of another, after a tag
    /// on its line, and not the Markdown of a field of several lines that runs on past its
    /// block (ADR 0027); the same with CRLF line endings.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn stray_text_in_tag_blocks() {
        let links: String = (1..=300)
            .map(|n| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(n)))
            .collect();
        let text = format!(
            "```xml tyr\n<tyr-item id=\"{a}\" type=\"req\">\n{links}stray\n<tyr-field name=\"key\">A</tyr-field>\n</tyr-item>\n```\n\n```xml tyr\nfirst\n<tyr-item id=\"{b}\" type=\"req\">\n```\n\nText.\n\n```xml tyr\n<tyr-field name=\"notes\">\n```\n\nSome *notes*.\n\n```xml tyr\n</tyr-field>\n</tyr-item>\n```\n\n```xml tyr\n<tyr-item id=\"{c}\" type=\"req\">\n```\n\nText.\n\n```xml tyr\n<tyr-field name=\"key\">C</tyr-field> late\n</tyr-item>\n```\n",
            a = id(1000),
            b = id(1001),
            c = id(1002)
        );
        for text in [text.clone(), text.replace('\n', "\r\n")] {
            let fs = scan(&text);
            assert_eq!(fs.items.len(), 3);
            assert_eq!(fs.items[1].fields["notes"], "Some *notes*.");
            assert_eq!(
                stray(&fs),
                [(303, 1), (309, 1), (333, 37)],
                "CRLF: {}",
                text.contains('\r')
            );
        }
    }

    /// <tyr-item id="f9cd9034-fc6d-46b2-9139-6203a43e9a05" type="unittest">
    /// An item's hash is pinned by value, with every part it counts, bare and obsolete; an
    /// attribute tyr does not know on a field or a link changes it, by its name, its value and
    /// where it is, and two items that differ only there have different hashes.
    /// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
    /// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hashes_by_value() {
        let full = format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-1\">\n\n### Title\n\nText.\n\n<tyr-field name=\"note\">N</tyr-field>\n<tyr-link type=\"refines\" target=\"22222222-2222-4222-8222-222222222222\" project=\"x/y\" reviewed=\"v2:sha256:0123456789abcdef\">R-2</tyr-link>\n<tyr-link type=\"refines\" target=\"33333333-3333-4333-8333-333333333333\"/>\n\n</tyr-item>\n",
            id(1)
        );
        let bare = format!(
            "<tyr-item id=\"{}\" type=\"req\">\nBare.\n</tyr-item>\n",
            id(1)
        );
        let hash = |text: &str| scan(text).items[0].hash();
        // As tyr gave them before it read these attributes: they are only added at the end.
        assert_eq!(hash(&full), "a7c19913406b0f41");
        let obsolete = full.replace("key=\"R-1\"", "key=\"R-1\" obsolete=\"true\"");
        assert_eq!(hash(&obsolete), "638571eaf9112174");
        assert_eq!(hash(&bare), "6099bcec8b209a3a");
        let mut seen = vec![hash(&full)];
        for (from, to) in [
            ("name=\"note\"", "name=\"note\" x-a=\"1\""),
            ("name=\"note\"", "name=\"note\" x-a=\"2\""),
            ("name=\"note\"", "name=\"note\" x-b=\"1\""),
            ("name=\"note\"", "name=\"note\" x-a=\"1\" x-b=\"1\""),
            ("project=\"x/y\"", "project=\"x/y\" x-a=\"1\""),
            ("8333-333333333333\"", "8333-333333333333\" x-a=\"1\""),
        ] {
            assert!(full.contains(from), "{from}");
            let h = hash(&full.replace(from, to));
            assert!(!seen.contains(&h), "{to}");
            seen.push(h);
        }
    }
}
