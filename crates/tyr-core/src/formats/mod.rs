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
//! - [`MarkdownFormat`]: the whole file is text; code blocks and code spans are examples,
//!   except `xml tyr` blocks, which hold tags.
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
pub(crate) mod title;

use std::borrow::Cow;
use std::fmt::Debug;
use std::sync::Arc;

pub use comment::{BlockComment, CommentFormat, CommentSpec, LineComment, StringRule};
#[cfg(test)]
pub(crate) use markdown::markdown_heading;
pub use markdown::{MarkdownFormat, is_tag_block_info, markdown_title, tag_block_fence};
pub(crate) use markdown::{document_heading, document_title};
pub(crate) use title::title_in_heading;
pub use title::{clean_title, title_as_markdown, title_as_markdown_in_html};

/// The two views of a file that the tag parser works on.
pub struct Views {
    /// Where tyr tags are searched for.
    pub scan: String,
    /// Where item data and field text are read from.
    pub data: String,
    /// Content ranges of tag blocks (Markdown fences with the info string `xml tyr`), whose
    /// tags are real; empty for other formats. In the order of the text and disjoint, so
    /// that the block at an offset is found by bisection.
    pub tag_blocks: Vec<std::ops::Range<usize>>,
    /// The first region that runs to the end of the text, never closed: a code fence
    /// (also in a comment), or a string literal of several lines. Tags after its opener
    /// are hidden in it.
    pub unclosed: Option<Unclosed>,
    /// The other fences of Markdown, closed, that hold the tag of an item: examples. In the
    /// order of the text and disjoint.
    pub examples: Vec<Example>,
    /// Where the opening tags of tyr's start, outside code, that do not parse with the code
    /// spans in them as written, in the order of the text. One that parses in [`Views::scan`]
    /// is read without what stood there.
    pub cut: Vec<usize>,
}

/// A code fence that is no tag block ([`Views::examples`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Example {
    pub content: std::ops::Range<usize>,
    /// What follows the fence's marks: the language.
    pub info: std::ops::Range<usize>,
}

/// A region of code that is never closed ([`Views::unclosed`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unclosed {
    /// The byte offset of its opener.
    pub at: usize,
    /// A code fence; else a string literal.
    pub fence: bool,
}

impl Views {
    /// Whether `offset` lies in a tag block.
    pub fn in_tag_block(&self, offset: usize) -> bool {
        tag_block_at(&self.tag_blocks, offset).is_some()
    }
}

/// The block of `blocks` (in the order of the text, disjoint) holding `offset`, if any;
/// found by bisection, so that asking for every tag of a large file stays linear.
pub(crate) fn tag_block_at(
    blocks: &[std::ops::Range<usize>],
    offset: usize,
) -> Option<std::ops::Range<usize>> {
    let i = blocks.partition_point(|r| {
        #[cfg(test)]
        crate::growth::step();
        r.start <= offset
    });
    i.checked_sub(1)
        .map(|i| blocks[i].clone())
        .filter(|r| r.contains(&offset))
}

