//! Text edits on requirement files: insert items, add and remove links, assign ids.
//!
//! Every edit re-reads and re-parses the file it changes, so it never works from stale
//! offsets, keeps the file's line endings and comment style, and writes atomically.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use crate::{Context, Result, bail, err};

use crate::formats::{CommentStyle, Layout};
use crate::model::{FileType, Model, TagStyle};
use crate::parse::{RawItem, RawLink, escape_attr};
use crate::scan::{FileScan, canonical_id, read_text};

mod chapters;
mod cutting;
mod declaration;
mod fields;
mod io;
mod item;
mod itemize;
mod keys;
mod leaving;
mod links;
mod many;
mod moving;
pub mod places;
mod prose;
mod refs;
mod tags;
mod yaml;

pub(crate) use crate::lock::cut_off::{change, written};
pub use chapters::*;
pub(crate) use cutting::cut_text;
pub use fields::*;
pub use io::*;
pub use item::*;
pub use itemize::*;
pub use keys::*;
pub use links::*;
pub use many::*;
pub use moving::*;
use places::{Beside, ChapterAt, Head, heads, not_on_line, put_at, under_at, with_line};
pub use prose::*;
pub use refs::*;
pub use tags::*;

/// A file loaded for editing.
struct Doc {
    path: PathBuf,
    text: String,
    scan_view: String,
    /// The file's text with what is no item's text blanked ([`crate::formats::Views::data`]):
    /// comment marks and code, never a code span.
    data_view: String,
    /// Content ranges of Markdown tag blocks (```` ```xml tyr ```` fences).
    tag_blocks: Vec<Range<usize>>,
    layout: Layout,
    /// Comment styles of the format, and the one the model sets.
    styles: Vec<CommentStyle>,
    explicit: Option<CommentStyle>,
    tags: TagStyle,
    /// The file type's `line_width`, for opening tags.
    line_width: Option<usize>,
    nl: &'static str,
    /// Its parse, shared with the read after a write that hands it over ([`Handed`]).
    parsed: Arc<FileScan>,
    /// The file's format, to read back what is saved.
    format: std::sync::Arc<dyn crate::formats::Format>,
    /// [`Doc::comments`], found when first asked for.
    comments: std::cell::OnceCell<Comments>,
    /// Which item an edit by id is of, where several of the file have the id
    /// ([`Which::nth`]).
    nth: Option<usize>,
    /// What its file held when it was read, which the write compares with; `None` for a text
    /// that was not read from a file.
    disk: Option<OnDisk>,
}

/// The comments of a source file and its string literals, each in their order.
type Comments = (Vec<Range<usize>>, Vec<Range<usize>>);

/// What a file held when an edit read it, kept until the edit writes ([`Was`]).
#[derive(Clone)]
enum OnDisk {
    Absent,
    Text(Arc<str>),
}

impl OnDisk {
    /// What the file at `path` holds now.
    fn read(path: &Path) -> Result<OnDisk> {
        if !crate::store::exists(path) {
            return Ok(OnDisk::Absent);
        }
        let text = read_text(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", path.display()))?;
        Ok(OnDisk::Text(text.into()))
    }

    /// The text; empty for a file that is not there.
    fn text(&self) -> &str {
        match self {
            OnDisk::Absent => "",
            OnDisk::Text(t) => t,
        }
    }

    fn was(&self) -> Was<'_> {
        match self {
            OnDisk::Absent => Was::Absent,
            OnDisk::Text(t) => Was::Text(t.as_bytes()),
        }
    }
}

/// The item an edit is of: by its id, and where another item has the id too, by its place.
#[derive(Debug, Clone, Copy)]
pub struct Which<'a> {
    pub id: &'a str,
    /// The how many-th item of its file it is, from 0; `None`: the first with the id.
    pub nth: Option<usize>,
}

impl<'a> From<&'a str> for Which<'a> {
    fn from(id: &'a str) -> Self {
        Which { id, nth: None }
    }
}

impl<'a> From<&'a String> for Which<'a> {
    fn from(id: &'a String) -> Self {
        id.as_str().into()
    }
}

/// A file's text with its scan view and its format's comment styles: what the line helpers
/// need, for edits (through [`Doc`]) and for `scan_text`, which has no `Doc`.
pub(crate) struct TextLines<'a> {
    pub text: &'a str,
    pub scan: &'a str,
    /// The text that is read: unlike in `scan`, a code span is there.
    data: &'a str,
    pub styles: &'a [CommentStyle],
    format: &'a dyn crate::formats::Format,
    /// Where the comments stand, found when first asked for: its own, or those a [`Doc`] keeps
    /// for all its callers.
    comments: std::borrow::Cow<'a, std::cell::OnceCell<Comments>>,
}

impl<'a> TextLines<'a> {
    pub(crate) fn new(
        text: &'a str,
        views: &'a crate::formats::Views,
        styles: &'a [CommentStyle],
        format: &'a dyn crate::formats::Format,
    ) -> Self {
        TextLines {
            text,
            scan: &views.scan,
            data: &views.data,
            styles,
            format,
            comments: std::borrow::Cow::Owned(std::cell::OnceCell::new()),
        }
    }

    /// The comments of a source file, markers included, and its string literals; none in
    /// Markdown.
    fn comments(&self) -> &Comments {
        (self.comments).get_or_init(|| comments_of(self.format, self.text))
    }

    /// Where the line holding `offset` ends, before its `\n`.
    fn line_end(&self, offset: usize) -> usize {
        (self.text[offset..].find('\n')).map_or(self.text.len(), |p| offset + p)
    }

    /// The comment holding `offset`, from its opening mark on.
    fn comment_at(&self, offset: usize) -> Option<&Range<usize>> {
        let comments = &self.comments().0;
        let c = comments.get(comments.partition_point(|c| {
            #[cfg(test)]
            crate::growth::step();
            c.end <= offset
        }))?;
        (c.start <= offset).then_some(c)
    }
}

