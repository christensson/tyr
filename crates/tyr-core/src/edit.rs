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
use crate::parse::{RawItem, escape_attr};
use crate::scan::{FileScan, canonical_id, read_text};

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
    /// Where its block comments open and close, built when first asked for.
    blocks: std::cell::OnceCell<BlockIndex>,
}

/// Where each block comment style's opener and closer occur in a text (every start,
/// overlapping ones too), by style: the comment holding a tag is found by bisection, not by
/// searching all of the text before each tag, which grew with the square of the tags.
#[derive(Clone)]
pub(crate) struct BlockIndex(Vec<(Vec<usize>, Vec<usize>)>);

impl BlockIndex {
    fn new(text: &str, styles: &[CommentStyle]) -> BlockIndex {
        let all = |pat: &str| {
            let mut out = Vec::new();
            let mut from = 0;
            while let Some(p) = text[from..].find(pat) {
                out.push(from + p);
                // The next one may overlap this one (`**` in `***`).
                from += p + pat.chars().next().map_or(1, char::len_utf8);
            }
            out
        };
        BlockIndex(
            styles
                .iter()
                .map(|s| match s {
                    CommentStyle::Block { open, close, .. } if !open.is_empty() => {
                        (all(open), all(close))
                    }
                    _ => (Vec::new(), Vec::new()),
                })
                .collect(),
        )
    }

    /// Where the block comment of style `k` (`open` … `close`) holding `offset` opens: the
    /// last opener ending at or before `offset`, unless a closer lies wholly between.
    fn open_before(&self, k: usize, open: &str, close: &str, offset: usize) -> Option<usize> {
        let (opens, closes) = &self.0[k];
        let at = *opens.get(
            opens
                .partition_point(|&p| p + open.len() <= offset)
                .checked_sub(1)?,
        )?;
        // The closer starting first after the opener also ends first.
        let next = closes.partition_point(|&p| p < at + open.len());
        let closed = closes.get(next).is_some_and(|&c| c + close.len() <= offset);
        (!closed).then_some(at)
    }
}

/// A file's text with its scan view and its format's comment styles: what the line helpers
/// need, for edits (through [`Doc`]) and for `scan_text`, which has no `Doc`.
pub(crate) struct TextLines<'a> {
    pub text: &'a str,
    pub scan: &'a str,
    pub styles: &'a [CommentStyle],
    /// The text's [`BlockIndex`]: its own, or the one a [`Doc`] keeps for all its callers.
    blocks: std::borrow::Cow<'a, std::cell::OnceCell<BlockIndex>>,
}

impl<'a> TextLines<'a> {
    pub(crate) fn new(text: &'a str, scan: &'a str, styles: &'a [CommentStyle]) -> Self {
        TextLines {
            text,
            scan,
            styles,
            blocks: std::borrow::Cow::Owned(std::cell::OnceCell::new()),
        }
    }

    fn blocks(&self) -> &BlockIndex {
        self.blocks
            .get_or_init(|| BlockIndex::new(self.text, self.styles))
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
    /// is the whole prefix of the line, or the block comment opened last before `offset` and
    /// not closed since.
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
        self.styles
            .iter()
            .enumerate()
            .filter_map(|(k, s)| match s {
                CommentStyle::Block { open, close, .. } => self
                    .blocks()
                    .open_before(k, open, close, offset)
                    .map(|at| (at, open.len(), s)),
                CommentStyle::Line { .. } => None,
            })
            // The nearest opener; at the same place the longest (`/**` rather than `/*`).
            .max_by_key(|(at, len, _)| (*at, *len))
            .map(|(_, _, s)| s.clone())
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

impl Doc {
    fn load(model: &Model, path: &Path) -> Result<Doc> {
        let text = read_text(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", path.display()))?;
        Doc::from_text(model, path, text)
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
        let layout = ft.layout();
        let tags = ft.tags;
        let (parsed, views) = match made_before(model, path, &text) {
            Some(parsed) => (parsed, ft.format.views(&text)),
            None => {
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
            blocks: std::cell::OnceCell::new(),
        })
    }

    fn item(&self, id: &str) -> Result<&RawItem> {
        let id = canonical_id(id);
        let idx = self
            .parsed
            .items
            .iter()
            .position(|it| it.id == id)
            .ok_or_else(|| {
                err!(
                    Conflict,
                    "item {id} is no longer in {}",
                    self.path.display()
                )
            })?;
        Ok(&self.parsed.raw[idx])
    }

    /// The comments of a source file, markers included, and its string literals; none in
    /// Markdown.
    fn comments(&self) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
        match self.format.comments() {
            Some(spec) => crate::formats::comment::comment_ranges(spec, &self.text),
            None => (Vec::new(), Vec::new()),
        }
    }

    /// The text, scan view and comment styles, for the line helpers of [`TextLines`].
    fn lines(&self) -> TextLines<'_> {
        TextLines {
            text: &self.text,
            scan: &self.scan_view,
            styles: &self.styles,
            blocks: std::borrow::Cow::Borrowed(&self.blocks),
        }
    }

    fn line_info(&self, offset: usize) -> (usize, usize) {
        self.lines().line_info(offset)
    }

    fn prefix_at(&self, offset: usize) -> String {
        self.lines().prefix_at(offset)
    }

    fn prefix(&self, ls: usize, first: usize) -> String {
        self.lines().prefix(ls, first)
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
        self.text[offset..]
            .find('\n')
            .map(|p| offset + p)
            .unwrap_or(self.text.len())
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
        start..(end + 1).min(self.text.len())
    }

    /// The views of the current text (only `tag_blocks` is filled).
    fn views(&self) -> crate::formats::Views {
        crate::formats::Views {
            scan: String::new(),
            data: String::new(),
            tag_blocks: self.tag_blocks.clone(),
        }
    }

    /// Write `new_text`, with the tags tyr wrote self-closing in documentation comments
    /// written paired (see [`paired_in_doc_comments`]).
    fn save(&self, new_text: &str) -> Result<()> {
        let (out, _) =
            paired_in_doc_comments(&*self.format, &self.styles, Some(&self.text), new_text)
                .ok_or_else(|| unpaired(&self.path))?;
        write_atomic(&self.path, &out)
    }

    /// [`Doc::save`] of `new_text`, which `check` was read from with `model`: its parse
    /// is handed to the read after the write ([`write_checked`]).
    fn save_checked(&self, new_text: &str, model: &Model, check: Doc) -> Result<()> {
        let (out, _) =
            paired_in_doc_comments(&*self.format, &self.styles, Some(&self.text), new_text)
                .ok_or_else(|| unpaired(&self.path))?;
        write_checked(model, &self.path, &out, check)
    }
}

/// Write `text` to `path` ([`write_atomic`]); when `check`, read with `model`, is that
/// text of that path, hand its parse to the read after the write ([`take_handed`]),
/// which then does not parse the file again.
fn write_checked(model: &Model, path: &Path, text: &str, check: Doc) -> Result<()> {
    write_atomic(path, text)?;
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

/// How many handed parses a thread keeps: an edit writes one file, a move two.
const HANDED_LEN: usize = 4;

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
    if start >= new_end {
        return Some((new.to_string(), 0));
    }
    let self_closing = |text: &str| {
        let views = format.views(text);
        let parsed = crate::parse::parse(&views);
        let lines = TextLines::new(text, &views.scan, styles);
        (lines.self_closing_in_doc(&parsed), parsed)
    };
    let (spans, parsed) = self_closing(new);
    let touched = |r: &Range<usize>, end: usize| r.start < end && start < r.end;
    let candidates: Vec<Range<usize>> = spans.into_iter().filter(|r| touched(r, new_end)).collect();
    if candidates.is_empty() {
        return Some((new.to_string(), 0));
    }
    // The user's tags in the old part, by text, counted once.
    let mut kept: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    if let Some(old) = old {
        for r in self_closing(old)
            .0
            .into_iter()
            .filter(|r| touched(r, old_end))
        {
            *kept.entry(&old[r]).or_insert(0) += 1;
        }
    }
    let mut edits = Vec::new();
    for r in candidates {
        let t = &new[r.clone()];
        if let Some(n) = kept.get_mut(t).filter(|n| **n > 0) {
            *n -= 1;
            continue;
        }
        if let Some(p) = paired_tag(t) {
            edits.push((r, p));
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
        write_atomic(path, &out)?;
    }
    Ok(n)
}

pub fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

thread_local! {
    static WRITTEN: std::cell::RefCell<Option<Vec<std::path::PathBuf>>> =
        const { std::cell::RefCell::new(None) };
}

/// Run `f`, and give the files it wrote with [`write_atomic`] or removed with
/// [`remove_file`] on this thread: a server tells its own writes from another program's by
/// them. Only this thread's: an operation writes on the thread it runs on.
pub fn recording_writes<T>(f: impl FnOnce() -> T) -> (T, Vec<std::path::PathBuf>) {
    let outer = WRITTEN.with(|w| w.borrow_mut().replace(Vec::new()));
    let out = f();
    let written = WRITTEN.with(|w| std::mem::replace(&mut *w.borrow_mut(), outer));
    (out, written.unwrap_or_default())
}

/// Note that tyr wrote or removed `path` (see [`recording_writes`] and [`written_since`]).
fn record(path: &Path) {
    WRITTEN.with(|w| {
        if let Some(w) = w.borrow_mut().as_mut() {
            w.push(path.to_path_buf());
        }
    });
    JOURNAL.with(|j| {
        let mut j = j.borrow_mut();
        j.paths.push_back(path.to_path_buf());
        if j.paths.len() > JOURNAL_LEN {
            j.paths.pop_front();
            j.first += 1;
        }
    });
}

/// How many of the last files written on a thread [`written_since`] can give.
const JOURNAL_LEN: usize = 4096;

/// The files tyr wrote or removed on a thread, the newest last: the `JOURNAL_LEN` last.
#[derive(Default)]
struct Journal {
    /// The number of the first path kept: how many were dropped before it.
    first: u64,
    paths: std::collections::VecDeque<std::path::PathBuf>,
}

thread_local! {
    static JOURNAL: std::cell::RefCell<Journal> = std::cell::RefCell::new(Journal::default());
}

/// A point in the files tyr wrote or removed on a thread ([`written_since`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    thread: std::thread::ThreadId,
    at: u64,
}

/// The point after the last file written or removed on this thread so far.
pub fn mark() -> Mark {
    JOURNAL.with(|j| {
        let j = j.borrow();
        Mark {
            thread: std::thread::current().id(),
            at: j.first + j.paths.len() as u64,
        }
    })
}

/// The files written or removed on this thread after `mark` ([`write_atomic`],
/// [`remove_file`]), each once, in the order first written; `None` when `mark` is another
/// thread's, or so old that some of them are no longer kept. What a workspace reads again
/// after a write ([`crate::api::Workspace::refresh_written`]); an operation writes on the
/// thread it runs on.
pub fn written_since(mark: Mark) -> Option<Vec<std::path::PathBuf>> {
    if mark.thread != std::thread::current().id() {
        return None;
    }
    JOURNAL.with(|j| {
        let j = j.borrow();
        let skip = usize::try_from(mark.at.checked_sub(j.first)?).ok()?;
        let mut seen = std::collections::HashSet::new();
        Some(
            (j.paths.iter().skip(skip))
                .filter(|p| seen.insert(*p))
                .cloned()
                .collect(),
        )
    })
}

/// The end of the error of an operation of several writes that put its files back.
const NOTHING: &str = "; nothing was changed";

/// The error `e` of a part (`what`, prefixed when not empty) of an operation of several
/// writes that could not be written: every file it wrote put back as it was before its
/// first write (`files`: each path with its bytes then), atomically and only where it
/// differs, so that nothing was changed, or, for each file even that fails for, why. The
/// error keeps `e`'s kind.
pub(crate) fn put_back<P: AsRef<Path>, B: AsRef<[u8]>>(
    files: &[(P, B)],
    what: &str,
    e: crate::Error,
) -> crate::Error {
    let what = if what.is_empty() {
        String::new()
    } else {
        format!("{what}: ")
    };
    // Said once: an inner part may have put the files back already.
    let message = e.message.strip_suffix(NOTHING).unwrap_or(&e.message);
    let failed: String = (files.iter())
        .filter_map(|(path, before)| {
            let (path, before) = (path.as_ref(), before.as_ref());
            if std::fs::read(path).is_ok_and(|now| now == before) {
                return None;
            }
            let w = write_atomic(path, before).err()?;
            Some(format!(
                "; {} could not be put back as it was: {}",
                path.display(),
                w.message
            ))
        })
        .collect();
    let end = if failed.is_empty() { NOTHING } else { &failed };
    crate::Error::new(e.kind, format!("{what}{message}{end}"))
}

/// Remove a file of the project, recorded as [`write_atomic`] records what it writes:
/// every write of a project file goes through one of the two.
pub fn remove_file(path: &Path) -> std::io::Result<()> {
    record(path);
    std::fs::remove_file(path)
}

/// Write via a temporary file in the same directory and a rename, which replaces the target
/// on Windows as well as on Unix. Every write of a project file goes through here or
/// [`remove_file`], which record it ([`recording_writes`]).
pub fn write_atomic(path: &Path, text: impl AsRef<[u8]>) -> Result<()> {
    record(path);
    replace_atomic(path, text.as_ref())
}

/// [`write_atomic`] without recording: for a file outside every project (the user's
/// pinned items), which a rescan must not read.
pub(crate) fn replace_atomic(path: &Path, text: &[u8]) -> Result<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| err!(InvalidInput, "{} is not a file path", path.display()))?
        .to_string_lossy();
    let tmp = dir.join(format!(".{name}.tyr-{}.tmp", std::process::id()));
    std::fs::write(&tmp, text).with_context(|| format!("cannot write {}", tmp.display()))?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&tmp, meta.permissions());
    }
    let mut tries = 0;
    loop {
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            // On Windows another program (an editor, a virus scanner) may hold the file for a
            // moment: try again briefly, then report a conflict rather than an I/O failure.
            Err(e) if cfg!(windows) && e.kind() == std::io::ErrorKind::PermissionDenied => {
                tries += 1;
                if tries > 20 {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(err!(
                        Conflict,
                        "cannot replace {}: another program holds it ({e})",
                        path.display()
                    ));
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                return Err(err!(Io, "cannot replace {}: {e}", path.display()));
            }
        }
    }
}

/// Resolve a user-given path (relative to `cwd`) and require it to lie inside the project.
pub fn project_path(model: &Model, cwd: &Path, file: &Path) -> Result<PathBuf> {
    let joined = if file.is_absolute() {
        file.to_path_buf()
    } else {
        cwd.join(file)
    };
    let p = normalize(&joined);
    let root = normalize(&model.root);
    if !p.starts_with(&root) || p == root {
        bail!(
            NotAllowed,
            "{} is outside the project root {}",
            file.display(),
            model.root.display()
        );
    }
    Ok(p)
}

/// Lexical normalisation: remove `.` and resolve `..` without touching the file system.
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// New items

pub struct NewItem<'a> {
    pub id: String,
    pub item_type: &'a str,
    /// Rendered body (from the template), without comment markers.
    pub body: String,
    /// Fields written as attributes on the item tag.
    pub attr_fields: Vec<(String, String)>,
    /// Fields written as visible `<tyr-field>` lines.
    pub node_fields: Vec<(String, String)>,
    /// Links, local and into other projects.
    pub links: Vec<NewLink>,
}

/// A link of a new item.
pub struct NewLink {
    pub link_type: String,
    /// The canonical target id.
    pub target: String,
    /// The id of the target's project, when it is another one.
    pub project: Option<String>,
    /// The target's fingerprint, for a link of a reviewed type.
    pub reviewed: Option<String>,
    /// The target's key, written between the tags with `link_text: true` (ADR 0016).
    pub text: Option<String>,
}

pub enum Placement {
    /// Append at the end of the file (created if missing).
    Append(PathBuf),
    /// Insert after the item with this id, in `path`.
    After { path: PathBuf, id: String },
    /// Insert before the item with this id, in `path`: in a source file, in its comment.
    Before { path: PathBuf, id: String },
    /// Insert above the code at `line` (1-based) of the source file `path`.
    AtLine { path: PathBuf, line: usize },
}

/// `tag` as a Markdown code span, with a delimiter longer than any backtick run inside it.
pub fn code_span(tag: &str) -> String {
    let mut longest = 0;
    let mut run = 0;
    for c in tag.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let d = "`".repeat(longest + 1);
    if longest == 0 {
        format!("{d}{tag}{d}")
    } else {
        format!("{d} {tag} {d}")
    }
}

pub fn link_tag(link_type: &str, target: &str) -> String {
    link_tag_to(link_type, target, None, None, None)
}

/// A link tag; `project` is the id of the target's project when it is another one,
/// `reviewed` the target's fingerprint for a link of a reviewed type, and `text` what goes
/// between the tags (the target's key, with `link_text: true`).
pub fn link_tag_to(
    link_type: &str,
    target: &str,
    project: Option<&str>,
    reviewed: Option<&str>,
    text: Option<&str>,
) -> String {
    let project = match project {
        Some(p) => format!(" project=\"{}\"", escape_attr(p)),
        None => String::new(),
    };
    let reviewed = match reviewed {
        Some(r) => format!(" reviewed=\"{}\"", escape_attr(r)),
        None => String::new(),
    };
    let end = match text {
        Some(t) => format!(">{t}</tyr-link>"),
        None => "/>".to_string(),
    };
    format!(
        "<tyr-link type=\"{}\" target=\"{}\"{project}{reviewed}{end}",
        escape_attr(link_type),
        escape_attr(target)
    )
}

/// The lines of a new item, without prefix or line endings. The opening tag is wrapped when
/// it is longer than `first_avail` (the line width less the prefix the caller adds).
pub fn item_lines(
    layout: &Layout,
    tags: TagStyle,
    item: &NewItem,
    first_avail: Option<usize>,
) -> Vec<String> {
    let mut attrs = vec![
        (
            "id".to_string(),
            format!("id=\"{}\"", escape_attr(&item.id)),
        ),
        (
            "type".to_string(),
            format!("type=\"{}\"", escape_attr(item.item_type)),
        ),
    ];
    for (k, v) in &item.attr_fields {
        attrs.push((k.clone(), format!("{k}=\"{}\"", escape_attr(v))));
    }
    let open = wrap_open_tag("<tyr-item", &attrs, ">", first_avail);

    let md = layout.markdown;
    let mut nodes: Vec<String> = item
        .node_fields
        .iter()
        .map(|(k, v)| format!("<tyr-field name=\"{}\">{v}</tyr-field>", escape_attr(k)))
        .collect();
    // Local links first, then links into other projects.
    let (local, external): (Vec<&NewLink>, Vec<&NewLink>) =
        item.links.iter().partition(|l| l.project.is_none());
    nodes.extend(local.into_iter().chain(external).map(|l| {
        link_tag_to(
            &l.link_type,
            &l.target,
            l.project.as_deref(),
            l.reviewed.as_deref(),
            l.text.as_deref(),
        )
    }));
    nodes.push("</tyr-item>".into());
    let body = item.body.trim_end().lines().map(str::to_string);
    if md && tags == TagStyle::Fenced {
        // The open tag in one tag block above the text, the other tags in one below it.
        let mut lines = tag_block(&open);
        lines.push(String::new());
        lines.extend(body);
        lines.push(String::new());
        lines.extend(tag_block(&nodes));
        return lines;
    }
    let mut lines = open;
    if md {
        // CommonMark only renders Markdown inside an HTML block after a blank line.
        lines.push(String::new());
    }
    lines.extend(body);
    if md && lines.last().is_some_and(|l| !l.is_empty()) {
        lines.push(String::new());
    }
    lines.extend(nodes);
    lines
}

/// `tags` as one Markdown tag block: a fence with the info string `xml tyr`, one tag per
/// line. The fence is longer than any backtick run in the tags.
pub fn tag_block(tags: &[String]) -> Vec<String> {
    let n = fence_len(tags.iter().map(String::as_str));
    let mut lines = vec![crate::formats::tag_block_fence(n)];
    lines.extend(tags.iter().cloned());
    lines.push("`".repeat(n));
    lines
}

/// Backticks for a fence around `lines`: three, or one more than their longest run.
fn fence_len<'a>(lines: impl Iterator<Item = &'a str>) -> usize {
    let mut longest = 0;
    for l in lines {
        let mut run = 0;
        for c in l.chars() {
            run = if c == '`' { run + 1 } else { 0 };
            longest = longest.max(run);
        }
    }
    (longest + 1).max(3)
}

fn join_lines(lines: &[String], prefix: &str, nl: &str) -> String {
    let mut s = String::new();
    for l in lines {
        if l.is_empty() {
            s.push_str(prefix.trim_end());
        } else {
            s.push_str(prefix);
            s.push_str(l);
        }
        s.push_str(nl);
    }
    s
}

/// What starts each line of a comment in `style` (or of document text without one), indented
/// by `indent`.
pub(crate) fn line_prefix(indent: &str, style: Option<&CommentStyle>) -> String {
    match style {
        None | Some(CommentStyle::Block { star: false, .. }) => indent.to_string(),
        Some(CommentStyle::Line { marker }) => format!("{indent}{marker} "),
        Some(CommentStyle::Block { star: true, .. }) => format!("{indent} * "),
    }
}

/// The room for a new item's first line: `width` less the line prefix tyr writes before it.
fn avail(width: Option<usize>, indent: &str, style: Option<&CommentStyle>) -> Option<usize> {
    width.map(|w| w.saturating_sub(line_prefix(indent, style).chars().count()))
}