/// How tyr writes new tags into a file of a format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    /// Items are document text that follows Markdown block rules: blank lines around tags so
    /// that content between them renders, and tags in `xml tyr` blocks unless `tags: hidden`.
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

    /// Is it a documentation comment (`///`, `//!`, `/**`, `/*!`), whose text rustdoc and
    /// Doxygen render as Markdown?
    pub fn is_doc(&self) -> bool {
        matches!(self.name(), "///" | "//!" | "/**" | "/*!")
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
    /// Markdown block rules apply ([`Layout::markdown`]); asked per item, so a format whose
    /// layout is costly to build says so without building it.
    fn is_markdown(&self) -> bool {
        self.layout().markdown
    }
    /// The comment syntax, for formats that read items from comments.
    fn comments(&self) -> Option<&CommentSpec> {
        None
    }
    /// The title of an item from its text (tags excluded). By default the first non-empty
    /// line, without inline Markdown.
    fn title(&self, data: &str) -> Option<String> {
        self.title_as_written(data).map(|t| self.plain_title(&t))
    }
    /// The Markdown that [`Format::title`] is the plain text of, as it stands in the text, the
    /// lines it is wrapped over joined by spaces.
    fn title_as_written<'a>(&self, data: &'a str) -> Option<Cow<'a, str>> {
        first_line_as_written(data, clean_title).map(Cow::Borrowed)
    }
    /// The plain text of a title written in this format.
    fn plain_title(&self, written: &str) -> String {
        clean_title(written)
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

/// Where a title starts in the line of text `l`: after its `#`s, or a list entry's bullet and
/// task box.
pub(crate) fn title_start(l: &str) -> usize {
    let Some(entry) = ["- ", "* ", "+ "].iter().find_map(|b| l.strip_prefix(b)) else {
        return l.len() - l.trim_start_matches('#').len();
    };
    let entry = entry.trim_start();
    let text = (["[ ] ", "[x] ", "[X] "].iter())
        .find_map(|b| entry.strip_prefix(b))
        .unwrap_or(entry);
    l.len() - text.trim_start_matches('#').trim_start().len()
}

/// The first non-empty line of `data`, without leading `#`s, a list entry's bullet and task
/// box, and inline Markdown.
pub fn first_line_title(data: &str) -> Option<String> {
    first_line_as_written(data, clean_title).map(clean_title)
}

/// The first non-empty line as [`first_line_title`] reads it, with its inline Markdown;
/// `None` when `plain` leaves nothing of it.
fn first_line_as_written(data: &str, plain: fn(&str) -> String) -> Option<&str> {
    let line = data.lines().map(str::trim).find(|l| !l.is_empty())?;
    let text = line[title_start(line)..].trim_start();
    (!title::is_blank(text, plain)).then_some(text)
}

/// The longest title a sentence of a comment makes, in characters.
pub const SENTENCE_MAX: usize = 200;

/// The first line as title in a comment, with its inline Markdown, or, when that line ends no
/// sentence and the paragraph goes on, the paragraph up to the end of its first sentence (`.`,
/// `?` or `!` before a space or the end, not in `e.g.`, `i.e.`, `etc.`, `cf.`, `vs.`), its
/// lines joined by spaces: a comment wraps a sentence over lines. The paragraph ends at a
/// blank line or a line starting a list item, fence, heading, quote, table or tag. The first
/// line alone when no sentence ends within [`SENTENCE_MAX`] characters.
fn first_sentence_as_written(data: &str) -> Option<Cow<'_, str>> {
    let plain = title::clean_comment_title;
    let mut lines = data.lines().map(str::trim).skip_while(|l| l.is_empty());
    let first = lines.next()?;
    if sentence_end(first).is_none() {
        let mut text = first.to_string();
        for l in lines.take_while(|l| !l.is_empty() && !starts_block(l)) {
            text.push(' ');
            text.push_str(l);
            if let Some(end) = sentence_end(&text) {
                text.truncate(end);
                let written = text.split_off(title_start(&text));
                if plain(&written).chars().count() <= SENTENCE_MAX {
                    return Some(Cow::Owned(written));
                }
                break;
            }
            if text.chars().count() > SENTENCE_MAX {
                break;
            }
        }
    }
    first_line_as_written(data, plain).map(Cow::Borrowed)
}

/// Where the first sentence of `s` ends: after a `.`, `?` or `!` followed by a space or
/// the end, unless the word is an abbreviation.
fn sentence_end(s: &str) -> Option<usize> {
    const ABBREVIATIONS: [&str; 5] = ["e.g.", "i.e.", "etc.", "cf.", "vs."];
    s.char_indices().find_map(|(i, c)| {
        // Only these end one; the word before them is looked at only then.
        if !matches!(c, '.' | '?' | '!') {
            return None;
        }
        let end = i + c.len_utf8();
        let after = &s[end..];
        let word = s[..end].rsplit(char::is_whitespace).next().unwrap_or("");
        let word = word.trim_start_matches(['(', '"', '\'']).to_lowercase();
        ((after.is_empty() || after.starts_with(char::is_whitespace))
            && !(c == '.' && ABBREVIATIONS.contains(&word.as_str())))
        .then_some(end)
    })
}

/// Whether a (trimmed) line starts a Markdown block of its own rather than going on with
/// a paragraph: a list item, a fence, a heading, a quote, a table row or a tag.
fn starts_block(l: &str) -> bool {
    let numbered = {
        let digits = l.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && (l[digits..].starts_with(". ") || l[digits..].starts_with(") "))
    };
    numbered
        || ["- ", "* ", "+ ", "```", "~~~", "#", ">", "|", "<"]
            .iter()
            .any(|p| l.starts_with(p))
}

/// Views of Markdown-like text: `data` is the text that counts (the whole file, or only
/// comment text with markers blanked). Tags inside code spans and fenced blocks are examples,
/// not items; `max_fence_indent` is 3 for Markdown files and unlimited for comment text,
/// whose indentation includes the blanked comment markers.
pub(crate) fn markdown_views(data: String, max_fence_indent: usize, tag_blocks: bool) -> Views {
    let m = markdown::mask_markdown_code(&data, max_fence_indent, tag_blocks);
    // One pass over the lines finds them: in order and disjoint, as `tag_block_at` needs.
    debug_assert!(m.tag_blocks.windows(2).all(|w| w[0].end <= w[1].start));
    // The backticks around a visible tag, and the fence lines of a tag block, are not part
    // of the item's text either.
    let mut keep = vec![true; data.len()];
    for r in m.delimiters {
        keep[r].iter_mut().for_each(|k| *k = false);
    }
    Views {
        scan: m.scan,
        data: apply_mask(&data, &keep),
        tag_blocks: m.tag_blocks,
        unclosed: m.unclosed.map(|at| Unclosed { at, fence: true }),
        examples: m.examples,
        cut: m.cut,
    }
}