/// The comments of a source file, markers included, and its string literals; none in Markdown.
fn comments_of(format: &dyn crate::formats::Format, text: &str) -> Comments {
    match format.comments() {
        Some(spec) => crate::formats::comment::comment_ranges(spec, text),
        None => (Vec::new(), Vec::new()),
    }
}

impl TextLines<'_> {
    /// The tags written self-closing in documentation comments (`///`, `//!`, `/**`,
    /// `/*!`): items, fields, links, references, queries, lists and tables. (`<tyr-doc>` is
    /// self-closing by rule.)
    pub(crate) fn self_closing_in_doc(&self, parsed: &crate::parse::Parsed) -> Vec<Range<usize>> {
        if !self.styles.iter().any(CommentStyle::is_doc) {
            return Vec::new();
        }
        let mut spans: Vec<Range<usize>> = parsed
            .items
            .iter()
            .flat_map(|it| {
                std::iter::once(it.open.clone())
                    .chain(it.fields.iter().map(|f| f.span.clone()))
                    .chain(it.links.iter().map(|l| l.span.clone()))
            })
            .chain(
                parsed
                    .refs
                    .iter()
                    .filter(|r| r.content.is_none())
                    .map(|r| r.open.clone()),
            )
            .chain(
                parsed
                    .queries
                    .iter()
                    .filter(|q| q.content.is_none())
                    .map(|q| q.open.clone()),
            )
            .chain(
                parsed
                    .lists
                    .iter()
                    .filter(|l| l.close.is_empty())
                    .map(|l| l.open.clone()),
            )
            .filter(|r| self.text[r.clone()].ends_with("/>"))
            .filter(|r| self.style_at(r.start).is_some_and(|s| s.is_doc()))
            .collect();
        spans.sort_by_key(|r| r.start);
        spans
    }

    /// (line start, offset of the first content character on that line) for the line holding
    /// `offset`. A code span is content too, though blank in the scan view.
    pub(crate) fn line_info(&self, offset: usize) -> (usize, usize) {
        let ls = self.text[..offset].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let first = self.data[ls..offset]
            .find(|c: char| !c.is_whitespace() && c != '\u{feff}')
            .map(|p| ls + p)
            .unwrap_or(offset);
        (ls, first)
    }

    /// Text before the content on the line holding `offset`: indentation and comment marker.
    pub(crate) fn prefix_at(&self, offset: usize) -> String {
        let (ls, first) = self.line_info(offset);
        self.prefix(ls, first)
    }

    /// The prefix `text[ls..first]`, without a byte-order mark or the opening backtick of a
    /// visible tag (blank in the data view, so `line_info` skips it).
    pub(crate) fn prefix(&self, ls: usize, first: usize) -> String {
        self.text[ls..first]
            .trim_start_matches('\u{feff}')
            .trim_end_matches('`')
            .to_string()
    }

    /// The comment style of the comment holding `offset`, if any: a line comment whose marker
    /// is the whole prefix of the line, or the block comment that holds it: a `/*` in a
    /// comment's text or in a string opens none.
    pub(crate) fn style_at(&self, offset: usize) -> Option<CommentStyle> {
        let prefix = self.prefix_at(offset);
        let p = prefix.trim();
        if let Some(s) = self
            .styles
            .iter()
            .find(|s| matches!(s, CommentStyle::Line { marker } if marker == p))
        {
            return Some(s.clone());
        }
        let c = self.comment_at(offset)?;
        // The longest opener: `/**` rather than `/*`.
        (self.styles.iter())
            .filter(|s| {
                matches!(s, CommentStyle::Block { open, .. }
                    if self.text[c.start..offset].starts_with(open.as_str()))
            })
            .max_by_key(|s| s.name().len())
            .cloned()
    }
}

impl TextLines<'_> {
    /// What starts each continuation line of a wrapped opening tag at `open`, before the two
    /// spaces of the wrap: it follows the comment style, never copying code or a block
    /// opener that precedes the tag on its line.
    pub(crate) fn continuation_prefix(&self, open: usize) -> String {
        // All of the text before the tag on its line: indentation, a comment marker, code,
        // or a Markdown list marker (which `line_info` would count as content).
        let ls = self.text[..open].rfind('\n').map_or(0, |p| p + 1);
        let raw = self.prefix(ls, open);
        let indent: String = raw
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();
        let p = raw.trim();
        match self.style_at(open) {
            Some(CommentStyle::Line { marker }) => {
                line_prefix(&indent, Some(&CommentStyle::Line { marker }))
            }
            Some(style @ CommentStyle::Block { star: true, .. }) => {
                if p == "*" {
                    raw
                } else {
                    line_prefix(&indent, Some(&style))
                }
            }
            Some(CommentStyle::Block { star: false, .. }) => indent,
            None => {
                // A line comment after code: the longest marker the prefix ends with.
                let marker = self
                    .styles
                    .iter()
                    .filter_map(|s| match s {
                        CommentStyle::Line { marker } if p.ends_with(marker.as_str()) => {
                            Some(marker)
                        }
                        _ => None,
                    })
                    .max_by_key(|m| m.len());
                match marker {
                    Some(m) => format!("{indent}{m} "),
                    // Document text (Markdown): keep blockquote markers, blank out list
                    // markers and other text, so the continuation stays in the same block.
                    None => raw
                        .chars()
                        .map(|c| {
                            if c == '>' || c.is_whitespace() {
                                c
                            } else {
                                ' '
                            }
                        })
                        .collect(),
                }
            }
        }
    }

    /// The edit that wraps the opening tag at `open` to `width`, or `None` when no line it
    /// covers is longer than `width` or wrapping would not change it. Attributes are copied
    /// as written.
    pub(crate) fn wrap_edit(
        &self,
        open: Range<usize>,
        width: usize,
        nl: &str,
    ) -> Option<(Range<usize>, String)> {
        self.layout_edit(open, width, nl, false)
    }

    /// Like [`Self::wrap_edit`]; with `force`, also when no line is too long, so that a
    /// wrapped tag that fits on one line goes back to one line.
    pub(crate) fn layout_edit(
        &self,
        open: Range<usize>,
        width: usize,
        nl: &str,
        force: bool,
    ) -> Option<(Range<usize>, String)> {
        let ls = self.text[..open.start]
            .rfind('\n')
            .map(|p| p + 1)
            .unwrap_or(0);
        let le = self.text[open.end..]
            .find('\n')
            .map(|p| open.end + p)
            .unwrap_or(self.text.len());
        let too_long = self.text[ls..le]
            .split('\n')
            .any(|l| l.trim_end_matches('\r').chars().count() > width);
        if !too_long && !force {
            return None;
        }
        let (attrs, end_at) = crate::parse::attr_spans(self.scan, open.clone())?;
        if attrs
            .iter()
            .any(|a| self.text[a.span.clone()].contains('\n'))
        {
            return None;
        }
        let tag = &self.scan[open.clone()];
        let name_len = tag.find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')?;
        let written: Vec<(String, String)> = attrs
            .iter()
            .map(|a| (a.name.clone(), self.text[a.span.clone()].to_string()))
            .collect();
        let first_avail = width.saturating_sub(self.text[ls..open.start].chars().count());
        let lines = wrap_open_tag(
            &tag[..name_len],
            &written,
            &self.text[end_at..open.end],
            Some(first_avail),
        );
        let new = lines.join(&format!("{nl}{}", self.continuation_prefix(open.start)));
        (new != self.text[open.clone()]).then_some((open, new))
    }
}

