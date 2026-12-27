//! Comment-based formats: only comment text is read. Comment markers are blanked, as are
//! the leading `*` of continuation lines in `/* */` comments. String literals are skipped so
//! that a comment marker inside a string does not open a comment.
//!
//! One lexer serves every language; a [`CommentSpec`] says which comment markers and string
//! rules apply. Comment text is then read as Markdown (Rust doc comments are, and most
//! comments read that way): tags inside `code spans` and fenced blocks are examples.

use std::borrow::Cow;

use super::{CommentStyle, Format, Layout, Views, apply_mask, markdown_views, memchr_nl};

/// The comment and string syntax of a language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommentSpec {
    pub name: String,
    /// Lower case, with dot.
    pub extensions: Vec<String>,
    /// Line comments, tried in order after block comments (so `--[[` wins over `--`).
    pub line: Vec<LineComment>,
    pub block: Vec<BlockComment>,
    /// String literals, tried in order (put longer openers first: `"""` before `"`).
    pub strings: Vec<StringRule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineComment {
    pub marker: String,
    /// Characters that mark a doc comment right after the marker (`///`, `//!`); one of them
    /// is blanked along with the marker.
    pub doc: Vec<u8>,
    /// The marker starts a comment only at the start of a line or after whitespace, as `#`
    /// in shell scripts and YAML (`$#`, `a#b` are not comments).
    pub word_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockComment {
    pub open: String,
    pub close: String,
    /// Block comments nest (Rust, Kotlin, Swift).
    pub nested: bool,
    /// Characters that mark a doc comment right after the opener (`/**`, `/*!`).
    pub doc: Vec<u8>,
    /// A leading `*` on continuation lines is decoration, not text.
    pub star_continuation: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StringRule {
    /// A literal between two `quote` characters. With `escapes`, a backslash escapes the next
    /// character. Without `multiline`, a literal ends at the end of its line even when it is
    /// not closed, so one bad literal cannot hide the rest of the file.
    Quoted {
        quote: u8,
        escapes: bool,
        multiline: bool,
    },
    /// A literal between triple quotes (`"""`), which may span lines.
    Triple { quote: u8, escapes: bool },
    /// Python strings: prefixes (`r`, `b`, `f`, `u`), triple quotes, raw strings.
    Python,
    /// Rust strings: raw strings (`r#"…"#`), byte and C strings, and char literals told
    /// apart from lifetimes.
    Rust,
    /// C++11 raw strings: `R"delim(…)delim"`.
    CppRaw,
    /// A shell here-document: `<<WORD`, `<<-WORD`, `<<'WORD'` or `<<"WORD"`, its body the
    /// lines after it up to one holding `WORD` alone (tabs before it with `<<-`). Without
    /// that line it is taken for no here-document (`<<` in arithmetic, say).
    Heredoc,
}

impl StringRule {
    /// Every byte a literal of this rule can start with: the lexer skips the others.
    fn first_bytes(&self) -> &[u8] {
        match self {
            StringRule::Quoted { quote, .. } | StringRule::Triple { quote, .. } => {
                std::slice::from_ref(quote)
            }
            // Prefixes in either case (`py_string`), then a quote.
            StringRule::Python => b"\"'rRbBuUfF",
            StringRule::Rust => b"\"'rbc",
            // `u8`, `u`, `U`, `L` or none, then `R`.
            StringRule::CppRaw => b"uULR",
            StringRule::Heredoc => b"<",
        }
    }
}

impl CommentSpec {
    /// Every style new items can be written in: each line marker, alone and with each doc
    /// character, then each block opener the same way. Line comments come first, since they
    /// are the primary style: they need no closing marker and are easy to edit line by line.
    pub fn styles(&self) -> Vec<CommentStyle> {
        let mut out = Vec::new();
        for l in &self.line {
            out.push(CommentStyle::Line {
                marker: l.marker.clone(),
            });
            for &d in &l.doc {
                out.push(CommentStyle::Line {
                    marker: format!("{}{}", l.marker, d as char),
                });
            }
        }
        for b in &self.block {
            let block = |open: String| CommentStyle::Block {
                open,
                close: b.close.clone(),
                star: b.star_continuation,
            };
            out.push(block(b.open.clone()));
            for &d in &b.doc {
                out.push(block(format!("{}{}", b.open, d as char)));
            }
        }
        out
    }
}

impl LineComment {
    pub fn new(marker: &str) -> LineComment {
        LineComment {
            marker: marker.into(),
            doc: Vec::new(),
            word_start: false,
        }
    }
}

impl BlockComment {
    /// A block comment with the conventions of `/* */`: a leading `*` on continuation lines
    /// is decoration when the opener ends with `*`.
    pub fn new(open: &str, close: &str) -> BlockComment {
        BlockComment {
            open: open.into(),
            close: close.into(),
            nested: false,
            doc: Vec::new(),
            star_continuation: open.ends_with('*'),
        }
    }
}

impl StringRule {
    /// A single-line literal with backslash escapes.
    pub fn quoted(quote: u8) -> StringRule {
        StringRule::Quoted {
            quote,
            escapes: true,
            multiline: false,
        }
    }
}

#[derive(Debug)]
pub struct CommentFormat {
    spec: CommentSpec,
}

impl CommentFormat {
    pub fn new(spec: CommentSpec) -> CommentFormat {
        CommentFormat { spec }
    }

    pub fn spec(&self) -> &CommentSpec {
        &self.spec
    }

    fn styles_first(&self) -> Option<CommentStyle> {
        self.spec.styles().into_iter().next()
    }
}

impl Format for CommentFormat {
    fn name(&self) -> &str {
        &self.spec.name
    }

    fn default_extensions(&self) -> Vec<String> {
        self.spec.extensions.clone()
    }

    fn views(&self, text: &str) -> Views {
        let (comments, literal) = comments_only(&self.spec, text);
        let mut v = markdown_views(comments, usize::MAX, false);
        // The first region left open: a literal, or a fence in a comment.
        if let Some(at) = literal
            && v.unclosed.is_none_or(|u| at < u.at)
        {
            v.unclosed = Some(super::Unclosed { at, fence: false });
        }
        v
    }

    fn comments(&self) -> Option<&CommentSpec> {
        Some(&self.spec)
    }

    /// Comment text is read as Markdown, so its first heading is the title; else its first
    /// sentence, which a comment often wraps over lines.
    fn title_as_written<'a>(&self, data: &'a str) -> Option<Cow<'a, str>> {
        super::markdown::heading_as_written(data, super::title::clean_comment_title)
            .map(Cow::Borrowed)
            .or_else(|| super::first_sentence_as_written(data))
    }

    /// `__init__` in a comment is a name, not bold text.
    fn plain_title(&self, written: &str) -> String {
        super::title::clean_comment_title(written)
    }

    fn is_markdown(&self) -> bool {
        false
    }

    fn layout(&self) -> Layout {
        Layout {
            markdown: false,
            comment: self.styles_first(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Built-in languages

fn exts(e: &[&str]) -> Vec<String> {
    e.iter().map(|s| s.to_string()).collect()
}

/// `//` with `///` and `//!` doc comments.
fn slashes() -> LineComment {
    LineComment {
        doc: b"/!".to_vec(),
        ..LineComment::new("//")
    }
}

/// `/* */` with `/**` and `/*!` doc comments.
fn c_block(nested: bool) -> BlockComment {
    BlockComment {
        nested,
        doc: b"*!".to_vec(),
        ..BlockComment::new("/*", "*/")
    }
}

fn hash(word_start: bool) -> LineComment {
    LineComment {
        word_start,
        ..LineComment::new("#")
    }
}

fn q(quote: u8, escapes: bool, multiline: bool) -> StringRule {
    StringRule::Quoted {
        quote,
        escapes,
        multiline,
    }
}

/// A C-like language: `//`, `/* */` and the given string rules.
fn c_like(name: &str, e: &[&str], nested: bool, strings: Vec<StringRule>) -> CommentSpec {
    CommentSpec {
        name: name.into(),
        extensions: exts(e),
        line: vec![slashes()],
        block: vec![c_block(nested)],
        strings,
    }
}

/// The built-in comment languages. Adding one is one entry here (and one line in the
/// conformance test below).
pub fn builtin_specs() -> Vec<CommentSpec> {
    use StringRule::*;
    let dq = StringRule::quoted(b'"');
    let sq = StringRule::quoted(b'\'');
    let triple = Triple {
        quote: b'"',
        escapes: true,
    };
    vec![
        c_like(
            "cpp",
            &[
                ".cpp", ".cc", ".cxx", ".h", ".hpp", ".hh", ".hxx", ".ipp", ".inl", ".tcc", ".tpp",
                ".ixx", ".cppm", ".cu", ".cuh",
            ],
            false,
            vec![CppRaw, dq.clone(), sq.clone()],
        ),
        CommentSpec {
            name: "py".into(),
            extensions: exts(&[".py"]),
            line: vec![hash(false)],
            block: vec![],
            strings: vec![Python],
        },
        c_like(
            "js",
            &[".js", ".mjs"],
            false,
            vec![dq.clone(), sq.clone(), q(b'`', true, true)],
        ),
        c_like(
            "ts",
            &[".ts", ".tsx"],
            false,
            vec![dq.clone(), sq.clone(), q(b'`', true, true)],
        ),
        c_like("rust", &[".rs"], true, vec![Rust]),
        c_like("c", &[".c"], false, vec![dq.clone(), sq.clone()]),
        c_like(
            "java",
            &[".java"],
            false,
            vec![triple.clone(), dq.clone(), sq.clone()],
        ),
        c_like(
            "go",
            &[".go"],
            false,
            vec![dq.clone(), sq.clone(), q(b'`', false, true)],
        ),
        c_like(
            "csharp",
            &[".cs"],
            false,
            vec![
                Triple {
                    quote: b'"',
                    escapes: false,
                },
                dq.clone(),
                sq.clone(),
            ],
        ),
        c_like(
            "kotlin",
            &[".kt", ".kts"],
            true,
            vec![triple.clone(), dq.clone(), sq.clone()],
        ),
        c_like("swift", &[".swift"], true, vec![triple.clone(), dq.clone()]),
        CommentSpec {
            name: "shell".into(),
            extensions: exts(&[".sh", ".bash"]),
            line: vec![hash(true)],
            block: vec![],
            strings: vec![
                StringRule::Heredoc,
                q(b'\'', false, true),
                q(b'"', true, true),
            ],
        },
        CommentSpec {
            name: "yaml".into(),
            extensions: exts(&[".yaml", ".yml"]),
            line: vec![hash(true)],
            block: vec![],
            strings: vec![dq.clone(), q(b'\'', false, false)],
        },
        CommentSpec {
            name: "toml".into(),
            extensions: exts(&[".toml"]),
            line: vec![hash(false)],
            block: vec![],
            strings: vec![
                triple.clone(),
                Triple {
                    quote: b'\'',
                    escapes: false,
                },
                dq.clone(),
                q(b'\'', false, false),
            ],
        },
        CommentSpec {
            name: "sql".into(),
            extensions: exts(&[".sql"]),
            line: vec![LineComment::new("--")],
            block: vec![BlockComment::new("/*", "*/")],
            strings: vec![q(b'\'', false, true), q(b'"', false, false)],
        },
        CommentSpec {
            name: "lua".into(),
            extensions: exts(&[".lua"]),
            line: vec![LineComment::new("--")],
            block: vec![BlockComment::new("--[[", "]]")],
            strings: vec![dq, sq],
        },
    ]
}

// ---------------------------------------------------------------------------------------------
// The lexer

/// Which bytes a comment or a string literal of `spec` can start with: at any other byte
/// the lexer moves on without trying each opener, marker and string rule.
pub(super) fn starts(spec: &CommentSpec) -> [bool; 256] {
    let mut table = [false; 256];
    let openers = (spec.block.iter().map(|bc| bc.open.as_bytes()))
        .chain(spec.line.iter().map(|lc| lc.marker.as_bytes()));
    for first in openers.filter_map(|o| o.first()) {
        table[*first as usize] = true;
    }
    for &c in spec.strings.iter().flat_map(StringRule::first_bytes) {
        table[c as usize] = true;
    }
    table
}

/// The comment text of `text`, every other byte blanked, and where a string literal starts
/// that runs to the end of the text, never closed.
fn comments_only(spec: &CommentSpec, text: &str) -> (String, Option<usize>) {
    let b = text.as_bytes();
    let n = b.len();
    let mut keep = vec![false; n];
    let mut unclosed = None;
    let starts = starts(spec);
    let mut i = 0;
    'outer: while i < n {
        if !starts[b[i] as usize] {
            i += 1;
            continue;
        }
        for bc in &spec.block {
            if b[i..].starts_with(bc.open.as_bytes()) {
                i = block_comment(b, i, bc, &mut keep);
                continue 'outer;
            }
        }
        for lc in &spec.line {
            if b[i..].starts_with(lc.marker.as_bytes())
                && (!lc.word_start || i == 0 || b[i - 1].is_ascii_whitespace())
            {
                let end = memchr_nl(b, i);
                let mut s = i + lc.marker.len();
                if s < end && lc.doc.contains(&b[s]) {
                    s += 1;
                }
                keep[s.min(end)..end].iter_mut().for_each(|k| *k = true);
                i = end;
                continue 'outer;
            }
        }
        for rule in &spec.strings {
            if let Some((next, closed)) = string(rule, b, i) {
                if !closed {
                    unclosed = Some(i);
                }
                i = next;
                continue 'outer;
            }
        }
        i += 1;
    }
    (apply_mask(text, &keep), unclosed)
}

/// The byte ranges of the comments in `text`, markers included (a line comment from its
/// marker to the end of its line, a block comment from its opener past its closer), and
/// of its string literals.
pub(crate) fn comment_ranges(
    spec: &CommentSpec,
    text: &str,
) -> (Vec<std::ops::Range<usize>>, Vec<std::ops::Range<usize>>) {
    let b = text.as_bytes();
    let n = b.len();
    let mut out = Vec::new();
    let mut strings = Vec::new();
    let mut scratch = vec![false; n];
    let starts = starts(spec);
    let mut i = 0;
    'outer: while i < n {
        if !starts[b[i] as usize] {
            i += 1;
            continue;
        }
        for bc in &spec.block {
            if b[i..].starts_with(bc.open.as_bytes()) {
                let end = block_comment(b, i, bc, &mut scratch);
                out.push(i..end);
                i = end;
                continue 'outer;
            }
        }
        for lc in &spec.line {
            if b[i..].starts_with(lc.marker.as_bytes())
                && (!lc.word_start || i == 0 || b[i - 1].is_ascii_whitespace())
            {
                let end = memchr_nl(b, i);
                out.push(i..end);
                i = end;
                continue 'outer;
            }
        }
        for rule in &spec.strings {
            if let Some((next, _)) = string(rule, b, i) {
                strings.push(i..next);
                i = next;
                continue 'outer;
            }
        }
        i += 1;
    }
    (out, strings)
}

/// If a string literal of `rule` starts at `i`, the index after it, and whether it is
/// closed: one running to the end of the text is not, told apart from one closed on the
/// last byte (an unterminated single-line literal ends with its line, closed).
pub(super) fn string(rule: &StringRule, b: &[u8], i: usize) -> Option<(usize, bool)> {
    match *rule {
        StringRule::Quoted {
            quote,
            escapes,
            multiline,
        } => (b[i] == quote).then(|| quoted(b, i + 1, quote, escapes, multiline)),
        StringRule::Triple { quote, escapes } => {
            let open = [quote; 3];
            if !b[i..].starts_with(&open) {
                return None;
            }
            let mut k = i + 3;
            while k < b.len() {
                if escapes && b[k] == b'\\' {
                    k += 2;
                    continue;
                }
                if b[k..].starts_with(&open) {
                    return Some((k + 3, true));
                }
                k += 1;
            }
            Some((b.len(), false))
        }
        StringRule::Python => py_string(b, i),
        StringRule::Rust => rust_string(b, i),
        StringRule::CppRaw => cpp_raw_string(b, i),
        StringRule::Heredoc => heredoc(b, i),
    }
}

/// Skip a shell here-document starting at `<<` (see [`StringRule::Heredoc`]): the index
/// after its closing line. The rest of the line it starts on goes with it. A here-string
/// (`<<<`) is passed over whole.
fn heredoc(b: &[u8], i: usize) -> Option<(usize, bool)> {
    if !b[i..].starts_with(b"<<") {
        return None;
    }
    if b.get(i + 2) == Some(&b'<') {
        return Some((i + 3, true));
    }
    let mut k = i + 2;
    let tabs = b.get(k) == Some(&b'-');
    k += usize::from(tabs);
    while b.get(k).is_some_and(|&c| c == b' ' || c == b'\t') {
        k += 1;
    }
    let quote = b.get(k).copied().filter(|&c| c == b'\'' || c == b'"');
    k += usize::from(quote.is_some());
    let start = k;
    while b
        .get(k)
        .is_some_and(|&c| c.is_ascii_alphanumeric() || c == b'_')
    {
        k += 1;
    }
    let word = &b[start..k];
    if word.is_empty() || word[0].is_ascii_digit() || quote.is_some_and(|q| b.get(k) != Some(&q)) {
        return None;
    }
    let mut line = memchr_nl(b, k) + 1;
    while line < b.len() {
        let end = memchr_nl(b, line);
        let mut text = &b[line..end];
        if tabs {
            while let [b'\t', rest @ ..] = text {
                text = rest;
            }
        }
        if text.strip_suffix(b"\r").unwrap_or(text) == word {
            return Some((end, true));
        }
        line = end + 1;
    }
    None
}

/// Skip a quoted literal starting after the opening quote; returns the index after the
/// closing quote (or the end of the line, for an unterminated single-line literal) and
/// whether it is closed.
fn quoted(b: &[u8], mut i: usize, q: u8, escapes: bool, multiline: bool) -> (usize, bool) {
    while i < b.len() {
        match b[i] {
            b'\\' if escapes => i += 2,
            c if c == q => return (i + 1, true),
            b'\n' if !multiline => return (i, true),
            _ => i += 1,
        }
    }
    (b.len(), !multiline)
}

/// Handle a block comment at `start`. Returns the index after it.
fn block_comment(b: &[u8], start: usize, bc: &BlockComment, keep: &mut [bool]) -> usize {
    let (open, close) = (bc.open.as_bytes(), bc.close.as_bytes());
    let n = b.len();
    let mut i = start + open.len();
    // Doc comment openers (`/**`, `/*!`): blank the extra marker too.
    if i < n && bc.doc.contains(&b[i]) && !b[i..].starts_with(close) {
        i += 1;
    }
    let mut depth = 1;
    let mut line_start = true;
    let mut seen_text = false; // first line of the comment is never a `*` continuation
    while i < n {
        if b[i..].starts_with(close) {
            depth -= 1;
            if depth == 0 {
                return i + close.len();
            }
            i += close.len();
            continue;
        }
        if bc.nested && b[i..].starts_with(open) {
            depth += 1;
            i += open.len();
            continue;
        }
        let c = b[i];
        if c == b'\n' {
            line_start = true;
            seen_text = true;
            i += 1;
            continue;
        }
        if bc.star_continuation && line_start && seen_text {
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

fn py_string(b: &[u8], i: usize) -> Option<(usize, bool)> {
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
                return Some((k + 3, true));
            }
            k += 1;
        }
        return Some((b.len(), false));
    }
    Some(quoted(b, j + 1, q, true, false))
}

fn rust_string(b: &[u8], i: usize) -> Option<(usize, bool)> {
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
                        return Some((k + close.len(), true));
                    }
                    k += 1;
                }
                return Some((b.len(), false));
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
            return Some(quoted(b, i + 1, b'\'', true, false));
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
            return Some((i + 1 + ch.len_utf8() + 1, true));
        }
        return None; // lifetime
    }
    None
}