/// Markdown text with its code (fenced blocks, code spans) blanked to spaces, byte for
/// byte: tags found in it are tags, not examples.
pub(crate) fn code_blanked(text: &str) -> String {
    markdown::mask_markdown_code(text, 3, false).scan
}

/// [`code_blanked`] with the content of tag blocks kept: what tags are looked for in.
pub(crate) fn code_but_tags_blanked(text: &str) -> String {
    markdown::mask_markdown_code(text, 3, true).scan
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
    let lines = || s.split('\n').map(|l| l.trim_end_matches(['\r', ' ', '\t']));
    let indent = lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    let mut out = String::with_capacity(s.len());
    // A blank line is written only once a line with text follows it.
    let mut blank = false;
    for l in lines() {
        // Only a line of white space can be indented less, or end inside a character (a
        // no-break space): it is blank.
        let l = l.get(indent..).unwrap_or("");
        if l.is_empty() {
            blank = !out.is_empty();
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank { "\n\n" } else { "\n" });
        }
        blank = false;
        out.push_str(l);
    }
    out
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

    /// <tyr-item id="00654c80-850d-45b5-98e1-423288030d8c" type="unittest">
    /// The tag block at an offset, found by bisection: its first byte is in it and the
    /// closing fence's is not, an empty block (a fence closed at once) holds nothing, and
    /// offsets before, between and after the blocks have none; with CRLF line endings too.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tag_block_at_its_boundaries() {
        let blocks = [3..5, 9..9, 20..22];
        let at = |o| tag_block_at(&blocks, o);
        assert_eq!(at(2), None);
        assert_eq!(at(3), Some(3..5));
        assert_eq!(at(4), Some(3..5));
        assert_eq!(at(5), None);
        assert_eq!(at(9), None);
        assert_eq!(at(15), None);
        assert_eq!(at(20), Some(20..22));
        assert_eq!(at(21), Some(20..22));
        assert_eq!(at(22), None);
        assert_eq!(tag_block_at(&[], 0), None);
        for nl in ["\n", "\r\n"] {
            let t = [
                "a",
                "```xml tyr",
                "<x/>",
                "```",
                "```xml tyr",
                "```",
                "b",
                "```xml tyr",
                "<y/>",
            ]
            .join(nl);
            let v = views("markdown", &t);
            let (x, y) = (t.find("<x/>").unwrap(), t.find("<y/>").unwrap());
            assert_eq!(v.tag_blocks.len(), 3, "{t:?}");
            assert!(v.in_tag_block(x) && v.in_tag_block(y));
            assert!(v.in_tag_block(t.len() - 1));
            assert!(!v.in_tag_block(x - 1), "the opening fence's line end");
            let close = x + "<x/>".len() + nl.len();
            assert!(v.in_tag_block(close - 1) && !v.in_tag_block(close));
            let empty = v.tag_blocks[1].clone();
            assert!(empty.is_empty() && !v.in_tag_block(empty.start));
            assert!(!v.in_tag_block(t.find('b').unwrap()));
        }
    }

    /// <tyr-item id="dde71f40-c001-4b19-98ef-d124e93fc1eb" type="unittest">
    /// Item data from comments is dedented with blank lines collapsed: leading and trailing
    /// blank lines dropped, CR and trailing tabs left out, tabs counted as indentation, and
    /// a line of only white space blank.
    /// <tyr-link type="verifies" target="9ef9e776-4cc3-4b73-87d0-95c702affe5d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn clean_block_dedents() {
        assert_eq!(clean_block("\n   a\n     b\n\n\n   c  \n\n"), "a\n  b\n\nc");
        assert_eq!(
            clean_block(" \r\n\t\ta\t\r\n\t\t\tb\r\n \r\n\t\r\n\t\tc\r\n\r\n"),
            "a\n\tb\n\nc"
        );
        assert_eq!(clean_block("  a\n \n  b"), "a\n\nb");
        assert_eq!(clean_block(" \n\n"), "");
        // A line of other white space, which the indentation would cut inside a character.
        assert_eq!(clean_block(" a\n\u{a0}\n b"), "a\n\nb");
    }

    /// <tyr-item id="4069117b-b16f-4030-9b0f-50b149ea88e1" type="unittest">
    /// Views keep byte offsets with CRLF line endings and multibyte text.
    /// <tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"></tyr-link>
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
    /// <tyr-link type="verifies" target="0781995f-0aa2-4c75-9b0b-b27dac824628"></tyr-link>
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

    /// <tyr-item id="e4d5c232-0f32-41b4-87b5-8a6b1fd48338" type="unittest">
    /// Markdown and comment items take their first heading as title (ATX or setext, not in a
    /// code fence), else Markdown items their first line and comment items their first
    /// sentence, wrapped over lines (not into a list or a fence, not at `e.g.`), up to 200
    /// characters; emphasis and link syntax are removed, code spans kept.
    /// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn titles() {
        let md = |t: &str| markdown_title(t).unwrap_or_default();
        assert_eq!(md("### Browse traces ###\n\ntext"), "Browse traces");
        assert_eq!(md("Intro text.\n\n## The *real* title\n"), "The real title");
        assert_eq!(md("Setext title\n===\n\nx"), "Setext title");
        assert_eq!(md("para\n\nSub\n---\n"), "Sub");
        assert_eq!(md("```\n# not a title\n```\n# Title"), "Title");
        assert_eq!(
            md("No heading, **bold** [link](http://x) `a_b`"),
            "No heading, bold link `a_b`"
        );
        assert_eq!(md("#hashtag line"), "hashtag line");
        // A list entry without its bullet.
        assert_eq!(md("- **one** a\n- two"), "one a");
        assert_eq!(
            (md("* a"), md("+ a"), md("-a")),
            ("a".into(), "a".into(), "-a".into())
        );
        assert_eq!((md("- [ ] a"), md("- [x] [b]")), ("a".into(), "[b]".into()));
        assert_eq!(md("[x] a"), "[x] a");
        assert_eq!(md("# C# and snake_case"), "C# and snake_case");
        // Characters that are no markup stay.
        assert_eq!(md("# Range [°C] \\#\n"), "Range [°C] #");
        assert_eq!(md("\n\n"), "");
        assert_eq!(clean_title("![alt](i.png)  __x__  2*3"), "alt x 2*3");
        // Code spans whole, links with parentheses, markers in words of any script, and
        // every kind of white space (tab, no-break space) collapsed.
        assert_eq!(
            clean_title(" a\t`x  *y*` [l](u(v)w) é_é *é*\u{a0}! [x] `"),
            "a `x *y*` l é_é é ! [x] `"
        );

        let rust = Registry::builtin().get("rust").unwrap();
        assert_eq!(
            rust.title("Line one\n# Heading").as_deref(),
            Some("Heading")
        );
        assert_eq!(
            rust.title("Line one.\nline two").as_deref(),
            Some("Line one.")
        );
        // A sentence wrapped over lines is the title, up to its end.
        assert_eq!(
            rust.title("Checks that the pedal\nmoves the actuator. More here\nand here.")
                .as_deref(),
            Some("Checks that the pedal moves the actuator.")
        );
        assert_eq!(
            rust.title("Is it *on*?\nYes.").as_deref(),
            Some("Is it on?")
        );
        // Not past the paragraph, nor a version number's dot, nor too long.
        assert_eq!(
            rust.title("No end here\n\nNext paragraph.").as_deref(),
            Some("No end here")
        );
        assert_eq!(
            rust.title("Version 1.2 is\nrequired.").as_deref(),
            Some("Version 1.2 is required.")
        );
        // Not into a list, a fence or past an abbreviation; past a colon that goes on.
        assert_eq!(
            rust.title("Verifies that:\n- the pedal moves.").as_deref(),
            Some("Verifies that:")
        );
        assert_eq!(
            rust.title("Takes the style of the file:\nthe last one.")
                .as_deref(),
            Some("Takes the style of the file: the last one.")
        );
        assert_eq!(
            rust.title("Runs the check\n```\nlet x = a.b;\n```")
                .as_deref(),
            Some("Runs the check")
        );
        assert_eq!(
            rust.title("Expects the limit, e.g. 3, i.e.\nthe max. Then more.")
                .as_deref(),
            Some("Expects the limit, e.g. 3, i.e. the max.")
        );
        let long = format!("Start{}\nend.", " word".repeat(50));
        assert_eq!(
            rust.title(&long).as_deref(),
            Some(long.lines().next().unwrap())
        );
        // A name with underscores around it, also in a list entry wrapped over lines.
        assert_eq!(
            rust.title("* `a[0]` of __init__\n  is *set*. More.")
                .as_deref(),
            Some("`a[0]` of __init__ is set.")
        );
        // Markdown items keep their first line.
        let md = Registry::builtin().get("markdown").unwrap();
        assert_eq!(md.title("Line one\nline two.").as_deref(), Some("Line one"));
    }
}