/// A file whose edit fails, for the tests of what goes on without it: the `nth` load of it on
/// this thread, counted from 0, ends as one that did not read back does.
#[cfg(test)]
pub(crate) mod failing {
    use super::*;
    use crate::ErrorKind;

    thread_local! {
        static FILE: std::cell::RefCell<Option<(PathBuf, usize, ErrorKind)>> =
            const { std::cell::RefCell::new(None) };
    }

    pub(crate) fn at(path: &Path, nth: usize, kind: ErrorKind) {
        FILE.with_borrow_mut(|f| *f = Some((path.to_path_buf(), nth, kind)));
    }

    /// Whether the load came, and none to come fails.
    pub(crate) fn ended() -> bool {
        FILE.with_borrow_mut(|f| f.take()).is_none()
    }

    pub(super) fn look(path: &Path) -> Result<()> {
        FILE.with_borrow_mut(|f| match f {
            Some((file, 0, kind)) if file == path => {
                let kind = *kind;
                *f = None;
                let what = format!("internal error: {} did not read back", path.display());
                Err(crate::Error::new(kind, what))
            }
            Some((file, n, _)) if file == path => {
                *n -= 1;
                Ok(())
            }
            _ => Ok(()),
        })
    }
}

impl Doc {
    fn load(model: &Model, path: &Path) -> Result<Doc> {
        #[cfg(test)]
        failing::look(path)?;
        let text = read_text(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", path.display()))?;
        let mut doc = Doc::from_text(model, path, text)?;
        doc.disk = Some(OnDisk::Text(doc.text.as_str().into()));
        Ok(doc)
    }

    /// The file at `path`, or an empty text for one that is not there yet.
    fn load_or_new(model: &Model, path: &Path) -> Result<Doc> {
        let disk = OnDisk::read(path)?;
        let mut doc = Doc::from_text(model, path, disk.text().to_string())?;
        doc.disk = Some(disk);
        Ok(doc)
    }

    /// The bytes of its file when it was read, to remove it ([`remove_file`]).
    fn text_read(&self) -> Result<&[u8]> {
        Ok(match self.was()? {
            Was::Text(t) => t,
            Was::Absent => &[],
        })
    }

    /// What its file held when it was read. A text made in memory has none: writing it would
    /// be writing over whatever stands there.
    fn was(&self) -> Result<Was<'_>> {
        let none = || {
            err!(
                Internal,
                "internal error: {} was not read before it is written",
                self.path.display()
            )
        };
        self.disk.as_ref().map(OnDisk::was).ok_or_else(none)
    }

    /// [`Doc::load`] for an edit of `which`.
    fn load_for(model: &Model, path: &Path, which: Which) -> Result<Doc> {
        let mut doc = Doc::load(model, path)?;
        doc.nth = which.nth;
        Ok(doc)
    }

    /// The file `path` holding `text`, parsed with `model`, or a parse made before of the
    /// same text of the same path with the same model ([`made_before`]).
    fn from_text(model: &Model, path: &Path, text: String) -> Result<Doc> {
        let unknown = || {
            err!(
                NotAllowed,
                "{} is not a file type the model knows",
                path.display()
            )
        };
        let ft = model.file_type_for(path).ok_or_else(unknown)?;
        if crate::scan::old_mac(&text) {
            bail!(
                Conflict,
                "{}: {}",
                model.rel_path(path),
                crate::scan::OLD_MAC
            );
        }
        let layout = ft.layout();
        let tags = ft.tags;
        let (parsed, views) = match made_before(model, path, &text) {
            Some(parsed) => (parsed, ft.format.views(&text)),
            None => {
                #[cfg(test)]
                PARSES.with(|n| n.set(n.get() + 1));
                let rel = model.rel_path(path);
                let (parsed, views) =
                    crate::scan::scan_text_views(model, path, &rel, &text).ok_or_else(unknown)?;
                (Arc::new(parsed), views)
            }
        };
        Ok(Doc {
            path: path.to_path_buf(),
            nl: line_ending(&text),
            text,
            scan_view: views.scan,
            data_view: views.data,
            tag_blocks: views.tag_blocks,
            layout,
            styles: ft.format.comment_styles(),
            explicit: ft.comment.clone(),
            tags,
            line_width: ft.line_width,
            parsed,
            format: ft.format.clone(),
            comments: std::cell::OnceCell::new(),
            nth: None,
            disk: None,
        })
    }

    fn item(&self, id: &str) -> Result<&RawItem> {
        self.position(id).map(|k| &self.parsed.raw[k])
    }

