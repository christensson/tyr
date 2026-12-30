//! Markdown: everything is visible except fenced code blocks and inline code spans, so that
//! documentation can show tyr syntax as an example without creating items. The exception is a
//! "visible tag": a code span that is alone on its line and holds a tyr tag, such as
//! `` `<tyr-link type="refines" target="..."/>` ``. Rendered Markdown shows it as code, where a
//! bare tag would be dropped as unknown HTML.

use std::borrow::Cow;
use std::ops::Range;

use super::{
    Format, Layout, Views, apply_mask, clean_title, first_line_as_written, first_line_title,
    markdown_views, memchr_nl,
};

#[derive(Debug)]
pub struct MarkdownFormat;

impl Format for MarkdownFormat {
    fn name(&self) -> &str {
        "markdown"
    }

    fn default_extensions(&self) -> Vec<String> {
        vec![".md".into()]
    }

    fn views(&self, text: &str) -> Views {
        markdown_views(text.to_string(), 3, true)
    }

    fn layout(&self) -> Layout {
        Layout {
            markdown: true,
            comment: None,
        }
    }

    fn title_as_written<'a>(&self, data: &'a str) -> Option<Cow<'a, str>> {
        heading_as_written(data, clean_title)
            .or_else(|| first_line_as_written(data, clean_title))
            .map(Cow::Borrowed)
    }
}

/// The title of Markdown text: its first heading, ATX (`### Title`) or setext (a line
/// underlined with `===` or `---`), outside code fences; else its first non-empty line.
pub fn markdown_title(data: &str) -> Option<String> {
    markdown_heading(data).or_else(|| first_line_title(data))
}

/// The first heading of `data` (ATX or setext, not in a code fence), as plain text.
pub fn markdown_heading(data: &str) -> Option<String> {
    heading_as_written(data, clean_title).map(clean_title)
}

/// The first heading of `data` with its inline Markdown, one that `plain` leaves something of.
pub(super) fn heading_as_written(data: &str, plain: fn(&str) -> String) -> Option<&str> {
    let mut fence: Option<(char, usize)> = None;
    let mut prev: Option<&str> = None;
    for line in data.lines() {
        let t = line.trim_end();
        let indent = t.len() - t.trim_start().len();
        let body = t.trim_start();
        // Fences open and close with three or more of the same character.
        let run = |c: char| body.chars().take_while(|&x| x == c).count();
        if let Some((c, n)) = fence {
            if indent <= 3 && run(c) >= n && body.trim_start_matches(c).trim().is_empty() {
                fence = None;
            }
            prev = None;
            continue;
        }
        if indent <= 3 {
            // By the rule every reader of headings has: ```` ```a``` ```` in a line is no fence.
            fence = crate::markdown::fence(t).map(|(c, n, _)| (c, n));
            if fence.is_some() {
                prev = None;
                continue;
            }
            let hashes = run('#');
            if (1..=6).contains(&hashes) {
                let rest = &body[hashes..];
                if rest.is_empty() || rest.starts_with([' ', '\t']) {
                    // A closing run of `#`s preceded by a space is not part of the heading.
                    let mut text = rest.trim();
                    let stripped = text.trim_end_matches('#');
                    if stripped.is_empty() || stripped.ends_with([' ', '\t']) {
                        text = stripped.trim_end();
                    }
                    if !super::title::is_blank(text, plain) {
                        return Some(text);
                    }
                }
            }
            let underline = |c: char| !body.is_empty() && body.chars().all(|x| x == c);
            if let Some(p) = prev
                && (underline('=') || underline('-'))
            {
                let text = p.trim();
                if !super::title::is_blank(text, plain) {
                    return Some(text);
                }
            }
        }
        prev = (!body.is_empty()).then_some(t);
    }
    None
}

/// Where tyr tags may stand in Markdown text, besides plain text.
pub(super) struct Masked {
    /// The text with code blanked out.
    pub scan: String,
    /// Byte ranges that belong to no item's text: the backticks (with padding) around a
    /// visible tag, and the fence lines of tag blocks.
    pub delimiters: Vec<Range<usize>>,
    /// The content of tag blocks (fences with the info string `xml tyr`), between their
    /// fence lines.
    pub tag_blocks: Vec<Range<usize>>,
    /// Where a fence opens that is never closed, other than a tag block's (whose tags are
    /// read): it hides the rest of the text.
    pub unclosed: Option<usize>,
    /// The other fences that hold the tag of an item, which is an example there.
    pub examples: Vec<super::Example>,
}

