//! Text edits on requirement files: insert items, add and remove links, assign ids.
//!
//! Every edit re-reads and re-parses the file it changes, so it never works from stale
//! offsets, keeps the file's line endings and comment style, and writes atomically.

use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use crate::{Context, Result, bail, err};

use crate::formats::{CommentStyle, Layout};
use crate::model::{FileType, Model, TagStyle};
use crate::parse::{RawItem, escape_attr};
use crate::scan::{FileScan, canonical_id, read_text, scan_text};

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
    nl: &'static str,
    parsed: FileScan,
}

impl Doc {
    fn load(model: &Model, path: &Path) -> Result<Doc> {
        let text = read_text(path)
            .with_context(|| format!("cannot read {}", path.display()))?
            .ok_or_else(|| err!(InvalidInput, "{} is not valid UTF-8", path.display()))?;
        Doc::from_text(model, path, text)
    }

    fn from_text(model: &Model, path: &Path, text: String) -> Result<Doc> {
        let ft = model.file_type_for(path).ok_or_else(|| {
            err!(
                NotAllowed,
                "{} is not a file type the model knows",
                path.display()
            )
        })?;
        let layout = ft.layout();
        let tags = ft.tags;
        let rel = model.rel_path(path);
        let parsed = scan_text(model, path, &rel, &text).ok_or_else(|| {
            err!(
                NotAllowed,
                "{} is not a file type the model knows",
                path.display()
            )
        })?;
        let views = ft.format.views(&text);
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
            parsed,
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

    /// (line start, offset of the first content character on that line, as seen in the scan
    /// view) for the line holding `offset`.
    fn line_info(&self, offset: usize) -> (usize, usize) {
        let ls = self.text[..offset].rfind('\n').map(|p| p + 1).unwrap_or(0);
        let first = self.scan_view[ls..offset]
            .find(|c: char| !c.is_whitespace() && c != '\u{feff}')
            .map(|p| ls + p)
            .unwrap_or(offset);
        (ls, first)
    }

    /// Text before the content on the line holding `offset`: indentation and comment marker.
    fn prefix_at(&self, offset: usize) -> String {
        let (ls, first) = self.line_info(offset);
        self.prefix(ls, first)
    }

    /// The prefix `text[ls..first]`, without a byte-order mark or the opening backtick of a
    /// visible tag (blank in the scan view, so `line_info` skips it).
    fn prefix(&self, ls: usize, first: usize) -> String {
        self.text[ls..first]
            .trim_start_matches('\u{feff}')
            .trim_end_matches('`')
            .to_string()
    }

    /// The comment style of the comment holding `offset`, if any: a line comment whose marker
    /// is the whole prefix of the line, or the block comment opened last before `offset` and
    /// not closed since.
    fn style_at(&self, offset: usize) -> Option<CommentStyle> {
        let prefix = self.prefix_at(offset);
        let p = prefix.trim();
        if let Some(s) = self
            .styles
            .iter()
            .find(|s| matches!(s, CommentStyle::Line { marker } if marker == p))
        {
            return Some(s.clone());
        }
        let before = &self.text[..offset];
        self.styles
            .iter()
            .filter_map(|s| match s {
                CommentStyle::Block { open, close, .. } => {
                    let at = before.rfind(open.as_str())?;
                    (!before[at + open.len()..].contains(close.as_str())).then_some((
                        at,
                        open.len(),
                        s,
                    ))
                }
                CommentStyle::Line { .. } => None,
            })
            // The nearest opener; at the same place the longest (`/**` rather than `/*`).
            .max_by_key(|(at, len, _)| (*at, *len))
            .map(|(_, _, s)| s.clone())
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
        self.tag_blocks
            .iter()
            .find(|r| r.contains(&offset))
            .cloned()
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

    /// The views of the current text (only `tag_blocks` is filled).
    fn views(&self) -> crate::formats::Views {
        crate::formats::Views {
            scan: String::new(),
            data: String::new(),
            tag_blocks: self.tag_blocks.clone(),
        }
    }

    fn save(&self, new_text: &str) -> Result<()> {
        write_atomic(&self.path, new_text)
    }
}

pub fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Write via a temporary file in the same directory and a rename, which replaces the target
/// on Windows as well as on Unix.
pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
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
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        err!(Io, "cannot replace {}: {e}", path.display())
    })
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
    /// (link type, canonical target id)
    pub links: Vec<(String, String)>,
}

pub enum Placement {
    /// Append at the end of the file (created if missing).
    Append(PathBuf),
    /// Insert after the item with this id, in `path`.
    After { path: PathBuf, id: String },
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
    format!(
        "<tyr-link type=\"{}\" target=\"{}\"/>",
        escape_attr(link_type),
        escape_attr(target)
    )
}