/// Rust and C-style strings may span lines; only the closing quote ends them.
fn quoted_multiline(b: &[u8], mut i: usize) -> (usize, bool) {
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return (i + 1, true),
            _ => i += 1,
        }
    }
    (b.len(), false)
}

/// C++11 raw string: R"delim( ... )delim", with optional u8/u/U/L prefix.
fn cpp_raw_string(b: &[u8], i: usize) -> Option<(usize, bool)> {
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
            return Some((k + close.len(), true));
        }
        k += 1;
    }
    Some((b.len(), false))
}

#[cfg(test)]
mod tests {
    use super::super::views;

    fn scan(s: &str, t: &str) -> String {
        let v = views(s, t);
        assert_eq!(v.scan.len(), t.len());
        v.scan
    }

    /// <tyr-item id="a9cd5a51-258a-439e-a153-fcfa63242038" type="unittest">
    /// A string literal of several lines never closed (a triple-quoted Python string, a
    /// JavaScript template, a Rust string or raw string, a C++ raw string) is found where
    /// it opens; one closed on the last byte of the text, a single-line literal ending
    /// with its line, or a quote in a shell here-document, is not.
    /// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unclosed_string_literals() {
        let at = |s: &str, t: &str| views(s, t).unclosed.map(|u| (u.at, u.fence));
        for (format, text, want) in [
            ("py", "x = '''open\n# no\n", Some(4)),
            ("py", "x = r\"\"\"a\"\"\"", None),
            ("py", "x = 'line\ny = 1\n", None),
            ("js", "let x = `open\n// no\n", Some(8)),
            ("js", "let x = `a`", None),
            ("rust", "let s = \"open\n// no\n", Some(8)),
            ("rust", "let s = r#\"open\"\n", Some(8)),
            ("rust", "let s = r#\"a\"#", None),
            ("rust", "let s = \"a\\\"", Some(8)),
            ("rust", "let s = \"a\"", None),
            ("cpp", "auto s = R\"x(open)\"\n", Some(9)),
            ("cpp", "auto s = R\"x(a)x\"", None),
            ("cpp", "auto s = \"line\n", None),
            // A shell here-document is no literal of its quotes, whatever its form.
            ("shell", "cat <<EOF\nit's\nEOF\n# <x>\n", None),
            ("shell", "cat <<-'EOF' # c\n\tit's\n\tEOF\n", None),
            ("shell", "x=$((1<<2)); y='open\n", Some(15)),
            ("shell", "cat <<<'a'\n", None),
        ] {
            assert_eq!(
                at(format, text),
                want.map(|a| (a, false)),
                "{format}: {text:?}"
            );
        }
        // A fence in a comment, never closed, comes first when it opens first.
        let t = "// ```text\nlet s = \"open\n";
        assert_eq!(at("rust", t), Some((3, true)));
    }

    /// <tyr-item id="52696fb6-7fb0-4709-b8bf-3def929b9658" type="unittest">
    /// C++ comments are scanned; strings and raw strings are skipped.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cpp_comments_and_strings() {
        let t = "int a; // <one>\nchar* s = \"// <no>\";\n/* <two>\n * <three>\n */ x;\n/// <four>\nauto r = R\"x(// <no2>)x\";\n";
        let s = scan("cpp", t);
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
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
    /// </tyr-item>
    #[test]
    fn py_comments_and_strings() {
        let t = "x = '# <no>'\ny = \"\"\"\n# <no2>\n\"\"\"  # <yes>\n# <yes2>\n";
        let s = scan("py", t);
        assert!(s.contains("<yes>") && s.contains("<yes2>"));
        assert!(!s.contains("<no>") && !s.contains("<no2>"));
    }

    /// <tyr-item id="82403d8e-b6d0-4f34-b7a6-a5760d9fe2a9" type="unittest">
    /// Rust lifetimes, char literals, raw strings and nested block comments.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rust_lifetimes_raw_strings_nesting() {
        let t = "fn f<'a>(x: &'a str) -> char { 'x' } // <yes>\nlet s = r#\"// <no>\"#;\n/* a /* b */ <nested> */\n//! <inner>\nlet c = '\"'; // <after-char>\n";
        let s = scan("rust", t);
        assert!(s.contains("<yes>"));
        assert!(!s.contains("<no>"));
        assert!(s.contains("<nested>"));
        assert!(s.contains("<inner>"));
        assert!(s.contains("<after-char>"));
    }

    /// <tyr-item id="060efbd5-e83c-488b-8636-262321e09a45" type="unittest">
    /// JavaScript template literals are skipped.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
    /// </tyr-item>
    #[test]
    fn js_template_literal() {
        let s = scan("js", "const a = `\n// <no>\n`; // <yes>\n");
        assert!(s.contains("<yes>") && !s.contains("<no>"));
    }

    /// <tyr-item id="d6318afe-96e9-4808-b3c8-0ff73d0891f6" type="unittest">
    /// Tags in code spans inside Rust doc comments are not items.
    /// <tyr-link type="verifies" target="ad0bc157-46fd-45e4-8864-f08fc43fec0e"></tyr-link>
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rust_doc_comment_code_spans_ignored() {
        let t = "//! Scanner for `<tyr-item>` nodes.\n/// ```\n/// <tyr-link type=\"x\"/>\n/// ```\n// before </tyr-item> here\n";
        let v = views("rust", t);
        assert!(!v.scan.contains("<tyr-item>"));
        assert!(!v.scan.contains("<tyr-link"));
        assert!(
            v.scan.contains("</tyr-item>"),
            "bare tags in comments still count"
        );
        assert!(v.data.contains("`<tyr-item>`"), "data keeps the code span");
    }

    /// <tyr-item id="6cc5b979-4b74-4d05-82ef-fc7dd008dbcd" type="unittest">
    /// The new built-in languages: their comments are read and their string forms skipped.
    /// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn more_languages() {
        let cases: &[(&str, &str)] = &[
            ("c", "char *s = \"// <no>\"; /* <yes> */"),
            ("java", "String s = \"\"\"\n// <no>\n\"\"\"; // <yes>"),
            ("go", "s := `\n// <no>\n` // <yes>"),
            ("csharp", "var s = \"// <no>\"; /// <yes>"),
            (
                "kotlin",
                "/* a /* b */ <yes> */ val s = \"\"\"// <no>\"\"\"",
            ),
            ("swift", "let s = \"\"\"\n// <no>\n\"\"\" // <yes>"),
            ("shell", "echo ${#a} '# <no>' # <yes>"),
            ("yaml", "a: \"# <no>\" # <yes>\nb: x#<no2>"),
            ("toml", "a = '''\n# <no>\n''' # <yes>"),
            ("sql", "select '-- <no>\n' -- <yes>"),
            ("lua", "s = \"-- <no>\" --[[ <yes>\n]] x"),
        ];
        for (lang, t) in cases {
            let s = scan(lang, t);
            assert!(s.contains("<yes>"), "{lang}: {s:?}");
            assert!(!s.contains("<no"), "{lang}: {s:?}");
        }
    }

    /// <tyr-item id="9c8f1bcb-b644-4b6f-abe3-84d0060575db" type="unittest">
    /// The cpp file type also reads C++'s other common extensions (inline and template
    /// code, modules, CUDA).
    /// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cpp_reads_the_common_extensions() {
        let m = crate::model::Model::from_str(
            "items:\n  - name: a\n",
            std::path::Path::new("/p"),
            std::path::Path::new("/p/tyr-model.yaml"),
        )
        .unwrap();
        for f in [
            "x.ipp", "x.inl", "x.tcc", "x.tpp", "x.hh", "x.hxx", "x.ixx", "x.cppm", "x.cu", "x.cuh",
        ] {
            let ft = m.file_type_for(std::path::Path::new(f));
            assert_eq!(ft.map(|t| t.name.as_str()), Some("cpp"), "{f}");
        }
    }
}