/// Whether a fence's info string marks a tag block: `xml` first, then `tyr` among the
/// other words (case-insensitive), so renderers highlight the tags as XML.
pub fn is_tag_block_info(info: &str) -> bool {
    let mut words = info.split_whitespace();
    words.next().is_some_and(|w| w.eq_ignore_ascii_case("xml"))
        && words.any(|w| w.eq_ignore_ascii_case("tyr"))
}

/// The opening line of a tag block, as tyr writes it, for a fence of `n` backticks.
pub fn tag_block_fence(n: usize) -> String {
    format!("{}xml tyr", "`".repeat(n))
}

/// Mask code: fenced blocks and code spans are examples, not items. Kept are visible tags
/// (a code span alone on its line holding a tag) and, with `tag_blocks`, the content of
/// fences whose info string is `xml tyr`. `max_fence_indent` is 3 for Markdown files;
/// comment views pass `usize::MAX`, since there the indentation includes the blanked comment
/// markers.
pub(super) fn mask_markdown_code(text: &str, max_fence_indent: usize, tag_blocks: bool) -> Masked {
    let bytes = text.as_bytes();
    let mut keep = vec![true; bytes.len()];
    let mut pos = 0;
    // (char, length, is a tag block, where its content starts, where it opens)
    let mut fence: Option<(u8, usize, bool, usize, usize)> = None;
    let mut examples = Vec::new();
    let mut delimiters = Vec::new();
    let mut blocks = Vec::new();
    while pos < bytes.len() {
        let end = memchr_nl(bytes, pos);
        // A byte order mark before the first line is the file's: the line starts after it.
        let at = if pos == 0 && text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            pos
        };
        let line = &text[at..end];
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        let fence_here = if indent <= max_fence_indent {
            let c = trimmed.bytes().next();
            match c {
                Some(c @ (b'`' | b'~')) => {
                    let n = trimmed.bytes().take_while(|&b| b == c).count();
                    (n >= 3).then_some((c, n))
                }
                _ => None,
            }
        } else {
            None
        };
        match (fence, fence_here) {
            (None, Some(f)) => {
                // An opening backtick fence may not contain backticks in its info string.
                let info = trimmed[f.1..].trim_end_matches('\r');
                if f.0 == b'`' && info.contains('`') {
                    mask_inline_code(bytes, at, end, &mut keep, &mut delimiters);
                } else {
                    let tags = tag_blocks && is_tag_block_info(info);
                    fence = Some((f.0, f.1, tags, (end + 1).min(bytes.len()), at + indent));
                    keep[at..end].iter_mut().for_each(|k| *k = false);
                    if tags {
                        delimiters.push(at..end);
                    }
                }
            }
            (Some(open), Some(close))
                if close.0 == open.0
                    && close.1 >= open.1
                    && trimmed[close.1..].trim().is_empty() =>
            {
                fence = None;
                keep[at..end].iter_mut().for_each(|k| *k = false);
                if open.2 {
                    delimiters.push(at..end);
                    blocks.push(open.3..pos);
                } else if memchr::memmem::find(&bytes[open.3..pos], b"tyr-item").is_some() {
                    examples.push(super::Example {
                        content: open.3..pos,
                        info: open.4 + open.1..open.3 - 1,
                    });
                }
            }
            (Some((_, _, true, _, _)), _) => {}
            (Some(_), _) => keep[at..end].iter_mut().for_each(|k| *k = false),
            (None, None) => mask_inline_code(bytes, at, end, &mut keep, &mut delimiters),
        }
        pos = end + 1;
    }
    // An unclosed fence runs to the end of the text.
    let mut unclosed = None;
    match fence {
        Some((_, _, true, start, _)) => blocks.push(start..bytes.len()),
        Some((_, _, false, _, at)) => unclosed = Some(at),
        None => {}
    }
    Masked {
        scan: apply_mask(text, &keep),
        delimiters,
        tag_blocks: blocks,
        unclosed,
        examples,
    }
}