/// The lines of an opening tag: one line when it fits in `first_avail` (or when that is
/// `None`), else the name with `id` and `type` on the first line and every other attribute
/// on a line of its own, indented two spaces, the last one followed by `end` (`>` or `/>`).
/// `attrs` are (name, as written) in written order. Lines carry no prefix.
pub(crate) fn wrap_open_tag(
    name: &str,
    attrs: &[(String, String)],
    end: &str,
    first_avail: Option<usize>,
) -> Vec<String> {
    let first_line = |n: &str| n == "id" || n == "type";
    let joined = |keep: &dyn Fn(&str) -> bool| -> String {
        attrs
            .iter()
            .filter(|(n, _)| keep(n))
            .map(|(_, w)| format!(" {w}"))
            .collect()
    };
    let one = format!("{name}{}{end}", joined(&|_| true));
    let rest: Vec<&str> = attrs
        .iter()
        .filter(|(n, _)| !first_line(n))
        .map(|(_, w)| w.as_str())
        .collect();
    match first_avail {
        Some(w) if one.chars().count() > w && !rest.is_empty() => {
            let mut lines = vec![format!("{name}{}", joined(&first_line))];
            for (i, w) in rest.iter().enumerate() {
                let last = if i + 1 == rest.len() { end } else { "" };
                lines.push(format!("  {w}{last}"));
            }
            lines
        }
        _ => vec![one],
    }
}

/// `lines` as a new comment (or as document text without a style), indented by `indent`.
/// Returns the text and the number of lines before the first of `lines`.
pub fn comment_block(
    lines: &[String],
    indent: &str,
    style: Option<&CommentStyle>,
    nl: &str,
) -> (String, usize) {
    let cont = line_prefix(indent, style);
    match style {
        None | Some(CommentStyle::Line { .. }) => (join_lines(lines, &cont, nl), 0),
        Some(CommentStyle::Block { open, close, star }) => {
            let end = if *star {
                format!("{indent} {close}")
            } else {
                format!("{indent}{close}")
            };
            (
                format!(
                    "{indent}{open}{nl}{}{end}{nl}",
                    join_lines(lines, &cont, nl)
                ),
                1,
            )
        }
    }
}

/// A new item as text in a file type, as `tyr create` prints it without a file: in the
/// model's comment style, or the format's primary one.
pub fn render_item(ft: &FileType, item: &NewItem) -> String {
    let layout = ft.layout();
    let style = ft.comment.clone().or(layout.comment.clone());
    comment_block(
        &item_lines(
            &layout,
            ft.tags,
            item,
            avail(ft.line_width, "", style.as_ref()),
        ),
        "",
        style.as_ref(),
        "\n",
    )
    .0
}

/// Insert a new item. Returns (path, 1-based line of the new item's open tag).
pub fn insert_item(
    model: &Model,
    placement: &Placement,
    item: &NewItem,
) -> Result<(PathBuf, usize)> {
    match placement {
        Placement::Append(path) => {
            let existing = if path.exists() {
                Some(
                    read_text(path)
                        .with_context(|| format!("cannot read {}", path.display()))?
                        .ok_or_else(|| {
                            err!(InvalidInput, "{} is not valid UTF-8", path.display())
                        })?,
                )
            } else {
                None
            };
            let text = existing.unwrap_or_default();
            let ft = model.file_type_for(path).ok_or_else(|| {
                err!(
                    NotAllowed,
                    "{} is not a file type the model knows",
                    path.display()
                )
            })?;
            let nl = line_ending(&text);
            // The style of the file's last item, when the model does not set one.
            let mut problems = 0;
            let style = if text.is_empty() {
                ft.comment.clone().or(ft.layout().comment)
            } else {
                let doc = Doc::from_text(model, path, text.clone())?;
                problems = parse_problems(&doc);
                let last = doc.parsed.raw.last().map(|it| it.open.start);
                doc.new_style(last)
            };
            let mut out = text.clone();
            if !out.is_empty() {
                if !out.ends_with('\n') {
                    out.push_str(nl);
                }
                if !out.ends_with(&format!("{nl}{nl}")) && out.trim() != "" {
                    out.push_str(nl);
                }
            }
            let (block, _) = comment_block(
                &item_lines(
                    &ft.layout(),
                    ft.tags,
                    item,
                    avail(ft.line_width, "", style.as_ref()),
                ),
                "",
                style.as_ref(),
                nl,
            );
            out.push_str(&block);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))?;
            }
            // Verify the result parses back to the new item before writing.
            let check = Doc::from_text(model, path, out.clone())?;
            let line = open_line(&out, written(model, &check, item, problems)?);
            let (out, _) = paired_in_doc_comments(&*check.format, &check.styles, Some(&text), &out)
                .ok_or_else(|| unpaired(path))?;
            write_checked(model, path, &out, check)?;
            Ok((path.clone(), line))
        }
        Placement::Before { path, id } => insert_before(model, path, id, item),
        Placement::AtLine { path, line } => insert_at_line(model, path, *line, item),
        Placement::After { path, id } => {
            let doc = Doc::load(model, path)?;
            let anchor = doc.item(id)?;
            let close = anchor.close.clone().ok_or_else(|| {
                err!(
                    NotAllowed,
                    "item {} is not terminated",
                    crate::scan::short_id(id)
                )
            })?;
            let le = doc.item_end(&close);
            let nl = doc.nl;
            let anchor_style = doc.style_at(anchor.open.start);
            // A block comment that stays open after the anchor is continued with the prefix
            // of the anchor's close tag line; otherwise the new item gets a comment of its own.
            let continues = match &anchor_style {
                Some(CommentStyle::Block { close: c, .. }) => doc.text[close.end..]
                    .find(c.as_str())
                    .is_some_and(|p| close.end + p > le),
                _ => false,
            };
            let open_prefix = doc.prefix_at(anchor.open.start);
            let (prefix, style) = if doc.styles.is_empty() {
                (open_prefix, None)
            } else if continues {
                (doc.prefix_at(close.start), None)
            } else {
                let indent: String = open_prefix
                    .chars()
                    .take_while(|c| c.is_whitespace())
                    .collect();
                (indent, doc.new_style(Some(anchor.open.start)))
            };
            // A blank line separates the anchor from the new item: a comment line when both
            // are line comments, so that the comment stays one block.
            let blank_prefix = match &style {
                Some(CommentStyle::Line { marker }) => format!("{prefix}{marker}"),
                Some(CommentStyle::Block { .. }) => prefix.clone(),
                None => prefix.clone(),
            };
            let blank = join_lines(&[String::new()], &blank_prefix, nl);
            let (at, lead) = if le < doc.text.len() {
                (le + 1, blank)
            } else {
                // The anchor ends the file without a final newline.
                (le, format!("{nl}{blank}"))
            };
            let lines = item_lines(
                &doc.layout,
                doc.tags,
                item,
                avail(doc.line_width, &prefix, style.as_ref()),
            );
            let (body, _) = comment_block(&lines, &prefix, style.as_ref(), nl);
            let mut out = doc.text.clone();
            out.insert_str(at, &format!("{lead}{body}"));
            let check = Doc::from_text(model, path, out.clone())?;
            let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
            doc.save_checked(&out, model, check)?;
            Ok((path.clone(), line))
        }
    }
}

/// Insert `item` before the item `id` of `path`: in Markdown separated by a blank line;
/// in a source file directly above `id`'s open tag, in its comment, a blank comment line
/// between them. When the tag shares the comment's opening line (`/** <tyr-item`), the new
/// item is a comment of its own before that one; after code on its line it is refused.
fn insert_before(model: &Model, path: &Path, id: &str, item: &NewItem) -> Result<(PathBuf, usize)> {
    let doc = Doc::load(model, path)?;
    let anchor = doc.item(id)?;
    let mut out = doc.text.clone();
    if doc.layout.markdown {
        let at = doc.item_span(anchor).start;
        let lines = item_lines(&doc.layout, doc.tags, item, doc.line_width);
        let (body, _) = comment_block(&lines, "", None, doc.nl);
        out.insert_str(at, &format!("{body}{}", doc.nl));
    } else {
        let open = anchor.open.start;
        let ls = doc.text[..open]
            .rfind('\n')
            .map_or(doc.text.starts_with('\u{feff}') as usize * 3, |p| p + 1);
        let raw = doc.prefix(ls, open);
        let indent: String = raw.chars().take_while(|c| c.is_whitespace()).collect();
        let p = raw.trim();
        let opener = doc.styles.iter().find(|s| match s {
            CommentStyle::Block { open, .. } => p == open,
            CommentStyle::Line { .. } => false,
        });
        let in_comment = p.is_empty()
            || p == "*"
            || doc
                .styles
                .iter()
                .any(|s| matches!(s, CommentStyle::Line { marker } if marker == p));
        let body = if let Some(style) = opener {
            // The tag opens its comment: the new item gets a comment of its own.
            let lines = item_lines(
                &doc.layout,
                doc.tags,
                item,
                avail(doc.line_width, &indent, Some(style)),
            );
            comment_block(&lines, &indent, Some(style), doc.nl).0
        } else if in_comment {
            let prefix = doc.lines().continuation_prefix(open);
            let mut lines = item_lines(
                &doc.layout,
                doc.tags,
                item,
                avail(doc.line_width, &prefix, None),
            );
            lines.push(String::new());
            join_lines(&lines, &prefix, doc.nl)
        } else {
            let name = doc
                .parsed
                .items
                .iter()
                .find(|i| i.id == canonical_id(id))
                .map_or_else(
                    || crate::scan::short_id(id).to_string(),
                    |i| crate::graph::key_in(model, i).unwrap_or_else(|| i.short_id().to_string()),
                );
            let what = if doc.styles.iter().any(|s| p.starts_with(s.name())) {
                "text"
            } else {
                "code"
            };
            bail!(
                InvalidInput,
                "item {name}'s tag follows {what} on its line, so nothing goes before it in its comment; put the new item `after` it, or above code at a `line`"
            );
        };
        out.insert_str(ls, &body);
    }
    let check = Doc::from_text(model, path, out.clone())?;
    let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
    doc.save_checked(&out, model, check)?;
    Ok((path.to_path_buf(), line))
}

/// The start of every line of `text` (a final newline starts no line).
fn line_starts(text: &str) -> Vec<usize> {
    // The first line starts after a byte-order mark, which stays first.
    let mut v = vec![if text.starts_with('\u{feff}') { 3 } else { 0 }];
    v.extend(
        text.match_indices('\n')
            .map(|(p, _)| p + 1)
            .filter(|&p| p < text.len()),
    );
    if text.is_empty() {
        v.clear();
    }
    v
}

/// The line of `text` starting at `ls`, without its line ending.
fn line_at(text: &str, ls: usize) -> &str {
    let le = text[ls..].find('\n').map_or(text.len(), |p| ls + p);
    text[ls..le].trim_end_matches('\r')
}

/// Does the line at `ls` start (after its indentation) in one of `comments`?
fn comment_line(text: &str, comments: &[Range<usize>], ls: usize) -> bool {
    let line = line_at(text, ls);
    let first = ls + (line.len() - line.trim_start().len());
    comments.iter().any(|r| r.contains(&first))
}

/// Is `line` an attribute or a decorator that belongs to the code below it: `#[…]` (Rust),
/// `@name` (Python, Java, TypeScript), `[Name]` (C#)?
fn attribute_line(line: &str) -> bool {
    let t = line.trim();
    t.starts_with("#[")
        || t.starts_with("#![")
        || (t.starts_with('@') && t.len() > 1)
        || (t.starts_with('[') && t.ends_with(']'))
}

/// Insert `item` above the code at `line` (1-based) of the source file `path`, and above
/// the attributes and decorators directly over it. When an item's comment ends directly
/// above, the new item joins that comment at its end (as `after` that item); otherwise it
/// gets a comment of its own, indented as the code. Refused: Markdown, a line past the end,
/// a blank line and a line in a comment.
fn insert_at_line(
    model: &Model,
    path: &Path,
    line: usize,
    item: &NewItem,
) -> Result<(PathBuf, usize)> {
    let doc = Doc::load(model, path)?;
    let rel = model.rel_path(path);
    if doc.layout.markdown {
        bail!(
            InvalidInput,
            "`line` places an item above code in a source file; in a Markdown file put it `before` or `after` an item"
        );
    }
    let starts = line_starts(&doc.text);
    if line == 0 || line > starts.len() {
        bail!(
            InvalidInput,
            "line {line} is past the end of {rel}, which has {} lines",
            starts.len()
        );
    }
    let (comments, strings) = doc.comments();
    let ls = starts[line - 1];
    if line_at(&doc.text, ls).trim().is_empty() {
        bail!(
            InvalidInput,
            "line {line} of {rel} is blank: give the line of the code the item is about"
        );
    }
    if comment_line(&doc.text, &comments, ls) {
        bail!(
            InvalidInput,
            "line {line} of {rel} is in a comment: give the line of the code the item is about, or put the item `before` or `after` an item of that comment"
        );
    }
    if comment_line(&doc.text, &strings, ls) || strings.iter().any(|r| r.start < ls && ls < r.end) {
        bail!(
            InvalidInput,
            "line {line} of {rel} is inside a string: give the line of the code the item is about"
        );
    }
    // Above the attributes and decorators directly over the line, those of several lines
    // (`@pytest.mark.parametrize(` … `)`) too.
    let code = |j: usize| {
        let l = line_at(&doc.text, starts[j]);
        !l.trim().is_empty() && !comment_line(&doc.text, &comments, starts[j])
    };
    let mut k = line - 1;
    while k > 0 && code(k - 1) {
        let above = line_at(&doc.text, starts[k - 1]);
        if attribute_line(above) {
            k -= 1;
        } else if above.trim_start().starts_with(')') {
            // The end of an attribute's arguments: its first line, within a few lines.
            match (k.saturating_sub(30)..k - 1)
                .rev()
                .take_while(|&j| code(j))
                .find(|&j| attribute_line(line_at(&doc.text, starts[j])))
            {
                Some(j) => k = j,
                None => break,
            }
        } else {
            break;
        }
    }
    let at = starts[k];
    // An item whose comment ends directly above: the new item joins it.
    let above = doc
        .parsed
        .raw
        .iter()
        .filter_map(|it| it.close.as_ref().map(|c| (it, c.end)))
        .filter(|(_, end)| *end <= at)
        .max_by_key(|(_, end)| *end)
        // Not one in a comment after code on its line.
        .filter(|(it, _)| {
            let ls = doc.text[..it.open.start].rfind('\n').map_or(0, |p| p + 1);
            comment_line(&doc.text, &comments, ls)
        });
    if let Some((it, end)) = above {
        let between = &doc.text[end..at];
        let mut rows = between.split('\n');
        let rest = rows.next().unwrap_or_default().trim();
        let closer = |t: &str| {
            t.is_empty()
                || doc
                    .styles
                    .iter()
                    .any(|s| matches!(s, CommentStyle::Block { close, .. } if close == t))
        };
        let middle: Vec<&str> = rows.collect();
        let next_to = match middle.split_last() {
            // `between` ends at the start of line `at`: its last piece is empty.
            Some((_, mid)) => {
                mid.len() <= 1 && mid.iter().all(|m| !m.trim().is_empty() && closer(m.trim()))
            }
            None => false,
        };
        if closer(rest)
            && next_to
            && let Some(id) = it.attr("id")
        {
            return insert_item(
                model,
                &Placement::After {
                    path: path.to_path_buf(),
                    id: id.to_string(),
                },
                item,
            );
        }
    }
    if let Some(out) = join_doc_comment(&doc, &comments, &starts, k, item) {
        let check = Doc::from_text(model, path, out.clone())?;
        let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
        doc.save_checked(&out, model, check)?;
        return Ok((path.to_path_buf(), line));
    }
    let indent: String = line_at(&doc.text, at)
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect();
    let near = doc
        .parsed
        .raw
        .iter()
        .rev()
        .find(|it| it.open.start < at)
        .or(doc.parsed.raw.first())
        .map(|it| it.open.start);
    let style = doc.new_style(near);
    let lines = item_lines(
        &doc.layout,
        doc.tags,
        item,
        avail(doc.line_width, &indent, style.as_ref()),
    );
    let (body, _) = comment_block(&lines, &indent, style.as_ref(), doc.nl);
    let mut out = doc.text.clone();
    out.insert_str(at, &body);
    let check = Doc::from_text(model, path, out.clone())?;
    let line = open_line(&out, written(model, &check, item, parse_problems(&doc))?);
    doc.save_checked(&out, model, check)?;
    Ok((path.to_path_buf(), line))
}

/// The text with `item` joined to the end of the documentation comment holding no item
/// that ends directly above line `k` (0-based) of `starts`: in its style, after a blank
/// comment line, so that the code's description keeps its summary and the item is a
/// paragraph of its own. A format without documentation comments (`#`) counts every
/// comment as one. `None` when no such comment is there.
fn join_doc_comment(
    doc: &Doc,
    comments: &[Range<usize>],
    starts: &[usize],
    k: usize,
    item: &NewItem,
) -> Option<String> {
    let text = &doc.text;
    if k == 0 || !comment_line(text, comments, starts[k - 1]) {
        return None;
    }
    let first = |ls: usize| {
        let l = line_at(text, ls);
        ls + (l.len() - l.trim_start().len())
    };
    let r = comments
        .iter()
        .find(|r| r.contains(&first(starts[k - 1])))?;
    // The comment's style: the longest marker or opener it starts with.
    let style = doc
        .styles
        .iter()
        .filter(|s| text[r.start..].starts_with(s.name()))
        .max_by_key(|s| s.name().len())?
        .clone();
    let any_doc = doc.styles.iter().any(CommentStyle::is_doc);
    // Not a comment about something else: inner docs (`//!`, `/*!`, the module's).
    if (any_doc && !style.is_doc()) || style.name().ends_with('!') {
        return None;
    }
    // The whole comment: a run of line comments, or the block.
    let mut top = k - 1;
    if matches!(style, CommentStyle::Line { .. }) {
        while top > 0 && comment_line(text, comments, starts[top - 1]) {
            top -= 1;
        }
    }
    let begin = starts[top].min(r.start);
    // Nor a shebang or an encoding line.
    if (top..k).any(|j| {
        let l = line_at(text, starts[j]).trim_start();
        l.starts_with("#!") || (l.starts_with('#') && l.contains("coding"))
    }) {
        return None;
    }
    if doc
        .parsed
        .raw
        .iter()
        .any(|it| begin <= it.open.start && it.open.start < starts[k])
    {
        return None;
    }
    let bl = text[..begin].rfind('\n').map_or(0, |p| p + 1);
    let indent: String = line_at(text, bl)
        .chars()
        .take_while(|c| c.is_whitespace())
        .collect();
    let prefix = line_prefix(&indent, Some(&style));
    let mut lines = vec![String::new()];
    lines.extend(item_lines(
        &doc.layout,
        doc.tags,
        item,
        avail(doc.line_width, &prefix, None),
    ));
    let body = join_lines(&lines, &prefix, doc.nl);
    let mut out = text.clone();
    match &style {
        CommentStyle::Line { .. } => out.insert_str(starts[k], &body),
        CommentStyle::Block { close, star, .. } => {
            let c = r.end.checked_sub(close.len())?;
            let cls = text[..c].rfind('\n').map_or(0, |p| p + 1);
            if text[cls..c].trim().is_empty() {
                out.insert_str(cls, &body);
            } else {
                // The closer ends a line of text: it goes on a line of its own.
                let end = text[..c].trim_end().len();
                let tail = if *star {
                    format!("{indent} ")
                } else {
                    indent.clone()
                };
                out.replace_range(end..c, &format!("{}{body}{tail}", doc.nl));
            }
        }
    }
    Some(out)
}

/// The code on line `t` as `code_below` names it: cut before its arguments, body, type or
/// value (at `(`, `{`, `:` but not `::`, `=`, `;`); a macro call in capitals keeps its
/// arguments (`TEST_F(Suite, Name)`).
fn name_of_code(t: &str) -> &str {
    let b = t.as_bytes();
    let at = (0..b.len()).find(|&i| match b[i] {
        b'(' | b'{' | b'=' | b';' => true,
        b':' => b.get(i + 1) != Some(&b':') && (i == 0 || b[i - 1] != b':'),
        _ => false,
    });
    let Some(p) = at else { return t };
    let name = t[..p].trim_end();
    let macro_call = b[p] == b'('
        && !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_');
    match (macro_call, t[p..].find(')')) {
        (true, Some(q)) => &t[..p + q + 1],
        _ if name.is_empty() => t,
        _ => name,
    }
}

/// The code a source file's item `id` is about: the first line of code below its comment
/// (and the items' comments and the attributes that follow it), cut before its arguments
/// or body (`fn show_and_trace`); `None` in Markdown, or when a blank line or the file's
/// end comes first.
pub fn code_below(model: &Model, path: &Path, id: &str) -> Result<Option<String>> {
    // Known without reading the file again: Markdown has no code.
    if model.file_type_for(path).is_some_and(|ft| ft.is_markdown()) {
        return Ok(None);
    }
    let doc = Doc::load(model, path)?;
    let it = doc.item(id)?;
    let Some(close) = &it.close else {
        return Ok(None);
    };
    let (comments, _) = doc.comments();
    let end = comments
        .iter()
        .find(|r| r.contains(&close.start))
        .map_or(close.end, |r| r.end.max(close.end));
    let mut ls = doc.line_end(end) + 1;
    while ls < doc.text.len() {
        let line = line_at(&doc.text, ls);
        if line.trim().is_empty() {
            return Ok(None);
        }
        if !comment_line(&doc.text, &comments, ls) && !attribute_line(line) {
            let t = line.trim().trim_start_matches('\u{feff}');
            let cut = name_of_code(t);
            let mut name: String = cut.chars().take(60).collect();
            if cut.chars().count() > 60 {
                name.push('…');
            }
            return Ok(Some(name));
        }
        ls = doc.line_end(ls) + 1;
    }
    Ok(None)
}

