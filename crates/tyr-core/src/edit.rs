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
    pub styles: &'a [CommentStyle],
    format: &'a dyn crate::formats::Format,
    /// Where the comments stand, found when first asked for: its own, or those a [`Doc`] keeps
    /// for all its callers.
    comments: std::borrow::Cow<'a, std::cell::OnceCell<Comments>>,
}

impl<'a> TextLines<'a> {
    pub(crate) fn new(
        text: &'a str,
        scan: &'a str,
        styles: &'a [CommentStyle],
        format: &'a dyn crate::formats::Format,
    ) -> Self {
        TextLines {
            text,
            scan,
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

    /// (line start, offset of the first content character on that line, as seen in the scan
    /// view) for the line holding `offset`.
    pub(crate) fn line_info(&self, offset: usize) -> (usize, usize) {
        let ls = self.text[..offset].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let first = self.scan[ls..offset]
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
    /// visible tag (blank in the scan view, so `line_info` skips it).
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
    /// or the file holds none after it, and where it would change the code of a source file.
    fn may_become(&self, new_text: &str, model: &Model) -> Result<()> {
        if let Some(e) = self.code_changed(new_text, model) {
            return Err(e);
        }
        let held = |text: &str| crate::scan::conflicts(text, None, &*self.format);
        let after = held(new_text);
        let (Some(first), true) = (after.first(), after.len() >= held(&self.text).len()) else {
            return Ok(());
        };
        bail!(
            Conflict,
            "{}:{} holds an unresolved merge conflict; resolve it first",
            model.rel_path(&self.path),
            new_text[..first.start].matches('\n').count() + 1
        )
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
            Some(raw) => format!(" (`tyr edit {}`)", moving::name_in(model, self, raw)),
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
        let lines = TextLines::new(text, &views.scan, styles, format);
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
mod tests {
    use super::*;
    use crate::model::WrittenStyle;
    use crate::scan::scan_text;

    const MODEL: &str =
        "items:\n  - name: req\n  - name: test\nlinks:\n  - name: verifies\n  - name: refines\n";

    fn model(dir: &Path) -> Model {
        Model::from_str(MODEL, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    fn hidden_model(dir: &Path) -> Model {
        let yaml = format!("files:\n  - {{name: markdown, tags: hidden}}\n{MODEL}");
        Model::from_str(&yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// A `refines` link to `B`, in the project `project`.
    fn to_b(project: Option<&str>) -> NewLink {
        NewLink {
            link_type: "refines".into(),
            target: B.into(),
            project: project.map(str::to_string),
            reviewed: None,
            text: None,
            unknown: Vec::new(),
        }
    }

    fn item<'a>(id: &str, t: &'a str, links: Vec<(String, String)>) -> NewItem<'a> {
        NewItem {
            id: id.into(),
            item_type: t,
            body: "Title\n\nText.".into(),
            attr_fields: vec![("asil".into(), "B".into())],
            node_fields: vec![NewField::new("key", "REQ-A-1")],
            links: links
                .into_iter()
                .map(|(link_type, target)| NewLink {
                    link_type,
                    target,
                    project: None,
                    reviewed: None,
                    text: None,
                    unknown: Vec::new(),
                })
                .collect(),
        }
    }

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";

    /// <tyr-item id="776be103-3ecb-4428-bb46-285e0df1fb5a" type="unittest">
    /// Keys written as plain text are found in prose and item texts but not in front matter,
    /// setext headings, HTML, shortcut links, paths, numbers or the item's own text, and a
    /// file without any key is not parsed.
    /// <tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"></tyr-link>
    /// </tyr-item>
    #[test]
    fn plain_keys_in_prose() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let f = d.path().join("doc.md");
        let text = format!(
            concat!(
                "---\ntitle: K-1\n---\n\nSee K-1 and (K-2).\n\nK-1 heading\n===\n\n",
                "<b title=\"K-1\">x</b> [K-1] a/K-1 K-1.2\n\n",
                "<tyr-item id=\"{A}\" type=\"req\">\n\nOwn K-1, other K-2, K-2.\n\n</tyr-item>\n"
            ),
            A = A
        );
        std::fs::write(&f, &text).unwrap();
        let keys: std::collections::HashMap<&str, &str> = [("K-1", A), ("K-2", B)].into();
        let found = plain_keys(&m, &f, &keys).unwrap();
        let got: Vec<(usize, &str, Option<&str>, usize)> = (found.iter())
            .map(|p| (p.line, p.key.as_str(), p.host.as_deref(), p.mentions))
            .collect();
        assert_eq!(
            got,
            [
                (5, "K-1", None, 1),
                (5, "K-2", None, 1),
                (14, "K-2", Some(A), 2),
                (14, "K-2", Some(A), 2)
            ]
        );
        std::fs::write(&f, "No key here.\n").unwrap();
        assert!(plain_keys(&m, &f, &keys).unwrap().is_empty());
    }

    /// <tyr-item id="24e8fd6c-9c76-4139-9b20-66b7efbe6ad5" type="unittest">
    /// Prose of a CRLF document replaced with text joined by LF, as `doc` gives it and the
    /// web's editors send it back, is written with CRLF, every other byte kept; prose
    /// removed between blocks leaves one blank line, also in CRLF.
    /// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_keeps_crlf() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let f = d.path().join("doc.md");
        let text = format!(
            concat!(
                "# Brakes\r\n\r\nThe pedal\r\nand the caliper.\r\n\r\nKept as it is.\r\n\r\n",
                "<tyr-item id=\"{A}\" type=\"req\">\r\n\r\nBrake.\r\n\r\n</tyr-item>\r\n\r\n",
                "Gone soon.\r\n\r\n## End\r\n"
            ),
            A = A
        );
        std::fs::write(&f, &text).unwrap();
        let replace = |old: &str, new: &str| {
            edit_prose(
                &m,
                &f,
                &ProseEdit::Replace {
                    old: old.into(),
                    new: new.into(),
                    line: None,
                },
            )
            .unwrap()
            .is_some()
        };
        assert!(replace(
            "# Brakes\n\nThe pedal\nand the caliper.",
            "# Brakes\n\nThe pedal\nand the new caliper.\n\n- one\n- two"
        ));
        let want = text.replace(
            "and the caliper.\r\n",
            "and the new caliper.\r\n\r\n- one\r\n- two\r\n",
        );
        assert_eq!(std::fs::read_to_string(&f).unwrap(), want);
        assert!(replace("Gone soon.", ""));
        assert_eq!(
            std::fs::read_to_string(&f).unwrap(),
            want.replace("Gone soon.\r\n\r\n", "")
        );
    }

    /// <tyr-item id="7e3b9a21-5c8d-4f60-a2e4-9d1b6c0f8a37" type="unittest">
    /// Link text is written as it is read back: raw, `&` included, so that a link `tyr link`
    /// writes is not stale at once.
    /// <tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn link_text_written_raw() {
        assert_eq!(
            NewLink {
                text: Some("R&1".into()),
                ..to_b(None)
            }
            .tag(),
            format!("<tyr-link type=\"refines\" target=\"{B}\">R&1</tyr-link>")
        );
    }

    /// <tyr-item id="52f8bcfa-f4ee-4114-8d18-c635e8e86a73" type="unittest">
    /// A link into another project is written with its `project` attribute, in Markdown
    /// and in a comment, by `add_link_to` and for a new item; the attribute is kept when
    /// the item is marked obsolete and when another link is removed, and the link is
    /// removed by its target like any other.
    /// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_into_other_projects() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let external =
            format!("<tyr-link type=\"refines\" target=\"{B}\" project=\"org/up-stream\"/>");
        assert_eq!(to_b(Some("org/up-stream")).tag(), external);
        for (file, new_file) in [("r.md", "n.md"), ("t.py", "n.py")] {
            let p = d.path().join(file);
            insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
            let up = NewLink {
                link_type: "refines".into(),
                target: B.into(),
                project: Some("org/up-stream".into()),
                reviewed: None,
                text: None,
                unknown: Vec::new(),
            };
            add_link_to(&m, &p, A, &up).unwrap();
            add_link(&m, &p, A, "verifies", C).unwrap();
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(text.contains(&external), "{text}");
            let links = |path: &Path| -> Vec<(String, Option<String>)> {
                let project = crate::scan::Project::scan(model(d.path()));
                let name = path.file_name().unwrap().to_str().unwrap();
                project
                    .items
                    .iter()
                    .find(|i| i.file == name)
                    .unwrap()
                    .links
                    .iter()
                    .map(|l| (l.target.clone(), l.project.clone()))
                    .collect()
            };
            assert_eq!(
                links(&p),
                [
                    (B.to_string(), Some("org/up-stream".to_string())),
                    (C.to_string(), None)
                ]
            );
            // Other edits keep it byte for byte.
            assert!(set_obsolete(&m, &p, A, true).unwrap());
            assert_eq!(remove_link(&m, &p, A, None, C).unwrap(), ["verifies"]);
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(
                text.contains(&external) && text.contains("obsolete=\"true\""),
                "{text}"
            );
            assert_eq!(
                remove_link(&m, &p, A, Some("refines"), B).unwrap(),
                ["refines"]
            );
            assert!(!std::fs::read_to_string(&p).unwrap().contains("project="));
            std::fs::remove_file(&p).unwrap();

            // A new item with a link into another project.
            let n = d.path().join(new_file);
            let mut new = item(A, "req", vec![("verifies".into(), C.into())]);
            new.links.push(NewLink {
                link_type: "refines".into(),
                target: B.into(),
                project: Some("org/up-stream".into()),
                reviewed: None,
                text: None,
                unknown: Vec::new(),
            });
            insert_item(&m, &Placement::Append(n.clone()), &new).unwrap();
            assert_eq!(
                links(&n),
                [
                    (C.to_string(), None),
                    (B.to_string(), Some("org/up-stream".to_string()))
                ]
            );
            std::fs::remove_file(&n).unwrap();
        }
    }

    /// <tyr-item id="3b6e7c68-d3e5-4041-b193-c5f3ebac6125" type="unittest">
    /// The safeguard of edits of one item sees a neighbour that lost its closing tag, though
    /// the file still holds as many items, a neighbour whose text changed and a stray closing
    /// tag, and passes an edit that changes only its item.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn neighbours_kept() {
        let dir = tempfile::tempdir().unwrap();
        let m = model(dir.path());
        let id = |n: usize| format!("0000000{n}-0000-4000-8000-000000000000");
        let open = |n: usize| {
            format!(
                "```xml tyr\n<tyr-item id=\"{}\" type=\"req\">\n```\n",
                id(n)
            )
        };
        let close = "```xml tyr\n</tyr-item>\n```\n";
        let item = |n: usize| format!("{}Text {n}.\n{close}", open(n));
        let doc = |t: String| Doc::from_text(&m, &dir.path().join("a.md"), t).unwrap();
        let before = doc(format!("{}\n{}", item(1), item(2)));
        let two = id(2);
        assert!(only_removed(&before, &doc(item(1)), &two));
        assert!(others_kept(
            &before,
            &doc(format!("{}\n{}", item(1), item(2).replace("Text", "New"))),
            &two
        ));
        let unclosed = doc(format!("{}Text 1.\n", open(1)));
        assert_eq!(unclosed.parsed.items.len(), 1);
        for after in [
            unclosed,
            doc(item(1).replace("Text", "Other")),
            doc(format!("{}\n{close}", item(1))),
            doc(item(3)),
        ] {
            assert!(!only_removed(&before, &after, &two), "{}", after.text);
        }
    }

    /// <tyr-item id="4f9d9559-ed21-449d-83f3-a694b5ff9fe8" type="unittest">
    /// What a write removes is recorded as what it writes: a deletion that empties a file,
    /// and a move that empties its source, name the file removed.
    /// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
    /// </tyr-item>
    #[test]
    fn removed_files_are_recorded() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let (p, q) = (d.path().join("a.md"), d.path().join("b.md"));
        insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
        let (gone, written) = recording_writes(|| delete_item(&m, &p, A).unwrap());
        assert!(gone.file && !p.exists());
        assert_eq!(written, std::slice::from_ref(&p));
        insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
        std::fs::write(&q, "# B\n").unwrap();
        let ((), written) = recording_writes(|| move_item(&m, &p, A, &q, &MoveTo::End).unwrap());
        assert!(!p.exists());
        assert!(written.contains(&p) && written.contains(&q), "{written:?}");
    }

    /// <tyr-item id="614d81af-18fd-4021-96a6-cdfd132a7912" type="unittest">
    /// A move to another file cut off between its two writes leaves the item in both files, never
    /// in neither: from a document to another, into a source file and out of one, and a chapter.
    /// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn move_cut_off_leaves_the_item_in_both() {
        use crate::store::BEFORE_REPLACE;
        for (from, to, chapter) in [
            ("a.md", "b.md", false),
            ("a.md", "new.md", false),
            ("a.md", "b.rs", false),
            ("a.rs", "b.md", false),
            ("a.md", "b.md", true),
        ] {
            let d = tempfile::tempdir().unwrap();
            let m = model(d.path());
            let at = |f: &str| d.path().join(f);
            std::fs::write(at("a.md"), "# A\n\n## Chapter\n").unwrap();
            std::fs::write(at("a.rs"), "fn a() {}\n").unwrap();
            std::fs::write(at("b.md"), "# B\n").unwrap();
            std::fs::write(at("b.rs"), "fn b() {}\n").unwrap();
            let new = item(A, "note", vec![]);
            insert_item(&m, &Placement::Append(at(from)), &new).unwrap();
            // Which files hold the item just before each write.
            let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
            let (see, files) = (seen.clone(), [at(from), at(to)]);
            BEFORE_REPLACE.set(Some(Box::new(move |_| {
                let holds = |f: &PathBuf| std::fs::read_to_string(f).is_ok_and(|t| t.contains(A));
                see.borrow_mut().push([holds(&files[0]), holds(&files[1])]);
            })));
            let done = match chapter {
                false => move_item(&m, &at(from), A, &at(to), &MoveTo::End),
                true => plan_chapter(&m, &at(from), "Chapter", None, &at(to), &SectionTo::End)
                    .and_then(|plan| plan.write(&m)),
            };
            BEFORE_REPLACE.set(None);
            done.unwrap();
            assert_eq!(
                seen.take(),
                [[true, false], [true, true]],
                "{from} to {to}, {chapter}"
            );
        }
    }