/// Mask `code spans` within one line. A span opened by N backticks closes at the next run of
/// exactly N backticks; an unclosed run is literal text. A visible tag keeps its content and
/// only its delimiters are masked (and recorded in `delimiters`).
fn mask_inline_code(
    bytes: &[u8],
    start: usize,
    end: usize,
    keep: &mut [bool],
    delimiters: &mut Vec<Range<usize>>,
) {
    let mut i = start;
    while i < end {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] != b'`' {
            i += 1;
            continue;
        }
        let run = bytes[i..end].iter().take_while(|&&b| b == b'`').count();
        let mut j = i + run;
        let mut closed = None;
        while j < end {
            if bytes[j] == b'`' {
                let r = bytes[j..end].iter().take_while(|&&b| b == b'`').count();
                if r == run {
                    closed = Some(j + r);
                    break;
                }
                j += r;
            } else {
                j += 1;
            }
        }
        match closed {
            Some(c) => {
                match visible_tag(bytes, start, end, i, c, run) {
                    Some(content) => {
                        keep[i..content.start].iter_mut().for_each(|k| *k = false);
                        keep[content.end..c].iter_mut().for_each(|k| *k = false);
                        delimiters.push(i..content.start);
                        delimiters.push(content.end..c);
                    }
                    None => keep[i..c].iter_mut().for_each(|k| *k = false),
                }
                i = c;
            }
            None => i += run,
        }
    }
}

/// If the code span `span_start..span_end` (delimited by `run` backticks) on the line
/// `line_start..line_end` is a visible tag, the range of the tag inside it.
fn visible_tag(
    bytes: &[u8],
    line_start: usize,
    line_end: usize,
    span_start: usize,
    span_end: usize,
    run: usize,
) -> Option<Range<usize>> {
    let blank = |r: Range<usize>| bytes[r].iter().all(|b| b.is_ascii_whitespace());
    if !blank(line_start..span_start) || !blank(span_end..line_end) {
        return None;
    }
    let mut a = span_start + run;
    let mut b = span_end - run;
    while a < b && bytes[a] == b' ' {
        a += 1;
    }
    while b > a && bytes[b - 1] == b' ' {
        b -= 1;
    }
    let content = &bytes[a..b];
    let name = content.strip_prefix(b"<").unwrap_or(b"");
    let name = name.strip_prefix(b"/").unwrap_or(name);
    // A name with an underscore is tyr's when it is one of its names otherwise.
    let named = name.starts_with(b"tyr-")
        || (name.starts_with(b"tyr_")
            && std::str::from_utf8(name).is_ok_and(|n| crate::parse::underscored(n).is_some()));
    let is_tag = named && content.ends_with(b">");
    is_tag.then_some(a..b)
}

#[cfg(test)]
mod tests {
    use super::super::views;

    fn scan(t: &str) -> String {
        let v = views("markdown", t);
        assert_eq!(v.scan.len(), t.len());
        v.scan
    }

    /// <tyr-item id="e9f234b7-1a18-4a54-8f3a-17f5fea6709c" type="unittest">
    /// Fenced code and code spans in Markdown are masked from scanning.
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn markdown_masks_code() {
        let t = "a <x>\n```\n<tyr-item>\n```\nb `<tyr-item>` c\n~~~~md\n<y>\n~~~\n~~~~\nd\n";
        let s = scan(t);
        assert!(s.contains("a <x>"));
        assert!(!s.contains("<tyr-item>"));
        assert!(!s.contains("<y>"));
        assert!(s.contains("b "));
        assert!(s.ends_with("d\n"));
    }

    /// <tyr-item id="26c6bf77-dcd9-4a1a-a08e-fd36d0f1c96c" type="unittest">
    /// An unclosed backtick in Markdown is plain text, not a code span.
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn markdown_unclosed_backtick_is_text() {
        let s = scan("a ` <tyr-item>\n");
        assert!(s.contains("<tyr-item>"));
    }