/// Where prose goes in a document: [`edit_prose`].
#[derive(Debug, Clone)]
pub enum ProseEdit {
    /// Replace text outside every item; it must occur once there, or else the first place
    /// it stands on or after `line` (1-based) is replaced.
    Replace {
        old: String,
        new: String,
        line: Option<usize>,
    },
    /// Insert a paragraph (or heading) before the item with this id.
    Before { id: String, text: String },
    /// Insert a paragraph after the item with this id.
    After { id: String, text: String },
    /// Add a paragraph at the end of the file, which is created if missing.
    Append { text: String },
    /// Insert a paragraph before a heading, or after its whole section (the heading's text,
    /// or its line with `#`s).
    AtHeading {
        heading: String,
        after: bool,
        text: String,
    },
}

/// Change the prose of the document `path`: the text outside its items (headings,
/// introductions, sections). The items are left as they are: the file is parsed again and
/// the edit refused if any item would change. Returns `false` for a replacement by the same
/// text.
pub fn edit_prose(model: &Model, path: &Path, edit: &ProseEdit) -> Result<bool> {
    let text_of = |t: &str| -> Result<()> {
        if has_structure_tags(t) {
            bail!(
                InvalidInput,
                "prose may not contain tyr tags other than <tyr-ref>, <tyr-list>, <tyr-query> and <tyr-table>; create items with `create`"
            );
        }
        Ok(())
    };
    let mut out;
    let doc = if path.exists() {
        Some(Doc::load(model, path)?)
    } else {
        None
    };
    match (edit, &doc) {
        (ProseEdit::Append { text }, None) => {
            text_of(text)?;
            if model.file_type_for(path).is_none() {
                bail!(
                    NotAllowed,
                    "{} is not a file type the model knows",
                    path.display()
                );
            }
            out = format!("{}\n", text.trim_end());
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))?;
            }
            write_atomic(path, &out)?;
            return Ok(true);
        }
        (_, None) => bail!(NotFound, "{} does not exist", path.display()),
        (_, Some(_)) => {}
    }
    let doc = doc.expect("exists");
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "prose is edited in Markdown files; {} is code",
            path.display()
        );
    }
    let nl = doc.nl;
    let items: Vec<Range<usize>> = doc.parsed.raw.iter().map(|r| doc.item_span(r)).collect();
    out = doc.text.clone();
    match edit {
        ProseEdit::Replace { old, new, line } => {
            text_of(old)?;
            text_of(new)?;
            if old.is_empty() {
                bail!(InvalidInput, "the text to replace is empty");
            }
            if old == new {
                return Ok(false);
            }
            let old = old.replace("\r\n", "\n").replace('\n', nl);
            let hits: Vec<Range<usize>> = doc
                .text
                .match_indices(old.as_str())
                .map(|(at, m)| at..at + m.len())
                .filter(|r| !items.iter().any(|i| i.start < r.end && r.start < i.end))
                .filter(|r| line.is_none_or(|l| doc.text[..r.start].matches('\n').count() + 1 >= l))
                .take(if line.is_some() { 1 } else { usize::MAX })
                .collect();
            match hits.len() {
                0 if line.is_some() => bail!(
                    NotFound,
                    "the text to replace is not in the prose of {} from line {} on",
                    path.display(),
                    line.unwrap_or(0)
                ),
                0 => bail!(
                    NotFound,
                    "the text to replace is not in the prose of {} (item text is changed with `set`)",
                    path.display()
                ),
                1 => {
                    let new = new.replace("\r\n", "\n").replace('\n', nl);
                    out.replace_range(hits[0].clone(), &new);
                    // Removing prose between blocks leaves its blank lines: one stays.
                    out = squeeze_blank_lines(&out, hits[0].start, hits[0].start + new.len(), nl);
                }
                n => bail!(
                    Ambiguous,
                    "the text to replace occurs {n} times outside items; give more of the text around it, or the line it starts on (`line`)"
                ),
            }
        }
        ProseEdit::Before { id, text } => {
            text_of(text)?;
            let at = doc.item_span(doc.item(id)?).start;
            out.insert_str(
                at,
                &format!("{}{nl}{nl}", text.trim_end().replace('\n', nl)),
            );
        }
        ProseEdit::After { id, text } => {
            text_of(text)?;
            let end = doc.item_span(doc.item(id)?).end;
            let lead = if doc.text[..end].ends_with('\n') {
                ""
            } else {
                nl
            };
            out.insert_str(
                end,
                &format!("{lead}{nl}{}{nl}", text.trim_end().replace('\n', nl)),
            );
        }
        ProseEdit::AtHeading {
            heading,
            after,
            text,
        } => {
            text_of(text)?;
            let s = section_span(model, &doc, heading)?;
            let at = if *after { s.end } else { s.start };
            let (lead, trail) = block_around(&doc.text, at, nl);
            out.insert_str(
                at,
                &format!("{lead}{}{trail}", text.trim_end().replace('\n', nl)),
            );
        }
        ProseEdit::Append { text } => {
            text_of(text)?;
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(nl);
            }
            if !out.trim().is_empty() && !out.ends_with(&format!("{nl}{nl}")) {
                out.push_str(nl);
            }
            out.push_str(&text.trim_end().replace('\n', nl));
            out.push_str(nl);
        }
    }
    let check = Doc::from_text(model, path, out.clone())?;
    if !same_items(&check.parsed, &doc.parsed) {
        bail!(
            InvalidInput,
            "that edit would change an item; give text outside the items"
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

/// What goes before and after a block inserted at `at` (a line's start, or the end) so
/// that a blank line stands around it, and no more than one.
fn block_around(text: &str, at: usize, nl: &str) -> (String, String) {
    let lead = if at == 0 || text[..at].ends_with(&format!("{nl}{nl}")) {
        String::new()
    } else if text[..at].ends_with('\n') {
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    let rest = &text[at..];
    // At the end, or before a blank line: one line end.
    let trail = if rest.trim().is_empty() || rest.starts_with(nl) {
        nl.to_string()
    } else {
        format!("{nl}{nl}")
    };
    (lead, trail)
}

/// `text` with the blank lines around `from..to` (an edited range) cut to one: the run of
/// line ends and blank lines that touches the range becomes a single blank line.
fn squeeze_blank_lines(text: &str, from: usize, to: usize, nl: &str) -> String {
    let blank = |c: char| c == '\n' || c == '\r' || c == ' ' || c == '\t';
    let mut start = from;
    while start > 0 && text[..start].ends_with(blank) {
        start -= 1;
    }
    let mut end = to;
    while end < text.len() && text[end..].starts_with(blank) {
        end += 1;
    }
    // Keep the edited text itself; only a run of whitespace that is all line ends counts.
    let run = &text[start..end];
    if !run.chars().all(blank) || run.matches('\n').count() <= 2 {
        return text.to_string();
    }
    // Spaces at the start of the next line belong to it (indentation).
    let lead = text[start..end].rfind('\n').map_or(end, |p| start + p + 1);
    let sep = if start == 0 {
        String::new()
    } else {
        format!("{nl}{nl}")
    };
    format!("{}{sep}{}", &text[..start], &text[lead..])
}

/// Remove the item `id` from `path`: its tags, its text, and the blank line after it.
/// Remove an item from its Markdown file; a file left with nothing but blank lines is
/// removed too, and the result says so.
pub fn delete_item(model: &Model, path: &Path, id: &str) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    if raw.close.is_none() {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    }
    if !doc.layout.markdown {
        bail!(
            InvalidInput,
            "items in source files are deleted by editing the comment; delete removes Markdown items"
        );
    }
    let mut span = doc.item_span(raw);
    // One blank line goes with it, so that no gap is left.
    if doc.text[span.end..].starts_with(doc.nl) {
        span.end += doc.nl.len();
    } else if span.start > 0 && doc.text[..span.start].ends_with(&format!("{0}{0}", doc.nl)) {
        span.start -= doc.nl.len();
    }
    let mut out = doc.text.clone();
    out.replace_range(span, "");
    let check = Doc::from_text(model, path, out.clone())?;
    if check.parsed.items.len() + 1 != doc.parsed.items.len()
        || check
            .parsed
            .items
            .iter()
            .any(|it| it.id == canonical_id(id))
    {
        bail!(
            Internal,
            "deleting {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    if out.trim().is_empty() {
        remove_file(path)?;
        return Ok(true);
    }
    doc.save_checked(&out, model, check)?;
    Ok(false)
}

/// Where [`move_item`] puts an item: next to the item with this id, or at the file's end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    Before(String),
    After(String),
    End,
}

/// What [`move_item`] removes of an item from its file: in Markdown its span with one
/// blank line, so that no gap is left; in a source file the lines from its opening to its
/// closing tag, refused when they hold more than the item and its comment markers, or end
/// a comment they do not open (or the reverse).
fn removal_span(model: &Model, doc: &Doc, raw: &RawItem) -> Result<Range<usize>> {
    let close = raw.close.clone().expect("terminated");
    if doc.layout.markdown {
        let mut span = doc.item_span(raw);
        if doc.text[span.end..].starts_with(doc.nl) {
            span.end += doc.nl.len();
        } else if span.start > 0 && doc.text[..span.start].ends_with(&format!("{0}{0}", doc.nl)) {
            span.start -= doc.nl.len();
        }
        return Ok(span);
    }
    let start = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
    let le = doc.line_end(close.end);
    let (before, after) = (&doc.text[start..raw.open.start], &doc.text[close.end..le]);
    let marker = |t: &str| t.trim().chars().all(|c| "/*#;!-".contains(c));
    let opens = before.contains("/*");
    let closes = after.contains("*/");
    if !marker(before) || !(after.trim().is_empty() || after.trim() == "*/") || opens != closes {
        bail!(
            NotAllowed,
            "item {} shares its comment or lines with other text in {}; move that text out of the comment first, or edit the file",
            crate::scan::short_id(raw.attr("id").unwrap_or_default()),
            model.rel_path(&doc.path)
        );
    }
    Ok(start..(le + 1).min(doc.text.len()))
}

/// `block` (whole lines) with `nl` line endings.
fn with_line_endings(block: &str, nl: &str) -> String {
    let lf = block.replace("\r\n", "\n");
    if nl == "\n" { lf } else { lf.replace('\n', nl) }
}

/// `text` with `block` (whole lines, ending with a line break) put where `place` says in
/// the Markdown document `doc` holds, a blank line between it and its neighbours.
fn insert_block(doc: &Doc, block: &str, place: &MoveTo) -> Result<String> {
    let nl = doc.nl;
    let block = with_line_endings(block, nl);
    let mut out = doc.text.clone();
    match place {
        MoveTo::End => {
            if !out.is_empty() {
                if !out.ends_with('\n') {
                    out.push_str(nl);
                }
                if !out.ends_with(&format!("{nl}{nl}")) {
                    out.push_str(nl);
                }
            }
            out.push_str(&block);
        }
        MoveTo::Before(id) => {
            let at = doc.item_span(doc.item(id)?).start;
            out.insert_str(at, &format!("{block}{nl}"));
        }
        MoveTo::After(id) => {
            let at = doc.item_span(doc.item(id)?).end;
            let lead = if doc.text[..at].ends_with('\n') {
                nl.to_string()
            } else {
                format!("{nl}{nl}")
            };
            out.insert_str(at, &format!("{lead}{block}"));
        }
    }
    Ok(out)
}

/// The item `raw` as a new item to render in another file type: its text as the data view
/// reads it, its attributes and field nodes, its links with their fingerprints and text.
fn as_new_item(raw: &RawItem) -> NewItem<'_> {
    NewItem {
        id: raw.attr("id").unwrap_or_default().to_string(),
        item_type: raw.attr("type").unwrap_or_default(),
        body: raw.data.clone(),
        attr_fields: (raw.attrs.iter())
            .filter(|(k, _)| k != "id" && k != "type")
            .cloned()
            .collect(),
        node_fields: (raw.fields.iter())
            .filter_map(|f| Some((f.name.clone()?, f.value.clone())))
            .collect(),
        links: (raw.links.iter())
            .filter_map(|l| {
                Some(NewLink {
                    link_type: l.link_type.clone()?,
                    target: l.target.clone()?,
                    project: l.project.clone(),
                    reviewed: l.reviewed.clone(),
                    text: l.text.clone(),
                })
            })
            .collect(),
    }
}

/// Move item `id` from the file at `from` to `to` (the same file, another, or a new one),
/// next to an item there or at its end. Between Markdown files the item's bytes move as
/// they are; into or out of a source file it is written again in the destination's
/// style from what the item holds. Before a write each file is parsed again and the move
/// refused if anything but the item would change; the caller compares the item itself.
pub fn move_item(model: &Model, from: &Path, id: &str, to: &Path, place: &MoveTo) -> Result<()> {
    let src = Doc::load(model, from)?;
    let raw = src.item(id)?.clone();
    let short = crate::scan::short_id(id);
    if raw.close.is_none() || raw.close.as_ref().is_some_and(|c| c.start == c.end) {
        bail!(
            InvalidInput,
            "item {short} is not terminated (or self-closing); fix it first"
        );
    }
    let to_ft = model.file_type_for(to).ok_or_else(|| {
        err!(
            NotAllowed,
            "{} is not a file type the model knows",
            model.rel_path(to)
        )
    })?;
    let to_markdown = to_ft.layout().markdown;
    let span = removal_span(model, &src, &raw)?;
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if rest.trim().is_empty() && from != to {
        rest.clear();
    }
    let others = |d: &Doc| -> Vec<(Option<String>, String, usize, usize)> {
        (d.parsed.items.iter())
            .filter(|it| it.raw_id.as_deref().map(canonical_id) != Some(canonical_id(id)))
            .map(|it| {
                (
                    it.raw_id.clone(),
                    it.data.clone(),
                    it.raw_fields.len(),
                    it.links.len(),
                )
            })
            .collect()
    };
    // The source without the item: nothing else changes.
    let left = Doc::from_text(model, from, rest.clone())?;
    if others(&left) != others(&src)
        || left.parsed.items.len() + 1 != src.parsed.items.len()
        || parse_problems(&left) > parse_problems(&src)
    {
        bail!(
            Internal,
            "moving {short} out of {} would change it unexpectedly",
            model.rel_path(from)
        );
    }
    if src.layout.markdown && to_markdown {
        let block = src.text[src.item_span(&raw)].to_string();
        let block = if block.ends_with('\n') {
            block
        } else {
            format!("{block}{}", src.nl)
        };
        let (dest, base, left) = if from == to {
            (left, None, None)
        } else {
            let text = if to.exists() {
                read_text(to)
                    .with_context(|| format!("cannot read {}", to.display()))?
                    .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", to.display()))?
            } else {
                String::new()
            };
            let d = Doc::from_text(model, to, text)?;
            let others = others(&d);
            (d, Some(others), Some(left))
        };
        let out = insert_block(&dest, &block, place)?;
        let check = Doc::from_text(model, to, out.clone())?;
        let moved_ok = check.item(id).is_ok()
            && check.parsed.items.len() == dest.parsed.items.len() + 1
            && others(&check) == base.unwrap_or_else(|| others(&dest))
            && parse_problems(&check) <= parse_problems(&dest);
        if !moved_ok {
            bail!(
                Internal,
                "moving {short} into {} would change it unexpectedly",
                model.rel_path(to)
            );
        }
        if from != to {
            write_source(&src, &rest, model, left)?;
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))?;
            }
            write_checked(model, to, &out, check)?;
        } else {
            src.save_checked(&out, model, check)?;
        }
        return Ok(());
    }
    // Written again in the destination's style.
    let item = as_new_item(&raw);
    let placement = match place {
        MoveTo::End => Placement::Append(to.to_path_buf()),
        MoveTo::After(a) => Placement::After {
            path: to.to_path_buf(),
            id: a.clone(),
        },
        MoveTo::Before(a) if to_markdown => Placement::Before {
            path: to.to_path_buf(),
            id: a.clone(),
        },
        MoveTo::Before(_) => bail!(
            InvalidInput,
            "into a source file, an item goes after another (`after`) or at the end (`to` alone)"
        ),
    };
    write_source(&src, &rest, model, Some(left))?;
    insert_item(model, &placement, &item)?;
    Ok(())
}

/// Where [`move_section`] puts a section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionTo {
    /// Before or after the item with this id.
    Item { id: String, after: bool },
    /// Before this heading, or after its whole section.
    Heading { text: String, after: bool },
    /// At the end of the file.
    End,
}

/// An ATX heading line's level and text (`## Brakes` → 2, "Brakes").
fn heading_of(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    let level = t.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&level) || line.len() - t.len() > 3 {
        return None;
    }
    let rest = &t[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    Some((level, rest.trim().trim_end_matches('#').trim_end()))
}

/// The section of `heading` in a Markdown document: from its line to the next heading of
/// the same or a higher level outside items and code, or to the start of an item whose
/// title is such a heading. `heading` is the heading's text, or its whole line with `#`s;
/// it must name one heading outside items.
fn section_span(model: &Model, doc: &Doc, heading: &str) -> Result<Range<usize>> {
    let items: Vec<Range<usize>> = doc.parsed.raw.iter().map(|r| doc.item_span(r)).collect();
    let in_item = |p: usize| items.iter().find(|r| r.contains(&p)).cloned();
    let want = heading.trim();
    let mut lines = Vec::new();
    let mut ls = 0;
    let mut fence = false;
    // Front matter (`---` on the first line up to the next `---`) holds no heading.
    let mut front = doc.text.trim_start_matches('\u{feff}').starts_with("---");
    // The paragraph so far (its start and text), which a setext underline (`===`, `---`)
    // makes a heading.
    let mut para: Option<(usize, String)> = None;
    while ls < doc.text.len() {
        let le = doc.line_end(ls);
        let line = doc.text[ls..le].trim_end_matches('\r');
        let line = if ls == 0 {
            line.trim_start_matches('\u{feff}')
        } else {
            line
        };
        let t = line.trim_start();
        let indent = line.len() - t.len();
        let outside = in_item(ls).is_none();
        let u = t.trim_end();
        if front {
            if ls > 0 && u == "---" {
                front = false;
            }
        } else if outside && (t.starts_with("```") || t.starts_with("~~~")) {
            fence = !fence;
            para = None;
        } else if fence {
        } else if let Some((level, text)) = heading_of(line) {
            lines.push((ls, level, text.to_string(), line.trim().to_string()));
            para = None;
        } else if !outside || u.is_empty() || indent > 3 {
            para = None;
        } else if let Some((ps, text)) = para
            .take()
            .filter(|_| u.chars().all(|c| c == '=') || u.chars().all(|c| c == '-'))
        {
            let level = if u.starts_with('=') { 1 } else { 2 };
            lines.push((ps, level, text.clone(), format!("{text}\n{u}")));
        } else if let Some((_, text)) = &mut para {
            text.push(' ');
            text.push_str(u);
        } else if !(u.starts_with(['-', '*', '+', '>', '|', '<'])
            || u.trim_start_matches(|c: char| c.is_ascii_digit()).len() < u.len()
                && u.trim_start_matches(|c: char| c.is_ascii_digit())
                    .starts_with(['.', ')']))
        {
            para = Some((ls, u.to_string()));
        }
        ls = le + 1;
    }
    let found: Vec<&(usize, usize, String, String)> = (lines.iter())
        .filter(|(at, _, text, whole)| in_item(*at).is_none() && (text == want || whole == want))
        .collect();
    let &&(start, level, _, _) = match found.as_slice() {
        [one] => one,
        [] => bail!(
            NotFound,
            "no heading '{want}' outside items in {} (`tyr doc {} --outline` lists them)",
            model.rel_path(&doc.path),
            model.rel_path(&doc.path)
        ),
        many => bail!(
            Ambiguous,
            "{} headings read '{want}' in {}; give the whole line, with its #s",
            many.len(),
            model.rel_path(&doc.path)
        ),
    };
    let end = (lines.iter())
        .filter(|(at, l, _, _)| *at > start && *l <= level)
        .map(|(at, _, _, _)| match in_item(*at) {
            Some(item) => item.start,
            None => *at,
        })
        .find(|&e| e > start)
        .unwrap_or(doc.text.len());
    Ok(start..end)
}