    /// Where item `id` is among the file's items: the first with the id, or the one the
    /// edit is of ([`Which`]).
    fn position(&self, id: &str) -> Result<usize> {
        let id = canonical_id(id);
        let mut items = self.parsed.items.iter().enumerate();
        let found = items.find(|(k, it)| it.id == id && self.nth.is_none_or(|n| n == *k));
        found.map(|(k, _)| k).ok_or_else(|| {
            err!(
                Conflict,
                "item {id} is no longer in {}",
                self.path.display()
            )
        })
    }

    /// Whether the item is in a Markdown blockquote ([`RawItem::in_quote`]).
    fn quoted(&self, raw: &RawItem) -> bool {
        self.layout.markdown && raw.in_quote(&self.text)
    }

    /// Item `id` to be written, or to put something next to. Refused in a blockquote
    /// ([`RawItem::in_quote`]).
    fn editable(&self, id: &str) -> Result<&RawItem> {
        let raw = self.item(id)?;
        self.refuse_quoted(raw, id)?;
        Ok(raw)
    }

    fn refuse_quoted(&self, raw: &RawItem, id: &str) -> Result<()> {
        if self.quoted(raw) {
            bail!(
                NotAllowed,
                "item {} is {}",
                crate::scan::short_id(&canonical_id(id)),
                crate::parse::IN_QUOTE
            );
        }
        Ok(())
    }

    /// The comments of a source file, markers included, and its string literals; none in
    /// Markdown.
    fn comments(&self) -> &Comments {
        (self.comments).get_or_init(|| comments_of(&*self.format, &self.text))
    }

