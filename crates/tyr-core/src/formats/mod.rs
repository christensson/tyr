//! File formats: how tyr finds tags in a file and how it writes new items into it.
//!
//! A [`Format`] turns a file's text into two [`Views`] and says how new tags are laid out
//! ([`Layout`]). Both views have exactly the same byte length as the file, so a byte offset in
//! a view is the same offset in the file. Bytes that are not part of a view are replaced by
//! spaces (newlines are kept), which keeps line and column numbers intact and the text valid
//! UTF-8.
//!
//! There are two kinds of formats:
//!
//! - [`MarkdownFormat`]: the whole file is text; code blocks and code spans are examples.
//! - [`CommentFormat`]: only comments are text. It is driven by a [`CommentSpec`] table
//!   (comment markers and string-literal rules), so a new comment-based language is a few
//!   lines of data: built in ([`comment::builtin_specs`]) or declared in `tyr-model.yaml`
//!   (`files: - {name: vhdl, extensions: [.vhd], comments: {line: ["--"]}}`).
//!
//! A format that is neither (say, a structured file) implements [`Format`] directly and is
//! added to [`Registry::builtin`].

pub mod comment;
#[cfg(test)]
mod conformance;
mod markdown;

use std::fmt::Debug;
use std::sync::Arc;

pub use comment::{BlockComment, CommentFormat, CommentSpec, LineComment, StringRule};
pub use markdown::MarkdownFormat;

/// The two views of a file that the tag parser works on.
pub struct Views {
    /// Where tyr tags are searched for.
    pub scan: String,
    /// Where item data and field text are read from.
    pub data: String,
}

/// How tyr writes new tags into a file of a format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Items are document text that follows Markdown block rules: blank lines around tags so
    /// that content between them renders, and the visible (code-span) tag style.
    pub markdown: bool,
    /// The comment style new items are written in when nothing else decides it (the model's
    /// `comment` setting, or the style of items already in the file). `None` for documents.
    pub comment: Option<CommentStyle>,
}

/// A way to write a comment around a new item: one line comment per line (`//`, `///`, `#`)
/// or one block comment (`/* … */`, `/** … */`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentStyle {
    /// `marker` includes a doc character when there is one (`///`).
    Line { marker: String },
    /// `open` includes a doc character when there is one (`/**`). With `star`, continuation
    /// lines start with ` * `.
    Block {
        open: String,
        close: String,
        star: bool,
    },
}

impl CommentStyle {
    /// The name used for `comment:` in the model: the line marker or the block opener.
    pub fn name(&self) -> &str {
        match self {
            CommentStyle::Line { marker } => marker,
            CommentStyle::Block { open, .. } => open,
        }
    }
}

/// A file format. Implementations must keep views byte-aligned with the file (the
/// conformance tests in this module check every registered format).
pub trait Format: Send + Sync + Debug {
    /// The name used for `syntax:` in the model.
    fn name(&self) -> &str;
    /// Extensions (lower case, with dot) of the built-in file type of this format.
    fn default_extensions(&self) -> Vec<String>;
    /// The scan and data views of `text`.
    fn views(&self, text: &str) -> Views;
    /// How new tags are written.
    fn layout(&self) -> Layout;
    /// The comment syntax, for formats that read items from comments.
    fn comments(&self) -> Option<&CommentSpec> {
        None
    }
    /// The comment styles new items can be written in; the first is the primary one.
    fn comment_styles(&self) -> Vec<CommentStyle> {
        self.comments().map(CommentSpec::styles).unwrap_or_default()
    }
}

/// The formats tyr knows by name.
#[derive(Debug, Clone)]
pub struct Registry {
    formats: Vec<Arc<dyn Format>>,
}

/// Other names accepted for built-in formats.
const ALIASES: [(&str, &str); 6] = [
    ("md", "markdown"),
    ("python", "py"),
    ("javascript", "js"),
    ("typescript", "ts"),
    ("rs", "rust"),
    ("sh", "shell"),
];

impl Registry {
    /// Markdown and the built-in comment formats.
    pub fn builtin() -> Registry {
        let mut formats: Vec<Arc<dyn Format>> = vec![Arc::new(MarkdownFormat)];
        formats.extend(
            comment::builtin_specs()
                .into_iter()
                .map(|s| Arc::new(CommentFormat::new(s)) as Arc<dyn Format>),
        );
        Registry { formats }
    }

