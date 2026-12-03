//! Comment extraction per syntax.
//!
//! Both views produced here have exactly the same byte length as the file, so a byte offset
//! in a view is the same offset in the file. Bytes that are not part of the view are replaced
//! by spaces (newlines are kept), which keeps line and column numbers intact and the text
//! valid UTF-8.

use std::ops::Range;

use crate::model::Syntax;

pub struct Views {
    /// Where tyr tags are searched for.
    pub scan: String,
    /// Where item data and field text are read from.
    pub data: String,
}

pub fn views(syntax: Syntax, text: &str) -> Views {
    let (data, max_fence_indent) = match syntax {
        Syntax::Markdown => (text.to_string(), 3),
        // Comment text is Markdown (Rust doc comments are, and most comments read that way):
        // tags inside `code spans` and fenced blocks are examples, not items.
        _ => (comments_only(syntax, text), usize::MAX),
    };
    let (scan, delimiters) = mask_markdown_code(&data, max_fence_indent);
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
fn apply_mask(text: &str, keep: &[bool]) -> String {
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

// ---------------------------------------------------------------------------------------------
// Markdown: everything is visible except fenced code blocks and inline code spans, so that
// documentation can show tyr syntax as an example without creating items. The exception is a
// "visible tag": a code span that is alone on its line and holds a tyr tag, such as
// `` `<tyr-link type="refines" target="..."/>` ``. Rendered Markdown shows it as code, where a
// bare tag would be dropped as unknown HTML.

/// Returns the masked text and the byte ranges of the backtick delimiters (with padding) of
/// visible tags, whose content is kept. `max_fence_indent` is 3 for Markdown files; comment
/// views pass `usize::MAX`, since there the indentation includes the blanked comment markers.
fn mask_markdown_code(text: &str, max_fence_indent: usize) -> (String, Vec<Range<usize>>) {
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

fn memchr_nl(bytes: &[u8], from: usize) -> usize {
    bytes[from..]
        .iter()
        .position(|&b| b == b'\n')
        .map(|p| from + p)
        .unwrap_or(bytes.len())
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

// ---------------------------------------------------------------------------------------------
// Source code: only comment text is kept. Comment markers are blanked, as are the leading
// `*` of lines inside block comments. String literals are skipped so that a comment marker
// inside a string does not open a comment.

fn comments_only(syntax: Syntax, text: &str) -> String {
    let b = text.as_bytes();
    let n = b.len();
    let mut keep = vec![false; n];
    let mut i = 0;
    let c_like = matches!(syntax, Syntax::Cpp | Syntax::Js | Syntax::Ts | Syntax::Rust);
    let at = |i: usize, s: &[u8]| b[i..].starts_with(s);

    while i < n {
        let c = b[i];
        // ---- comments
        if syntax == Syntax::Py && c == b'#' {
            let end = memchr_nl(b, i);
            keep[i + 1..end].iter_mut().for_each(|k| *k = true);
            i = end;
            continue;
        }
        if c_like && at(i, b"//") {
            let end = memchr_nl(b, i);
            let mut s = i + 2;
            if s < end && (b[s] == b'/' || b[s] == b'!') {
                s += 1;
            }
            keep[s..end].iter_mut().for_each(|k| *k = true);
            i = end;
            continue;
        }
        if c_like && at(i, b"/*") {
            i = block_comment(b, i, syntax == Syntax::Rust, &mut keep);
            continue;
        }
        // ---- strings
        match syntax {
            Syntax::Py => {
                if let Some(next) = py_string(b, i) {
                    i = next;
                    continue;
                }
            }
            Syntax::Rust => {
                if let Some(next) = rust_string(b, i) {
                    i = next;
                    continue;
                }
            }
            Syntax::Cpp => {
                if let Some(next) = cpp_raw_string(b, i) {
                    i = next;
                    continue;
                }
                if c == b'"' || c == b'\'' {
                    i = quoted(b, i + 1, c);
                    continue;
                }
            }
            Syntax::Js | Syntax::Ts => {
                if c == b'"' || c == b'\'' || c == b'`' {
                    i = quoted(b, i + 1, c);
                    continue;
                }
            }
            Syntax::Markdown => unreachable!(),
        }
        i += 1;
    }
    apply_mask(text, &keep)
}

/// Skip a quoted literal starting after the opening quote; returns the index after the
/// closing quote. Backslash escapes are honoured. Non-template strings end at a newline
/// (unterminated) so one bad literal cannot hide the rest of the file.
fn quoted(b: &[u8], mut i: usize, q: u8) -> usize {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            c if c == q => return i + 1,
            b'\n' if q != b'`' => return i,
            _ => i += 1,
        }
    }
    b.len()
}

/// Handle a `/* ... */` block comment at `start`. Returns the index after it.
fn block_comment(b: &[u8], start: usize, nested: bool, keep: &mut [bool]) -> usize {
    let n = b.len();
    let mut i = start + 2;
    // `/**` and `/*!` doc comment openers: blank the extra marker too.
    if i < n && (b[i] == b'*' || b[i] == b'!') && !b[i..].starts_with(b"*/") {
        i += 1;
    }
    let mut depth = 1;
    let mut line_start = true;
    let mut seen_text = false; // first line of the comment is never a `*` continuation
    while i < n {
        if b[i..].starts_with(b"*/") {
            depth -= 1;
            if depth == 0 {
                return i + 2;
            }
            i += 2;
            continue;
        }
        if nested && b[i..].starts_with(b"/*") {
            depth += 1;
            i += 2;
            continue;
        }
        let c = b[i];
        if c == b'\n' {
            line_start = true;
            seen_text = true;
            i += 1;
            continue;
        }
        if line_start && seen_text {
            if c == b' ' || c == b'\t' || c == b'\r' {
                i += 1;
                continue;
            }
            line_start = false;
            if c == b'*' {
                // leading `*` of a continuation line
                i += 1;
                continue;
            }
        }
        line_start = false;
        keep[i] = true;
        i += 1;
    }
    n
}

fn py_string(b: &[u8], i: usize) -> Option<usize> {
    // Optional prefix letters (r, b, u, f and combinations), then a quote.
    let mut j = i;
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        // inside an identifier: only a bare quote can start a string here
        if !(b[i] == b'"' || b[i] == b'\'') {
            return None;
        }
    }
    while j < b.len() && j - i < 3 && matches!(b[j].to_ascii_lowercase(), b'r' | b'b' | b'u' | b'f')
    {
        j += 1;
    }
    let q = *b.get(j)?;
    if q != b'"' && q != b'\'' {
        return None;
    }
    let raw = b[i..j].iter().any(|c| c.eq_ignore_ascii_case(&b'r'));
    if b[j..].starts_with(&[q, q, q]) {
        let mut k = j + 3;
        while k < b.len() {
            if !raw && b[k] == b'\\' {
                k += 2;
                continue;
            }
            if b[k..].starts_with(&[q, q, q]) {
                return Some(k + 3);
            }
            k += 1;
        }
        return Some(b.len());
    }
    Some(quoted(b, j + 1, q))
}

fn rust_string(b: &[u8], i: usize) -> Option<usize> {
    let c = b[i];
    let prev_ident = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    // raw strings: r"..", r#".."#, br#".."#, cr".."
    if !prev_ident && (c == b'r' || c == b'b' || c == b'c') {
        let mut j = i;
        if c == b'b' || c == b'c' {
            j += 1;
        }
        if b.get(j) == Some(&b'r') {
            j += 1;
            let hashes = b[j..].iter().take_while(|&&h| h == b'#').count();
            if b.get(j + hashes) == Some(&b'"') {
                let mut close = vec![b'"'];
                close.extend(std::iter::repeat_n(b'#', hashes));
                let mut k = j + hashes + 1;
                while k < b.len() {
                    if b[k..].starts_with(&close) {
                        return Some(k + close.len());
                    }
                    k += 1;
                }
                return Some(b.len());
            }
        }
        if (c == b'b' || c == b'c') && b.get(i + 1) == Some(&b'"') {
            return Some(quoted_multiline(b, i + 2));
        }
        return None;
    }
    if c == b'"' {
        return Some(quoted_multiline(b, i + 1));
    }
    if c == b'\'' {
        // char literal or lifetime
        if b.get(i + 1) == Some(&b'\\') {
            return Some(quoted(b, i + 1, b'\''));
        }
        // 'x' where x is one character (possibly multi-byte)
        let rest = std::str::from_utf8(&b[i + 1..b.len().min(i + 6)])
            .ok()
            .or_else(|| {
                // tolerate a cut multi-byte char at the window end
                (1..5)
                    .rev()
                    .find_map(|w| std::str::from_utf8(&b[i + 1..b.len().min(i + 1 + w)]).ok())
            })?;
        let mut chars = rest.chars();
        let ch = chars.next()?;
        if chars.next() == Some('\'') {
            return Some(i + 1 + ch.len_utf8() + 1);
        }
        return None; // lifetime
    }
    None
}

/// Rust and C-style strings may span lines; only the closing quote ends them.
fn quoted_multiline(b: &[u8], mut i: usize) -> usize {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    b.len()
}

/// C++11 raw string: R"delim( ... )delim", with optional u8/u/U/L prefix.
fn cpp_raw_string(b: &[u8], i: usize) -> Option<usize> {
    if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
        return None;
    }
    let mut j = i;
    for p in [&b"u8"[..], b"u", b"U", b"L"] {
        if b[j..].starts_with(p) && b.get(j + p.len()) == Some(&b'R') {
            j += p.len();
            break;
        }
    }
    if b.get(j) != Some(&b'R') || b.get(j + 1) != Some(&b'"') {
        return None;
    }
    let open = j + 2;
    let paren = open + b[open..].iter().take(17).position(|&c| c == b'(')?;
    let delim = &b[open..paren];
    let mut close = vec![b')'];
    close.extend_from_slice(delim);
    close.push(b'"');
    let mut k = paren + 1;
    while k < b.len() {
        if b[k..].starts_with(&close) {
            return Some(k + close.len());
        }
        k += 1;
    }
    Some(b.len())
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

#[cfg(test)]
mod tests {
    use super::*;

    fn scan(s: Syntax, t: &str) -> String {
        let v = views(s, t);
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
        let s = scan(Syntax::Markdown, t);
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
        let s = scan(Syntax::Markdown, "a ` <tyr-item>\n");
        assert!(s.contains("<tyr-item>"));
    }

    /// <tyr-item id="52696fb6-7fb0-4709-b8bf-3def929b9658" type="unittest">
    /// C++ comments are scanned; strings and raw strings are skipped.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
    /// </tyr-item>
    #[test]
    fn cpp_comments_and_strings() {
        let t = "int a; // <one>\nchar* s = \"// <no>\";\n/* <two>\n * <three>\n */ x;\n/// <four>\nauto r = R\"x(// <no2>)x\";\n";
        let s = scan(Syntax::Cpp, t);
        for want in ["<one>", "<two>", "<three>", "<four>"] {
            assert!(s.contains(want), "{want} missing from {s:?}");
        }
        assert!(!s.contains("<no>"));
        assert!(!s.contains("<no2>"));
        assert!(!s.contains("int"));
        assert!(!s.contains('*'));
        assert_eq!(s.lines().count(), t.lines().count());
    }

    /// <tyr-item id="db17269e-cdf6-43f9-8e90-bb99f092dd9d" type="unittest">
    /// Python comments are scanned; strings are skipped.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
    /// </tyr-item>
    #[test]
    fn py_comments_and_strings() {
        let t = "x = '# <no>'\ny = \"\"\"\n# <no2>\n\"\"\"  # <yes>\n# <yes2>\n";
        let s = scan(Syntax::Py, t);
        assert!(s.contains("<yes>") && s.contains("<yes2>"));
        assert!(!s.contains("<no>") && !s.contains("<no2>"));
    }

    /// <tyr-item id="82403d8e-b6d0-4f34-b7a6-a5760d9fe2a9" type="unittest">
    /// Rust lifetimes, char literals, raw strings and nested block comments.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
    /// </tyr-item>
    #[test]
    fn rust_lifetimes_raw_strings_nesting() {
        let t = "fn f<'a>(x: &'a str) -> char { 'x' } // <yes>\nlet s = r#\"// <no>\"#;\n/* a /* b */ <nested> */\n//! <inner>\nlet c = '\"'; // <after-char>\n";
        let s = scan(Syntax::Rust, t);
        assert!(s.contains("<yes>"));
        assert!(!s.contains("<no>"));
        assert!(s.contains("<nested>"));
        assert!(s.contains("<inner>"));
        assert!(s.contains("<after-char>"));
    }

    /// <tyr-item id="060efbd5-e83c-488b-8636-262321e09a45" type="unittest">
    /// JavaScript template literals are skipped.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
    /// </tyr-item>
    #[test]
    fn js_template_literal() {
        let s = scan(Syntax::Js, "const a = `\n// <no>\n`; // <yes>\n");
        assert!(s.contains("<yes>") && !s.contains("<no>"));
    }

    /// <tyr-item id="d6318afe-96e9-4808-b3c8-0ff73d0891f6" type="unittest">
    /// Tags in code spans inside Rust doc comments are not items.
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"/>
    /// </tyr-item>
    #[test]
    fn rust_doc_comment_code_spans_ignored() {
        let t = "//! Scanner for `<tyr-item>` nodes.\n/// ```\n/// <tyr-link type=\"x\"/>\n/// ```\n// before </tyr-item> here\n";
        let v = views(Syntax::Rust, t);
        assert!(!v.scan.contains("<tyr-item>"));
        assert!(!v.scan.contains("<tyr-link"));
        assert!(
            v.scan.contains("</tyr-item>"),
            "bare tags in comments still count"
        );
        assert!(v.data.contains("`<tyr-item>`"), "data keeps the code span");
    }

    /// <tyr-item id="643e3ee4-f0da-4d61-b570-e4177fc0d697" type="unittest">
    /// Whole-line code-span tags are read; code spans in sentences stay examples.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"/>
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"/>
    /// </tyr-item>
    #[test]
    fn visible_tags() {
        let t = "`<tyr-item id=\"x\" type=\"r\">`\r\n\r\nSee `<tyr-link/>` here.\r\n  `` <tyr-field name=\"k\">a`b</tyr-field> ``  \r\n`</tyr-item>` text\r\n";
        let v = views(Syntax::Markdown, t);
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

    /// <tyr-item id="4069117b-b16f-4030-9b0f-50b149ea88e1" type="unittest">
    /// Views keep byte offsets with CRLF line endings and multibyte text.
    /// <tyr-link type="verifies" target="31d12a9c-2409-44c7-90c2-3c47a4949c24"/>
    /// </tyr-item>
    #[test]
    fn crlf_and_multibyte() {
        let t = "// å <x>\r\nlet ö = 1;\r\n";
        let s = scan(Syntax::Rust, t);
        assert!(s.contains("å <x>"));
        assert!(s.contains("\r\n"));
    }

    /// <tyr-item id="dde71f40-c001-4b19-98ef-d124e93fc1eb" type="unittest">
    /// Item data from comments is dedented with blank lines collapsed.
    /// <tyr-link type="verifies" target="9ef9e776-4cc3-4b73-87d0-95c702affe5d"/>
    /// </tyr-item>
    #[test]
    fn clean_block_dedents() {
        assert_eq!(clean_block("\n   a\n     b\n\n\n   c  \n\n"), "a\n  b\n\nc");
    }
}