    /// The text, scan view and comment styles, for the line helpers of [`TextLines`].
    fn lines(&self) -> TextLines<'_> {
        TextLines {
            text: &self.text,
            scan: &self.scan_view,
            data: &self.data_view,
            styles: &self.styles,
            format: &*self.format,
            comments: std::borrow::Cow::Borrowed(&self.comments),
        }
    }

    fn line_info(&self, offset: usize) -> (usize, usize) {
        self.lines().line_info(offset)
    }

    /// What a new line beside the one holding `offset` starts with: [`Doc::prefix`].
    fn prefix_at(&self, offset: usize) -> String {
        let (ls, first) = self.line_info(offset);
        self.prefix(ls, first)
    }

    /// The prefix `ls..first` of a line, for another line of its comment: never the code or
    /// the mark that opens the comment there.
    fn prefix(&self, ls: usize, first: usize) -> String {
        match self.goes_on_at(first) {
            true => self.lines().prefix(ls, first),
            false => self.lines().continuation_prefix(first),
        }
    }

    /// The block comment holding `at`, in a source file.
    fn block_comment_at(&self, at: usize) -> Option<&Range<usize>> {
        let comments = &self.comments().0;
        let c = comments.get(comments.partition_point(|c| c.end <= at))?;
        let opens = |s: &CommentStyle| match s {
            CommentStyle::Block { open, .. } => self.text[c.start..].starts_with(open.as_str()),
            CommentStyle::Line { .. } => false,
        };
        (c.start <= at && self.styles.iter().any(opens)).then_some(c)
    }

    /// Refuse `what` (`the text`) to be written into the comment that holds `at` when that
    /// would end with it: at a `*/`, or in Rust, whose comments nest, not at its own.
    fn stays_in_comment(&self, at: usize, what: &str, value: &str) -> Result<()> {
        let Some(CommentStyle::Block { open, close, .. }) = self.style_at(at) else {
            return Ok(());
        };
        let blocks = self.format.comments().map_or(&[][..], |spec| &spec.block);
        let block = blocks.iter().find(|b| open.starts_with(b.open.as_str()));
        let nested = block.filter(|b| b.nested).map(|b| b.open.as_str());
        let mut depth = 0;
        let mut rest = value;
        let mark = loop {
            let end = rest.find(close.as_str());
            match nested.and_then(|open| Some((rest.find(open)?, open))) {
                Some((at, open)) if end.is_none_or(|end| at < end) => {
                    depth += 1;
                    rest = &rest[at + open.len()..];
                }
                _ => match end {
                    None if depth == 0 => return Ok(()),
                    None => break nested.unwrap_or_default(),
                    Some(_) if depth == 0 => break close.as_str(),
                    Some(end) => {
                        depth -= 1;
                        rest = &rest[end + close.len()..];
                    }
                },
            }
        };
        let why = match mark == close {
            true => "would end its comment",
            false => "opens a comment in its comment that nothing ends",
        };
        bail!(
            InvalidInput,
            "{what} holds `{mark}`, which {why} in {}; leave it out, or put a space in it",
            self.path.file_name().unwrap_or_default().to_string_lossy()
        )
    }

    /// Whether a line can go above the one holding `at`, into the same comment: no code
    /// stands before `at` there, nor the mark that opens its block comment.
    fn goes_on_at(&self, at: usize) -> bool {
        let ls = self.text[..at].rfind('\n').map_or(0, |p| p + 1);
        let ls = ls.max(self.text.len() - self.text.trim_start_matches('\u{feff}').len());
        self.layout.markdown
            || (self.code_in(ls..at.max(ls)).is_none()
                && self.block_comment_at(at).is_none_or(|c| c.start < ls))
    }

    /// Whether a line can go below the one holding `at`, into the same comment: its block
    /// comment does not end there.
    fn goes_on_below(&self, at: usize) -> bool {
        (self.block_comment_at(at)).is_none_or(|c| c.end > self.line_end(at))
    }

    /// Whether the lines of `span`, which stands alone in the comments there, hold no code and
    /// no mark that opens or closes a comment going on beside them.
    fn whole_lines(&self, span: &Range<usize>) -> bool {
        if self.layout.markdown {
            return true;
        }
        let ls = self.text[..span.start].rfind('\n').map_or(0, |p| p + 1);
        let ls = ls.max(self.text.len() - self.text.trim_start_matches('\u{feff}').len());
        let le = self.line_end(span.end);
        let opens = self
            .block_comment_at(span.start)
            .is_some_and(|c| c.start >= ls);
        let closes = self
            .block_comment_at(span.end - 1)
            .is_some_and(|c| c.end <= le);
        opens == closes && self.code_in(ls..le).is_none()
    }

    fn style_at(&self, offset: usize) -> Option<CommentStyle> {
        self.lines().style_at(offset)
    }

    /// The style for a new comment: the model's, else that of the item at `near` (an open
    /// tag offset), else the format's primary style.
    fn new_style(&self, near: Option<usize>) -> Option<CommentStyle> {
        self.explicit
            .clone()
            .or_else(|| near.and_then(|o| self.style_at(o)))
            .or_else(|| self.layout.comment.clone())
    }

    /// Is the line `ls..` (up to its newline) blank?
    fn blank_line(text: &str, ls: usize) -> bool {
        let le = text[ls..].find('\n').map(|p| ls + p).unwrap_or(text.len());
        text[ls..le].trim().is_empty()
    }

    fn line_end(&self, offset: usize) -> usize {
        self.lines().line_end(offset)
    }

    /// The tag block holding `offset`, if any.
    fn block_at(&self, offset: usize) -> Option<Range<usize>> {
        crate::formats::tag_block_at(&self.tag_blocks, offset)
    }

    /// Start of the opening fence line of the tag block whose content starts at `start`.
    fn fence_open_start(&self, start: usize) -> usize {
        let before = &self.text[..start.saturating_sub(1).min(self.text.len())];
        before.rfind('\n').map(|p| p + 1).unwrap_or(0)
    }

    /// The range of a tag block's fence lines, with their newlines: (opening, closing).
    /// The closing range is empty for a block left open at the end of the file.
    fn fence_lines(&self, block: &Range<usize>) -> (Range<usize>, Range<usize>) {
        let open = self.fence_open_start(block.start)..block.start;
        let close = if block.end < self.text.len() {
            let le = self.line_end(block.end);
            block.end..(le + 1).min(self.text.len())
        } else {
            block.end..block.end
        };
        (open, close)
    }

    /// Where an item ends: the end of the line of its close tag, or of the tag block's
    /// closing fence when the close tag is in one.
    fn item_end(&self, close: &Range<usize>) -> usize {
        match self.block_at(close.start) {
            Some(b) if b.end < self.text.len() => self.line_end(b.end),
            Some(_) => self.text.len(),
            None => self.line_end(close.end),
        }
    }

    /// The whole item, from the start of its open tag's line (or its tag block's opening
    /// fence) to the end of the line its close tag (or block) ends, newline included.
    fn item_span(&self, raw: &RawItem) -> Range<usize> {
        let start = match self.block_at(raw.open.start) {
            Some(b) => self.fence_open_start(b.start),
            None => self.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1),
        };
        let end = match &raw.close {
            Some(c) => self.item_end(c),
            None => raw.open.end,
        };
        // A byte order mark is the file's.
        let bom = self.text.len() - self.text.trim_start_matches('\u{feff}').len();
        start.max(bom)..(end + 1).min(self.text.len())
    }

    /// The views of the current text (only `tag_blocks` is filled).
    fn views(&self) -> crate::formats::Views {
        crate::formats::Views {
            scan: String::new(),
            data: String::new(),
            tag_blocks: self.tag_blocks.clone(),
            unclosed: None,
            examples: Vec::new(),
            cut: Vec::new(),
        }
    }

    /// Write `new_text`, with the tags tyr wrote self-closing in documentation comments
    /// written paired (see [`paired_in_doc_comments`]).
    fn save(&self, new_text: &str, model: &Model) -> Result<()> {
        let (out, _) =
            paired_in_doc_comments(&*self.format, &self.styles, Some(&self.text), new_text)
                .ok_or_else(|| unpaired(&self.path))?;
        self.may_become(&out, model)?;
        write_atomic(model, &self.path, self.was()?, out.as_bytes())
    }

    /// Refuse to write `new_text`, for every write of a file with items and every look before
    /// one: around a merge conflict ([`crate::scan::conflicts`]), where a write takes one away
    /// or the file holds none after it, where it would change the code of a source file, and
    /// where it would hide what stands below it in a Markdown document.
    fn may_become(&self, new_text: &str, model: &Model) -> Result<()> {
        if let Some(e) = self.code_changed(new_text, model) {
            return Err(e);
        }
        if let Some((hidden, e)) = self.hides_below(new_text) {
            use crate::markdown::{Hidden, run_on};
            let before = run_on(&self.text);
            let held = |h: &mut Option<Vec<Held>>| match h {
                Some(all) if hidden != Hidden::FrontMatter => {
                    let (path, error) = (self.path.clone(), e.clone());
                    all.push(Held {
                        path,
                        error,
                        before,
                    });
                    true
                }
                _ => false,
            };
            // Around it on purpose: a comment whose end stands below it already.
            let closed = hidden == Hidden::Comment && run_on(new_text) <= before;
            if !closed && !HELD.with_borrow_mut(held) {
                return Err(e);
            }
        }
        let held = |text: &str| crate::scan::conflicts(text, None, &*self.format);
        let (before, after) = (held(&self.text), held(new_text));
        if after.is_empty() || after.len() < before.len() {
            return Ok(());
        }
        let file = model.rel_path(&self.path);
        let Some(first) = before.first() else {
            bail!(
                Conflict,
                "that would bring an unresolved merge conflict into {file}; resolve it first"
            );
        };
        // The line in the file as it is: nothing is written.
        bail!(
            Conflict,
            "{file}:{} holds an unresolved merge conflict; resolve it first",
            self.text[..first.start].matches('\n').count() + 1
        )
    }

    /// Why `new_text` would hide what stands unchanged below the change in a Markdown document:
    /// a comment, a code fence or front matter that it leaves open runs on over a heading, or a
    /// comment over an item.
    fn hides_below(&self, new_text: &str) -> Option<(crate::markdown::Hidden, crate::Error)> {
        use crate::markdown::{Hidden, heads_and_hidden};
        if !self.layout.markdown || self.text == new_text {
            return None;
        }
        let (was, now): (Vec<&str>, Vec<&str>) =
            (self.text.lines().collect(), new_text.lines().collect());
        let same = (was.iter().rev().zip(now.iter().rev()))
            .take_while(|(a, b)| a == b)
            .count();
        // A byte order mark is the file's, and no line is another without it.
        let (heads, before) = heads_and_hidden(self.text.trim_start_matches('\u{feff}'));
        let (_, after) = heads_and_hidden(new_text.trim_start_matches('\u{feff}'));
        // What line `k` is hidden in then, if it is not today and stands below the change.
        let newly = |k: usize| {
            let below = k + same >= was.len() && k < was.len();
            let then = below.then(|| after[k + now.len() - was.len()]).flatten();
            then.filter(|&h| before[k] != Some(h))
        };
        let close = "close its comment (`-->`) or code fence";
        if let Some((t, in_)) = heads.iter().find_map(|(k, _, t)| Some((t, newly(*k)?))) {
            let e = match in_ {
                Hidden::FrontMatter => err!(
                    InvalidInput,
                    "that text would make the heading '{t}' below it part of front matter: do not start the document with `---`"
                ),
                _ => err!(
                    InvalidInput,
                    "that text would hide the heading '{t}' below it: {close}"
                ),
            };
            return Some((in_, e));
        }
        let line = |at: usize| self.text[..at].matches('\n').count();
        let item = (self.parsed.raw.iter())
            .find(|r| newly(line(r.open.start)) == Some(Hidden::Comment))?;
        let e = err!(
            InvalidInput,
            "that text would hide the item {} below it: {close}",
            crate::scan::short_id(item.attr("id").unwrap_or_default())
        );
        Some((Hidden::Comment, e))
    }

    /// Why `new_text` would change the file's code ([`leaving::code_differs`]), and what to
    /// do; `None` when it does not.
    fn code_changed(&self, new_text: &str, model: &Model) -> Option<crate::Error> {
        if self.text == new_text {
            return None;
        }
        let line = leaving::code_differs(&*self.format, &self.text, new_text)?;
        let at = self.text.split_inclusive('\n').take(line - 1);
        let at: usize = at.map(str::len).sum();
        let file = model.rel_path(&self.path);
        let lines = |text: &str| leaving::code_lines(&*self.format, text);
        if lines(new_text) > lines(&self.text) {
            return Some(err!(
                NotAllowed,
                "a part of this would stand in {file} as code, outside its comment; leave out \
                 what ends the comment"
            ));
        }
        // The part that changes: where it holds no code, code beside it is read otherwise.
        let common = |a: &mut dyn Iterator<Item = (u8, u8)>| a.take_while(|(a, b)| a == b).count();
        let (old, new) = (self.text.as_bytes(), new_text.as_bytes());
        let start = common(&mut old.iter().copied().zip(new.iter().copied()));
        let tail = common(
            &mut (old[start..].iter().rev().copied()).zip(new[start..].iter().rev().copied()),
        );
        let start = self.text.floor_char_boundary(start);
        let end = self.text.ceil_char_boundary(old.len() - tail);
        if self.code_in(start..end).is_none() {
            return Some(err!(
                NotAllowed,
                "{file}:{line} holds code that would read otherwise with this; leave out what opens \
                 or ends a comment, or give the item a comment on lines of its own"
            ));
        }
        let around = |r: &&RawItem| {
            let end = r.close.as_ref().map_or(r.open.end, |c| c.end);
            r.attr("id").is_some() && r.open.start < self.line_end(at) && at < end
        };
        let edit = match self.parsed.raw.iter().find(around) {
            Some(raw) => crate::hint!(
                " (`tyr edit {}`)",
                crate::api::name_word(&moving::name_in(model, self, raw))
            ),
            None => String::new(),
        };
        Some(err!(
            NotAllowed,
            "{file}:{line} holds code between two tags, which this would change; put the closing tag \
             above the code first{edit}"
        ))
    }

    /// [`Doc::save`] of `new_text`, which `check` was read from with `model`: its parse
    /// is handed to the read after the write ([`write_checked`]).
    fn save_checked(&self, new_text: &str, model: &Model, check: Doc) -> Result<()> {
        let (out, _) =
            paired_in_doc_comments(&*self.format, &self.styles, Some(&self.text), new_text)
                .ok_or_else(|| unpaired(&self.path))?;
        self.may_become(&out, model)?;
        write_checked(model, &self.path, self.was()?, &out, check)
    }
}