/// The lines of a new item, without prefix or line endings.
pub fn item_lines(layout: &Layout, tags: TagStyle, item: &NewItem) -> Vec<String> {
    let mut open = format!(
        "<tyr-item id=\"{}\" type=\"{}\"",
        escape_attr(&item.id),
        escape_attr(item.item_type)
    );
    for (k, v) in &item.attr_fields {
        open.push_str(&format!(" {k}=\"{}\"", escape_attr(v)));
    }
    open.push('>');

    let md = layout.markdown;
    let mut nodes: Vec<String> = item
        .node_fields
        .iter()
        .map(|(k, v)| format!("<tyr-field name=\"{}\">{v}</tyr-field>", escape_attr(k)))
        .collect();
    nodes.extend(item.links.iter().map(|(t, target)| link_tag(t, target)));
    nodes.push("</tyr-item>".into());
    let body = item.body.trim_end().lines().map(str::to_string);
    if md && tags == TagStyle::Fenced {
        // The open tag in one tag block above the text, the other tags in one below it.
        let mut lines = tag_block(&[open]);
        lines.push(String::new());
        lines.extend(body);
        lines.push(String::new());
        lines.extend(tag_block(&nodes));
        return lines;
    }
    let mut lines = vec![open];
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

/// `lines` as a new comment (or as document text without a style), indented by `indent`.
/// Returns the text and the number of lines before the first of `lines`.
pub fn comment_block(
    lines: &[String],
    indent: &str,
    style: Option<&CommentStyle>,
    nl: &str,
) -> (String, usize) {
    match style {
        None => (join_lines(lines, indent, nl), 0),
        Some(CommentStyle::Line { marker }) => {
            (join_lines(lines, &format!("{indent}{marker} "), nl), 0)
        }
        Some(CommentStyle::Block { open, close, star }) => {
            let (cont, end) = if *star {
                (format!("{indent} * "), format!("{indent} {close}"))
            } else {
                (indent.to_string(), format!("{indent}{close}"))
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
        &item_lines(&layout, ft.tags, item),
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
            let style = if text.is_empty() {
                ft.comment.clone().or(ft.layout().comment)
            } else {
                let doc = Doc::from_text(model, path, text.clone())?;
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
                &item_lines(&ft.layout(), ft.tags, item),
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
            let line = open_line(&out, check.item(&item.id)?);
            write_atomic(path, &out)?;
            Ok((path.clone(), line))
        }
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
            let lines = item_lines(&doc.layout, doc.tags, item);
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
            let (body, _) = comment_block(&lines, &prefix, style.as_ref(), nl);
            let mut out = doc.text.clone();
            out.insert_str(at, &format!("{lead}{body}"));
            let check = Doc::from_text(model, path, out.clone())?;
            let line = open_line(&out, check.item(&item.id)?);
            doc.save(&out)?;
            Ok((path.clone(), line))
        }
    }
}

/// The 1-based line of an item's open tag.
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
    // Write in the item's own style, so that an edit never mixes styles in an item.
    let nl = doc.nl;
    let mut out = doc.text.clone();
    if doc.layout.markdown && doc.block_at(close.start).is_some() {
        // In the close tag's tag block, on the line before it.
        let (ls, first) = doc.line_info(close.start);
        let indent = doc.prefix(ls, first);
        out.insert_str(
            close.start,
            &format!("{}{nl}{indent}", link_tag(link_type, target)),
        );
        return finish_link(model, path, &doc, out, from_id, link_type, target);
    }
    let visible = doc.layout.markdown && doc.text[..close.start].ends_with('`');
    let tag = if visible {
        code_span(&link_tag(link_type, target))
    } else {
        link_tag(link_type, target)
    };
    // 1. After the last existing link, when it sits alone at the end of its line.
    let last_link = it.links.iter().max_by_key(|l| l.span.end);
    let after_last = last_link.and_then(|l| {
        let le = doc.line_end(l.span.end);
        let (ls, first) = doc.line_info(l.span.start);
        doc.scan_view[l.span.end..le]
            .trim()
            .is_empty()
            .then(|| (le, doc.prefix(ls, first)))
    });
    let (ls, first) = doc.line_info(close.start);
    if let Some((le, prefix)) = after_last {
        // Visible tags are separated by a blank line.
        let blank = if visible {
            format!("{nl}{}", prefix.trim_end())
        } else {
            String::new()
        };
        let insert = format!("{blank}{nl}{prefix}{tag}");
        out.insert_str(le, &insert);
    } else if first == close.start {
        // 2. Above the close tag. Code-span tags go before any blank lines that precede it,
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
        insert.push_str(&tag);
        insert.push_str(nl);
        if at == ls && visible {
            // No blank line before `</tyr-item>` yet: add one.
            insert.push_str(nl);
        }
        out.insert_str(at, &insert);
    } else {
        // 3. Text before the close tag on the same line: break the line.
        let prefix = doc.prefix_at(it.open.start);
        out.insert_str(close.start, &format!("{nl}{prefix}{tag}{nl}{prefix}"));
    }
    finish_link(model, path, &doc, out, from_id, link_type, target)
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
    doc.save(&out)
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
    doc.save(&out)?;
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
/// style before fences) are rewritten either way. Every attribute stays as written.
/// Returns the number of items rewritten.
pub fn convert_tags(model: &Model, path: &Path) -> Result<usize> {
    let doc = Doc::load(model, path)?;
    if !doc.layout.markdown {
        return Ok(0);
    }
    let want = doc.tags;
    let off = |d: &Doc, raw: &RawItem| {
        raw.convertible(&d.text) && !raw.written_style(&d.text, &d.views()).is(want)
    };
    let count = doc.parsed.raw.iter().filter(|r| off(&doc, r)).count();
    if count == 0 {
        return Ok(0);
    }

    // 1. Unwrap: tags of those items become plain, wherever they are.
    let mut blocks: Vec<Range<usize>> = Vec::new();
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    for raw in doc.parsed.raw.iter().filter(|r| off(&doc, r)) {
        for span in raw.tag_spans() {
            if let Some(b) = doc.block_at(span.start) {
                if !blocks.contains(&b) {
                    blocks.push(b);
                }
            } else if doc.text[..span.start].ends_with('`') {
                edits.push(to_plain(&doc, span));
            }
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

    // 2. Wrap: for `fenced`, each group of an item's tags becomes one tag block. Items whose
    // block was shared with an unwrapped one are wrapped again here too.
    if want == TagStyle::Fenced {
        let plain = Doc::from_text(model, path, out.clone())?;
        let views = plain.views();
        let mut edits = Vec::new();
        for raw in &plain.parsed.raw {
            if !raw.convertible(&plain.text) || raw.written_style(&plain.text, &views).is(want) {
                continue;
            }
            for group in tag_groups(&plain.text, raw) {
                edits.push(wrap_group(&plain, &group));
            }
        }
        out = apply_edits(&plain.text, edits);
    }

    // The items must read back exactly as before, only in the other style.
    let check = Doc::from_text(model, path, out.clone())?;
    let same = |a: &FileScan, b: &FileScan| {
        a.items.len() == b.items.len()
            && a.items.iter().zip(&b.items).all(|(x, y)| {
                x.raw_id == y.raw_id
                    && x.item_type == y.item_type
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
    };
    if !same(&doc.parsed, &check.parsed) || check.parsed.raw.iter().any(|r| off(&check, r)) {
        bail!(
            Internal,
            "internal error: rewriting the tags of {} did not read back the same items",
            path.display()
        );
    }
    doc.save(&out)?;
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
    let indent: String = before
        .trim_start_matches('\u{feff}')
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    let tags: Vec<String> = group.iter().map(|r| text[r.clone()].to_string()).collect();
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
    let start = if before.trim_start_matches('\u{feff}').trim().is_empty() {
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
    opens.sort_by_key(|&o| std::cmp::Reverse(o));
    let mut out = doc.text.clone();
    let mut ids = Vec::new();
    for o in opens {
        let id = new_id();
        out.insert_str(o + "<tyr-item".len(), &format!(" id=\"{id}\""));
        ids.push(id);
    }
    if !ids.is_empty() {
        doc.save(&out)?;
    }
    ids.reverse();
    Ok(ids)
}

/// Mark the item `id` obsolete (`obsolete="true"` on its open tag) or, with `obsolete`
/// false, remove the attribute. Other attributes stay as written. Returns whether the file
/// changed; the result is re-parsed to confirm the item reads back as intended.
pub fn set_obsolete(model: &Model, path: &Path, id: &str, obsolete: bool) -> Result<bool> {
    let doc = Doc::load(model, path)?;
    let raw = doc.item(id)?;
    let open = raw.open.clone();
    let tag = &doc.text[open.clone()];
    // The attribute as written: ` obsolete="…"` or with single quotes.
    let re = regex::Regex::new(r#"\s+obsolete\s*=\s*("[^"]*"|'[^']*')"#).expect("valid regex");
    let current = re.find(tag);
    let mut out = doc.text.clone();
    match (current, obsolete) {
        (Some(m), true) => {
            if raw.attr("obsolete").map(str::trim) == Some("true") {
                return Ok(false);
            }
            out.replace_range(
                open.start + m.start()..open.start + m.end(),
                " obsolete=\"true\"",
            );
        }
        (Some(m), false) => out.replace_range(open.start + m.start()..open.start + m.end(), ""),
        (None, true) => {
            // Before the `>` (or `/>`) that ends the open tag.
            let end = tag
                .trim_end_matches('>')
                .trim_end_matches('/')
                .trim_end()
                .len();
            out.insert_str(open.start + end, " obsolete=\"true\"");
        }
        (None, false) => return Ok(false),
    }
    let check = Doc::from_text(model, path, out.clone())?;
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
    doc.save(&out)?;
    Ok(true)
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().hyphenated().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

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
            links,
        }
    }

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";

    /// <tyr-item id="c14474c9-79ce-4964-a98c-bea5f3de35a6" type="unittest">
    /// Append a Markdown item, then add and remove a link.
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"/>
    /// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"/>
    /// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"/>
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
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"/>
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
        assert_eq!(convert_tags(&visible, &p).unwrap(), 1);
        let v = std::fs::read_to_string(&p).unwrap();
        assert_eq!(
            v,
            format!(
                "# Reqs\n\n```xml tyr\n<tyr-item id=\"{A}\" type=\"req\" asil=\"B\">\n```\n\nTitle\n\nText.\n\n```xml tyr\n<tyr-field name=\"key\">REQ-A-1</tyr-field>\n<tyr-link type=\"refines\" target=\"{B}\"/>\n</tyr-item>\n```\n"
            )
        );
        assert_eq!(convert_tags(&visible, &p).unwrap(), 0);
        assert_eq!(convert_tags(&hidden, &p).unwrap(), 1);
        assert_eq!(convert_tags(&hidden, &p).unwrap(), 0);
        assert_eq!(convert_tags(&visible, &p).unwrap(), 1);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), v);
        // Tags sharing a line with text get lines of their own.
        std::fs::write(&p, format!("<tyr-item id=\"{C}\" type=\"req\">Text <tyr-link type=\"refines\" target=\"{A}\"/></tyr-item>\n")).unwrap();
        assert_eq!(convert_tags(&visible, &p).unwrap(), 1);
        assert_eq!(
            std::fs::read_to_string(&p).unwrap(),
            format!(
                "```xml tyr\n<tyr-item id=\"{C}\" type=\"req\">\n```\n\nText\n\n```xml tyr\n<tyr-link type=\"refines\" target=\"{A}\"/>\n</tyr-item>\n```\n"
            )
        );
    }

    /// <tyr-item id="b34ba67b-198b-4fed-9426-ba9b2ed88a04" type="unittest">
    /// Insert after an item in a CRLF code file, keeping style and line endings.
    /// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"/>
    /// <tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"/>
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

    /// <tyr-item id="2e3e4052-f629-4f7e-bada-1197d8a8dd95" type="unittest">
    /// Append a Python item and assign ids to items without one.
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"/>
    /// <tyr-link type="verifies" target="e98d3af7-a9b1-432d-8ef4-ae8f82f6c7fe"/>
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

    /// <tyr-item id="6ba79d64-7aca-463e-94e6-5cfa407b5c97" type="unittest">
    /// A link is added to an item whose close tag shares a line with text.
    /// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"/>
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
    /// <tyr-link type="verifies" target="af3051e2-63e0-491a-9aac-09e01caaa7e9"/>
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
    /// <tyr-link type="verifies" target="77f37c01-2445-45ce-874b-d3bd59ce5253"/>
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
    /// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"/>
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
    /// <tyr-link type="verifies" target="d13da0f9-f315-45e6-a2a5-2762294f361f"/>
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

    /// <tyr-item id="316fb613-290d-4446-af38-5f40790506a2" type="unittest">
    /// In `xml tyr` blocks: links go into the block of the close tag, a block left empty by
    /// a removed link goes with its fences, and the result reads back the same.
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"/>
    /// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"/>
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
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"/>
    /// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"/>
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
    /// <tyr-link type="verifies" target="837bb35a-9667-4396-a091-09dabd4e7527"/>
    /// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"/>
    /// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"/>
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
        assert_eq!(convert_tags(&fenced, &p).unwrap(), 2);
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
        assert_eq!(convert_tags(&hidden, &p).unwrap(), 2);
        let plain = std::fs::read_to_string(&p).unwrap();
        assert!(!plain.contains('`'), "{plain}");
        assert!(plain.contains(r#"fp="k1"/>"#) && plain.contains(r#"x-note="keep">"#));
        assert_eq!(convert_tags(&fenced, &p).unwrap(), 2);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
    }
}