/// Move the section of `heading` (its heading, prose and items) from the Markdown file at
/// `from` to `to` (the same file or another, created if missing), as `place` says. Its bytes
/// move as they are; each file is parsed again and the move refused if an item would be
/// lost, split or changed.
pub fn move_section(
    model: &Model,
    from: &Path,
    heading: &str,
    to: &Path,
    place: &SectionTo,
) -> Result<()> {
    let src = Doc::load(model, from)?;
    if !src.layout.markdown {
        bail!(
            NotAllowed,
            "sections are moved in Markdown documents; {} is not one",
            model.rel_path(from)
        );
    }
    let span = section_span(model, &src, heading)?;
    let mut block = src.text[span.clone()].to_string();
    while block.ends_with(&format!("{0}{0}", src.nl)) {
        block.truncate(block.len() - src.nl.len());
    }
    if !block.ends_with('\n') {
        block.push_str(src.nl);
    }
    let mut rest = src.text.clone();
    rest.replace_range(span.clone(), "");
    if span.end == src.text.len() {
        // The last section: no blank line left at the end.
        while rest.ends_with(&format!("{0}{0}", src.nl)) {
            rest.truncate(rest.len() - src.nl.len());
        }
    }
    // Not next to what the section holds.
    if from == to {
        let inside = match place {
            SectionTo::Item { id, .. } => src
                .item(id)
                .is_ok_and(|r| span.contains(&src.item_span(r).start)),
            SectionTo::Heading { text, .. } => {
                section_span(model, &src, text).is_ok_and(|s| span.contains(&s.start))
            }
            SectionTo::End => false,
        };
        if inside {
            bail!(
                InvalidInput,
                "the section '{}' cannot be moved next to what it holds",
                heading.trim()
            );
        }
    }
    let ids = |d: &Doc| -> Vec<String> {
        let mut v: Vec<String> = d
            .parsed
            .items
            .iter()
            .filter_map(|it| it.raw_id.clone())
            .collect();
        v.sort();
        v
    };
    let left = Doc::from_text(model, from, rest.clone())?;
    let moving: Vec<String> = {
        let after = ids(&left);
        ids(&src)
            .into_iter()
            .filter(|i| !after.contains(i))
            .collect()
    };
    let dest_text = |left: &Doc| -> Result<Doc> {
        if from == to {
            return Doc::from_text(model, to, left.text.clone());
        }
        let text = if to.exists() {
            read_text(to)
                .with_context(|| format!("cannot read {}", to.display()))?
                .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", to.display()))?
        } else {
            String::new()
        };
        Doc::from_text(model, to, text)
    };
    let dest = dest_text(&left)?;
    if !dest.layout.markdown {
        bail!(
            NotAllowed,
            "a section goes into a Markdown document; {} is not one",
            model.rel_path(to)
        );
    }
    let block = with_line_endings(&block, dest.nl);
    let nl = dest.nl;
    let at = match place {
        SectionTo::End => None,
        SectionTo::Item { id, after: false } => Some(dest.item_span(dest.item(id)?).start),
        SectionTo::Item { id, after: true } => Some(dest.item_span(dest.item(id)?).end),
        SectionTo::Heading { text, after } => {
            let s = section_span(model, &dest, text)?;
            Some(if *after { s.end } else { s.start })
        }
    };
    let mut out = dest.text.clone();
    match at {
        None => {
            if !out.is_empty() {
                if !out.ends_with('\n') {
                    out.push_str(nl);
                }
                if !out.ends_with(&format!("{nl}{nl}")) {
                    out.push_str(nl);
                }
            }
            out.push_str(&block);
        }
        Some(at) => {
            let lead = if at == 0 || out[..at].ends_with(&format!("{nl}{nl}")) {
                String::new()
            } else if out[..at].ends_with('\n') {
                nl.to_string()
            } else {
                format!("{nl}{nl}")
            };
            let trail = if at >= out.len() { "" } else { nl };
            out.insert_str(at, &format!("{lead}{block}{trail}"));
        }
    }
    let check = Doc::from_text(model, to, out.clone())?;
    let mut expected = ids(&dest);
    expected.extend(moving.iter().cloned());
    expected.sort();
    if ids(&check) != expected || parse_problems(&check) > parse_problems(&dest) {
        bail!(
            Internal,
            "moving the section '{}' into {} would change its items unexpectedly",
            heading.trim(),
            model.rel_path(to)
        );
    }
    if from != to {
        write_source(&src, &rest, model, Some(left))?;
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        write_checked(model, to, &out, check)?;
    } else {
        src.save_checked(&out, model, check)?;
    }
    Ok(())
}

/// Write what is left of a source file after an item left it; an emptied file is removed.
fn write_source(src: &Doc, rest: &str, model: &Model, left: Option<Doc>) -> Result<()> {
    if rest.trim().is_empty() {
        remove_file(&src.path)?;
        return Ok(());
    }
    match left {
        Some(left) => src.save_checked(rest, model, left),
        None => src.save(rest),
    }
}

/// The 1-based line of an item's open tag.
/// The new item as `check` (the file with it written) reads it: whole, with every link, and
/// with no more parse problems in the file than the `before` it had. A tag in the given
/// text, outside `code`, would end or start an item there.
fn written<'a>(
    model: &Model,
    check: &'a Doc,
    item: &NewItem,
    before: usize,
) -> Result<&'a RawItem> {
    let Ok(it) = check.item(&item.id) else {
        let rel = model.rel_path(&check.path);
        bail!(
            NotAllowed,
            "the new item would be read as part of another: {rel} has an item without \
             </tyr-item> (`tyr check {rel}` shows where); close it first"
        );
    };
    if it.links.len() > item.links.len() {
        bail!(
            InvalidInput,
            "the item's text holds a <tyr-link> tag; give links with `link` (`--link` on the \
             command line), or write the tag as code, between backticks"
        );
    }
    if parse_problems(check) > before || it.links.len() != item.links.len() {
        bail!(
            InvalidInput,
            "the item's text holds a tyr tag (such as `</tyr-item>`), which would end or start \
             an item there; write it as code, between backticks"
        );
    }
    Ok(it)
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

fn open_line(text: &str, it: &RawItem) -> usize {
    text[..it.open.start].matches('\n').count() + 1
}

// ---------------------------------------------------------------------------------------------
// Links

pub fn add_link(
    model: &Model,
    path: &Path,
    from_id: &str,
    link_type: &str,
    target: &str,
) -> Result<()> {
    add_link_to(
        model,
        path,
        from_id,
        &NewLink {
            link_type: link_type.to_string(),
            target: target.to_string(),
            project: None,
            reviewed: None,
            text: None,
        },
    )
}

/// Add a link to an item: its `project` is the id of the target's project when it is
/// another one, `reviewed` the target's fingerprint, `text` what goes between the tags.
pub fn add_link_to(model: &Model, path: &Path, from_id: &str, link: &NewLink) -> Result<()> {
    let (link_type, target) = (link.link_type.as_str(), link.target.as_str());
    let doc = Doc::load(model, path)?;
    let it = doc.item(from_id)?;
    let Some(close) = it.close.clone() else {
        bail!(
            NotAllowed,
            "item {} is not terminated",
            crate::scan::short_id(from_id)
        );
    };
    if close.start == close.end {
        bail!(
            NotAllowed,
            "item {} is self-closing (<tyr-item .../>); give it a body and </tyr-item> first",
            crate::scan::short_id(from_id)
        );
    }
    let tag = link_tag_to(
        link_type,
        target,
        link.project.as_deref(),
        link.reviewed.as_deref(),
        link.text.as_deref(),
    );
    // In a Markdown tag block, into the close tag's block; elsewhere after the last link.
    let fenced = doc.layout.markdown && doc.block_at(close.start).is_some();
    let place = match it.links.iter().max_by_key(|l| l.span.end) {
        Some(l) if !fenced => Place::After(l.span.clone()),
        _ => Place::Close,
    };
    let out = insert_node(&doc, it, &tag, place);
    finish_link(model, path, &doc, out, from_id, link_type, target)
}

/// Where a new node goes among an item's nodes.
enum Place {
    /// On the line after this node, when it ends its line.
    After(Range<usize>),
    /// On the line before this node, when it starts its line.
    Before(Range<usize>),
    /// Above the item's close tag.
    Close,
}