/// Write `text` to `path`, where `was` stood ([`write_atomic`]); when `check`, read with
/// `model`, is that text of that path, hand its parse to the read after the write
/// ([`take_handed`]), which then does not parse the file again.
fn write_checked(model: &Model, path: &Path, was: Was, text: &str, check: Doc) -> Result<()> {
    write_atomic(model, path, was, text.as_bytes())?;
    if check.path == path && check.text == text {
        hand_over(model, check);
    }
    Ok(())
}

/// A file's parse an edit made of the text it then wrote, for the read after the write
/// ([`crate::api::Workspace::refresh_written`]): the same text of the same path, read
/// with the same model, parses the same, so that the file is parsed once, not again.
pub(crate) struct Handed {
    /// The model file of the model it was parsed with.
    pub(crate) model_path: PathBuf,
    pub(crate) text: String,
    /// With the raw tags, for the edit after.
    pub(crate) scan: Arc<FileScan>,
    /// The point after its write among the files written on the thread.
    at: Mark,
}

/// How many handed parses a thread keeps: an edit writes one file, a move two, a change of
/// many items every file they are in.
const HANDED_LEN: usize = 256;

thread_local! {
    /// What an edit of several hides below it ([`holding`]); `None` outside of them.
    static HELD: std::cell::RefCell<Option<Vec<Held>>> = const { std::cell::RefCell::new(None) };
}