    /// <tyr-item id="c14474c9-79ce-4964-a98c-bea5f3de35a6" type="unittest">
    /// Append a Markdown item, then add and remove a link.
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
    /// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
    /// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn append_markdown_then_link_and_unlink() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("reqs.md");
        std::fs::write(&p, "# Reqs").unwrap();
        insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        // Fenced tags (the default): one `xml tyr` block above the text, one below.
        let created = format!(
            "# Reqs\n\n```xml tyr\n<tyr-item id=\"{A}\" type=\"req\" asil=\"B\">\n```\n\nTitle\n\nText.\n\n```xml tyr\n<tyr-field name=\"key\">REQ-A-1</tyr-field>\n</tyr-item>\n```\n"
        );
        assert_eq!(t, created);
        add_link(&m, &p, A, "refines", B).unwrap();
        let t2 = std::fs::read_to_string(&p).unwrap();
        assert!(
            t2.contains(&format!(
                "REQ-A-1</tyr-field>\n<tyr-link type=\"refines\" target=\"{B}\"/>\n</tyr-item>\n```"
            )),
            "{t2}"
        );
        add_link(&m, &p, A, "refines", C).unwrap();
        let removed = remove_link(&m, &p, A, None, B).unwrap();
        assert_eq!(removed, vec!["refines"]);
        let t3 = std::fs::read_to_string(&p).unwrap();
        assert!(!t3.contains(B));
        assert!(
            t3.contains(&format!(
                "REQ-A-1</tyr-field>\n<tyr-link type=\"refines\" target=\"{C}\"/>\n</tyr-item>\n```"
            )),
            "{t3}"
        );
        remove_link(&m, &p, A, None, C).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), created);
    }

    /// <tyr-item id="7e94c7e1-6fcd-4762-b94a-d708c22bb543" type="unittest">
    /// Plain tags with `tags: hidden`; rewriting between styles reads back the same items.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hidden_tags_and_conversion() {
        let d = tempfile::tempdir().unwrap();
        let (visible, hidden) = (model(d.path()), hidden_model(d.path()));
        let p = d.path().join("reqs.md");
        std::fs::write(&p, "# Reqs").unwrap();
        // `tags: hidden` writes plain tags.
        insert_item(
            &hidden,
            &Placement::Append(p.clone()),
            &item(A, "req", vec![]),
        )
        .unwrap();
        let plain = format!(
            "# Reqs\n\n<tyr-item id=\"{A}\" type=\"req\" asil=\"B\">\n\nTitle\n\nText.\n\n<tyr-field name=\"key\">REQ-A-1</tyr-field>\n</tyr-item>\n"
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap(), plain);
        // A link added to a plain item stays plain, even when the model asks for visible tags.
        add_link(&visible, &p, A, "refines", B).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.contains(&format!(
                "REQ-A-1</tyr-field>\n<tyr-link type=\"refines\" target=\"{B}\"/>\n</tyr-item>"
            )),
            "{t}"
        );
        // Converting to fenced tags and back reads the same items; a second run changes nothing.
        assert_eq!(convert_tags(&visible, &p).unwrap().items, 1);
        let v = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            v,
            format!(
                "# Reqs\n\n```xml tyr\n<tyr-item id=\"{A}\" type=\"req\" asil=\"B\">\n```\n\nTitle\n\nText.\n\n```xml tyr\n<tyr-field name=\"key\">REQ-A-1</tyr-field>\n<tyr-link type=\"refines\" target=\"{B}\"/>\n</tyr-item>\n```\n"
            )
        );
        assert_eq!(convert_tags(&visible, &p).unwrap().items, 0);
        assert_eq!(convert_tags(&hidden, &p).unwrap().items, 1);
        assert_eq!(convert_tags(&hidden, &p).unwrap().items, 0);
        assert_eq!(convert_tags(&visible, &p).unwrap().items, 1);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), v);
        // Tags sharing a line with text get lines of their own.
        std::fs::write(&p, format!("<tyr-item id=\"{C}\" type=\"req\">Text <tyr-link type=\"refines\" target=\"{A}\"/></tyr-item>\n")).unwrap();
        assert_eq!(convert_tags(&visible, &p).unwrap().items, 1);
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            format!(
                "```xml tyr\n<tyr-item id=\"{C}\" type=\"req\">\n```\n\nText\n\n```xml tyr\n<tyr-link type=\"refines\" target=\"{A}\"/>\n</tyr-item>\n```\n"
            )
        );
    }

    /// <tyr-item id="b34ba67b-198b-4fed-9426-ba9b2ed88a04" type="unittest">
    /// Insert after an item in a CRLF code file, keeping style and line endings.
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
    /// <tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_file_crlf_and_after() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("t.cpp");
        std::fs::write(
            &p,
            format!("void f() {{\r\n    // <tyr-item id=\"{A}\" type=\"test\">\r\n    // Checks f\r\n    // </tyr-item>\r\n}}\r\n"),
        )
        .unwrap();
        add_link(&m, &p, A, "verifies", B).unwrap();
        insert_item(
            &m,
            &Placement::After {
                path: p.clone(),
                id: A.into(),
            },
            &NewItem {
                attr_fields: vec![],
                node_fields: vec![],
                ..item(C, "test", vec![])
            },
        )
        .unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            t,
            format!(
                "void f() {{\r\n    // <tyr-item id=\"{A}\" type=\"test\">\r\n    // Checks f\r\n    // <tyr-link type=\"verifies\" target=\"{B}\"/>\r\n    // </tyr-item>\r\n    //\r\n    // <tyr-item id=\"{C}\" type=\"test\">\r\n    // Title\r\n    //\r\n    // Text.\r\n    // </tyr-item>\r\n}}\r\n"
            )
        );
    }

    /// <tyr-item id="5e7c1a40-9d23-4b8f-a6e1-3f0b8c2d7e91" type="unittest">
    /// An item created at a line of a source file goes above that code.
    ///
    /// An item created at a line of a source file goes above that line's attributes or
    /// decorators, in the file's comment style and indented as the code, and names the
    /// code below it; one whose comment ends right above joins that comment.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn at_a_line_of_code() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let new = |id| NewItem {
            attr_fields: vec![],
            node_fields: vec![],
            body: "Title.".into(),
            ..item(id, "test", vec![])
        };
        let at = |p: &PathBuf, line, id| {
            insert_item(
                &m,
                &Placement::AtLine {
                    path: p.clone(),
                    line,
                    code: None,
                },
                &new(id),
            )
            .unwrap();
            (
                std::fs::read_to_string(p).unwrap(),
                code_below(&m, p, id).unwrap(),
            )
        };
        // Rust: above `#[test]`, in the style of the file's item, indented.
        let rs = d.path().join("t.rs");
        std::fs::write(
            &rs,
            format!(
                "mod t {{\n    /// <tyr-item id=\"{A}\" type=\"test\">\n    /// Old.\n    /// </tyr-item>\n    fn old() {{}}\n\n    #[test]\n    fn shows() {{}}\n}}\n"
            ),
        )
        .unwrap();
        let (t, below) = at(&rs, 8, B);
        assert_eq!(
            t,
            format!(
                "mod t {{\n    /// <tyr-item id=\"{A}\" type=\"test\">\n    /// Old.\n    /// </tyr-item>\n    fn old() {{}}\n\n    /// <tyr-item id=\"{B}\" type=\"test\">\n    /// Title.\n    /// </tyr-item>\n    #[test]\n    fn shows() {{}}\n}}\n"
            )
        );
        assert_eq!(below.as_deref(), Some("fn shows"));
        // An item's comment right above: the new item joins it.
        let (t, below) = at(&rs, 5, C);
        assert!(
            t.contains(&format!(
                "    /// </tyr-item>\n    ///\n    /// <tyr-item id=\"{C}\" type=\"test\">\n    /// Title.\n    /// </tyr-item>\n    fn old() {{}}\n"
            )),
            "{t}"
        );
        assert_eq!(below.as_deref(), Some("fn old"));
        // Python: above the decorator.
        let py = d.path().join("t.py");
        std::fs::write(
            &py,
            "import pytest\n\n\n@pytest.mark.slow\ndef test_x():\n    pass\n",
        )
        .unwrap();
        let (t, below) = at(&py, 5, A);
        assert_eq!(
            t,
            format!(
                "import pytest\n\n\n# <tyr-item id=\"{A}\" type=\"test\">\n# Title.\n# </tyr-item>\n@pytest.mark.slow\ndef test_x():\n    pass\n"
            )
        );
        assert_eq!(below.as_deref(), Some("def test_x"));
        // C++ with `/** */`: a block comment of its own; right below another, it joins it.
        let cpp = d.path().join("t.cpp");
        std::fs::write(
            &cpp,
            format!("/** <tyr-item id=\"{A}\" type=\"test\">\n * First.\n * </tyr-item>\n */\nTEST(A, B) {{}}\n\nint helper(int a);\n"),
        )
        .unwrap();
        let (t, below) = at(&cpp, 7, B);
        assert!(
            t.ends_with(&format!(
                "\n/**\n * <tyr-item id=\"{B}\" type=\"test\">\n * Title.\n * </tyr-item>\n */\nint helper(int a);\n"
            )),
            "{t}"
        );
        assert_eq!(below.as_deref(), Some("int helper"));
        let (t, below) = at(&cpp, 5, C);
        assert!(
            t.starts_with(&format!(
                "/** <tyr-item id=\"{A}\" type=\"test\">\n * First.\n * </tyr-item>\n *\n * <tyr-item id=\"{C}\" type=\"test\">\n * Title.\n * </tyr-item>\n */\nTEST(A, B) {{}}\n"
            )),
            "{t}"
        );
        assert_eq!(below.as_deref(), Some("TEST(A, B)"));
    }

    /// <tyr-item id="f3a9c2d5-1e84-4b76-8d0c-6b2e7a4f9d31" type="unittest">
    /// An item created before another in a source file goes into its comment.
    ///
    /// An item created before another in a source file goes into that one's comment, above
    /// its tag with its line prefix (`///`, ` * `) and a blank comment line between them; a
    /// tag on the comment's opening line gets a comment of its own before it, and a tag
    /// after code on its line is refused.
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn before_in_source_files() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let new = |id| NewItem {
            attr_fields: vec![],
            node_fields: vec![],
            body: "New.".into(),
            ..item(id, "test", vec![])
        };
        let before = |p: &PathBuf, anchor: &str, id| {
            insert_item(
                &m,
                &Placement::Before {
                    path: p.clone(),
                    id: anchor.into(),
                },
                &new(id),
            )
            .map(|_| std::fs::read_to_string(p).unwrap())
        };
        let rs = d.path().join("t.rs");
        std::fs::write(
            &rs,
            format!("mod t {{\n    /// <tyr-item id=\"{A}\" type=\"test\">\n    /// Old.\n    /// </tyr-item>\n    fn old() {{}}\n}}\n"),
        )
        .unwrap();
        assert_eq!(
            before(&rs, A, B).unwrap(),
            format!(
                "mod t {{\n    /// <tyr-item id=\"{B}\" type=\"test\">\n    /// New.\n    /// </tyr-item>\n    ///\n    /// <tyr-item id=\"{A}\" type=\"test\">\n    /// Old.\n    /// </tyr-item>\n    fn old() {{}}\n}}\n"
            )
        );
        let cpp = d.path().join("t.cpp");
        std::fs::write(
            &cpp,
            format!("/**\n * <tyr-item id=\"{A}\" type=\"test\">\n * Star.\n * </tyr-item>\n */\nvoid s();\n"),
        )
        .unwrap();
        assert_eq!(
            before(&cpp, A, B).unwrap(),
            format!(
                "/**\n * <tyr-item id=\"{B}\" type=\"test\">\n * New.\n * </tyr-item>\n *\n * <tyr-item id=\"{A}\" type=\"test\">\n * Star.\n * </tyr-item>\n */\nvoid s();\n"
            )
        );
        std::fs::write(
            &cpp,
            format!("/** <tyr-item id=\"{A}\" type=\"test\">\n * Opener.\n * </tyr-item>\n */\nvoid o();\n"),
        )
        .unwrap();
        assert_eq!(
            before(&cpp, A, B).unwrap(),
            format!(
                "/**\n * <tyr-item id=\"{B}\" type=\"test\">\n * New.\n * </tyr-item>\n */\n/** <tyr-item id=\"{A}\" type=\"test\">\n * Opener.\n * </tyr-item>\n */\nvoid o();\n"
            )
        );
        std::fs::write(
            &cpp,
            format!("int x = 1; // <tyr-item id=\"{A}\" type=\"test\">X.</tyr-item>\n"),
        )
        .unwrap();
        let e = before(&cpp, A, B).unwrap_err();
        assert!(
            e.message.contains("follows code on its line"),
            "{}",
            e.message
        );
    }

    /// <tyr-item id="4b0e7c29-d6a3-4f18-9c55-2a8e1f7d3b60" type="unittest">
    /// An item created at a line below a documentation comment joins it after a blank comment line.
    ///
    /// Rust `///` above `#[test]` in a file without items, C++ `/** */` closed on its own
    /// line and on the description's, and Python `#` above a decorator all keep the
    /// description first; a plain `//` comment in Rust is not joined.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn at_a_line_below_a_doc_comment() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let at = |name: &str, text: &str, line| {
            let p = d.path().join(name);
            std::fs::write(&p, text).unwrap();
            let new = NewItem {
                attr_fields: vec![],
                node_fields: vec![],
                body: "New.".into(),
                ..item(A, "test", vec![])
            };
            let place = Placement::AtLine {
                path: p.clone(),
                line,
                code: None,
            };
            insert_item(&m, &place, &new).unwrap();
            std::fs::read_to_string(&p).unwrap()
        };
        let tag = format!("<tyr-item id=\"{A}\" type=\"test\">");
        assert_eq!(
            at(
                "a.rs",
                "/// Applies.\n///\n/// More.\n#[test]\nfn t() {}\n",
                5
            ),
            format!(
                "/// Applies.\n///\n/// More.\n///\n/// {tag}\n/// New.\n/// </tyr-item>\n#[test]\nfn t() {{}}\n"
            )
        );
        assert_eq!(
            at("b.cpp", "  /**\n   * Helps.\n   */\n  void g();\n", 4),
            format!(
                "  /**\n   * Helps.\n   *\n   * {tag}\n   * New.\n   * </tyr-item>\n   */\n  void g();\n"
            )
        );
        assert_eq!(
            at("c.cpp", "/** Helps. */\nint h();\n", 2),
            format!("/** Helps.\n *\n * {tag}\n * New.\n * </tyr-item>\n */\nint h();\n")
        );
        assert_eq!(
            at(
                "d.py",
                "# Slow.\n@pytest.mark.slow\ndef test_x():\n    pass\n",
                3
            ),
            format!(
                "# Slow.\n#\n# {tag}\n# New.\n# </tyr-item>\n@pytest.mark.slow\ndef test_x():\n    pass\n"
            )
        );
        assert_eq!(
            at("e.rs", "// Plain.\nfn t() {}\n", 2),
            format!("// Plain.\n// {tag}\n// New.\n// </tyr-item>\nfn t() {{}}\n")
        );
    }

    /// <tyr-item id="7c3d9e61-2b48-4a05-8f17-e6a0b4c2d953" type="unittest">
    /// An item created at a line handles the edges of source files.
    ///
    /// A byte-order mark stays first, an attribute of several lines is climbed, an item in
    /// a comment after code is not joined, nor a module's `//!` docs or a shebang, a line
    /// inside a string is refused, and the code below is named whole where a cut would
    /// mislead (`void Foo::bar`, `TEST_F(Suite, Name)`).
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn at_a_line_edges() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let at = |name: &str, text: &str, line| {
            let p = d.path().join(name);
            std::fs::write(&p, text).unwrap();
            let new = NewItem {
                attr_fields: vec![],
                node_fields: vec![],
                body: "New.".into(),
                ..item(A, "test", vec![])
            };
            let place = Placement::AtLine {
                path: p.clone(),
                line,
                code: None,
            };
            insert_item(&m, &place, &new).map(|_| {
                (
                    std::fs::read_to_string(&p).unwrap(),
                    code_below(&m, &p, A).unwrap().unwrap_or_default(),
                )
            })
        };
        let tag = format!("<tyr-item id=\"{A}\" type=\"test\">");
        let (t, below) = at("a.rs", "\u{feff}#[test]\nfn a() {}\n", 2).unwrap();
        assert_eq!(
            t,
            format!("\u{feff}// {tag}\n// New.\n// </tyr-item>\n#[test]\nfn a() {{}}\n")
        );
        assert_eq!(below, "fn a");
        let (t, _) = at(
            "b.py",
            "@pytest.mark.parametrize(\n    \"x\", [1, 2]\n)\ndef test_x(x):\n    pass\n",
            4,
        )
        .unwrap();
        assert!(
            t.starts_with(&format!("# {tag}\n# New.\n# </tyr-item>\n@pytest")),
            "{t}"
        );
        let after_code =
            format!("int x = 1; // <tyr-item id=\"{B}\" type=\"test\">X.</tyr-item>\nint y = 2;\n");
        let (t, _) = at("c.cpp", &after_code, 2).unwrap();
        assert!(
            t.ends_with(&format!(
                "X.</tyr-item>\n// {tag}\n// New.\n// </tyr-item>\nint y = 2;\n"
            )),
            "{t}"
        );
        let (t, _) = at("d.rs", "//! The module.\nuse std::io;\n", 2).unwrap();
        assert!(
            t.starts_with(&format!("//! The module.\n// {tag}\n")),
            "{t}"
        );
        let (t, _) = at("e.py", "#!/usr/bin/env python3\nimport os\n", 2).unwrap();
        assert!(
            t.starts_with(&format!("#!/usr/bin/env python3\n# {tag}\n")),
            "{t}"
        );
        let e = at("f.rs", "const S: &str = \"a\nb\";\n", 2).unwrap_err();
        assert!(
            e.message.contains("line 2 of f.rs is inside a string"),
            "{}",
            e.message
        );
        let (_, below) = at("g.cpp", "void Foo::bar() {}\n", 1).unwrap();
        assert_eq!(below, "void Foo::bar");
        let (_, below) = at("h.cpp", "TEST_F(Suite, Name) {}\n", 1).unwrap();
        assert_eq!(below, "TEST_F(Suite, Name)");
    }

    /// <tyr-item id="8a2f6d13-4c7e-4b90-9e35-d1c6a7b0f428" type="unittest">
    /// An item is not created at a blank line, a line in a comment, a line past the end of
    /// the file, or a line of a Markdown file; each refusal says what to give instead.
    /// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
    /// </tyr-item>
    #[test]
    fn at_a_line_refused() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let rs = d.path().join("t.rs");
        std::fs::write(&rs, "// A helper.\nfn a() {}\n\nfn b() {}\n").unwrap();
        let md = d.path().join("r.md");
        std::fs::write(&md, "# R\n\nText.\n").unwrap();
        let refused = |p: &PathBuf, line| {
            insert_item(
                &m,
                &Placement::AtLine {
                    path: p.clone(),
                    line,
                    code: None,
                },
                &item(A, "test", vec![]),
            )
            .unwrap_err()
            .message
        };
        assert!(refused(&rs, 3).contains("line 3 of t.rs is blank"));
        assert!(refused(&rs, 1).contains("line 1 of t.rs is in a comment"));
        assert!(refused(&rs, 5).contains("past the end of t.rs, which has 4 lines"));
        assert!(refused(&md, 3).contains("in a Markdown file put it `before` or `after`"));
        assert_eq!(
            std::fs::read_to_string(&rs).unwrap(),
            "// A helper.\nfn a() {}\n\nfn b() {}\n"
        );
    }

    /// <tyr-item id="2e3e4052-f629-4f7e-bada-1197d8a8dd95" type="unittest">
    /// Append a Python item and assign ids to items without one.
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
    /// <tyr-link type="verifies" target="e98d3af7-a9b1-432d-8ef4-ae8f82f6c7fe"></tyr-link>
    /// </tyr-item>
    #[test]
    fn append_python_and_assign_ids() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("sub/t.py");
        insert_item(
            &m,
            &Placement::Append(p.clone()),
            &NewItem {
                attr_fields: vec![],
                node_fields: vec![],
                ..item(A, "test", vec![("verifies".into(), B.into())])
            },
        )
        .unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            t,
            format!(
                "# <tyr-item id=\"{A}\" type=\"test\">\n# Title\n#\n# Text.\n# <tyr-link type=\"verifies\" target=\"{B}\"/>\n# </tyr-item>\n"
            )
        );
        std::fs::write(&p, "# <tyr-item type=\"test\">\n# x\n# </tyr-item>\n").unwrap();
        let ids = assign_ids(&m, &p).unwrap();
        assert_eq!(ids.len(), 1);
        assert!(std::fs::read_to_string(&p).unwrap().contains(&ids[0]));
    }

    /// <tyr-item id="24b1c883-b8ef-4cd1-bdf0-5fc33e3d86af" type="unittest">
    /// Missing ids are given in one pass: each item without an id gets its own, in the
    /// order of the file, with the rest of the file (CRLF included) as it was, a blank id
    /// written over where it stands; and writing
    /// the ids into 16 times as many items copies less than 64 times as much (quadratic:
    /// 256), not the rest of the file per item.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn assign_ids_in_one_pass() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("r.md");
        let item = |n: usize| {
            format!(
                "```xml tyr\r\n<tyr-item type=\"req\">\r\n```\r\n\r\nItem {n}.\r\n\r\n```xml tyr\r\n</tyr-item>\r\n```\r\n\r\n"
            )
        };
        let text = format!(
            "{}```xml tyr\r\n<tyr-item id=\"{A}\" type=\"req\">\r\n</tyr-item>\r\n```\r\n{}",
            item(0),
            item(1)
        );
        std::fs::write(&p, &text).unwrap();
        let ids = assign_ids(&m, &p).unwrap();
        assert_eq!(ids.len(), 2);
        let mut expected = text.clone();
        for id in ids.iter().rev() {
            let at = expected.rfind("<tyr-item type").unwrap() + "<tyr-item".len();
            expected.insert_str(at, &format!(" id=\"{id}\""));
        }
        assert_eq!(std::fs::read_to_string(&p).unwrap(), expected);
        assert!(assign_ids(&m, &p).unwrap().is_empty());

        // A blank one, wherever it stands in the tag, is written over.
        for tag in [
            "<tyr-item id=\"\" type=\"req\">",
            "<tyr-item type=\"req\" id='  '>",
            "<tyr-item type=\"req\"\r\n  id=\"\t\"\r\n  key=\"R\">",
        ] {
            let written = text.replace("<tyr-item type=\"req\">", tag);
            std::fs::write(&p, &written).unwrap();
            let ids = assign_ids(&m, &p).unwrap();
            let blank = ["id=\"\"", "id='  '", "id=\"\t\""];
            let blank = blank.iter().find(|b| tag.contains(*b)).unwrap();
            let want = (ids.iter()).fold(written.clone(), |t, id| {
                t.replacen(blank, &format!("id=\"{id}\""), 1)
            });
            assert_eq!(ids.len(), 2);
            assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
            assert!(assign_ids(&m, &p).unwrap().is_empty());
        }

        // The rest of the text copied per item would be quadratic.
        let [small, large] = [1000, 16000].map(|n| (0..n).map(item).collect::<String>());
        let write = |text: &str| {
            let tags = text.match_indices("<tyr-item");
            let mut places: Vec<_> = (tags.map(|(o, t)| o + t.len()).map(|o| o..o)).collect();
            let (out, ids) = with_ids(text, &mut places);
            assert_eq!(ids.len(), places.len());
            assert_eq!(
                out.len(),
                text.len() + ids.len() * " id=\"\"".len() + 36 * ids.len()
            );
        };
        let g = crate::growth::growth(1000, || write(&small), || write(&large));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }

    /// <tyr-item id="6ba79d64-7aca-463e-94e6-5cfa407b5c97" type="unittest">
    /// A link is added to an item whose close tag shares a line with text.
    /// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
    /// </tyr-item>
    #[test]
    fn inline_close_tag() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("r.md");
        std::fs::write(
            &p,
            format!("<tyr-item id=\"{A}\" type=\"req\">Text</tyr-item>\n"),
        )
        .unwrap();
        add_link(&m, &p, A, "refines", B).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            t,
            format!(
                "<tyr-item id=\"{A}\" type=\"req\">Text\n<tyr-link type=\"refines\" target=\"{B}\"/>\n</tyr-item>\n"
            )
        );
    }

    /// <tyr-item id="1a9256bc-5f87-4cee-b817-5db7288c8c87" type="unittest">
    /// Edits to paths outside the project root are refused.
    /// <tyr-link type="verifies" target="af3051e2-63e0-491a-9aac-09e01caaa7e9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn paths_outside_root_are_refused() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        assert!(project_path(&m, d.path(), Path::new("../x.md")).is_err());
        assert!(project_path(&m, d.path(), Path::new("a/../../x.md")).is_err());
        assert!(project_path(&m, d.path(), Path::new("a/./b.md")).is_ok());
    }

    /// <tyr-item id="0cd740e3-b2de-41ec-b68b-60af52c108c1" type="unittest">
    /// Without a model setting, new items take the comment style of the items in the file:
    /// the last one when appending, the anchor when inserting after one. A block comment that
    /// stays open after the anchor is continued; markers and stars are not part of the text.
    /// <tyr-link type="verifies" target="77f37c01-2445-45ce-874b-d3bd59ce5253"></tyr-link>
    /// </tyr-item>
    #[test]
    fn comment_style_detected_from_the_file() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let path = d.path().join("t.rs");
        let one = |id: &str| NewItem {
            body: "One".into(),
            attr_fields: vec![],
            node_fields: vec![],
            ..item(id, "test", vec![])
        };
        let text = |d: &Path| std::fs::read_to_string(d.join("t.rs")).unwrap();
        let data = |id: &str| {
            let doc = Doc::load(&m, &path).unwrap();
            let i = doc.parsed.items.iter().position(|it| it.id == id).unwrap();
            doc.parsed.items[i].data.clone()
        };

        // Doc comments: the appended item uses `///` too.
        std::fs::write(
            &path,
            "/// <tyr-item id=\"x\" type=\"test\">\n/// X\n/// </tyr-item>\nfn x() {}\n",
        )
        .unwrap();
        insert_item(&m, &Placement::Append(path.clone()), &one(A)).unwrap();
        assert!(
            text(d.path()).ends_with(&format!(
                "\n/// <tyr-item id=\"{A}\" type=\"test\">\n/// One\n/// </tyr-item>\n"
            )),
            "{}",
            text(d.path())
        );
        assert_eq!(data(A), "One");

        // A star block that stays open after the anchor is continued.
        std::fs::write(&path, "/**\n * <tyr-item id=\"x\" type=\"test\">\n * X\n * </tyr-item>\n * More.\n */\nfn x() {}\n").unwrap();
        let (_, line) = insert_item(
            &m,
            &Placement::After {
                path: path.clone(),
                id: "x".into(),
            },
            &one(B),
        )
        .unwrap();
        let t = text(d.path());
        assert_eq!(
            t.lines().nth(line - 1).unwrap(),
            format!(" * <tyr-item id=\"{B}\" type=\"test\">"),
            "{t}"
        );
        assert!(t.contains(" * </tyr-item>\n *\n * <tyr-item"), "{t}");
        assert_eq!(data(B), "One");

        // A block that closes after the anchor: the new item gets a block of its own.
        std::fs::write(
            &path,
            "/* <tyr-item id=\"x\" type=\"test\">\n   X\n   </tyr-item> */\nfn x() {}\n",
        )
        .unwrap();
        let (_, line) = insert_item(
            &m,
            &Placement::After {
                path: path.clone(),
                id: "x".into(),
            },
            &one(C),
        )
        .unwrap();
        let t = text(d.path());
        assert_eq!(t.lines().nth(line - 2).unwrap(), "/*", "{t}");
        assert!(t.contains(" * </tyr-item>\n */\nfn x"), "{t}");
        assert_eq!(data(C), "One");

        // Nothing in the file: the primary style, `//`.
        std::fs::write(&path, "fn x() {}\n").unwrap();
        insert_item(&m, &Placement::Append(path.clone()), &one(A)).unwrap();
        assert!(
            text(d.path()).contains(&format!("\n// <tyr-item id=\"{A}\"")),
            "{}",
            text(d.path())
        );
    }

    /// <tyr-item id="16e23514-55f1-479f-bc9c-4ce580d52df7" type="unittest">
    /// Attributes tyr does not know survive every edit: tag-style conversion both ways,
    /// adding and removing other links, in Markdown and in code comments.
    /// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unknown_attributes_are_kept() {
        let d = tempfile::tempdir().unwrap();
        let (visible, hidden) = (model(d.path()), hidden_model(d.path()));
        let kept = format!("<tyr-link type=\"refines\" target=\"{B}\" reviewed=\"sha256:ab\"/>");
        let p = d.path().join("reqs.md");
        std::fs::write(
            &p,
            format!("<tyr-item id=\"{A}\" type=\"req\" origin=\"x\">\n\nText\n\n{kept}\n<tyr-link type=\"refines\" target=\"{C}\"/>\n\n</tyr-item>\n"),
        )
        .unwrap();
        let has = |p: &Path| {
            let t = std::fs::read_to_string(p).unwrap();
            assert!(t.contains(&kept) && t.contains("origin=\"x\""), "{t}");
        };
        convert_tags(&visible, &p).unwrap();
        has(&p);
        remove_link(&visible, &p, A, None, C).unwrap();
        has(&p);
        add_link(&visible, &p, A, "verifies", C).unwrap();
        has(&p);
        convert_tags(&hidden, &p).unwrap();
        has(&p);

        let r = d.path().join("t.rs");
        std::fs::write(
            &r,
            format!("// <tyr-item id=\"{A}\" type=\"test\" origin=\"x\">\n// Text\n// {kept}\n// <tyr-link type=\"refines\" target=\"{C}\"/>\n// </tyr-item>\n"),
        )
        .unwrap();
        remove_link(&visible, &r, A, None, C).unwrap();
        has(&r);
        add_link(&visible, &r, A, "verifies", C).unwrap();
        has(&r);
    }

    /// <tyr-item id="67701a5c-983e-450d-9d92-00bd717ae479" type="unittest">
    /// What a move compares of the items it does not move sees each part of a neighbour
    /// change: a field's or a link's value, an attribute tyr does not know, the text.
    /// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_move_sees_every_part_of_a_neighbour() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let text = format!(
            "<tyr-item id=\"{A}\" type=\"req\" origin=\"x\">\n\nText.\n\n<tyr-field name=\"key\" x-by=\"tool\">K-1</tyr-field>\n<tyr-link type=\"refines\" target=\"{B}\" x-seen=\"1\"/>\n\n</tyr-item>\n"
        );
        let held = |t: &str| {
            let doc = Doc::from_text(&m, &d.path().join("r.md"), t.to_string()).unwrap();
            moving::contents(&doc, None)
        };
        let was = held(&text);
        assert_eq!(held(&format!("Above.\n\n{text}")), was);
        for (from, to) in [
            ("origin=\"x\"", "origin=\"y\""),
            ("Text.", "Test."),
            ("K-1", "K-2"),
            ("tool", "hand"),
            (" x-by=\"tool\"", ""),
            ("x-seen=\"1\"", "x-seen=\"2\""),
            (B, C),
        ] {
            assert_ne!(held(&text.replace(from, to)), was, "{from}");
        }
    }

    /// <tyr-item id="774846a4-c652-4ccc-8997-d6eb43b7c0f8" type="unittest">
    /// Marking an item obsolete adds the attribute to its open tag (visible Markdown tags,
    /// plain tags and code comments), changes nothing when repeated, keeps other attributes
    /// and links, and undoing removes it again.
    /// <tyr-link type="verifies" target="d13da0f9-f315-45e6-a2a5-2762294f361f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn obsolete_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let link = format!("<tyr-link type=\"refines\" target=\"{B}\" reviewed=\"x\"/>");
        let files = [
            (
                "v.md",
                format!(
                    "`<tyr-item id=\"{A}\" type=\"req\" origin=\"x\">`\n\nText\n\n`{link}`\n\n`</tyr-item>`\n"
                ),
            ),
            (
                "p.md",
                format!(
                    "<tyr-item id=\"{A}\" type=\"req\" origin='x'>\n\nText\n\n{link}\n\n</tyr-item>\n"
                ),
            ),
            (
                "t.rs",
                format!(
                    "/// <tyr-item id=\"{A}\" type=\"test\" origin=\"x\">\r\n/// Text\r\n/// {link}\r\n/// </tyr-item>\r\nfn f() {{}}\r\n"
                ),
            ),
        ];
        for (name, text) in files {
            let p = d.path().join(name);
            std::fs::write(&p, &text).unwrap();
            assert!(set_obsolete(&m, &p, A, true).unwrap(), "{name}");
            let t = std::fs::read_to_string(&p).unwrap();
            assert!(t.contains(" obsolete=\"true\">"), "{t}");
            assert!(t.contains(&link) && t.contains("origin="), "{t}");
            let scanned = scan_text(&m, &p, name, &t).unwrap();
            assert!(scanned.items[0].obsolete, "{t}");
            assert!(!set_obsolete(&m, &p, A, true).unwrap(), "{name}");
            assert!(set_obsolete(&m, &p, A, false).unwrap(), "{name}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text, "{name}");
            assert!(!set_obsolete(&m, &p, A, false).unwrap(), "{name}");
        }
        // An explicit false is replaced, not duplicated.
        let p = d.path().join("f.md");
        std::fs::write(
            &p,
            format!("<tyr-item id=\"{A}\" type=\"req\" obsolete=\"false\">\nText\n</tyr-item>\n"),
        )
        .unwrap();
        set_obsolete(&m, &p, A, true).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(t.matches("obsolete=").count(), 1, "{t}");
    }

    /// <tyr-item id="209ac6a0-f637-4cc5-803b-43ebc1a44362" type="unittest">
    /// A self-closing tag is written paired with its name (a `/>` on a line of its own
    /// keeps its line); in documentation comments the tags in the part an edit changed are
    /// paired and the user's kept, by place even when another tag reads the same; lists and
    /// tables too; other comments and formats without documentation comments are left
    /// alone; `pair_tags` pairs them all.
    /// <tyr-link type="verifies" target="574e53ed-e40e-4856-9f02-9eca58442892"></tyr-link>
    /// </tyr-item>
    #[test]
    fn self_closing_tags_paired_in_documentation_comments() {
        assert_eq!(
            paired_tag("<tyr-link a=\"1\" />").as_deref(),
            Some("<tyr-link a=\"1\"></tyr-link>")
        );
        assert_eq!(
            paired_tag("<tyr-query q='x'/>").as_deref(),
            Some("<tyr-query q='x'></tyr-query>")
        );
        // A `/>` on a line of its own keeps its line.
        assert_eq!(
            paired_tag("<tyr-link a=\"1\"\n///   />").as_deref(),
            Some("<tyr-link a=\"1\"\n///   ></tyr-link>")
        );
        assert_eq!(tag_name("<tyr-table columns=\"key\"/>"), "tyr-table");

        let rust = crate::formats::Registry::builtin().get("rust").unwrap();
        let styles = rust.comment_styles();
        let pair = |old: Option<&str>, new: &str| {
            paired_in_doc_comments(&*rust, &styles, old, new).unwrap()
        };
        let old = "/// <tyr-item id=\"a\" type=\"t\">\n/// <tyr-link type=\"x\" target=\"b\"/>\n/// </tyr-item>\n";
        let added = "/// <tyr-link type=\"x\" target=\"c\"/>\n";
        let new = old.replace("/// </tyr-item>", &format!("{}/// </tyr-item>", added));
        assert_eq!(
            pair(Some(old), &new),
            (
                old.replace(
                    "/// </tyr-item>",
                    "/// <tyr-link type=\"x\" target=\"c\"></tyr-link>\n/// </tyr-item>"
                ),
                1
            )
        );
        let (all, n) = pair(None, &new);
        assert_eq!((all.matches("></tyr-link>").count(), n), (2, 2), "{all}");
        // A tag written the same as the user's elsewhere: the new one is paired, the
        // user's kept, by place, not by text.
        let twin = format!("{old}{}", old.replace("id=\"a\"", "id=\"z\""));
        let grown = twin.replacen(
            "/// </tyr-item>",
            "/// <tyr-link type=\"x\" target=\"b\"/>\n/// </tyr-item>",
            1,
        );
        let (out, n) = pair(Some(&twin), &grown);
        assert_eq!(n, 1);
        assert!(
            out.ends_with(old.replace("id=\"a\"", "id=\"z\"").as_str()),
            "{out}"
        );
        // Lists and tables too.
        let table = "/// <tyr-item id=\"a\" type=\"t\">\n/// <tyr-table columns=\"key\"/>\n/// </tyr-item>\n";
        assert_eq!(
            pair(None, table).0,
            table.replace("\"key\"/>", "\"key\"></tyr-table>")
        );
        let plain = new.replace("///", "//");
        assert_eq!(pair(None, &plain), (plain.clone(), 0));
        let py = crate::formats::Registry::builtin().get("py").unwrap();
        let hashes = new.replace("///", "#");
        assert_eq!(
            paired_in_doc_comments(&*py, &py.comment_styles(), None, &hashes).unwrap(),
            (hashes.clone(), 0)
        );

        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("t.rs");
        std::fs::write(
            &p,
            format!(
                "{}fn f() {{}}\n",
                new.replace("id=\"a\"", &format!("id=\"{A}\""))
            ),
        )
        .unwrap();
        assert_eq!(pair_tags(&m, &p).unwrap(), 2);
        assert_eq!(pair_tags(&m, &p).unwrap(), 0);
    }

    /// <tyr-item id="70ea50fb-2096-45fa-8889-c879dc18cbc3" type="unittest">
    /// Marking links reviewed adds the attribute after the link's last attribute, replaces
    /// one that is there, keeps every other byte (other attributes, closing tags, CRLF), and
    /// changes nothing when the value is already written.
    /// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_marked_reviewed() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let fp = "sha256:0123456789abcdef";
        let p = d.path().join("v.md");
        let text = format!(
            "`<tyr-item id=\"{A}\" type=\"req\">`\n\nText\n\n\
             `<tyr-link type=\"refines\" target=\"{B}\" note='x'/>`\n\
             `<tyr-link type=\"verifies\" target=\"{C}\" reviewed=\"sha256:00000000\"></tyr-link>`\n\n\
             `</tyr-item>`\n"
        );
        std::fs::write(&p, &text).unwrap();
        let values = [(0, fp.to_string()), (1, fp.to_string())];
        assert_eq!(set_links_reviewed(&m, &p, A, &values).unwrap(), 2);
        let t = std::fs::read_to_string(&p).unwrap();
        let want = text
            .replace("note='x'", &format!("note='x' reviewed=\"{fp}\""))
            .replace("sha256:00000000", fp);
        assert_eq!(t, want);
        assert_eq!(set_links_reviewed(&m, &p, A, &values).unwrap(), 0);

        // In a code comment with CRLF line endings, only the link named changes.
        let p = d.path().join("t.rs");
        let link = format!("<tyr-link type=\"verifies\" target=\"{B}\"/>");
        let text = format!(
            "/// <tyr-item id=\"{A}\" type=\"test\">\r\n/// Text\r\n/// {link}\r\n/// {link}\r\n/// </tyr-item>\r\nfn f() {{}}\r\n"
        );
        std::fs::write(&p, &text).unwrap();
        assert_eq!(
            set_links_reviewed(&m, &p, A, &[(1, fp.to_string())]).unwrap(),
            1
        );
        let t = std::fs::read_to_string(&p).unwrap();
        // The rewritten link is paired (a documentation comment); the other keeps its bytes.
        let reviewed =
            format!("<tyr-link type=\"verifies\" target=\"{B}\" reviewed=\"{fp}\"></tyr-link>");
        assert_eq!(
            t,
            format!(
                "/// <tyr-item id=\"{A}\" type=\"test\">\r\n/// Text\r\n/// {link}\r\n/// {reviewed}\r\n/// </tyr-item>\r\nfn f() {{}}\r\n"
            )
        );
        assert!(set_links_reviewed(&m, &p, A, &[(5, fp.to_string())]).is_err());
    }

    /// <tyr-item id="316fb613-290d-4446-af38-5f40790506a2" type="unittest">
    /// In `xml tyr` blocks: links go into the block of the close tag, a block left empty by
    /// a removed link goes with its fences, and the result reads back the same.
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"></tyr-link>
    /// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fenced_links_and_block_removal() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("reqs.md");
        let start = format!(
            r#"```xml tyr
<tyr-item id="{A}" type="req">
```

Text

```xml tyr
<tyr-link type="refines" target="{B}" fp="k1"/>
```

More text

```xml tyr
</tyr-item>
```
"#
        );
        std::fs::write(&p, &start).unwrap();
        add_link(&m, &p, A, "refines", C).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.ends_with(&format!(
                "More text\n\n```xml tyr\n<tyr-link type=\"refines\" target=\"{C}\"/>\n</tyr-item>\n```\n"
            )),
            "{t}"
        );
        // The block holding only B's link goes, fences and all, with one blank line left.
        assert_eq!(remove_link(&m, &p, A, None, B).unwrap(), vec!["refines"]);
        let t = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            t,
            format!(
                "```xml tyr\n<tyr-item id=\"{A}\" type=\"req\">\n```\n\nText\n\nMore text\n\n```xml tyr\n<tyr-link type=\"refines\" target=\"{C}\"/>\n</tyr-item>\n```\n"
            )
        );
        // A block that keeps other tags only loses the link's line.
        remove_link(&m, &p, A, None, C).unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        assert!(
            t.ends_with("More text\n\n```xml tyr\n</tyr-item>\n```\n"),
            "{t}"
        );
    }

    /// <tyr-item id="c712bd50-8eaa-402c-95ed-68761cf2de40" type="unittest">
    /// A new item goes after the closing block of a fenced item, and `obsolete` is set on a
    /// fenced open tag in place.
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"></tyr-link>
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fenced_insert_after_and_obsolete() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = d.path().join("reqs.md");
        std::fs::write(&p, "# Reqs\n").unwrap();
        insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
        std::fs::write(
            &p,
            format!("{}\nTrailing text.\n", std::fs::read_to_string(&p).unwrap()),
        )
        .unwrap();
        let (_, line) = insert_item(
            &m,
            &Placement::After {
                path: p.clone(),
                id: A.into(),
            },
            &item(B, "req", vec![]),
        )
        .unwrap();
        let t = std::fs::read_to_string(&p).unwrap();
        let close_a = "REQ-A-1</tyr-field>\n</tyr-item>\n```\n\n```xml tyr\n";
        assert!(t.contains(&format!("{close_a}<tyr-item id=\"{B}\"")), "{t}");
        assert!(t.ends_with("</tyr-item>\n```\n\nTrailing text.\n"), "{t}");
        // The line given back is the new open tag's.
        assert!(
            t.lines()
                .nth(line - 1)
                .unwrap()
                .starts_with(&format!("<tyr-item id=\"{B}\""))
        );
        assert!(set_obsolete(&m, &p, B, true).unwrap());
        let t2 = std::fs::read_to_string(&p).unwrap();
        assert!(
            t2.contains(&format!(
                "```xml tyr\n<tyr-item id=\"{B}\" type=\"req\" asil=\"B\" obsolete=\"true\">\n```"
            )),
            "{t2}"
        );
    }

    /// <tyr-item id="06439fca-7604-46df-af26-101c86a56056" type="unittest">
    /// Items indented by up to three spaces, or in a list whose content starts there, get tag
    /// blocks; one with four or a tab, where no block is read, keeps its tags, beside items
    /// that are rewritten in the same file. Hidden tags are written at any indentation.
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_block_only_where_it_is_read() {
        let d = tempfile::tempdir().unwrap();
        let (fenced, hidden) = (model(d.path()), hidden_model(d.path()));
        let p = d.path().join("reqs.md");
        let item = |id: &str, first: &str, indent: &str| {
            format!(
                "{first}<tyr-item id=\"{id}\" type=\"req\">\n{indent}One.\n\n{indent}<tyr-link type=\"refines\" target=\"{A}\"/>\n{indent}</tyr-item>\n\n"
            )
        };
        let style = |m: &Model| {
            let doc = Doc::load(m, &p).unwrap();
            let views = doc.views();
            let raw = &doc.parsed.raw;
            (raw.iter().map(|r| r.written_style(&doc.text, &views))).collect::<Vec<_>>()
        };
        for (first, indent, fits) in [
            ("", "", true),
            ("   ", "   ", true),
            ("- ", "  ", true),
            ("1. ", "   ", true),
            ("    ", "    ", false),
            ("\t", "\t", false),
            (" \t", " \t", false),
            ("1.  ", "    ", false),
            // The open tag would fit, the others not.
            ("", "    ", false),
        ] {
            for beside in [false, true] {
                let one = item(B, first, indent);
                let other = if beside {
                    item(C, "", "")
                } else {
                    String::new()
                };
                std::fs::write(&p, format!("{one}{other}")).unwrap();
                let n = convert_tags(&fenced, &p).unwrap().items;
                assert_eq!(n, usize::from(fits) + usize::from(beside), "{first:?}");
                let now = std::fs::read_to_string(&p).unwrap();
                assert_eq!(now.starts_with(&one), !fits, "{first:?}: {now}");
                let want = |f| [WrittenStyle::Hidden, WrittenStyle::Fenced][usize::from(f)];
                assert_eq!(style(&fenced)[0], want(fits), "{first:?}");
                assert_eq!(convert_tags(&fenced, &p).unwrap().items, 0);
                // Back: whatever is in a block is moved out of it.
                convert_tags(&hidden, &p).unwrap();
                assert!(style(&hidden).iter().all(|s| *s == WrittenStyle::Hidden));
            }
        }
        // A line of a value that stands less far in than the block would: moved, it would be
        // another value.
        for (second, n) in [("two", 0), ("  two", 1)] {
            let t = format!(
                "- <tyr-item id=\"{B}\" type=\"req\" key=\"one\n{second}\">\n  Text.\n\n  </tyr-item>\n\n{}",
                item(C, "", "")
            );
            std::fs::write(&p, &t).unwrap();
            assert_eq!(convert_tags(&fenced, &p).unwrap().items, n + 1, "{second}");
        }
        // A new item after one that far in, in the same list, is written without blocks too.
        for (indent, fits) in [("   ", true), ("    ", false), ("\t", false)] {
            std::fs::write(&p, item(B, indent, indent)).unwrap();
            let after = Placement::After {
                path: p.clone(),
                id: B.into(),
            };
            insert_item(&fenced, &after, &wide_item(C)).unwrap();
            let now = std::fs::read_to_string(&p).unwrap();
            assert_eq!(now.contains("```"), fits, "{now}");
            let doc = Doc::load(&fenced, &p).unwrap();
            assert!(!doc.item(C).unwrap().data.contains("```"), "{now}");
        }
        // One that cannot be rewritten, in a block with one that can: neither loses its block.
        let shared = format!(
            "```xml tyr\n<tyr-item id=\"{B}\" type=\"req\">\n```\nOne.\n    <tyr-link type=\"refines\" target=\"{A}\"/>\n\n```xml tyr\n</tyr-item>\n<tyr-item id=\"{C}\" type=\"req\">\n```\n\nTwo.\n\n</tyr-item>\n"
        );
        std::fs::write(&p, &shared).unwrap();
        assert_eq!(convert_tags(&fenced, &p).unwrap().items, 1);
        let now = std::fs::read_to_string(&p).unwrap();
        assert_eq!(style(&fenced), [WrittenStyle::Mixed, WrittenStyle::Fenced]);
        assert!(now.contains("```xml tyr\n</tyr-item>\n"), "{now}");
        assert!(now.contains("One.\n    <tyr-link"), "{now}");
    }

    /// <tyr-item id="f11ef1a7-e678-4b36-bf98-fcae368c0e11" type="unittest">
    /// `convert_tags` rewrites code-span and mixed items as `xml tyr` blocks, one per run of
    /// adjacent tags, keeping unknown attributes, and back to plain tags.
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"></tyr-link>
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
    /// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn convert_spans_and_mixed_to_fenced() {
        let d = tempfile::tempdir().unwrap();
        let (fenced, hidden) = (model(d.path()), hidden_model(d.path()));
        let p = d.path().join("reqs.md");
        // A: code spans. B: a block, a plain link and a code-span close tag.
        let old = format!(
            r#"`<tyr-item id="{A}" type="req" x-note="keep">`

A text.

`<tyr-link type="refines" target="{C}" fp="k1"/>`

`</tyr-item>`

```xml tyr
<tyr-item id="{B}" type="req">
```

B text.

<tyr-link type="refines" target="{A}"/>

`</tyr-item>`
"#
        );
        std::fs::write(&p, &old).unwrap();
        assert_eq!(convert_tags(&fenced, &p).unwrap().items, 2);
        let want = format!(
            r#"```xml tyr
<tyr-item id="{A}" type="req" x-note="keep">
```

A text.

```xml tyr
<tyr-link type="refines" target="{C}" fp="k1"/>
</tyr-item>
```

```xml tyr
<tyr-item id="{B}" type="req">
```

B text.

```xml tyr
<tyr-link type="refines" target="{A}"/>
</tyr-item>
```
"#
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
        assert_eq!(convert_tags(&hidden, &p).unwrap().items, 2);
        let plain = std::fs::read_to_string(&p).unwrap();
        assert!(!plain.contains('`'), "{plain}");
        assert!(plain.contains(r#"fp="k1"/>"#) && plain.contains(r#"x-note="keep">"#));
        assert_eq!(convert_tags(&fenced, &p).unwrap().items, 2);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
    }

    /// <tyr-item id="abf55a13-82d0-4028-860b-52fe59b1a58c" type="unittest">
    /// `convert_tags` rewrites the document's `<tyr-doc>` too: a block of its own, or one
    /// with the item's tags it was next to, and back to plain, keeping its attributes and
    /// the file's CRLF line ends; it reports the document's tag apart from the items.
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn convert_doc_tag() {
        let d = tempfile::tempdir().unwrap();
        let (fenced, hidden) = (model(d.path()), hidden_model(d.path()));
        let p = d.path().join("reqs.md");
        // Alone, below a heading.
        let plain = "# T\r\n\r\n<tyr-doc tyr-layout=\"x\"/>\r\n\r\nText.\r\n";
        std::fs::write(&p, plain).unwrap();
        let r = convert_tags(&fenced, &p).unwrap();
        assert_eq!((r.items, r.doc), (0, true));
        let want = "# T\r\n\r\n```xml tyr\r\n<tyr-doc tyr-layout=\"x\"/>\r\n```\r\n\r\nText.\r\n";
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
        assert_eq!(convert_tags(&fenced, &p).unwrap(), Restyled::default());
        assert!(convert_tags(&hidden, &p).unwrap().doc);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), plain);
        // In one block with an item's opening tag: plain, and back to that one block.
        let shared = format!(
            "```xml tyr\n<tyr-doc owner=\"x\"/>\n<tyr-item id=\"{A}\" type=\"req\">\n```\n\nA text.\n\n```xml tyr\n</tyr-item>\n```\n"
        );
        std::fs::write(&p, &shared).unwrap();
        let r = convert_tags(&hidden, &p).unwrap();
        assert_eq!((r.items, r.doc), (1, true));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(!text.contains("```"), "{text}");
        convert_tags(&fenced, &p).unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), shared);
    }

    fn wide_item(id: &str) -> NewItem<'_> {
        NewItem {
            id: id.into(),
            item_type: "req",
            body: "Title".into(),
            attr_fields: vec![
                ("status".into(), "approved".into()),
                ("asil".into(), "D".into()),
                ("owner".into(), "someone".into()),
            ],
            node_fields: vec![],
            links: vec![],
        }
    }

    /// <tyr-item id="9a90c5d7-25d7-476a-a730-d4dbeb3fd2fc" type="unittest">
    /// `item_lines` wraps an opening tag longer than the room it has, keeps one that fits on
    /// one line, and keeps one with only id and type on one line whatever its length.
    /// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
    /// </tyr-item>
    #[test]
    fn item_lines_wrap_the_opening_tag() {
        let md = Layout {
            markdown: true,
            comment: None,
        };
        let lines = item_lines(&md, TagStyle::Fenced, &wide_item(A), Some(60));
        assert_eq!(
            lines[..6],
            [
                "```xml tyr".to_string(),
                format!("<tyr-item id=\"{A}\" type=\"req\""),
                "  status=\"approved\"".into(),
                "  asil=\"D\"".into(),
                "  owner=\"someone\">".into(),
                "```".into(),
            ]
        );
        let one = item_lines(&md, TagStyle::Hidden, &wide_item(A), Some(200));
        assert!(one[0].ends_with("owner=\"someone\">"), "{one:?}");
        assert!(item_lines(&md, TagStyle::Hidden, &wide_item(A), None)[0].ends_with('>'));
        let bare = NewItem {
            attr_fields: vec![],
            ..wide_item(A)
        };
        assert_eq!(
            item_lines(&md, TagStyle::Hidden, &bare, Some(40))[0],
            format!("<tyr-item id=\"{A}\" type=\"req\">")
        );
        // In a comment, the line prefix comes off the room: `// ` leaves 77 of 80.
        let style = CommentStyle::Line {
            marker: "//".into(),
        };
        let (text, _) = comment_block(
            &item_lines(
                &md,
                TagStyle::Hidden,
                &wide_item(A),
                avail(Some(80), "", Some(&style)),
            ),
            "",
            Some(&style),
            "\n",
        );
        assert!(
            text.starts_with(&format!(
                "// <tyr-item id=\"{A}\" type=\"req\"\n//   status=\"approved\"\n"
            )),
            "{text}"
        );
        assert!(text.lines().all(|l| l.chars().count() <= 80), "{text}");
    }

    fn width_model(dir: &Path, extra: &str) -> Model {
        let yaml = format!(
            "files:\n  - {{name: markdown, line_width: 80{extra}}}\n  - {{name: rust, line_width: 80}}\n{MODEL}"
        );
        Model::from_str(&yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// <tyr-item id="e76942c1-a794-4890-a64f-266abdbc3807" type="unittest">
    /// `obsolete` goes on a line of its own in a wrapped tag, wraps a one-line tag it makes
    /// too long, and undoing it gives back the file byte for byte; in Markdown and in `//`.
    /// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
    /// </tyr-item>
    #[test]
    fn obsolete_keeps_the_wrapped_layout() {
        let d = tempfile::tempdir().unwrap();
        let m = width_model(d.path(), "");
        for (file, short) in [("reqs.md", false), ("t.rs", false), ("reqs.md", true)] {
            let p = d.path().join(file);
            std::fs::write(&p, "").unwrap();
            let it = if short {
                NewItem {
                    attr_fields: vec![("asil".into(), "D".into())],
                    ..wide_item(B)
                }
            } else {
                wide_item(A)
            };
            let id = it.id.clone();
            insert_item(&m, &Placement::Append(p.clone()), &it).unwrap();
            let before = std::fs::read_to_string(&p).unwrap();
            assert!(set_obsolete(&m, &p, &id, true).unwrap());
            let t = std::fs::read_to_string(&p).unwrap();
            let marked = if file == "t.rs" {
                "\n//   obsolete=\"true\">"
            } else {
                "\n  obsolete=\"true\">"
            };
            assert!(t.contains(marked), "{file} {short}: {t}");
            assert!(t.lines().all(|l| l.chars().count() <= 80), "{t}");
            assert!(set_obsolete(&m, &p, &id, false).unwrap());
            assert_eq!(
                std::fs::read_to_string(&p).unwrap(),
                before,
                "{file} {short}"
            );
        }
    }

    /// <tyr-item id="164f2043-0acc-43c8-87c8-2de69f9ce6c2" type="unittest">
    /// With a line width, a field set and `obsolete` lay the open tag out from the parse
    /// that checks the text: after loading the file they parse it once when the layout
    /// stays, and twice when the tag is wrapped or put back on one line, which is written
    /// as laid out.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_tag_is_laid_out_from_its_check() {
        let d = tempfile::tempdir().unwrap();
        let m = width_model(d.path(), "");
        let p = d.path().join("reqs.md");
        std::fs::write(&p, "").unwrap();
        insert_item(&m, &Placement::Append(p.clone()), &wide_item(A)).unwrap();
        let parses = || crate::scan::counted_of(&crate::scan::PARSES, d.path(), "reqs.md");
        // Each step loads the file (a parse), then parses what it writes.
        let steps: [(&dyn Fn() -> bool, usize); 5] = [
            (
                &|| set_field(&m, &p, A, "status", Some("draft"), false).unwrap(),
                2,
            ),
            (&|| set_field(&m, &p, A, "owner", None, false).unwrap(), 2),
            // It fits on one line now.
            (&|| set_field(&m, &p, A, "asil", None, false).unwrap(), 3),
            (&|| set_obsolete(&m, &p, A, true).unwrap(), 3),
            (&|| set_obsolete(&m, &p, A, false).unwrap(), 3),
        ];
        for (n, (step, want)) in steps.iter().enumerate() {
            drop_handed();
            let before = parses();
            assert!(step(), "step {n}");
            assert_eq!(parses() - before, *want, "step {n}");
        }
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(
            text.contains(&format!(
                "<tyr-item id=\"{A}\" type=\"req\" status=\"draft\">"
            )),
            "{text}"
        );
    }

    /// <tyr-item id="ab2950f5-431c-4961-bb34-c8411a4aa95a" type="unittest">
    /// An edit of a file the last edit on the thread wrote takes that edit's parse of it
    /// instead of parsing it again, while the file holds the text it was made of: after
    /// another program rewrote the file, keeping its length, the edit parses the new
    /// text and applies to it.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_edit_takes_the_parse_of_the_last_write() {
        let d = tempfile::tempdir().unwrap();
        let m = width_model(d.path(), "");
        let p = d.path().join("reqs.md");
        std::fs::write(&p, "").unwrap();
        insert_item(&m, &Placement::Append(p.clone()), &wide_item(A)).unwrap();
        let parses = || crate::scan::counted_of(&crate::scan::PARSES, d.path(), "reqs.md");
        let before = parses();
        assert!(set_field(&m, &p, A, "status", Some("draft"), false).unwrap());
        assert_eq!(parses() - before, 1, "only the check");
        let text = std::fs::read_to_string(&p).unwrap();
        let other = text.replace("owner=\"someone\"", "owner=\"anybody\"");
        assert_eq!(other.len(), text.len());
        std::fs::write(&p, &other).unwrap();
        let before = parses();
        assert!(set_field(&m, &p, A, "status", Some("approved"), false).unwrap());
        assert_eq!(parses() - before, 2, "the new text loaded");
        let now = std::fs::read_to_string(&p).unwrap();
        assert_eq!(now, other.replace("\"draft\"", "\"approved\""));
    }

    /// <tyr-item id="9b7d88ec-7877-4f04-b933-086dacf21bf9" type="unittest">
    /// `wrap_long_tags` keeps attributes as written (quotes, unknown ones), and conversion
    /// moves a wrapped tag of a list item between plain and fenced, staying in the item.
    /// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"></tyr-link>
    /// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wrap_long_tags_and_convert_wrapped() {
        let d = tempfile::tempdir().unwrap();
        let (fenced, hidden) = (
            width_model(d.path(), ""),
            width_model(d.path(), ", tags: hidden"),
        );
        let p = d.path().join("reqs.md");
        let long = format!(
            "- <tyr-item id=\"{A}\" type=\"req\" asil='D' x-fp=\"k1\" note=\"a &amp; b\">\n\n  Text.\n\n  </tyr-item>\n"
        );
        std::fs::write(&p, &long).unwrap();
        assert_eq!(wrap_long_tags(&hidden, &p).unwrap(), 1);
        let plain = format!(
            "- <tyr-item id=\"{A}\" type=\"req\"\n    asil='D'\n    x-fp=\"k1\"\n    note=\"a &amp; b\">\n\n  Text.\n\n  </tyr-item>\n"
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap(), plain);
        assert_eq!(wrap_long_tags(&hidden, &p).unwrap(), 0);
        assert_eq!(convert_tags(&fenced, &p).unwrap().items, 1);
        let block = format!(
            "-\n  ```xml tyr\n  <tyr-item id=\"{A}\" type=\"req\"\n    asil='D'\n    x-fp=\"k1\"\n    note=\"a &amp; b\">\n  ```\n\n  Text.\n\n  ```xml tyr\n  </tyr-item>\n  ```\n"
        );
        assert_eq!(std::fs::read_to_string(&p).unwrap(), block);
        assert_eq!(wrap_long_tags(&fenced, &p).unwrap(), 0);
    }

    /// <tyr-item id="f87da57d-071b-4dd5-aa3a-3da1730c2c3c" type="unittest">
    /// Wrapping follows the comment, not the text before the tag: after code it repeats only
    /// the marker, on a `/**` line it continues with ` * `, and indentation is kept; CRLF too.
    /// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
    /// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
    /// </tyr-item>
    #[test]
    fn wrap_after_code_and_on_block_opener() {
        let d = tempfile::tempdir().unwrap();
        let m = width_model(d.path(), "");
        let p = d.path().join("t.rs");
        let attrs = "status=\"approved\" asil=\"D\" owner=\"someone\"";
        let text = format!(
            "let x = 1; // <tyr-item id=\"{A}\" type=\"req\" {attrs}>\n// A\n// </tyr-item>\n\
             \x20   /** <tyr-item id=\"{B}\" type=\"req\" {attrs}>\n     * B\n     * </tyr-item> */\n\
             \x20   /// <tyr-item id=\"{C}\" type=\"req\" {attrs}>\n    /// C\n    /// </tyr-item>\n"
        )
        .replace('\n', "\r\n");
        std::fs::write(&p, &text).unwrap();
        assert_eq!(wrap_long_tags(&m, &p).unwrap(), 3);
        let want = format!(
            "let x = 1; // <tyr-item id=\"{A}\" type=\"req\"\n//   status=\"approved\"\n//   asil=\"D\"\n//   owner=\"someone\">\n// A\n// </tyr-item>\n\
             \x20   /** <tyr-item id=\"{B}\" type=\"req\"\n     *   status=\"approved\"\n     *   asil=\"D\"\n     *   owner=\"someone\">\n     * B\n     * </tyr-item> */\n\
             \x20   /// <tyr-item id=\"{C}\" type=\"req\"\n    ///   status=\"approved\"\n    ///   asil=\"D\"\n    ///   owner=\"someone\">\n    /// C\n    /// </tyr-item>\n"
        )
        .replace('\n', "\r\n");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
        assert_eq!(wrap_long_tags(&m, &p).unwrap(), 0);
    }
}
