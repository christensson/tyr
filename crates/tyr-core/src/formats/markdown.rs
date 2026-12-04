//! Markdown: everything is visible except fenced code blocks and inline code spans, so that
//! documentation can show tyr syntax as an example without creating items. The exception is a
//! "visible tag": a code span that is alone on its line and holds a tyr tag, such as
//! `` `<tyr-link type="refines" target="..."/>` ``. Rendered Markdown shows it as code, where a
//! bare tag would be dropped as unknown HTML.

use std::ops::Range;

use super::{
    Format, Layout, Views, apply_mask, clean_title, first_line_title, markdown_views, memchr_nl,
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
        markdown_views(text.to_string(), 3)
    }

    fn layout(&self) -> Layout {
        Layout {
            markdown: true,
            comment: None,
        }
    }

    fn title(&self, data: &str) -> Option<String> {
        markdown_title(data)
    }
}

/// The title of Markdown text: its first heading, ATX (`### Title`) or setext (a line
/// underlined with `===` or `---`), outside code fences; else its first non-empty line.
pub fn markdown_title(data: &str) -> Option<String> {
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
            for c in ['`', '~'] {
                if run(c) >= 3 {
                    fence = Some((c, run(c)));
                }
            }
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
                    let title = clean_title(text);
                    if !title.is_empty() {
                        return Some(title);
                    }
                }
            }
            let underline = |c: char| !body.is_empty() && body.chars().all(|x| x == c);
            if let Some(p) = prev
                && (underline('=') || underline('-'))
            {
                let title = clean_title(p.trim());
                if !title.is_empty() {
                    return Some(title);
                }
            }
        }
        prev = (!body.is_empty()).then_some(t);
    }
    first_line_title(data)
}

/// Returns the masked text and the byte ranges of the backtick delimiters (with padding) of
/// visible tags, whose content is kept. `max_fence_indent` is 3 for Markdown files; comment
/// views pass `usize::MAX`, since there the indentation includes the blanked comment markers.
pub(super) fn mask_markdown_code(
    text: &str,
    max_fence_indent: usize,
) -> (String, Vec<Range<usize>>) {
    let bytes = text.as_bytes();
    let mut keep = vec![true; bytes.len()];
    let mut pos = 0;
    let mut fence: Option<(u8, usize)> = None; // (char, length)
    let mut delimiters = Vec::new();
    while pos < bytes.len() {
        let end = memchr_nl(bytes, pos);
        let line = &text[pos..end];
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
                let info = &trimmed[f.1..];
                if f.0 == b'`' && info.contains('`') {
                    mask_inline_code(bytes, pos, end, &mut keep, &mut delimiters);
                } else {
                    fence = Some(f);
                    keep[pos..end].iter_mut().for_each(|k| *k = false);
                }
            }
            (Some(open), Some(close))
                if close.0 == open.0
                    && close.1 >= open.1
                    && trimmed[close.1..].trim().is_empty() =>
            {
                fence = None;
                keep[pos..end].iter_mut().for_each(|k| *k = false);
            }
            (Some(_), _) => keep[pos..end].iter_mut().for_each(|k| *k = false),
            (None, None) => mask_inline_code(bytes, pos, end, &mut keep, &mut delimiters),
        }
        pos = end + 1;
    }
    (apply_mask(text, &keep), delimiters)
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
    let is_tag = (content.starts_with(b"<tyr-") || content.starts_with(b"</tyr-"))
        && content.ends_with(b">");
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
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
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
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
    /// </tyr-item>
    #[test]
    fn markdown_unclosed_backtick_is_text() {
        let s = scan("a ` <tyr-item>\n");
        assert!(s.contains("<tyr-item>"));
    }

    /// <tyr-item id="643e3ee4-f0da-4d61-b570-e4177fc0d697" type="unittest">
    /// Whole-line code-span tags are read; code spans in sentences stay examples.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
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
}