/// A refusal of an edit that leaves a comment or a code fence open, which a later edit of the
/// same call may close.
pub(crate) struct Held {
    path: PathBuf,
    pub error: crate::Error,
    /// [`crate::markdown::run_on`] of the file before that edit.
    before: usize,
}

impl Held {
    /// Whether it stands after the last edit.
    pub fn stands(&self) -> bool {
        let now = crate::store::read_string(&self.path);
        now.is_ok_and(|t| crate::markdown::run_on(&t) > self.before)
    }
}

/// `edit`, one of several in a call, with what it is to be refused for unless the others mend
/// it ([`Held::stands`]).
pub(crate) fn holding<T>(edit: impl FnOnce() -> T) -> (T, Vec<Held>) {
    let outer = HELD.replace(Some(Vec::new()));
    let out = edit();
    (out, HELD.replace(outer).unwrap_or_default())
}

thread_local! {
    static HANDED: std::cell::RefCell<std::collections::VecDeque<(PathBuf, Handed)>> =
        const { std::cell::RefCell::new(std::collections::VecDeque::new()) };
}

/// Keep `check`'s parse, of the text just written to its file, for the read after the
/// write.
fn hand_over(model: &Model, check: Doc) {
    let handed = Handed {
        model_path: model.model_path.clone(),
        text: check.text,
        scan: check.parsed,
        at: mark(),
    };
    HANDED.with(|h| {
        let mut h = h.borrow_mut();
        h.retain(|(p, _)| *p != check.path);
        h.push_back((check.path, handed));
        while h.len() > HANDED_LEN {
            h.pop_front();
        }
    });
}

/// Drop the parses handed over on this thread: a write's own read after it is done.
pub(crate) fn drop_handed() {
    HANDED.with(|h| h.borrow_mut().clear());
}

/// The parses handed over on this thread for files written after `since`, by path, the
/// last of each; empty when `since` is another thread's. With `peek`, copies for a read
/// that another read of the same writes follows (a workspace's copy read first), and
/// those kept stay; else they are taken, and the others dropped.
pub(crate) fn take_handed(since: Mark, peek: bool) -> std::collections::HashMap<PathBuf, Handed> {
    let fresh = |h: &Handed| h.at.thread == since.thread && h.at.at > since.at;
    if peek {
        return HANDED.with(|h| {
            (h.borrow().iter())
                .filter(|(_, h)| fresh(h))
                .map(|(p, h)| {
                    let copy = Handed {
                        model_path: h.model_path.clone(),
                        text: h.text.clone(),
                        // Shared whole: a read keeping it whole takes its raw tags too.
                        scan: h.scan.clone(),
                        at: h.at,
                    };
                    (p.clone(), copy)
                })
                .collect()
        });
    }
    let all = HANDED.with(|h| std::mem::take(&mut *h.borrow_mut()));
    all.into_iter().filter(|(_, h)| fresh(h)).collect()
}

/// A parse made before of the file `path` holding `text`, read with `model`, with its raw
/// tags: the last one an edit on this thread handed over ([`hand_over`]), which an edit
/// of the same file after it takes instead of parsing the file again, else one a
/// workspace offers ([`offer`]). A parse is a pure function of the model, the path and
/// the text, so that it stands for a parse made now.
fn made_before(model: &Model, path: &Path, text: &str) -> Option<Arc<FileScan>> {
    #[cfg(test)]
    if !REUSE.with(std::cell::Cell::get) {
        return None;
    }
    let handed = HANDED.with(|h| {
        (h.borrow().iter().rev())
            .find(|(p, _)| p == path)
            .filter(|(_, h)| h.text == text && h.model_path == model.model_path)
            .map(|(_, h)| h.scan.clone())
    });
    handed.or_else(|| {
        OFFERED.with(|o| {
            let o = o.borrow();
            let (_, parses) = (o.as_ref()?.iter()).find(|(m, _)| *m == model.model_path)?;
            parses.get(&model.rel_path(path))?.for_edit(text)
        })
    })
}