/// The file's text with node `tag` (a `<tyr-link>` or `<tyr-field>`) added to item `it`
/// at `place`, written in the item's own style, so that an edit never mixes styles in an
/// item. A place that does not fit the layout falls back to above the close tag.
fn insert_node(doc: &Doc, it: &crate::parse::RawItem, tag: &str, place: Place) -> String {
    let close = it.close.clone().expect("checked by the caller");
    let nl = doc.nl;
    let mut out = doc.text.clone();
    let visible = doc.layout.markdown && doc.text[..close.start].ends_with('`');
    let shown = if visible {
        code_span(tag)
    } else {
        tag.to_string()
    };
    match place {
        Place::After(span) => {
            let le = doc.line_end(span.end);
            if doc.scan_view[span.end..le].trim().is_empty() {
                let (ls, first) = doc.line_info(span.start);
                let prefix = doc.prefix(ls, first);
                // Visible tags are separated by a blank line.
                let blank = if visible {
                    format!("{nl}{}", prefix.trim_end())
                } else {
                    String::new()
                };
                out.insert_str(le, &format!("{blank}{nl}{prefix}{shown}"));
                return out;
            }
        }
        Place::Before(span) => {
            let (ls, first) = doc.line_info(span.start);
            if first == span.start {
                let prefix = doc.prefix(ls, first);
                let blank = if visible {
                    format!("{}{nl}", prefix.trim_end())
                } else {
                    String::new()
                };
                out.insert_str(ls, &format!("{prefix}{shown}{nl}{blank}"));
                return out;
            }
        }
        Place::Close => {}
    }
    if doc.layout.markdown && doc.block_at(close.start).is_some() {
        // In the close tag's tag block, on the line before it.
        let (ls, first) = doc.line_info(close.start);
        let indent = doc.prefix(ls, first);
        out.insert_str(close.start, &format!("{tag}{nl}{indent}"));
        return out;
    }
    let (ls, first) = doc.line_info(close.start);
    if first == close.start {
        // Above the close tag. Code-span tags go before any blank lines that precede it,
        // so the blank line that sets `</tyr-item>` apart is kept; plain Markdown tags join
        // the close tag, as new items write them.
        let prefix = doc.prefix(ls, first);
        let mut at = ls;
        let plain_markdown = doc.layout.markdown && !visible;
        while at > it.open.end && !plain_markdown {
            let pls = doc.text[..at - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
            if pls < it.open.end || !doc.scan_view[pls..at].trim().is_empty() {
                break;
            }
            at = pls;
        }
        let mut insert = String::new();
        // Plain tags follow each other without blank lines; anything else is set apart.
        if doc.layout.markdown && at > 0 {
            let pls = doc.text[..at - 1].rfind('\n').map(|p| p + 1).unwrap_or(0);
            let prev = doc.text[pls..at].trim();
            let after_plain_tag = prev.starts_with("<tyr-") || prev.starts_with("</tyr-");
            if !prev.is_empty() && (visible || !after_plain_tag) {
                insert.push_str(nl);
            }
        }
        insert.push_str(&prefix);
        insert.push_str(&shown);
        insert.push_str(nl);
        if at == ls && visible {
            // No blank line before `</tyr-item>` yet: add one.
            insert.push_str(nl);
        }
        out.insert_str(at, &insert);
    } else {
        // Text before the close tag on the same line: break the line.
        let prefix = doc.prefix_at(it.open.start);
        out.insert_str(close.start, &format!("{nl}{prefix}{shown}{nl}{prefix}"));
    }
    out
}

/// Check that the new link parses back, then write.
fn finish_link(
    model: &Model,
    path: &Path,
    doc: &Doc,
    out: String,
    from_id: &str,
    link_type: &str,
    target: &str,
) -> Result<()> {
    let check = Doc::from_text(model, path, out.clone())?;
    let new = check.item(from_id)?;
    if !new.links.iter().any(|l| {
        l.link_type.as_deref() == Some(link_type)
            && l.target.as_deref().map(canonical_id) == Some(canonical_id(target))
    }) {
        bail!(Internal, "internal error: the new link did not parse back");
    }
    doc.save_checked(&out, model, check)
}

/// Remove links of `link_type` (or any type, if `None`) from `from_id` to `target`.
/// Returns the link types removed.
pub fn remove_link(
    model: &Model,
    path: &Path,
    from_id: &str,
    link_type: Option<&str>,
    target: &str,
) -> Result<Vec<String>> {
    let doc = Doc::load(model, path)?;
    let it = doc.item(from_id)?;
    let target = canonical_id(target);
    let mut spans: Vec<(Range<usize>, String)> = it
        .links
        .iter()
        .filter(|l| {
            l.target.as_deref().map(canonical_id).as_deref() == Some(target.as_str())
                && link_type.is_none_or(|t| l.link_type.as_deref() == Some(t))
        })
        .map(|l| (l.span.clone(), l.link_type.clone().unwrap_or_default()))
        .collect();
    if spans.is_empty() {
        return Ok(Vec::new());
    }
    spans.sort_by_key(|(r, _)| r.start);
    let removed: Vec<String> = spans.iter().map(|(_, t)| t.clone()).collect();

    // What to remove: a tag block left with nothing but removed tags goes whole, fences
    // included; other links go one by one.
    let mut units: Vec<Range<usize>> = Vec::new();
    let mut done: Vec<bool> = vec![false; spans.len()];
    for b in &doc.tag_blocks {
        let inside: Vec<usize> = (0..spans.len())
            .filter(|&k| b.contains(&spans[k].0.start))
            .collect();
        if inside.is_empty() {
            continue;
        }
        let mut rest = doc.text[b.clone()].to_string();
        for &k in &inside {
            let r = &spans[k].0;
            rest.replace_range(r.start - b.start..r.end - b.start, &" ".repeat(r.len()));
        }
        if rest.trim().is_empty() {
            let (open, close) = doc.fence_lines(b);
            units.push(open.start..close.end);
            inside.iter().for_each(|&k| done[k] = true);
        }
    }
    let mut singles: Vec<Range<usize>> = (0..spans.len())
        .filter(|&k| !done[k])
        .map(|k| spans[k].0.clone())
        .collect();
    // From the end of the file, so earlier offsets stay valid.
    let mut all: Vec<(Range<usize>, bool)> = units.into_iter().map(|r| (r, true)).collect();
    all.extend(singles.drain(..).map(|r| (r, false)));
    all.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));

    let mut out = doc.text.clone();
    for (span, whole_block) in all {
        if whole_block {
            out.replace_range(span.clone(), "");
            collapse_blank_lines(&mut out, span.start);
            continue;
        }
        let (ls, first) = doc.line_info(span.start);
        let le = doc.line_end(span.end);
        let after_blank = doc.scan_view[span.end..le].trim().is_empty();
        if first == span.start && after_blank {
            // The node is alone on its line(s): remove the whole lines.
            let end = if le < out.len() { le + 1 } else { le };
            out.replace_range(ls..end, "");
            // In Markdown, do not leave two blank lines where the link was between blank
            // lines.
            if doc.layout.markdown {
                collapse_blank_lines(&mut out, ls);
            }
        } else {
            out.replace_range(span.clone(), "");
        }
    }
    // The item keeps all but the links removed, and the file its other items.
    let check = Doc::from_text(model, path, out.clone())?;
    let kept = |d: &Doc| d.item(from_id).map(|it| it.links.len()).ok();
    if kept(&check) != kept(&doc).map(|n| n - removed.len())
        || check.parsed.items.len() != doc.parsed.items.len()
    {
        bail!(
            Internal,
            "removing a link from {} would change {} unexpectedly",
            crate::scan::short_id(from_id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(removed)
}

/// When the lines before and at `ls` (a line start) are both blank, remove the one at `ls`.
fn collapse_blank_lines(out: &mut String, ls: usize) {
    if ls > 0
        && ls < out.len()
        && Doc::blank_line(out, out[..ls - 1].rfind('\n').map(|p| p + 1).unwrap_or(0))
        && Doc::blank_line(out, ls)
    {
        let next = out[ls..]
            .find('\n')
            .map(|p| ls + p + 1)
            .unwrap_or(out.len());
        out.replace_range(ls..next, "");
    }
}

// ---------------------------------------------------------------------------------------------
// Tag style

/// Rewrite the tags of Markdown items whose style differs from the file type's `tags`
/// setting. `fenced`: each group of tags that follow each other becomes one tag block (a
/// ```` ```xml tyr ```` fence, one tag per line); `hidden`: plain tags. Code spans (the
/// style before fences) are rewritten either way, and so is the document's `<tyr-doc>`
/// (a tag block of its own). Every attribute stays as written. Returns what it rewrote.
pub fn convert_tags(model: &Model, path: &Path) -> Result<Restyled> {
    let doc = Doc::load(model, path)?;
    if !doc.layout.markdown {
        return Ok(Restyled::default());
    }
    let want = doc.tags;
    let off = |d: &Doc, raw: &RawItem| {
        raw.convertible(&d.text) && !raw.written_style(&d.text, &d.views()).is(want)
    };
    // The document's `<tyr-doc>` follows the same style.
    let doc_off = |d: &Doc| {
        d.parsed.doc.as_ref().is_some_and(|t| {
            t.convertible(&d.text) && !t.written_style(&d.text, &d.views()).is(want)
        })
    };
    let count = doc.parsed.raw.iter().filter(|r| off(&doc, r)).count();
    let tag_off = doc_off(&doc);
    if count == 0 && !tag_off {
        return Ok(Restyled::default());
    }

    // 1. Unwrap: tags of those items (and the document's tag) become plain, wherever they
    // are.
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let doc_span = (doc.parsed.doc.as_ref())
        .filter(|_| tag_off)
        .map(|t| t.span.clone());
    let spans = (doc.parsed.raw.iter().filter(|r| off(&doc, r)))
        .flat_map(|r| r.tag_spans())
        .chain(doc_span);
    for span in spans {
        if let Some(b) = doc.block_at(span.start) {
            if !blocks.contains(&b) {
                blocks.push(b);
            }
        } else if doc.text[..span.start].ends_with('`') {
            edits.push(to_plain(&doc, span));
        }
    }
    for b in &blocks {
        let (open, close) = doc.fence_lines(b);
        edits.push((open, String::new()));
        if !close.is_empty() {
            edits.push((close, String::new()));
        }
    }
    let mut out = apply_edits(&doc.text, edits);

    // 2. Wrap: for `fenced`, each group of an item's tags becomes one tag block, and the
    // document's tag one of its own. Those whose block was shared with an unwrapped one are
    // wrapped again here too.
    if want == TagStyle::Fenced {
        let plain = Doc::from_text(model, path, out.clone())?;
        let views = plain.views();
        let mut groups: Vec<Vec<Range<usize>>> = Vec::new();
        for raw in &plain.parsed.raw {
            if !raw.convertible(&plain.text) || raw.written_style(&plain.text, &views).is(want) {
                continue;
            }
            groups.extend(tag_groups(&plain.text, raw));
        }
        // The document's tag joins a group of tags right next to it (they shared a block),
        // else it gets a block of its own.
        if let Some(t) = &plain.parsed.doc
            && t.convertible(&plain.text)
            && !t.written_style(&plain.text, &views).is(want)
        {
            let near = |a: usize, b: usize| plain.text[a..b].trim().is_empty();
            let span = t.span.clone();
            match groups.iter_mut().find(|g| {
                (g[0].start >= span.end && near(span.end, g[0].start))
                    || (g[g.len() - 1].end <= span.start && near(g[g.len() - 1].end, span.start))
            }) {
                Some(g) => {
                    g.push(span);
                    g.sort_by_key(|r| r.start);
                }
                None => groups.push(vec![span]),
            }
        }
        let edits = groups.iter().map(|g| wrap_group(&plain, g)).collect();
        out = apply_edits(&plain.text, edits);
    }

    // The items and the document's tag must read back exactly as before, only in the other
    // style.
    let check = Doc::from_text(model, path, out.clone())?;
    let same_doc =
        doc.parsed.doc.as_ref().map(|t| &t.attrs) == check.parsed.doc.as_ref().map(|t| &t.attrs);
    if !same_items(&doc.parsed, &check.parsed)
        || !same_doc
        || check.parsed.raw.iter().any(|r| off(&check, r))
        || doc_off(&check)
    {
        bail!(
            Internal,
            "internal error: rewriting the tags of {} did not read back the same items",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(Restyled {
        items: count,
        doc: tag_off,
    })
}

/// What [`convert_tags`] rewrote in a file.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Restyled {
    /// Items whose tags it rewrote.
    pub items: usize,
    /// Whether it rewrote the document's `<tyr-doc>`.
    pub doc: bool,
}

/// Whether two scans of a file hold the same items: ids, types, text, fields (as written)
/// and links, in order.
fn same_items(a: &FileScan, b: &FileScan) -> bool {
    a.items.len() == b.items.len()
        && a.items.iter().zip(&b.items).all(|(x, y)| {
            x.raw_id == y.raw_id
                && x.item_type == y.item_type
                && x.obsolete == y.obsolete
                && x.data == y.data
                && x.raw_fields
                    .iter()
                    .map(|f| (&f.name, &f.value, f.node))
                    .eq(y.raw_fields.iter().map(|f| (&f.name, &f.value, f.node)))
                && x.links
                    .iter()
                    .map(|l| (&l.link_type, &l.target))
                    .eq(y.links.iter().map(|l| (&l.link_type, &l.target)))
        })
}

// ---------------------------------------------------------------------------------------------
// References

/// Whether `t` holds a tyr tag other than a reference or a list: text written into an item
/// or into prose may name items (`<tyr-ref>`, `<tyr-list>`), but not make items, fields or
/// links.
fn has_structure_tags(t: &str) -> bool {
    t.match_indices("<").any(|(i, _)| {
        let rest = t[i + 1..].strip_prefix('/').unwrap_or(&t[i + 1..]);
        rest.strip_prefix("tyr-").is_some_and(|name| {
            !["ref", "list", "query", "table"].iter().any(|ok| {
                name.strip_prefix(ok).is_some_and(|after| {
                    after.is_empty()
                        || after
                            .starts_with(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')
                })
            })
        })
    })
}

/// Rewrite references in the file as `fixes` say: the content of each (a self-closing one
/// gets a closing tag), and the target of one written by key. Every other byte stays; the
/// result must read back with the same items, apart from their references. Returns the
/// number of references rewritten.
pub fn update_refs(model: &Model, path: &Path, fixes: &[crate::refs::RefFix]) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let conflict = || {
        err!(
            Conflict,
            "the references in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    for f in fixes {
        let raw = doc.parsed.raw_refs.get(f.nth).ok_or_else(conflict)?;
        match &raw.content {
            // Nothing to hold (a row of a table): `<tyr-ref target="…"/>`.
            Some(_) if f.content.is_empty() => {
                edits.push((raw.open.end - 1..raw.span.end, "/>".to_string()))
            }
            Some(c) => edits.push((c.clone(), f.content.clone())),
            None if f.content.is_empty() => {}
            None => {
                // `<tyr-ref target="…" />` → `<tyr-ref target="…">content</tyr-ref>`
                let tag = &doc.text[raw.open.clone()];
                let body = tag.strip_suffix("/>").ok_or_else(conflict)?;
                let start = raw.open.start + body.trim_end().len();
                edits.push((start..raw.open.end, format!(">{}</tyr-ref>", f.content)));
            }
        }
        if let Some(id) = &f.target {
            let (attrs, _) =
                crate::parse::attr_spans(&doc.scan_view, raw.open.clone()).ok_or_else(conflict)?;
            let a = attrs
                .iter()
                .find(|a| a.name == "target")
                .ok_or_else(conflict)?;
            edits.push((a.span.clone(), format!("target=\"{id}\"")));
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let strip = |s: &FileScan| -> Vec<String> {
        s.items
            .iter()
            .map(|it| crate::refs::without_refs(&it.data).into_owned())
            .collect()
    };
    let read_back = check.parsed.raw_refs.len() == doc.parsed.raw_refs.len()
        && fixes.iter().all(|f| {
            check.parsed.refs[f.nth]
                .content
                .as_deref()
                .unwrap_or_default()
                == f.content
        })
        && strip(&doc.parsed) == strip(&check.parsed)
        && doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the references in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Rewrite links in the file as `fixes` say (see [`crate::linktext::fixes`]): the target of
/// one written by key becomes the id (with `project="…"` for another project's item), and
/// the text between the tags becomes the target's key (a self-closing link gets a closing
/// tag). Every other byte stays; the result must read back with the same items and links.
/// Returns the number of links rewritten.
pub fn update_links(
    model: &Model,
    path: &Path,
    fixes: &[crate::linktext::LinkFix],
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let conflict = || {
        err!(
            Conflict,
            "the links in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for f in fixes {
        let raw = doc.item(&f.item)?.links.get(f.nth).ok_or_else(conflict)?;
        if let Some((id, project)) = &f.target {
            let (attrs, _) =
                crate::parse::attr_spans(&doc.scan_view, raw.open.clone()).ok_or_else(conflict)?;
            let a = attrs
                .iter()
                .find(|a| a.name == "target")
                .ok_or_else(conflict)?;
            let project = project
                .as_ref()
                .map(|p| format!(" project=\"{}\"", crate::parse::escape_attr(p)))
                .unwrap_or_default();
            edits.push((a.span.clone(), format!("target=\"{id}\"{project}")));
        }
        if let Some(text) = &f.text {
            match &raw.content {
                Some(c) => edits.push((c.clone(), text.clone())),
                None => {
                    // `<tyr-link … />` → `<tyr-link …>KEY</tyr-link>`
                    let tag = &doc.text[raw.open.clone()];
                    let body = tag.strip_suffix("/>").ok_or_else(conflict)?;
                    let start = raw.open.start + body.trim_end().len();
                    edits.push((start..raw.open.end, format!(">{text}</tyr-link>")));
                }
            }
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let read_back = doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            })
        && fixes.iter().all(|f| {
            check
                .item(&f.item)
                .ok()
                .and_then(|it| it.links.get(f.nth))
                .is_some_and(|l| {
                    f.target
                        .as_ref()
                        .is_none_or(|(id, _)| l.target.as_deref() == Some(id))
                        && f.text.as_ref().is_none_or(|t| l.text.as_ref() == Some(t))
                })
        });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the links in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Rewrite the text of the queries named by `fixes` (see [`crate::refs::query_fixes`]) in
/// the file at `path`: one row per line, each with the prefix a wrapped opening tag there
/// continues with (the comment's marker, a blockquote's `>`), and in Markdown a blank line
/// after the opening tag and before the closing one, so that the rows render as a list. The rest of the file keeps every byte. Returns how
/// many queries were rewritten.
pub fn update_queries(
    model: &Model,
    path: &Path,
    fixes: &[crate::refs::QueryFix],
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let nl = doc.nl;
    let conflict = || {
        err!(
            Conflict,
            "the queries in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for f in fixes {
        let raw = doc.parsed.raw_queries.get(f.nth).ok_or_else(conflict)?;
        // As a wrapped tag continues: the comment's marker (never code or a block opener
        // before the tag), a blockquote's `>`, the indentation.
        // Taken where the line's first tag starts: the list's tag may open the line.
        let ls = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
        let first = doc.scan_view[ls..raw.open.start]
            .find("<tyr-")
            .map_or(raw.open.start, |p| ls + p);
        let prefix = doc.lines().continuation_prefix(first);
        let blank = prefix.trim_end();
        let content = if f.lines.is_empty() {
            String::new()
        } else if doc.layout.markdown {
            let rows: Vec<String> = f.lines.iter().map(|l| format!("{prefix}{l}")).collect();
            format!("{nl}{blank}{nl}{}{nl}{blank}{nl}{prefix}", rows.join(nl))
        } else {
            let rows: Vec<String> = f.lines.iter().map(|l| format!("{prefix}{l}")).collect();
            format!("{nl}{}{nl}{prefix}", rows.join(nl))
        };
        match &raw.content {
            Some(_) if content.is_empty() => {
                edits.push((raw.open.end - 1..raw.span.end, "/>".to_string()))
            }
            Some(c) => edits.push((c.clone(), content)),
            None if content.is_empty() => {}
            None => {
                // `<tyr-query q="…"/>` → `<tyr-query q="…">rows</tyr-query>`
                let tag = &doc.text[raw.open.clone()];
                let body = tag.strip_suffix("/>").ok_or_else(conflict)?;
                let start = raw.open.start + body.trim_end().len();
                edits.push((start..raw.open.end, format!(">{content}</tyr-query>")));
            }
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let strip = |s: &FileScan| -> Vec<String> {
        s.items
            .iter()
            .map(|it| crate::refs::without_contents(&it.data).into_owned())
            .collect()
    };
    let read_back = check.parsed.raw_queries.len() == doc.parsed.raw_queries.len()
        && fixes.iter().all(|f| {
            check.parsed.queries[f.nth]
                .content
                .as_deref()
                .unwrap_or_default()
                == f.lines
        })
        && strip(&doc.parsed) == strip(&check.parsed)
        && check.parsed.raw_refs.len() == doc.parsed.raw_refs.len()
        && doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the queries in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Rewrite the text of the tables named by `fixes` (see [`crate::refs::table_fixes`]) in
/// the file at `path`: after the table's last child up to its closing tag, one line each,
/// with the prefix a wrapped opening tag there continues with, and in Markdown a blank
/// line before and after so that the pipe table renders. The rest of the file keeps every
/// byte. Returns how many tables were rewritten.
pub fn update_tables(model: &Model, path: &Path, fixes: &[crate::refs::TableFix]) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let nl = doc.nl;
    let conflict = || {
        err!(
            Conflict,
            "the tables in {} changed while tyr read them; run `tyr check --fix` again",
            path.display()
        )
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for f in fixes {
        let raw = doc.parsed.raw_lists.get(f.nth).ok_or_else(conflict)?;
        if raw.columns.is_none() {
            return Err(conflict());
        }
        let ls = doc.text[..raw.open.start].rfind('\n').map_or(0, |p| p + 1);
        let first = doc.scan_view[ls..raw.open.start]
            .find("<tyr-")
            .map_or(raw.open.start, |p| ls + p);
        let prefix = doc.lines().continuation_prefix(first);
        let blank = prefix.trim_end();
        // A fence's padding lines are blank comment lines.
        let rows: Vec<String> = f
            .lines
            .iter()
            .map(|l| match l.is_empty() {
                true => blank.to_string(),
                false => format!("{prefix}{l}"),
            })
            .collect();
        let content = if f.lines.is_empty() {
            format!("{nl}{prefix}")
        } else if doc.layout.markdown {
            format!("{nl}{blank}{nl}{}{nl}{blank}{nl}{prefix}", rows.join(nl))
        } else {
            format!("{nl}{}{nl}{prefix}", rows.join(nl))
        };
        if raw.close.is_empty() {
            // Self-closing: the rows go between it, written paired, and its closing tag.
            let tag = &doc.text[raw.open.clone()];
            let body = tag.strip_suffix("/>").ok_or_else(conflict)?.trim_end();
            edits.push((raw.open.clone(), format!("{body}>{content}</tyr-table>")));
        } else {
            edits.push((raw.children_end..raw.close.start, content));
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let strip = |s: &FileScan| -> Vec<String> {
        s.items
            .iter()
            .map(|it| crate::refs::without_contents(&it.data).into_owned())
            .collect()
    };
    let read_back = check.parsed.raw_lists.len() == doc.parsed.raw_lists.len()
        && fixes
            .iter()
            .all(|f| check.parsed.lists[f.nth].content == crate::refs::compared(&f.lines))
        && strip(&doc.parsed) == strip(&check.parsed)
        && check.parsed.raw_refs.len() == doc.parsed.raw_refs.len()
        && check.parsed.raw_queries.len() == doc.parsed.raw_queries.len()
        && doc.parsed.items.len() == check.parsed.items.len()
        && doc
            .parsed
            .items
            .iter()
            .zip(&check.parsed.items)
            .all(|(a, b)| {
                a.raw_id == b.raw_id
                    && a.raw_fields.len() == b.raw_fields.len()
                    && a.links.len() == b.links.len()
            });
    if !read_back {
        bail!(
            Internal,
            "internal error: rewriting the tables in {} did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(fixes.len())
}

/// Where [`add_refs`] writes: into an item's text, or into a document's text outside items.
pub enum RefHost<'a> {
    Item(&'a str),
    Document,
}

/// How [`add_refs`] writes: in place of a mention, or into a list.
pub enum RefPlace<'a> {
    /// Replace this text, which must stand once in the host's text outside tags and code,
    /// as a word of its own, with the one reference.
    Mention(&'a str),
    /// Add the references (and queries) to the host's last `<tyr-list>`, or to a new list
    /// at the end of its text.
    List,
    /// Add them to a `<tyr-table>`: a new one with these columns, else the host's last
    /// table, else a new one with `key, title`.
    Table(Option<&'a str>),
}

/// The host's text for [`add_refs`]: its region of the file, the item's index (`None` for
/// a document), and the spans in the region that are not text a reference may replace.
struct HostText {
    region: Range<usize>,
    host_index: Option<usize>,
    not_text: Vec<Range<usize>>,
}

fn host_text(doc: &Doc, host: &RefHost, path: &Path) -> Result<HostText> {
    let (region, host_index) = host_region(doc, host, path)?;
    let mut not_text = not_text_common(doc);
    for (k, raw) in doc.parsed.raw.iter().enumerate() {
        if Some(k) == host_index {
            not_text.extend(raw.tag_spans());
        } else {
            let end = raw.close.as_ref().map_or(raw.open.end, |c| c.end);
            not_text.push(raw.open.start..end);
        }
    }
    Ok(HostText {
        region,
        host_index,
        not_text,
    })
}

/// The host's region of the file, and the item's index (`None` for a document).
fn host_region(doc: &Doc, host: &RefHost, path: &Path) -> Result<(Range<usize>, Option<usize>)> {
    Ok(match host {
        RefHost::Item(id) => {
            let raw = doc.item(id)?;
            let Some(close) = raw.close.clone() else {
                bail!(InvalidInput, "the item is not terminated; fix it first");
            };
            let k = doc
                .parsed
                .raw
                .iter()
                .position(|r| std::ptr::eq(r, raw))
                .expect("found");
            (raw.open.end..close.start, Some(k))
        }
        RefHost::Document => {
            if !doc.layout.markdown {
                bail!(
                    NotAllowed,
                    "{} is not Markdown: references outside items go in a Markdown document; write it in an item's text instead",
                    path.display()
                );
            }
            (0..doc.text.len(), None)
        }
    })
}

/// The spans of a file that are not text a reference may replace, whatever the host: tag
/// blocks, references, queries, tables, list tags, the `<tyr-doc>` tag, links and
/// addresses, and headings. Items' tags are the host's to add.
fn not_text_common(doc: &Doc) -> Vec<Range<usize>> {
    let mut not_text: Vec<Range<usize>> = Vec::new();
    for b in &doc.tag_blocks {
        // The fences around a tag block, with its content.
        let from = doc.text[..b.start.saturating_sub(1)]
            .rfind('\n')
            .map_or(0, |p| p + 1);
        let to = doc.line_end(b.end);
        not_text.push(from..to);
    }
    not_text.extend(doc.parsed.raw_refs.iter().map(|r| r.span.clone()));
    // A query, its attributes and the rows tyr wrote; a table, whole.
    not_text.extend(doc.parsed.raw_queries.iter().map(|q| q.span.clone()));
    not_text.extend(
        doc.parsed
            .raw_lists
            .iter()
            .filter(|l| l.columns.is_some())
            .map(|l| l.open.start..l.close.end),
    );
    not_text.extend(
        doc.parsed
            .raw_lists
            .iter()
            .flat_map(|l| [l.open.clone(), l.close.clone()]),
    );
    if let Some(d) = &doc.parsed.doc {
        not_text.push(d.span.clone());
    }
    // Links (their label and address), autolinks and bare addresses: a reference there
    // would nest links or break the address.
    not_text.extend((crate::markdown::LINKS.find_iter(&doc.scan_view)).map(|m| m.range()));
    // Headings: a reference there would change the heading's anchor.
    let mut ls = 0;
    while ls < doc.text.len() {
        let le = doc.line_end(ls);
        let line = doc.scan_view[ls..le].trim_start();
        if line.starts_with('#') && line.trim_start_matches('#').starts_with([' ', '\t']) {
            not_text.push(ls..le);
        }
        ls = le + 1;
    }
    not_text
}

/// What else in a Markdown file is not prose, for keys written as plain text: front matter,
/// HTML comments and tags (autolinks among them), link reference definitions and shortcut
/// links (`[KEY]`), indented code and setext headings. `tyr ref` names its mention; the
/// plain-key fix rewrites without asking, so it leaves out more.
fn not_prose(doc: &Doc) -> Vec<Range<usize>> {
    static HTML: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(?s)<!--.*?-->|</?[A-Za-z][^<>\n]*>|\[[^\]\n]*\]").expect("valid regex")
    });
    let text = &doc.scan_view;
    let mut out: Vec<Range<usize>> = HTML.find_iter(text).map(|m| m.range()).collect();
    // Front matter: `---` on the first line, to the next `---` line.
    if let Some(rest) = text.strip_prefix("---")
        && rest.starts_with(['\n', '\r'])
        && let Some(end) = rest.find("\n---")
    {
        out.push(0..3 + end + 4);
    }
    let lines: Vec<(usize, usize)> = {
        let mut v = Vec::new();
        let mut ls = 0;
        while ls < text.len() {
            let le = doc.line_end(ls);
            v.push((ls, le));
            ls = le + 1;
        }
        v
    };
    let blank = |(s, e): (usize, usize)| text[s..e].trim().is_empty();
    let mut code = false;
    for (n, &(s, e)) in lines.iter().enumerate() {
        let line = text[s..e].trim_end_matches('\r');
        let t = line.trim_start();
        let indent = line.len() - t.len();
        // Link reference definition: `[label]: address "title"`.
        if indent <= 3 && t.starts_with('[') && t.contains("]:") {
            out.push(s..e);
        }
        // Indented code: after a blank line (or more code), not a list item.
        let list = t.starts_with(['-', '*', '+'])
            || t.chars().take_while(char::is_ascii_digit).count() > 0;
        let prev_blank = n == 0 || blank(lines[n - 1]);
        code = !t.is_empty()
            && (line.starts_with('\t') || indent >= 4)
            && !list
            && (prev_blank || code);
        if code {
            out.push(s..e);
        }
        // Setext heading: a line of text above `===` or `---`.
        if n > 0
            && !prev_blank
            && t.len() >= 2
            && indent <= 3
            && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-'))
        {
            out.push(lines[n - 1].0..e);
        }
    }
    out
}

/// Where `text` stands in the host's text as a word of its own.
fn mention_hits(
    doc: &Doc,
    region: &Range<usize>,
    not_text: &[Range<usize>],
    text: &str,
) -> Vec<Range<usize>> {
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
    doc.scan_view[region.clone()]
        .match_indices(text)
        .map(|(i, m)| region.start + i..region.start + i + m.len())
        .filter(|r| !not_text.iter().any(|t| t.start < r.end && r.start < t.end))
        .filter(|r| {
            !word(doc.scan_view[..r.start].chars().next_back())
                && !word(doc.scan_view[r.end..].chars().next())
        })
        .collect()
}

/// How often `text` is mentioned in `host` as [`add_refs`] finds mentions: what can become
/// a reference (once).
pub fn mention_count(model: &Model, path: &Path, host: RefHost, text: &str) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let h = host_text(&doc, &host, path)?;
    Ok(mention_hits(&doc, &h.region, &h.not_text, text).len())
}

/// A key of this project's item written as plain text where a reference could stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlainKey {
    /// Byte range of the key in the file.
    pub span: Range<usize>,
    /// Line and column (1-based, the column in characters) of the key.
    pub line: usize,
    pub col: usize,
    /// The key as written.
    pub key: String,
    /// The id of the item whose text holds it; `None` in a document's prose.
    pub host: Option<String>,
    /// How often the key stands as plain text in the same host's text.
    pub mentions: usize,
}

/// The keys of `keys` (key → the item's id) written as plain text in the file at `path`,
/// in file order: in the texts of items that are not obsolete and, in Markdown, in the
/// prose between items, where [`add_refs`] could write a reference and nothing else reads
/// the word (not in tags, code, links, addresses, paths, HTML, front matter, headings or
/// references); an item's own key in its own text is left out. A key is a word as
/// [`add_refs`] reads a mention: letters, digits, `_` and `-` (a trailing `-` is not part
/// of it).
pub fn plain_keys(
    model: &Model,
    path: &Path,
    keys: &std::collections::HashMap<&str, &str>,
) -> Result<Vec<PlainKey>> {
    if !mentions_a_key(path, keys)? {
        return Ok(Vec::new());
    }
    let doc = Doc::load(model, path)?;
    Ok(plain_keys_in(&doc, keys))
}

/// [`plain_keys`] in `text`, the file at `path` as it was read.
pub fn plain_keys_of(
    model: &Model,
    path: &Path,
    text: &str,
    keys: &std::collections::HashMap<&str, &str>,
) -> Result<Vec<PlainKey>> {
    if !holds_a_key(text, keys) {
        return Ok(Vec::new());
    }
    let doc = Doc::from_text(model, path, text.to_string())?;
    Ok(plain_keys_in(&doc, keys))
}

/// Whether the file holds one of `keys` as a word at all: most files hold none, and are not
/// parsed again.
fn mentions_a_key(path: &Path, keys: &std::collections::HashMap<&str, &str>) -> Result<bool> {
    let Some(text) = read_text(path).with_context(|| format!("cannot read {}", path.display()))?
    else {
        return Ok(false);
    };
    Ok(holds_a_key(&text, keys))
}

/// Whether `text` holds one of `keys` as a word.
fn holds_a_key(text: &str, keys: &std::collections::HashMap<&str, &str>) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    text.split(|c: char| !word(c))
        .any(|w| keys.contains_key(w.trim_end_matches('-')))
}

/// `spans` sorted by start, overlapping ones joined.
fn merged(mut spans: Vec<Range<usize>>) -> Vec<Range<usize>> {
    spans.sort_by_key(|t| t.start);
    let mut out: Vec<Range<usize>> = Vec::with_capacity(spans.len());
    for t in spans {
        match out.last_mut() {
            Some(m) if t.start <= m.end => m.end = m.end.max(t.end),
            _ => out.push(t),
        }
    }
    out
}

fn plain_keys_in(doc: &Doc, keys: &std::collections::HashMap<&str, &str>) -> Vec<PlainKey> {
    // What is not prose, once for the file, sorted and merged.
    let mut common = not_text_common(doc);
    common.extend(not_prose(doc));
    let common = merged(common);
    // Each host: the item's id (`None` for the document), its region, its own tags.
    type Host<'a> = (Option<&'a str>, Range<usize>, Vec<Range<usize>>);
    let mut hosts: Vec<Host> = Vec::new();
    if doc.layout.markdown {
        let items = (doc.parsed.raw.iter())
            .map(|raw| raw.open.start..raw.close.as_ref().map_or(raw.open.end, |c| c.end));
        hosts.push((None, 0..doc.text.len(), items.collect()));
    }
    for raw in &doc.parsed.raw {
        let (Some(id), Some(close)) = (raw.attr("id"), raw.close.as_ref()) else {
            continue;
        };
        if raw.attr("obsolete").map(str::trim) == Some("true") {
            continue;
        }
        hosts.push((Some(id), raw.open.end..close.start, raw.tag_spans()));
    }
    let lines = crate::scan::LineIndex::new(&doc.text);
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    let mut out = Vec::new();
    for (host, region, own) in hosts {
        // The spans in the region, merged, so that one pointer walks them as the words go.
        let from = common.partition_point(|t| t.end <= region.start);
        let to = common.partition_point(|t| t.start < region.end);
        let mut excluded: Vec<Range<usize>> = common[from..to.max(from)].to_vec();
        excluded.extend(own);
        let excluded = merged(excluded);
        let mut next = 0; // the first excluded span not wholly before the word
        let text = &doc.scan_view[region.clone()];
        let mut found: Vec<PlainKey> = Vec::new();
        let mut start = None;
        let ends = text
            .char_indices()
            .chain(std::iter::once((text.len(), ' ')));
        for (i, c) in ends {
            match (word(c), start) {
                (true, None) => start = Some(i),
                (false, Some(s)) => {
                    start = None;
                    let token = text[s..i].trim_end_matches('-');
                    let Some(id) = keys.get(token) else {
                        continue;
                    };
                    if host == Some(*id) {
                        continue;
                    }
                    // Part of a path, address, number or markup: `docs/K.md`, `K.2`, `[K]`.
                    let before = text[..s].chars().next_back();
                    let after = &text[s + token.len()..];
                    let mut rest = after.chars();
                    let (a1, a2) = (rest.next(), rest.next());
                    if before.is_some_and(|c| "/\\.[<\"'=&@#:".contains(c))
                        || a1.is_some_and(|c| "/\\]>\"=@".contains(c))
                        || (matches!(a1, Some('.' | ':')) && a2.is_some_and(word))
                    {
                        continue;
                    }
                    let span = region.start + s..region.start + s + token.len();
                    while next < excluded.len() && excluded[next].end <= span.start {
                        next += 1;
                    }
                    if excluded.get(next).is_some_and(|t| t.start < span.end) {
                        continue;
                    }
                    let (line, col) = lines.pos(&doc.text, span.start);
                    found.push(PlainKey {
                        span,
                        line,
                        col,
                        key: token.to_string(),
                        host: host.map(str::to_string),
                        mentions: 0,
                    });
                }
                _ => {}
            }
        }
        for k in 0..found.len() {
            found[k].mentions = found.iter().filter(|f| f.key == found[k].key).count();
        }
        out.extend(found);
    }
    out.sort_by_key(|p| p.span.start);
    out
}

/// Write each key of `keys` that stands as plain text in the file at `path` (as
/// [`plain_keys`] finds them) as a reference by key, `<tyr-ref target="KEY"/>`, for the
/// reference fix to complete. The file is parsed again before it is written, and the edit
/// is refused if any item's tags, fields or links would change. Returns the keys written.
pub fn fix_plain_keys(
    model: &Model,
    path: &Path,
    keys: &std::collections::HashMap<&str, &str>,
) -> Result<Vec<PlainKey>> {
    if !mentions_a_key(path, keys)? {
        return Ok(Vec::new());
    }
    let doc = Doc::load(model, path)?;
    let found = plain_keys_in(&doc, keys);
    if found.is_empty() {
        return Ok(found);
    }
    let edits: Vec<(Range<usize>, String)> = (found.iter())
        .map(|p| {
            let tag = format!("<tyr-ref target=\"{}\"/>", escape_attr(&p.key));
            (p.span.clone(), tag)
        })
        .collect();
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let shape = |s: &FileScan| -> Vec<(Option<String>, usize, usize)> {
        (s.items.iter())
            .map(|it| (it.raw_id.clone(), it.raw_fields.len(), it.links.len()))
            .collect()
    };
    let read_back = check.parsed.raw_refs.len() == doc.parsed.raw_refs.len() + found.len()
        && shape(&doc.parsed) == shape(&check.parsed);
    if !read_back {
        bail!(
            Internal,
            "internal error: writing the keys in {} as references did not read back as intended",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(found)
}

/// `pos` (a line's end), moved before the line's `\r` in a CRLF file.
fn before_cr(text: &str, pos: usize) -> usize {
    if text[..pos].ends_with('\r') {
        pos - 1
    } else {
        pos
    }
}

/// Write `tags` (`<tyr-ref …/>` tags) into `host` of the file at `path`, as `place` says.
/// The file is parsed again before it is written, and the edit is refused if any item's
/// tags, fields or links, or another item's text, would change. Returns the offset of the
/// first tag written, in the new text.
///
/// `at` places a new list or table in a document (`RefHost::Document`): before or after
/// an item or a heading (after its section); `SectionTo::End` is the default, the
/// document's end, or the host's last list or table of the kind.
pub fn add_refs(
    model: &Model,
    path: &Path,
    host: RefHost,
    tags: &[String],
    place: RefPlace,
    at: &SectionTo,
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let placed = match at {
        SectionTo::End => None,
        _ if !matches!(host, RefHost::Document) => bail!(
            InvalidInput,
            "`before` and `after` place a list or table in a document; in an item it goes at the end of its text"
        ),
        _ if matches!(place, RefPlace::Mention(_)) => bail!(
            InvalidInput,
            "`before` and `after` place a new list or table; a mention becomes a reference where it stands"
        ),
        SectionTo::Item { id, after } => {
            let s = doc.item_span(doc.item(id)?);
            Some(if *after { s.end } else { s.start })
        }
        SectionTo::Heading { text, after } => {
            let s = section_span(model, &doc, text)?;
            Some(if *after { s.end } else { s.start })
        }
    };
    let nl = doc.nl;
    let HostText {
        region,
        host_index,
        not_text,
    } = host_text(&doc, &host, path)?;
    let in_text = |r: &Range<usize>| {
        region.start <= r.start
            && r.end <= region.end
            && !not_text.iter().any(|t| t.start < r.end && r.start < t.end)
    };
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let at = match place {
        RefPlace::Mention(text) => {
            let [tag] = tags else {
                bail!(InvalidInput, "a mention becomes one reference");
            };
            let hits = mention_hits(&doc, &region, &not_text, text);
            match hits.as_slice() {
                [] => bail!(NotFound, "'{text}' is not mentioned in the text"),
                [r] => {
                    edits.push((r.clone(), tag.clone()));
                    r.start
                }
                many => bail!(
                    Ambiguous,
                    "'{text}' is mentioned {} times in the text; give a longer piece of it",
                    many.len()
                ),
            }
        }
        RefPlace::List | RefPlace::Table(_) => {
            let table = matches!(place, RefPlace::Table(_));
            let new_columns = match place {
                RefPlace::Table(c) => c,
                _ => None,
            };
            // A query stands on its own line, after a blank one in a list (so that it does
            // not continue the item before it); a reference in a list is a list item; in a
            // table, children are plain lines.
            // `first`: right after the list's opening tag or a query, where a blank line makes
            // what follows read as a list (after a tag line, Markdown reads on as HTML).
            let line_of = |t: &str, prefix: &str, first: bool| -> String {
                let blank = prefix.trim_end();
                if table {
                    format!("{nl}{prefix}{t}")
                } else if t.starts_with("<tyr-query") {
                    format!("{nl}{blank}{nl}{prefix}{t}")
                } else if first {
                    format!("{nl}{blank}{nl}{prefix}- {t}")
                } else {
                    format!("{nl}{prefix}- {t}")
                }
            };
            let last = doc
                .parsed
                .raw_lists
                .iter()
                .enumerate()
                .filter(|_| new_columns.is_none() && placed.is_none())
                .rfind(|(_, l)| {
                    l.columns.is_some() == table
                        && l.item == host_index
                        && region.start <= l.open.start
                        && l.close.end <= region.end
                });
            match last {
                Some((li, l)) => {
                    // After the list's last child, else after its opening tag.
                    // (its end, and whether it is a query)
                    let last_child = doc
                        .parsed
                        .raw_refs
                        .iter()
                        .filter(|r| r.list == Some(li))
                        .map(|r| (r.span.end, false))
                        .chain(
                            doc.parsed
                                .raw_queries
                                .iter()
                                .filter(|q| q.list == li)
                                .map(|q| (q.span.end, true)),
                        )
                        .max();
                    let after = last_child.map(|(end, _)| end);
                    let mut prev_query = last_child.is_none_or(|(_, q)| q);
                    let end = after.unwrap_or(l.open.end);
                    let pos = before_cr(&doc.text, doc.line_end(end));
                    // The comment marker (or quote) of the line, up to its content.
                    // That of the container's opening tag: a child's line also holds its
                    // list marker, and a blockquote's `>` is content to `prefix_at`.
                    let prefix = doc.lines().continuation_prefix(l.open.start);
                    let mut add = String::new();
                    let mut first = None;
                    for t in tags {
                        let line = line_of(t, &prefix, prev_query);
                        prev_query = t.starts_with("<tyr-query");
                        first.get_or_insert(pos + add.len() + line.len() - t.len());
                        add.push_str(&line);
                    }
                    edits.push((pos..pos, add));
                    first.unwrap_or(pos)
                }
                None => {
                    // A new list after the host's last line of text (a code block's closing
                    // fence included: code is blank in the scan view); in a document, at its
                    // end.
                    // The host's lists and tables are not text: the new block goes after
                    // the last of them when it ends later than the text.
                    let blocks: Vec<Range<usize>> = doc
                        .parsed
                        .raw_lists
                        .iter()
                        .filter(|l| {
                            l.item == host_index
                                && region.start <= l.open.start
                                && l.close.end <= region.end
                        })
                        .map(|l| l.open.start..l.close.end)
                        .collect();
                    let mut pos = blocks.iter().map(|b| doc.line_end(b.end)).max();
                    // The end of the host's first line of text after its tag's line: its
                    // prefix (a comment's marker, a blockquote's `>`) starts the new
                    // block's lines. The last line's would carry Markdown indentation,
                    // such as a footnote's.
                    let mut first_line = None;
                    let mut fenced = false;
                    let mut ls = region.start;
                    while ls < region.end && host_index.is_some() {
                        let le = doc.line_end(ls).min(region.end);
                        let has_text = doc.scan_view[ls..le].char_indices().any(|(i, c)| {
                            let r = ls + i..ls + i + c.len_utf8();
                            !c.is_whitespace()
                                && in_text(&r)
                                && !blocks.iter().any(|b| b.start < r.end && r.start < b.end)
                        });
                        // The line without its comment marker (code is blank in the scan
                        // view, so the marker is read from the text).
                        let content = doc.text[ls..le]
                            .trim_start_matches(|c: char| c.is_whitespace() || "/#*;!".contains(c))
                            .trim_end();
                        let fence = (content.starts_with("```") || content.starts_with("~~~"))
                            && in_text(&(ls..le));
                        if fence {
                            fenced = !fenced;
                        }
                        if (has_text || fence || fenced) && pos.is_none_or(|p| p < le) {
                            pos = Some(le);
                        }
                        // Not the opening tag's line: what precedes the tag there may be
                        // code.
                        if has_text && first_line.is_none() && ls > region.start {
                            first_line = Some(le);
                        }
                        ls = le + 1;
                    }
                    let (pos, prefix) = match pos {
                        _ if host_index.is_none() => (doc.text.trim_end().len(), String::new()),
                        Some(p) => {
                            let p = before_cr(&doc.text, p);
                            let prefix = match (first_line, host_index) {
                                (Some(l), _) => doc.prefix_at(before_cr(&doc.text, l)),
                                // The text is on the tag's line only.
                                (None, Some(k)) => doc
                                    .lines()
                                    .continuation_prefix(doc.parsed.raw[k].open.start),
                                (None, None) => doc.prefix_at(p),
                            };
                            (p, prefix)
                        }
                        None => bail!(
                            InvalidInput,
                            "the item has no text to add a list after; write some first"
                        ),
                    };
                    let blank = prefix.trim_end();
                    let mut add = match new_columns {
                        _ if table => format!(
                            "{nl}{blank}{nl}{prefix}<tyr-table columns=\"{}\">",
                            new_columns.unwrap_or("key, title")
                        ),
                        _ => format!("{nl}{blank}{nl}{prefix}<tyr-list>"),
                    };
                    let mut first = None;
                    let mut prev_query = true;
                    for t in tags {
                        let line = line_of(t, &prefix, prev_query);
                        prev_query = t.starts_with("<tyr-query");
                        first.get_or_insert(add.len() + line.len() - t.len());
                        add.push_str(&line);
                    }
                    if table {
                        add.push_str(&format!("{nl}{prefix}</tyr-table>"));
                    } else {
                        add.push_str(&format!("{nl}{blank}{nl}{prefix}</tyr-list>"));
                    }
                    if let Some(at) = placed {
                        // A block of its own at `at`, a blank line around it.
                        let block = add.trim_start_matches(['\r', '\n']);
                        let first = first.unwrap_or(0) - (add.len() - block.len());
                        let (lead, trail) = block_around(&doc.text, at, nl);
                        edits.push((at..at, format!("{lead}{block}{trail}")));
                        at + lead.len() + first
                    } else if host_index.is_none() {
                        add.push_str(nl);
                        edits.push((pos..doc.text.len(), add));
                        pos + first.unwrap_or(0)
                    } else {
                        edits.push((pos..pos, add.clone()));
                        pos + first.unwrap_or(0)
                    }
                }
            }
        }
    };
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let host_id = host_index.map(|k| doc.parsed.items[k].id.clone());
    let tags_of = |r: &RawItem| {
        (
            r.attrs.clone(),
            r.fields
                .iter()
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect::<Vec<_>>(),
            r.links
                .iter()
                .map(|l| (l.link_type.clone(), l.target.clone()))
                .collect::<Vec<_>>(),
        )
    };
    // Problems, but not the self-closing tags written here: saving writes them paired.
    let problems = |d: &Doc| {
        d.parsed
            .diagnostics
            .iter()
            .filter(|d| d.code != crate::diagnostic::Code::SelfClosingTag)
            .count()
    };
    let same = check.parsed.items.len() == doc.parsed.items.len()
        && check.parsed.raw_refs.len() + check.parsed.raw_queries.len()
            == doc.parsed.raw_refs.len() + doc.parsed.raw_queries.len() + tags.len()
        && problems(&check) <= problems(&doc)
        && check
            .parsed
            .items
            .iter()
            .zip(&doc.parsed.items)
            .all(|(a, b)| a.id == b.id && (Some(&a.id) == host_id.as_ref() || a.data == b.data))
        && check
            .parsed
            .raw
            .iter()
            .zip(&doc.parsed.raw)
            .all(|(a, b)| tags_of(a) == tags_of(b));
    if !same {
        bail!(
            InvalidInput,
            "writing the reference there would change the file's items or tags; write it by hand where it belongs"
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(at)
}

/// What [`remove_refs`] takes out of its host.
pub enum RefRemove<'a> {
    /// The references to these items, each by id with its key if it has one: a mention
    /// keeps its text, a list's or table's entry goes, and a list or table left with no
    /// entry and no query goes whole. With a line: only those in the list or table on
    /// that line.
    Targets(&'a [(String, Option<String>)], Option<usize>),
    /// The list or table (with its queries and the rows tyr wrote) on this line (1-based):
    /// its opening tag's, or any line up to its closing tag's.
    Block(usize),
}

/// What [`remove_refs`] took out.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Removed {
    /// References removed, those in a list or table removed whole included.
    pub refs: usize,
    /// Lists and tables removed whole.
    pub blocks: usize,
    /// The line of the first thing removed.
    pub line: usize,
}

/// Remove references from `host` of the file at `path`, as `what` says, keeping every other
/// byte; the blank lines a removed line leaves are cut to one. The file is parsed again
/// before it is written, and the edit is refused if any item's tags, fields or links, or
/// another item's text, would change.
pub fn remove_refs(model: &Model, path: &Path, host: RefHost, what: RefRemove) -> Result<Removed> {
    let doc = Doc::load(model, path)?;
    let (region, host_index) = host_region(&doc, &host, path)?;
    let text = &doc.text;
    let inside = |r: &Range<usize>| region.start <= r.start && r.end <= region.end;
    let line_of = |off: usize| text[..off].matches('\n').count() + 1;
    // The whole lines `r` stands on, with the last one's line end.
    let lines_of = |r: Range<usize>| -> Range<usize> {
        let start = text[..r.start].rfind('\n').map_or(0, |p| p + 1);
        let end = doc.line_end(r.end.max(r.start));
        start..(end + 1).min(text.len())
    };
    // A line with nothing but its comment marker, quote or list marker.
    let markdown = doc.layout.markdown;
    let empty = |t: &str| {
        t.trim_matches(|c: char| {
            c.is_whitespace()
                || if markdown {
                    ">-*+".contains(c)
                } else {
                    "/#*;!-+>".contains(c)
                }
        })
        .is_empty()
    };
    let lists: Vec<(usize, &crate::parse::RawList)> = (doc.parsed.raw_lists.iter().enumerate())
        .filter(|(_, l)| {
            l.item == host_index && inside(&(l.open.start..l.close.end.max(l.open.end)))
        })
        .collect();
    let block_of = |l: &crate::parse::RawList| lines_of(l.open.start..l.close.end.max(l.open.end));
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut removed = Removed::default();
    let list_at = |line: usize| -> Result<&crate::parse::RawList> {
        match lists.iter().find(|(_, l)| {
            line_of(l.open.start) <= line && line <= line_of(l.close.end.max(l.open.end))
        }) {
            Some((_, l)) => Ok(l),
            None => bail!(
                NotFound,
                "no list or table at line {line} of {} (`tyr doc {} --outline` gives their lines)",
                model.rel_path(path),
                model.rel_path(path)
            ),
        }
    };
    match what {
        RefRemove::Block(line) => {
            blocks.push(block_of(list_at(line)?));
        }
        RefRemove::Targets(targets, line) => {
            let within = match line {
                Some(n) => Some(block_of(list_at(n)?)),
                None => None,
            };
            let within = |r: &Range<usize>| {
                within
                    .as_ref()
                    .is_none_or(|b| b.start <= r.start && r.end <= b.end)
            };
            let names = |r: &crate::parse::RawRef| {
                let t = r.target.as_deref().unwrap_or_default();
                targets
                    .iter()
                    .any(|(id, key)| id == t || key.as_deref() == Some(t))
            };
            let mut per_list: std::collections::BTreeMap<usize, usize> = Default::default();
            for r in (doc.parsed.raw_refs.iter())
                .filter(|r| r.item == host_index && inside(&r.span) && within(&r.span) && names(r))
            {
                match r.list {
                    Some(li) => {
                        let whole = lines_of(r.span.clone());
                        let rest = format!(
                            "{}{}",
                            &text[whole.start..r.span.start],
                            &text[r.span.end..whole.end]
                        );
                        if empty(&rest) {
                            edits.push((whole, String::new()));
                        } else {
                            edits.push((r.span.clone(), String::new()));
                        }
                        *per_list.entry(li).or_default() += 1;
                    }
                    None => {
                        // A mention keeps the text it reads as, else the target's key.
                        let shown = r
                            .content
                            .as_ref()
                            .map(|c| crate::refs::as_read(&text[c.clone()]).trim().to_string())
                            .filter(|t| !t.is_empty())
                            .or_else(|| {
                                let t = r.target.as_deref().unwrap_or_default();
                                targets
                                    .iter()
                                    .find(|(id, _)| id == t)
                                    .and_then(|(_, k)| k.clone())
                            })
                            .unwrap_or_default();
                        edits.push((r.span.clone(), shown));
                    }
                }
                removed.refs += 1;
            }
            if removed.refs == 0 {
                match line {
                    Some(n) => bail!(
                        NotFound,
                        "the list or table on line {n} of {} names none of them",
                        model.rel_path(path)
                    ),
                    None => bail!(NotFound, "no reference there names it"),
                }
            }
            for (li, n) in per_list {
                let children = (doc.parsed.raw_refs.iter())
                    .filter(|r| r.list == Some(li))
                    .count()
                    + (doc.parsed.raw_queries.iter())
                        .filter(|q| q.list == li)
                        .count();
                if n == children {
                    blocks.push(block_of(&doc.parsed.raw_lists[li]));
                }
            }
        }
    }
    // A whole block replaces the edits inside it; it takes the blank line after it along
    // when one stands before it too.
    for b in &blocks {
        edits.retain(|(r, _)| !(b.start <= r.start && r.end <= b.end));
        removed.refs += (doc.parsed.raw_refs.iter())
            .filter(|r| b.start <= r.span.start && r.span.end <= b.end)
            .count();
    }
    if let RefRemove::Targets(..) = what {
        // The ones counted above, inside the blocks, were counted twice.
        removed.refs = edits.len()
            + blocks
                .iter()
                .map(|b| {
                    (doc.parsed.raw_refs.iter())
                        .filter(|r| b.start <= r.span.start && r.span.end <= b.end)
                        .count()
                })
                .sum::<usize>();
    }
    removed.blocks = blocks.len();
    for b in blocks {
        edits.push((b, String::new()));
    }
    // Whole lines removed after a blank line take it along when a blank line, the host's
    // end, or an item's links, fields or closing tag follow, so that no blank lines pile
    // up where they were; a blank line before the next entry stays.
    let edits: Vec<(Range<usize>, String)> = edits
        .into_iter()
        .map(|(r, with)| {
            let whole_lines = with.is_empty()
                && (r.start == 0 || text[..r.start].ends_with('\n'))
                && (r.end == text.len() || text[..r.end].ends_with('\n'));
            if !whole_lines || r.start == 0 {
                return (r, with);
            }
            let prev = text[..r.start - 1].rfind('\n').map_or(0, |p| p + 1);
            let next = &text[r.end..];
            let next = &next[..next.find('\n').unwrap_or(next.len())];
            let tag = next.trim_start_matches(|c: char| !c.is_alphanumeric() && c != '<');
            let next_free = r.end >= region.end
                || empty(next)
                || ["</tyr-", "<tyr-link", "<tyr-field"]
                    .iter()
                    .any(|t| tag.starts_with(t));
            if prev >= region.start && empty(&text[prev..r.start]) && next_free {
                (prev..r.end, with)
            } else {
                (r, with)
            }
        })
        .collect();
    removed.line = edits
        .iter()
        .map(|(r, _)| line_of(r.start))
        .min()
        .unwrap_or(0);
    let out = apply_edits(text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let host_id = host_index.map(|k| doc.parsed.items[k].id.clone());
    let tags_of = |r: &RawItem| {
        (
            r.attrs.clone(),
            (r.fields.iter())
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect::<Vec<_>>(),
            (r.links.iter())
                .map(|l| (l.link_type.clone(), l.target.clone()))
                .collect::<Vec<_>>(),
        )
    };
    let problems = |d: &Doc| d.parsed.diagnostics.len();
    let same = check.parsed.items.len() == doc.parsed.items.len()
        && check.parsed.raw_refs.len() + removed.refs == doc.parsed.raw_refs.len()
        && problems(&check) <= problems(&doc)
        && (check.parsed.items.iter())
            .zip(&doc.parsed.items)
            .all(|(a, b)| a.id == b.id && (Some(&a.id) == host_id.as_ref() || a.data == b.data))
        && (check.parsed.raw.iter())
            .zip(&doc.parsed.raw)
            .all(|(a, b)| tags_of(a) == tags_of(b));
    if !same {
        bail!(
            InvalidInput,
            "removing the reference there would change the file's items or tags; remove it by hand"
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(removed)
}

// ---------------------------------------------------------------------------------------------
// Long opening tags

/// Wrap every opening tag in the file that has a line longer than the file type's
/// `line_width`: id and type on the first line, every other attribute on a line of its own,
/// in the comment style the tag is in. Attributes stay as written. Returns the number of
/// tags wrapped.
pub fn wrap_long_tags(model: &Model, path: &Path) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let Some(width) = doc.line_width else {
        return Ok(0);
    };
    let lines = doc.lines();
    let edits: Vec<(Range<usize>, String)> = doc
        .parsed
        .raw
        .iter()
        .filter_map(|raw| lines.wrap_edit(raw.open.clone(), width, doc.nl))
        .collect();
    if edits.is_empty() {
        return Ok(0);
    }
    let count = edits.len();
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let still = check.parsed.raw.iter().any(|raw| {
        check
            .lines()
            .wrap_edit(raw.open.clone(), width, check.nl)
            .is_some()
    });
    if !same_items(&doc.parsed, &check.parsed) || still {
        bail!(
            Internal,
            "internal error: wrapping the opening tags of {} did not read back the same items",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(count)
}

/// Apply non-overlapping edits, given in any order.
fn apply_edits(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(r, _)| std::cmp::Reverse((r.start, r.end)));
    let mut out = text.to_string();
    for (r, s) in edits {
        out.replace_range(r, &s);
    }
    out
}

/// The item's tags in groups: tags with only whitespace between them belong together.
fn tag_groups(text: &str, raw: &RawItem) -> Vec<Vec<Range<usize>>> {
    let mut groups: Vec<Vec<Range<usize>>> = Vec::new();
    for span in raw.tag_spans() {
        match groups.last_mut() {
            Some(g)
                if text[g.last().map_or(0, |r| r.end)..span.start]
                    .trim()
                    .is_empty() =>
            {
                g.push(span)
            }
            _ => groups.push(vec![span]),
        }
    }
    groups
}

/// The edit that puts a group of plain tags into one tag block, one tag per line, with the
/// indentation of the group's first line. Text before or after the group on its lines stays
/// there, on lines of its own.
fn wrap_group(doc: &Doc, group: &[Range<usize>]) -> (Range<usize>, String) {
    let text = &doc.text;
    let nl = doc.nl;
    let (first, last) = (&group[0], &group[group.len() - 1]);
    let ls = text[..first.start].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let le = doc.line_end(last.end);
    let before = &text[ls..first.start];
    // In a list item, the block goes on the lines after the marker, lined up with the item's
    // content (`- ` → two spaces), so it stays in the item; tyr reads a fence only at the
    // start of a line.
    let container = is_container_prefix(before.trim_start_matches('\u{feff}'));
    let indent: String = if container {
        doc.lines().continuation_prefix(first.start)
    } else {
        before
            .trim_start_matches('\u{feff}')
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect()
    };
    // One line per tag line: a wrapped opening tag keeps its continuation lines, less the
    // group's indentation, which the block adds back.
    let tags: Vec<String> = group
        .iter()
        .flat_map(|r| {
            text[r.clone()].split('\n').enumerate().map(|(i, l)| {
                let l = l.trim_end_matches('\r');
                if i == 0 {
                    l
                } else {
                    l.strip_prefix(indent.as_str()).unwrap_or(l)
                }
                .to_string()
            })
        })
        .collect();
    let block: Vec<String> = tag_block(&tags)
        .into_iter()
        .map(|l| format!("{indent}{l}"))
        .collect();
    // A blank line sets the block apart from text above and below it.
    let prev_line = text[..ls.saturating_sub(1)]
        .rsplit('\n')
        .next()
        .unwrap_or("");
    let next_line = text.get(le + 1..).and_then(|t| t.split('\n').next());
    let mut rep = String::new();
    let start = if container {
        rep.push_str(nl);
        ls + before.trim_end().len()
    } else if before.trim_start_matches('\u{feff}').trim().is_empty() {
        if ls > 0 && !prev_line.trim().is_empty() {
            rep.push_str(nl);
        }
        // Keep a byte-order mark at the start of the file.
        ls + (before.len() - before.trim_start_matches('\u{feff}').len())
    } else {
        rep.push_str(nl);
        rep.push_str(nl);
        ls + before.trim_end().len()
    };
    rep.push_str(&block.join(nl));
    let after = &text[last.end..le];
    let end = if after.trim().is_empty() {
        if next_line.is_some_and(|l| !l.trim().is_empty()) {
            rep.push_str(nl);
        }
        // Up to the line end, keeping a `\r` of a CRLF line ending.
        if after.ends_with('\r') { le - 1 } else { le }
    } else {
        rep.push_str(nl);
        rep.push_str(nl);
        rep.push_str(&indent);
        last.end + (after.len() - after.trim_start().len())
    };
    (start..end, rep)
}

/// Whether `before` (the text before a tag on its line) is one Markdown list marker (`-`,
/// `*`, `+`, `1.`, `1)`) whose content starts within three columns, where tyr still reads a
/// fence. Blockquotes are not containers here: tyr does not read fences inside them.
fn is_container_prefix(before: &str) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(?:[-*+]|\d[.)]) {1,2}$").expect("valid regex")
    });
    RE.is_match(before)
}

/// The edit that turns the visible tag at `span` back into a plain tag.
fn to_plain(doc: &Doc, span: Range<usize>) -> (Range<usize>, String) {
    let text = &doc.text;
    let ls = text[..span.start].rfind('\n').map(|p| p + 1).unwrap_or(0);
    let le = doc.line_end(span.end);
    let before = text[ls..span.start]
        .trim_end_matches(' ')
        .trim_end_matches('`');
    let after = text[span.end..le]
        .trim_start_matches(' ')
        .trim_start_matches('`');
    (ls + before.len()..le - after.len(), text[span].to_string())
}

// ---------------------------------------------------------------------------------------------
// Ids

/// Give every item in the file that has no id a new UUIDv4. Returns the new ids.
pub fn assign_ids(model: &Model, path: &Path) -> Result<Vec<String>> {
    let doc = Doc::load(model, path)?;
    let mut opens: Vec<usize> = doc
        .parsed
        .raw
        .iter()
        .filter(|r| r.attr("id").is_none())
        .map(|r| r.open.start)
        .collect();
    if opens.is_empty() {
        return Ok(Vec::new());
    }
    let (out, ids) = with_ids(&doc.text, &mut opens);
    doc.save(&out)?;
    Ok(ids)
}

/// `text` with a new id written into each open tag starting at `opens`, and the ids in the
/// order of the text. In one pass from the start: inserting into the text once per item
/// would copy the rest of the file each time, which grows with the square of the items.
fn with_ids(text: &str, opens: &mut [usize]) -> (String, Vec<String>) {
    opens.sort_unstable();
    let ids: Vec<String> = opens.iter().map(|_| new_id()).collect();
    let mut out = String::with_capacity(text.len() + ids.len() * (" id=\"\"".len() + 36));
    let mut from = 0;
    for (o, id) in opens.iter().zip(&ids) {
        let at = o + "<tyr-item".len();
        out.push_str(&text[from..at]);
        out.push_str(" id=\"");
        out.push_str(id);
        out.push('"');
        from = at;
    }
    out.push_str(&text[from..]);
    (out, ids)
}

/// Mark the item `id` obsolete (`obsolete="true"` on its open tag) or, with `obsolete`
/// false, remove the attribute. Other attributes stay as written. Returns whether the file
/// changed; the result is re-parsed to confirm the item reads back as intended.
pub fn set_obsolete(model: &Model, path: &Path, id: &str, obsolete: bool) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let open = raw.open.clone();
    let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone()).ok_or_else(|| {
        err!(
            Internal,
            "internal error: cannot read the opening tag of {}",
            crate::scan::short_id(id)
        )
    })?;
    let current = attrs.iter().find(|a| a.name == "obsolete");
    let wrapped = doc.text[open.clone()].contains('\n');
    let mut out = doc.text.clone();
    match (current, obsolete) {
        (Some(a), true) => {
            if a.value.trim() == "true" {
                return Ok(false);
            }
            out.replace_range(a.span.clone(), "obsolete=\"true\"");
        }
        (Some(a), false) => {
            // With the whitespace before it, which in a wrapped tag holds a line break and
            // the comment marker of its line (blank in the scan view).
            let start = doc.scan_view[..a.span.start].trim_end().len();
            out.replace_range(start..a.span.end, "");
        }
        (None, true) => {
            // After the last attribute: on a line of its own in a wrapped tag.
            let at = attrs
                .last()
                .map_or(open.start + "<tyr-item".len(), |a| a.span.end);
            let insert = if wrapped {
                format!(
                    "{}{}  obsolete=\"true\"",
                    doc.nl,
                    doc.lines().continuation_prefix(open.start)
                )
            } else {
                " obsolete=\"true\"".to_string()
            };
            out.insert_str(at, &insert);
        }
        (None, false) => return Ok(false),
    }
    // With a line width, the tag is laid out again: wrapped when it grew too long, back on
    // one line when it fits again. Laid out from the check's parse, which is parsed again
    // only when the layout changed the text.
    let mut check = Doc::from_text(model, path, out.clone())?;
    if let Some(width) = doc.line_width {
        let raw = check.item(id)?;
        if let Some((r, t)) = check
            .lines()
            .layout_edit(raw.open.clone(), width, check.nl, true)
        {
            out.replace_range(r, &t);
            check = Doc::from_text(model, path, out.clone())?;
        }
    }
    let back = check.item(id)?;
    if (back.attr("obsolete").map(str::trim) == Some("true")) != obsolete
        || check.parsed.items.len() != doc.parsed.items.len()
    {
        bail!(
            Internal,
            "marking {id} obsolete would change {} unexpectedly",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

/// Set the `reviewed` attribute of links of item `id`: `values` holds the index of each link
/// among the item's links, in file order, and its new value. The attribute is replaced where
/// the link has one, else added after its last attribute; every other byte is kept. Link
/// tags are not wrapped, as elsewhere. Returns the number of links changed.
pub fn set_links_reviewed(
    model: &Model,
    path: &Path,
    id: &str,
    values: &[(usize, String)],
) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for (index, value) in values {
        let Some(link) = raw.links.get(*index) else {
            bail!(
                Internal,
                "internal error: item {} has no link {index}",
                crate::scan::short_id(id)
            );
        };
        if link.reviewed.as_deref() == Some(value.as_str()) {
            continue;
        }
        let attr = format!("reviewed=\"{}\"", escape_attr(value));
        let (attrs, end_at) = link_attrs(&doc.scan_view, link.span.clone()).ok_or_else(|| {
            err!(
                Internal,
                "internal error: cannot read a link tag of {}",
                crate::scan::short_id(id)
            )
        })?;
        match attrs.iter().find(|a| a.name == "reviewed") {
            Some(a) => edits.push((a.span.clone(), attr)),
            None => {
                let at = attrs.last().map_or(end_at, |a| a.span.end);
                edits.push((at..at, format!(" {attr}")));
            }
        }
    }
    if edits.is_empty() {
        return Ok(0);
    }
    let count = edits.len();
    let out = apply_edits(&doc.text, edits);
    let check = Doc::from_text(model, path, out.clone())?;
    let back = check.item(id)?;
    let as_set = values
        .iter()
        .all(|(i, v)| back.links.get(*i).and_then(|l| l.reviewed.as_deref()) == Some(v.as_str()));
    if !as_set || !same_items(&doc.parsed, &check.parsed) {
        bail!(
            Internal,
            "internal error: marking links of {} reviewed would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(count)
}

/// The attributes of the link tag starting `span` (which may run on to a closing tag), and
/// where its final `>` or `/>` starts.
fn link_attrs(scan: &str, span: Range<usize>) -> Option<(Vec<crate::parse::AttrSpan>, usize)> {
    scan[span.clone()]
        .match_indices('>')
        .find_map(|(i, _)| crate::parse::attr_spans(scan, span.start..span.start + i + 1))
}

/// The text with node or attribute `span` removed: the whole line(s) when it stands alone
/// on them, else just the span.
fn remove_node(doc: &Doc, out: &mut String, span: Range<usize>) {
    let (ls, first) = doc.line_info(span.start);
    let le = doc.line_end(span.end);
    if first == span.start && doc.scan_view[span.end..le].trim().is_empty() {
        let end = if le < out.len() { le + 1 } else { le };
        out.replace_range(ls..end, "");
        if doc.layout.markdown {
            collapse_blank_lines(out, ls);
        }
    } else {
        out.replace_range(span, "");
    }
}

/// Replace `old` with `new` in the text of item `id`: the prose between its tags, title
/// included. `old` must occur exactly once there and may not touch a tag; with `title`,
/// `old` is the item's title, replaced where it is written ([`title_span`]: over the lines
/// of a wrapped sentence, its inline Markdown included), else at its first occurrence. In
/// a source comment, a line break in
/// `old` may be given without the comment marker, and a line break in `new` gets the marker
/// of the line the match starts on. The file is parsed again before it is written, and the
/// edit is refused if the item's tags, fields or links, or the other items, would change.
/// Returns `false` when `old` and `new` are the same. With `dry`, nothing is written.
pub fn replace_text(
    model: &Model,
    path: &Path,
    id: &str,
    old: &str,
    new: &str,
    title: bool,
    dry: bool,
) -> Result<bool> {
    if old.is_empty() {
        bail!(InvalidInput, "the text to replace is empty");
    }
    if old == new {
        return Ok(false);
    }
    if has_structure_tags(old) || has_structure_tags(new) {
        bail!(
            InvalidInput,
            "the text may not contain tyr tags other than <tyr-ref>, <tyr-list>, <tyr-query> and <tyr-table>; change fields with `set` and links with `link` and `unlink`"
        );
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let Some(close) = raw.close.clone() else {
        bail!(InvalidInput, "the item is not terminated; fix it first");
    };
    let body = raw.open.end..close.start;
    let tags = raw.tag_spans();
    let nl = doc.nl;
    // Where `old` is in the body, outside every tag: as given, then with comment markers.
    let find = |needle: &str| -> Vec<Range<usize>> {
        doc.text[body.clone()]
            .match_indices(needle)
            .map(|(at, m)| body.start + at..body.start + at + m.len())
            .filter(|r| !tags.iter().any(|t| t.start < r.end && r.start < t.end))
            .collect()
    };
    let as_given = old.replace("\r\n", "\n").replace('\n', nl);
    let written = title
        .then(|| title_span(&doc, body.clone(), &tags, old))
        .flatten();
    let mut hits = match &written {
        Some((span, _)) => vec![span.clone()],
        None => find(&as_given),
    };
    if hits.is_empty() && old.contains('\n') {
        let mut forms: Vec<String> = Vec::new();
        for (nl_at, _) in doc.text[body.clone()].match_indices('\n') {
            // The prefix of the next line: up to its first character of content.
            let ls = body.start + nl_at + 1;
            let le = doc.line_end(ls);
            let first = doc.scan_view[ls..le]
                .find(|c: char| !c.is_whitespace())
                .map_or(le, |p| ls + p);
            let prefix = doc.prefix(ls, first);
            if !prefix.is_empty() && !forms.contains(&prefix) {
                forms.push(prefix);
            }
        }
        for prefix in forms {
            let blank = prefix.trim_end().to_string();
            let marked: Vec<String> = old
                .split('\n')
                .enumerate()
                .map(|(n, line)| match (n, line.is_empty()) {
                    (0, _) => line.to_string(),
                    (_, true) => blank.clone(),
                    _ => format!("{prefix}{line}"),
                })
                .collect();
            hits = find(&marked.join(nl));
            if !hits.is_empty() {
                break;
            }
        }
    }
    let at = match hits.len() {
        0 => bail!(
            NotFound,
            "the text to replace is not in the text of {}",
            crate::scan::short_id(id)
        ),
        1 => hits[0].clone(),
        _ if title => hits[0].clone(),
        n => bail!(
            Ambiguous,
            "the text to replace occurs {n} times in the item; give more of the text around it"
        ),
    };
    // A line break in the new text continues the comment of the line the match starts on.
    let prefix = doc.prefix_at(at.start);
    let blank = prefix.trim_end().to_string();
    let replacement = new
        .replace("\r\n", "\n")
        .split('\n')
        .enumerate()
        .map(|(n, line)| match (n, line.is_empty()) {
            (0, _) => line.to_string(),
            (_, true) => blank.clone(),
            _ => format!("{prefix}{line}"),
        })
        .collect::<Vec<_>>()
        .join(nl)
        + written.as_ref().map_or("", |(_, tail)| tail.as_str());
    let mut out = doc.text.clone();
    out.replace_range(at, &replacement);

    let check = Doc::from_text(model, path, out.clone())?;
    let same_shape = check.parsed.items.len() == doc.parsed.items.len()
        && check
            .parsed
            .items
            .iter()
            .zip(&doc.parsed.items)
            .all(|(a, b)| a.id == b.id && (a.id == canonical_id(id) || a.data == b.data));
    let tags_of = |r: &RawItem| {
        (
            r.attrs.clone(),
            r.fields
                .iter()
                .map(|f| (f.name.clone(), f.value.clone()))
                .collect::<Vec<_>>(),
            r.links
                .iter()
                .map(|l| (l.link_type.clone(), l.target.clone(), l.reviewed.clone()))
                .collect::<Vec<_>>(),
        )
    };
    if !same_shape || tags_of(check.item(id)?) != tags_of(raw) {
        bail!(
            InvalidInput,
            "replacing that text would change the item's tags or other items; give text between the tags"
        );
    }
    // A title the format takes from the text (the model sets no `title` source) reads back
    // as given: a first sentence that the text goes on after would otherwise run on into it.
    let title_of = |r: &RawItem| doc.format.title(&crate::refs::without_tags(&r.data));
    let from_format = model
        .file_type_for(path)
        .is_some_and(|ft| ft.title.is_none())
        && raw
            .attr("type")
            .and_then(|t| model.item_type(t))
            .is_none_or(|d| d.title.is_none());
    if title && from_format && title_of(raw).as_deref() == Some(old) {
        let now = title_of(check.item(id)?).unwrap_or_default();
        if now != crate::formats::clean_title(new) {
            bail!(
                InvalidInput,
                "the title would read \"{now}\": end it with a full stop, or put a blank line after it"
            );
        }
    }
    if !dry {
        doc.save_checked(&out, model, check)?;
    }
    Ok(true)
}

/// Where the title `title` is written in `body`, outside `tags`: on a heading (its text,
/// after the `#`s, without closing ones), or from the first line of prose to the end of
/// that line or of a sentence on it or a later line of the same paragraph, such that the
/// text there, its lines joined by spaces (comment markers left out) and cleaned as a
/// title is, is `title`. The first such place; `None` when there is none (a title taken
/// from a field, or by a pattern). When the title runs over
/// lines and its last line goes on after it, that rest is moved to a line of its own (with
/// its line's prefix, given as the text to put after the new title), so that the new title
/// is still the first line and the rest does not join it.
fn title_span(
    doc: &Doc,
    body: Range<usize>,
    tags: &[Range<usize>],
    title: &str,
) -> Option<(Range<usize>, String)> {
    let in_tag = |at: usize| tags.iter().any(|t| t.start <= at && at < t.end);
    // Each line's content in the body: from its first character (in the scan view, so
    // without the comment marker) to its end, trailing whitespace left out.
    let mut lines: Vec<Range<usize>> = Vec::new();
    let mut ls = body.start;
    while ls < body.end {
        let le = doc.line_end(ls).min(body.end);
        let first = doc.scan_view[ls..le]
            .find(|c: char| !c.is_whitespace() && c != '\u{feff}')
            .map_or(le, |p| ls + p);
        let end = first + doc.text[first..le].trim_end().len();
        lines.push(first..end);
        ls = le + 1;
    }
    let usable = |r: &Range<usize>| !r.is_empty() && !in_tag(r.start);
    let ends_sentence = |c: char| matches!(c, '.' | '?' | '!');
    let fence = |r: &Range<usize>| {
        ["```", "~~~"]
            .iter()
            .any(|f| doc.text[r.clone()].starts_with(f))
    };
    let underline = |r: &Range<usize>| {
        let t = &doc.text[r.clone()];
        !t.is_empty() && (t.chars().all(|c| c == '=') || t.chars().all(|c| c == '-'))
    };
    // A title starts on the first line of prose or on a heading, which is one line.
    let first = lines.iter().position(|r| usable(r) && !fence(r));
    for (i, line) in lines.iter().enumerate() {
        let heading = usable(line)
            && (doc.text[line.clone()].starts_with('#')
                || lines.get(i + 1).is_some_and(|n| usable(n) && underline(n)));
        if !(heading || first == Some(i)) {
            continue;
        }
        let span = if heading { 1 } else { usize::MAX };
        let content = &doc.text[line.clone()];
        let hashes = content.len() - content.trim_start_matches('#').len();
        let start =
            line.start + hashes + (content[hashes..].len() - content[hashes..].trim_start().len());
        // The lines joined by spaces, and for each line where it starts in `joined` and in
        // the file.
        let mut joined = String::new();
        for (k, next) in lines[i..]
            .iter()
            .take_while(|r| usable(r))
            .take(span)
            .enumerate()
        {
            let from = if k == 0 { start } else { next.start };
            if k > 0 {
                joined.push(' ');
            }
            let at = joined.len();
            let part = &doc.text[from..next.end];
            joined.push_str(part);
            // Candidate ends: after each sentence end, the line's end, and the line's end
            // before a heading's closing `#`s.
            let closing = part.trim_end_matches('#').trim_end().len();
            let ends = part
                .char_indices()
                .filter(|&(_, c)| ends_sentence(c))
                .map(|(p, c)| p + c.len_utf8())
                .filter(|&p| part[p..].is_empty() || part[p..].starts_with(char::is_whitespace))
                .chain([closing, part.len()]);
            for e in ends {
                if crate::formats::clean_title(&joined[..at + e]) == title
                    && !tags.iter().any(|t| t.start < from + e && start < t.end)
                {
                    let rest = &doc.text[from + e..next.end];
                    let kept = rest.len() - rest.trim_start().len();
                    if k == 0 || rest.trim().is_empty() {
                        return Some((start..from + e, String::new()));
                    }
                    let ls = doc.text[..next.start].rfind('\n').map_or(0, |p| p + 1);
                    let tail = format!("{}{}", doc.nl, &doc.text[ls..next.start]);
                    return Some((start..from + e + kept, tail));
                }
            }
            if joined.len() > 2 * crate::formats::SENTENCE_MAX + title.len() {
                break;
            }
        }
    }
    None
}

/// Set field `name` of item `id` to `value`, or remove the field (`None`). A field written as
/// an attribute stays one, and one written as a `<tyr-field>` node stays a node; a new field
/// is written as a node when `node` is true (the model's `show`), else as an attribute.
/// Everything else in the file stays byte for byte. Returns false when nothing changed.
pub fn set_field(
    model: &Model,
    path: &Path,
    id: &str,
    name: &str,
    value: Option<&str>,
    node: bool,
) -> Result<bool> {
    if value.is_some_and(|v| v.contains(['\n', '\r'])) {
        bail!(InvalidInput, "a field value is one line");
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let open = raw.open.clone();
    let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone()).ok_or_else(|| {
        err!(
            Internal,
            "internal error: cannot read the opening tag of {}",
            crate::scan::short_id(id)
        )
    })?;
    let attr = attrs.iter().find(|a| a.name == name);
    let field = raw.fields.iter().find(|f| f.name.as_deref() == Some(name));
    let current = raw
        .attr(name)
        .map(str::to_string)
        .or_else(|| field.map(|f| f.value.trim().to_string()));
    if current.as_deref() == value {
        return Ok(false);
    }
    // A value that would not read back as text in a node goes in its value attribute; a
    // link such as `title <https://…>` reads back as it is.
    let node_tag = |v: &str| {
        if v.contains('&') || v.contains("</") || v.contains("<tyr") {
            format!(
                "<tyr-field name=\"{}\" value=\"{}\"/>",
                escape_attr(name),
                escape_attr(v)
            )
        } else {
            format!("<tyr-field name=\"{}\">{v}</tyr-field>", escape_attr(name))
        }
    };
    let wrapped = doc.text[open.clone()].contains('\n');
    let mut out = doc.text.clone();
    let mut tag_changed = false;
    match (attr, field, value) {
        (Some(a), _, Some(v)) => {
            out.replace_range(a.span.clone(), &format!("{name}=\"{}\"", escape_attr(v)));
            tag_changed = true;
        }
        (Some(a), _, None) => {
            // With the whitespace before it, which in a wrapped tag holds a line break and
            // the comment marker of its line (blank in the scan view).
            let start = doc.scan_view[..a.span.start].trim_end().len();
            out.replace_range(start..a.span.end, "");
            tag_changed = true;
        }
        (None, Some(f), Some(v)) => out.replace_range(f.span.clone(), &node_tag(v)),
        (None, Some(f), None) => remove_node(&doc, &mut out, f.span.clone()),
        (None, None, None) => return Ok(false),
        (None, None, Some(v)) if node => {
            if raw.close.as_ref().is_none_or(|c| c.start == c.end) {
                bail!(
                    NotAllowed,
                    "item {} has no body to hold <tyr-field>; give it </tyr-item> first",
                    crate::scan::short_id(id)
                );
            }
            // After the other fields, else before the links, else above the close tag.
            let named = raw.fields.iter().max_by_key(|f| f.span.end);
            let place = match (named, raw.links.iter().min_by_key(|l| l.span.start)) {
                (Some(f), _) => Place::After(f.span.clone()),
                (None, Some(l)) => Place::Before(l.span.clone()),
                (None, None) => Place::Close,
            };
            out = insert_node(&doc, raw, &node_tag(v), place);
        }
        (None, None, Some(v)) => {
            // After the last attribute: on a line of its own in a wrapped tag.
            let at = attrs
                .last()
                .map_or(open.start + "<tyr-item".len(), |a| a.span.end);
            let text = format!("{name}=\"{}\"", escape_attr(v));
            let insert = if wrapped {
                format!(
                    "{}{}  {text}",
                    doc.nl,
                    doc.lines().continuation_prefix(open.start)
                )
            } else {
                format!(" {text}")
            };
            out.insert_str(at, &insert);
            tag_changed = true;
        }
    }
    // With a line width, a changed open tag is laid out again, as `obsolete` does.
    let mut check = Doc::from_text(model, path, out.clone())?;
    if tag_changed && let Some(width) = doc.line_width {
        let raw = check.item(id)?;
        if let Some((r, t)) = check
            .lines()
            .layout_edit(raw.open.clone(), width, check.nl, true)
        {
            out.replace_range(r, &t);
            check = Doc::from_text(model, path, out.clone())?;
        }
    }
    let back = check.item(id)?;
    let now = back.attr(name).map(str::to_string).or_else(|| {
        back.fields
            .iter()
            .find(|f| f.name.as_deref() == Some(name))
            .map(|f| f.value.trim().to_string())
    });
    if now.as_deref() != value || check.parsed.items.len() != doc.parsed.items.len() {
        bail!(
            Internal,
            "setting field '{name}' of {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

/// Set (or with `None` remove) the field `name` of item `id`, a `text` or `markdown` field
/// (`markdown`: its value is Markdown), whose value may hold several lines (ADR 0027). It is
/// always written as a `<tyr-field>` node with the item's other closing tags: in a
/// Markdown tag block, a Markdown value goes between two blocks, as Markdown that renders
/// (the block is split around it), and a text value inside the block, as code that keeps
/// its line breaks; in a source comment, each line gets the comment's marker. The value is
/// kept as [`crate::model::long_value`] gives it. Returns false when nothing changed.
/// Why a value of several lines (ADR 0027) cannot be written, if it cannot: a tag in it
/// would be read as one, and a fence line would end or open the tag blocks around it. A
/// Markdown value may hold code blocks, each closed, but no `xml tyr` block; a text value
/// no fence line at all. Checked before anything is written.
pub fn long_value_problem(value: &str, markdown: bool) -> Option<String> {
    if value.contains("<tyr-") || value.contains("</tyr-") {
        return Some("the value holds `<tyr-`, which would be read as a tag".into());
    }
    let fence = |l: &str| -> Option<(char, usize, String)> {
        let t = l.trim_start();
        let c = t.chars().next().filter(|c| *c == '`' || *c == '~')?;
        let n = t.chars().take_while(|x| *x == c).count();
        (n >= 3).then(|| (c, n, t[n..].trim().to_string()))
    };
    if !markdown {
        return value.lines().any(|l| fence(l).is_some()).then(|| {
            "a line of a text field cannot start with ``` or ~~~ (it would end the tag block); make the field markdown".into()
        });
    }
    let mut open: Option<(char, usize)> = None;
    for l in value.lines() {
        let Some((c, n, info)) = fence(l) else {
            continue;
        };
        match open {
            None if info.starts_with("xml tyr") => {
                return Some(
                    "the value holds an ```xml tyr block, which would be read as tags".into(),
                );
            }
            None => open = Some((c, n)),
            Some((oc, on)) if c == oc && n >= on && info.is_empty() => open = None,
            Some(_) => {}
        }
    }
    open.map(|(c, n)| {
        format!(
            "the value opens a code block it does not close, which would swallow the tags after it; close it with a line of {}",
            c.to_string().repeat(n)
        )
    })
}

pub fn set_long_field(
    model: &Model,
    path: &Path,
    id: &str,
    name: &str,
    value: Option<&str>,
    markdown: bool,
) -> Result<bool> {
    let value = value
        .map(crate::model::long_value)
        .filter(|v| !v.is_empty());
    if let Some(m) = value
        .as_deref()
        .and_then(|v| long_value_problem(v, markdown))
    {
        bail!(InvalidInput, "field '{name}': {m}");
    }
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let attr_now = raw.attr(name).map(str::to_string);
    let field = raw.fields.iter().find(|f| f.name.as_deref() == Some(name));
    let current = attr_now
        .clone()
        .or_else(|| field.map(|f| crate::model::long_value(&f.value)));
    if current == value {
        return Ok(false);
    }
    // What is written now goes first: an attribute, or a node wherever it is.
    let mut out = doc.text.clone();
    if attr_now.is_some() {
        let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, raw.open.clone())
            .ok_or_else(|| err!(Internal, "internal error: cannot read the opening tag"))?;
        if let Some(a) = attrs.iter().find(|a| a.name == name) {
            let start = doc.scan_view[..a.span.start].trim_end().len();
            out.replace_range(start..a.span.end, "");
        }
    } else if let Some(f) = field {
        remove_node(&doc, &mut out, f.span.clone());
    }
    if let Some(v) = &value {
        let now = Doc::from_text(model, path, out.clone())?;
        let raw = now.item(id)?;
        let close = (raw.close.clone())
            .filter(|c| c.start < c.end)
            .ok_or_else(|| {
                err!(
                    NotAllowed,
                    "item {} has no body to hold <tyr-field>; give it </tyr-item> first",
                    crate::scan::short_id(id)
                )
            })?;
        let mut tags: Vec<Range<usize>> = (raw.fields.iter().map(|f| f.span.clone()))
            .chain(raw.links.iter().map(|l| l.span.clone()))
            .filter(|r| r.end <= close.start)
            .collect();
        tags.sort_by_key(|r| r.start);
        // Before the first of the closing tags: those in the close tag's block, else those
        // with nothing but space between them and it.
        let block = now.block_at(close.start);
        let mut at = close.start;
        for r in tags.iter().rev() {
            let between = &now.scan_view[r.end..at];
            let together = match &block {
                Some(b) => b.contains(&r.start),
                None => between.trim().is_empty() && !now.text[r.end..at].contains("```"),
            };
            if !together {
                break;
            }
            at = r.start;
        }
        let nl = now.nl;
        let prefix = now.lines().continuation_prefix(at);
        let bare = prefix.trim_end().to_string();
        let comment = now.style_at(at).is_some();
        let line = |l: &str| {
            if l.is_empty() {
                bare.clone()
            } else {
                format!("{prefix}{l}")
            }
        };
        let body: Vec<String> = v.lines().map(line).collect();
        let open = format!("<tyr-field name=\"{}\">", escape_attr(name));
        let insert = match (&block, markdown && !comment) {
            (Some(b), true) => {
                // Close the block, write the value as Markdown, open a block again for the
                // rest of the tags, with the same fence.
                let fence_line = now.text[now.fence_open_start(b.start)..b.start]
                    .trim_end_matches(['\n', '\r'])
                    .trim_start()
                    .to_string();
                let marker: String = fence_line
                    .chars()
                    .take_while(|c| *c == '`' || *c == '~')
                    .collect();
                format!(
                    "{open}{nl}{prefix}{marker}{nl}{bare}{nl}{}{nl}{bare}{nl}{prefix}{fence_line}{nl}{prefix}</tyr-field>{nl}{prefix}",
                    body.join(nl)
                )
            }
            (None, true) => format!(
                "{open}{nl}{bare}{nl}{}{nl}{bare}{nl}{prefix}</tyr-field>{nl}{prefix}",
                body.join(nl)
            ),
            (Some(_), false) => {
                format!(
                    "{open}{nl}{}{nl}{prefix}</tyr-field>{nl}{prefix}",
                    body.join(nl)
                )
            }
            (None, false) => format!(
                "{open}{nl}{}{nl}{prefix}</tyr-field>{nl}{prefix}",
                body.join(nl)
            ),
        };
        out.insert_str(at, &insert);
    }
    let check = Doc::from_text(model, path, out.clone())?;
    let back = check.item(id)?;
    let now = back
        .fields
        .iter()
        .find(|f| f.name.as_deref() == Some(name))
        .map(|f| crate::model::long_value(&f.value));
    if now != value
        || back.attr(name).is_some()
        || check.parsed.items.len() != doc.parsed.items.len()
    {
        bail!(
            Internal,
            "setting field '{name}' of {} would change {} unexpectedly",
            crate::scan::short_id(id),
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

/// Set (or with `None` remove) the field `name` of the document `path` (its own field,
/// an attribute of its `<tyr-doc>`). Without a tag one is written: in Markdown, in the
/// file type's tag style, below the first heading or at the top; in a source file, in a
/// line comment at the top (after a `#!` line). Returns whether the file changed.
pub fn set_doc_field(model: &Model, path: &Path, name: &str, value: Option<&str>) -> Result<bool> {
    if value.is_some_and(|v| v.contains(['\n', '\r'])) {
        bail!(InvalidInput, "a field value is one line");
    }
    let doc = Doc::load(model, path)?;
    let mut out = doc.text.clone();
    match (&doc.parsed.doc, value) {
        (Some(tag), _) => {
            let open = tag.span.clone();
            let (attrs, _) = crate::parse::attr_spans(&doc.scan_view, open.clone())
                .ok_or_else(|| err!(Internal, "internal error: cannot read the <tyr-doc> tag"))?;
            let attr = attrs.iter().find(|a| a.name == name);
            let current = tag
                .attrs
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.as_str());
            if current == value {
                return Ok(false);
            }
            match (attr, value) {
                (Some(a), Some(v)) => {
                    out.replace_range(a.span.clone(), &format!("{name}=\"{}\"", escape_attr(v)))
                }
                (Some(a), None) => {
                    let start = doc.scan_view[..a.span.start].trim_end().len();
                    out.replace_range(start..a.span.end, "");
                }
                (None, Some(v)) => {
                    let at = attrs
                        .last()
                        .map_or(open.start + "<tyr-doc".len(), |a| a.span.end);
                    out.insert_str(at, &format!(" {name}=\"{}\"", escape_attr(v)));
                }
                (None, None) => return Ok(false),
            }
        }
        (None, None) => return Ok(false),
        (None, Some(v)) => {
            let tag = format!("<tyr-doc {name}=\"{}\"/>", escape_attr(v));
            let nl = doc.nl;
            if doc.layout.markdown {
                let block = if doc.tags == TagStyle::Fenced {
                    format!("```xml tyr{nl}{tag}{nl}```{nl}{nl}")
                } else {
                    format!("{tag}{nl}{nl}")
                };
                // Below a first heading (`# Title`, or a line underlined with `=`/`-`), else
                // at the top; after front matter (`---` … `---`) either way.
                let text = doc.text.as_str();
                let line_end = |at: usize| text[at..].find('\n').map_or(text.len(), |p| at + p + 1);
                let is_blank = |a: usize, b: usize| text[a..b].trim().is_empty();
                let mut top = text.len() - text.trim_start_matches('\u{feff}').len();
                if text[top..line_end(top)].trim_end() == "---" {
                    let mut at = line_end(top);
                    while at < text.len() {
                        let next = line_end(at);
                        if matches!(text[at..next].trim_end(), "---" | "...") {
                            top = next;
                            break;
                        }
                        at = next;
                    }
                    while top < text.len() && is_blank(top, line_end(top)) {
                        top = line_end(top);
                    }
                }
                let first_end = line_end(top);
                let underline = |a: usize, b: usize| {
                    let u = text[a..b].trim();
                    !u.is_empty() && (u.chars().all(|c| c == '=') || u.chars().all(|c| c == '-'))
                };
                let heading_end = if text[top..first_end].starts_with('#') {
                    Some(first_end)
                } else if !is_blank(top, first_end)
                    && first_end < text.len()
                    && underline(first_end, line_end(first_end))
                {
                    Some(line_end(first_end))
                } else {
                    None
                };
                match heading_end {
                    None => out.insert_str(top, &block),
                    Some(hend) => {
                        let mut at = hend;
                        while at < text.len() && is_blank(at, line_end(at)) {
                            at = line_end(at);
                        }
                        if at == text.len() && !text.ends_with('\n') {
                            out.push_str(nl);
                            out.push_str(nl);
                            out.push_str(&block);
                        } else if at == hend {
                            out.insert_str(at, &format!("{nl}{block}"));
                        } else {
                            out.insert_str(at, &block);
                        }
                    }
                }
            } else {
                // A plain line comment (not a doc comment), else a block comment.
                let line = doc
                    .styles
                    .iter()
                    .filter_map(|s| match s {
                        crate::formats::CommentStyle::Line { marker } => Some(marker.as_str()),
                        _ => None,
                    })
                    .min_by_key(|m| m.len());
                let text = match line {
                    Some(m) => format!("{m} {tag}{nl}"),
                    None => match doc.styles.iter().find_map(|s| match s {
                        crate::formats::CommentStyle::Block { open, close, .. } => {
                            Some((open.as_str(), close.as_str()))
                        }
                        _ => None,
                    }) {
                        Some((o, c)) => format!("{o} {tag} {c}{nl}"),
                        None => bail!(
                            NotAllowed,
                            "{} has no comments to hold a <tyr-doc> tag",
                            path.display()
                        ),
                    },
                };
                let at = if doc.text.starts_with("#!") {
                    doc.text.find('\n').map_or(doc.text.len(), |p| p + 1)
                } else {
                    0
                };
                out.insert_str(at, &text);
            }
        }
    }
    let check = Doc::from_text(model, path, out.clone())?;
    let now = (check.parsed.doc.as_ref())
        .and_then(|t| t.attrs.iter().find(|(k, _)| k == name))
        .map(|(_, v)| v.as_str());
    if now != value
        || check.parsed.items.len() != doc.parsed.items.len()
        || check
            .parsed
            .diagnostics
            .iter()
            .any(|d| d.code == crate::diagnostic::Code::MisplacedDocTag)
    {
        bail!(
            Internal,
            "setting field '{name}' of the document {} would change it unexpectedly",
            path.display()
        );
    }
    doc.save_checked(&out, model, check)?;
    Ok(true)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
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

    fn item<'a>(id: &str, t: &'a str, links: Vec<(String, String)>) -> NewItem<'a> {
        NewItem {
            id: id.into(),
            item_type: t,
            body: "Title\n\nText.".into(),
            attr_fields: vec![("asil".into(), "B".into())],
            node_fields: vec![("key".into(), "REQ-A-1".into())],
            links: links
                .into_iter()
                .map(|(link_type, target)| NewLink {
                    link_type,
                    target,
                    project: None,
                    reviewed: None,
                    text: None,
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

    /// <tyr-item id="7e3b9a21-5c8d-4f60-a2e4-9d1b6c0f8a37" type="unittest">
    /// Link text is written as it is read back: raw, `&` included, so that a link `tyr link`
    /// writes is not stale at once.
    /// <tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn link_text_written_raw() {
        assert_eq!(
            link_tag_to("refines", B, None, None, Some("R&1")),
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
        assert_eq!(
            link_tag_to("refines", B, Some("org/up-stream"), None, None),
            external
        );
        assert_eq!(
            link_tag_to("refines", B, None, None, None),
            link_tag("refines", B)
        );
        for (file, new_file) in [("r.md", "n.md"), ("t.py", "n.py")] {
            let p = d.path().join(file);
            insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
            let up = NewLink {
                link_type: "refines".into(),
                target: B.into(),
                project: Some("org/up-stream".into()),
                reviewed: None,
                text: None,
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
        assert!(gone && !p.exists());
        assert_eq!(written, std::slice::from_ref(&p));
        insert_item(&m, &Placement::Append(p.clone()), &item(A, "req", vec![])).unwrap();
        std::fs::write(&q, "# B\n").unwrap();
        let ((), written) = recording_writes(|| move_item(&m, &p, A, &q, &MoveTo::End).unwrap());
        assert!(!p.exists());
        assert!(written.contains(&p) && written.contains(&q), "{written:?}");
    }

    /// <tyr-item id="bc9cc924-5037-4ad5-a2f8-8d8a4e2ed829" type="unittest">
    /// The files written on a thread since a mark are given each once, in order; a mark
    /// of another thread, or one older than the files kept, gives none, so that the
    /// workspace reads everything instead.
    /// <tyr-link type="verifies" target="12984bd1-3098-423d-aba2-551023104653"></tyr-link>
    /// </tyr-item>
    #[test]
    fn files_written_since_a_mark() {
        let d = tempfile::tempdir().unwrap();
        let (a, b) = (d.path().join("a.md"), d.path().join("b.md"));
        let before = mark();
        write_atomic(&a, "A").unwrap();
        let between = mark();
        write_atomic(&b, "B").unwrap();
        write_atomic(&a, "AA").unwrap();
        remove_file(&b).unwrap();
        assert_eq!(written_since(before), Some(vec![a.clone(), b.clone()]));
        assert_eq!(written_since(between), Some(vec![b.clone(), a.clone()]));
        assert_eq!(written_since(mark()), Some(vec![]));
        let other = std::thread::spawn(mark).join().unwrap();
        assert_eq!(written_since(other), None);
        for _ in 0..JOURNAL_LEN {
            write_atomic(&a, "A").unwrap();
        }
        assert_eq!(written_since(before), None);
        assert_eq!(written_since(between), None);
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
    /// order of the file, with the rest of the file (CRLF included) as it was; and writing
    /// the ids into 16 times as many items takes less than 40 times as long, best of
    /// five, not a copy of the rest of the file per item.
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

        // Writing the ids into 16 times as many items of a 16 times larger text takes less
        // than 40 times as long (linear: 16), not a copy of the rest of the text per item
        // (quadratic: 256). In turn, best of five, so that load elsewhere slows both alike.
        let texts: Vec<(String, Vec<usize>)> = [1000, 16000]
            .map(|n| {
                let text: String = (0..n).map(item).collect();
                let opens = text.match_indices("<tyr-item").map(|(o, _)| o).collect();
                (text, opens)
            })
            .into();
        let time = |(text, opens): &(String, Vec<usize>)| {
            let mut opens = opens.clone();
            let t = std::time::Instant::now();
            let (out, ids) = with_ids(text, &mut opens);
            let e = t.elapsed();
            assert_eq!(ids.len(), opens.len());
            assert_eq!(
                out.len(),
                text.len() + ids.len() * " id=\"\"".len() + 36 * ids.len()
            );
            e
        };
        let (mut small, mut large) = (std::time::Duration::MAX, std::time::Duration::MAX);
        for _ in 0..5 {
            small = small.min(time(&texts[0]));
            large = large.min(time(&texts[1]));
        }
        let ratio = large.as_secs_f64() / small.as_secs_f64();
        eprintln!("1000 items {small:?}, 16000 items {large:?}: {ratio:.1}");
        assert!(
            ratio < 40.0,
            "1000 items {small:?}, 16000 items {large:?}: {ratio:.1}"
        );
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