    pub fn get(&self, name: &str) -> Option<Arc<dyn Format>> {
        let name = ALIASES
            .iter()
            .find(|(a, _)| *a == name)
            .map_or(name, |(_, n)| n);
        self.formats.iter().find(|f| f.name() == name).cloned()
    }

    pub fn all(&self) -> &[Arc<dyn Format>] {
        &self.formats
    }

    pub fn names(&self) -> Vec<&str> {
        self.formats.iter().map(|f| f.name()).collect()
    }
}

/// Views of Markdown-like text: `data` is the text that counts (the whole file, or only
/// comment text with markers blanked). Tags inside code spans and fenced blocks are examples,
/// not items; `max_fence_indent` is 3 for Markdown files and unlimited for comment text,
/// whose indentation includes the blanked comment markers.
pub(crate) fn markdown_views(data: String, max_fence_indent: usize) -> Views {
    let (scan, delimiters) = markdown::mask_markdown_code(&data, max_fence_indent);
    // The backticks around a visible tag are not part of the item's text either.
    let mut keep = vec![true; data.len()];
    for r in delimiters {
        keep[r].iter_mut().for_each(|k| *k = false);
    }
    Views {
        scan,
        data: apply_mask(&data, &keep),
    }
}

/// Blank `keep == false` bytes, keeping newlines. Multi-byte characters are blanked byte by
/// byte, so the result stays valid UTF-8.
pub(crate) fn apply_mask(text: &str, keep: &[bool]) -> String {
    let bytes: Vec<u8> = text
        .bytes()
        .zip(keep)
        .map(|(b, &k)| {
            if k || b == b'\n' || b == b'\r' {
                b
            } else {
                b' '
            }
        })
        .collect();
    // Mask boundaries always fall on ASCII bytes (comment markers, newlines, fences), so
    // whole characters are kept or blanked and the result is valid UTF-8.
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into())
}

pub(crate) fn memchr_nl(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map(|p| from + p)
        .unwrap_or(bytes.len())
}

/// Turn a slice of a view into clean text: drop CR, trim trailing whitespace on each line,
/// remove the indentation common to all non-blank lines, drop leading and trailing blank lines
/// and collapse runs of blank lines to one.
pub fn clean_block(s: &str) -> String {
    let lines: Vec<&str> = s
        .split('\n')
        .map(|l| l.trim_end_matches(['\r', ' ', '\t']))
        .collect();
    let indent = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    let mut out: Vec<&str> = Vec::new();
    for l in &lines {
        let l = if l.len() >= indent { &l[indent..] } else { "" };
        if l.is_empty() && out.last().is_none_or(|p| p.is_empty()) {
            continue;
        }
        out.push(l);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

/// The views of `text` in the built-in format `name`; for tests.
#[cfg(test)]
pub(crate) fn views(name: &str, text: &str) -> Views {
    Registry::builtin()
        .get(name)
        .unwrap_or_else(|| panic!("no format {name}"))
        .views(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="dde71f40-c001-4b19-98ef-d124e93fc1eb" type="unittest">
    /// Item data from comments is dedented with blank lines collapsed.
    /// <tyr-link type="verifies" target="9ef9e776-4cc3-4b73-87d0-95c702affe5d"/>
    /// </tyr-item>
    #[test]
    fn clean_block_dedents() {
        assert_eq!(clean_block("\n   a\n     b\n\n\n   c  \n\n"), "a\n  b\n\nc");
    }

    /// <tyr-item id="4069117b-b16f-4030-9b0f-50b149ea88e1" type="unittest">
    /// Views keep byte offsets with CRLF line endings and multibyte text.
    /// <tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"/>
    /// </tyr-item>
    #[test]
    fn crlf_and_multibyte() {
        let t = "// å <x>\r\nlet ö = 1;\r\n";
        let s = views("rust", t).scan;
        assert!(s.contains("å <x>"));
        assert!(s.contains("\r\n"));
    }

    /// <tyr-item id="bf751eae-756e-432e-a704-ea0348cfa351" type="unittest">
    /// Formats are found by name and alias in one registry with unique names.
    /// <tyr-link type="verifies" target="0781995f-0aa2-4c75-9b0b-b27dac824628"/>
    /// </tyr-item>
    #[test]
    fn aliases() {
        let r = Registry::builtin();
        for (a, n) in ALIASES {
            assert_eq!(r.get(a).unwrap().name(), n);
        }
        assert!(r.get("nope").is_none());
        let mut names = r.names();
        let len = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), len, "duplicate format names");
    }
}