#[cfg(test)]
thread_local! {
    /// Off, edits and reads on this thread parse what they read as if no parse were made
    /// before (but for the read after a write taking the check's), for the tests that
    /// compare the two.
    pub(crate) static REUSE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// How many texts the edits on this thread parsed.
    pub(crate) static PARSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The parses a workspace's projects keep, by model file.
type Offer = Vec<(PathBuf, Arc<crate::scan::Parses>)>;

thread_local! {
    /// The parses offered to the edits on this thread ([`offer`]); `None` when none are.
    static OFFERED: std::cell::RefCell<Option<Offer>> = const { std::cell::RefCell::new(None) };
}

/// While it lives, the edits on its thread take the parses offered ([`offer`]); dropped,
/// what was offered before is again.
#[must_use]
pub struct Offered {
    was: Option<Offer>,
}

impl Drop for Offered {
    fn drop(&mut self) {
        OFFERED.with(|o| *o.borrow_mut() = self.was.take());
    }
}

/// Offer `parses` to the edits on this thread while the guard returned lives
/// ([`crate::api::Workspace::offer_parses`]): an edit takes one kept whole of the text it
/// reads ([`crate::scan::Parsed::for_edit`]). Each project's are offered with its model
/// file, which the edit's model must have.
pub(crate) fn offer(parses: Offer) -> Offered {
    Offered {
        was: OFFERED.with(|o| o.borrow_mut().replace(parses)),
    }
}

/// Offer `parses` in the place of those of the same model files, when parses are offered
/// on this thread: a workspace scanned again while it offers them.
pub(crate) fn offer_again(parses: Offer) {
    OFFERED.with(|o| {
        if let Some(offered) = o.borrow_mut().as_mut() {
            for (model, p) in parses {
                match offered.iter_mut().find(|(m, _)| *m == model) {
                    Some(o) => o.1 = p,
                    None => offered.push((model, p)),
                }
            }
        }
    });
}

fn unpaired(path: &Path) -> crate::Error {
    err!(
        Internal,
        "internal error: pairing the tags in {} did not read back as intended",
        path.display()
    )
}

/// The tag `t`, written self-closing, written paired: `<tyr-link a="1"/>` becomes
/// `<tyr-link a="1"></tyr-link>`. A `/>` on a line of its own keeps that line (`>` takes its
/// place), so that no line moves.
fn paired_tag(t: &str) -> Option<String> {
    let body = t.strip_suffix("/>")?;
    let trimmed = body.trim_end_matches([' ', '\t']);
    let body = if trimmed.ends_with(|c: char| c == '"' || c == '\'' || c.is_alphanumeric()) {
        trimmed
    } else {
        body
    };
    let name: String = body
        .get(1..)?
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect();
    Some(format!("{body}></{name}>"))
}

/// The name of the tag at the start of `t` (`tyr-link`).
pub(crate) fn tag_name(t: &str) -> &str {
    let rest = t.strip_prefix('<').unwrap_or(t);
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'))
        .unwrap_or(rest.len());
    &rest[..end]
}

/// `new` with each tag written self-closing in a documentation comment (`///`, `//!`,
/// `/**`, `/*!`) written paired, and how many: rustdoc reports a self-closing tag it does
/// not know (`invalid_html_tags`). With `old` (the text before an edit), only the tags in
/// the part the edit changed (between the common start and end of the two texts) are
/// paired, and of those a tag written as often in the old part is the user's and kept
/// (`tyr check` reports it); without, all are. `None` when the result does not read back
/// as the same tags.
fn paired_in_doc_comments(
    format: &dyn crate::formats::Format,
    styles: &[CommentStyle],
    old: Option<&str>,
    new: &str,
) -> Option<(String, usize)> {
    if !styles.iter().any(CommentStyle::is_doc) || !new.contains("/>") {
        return Some((new.to_string(), 0));
    }
    // The changed part, in both texts.
    let (start, new_end, old_end) = match old {
        Some(old) => {
            let start = old
                .bytes()
                .zip(new.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            let max = old.len().min(new.len()) - start;
            let common_end = old
                .bytes()
                .rev()
                .zip(new.bytes().rev())
                .take(max)
                .take_while(|(a, b)| a == b)
                .count();
            (start, new.len() - common_end, old.len() - common_end)
        }
        None => (0, new.len(), 0),
    };
    let changed = Changed {
        new: start..new_end,
        old: start..old_end,
    };
    paired_where(format, styles, old, new, &[changed])
}

/// A part of a text an edit changed, in the text after and before it.
struct Changed {
    new: Range<usize>,
    old: Range<usize>,
}

/// [`paired_in_doc_comments`] of several edits: the tags in each part of `changed`, by what
/// stood in that part before.
fn paired_where(
    format: &dyn crate::formats::Format,
    styles: &[CommentStyle],
    old: Option<&str>,
    new: &str,
    changed: &[Changed],
) -> Option<(String, usize)> {
    if !styles.iter().any(CommentStyle::is_doc)
        || !new.contains("/>")
        || changed.iter().all(|c| c.new.is_empty())
    {
        return Some((new.to_string(), 0));
    }
    let self_closing = |text: &str| {
        let views = format.views(text);
        let parsed = crate::parse::parse(&views);
        let lines = TextLines::new(text, &views, styles, format);
        (lines.self_closing_in_doc(&parsed), parsed)
    };
    let (spans, parsed) = self_closing(new);
    // The spans, sorted, that a part touches.
    let touched = |spans: &[Range<usize>], part: &Range<usize>| -> Range<usize> {
        let from = spans.partition_point(|r| r.end <= part.start);
        from..spans.partition_point(|r| r.start < part.end).max(from)
    };
    let mut edits = Vec::new();
    let mut before: Option<Vec<Range<usize>>> = None;
    for c in changed.iter().filter(|c| !c.new.is_empty()) {
        let candidates = &spans[touched(&spans, &c.new)];
        if candidates.is_empty() {
            continue;
        }
        // The user's tags in the old part, by text, counted once.
        let mut kept: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        if let Some(old) = old {
            let was = before.get_or_insert_with(|| self_closing(old).0);
            for r in &was[touched(was, &c.old)] {
                *kept.entry(&old[r.clone()]).or_insert(0) += 1;
            }
        }
        for r in candidates {
            let t = &new[r.clone()];
            if let Some(n) = kept.get_mut(t).filter(|n| **n > 0) {
                *n -= 1;
                continue;
            }
            if let Some(p) = paired_tag(t) {
                edits.push((r.clone(), p));
            }
        }
    }
    let n = edits.len();
    if n == 0 {
        return Some((new.to_string(), 0));
    }
    let out = apply_edits(new, edits);
    let back = crate::parse::parse(&format.views(&out));
    let shape = |p: &crate::parse::Parsed| {
        (
            p.items
                .iter()
                .map(|i| (i.attrs.clone(), i.links.len(), i.fields.len()))
                .collect::<Vec<_>>(),
            p.refs.len(),
            p.queries.len(),
            p.lists
                .iter()
                .map(|l| (l.columns.clone(), l.layout.clone()))
                .collect::<Vec<_>>(),
            p.issues.len(),
        )
    };
    (shape(&parsed) == shape(&back) && out.lines().count() == new.lines().count())
        .then_some((out, n))
}

/// Write the tags written self-closing in the documentation comments of `path` paired, as
/// `tyr check --fix` does; returns how many.
pub fn pair_tags(model: &Model, path: &Path) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let (out, n) = paired_in_doc_comments(&*doc.format, &doc.styles, None, &doc.text)
        .ok_or_else(|| unpaired(path))?;
    if n > 0 {
        doc.may_become(&out, model)?;
        write_atomic(model, path, doc.was()?, out.as_bytes())?;
    }
    Ok(n)
}

/// The parse problems of a file, but for self-closing tags in documentation comments, which
/// tyr pairs after writing.
fn parse_problems(doc: &Doc) -> usize {
    doc.parsed
        .diagnostics
        .iter()
        .filter(|d| d.code != crate::diagnostic::Code::SelfClosingTag)
        .count()
}

#[cfg(test)]
mod tests;