    /// <tyr-item id="643e3ee4-f0da-4d61-b570-e4177fc0d697" type="unittest">
    /// Whole-line code-span tags are read; code spans in sentences stay examples.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn visible_tags() {
        let t = "`<tyr-item id=\"x\" type=\"r\">`\r\n\r\nSee `<tyr-link/>` here.\r\n  `` <tyr-field name=\"k\">a`b</tyr-field> ``  \r\n`</tyr-item>` text\r\n";
        let v = views("markdown", t);
        assert_eq!(v.scan.len(), t.len());
        assert_eq!(v.data.len(), t.len());
        assert!(v.scan.contains("<tyr-item id=\"x\" type=\"r\">"));
        assert!(v.scan.contains("<tyr-field name=\"k\">a`b</tyr-field>"));
        assert!(
            !v.scan.contains("<tyr-link"),
            "a code span in a sentence is an example"
        );
        assert!(!v.scan.contains("</tyr-item>"), "not alone on its line");
        assert_eq!(
            v.scan.matches('`').count(),
            1,
            "only the one inside the field value"
        );
        // The data view loses the delimiters of visible tags only.
        assert!(v.data.starts_with(" <tyr-item"));
        assert!(v.data.contains("`<tyr-link/>`"));
        assert!(v.data.contains("`</tyr-item>` text"));
    }

    /// <tyr-item id="41488c8c-1a0e-4b71-8ee4-77b2d78f2c9b" type="unittest">
    /// An `xml tyr` block is scanned and its fence lines are not item data; other fences,
    /// tilde and longer ones included, stay examples.
    /// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tag_blocks_are_scanned() {
        let t = "```xml tyr\n<tyr-item id=\"x\">\n```\n\nText\n\n```xml\n<a/>\n```\n```\n<b/>\n```\n\
                 ~~~~ XML other TYR\n<tyr-link/>\n~~~\n~~~~~\n````xml tyr\n<c/>\n````\n";
        let v = views("markdown", t);
        assert_eq!((v.scan.len(), v.data.len()), (t.len(), t.len()));
        for kept in ["<tyr-item id=\"x\">", "Text", "<tyr-link/>", "<c/>"] {
            assert!(v.scan.contains(kept), "{kept}: {}", v.scan);
        }
        assert!(!v.scan.contains("<a/>") && !v.scan.contains("<b/>"));
        // Fence lines are masked; a shorter fence inside a block is content, not its end.
        assert!(!v.scan.contains("```xml") && !v.scan.contains("~~~~"));
        // The fence lines are gone from the data view; other fences stay as text.
        assert!(!v.data.contains("xml tyr") && !v.data.contains("TYR"));
        assert!(v.data.contains("```xml\n<a/>"));
        let blocks: Vec<&str> = v.tag_blocks.iter().map(|r| &t[r.clone()]).collect();
        assert_eq!(
            blocks,
            ["<tyr-item id=\"x\">\n", "<tyr-link/>\n~~~\n", "<c/>\n"]
        );
        assert!(v.in_tag_block(t.find("<c/>").unwrap()));
        assert!(!v.in_tag_block(t.find("Text").unwrap()));
    }

    /// <tyr-item id="14f13c43-d56d-4077-aaf3-82c037bf1c49" type="unittest">
    /// An unclosed `xml tyr` block runs to the end of the file, also with CRLF line endings.
    /// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
    /// <tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unclosed_tag_block_and_crlf() {
        let t = "a\r\n```xml tyr\r\n<tyr-field/>\r\n```\r\nb\r\n```XML  Tyr\r\n<tyr-link/>\r\n";
        let v = views("markdown", t);
        assert_eq!(v.scan.len(), t.len());
        assert!(v.scan.contains("<tyr-field/>\r\n") && v.scan.contains("<tyr-link/>\r\n"));
        assert!(!v.data.contains("```"));
        assert_eq!(v.tag_blocks.last().unwrap().end, t.len());
        assert_eq!(v.tag_blocks.len(), 2);
    }

    /// <tyr-item id="ab945d12-ab40-4d9a-8481-125ea448fcc4" type="unittest">
    /// An `xml tyr` fence in a Rust doc comment is an example, not a tag block.
    /// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tag_blocks_only_in_markdown() {
        let t = "/// ```xml tyr\n/// <tyr-item id=\"x\">\n/// ```\nfn f() {}\n";
        let v = views("rust", t);
        assert!(!v.scan.contains("<tyr-item"));
        assert!(v.tag_blocks.is_empty());
    }
}
