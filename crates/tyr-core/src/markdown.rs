//! The few Markdown rules the core needs, shared with the frontends that render Markdown.

mod footnotes;
mod inline;
pub use footnotes::{Note, Notes, footnote, footnote_reference};
pub use inline::{
    ADDRESS_CASES, Address, BLOCK_CASES, Link, MATH_CASES, Marks, Math, address_at,
    bracketed_address, fence_words, link_address, math_at, math_block,
};

/// The alert types GitHub and GitLab know, in their spelling for a label.
pub const ALERT_TYPES: [&str; 5] = ["Note", "Tip", "Important", "Warning", "Caution"];

/// The alert a quote's first line (without its `>`) opens: `[!NOTE]`, the type in any
/// case, optionally followed by a title as GitLab allows. Gives (type as in
/// [`ALERT_TYPES`], title).
pub fn alert(first_line: &str) -> Option<(&'static str, &str)> {
    let rest = first_line.trim().strip_prefix("[!")?;
    let end = rest.find(']')?;
    let kind = &rest[..end];
    let label = ALERT_TYPES.iter().find(|t| t.eq_ignore_ascii_case(kind))?;
    Some((label, rest[end + 1..].trim()))
}

/// The text with every alert left out: a quote block whose first line opens an alert.
/// Alerts are informative (notes, warnings), so what a requirement obliges is outside
/// them. Code blocks are left as they are.
pub fn without_alerts(text: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<String> = None;
    let mut in_alert = false;
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(f) = &fence {
            if t.starts_with(f.as_str()) {
                fence = None;
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(t[..3].to_string());
            in_alert = false;
        } else if let Some(q) = t.strip_prefix('>') {
            if !in_alert && alert(q).is_some() {
                in_alert = true;
            }
            if in_alert {
                continue;
            }
        } else {
            in_alert = false;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// An ATX heading (`## Title`): (level, text without the hashes).
pub fn heading(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let level = t.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &t[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    // Closing hashes, only after a space: `C#` ends in its own.
    let rest = rest.trim();
    let open = rest.trim_end_matches('#');
    let rest = match open.is_empty() || open.ends_with([' ', '\t']) {
        true => open.trim_end(),
        false => rest,
    };
    Some((level, rest))
}

/// A code fence line: (fence character, its count, the info string). A line that goes on after
/// its backticks with others (```` ```a``` is code ````) is text with code in it, no fence.
pub fn fence(line: &str) -> Option<(char, usize, &str)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    (n >= 3 && !(c == '`' && t[n..].contains('`'))).then(|| (c, n, t[n..].trim()))
}

/// Markdown links (label and address, also images and `[label][ref]`), autolinks
/// (`<https://…>`) and bare `http(s)://` addresses: text that is a link already, where a
/// reference or an autolink would nest links or break the address.
pub(crate) static LINKS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"!?\[[^\]\n]*\]\([^)\n]*\)|\[[^\]\n]*\]\[[^\]\n]*\]|<[a-zA-Z][a-zA-Z0-9+.-]*:[^>\s]*>|https?://[^\s)>\]]+")
        .expect("valid regex")
});

/// The headings of a Markdown text, ATX and setext, outside code blocks and comments: (0-based line,
/// level, text). An underlined (setext) heading is the paragraph above its underline: its
/// first line, its lines joined.
pub fn headings(text: &str) -> Vec<(usize, usize, String)> {
    heading_lines(text)
        .into_iter()
        .map(|(k, level, t)| (k, level, t.into_owned()))
        .collect()
}

/// The first heading of `text`, its level and words, that ends a chapter of `level` the text
/// is put in: of the same or a higher level. What follows it is no longer in that chapter.
/// The one rule for every front end, whether it refuses such a text or says so.
pub fn ends_chapter(text: &str, level: usize) -> Option<(usize, String)> {
    (heading_lines(text).into_iter())
        .find(|h| h.1 <= level)
        .map(|(_, level, t)| (level, t.into_owned()))
}

/// [`headings`], their text borrowed from `text` where it is one line.
pub(crate) fn heading_lines(text: &str) -> Vec<(usize, usize, std::borrow::Cow<'_, str>)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut in_fence: Option<(char, usize)> = None;
    // The first line of the paragraph of plain text open above, if any.
    let mut para: Option<usize> = None;
    let mut in_comment = false;
    // Front matter holds no heading (its closing `---` is no underline).
    let front = front_matter_lines(text);
    for (k, line) in lines.iter().enumerate().skip(front) {
        if let Some((c, n)) = in_fence {
            if let Some((c2, n2, rest)) = fence(line)
                && c2 == c
                && n2 >= n
                && rest.is_empty()
            {
                in_fence = None;
            }
            continue;
        }
        // A comment that starts a line is shown nowhere, up to the line that ends it: neither
        // a heading nor a fence in it is one.
        let t = line.trim_start();
        if in_comment || t.starts_with("<!--") && line.len() - t.len() <= 3 {
            in_comment = !line.contains("-->");
            para = None;
            continue;
        }
        if let Some((c, n, _)) = fence(line) {
            in_fence = Some((c, n));
            para = None;
            continue;
        }
        if let Some((level, t)) = heading(line) {
            out.push((k, level, t.into()));
            para = None;
            continue;
        }
        if let Some(level) = setext_underline(line)
            && let Some(start) = para.take()
        {
            let t = if start + 1 == k {
                lines[start].trim().into()
            } else {
                let joined: Vec<&str> = lines[start..k].iter().map(|l| l.trim()).collect();
                joined.join(" ").into()
            };
            out.push((start, level, t));
            continue;
        }
        if paragraph_text(line) {
            para.get_or_insert(k);
        } else {
            para = None;
        }
    }
    out
}

/// A setext underline: `=` for level 1, two or more `-` for level 2, indented at most 3.
pub fn setext_underline(line: &str) -> Option<usize> {
    let t = line.trim();
    if line.len() - line.trim_start().len() > 3 || t.is_empty() {
        None
    } else if t.chars().all(|c| c == '=') {
        Some(1)
    } else if t.len() >= 2 && t.chars().all(|c| c == '-') {
        Some(2)
    } else {
        None
    }
}

/// A line of a paragraph's plain text, which an underline makes a heading: not blank,
/// a quote, a table row, a tag, a list item or a rule, nor indented as code.
pub fn paragraph_text(line: &str) -> bool {
    let t = line.trim_start();
    if t.is_empty() || line.len() - t.len() > 3 || t.starts_with(['>', '|', '<']) {
        return false;
    }
    let bullet = t.starts_with(['-', '*', '+'])
        && t[1..].chars().next().is_none_or(|c| c == ' ' || c == '\t');
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = (1..=9).contains(&digits)
        && t[digits..].starts_with(['.', ')'])
        && t[digits + 1..]
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c == '\t');
    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let rule = compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'));
    !(bullet || numbered || rule)
}

/// What a top-level block of Markdown text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockKind {
    /// An ATX or setext heading, with its level.
    Heading(usize),
    Paragraph,
    /// A bullet or numbered list, with its items' paragraphs and nested lists.
    List,
    Table,
    /// A fenced or indented code block.
    Code,
    Quote,
    /// An HTML block (a comment, a tag starting the line).
    Html,
    /// A thematic break (`---`).
    Rule,
    /// YAML front matter between `---` lines at the start of the text.
    FrontMatter,
}

/// The lines of `text` in HTML comments of their own, 0-based: a heading there is not shown.
pub fn comments(text: &str) -> Vec<std::ops::Range<usize>> {
    if !text.contains("<!--") {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    (blocks(text).into_iter())
        .filter(|b| b.kind == BlockKind::Html)
        .filter(|b| lines[b.lines.start].trim_start().starts_with("<!--"))
        .map(|b| {
            let close = b.lines.clone().find(|&k| lines[k].contains("-->"));
            b.lines.start..close.map_or(b.lines.end, |k| k + 1)
        })
        .collect()
}

/// A top-level block of Markdown text: its kind and its lines (0-based, the end exclusive),
/// from its first line to its last non-blank one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub kind: BlockKind,
    pub lines: std::ops::Range<usize>,
}

impl BlockKind {
    /// The block's name in words, plural with `n` ≠ 1: "paragraph", "2 lists".
    pub fn noun(self) -> &'static str {
        match self {
            BlockKind::Heading(_) => "heading",
            BlockKind::Paragraph | BlockKind::Html => "paragraph",
            BlockKind::List => "list",
            BlockKind::Table => "table",
            BlockKind::Code => "code block",
            BlockKind::Quote => "quote",
            BlockKind::Rule => "rule",
            BlockKind::FrontMatter => "front matter",
        }
    }
}

/// A list item's marker at the start of `line` (indented at most 3): its width with the
/// space after it, for a bullet (`-`, `*`, `+`) or a number (`1.`, `2)`).
fn list_marker(line: &str) -> Option<usize> {
    let t = line.trim_start();
    let indent = line.len() - t.len();
    if indent > 3 {
        return None;
    }
    let after = |n: usize| {
        let rest = &t[n..];
        (rest.is_empty() || rest.starts_with([' ', '\t'])).then_some(indent + n + 1)
    };
    if t.starts_with(['-', '*', '+']) {
        return after(1);
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if (1..=9).contains(&digits) && t[digits..].starts_with(['.', ')']) {
        return after(digits + 1);
    }
    None
}

/// The width of the list marker `line` starts with, with the space after it.
pub fn entry_marker(line: &str) -> Option<usize> {
    list_marker(line).filter(|_| !rule(line))
}

/// The code fence that opens on a list marker's own line, after the marker.
fn fence_after_marker(line: &str) -> Option<(char, usize)> {
    let text = line.get(list_marker(line)?..)?;
    fence(text.trim_start()).map(|(c, n, _)| (c, n))
}

/// What kind of list a marker starts: its bullet, or the delimiter after its number.
fn marker_kind(line: &str) -> Option<char> {
    let t = line.trim_start();
    let c = t.chars().next()?;
    if matches!(c, '-' | '*' | '+') {
        return Some(c);
    }
    t.chars().find(|c| !c.is_ascii_digit())
}

/// A thematic break: three or more `-`, `*` or `_`, spaces between allowed.
fn rule(line: &str) -> bool {
    let t = line.trim();
    if line.len() - line.trim_start().len() > 3 {
        return false;
    }
    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|c| compact.chars().all(|x| x.to_string() == *c))
}

/// A table's delimiter row: `|---|:--:|`, or `--- | ---`.
fn table_delimiter(line: &str) -> bool {
    let t = line.trim();
    t.contains('-')
        && t.contains(['|', ':'])
        && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

/// The lines of the YAML front matter `text` starts with: `---` on the first line, closed
/// by `---` or `...` (both counted), every line between YAML-like (`key:`, `- `, indented,
/// a `#` comment or blank: a rule opening the text is not taken for it); 0 when there is
/// none. Every front end shows it apart, as written, never as a rule and a heading.
pub fn front_matter_lines(text: &str) -> usize {
    let mut lines = text.lines();
    if lines.next().is_none_or(|l| l.trim_end() != "---") {
        return 0;
    }
    let yaml = |l: &str| {
        let key = l.split_once(':').is_some_and(|(k, rest)| {
            !k.is_empty()
                && !k.contains(char::is_whitespace)
                && (rest.is_empty() || rest.starts_with(' '))
        });
        l.trim().is_empty() || l.starts_with([' ', '\t', '#']) || l.starts_with("- ") || key
    };
    for (k, l) in lines.enumerate() {
        match l.trim_end() {
            "---" | "..." => return k + 2,
            _ if yaml(l) => {}
            _ => return 0,
        }
    }
    0
}

/// The top-level blocks of Markdown `text`, in order: paragraphs, headings (ATX, and setext
/// with their underline), lists (loose ones with their blank lines and indented
/// continuations), tables, fenced and indented code, quotes, HTML blocks, rules and front
/// matter. Blank lines are in no block; every other line is in one. Making an item of a
/// document's text takes whole blocks, and both UIs choose them by this rule.
pub fn blocks(text: &str) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let blank = |k: usize| lines.get(k).is_none_or(|l| l.trim().is_empty());
    let indented = |l: &str| {
        let t = l.trim_start_matches(' ');
        l.len() - t.len() >= 4 || l.starts_with('\t')
    };
    let mut out = Vec::new();
    let mut k = 0;
    let front = front_matter_lines(text);
    if front > 0 {
        out.push(Block {
            kind: BlockKind::FrontMatter,
            lines: 0..front,
        });
        k = front;
    }
    // Where a block that runs to a blank line (or to a line starting another block) ends.
    let starts_block = |l: &str| {
        heading(l).is_some()
            || fence(l).is_some()
            || l.trim_start().starts_with('>')
            || rule(l)
            || (list_marker(l).is_some()
                && !l.trim().chars().all(|c| "-*+0123456789.)".contains(c)))
    };
    while k < lines.len() {
        let line = lines[k];
        if line.trim().is_empty() {
            k += 1;
            continue;
        }
        let start = k;
        let kind;
        if let Some((c, n, _)) = fence(line) {
            k += 1;
            while k < lines.len() {
                let closes = fence(lines[k])
                    .is_some_and(|(c2, n2, rest)| c2 == c && n2 >= n && rest.is_empty());
                k += 1;
                if closes {
                    break;
                }
            }
            kind = BlockKind::Code;
        } else if indented(line) {
            k += 1;
            while k < lines.len() && (indented(lines[k]) || blank(k)) {
                k += 1;
            }
            kind = BlockKind::Code;
        } else if let Some((level, _)) = heading(line) {
            k += 1;
            kind = BlockKind::Heading(level);
        } else if line.trim_start().starts_with('>') {
            k += 1;
            // A block other than a quote's next line ends the quote.
            let ends = |l: &str| starts_block(l) && !l.trim_start().starts_with('>');
            while k < lines.len() && !blank(k) && !ends(lines[k]) {
                k += 1;
            }
            kind = BlockKind::Quote;
        } else if rule(line) {
            k += 1;
            kind = BlockKind::Rule;
        } else if let Some(width) = list_marker(line) {
            // Another kind of marker at the list's indent starts another list.
            let marker = marker_kind(line);
            let other = |l: &str| {
                l.len() - l.trim_start().len() < 2
                    && list_marker(l).is_some()
                    && marker_kind(l) != marker
            };
            // A list runs over its items, their continuations (indented, or lazy lines of a
            // paragraph), and blank lines followed by either; fences inside are skipped whole.
            let mut inner = width.min(4);
            let mut fence_open = fence_after_marker(line);
            k += 1;
            while k < lines.len() {
                let l = lines[k];
                if let Some((c, n)) = fence_open {
                    if fence(l.trim_start())
                        .is_some_and(|(c2, n2, rest)| c2 == c && n2 >= n && rest.is_empty())
                    {
                        fence_open = None;
                    }
                    k += 1;
                    continue;
                }
                if l.trim().is_empty() {
                    // Blank lines: the list goes on when what follows them is in it.
                    let mut j = k;
                    while j < lines.len() && lines[j].trim().is_empty() {
                        j += 1;
                    }
                    let next = lines.get(j).copied().unwrap_or("");
                    let lead = next.len() - next.trim_start().len();
                    if j < lines.len()
                        && !other(next)
                        && (lead >= inner.min(2) || list_marker(next).is_some() && !rule(next))
                    {
                        k = j;
                        continue;
                    }
                    break;
                }
                let lead = l.len() - l.trim_start().len();
                if other(l) {
                    break;
                }
                if let Some(w) = list_marker(l).filter(|_| !rule(l)) {
                    inner = w.min(lead + 4);
                } else if lead < 2 && (starts_block(l) || blank(k - 1)) {
                    // Not indented after a blank line, or another block: the list ends.
                    break;
                }
                if let Some((c, n, _)) = fence(l.trim_start()).filter(|_| lead >= 2) {
                    fence_open = Some((c, n));
                } else {
                    fence_open = fence_after_marker(l);
                }
                k += 1;
            }
            kind = BlockKind::List;
        } else if line.trim_start().starts_with("<!--") {
            while k < lines.len() && !lines[k].contains("-->") {
                k += 1;
            }
            k = (k + 1).min(lines.len());
            while k < lines.len() && !blank(k) {
                k += 1;
            }
            kind = BlockKind::Html;
        } else if line.trim_start().starts_with('|')
            || lines
                .get(k + 1)
                .is_some_and(|n| table_delimiter(n) && line.contains('|'))
        {
            k += 1;
            while k < lines.len() && !blank(k) && !starts_block(lines[k]) {
                k += 1;
            }
            kind = BlockKind::Table;
        } else {
            // A paragraph: up to a blank line, a line starting another block, or a setext
            // underline, which makes it a heading.
            let html =
                line.trim_start().starts_with('<') && !line.trim_start().starts_with("<tyr-ref");
            k += 1;
            let mut setext = None;
            while k < lines.len() && !blank(k) {
                let l = lines[k];
                if !html && let Some(level) = setext_underline(l) {
                    setext = Some(level);
                    k += 1;
                    break;
                }
                // A numbered list interrupts a paragraph only when it starts at 1.
                let numbered = l.trim_start().starts_with(|c: char| c.is_ascii_digit());
                let interrupts = !numbered || l.trim_start().starts_with('1');
                if starts_block(l) && interrupts {
                    break;
                }
                k += 1;
            }
            kind = match setext {
                Some(level) => BlockKind::Heading(level),
                None if html => BlockKind::Html,
                None => BlockKind::Paragraph,
            };
        }
        // Trailing blank lines (an open fence at the end, an indented block) stay out.
        let mut end = k;
        while end > start + 1 && blank(end - 1) {
            end -= 1;
        }
        out.push(Block {
            kind,
            lines: start..end,
        });
    }
    out
}

/// `blocks` (of `text`, as [`blocks`] gives them) with each list as its entries, a list each:
/// an entry's lines run to the next one of the list itself, so a nested list stays in it.
pub fn with_entries(text: &str, blocks: &[Block]) -> Vec<Block> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<Block> = Vec::new();
    for b in blocks {
        if b.kind != BlockKind::List {
            out.push(b.clone());
            continue;
        }
        // A marker indented as the list's first starts an entry, one further in a nested list's.
        let column = |k: usize| -> usize {
            let mut n = 0;
            for c in lines[k].chars() {
                match c {
                    ' ' => n += 1,
                    '\t' => n += 4 - n % 4,
                    _ => break,
                }
            }
            n
        };
        let first = column(b.lines.start);
        let mut open: Option<(char, usize)> = None;
        for k in b.lines.clone() {
            let l = lines[k];
            let entry = open.is_none() && list_marker(l).is_some() && !rule(l);
            open = match (open, fence(l.trim_start())) {
                (Some((c, n)), Some((c2, n2, ""))) if c2 == c && n2 >= n => None,
                (None, Some((c, n, _))) => Some((c, n)),
                (None, None) => fence_after_marker(l),
                (open, _) => open,
            };
            if k == b.lines.start || entry && column(k) < first + 2 {
                out.push(Block {
                    kind: BlockKind::List,
                    lines: k..k + 1,
                });
            } else if let Some(e) = out.last_mut().filter(|_| !lines[k].trim().is_empty()) {
                e.lines.end = k + 1;
            }
        }
    }
    out
}

/// The heading `whole` (its line, or its lines with the underline) with another text, written
/// as it was: its `#`s, closing ones too, or its underline. Refused: a text that is empty, has
/// several lines or would not read as itself in a heading, such as one ending in ` #`.
pub fn heading_with(whole: &str, text: &str) -> crate::Result<String> {
    let whole = whole.trim_end_matches(['\r', '\n']);
    let text = text.trim();
    let new = match heading(whole) {
        Some((level, old)) => {
            // Its text by where it stands: after the `#`s, before closing ones.
            let hashes = whole.find('#').unwrap_or(0) + level;
            let at = match old {
                "" => whole.len(),
                _ => hashes + whole[hashes..].find(old).unwrap_or(0),
            };
            let space = if old.is_empty() { " " } else { "" };
            format!("{}{space}{text}{}", &whole[..at], &whole[at + old.len()..])
        }
        None => {
            let line = whole.rfind('\n').map_or(0, |p| p + 1);
            let nl = if whole[..line].ends_with("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            format!("{text}{nl}{}", &whole[line..])
        }
    };
    let level = headings(whole).first().map(|h| h.1);
    reads_as(&new, level, text)?;
    Ok(new)
}

/// The line of a new heading of this level and text. Refused as [`heading_with`] refuses it.
pub fn new_heading(level: usize, text: &str) -> crate::Result<String> {
    let text = text.trim();
    let line = format!("{} {text}", "#".repeat(level));
    reads_as(&line, Some(level), text)?;
    Ok(line)
}

/// Refuse `written` unless it is one heading of this level and text and nothing else.
fn reads_as(written: &str, level: Option<usize>, text: &str) -> crate::Result<()> {
    if text.is_empty() {
        crate::bail!(InvalidInput, "a heading needs a text");
    }
    if text.contains(['\n', '\r']) {
        crate::bail!(InvalidInput, "a heading is one line");
    }
    let read = headings(written);
    if text.contains("<tyr-") || read.len() != 1 || Some(read[0].1) != level || read[0].2 != text {
        crate::bail!(
            InvalidInput,
            "'{text}' would not read as this heading; write it another way"
        );
    }
    Ok(())
}

/// `line` with its code spans blanked out.
fn without_code_spans(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(at) = rest.find('`') {
        out.push_str(&rest[..at]);
        let ticks = rest[at..].len() - rest[at..].trim_start_matches('`').len();
        let run = &rest[at..at + ticks];
        let after = &rest[at + ticks..];
        match after.find(run) {
            Some(end) => rest = &after[end + ticks..],
            None => {
                out.push_str(&rest[at..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The addresses of the links and images of a Markdown text outside code and comments, with their
/// 1-based lines: `[text](address)`, `![alt](address)`, `[label]: address`,
/// `src="address"` and `srcset="address"` (one address).
pub fn links(text: &str) -> Vec<(usize, String)> {
    let lines: Vec<&str> = text.lines().collect();
    let hidden = comments(text);
    // An address in angle brackets may hold spaces.
    let address = |t: &str| match t.strip_prefix('<').and_then(|r| r.find('>')) {
        Some(end) => t[..end + 2].to_string(),
        None => t[..t.find([')', ' ']).unwrap_or(t.len())].to_string(),
    };
    let mut out = Vec::new();
    for b in blocks(text) {
        if b.kind == BlockKind::Code {
            continue;
        }
        let mut in_fence = false;
        for k in b.lines.clone() {
            // A list or quote may hold a fence of its own.
            if fence(lines[k].trim_start_matches(['>', ' '])).is_some() {
                in_fence = !in_fence;
                continue;
            }
            if in_fence || hidden.iter().any(|h| h.contains(&k)) {
                continue;
            }
            let line = without_code_spans(lines[k]);
            let mut rest = line.as_str();
            while let Some(at) = rest.find("](") {
                let after = &rest[at + 2..];
                let url = address(after);
                rest = &after[url.len()..];
                out.push((k + 1, url));
            }
            let t = line.trim_start();
            if t.starts_with('[')
                && let Some((_, def)) = t.split_once("]: ")
            {
                out.push((k + 1, address(def.trim())));
            }
            let mut rest = line.as_str();
            let attribute = |r: &str| {
                [r.find("src=\""), r.find("srcset=\"")]
                    .into_iter()
                    .flatten()
                    .min()
            };
            while let Some(at) = attribute(rest) {
                let after = &rest[at..];
                let after = &after[after.find('"').unwrap_or(0) + 1..];
                let end = after.find('"').unwrap_or(after.len());
                out.push((k + 1, after[..end].to_string()));
                rest = &after[end..];
            }
        }
    }
    out
}

/// Where a link written in the Markdown file `from` (project-relative) leads inside the
/// project, by its address alone: the project-relative path of the file it names (a link
/// of only `#anchor` names `from`) and the anchor after `#`, if any. `None` for a web
/// address or any other scheme, a path from the root of the file system and a path that
/// leaves the project. Whether the file is there and is Markdown, the reader decides.
pub fn link_target<'a>(from: &str, url: &'a str) -> Option<(String, Option<&'a str>)> {
    let url = url.trim().trim_start_matches('<').trim_end_matches('>');
    let (path, anchor) = match url.split_once('#') {
        Some((p, a)) => (p, Some(a).filter(|a| !a.is_empty())),
        None => (url, None),
    };
    let path = path.split('?').next().unwrap_or_default();
    if path.is_empty() {
        return anchor.map(|_| (from.to_string(), anchor));
    }
    // A scheme (`https:`, `mailto:`, a drive `C:`) or an absolute path.
    let scheme = path.find(':').is_some_and(|c| !path[..c].contains('/'));
    if scheme || path.starts_with(['/', '\\']) {
        return None;
    }
    // A backslash separates as a slash does (`..\\out.md` written on Windows).
    let path = percent_decoded(path).replace('\\', "/");
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    (!parts.is_empty()).then(|| (parts.join("/"), anchor))
}

/// `%XX` escapes of a link's address decoded (`my%20notes.md`); others kept as written.
fn percent_decoded(s: &str) -> String {
    if !s.contains('%') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The 0-based line of the heading of `text` whose anchor is `anchor`, as code hosts make
/// anchors ([`crate::refs::heading_anchors`]; case ignored, and runs of `-` count as one,
/// as the other anchor style makes them). An anchor that names none is looked for among those
/// that earlier versions of tyr made, which left out some `_` and `-` that code hosts keep
/// (`limit-t_max` for `Limit t_max_`).
pub fn heading_for_anchor(text: &str, anchor: &str) -> Option<usize> {
    let squash = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            if !(c == '-' && out.ends_with('-')) {
                out.push(c);
            }
        }
        out
    };
    let anchor = squash(&percent_decoded(anchor).to_lowercase());
    let find = |anchors: Vec<(usize, String)>| {
        (anchors.into_iter())
            .find(|(_, a)| squash(a) == anchor)
            .map(|(line, _)| line)
    };
    find(crate::refs::heading_anchors(text, Default::default()))
        .or_else(|| find(crate::refs::earlier_heading_anchors(text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="d9b7e415-6c20-4f83-8a1e-47c3f05b92a6" type="unittest">
    /// The links of a text are its addresses with their lines: in brackets, defined apart,
    /// in angle brackets with spaces, of images; none in code or in a comment.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn addresses_of_links() {
        let text = "[a](x.md#one \"T\") ![b](<my doc.md#sub>)\n\n`[c](no.md)`\n\n```\n[d](no.md)\n```\n\n<!-- [e](no.md) -->\n\n[f]: <y z.md> \"T\"\n";
        let all: Vec<_> = links(text).into_iter().collect();
        let want = [(1, "x.md#one"), (1, "<my doc.md#sub>"), (11, "<y z.md>")];
        assert_eq!(all, want.map(|(l, u)| (l, u.to_string())));
    }

    /// <tyr-item id="8f2d6c1b-3a97-4e54-b0c8-15d9e7a4f362" type="unittest">
    /// A heading gets another text as it is written: `#`s, closing ones, an underline; one
    /// that would be empty, have several lines or not read as that text is refused.
    /// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_with_another_text() {
        for (whole, new) in [
            ("## Old", "## New `x`"),
            (" ##  Old ## ", " ##  New `x` ## "),
            ("##", "## New `x`"),
            ("Old\none\n---", "New `x`\n---"),
            ("Old\r\n===\r\n", "New `x`\r\n==="),
        ] {
            assert_eq!(heading_with(whole, " New `x` ").unwrap(), new);
        }
        assert_eq!(new_heading(3, "C#").unwrap(), "### C#");
        for bad in ["", "  ", "a\nb", "a #", "<tyr-ref to=\"x\"/>"] {
            assert!(heading_with("## Old", bad).is_err(), "{bad}");
            assert!(new_heading(2, bad).is_err(), "{bad}");
        }
        assert!(heading_with("Old\n---", "- a").is_err());
        assert!(heading_with("Old\n---", "# a").is_err());
    }

    /// <tyr-item id="a4c7e2f9-1b36-4d58-9e0a-6f3b8d2c5e17" type="unittest">
    /// A link between Markdown files leads to the file it names relative to the file it is
    /// written in, with its anchor (a link of only an anchor to the same file); a web
    /// address, another scheme, an absolute path and a path leaving the project lead
    /// nowhere in it. An anchor names the heading a code host gives it. A heading keeps a
    /// `#` of its last word (`C#`); `#`s after a space close it. The anchor an earlier version
    /// of tyr gave a heading still names it.
    /// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
    /// <tyr-link type="verifies" target="e72c5cf6-4170-4602-a52a-011b97346c04"></tyr-link>
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_between_documents() {
        let t = |from, url| link_target(from, url);
        assert_eq!(t("docs/a.md", "b.md"), Some(("docs/b.md".into(), None)));
        assert_eq!(
            t("docs/adr/a.md", "../guide/my%20notes.md#Set-up"),
            Some(("docs/guide/my notes.md".into(), Some("Set-up")))
        );
        assert_eq!(
            t("README.md", "./docs/x.md?plain=1"),
            Some(("docs/x.md".into(), None))
        );
        assert_eq!(
            t("docs/a.md", "#usage"),
            Some(("docs/a.md".into(), Some("usage")))
        );
        assert_eq!(t("docs/a.md", "<b.md>"), Some(("docs/b.md".into(), None)));
        for url in [
            "https://x.org/a.md",
            "mailto:a@b.c",
            "C:/x.md",
            "/etc/x.md",
            "../../x.md",
            "",
            "#",
        ] {
            assert_eq!(t("docs/a.md", url), None, "{url}");
        }
        let text = "# Read me\n\n## Set up: **fast**\n\nx\n\n## Set up: fast\n";
        assert_eq!(heading_for_anchor(text, "set-up-fast"), Some(2));
        assert_eq!(heading_for_anchor(text, "set-up-fast-1"), Some(6));
        assert_eq!(heading_for_anchor("# A &amp; `B`\n", "a--b"), Some(0));
        assert_eq!(heading_for_anchor(text, "Read-Me"), Some(0));
        assert_eq!(heading_for_anchor(text, "nowhere"), None);
        // The anchors earlier versions made, without some `_` and `-`, and today's: both lead
        // there.
        for (heading, earlier, github, gitlab) in [
            (
                "Limit t_max_ of the store",
                "limit-t_max-of-the-store",
                "limit-t_max_-of-the-store",
                "limit-t_max_-of-the-store",
            ),
            ("Range [°C]", "range-c", "range-c", "range-c"),
            (
                "Keep \\#3 and \\*all\\*",
                "keep-3-and-all",
                "keep-3-and-all",
                "keep-3-and-all",
            ),
            (
                "Multiplies 2 * 3",
                "multiplies-2-3",
                "multiplies-2--3",
                "multiplies-2-3",
            ),
            ("x_ and _y", "x-and-y", "x_-and-_y", "x_-and-_y"),
            ("__init__ works", "init-works", "init-works", "init-works"),
            ("SELECT *", "select", "select-", "select-"),
            ("\\* all", "all", "-all", "-all"),
            ("Array [ ] of a", "array-of-a", "array---of-a", "array-of-a"),
            ("Get `_x_` _", "get-_x_", "get-_x_-_", "get-_x_-_"),
        ] {
            let text = format!("# T\n\n## {heading}\n");
            for a in [earlier, github, gitlab] {
                assert_eq!(heading_for_anchor(&text, a), Some(2), "{heading}: {a}");
            }
            for (style, a) in [
                (crate::model::AnchorStyle::Github, github),
                (crate::model::AnchorStyle::Gitlab, gitlab),
            ] {
                assert_eq!(crate::refs::heading_anchors(&text, style)[1].1, a);
            }
        }
        assert_eq!(heading_for_anchor("# a_\n\n# _a\n", "a-1"), Some(2));
        // One that no version made leads nowhere.
        assert_eq!(
            heading_for_anchor("# Set maxvalue\n", "set-max_value"),
            None
        );
        assert_eq!(
            heading_for_anchor("# Set max_value\n", "set-maxvalue"),
            None
        );
        // Closing `#`s stand after a space; others are the heading's.
        assert_eq!(heading("## C#"), Some((2, "C#")));
        assert_eq!(heading("## Fix \\#"), Some((2, "Fix \\#")));
        assert_eq!(heading("## Fix ##"), Some((2, "Fix")));
        assert_eq!(heading("## ##"), Some((2, "")));
    }

    /// <tyr-item id="cadd9250-5138-442f-b4f0-c3333f9b69dd" type="unittest">
    /// Alerts are recognised in any case, with or without a title, and left out of the text
    /// the required words are counted in; other quotes and code blocks stay.
    /// <tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"></tyr-link>
    /// <tyr-link type="verifies" target="6aa6b00d-7adb-4937-ba28-cf19c78fad6d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn alerts() {
        assert_eq!(alert("[!NOTE]"), Some(("Note", "")));
        assert_eq!(
            alert(" [!warning] Data loss"),
            Some(("Warning", "Data loss"))
        );
        assert_eq!(alert("[!Caution]"), Some(("Caution", "")));
        assert_eq!(alert("[!TODO]"), None);
        assert_eq!(alert("[NOTE]"), None);
        assert_eq!(alert("text"), None);

        let text = "The system shall brake.\n\n> [!NOTE]\n> It must also beep.\n\n> A quote that must stay.\n\n```\n> [!NOTE]\n```\nAfter.\n";
        let w = without_alerts(text);
        assert!(w.contains("The system shall brake."));
        assert!(!w.contains("beep"));
        assert!(w.contains("A quote that must stay."));
        assert!(w.contains("```\n> [!NOTE]\n```"));
        assert!(w.contains("After."));
    }

    /// <tyr-item id="f3efeb70-92f8-482e-91e9-3afb3d29bf86" type="unittest">
    /// Headings are read outside code blocks, ATX and underlined; an underlined heading
    /// is a paragraph's plain text, named by its first line with its lines joined, never a
    /// quote, a table row, a tag or a list item above a rule; front matter holds none.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_atx_and_underlined() {
        let text = concat!(
            "# Title\n",
            "\n",
            "```sh\n",
            "# not a heading\n",
            "```\n",
            "Setext\n",
            "------\n",
            "\n",
            "First line\n",
            "second line\n",
            "===\n",
            "\n",
            "> quote\n",
            "---\n",
            "\n",
            "| 1 | 2 |\n",
            "---\n",
            "\n",
            "- two\n",
            "---\n",
            "\n",
            "</tyr-list>\n",
            "---\n",
            "\n",
            "---\n",
            "    ## indented code\n",
        );
        let got = headings(text);
        let want = [
            (0, 1, "Title"),
            (5, 2, "Setext"),
            (8, 1, "First line second line"),
        ];
        assert_eq!(got, want.map(|(k, l, t)| (k, l, t.to_string())).to_vec());
        // Front matter holds none.
        let got = headings("---\ntitle: Notes\n---\n\n# Notes\n");
        assert_eq!(got, [(4, 1, "Notes".to_string())]);
        // A rule opening the text, another later: not front matter.
        let got = headings("---\n\n# Intro\n\nText.\n\n---\n");
        assert_eq!(got, [(2, 1, "Intro".to_string())]);
    }

    /// <tyr-item id="66a9a048-b851-407a-8d3d-a829c8748157" type="unittest">
    /// A line that starts with code in three backticks is text, not the start of a code block,
    /// and a fence in a comment is hidden with it: the headings after either are read, by the
    /// reader of titles too, and a heading in a comment is none.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_after_code_in_a_line_and_after_a_comment() {
        let of = |text: &str| headings(text).into_iter().map(|h| h.2).collect::<Vec<_>>();
        let text = "```a``` is shown\n\n# After\n\n~~~ a`b\n# code\n~~~\n";
        assert_eq!(of(text), ["After"]);
        assert_eq!(
            crate::formats::markdown_heading(text).as_deref(),
            Some("After")
        );
        // An opened fence with words after it stays one, and a closing one has none.
        assert_eq!(of("```sh\n# x\n```a``` b\n# y\n```\n# z\n"), ["z"]);
        let text = "<!-- old:\n```\n# Hidden\n-->\n# One\n\n<!-- ``` -->\n\n# Two\n";
        assert_eq!(of(text), ["One", "Two"]);
        assert_eq!(blocks("```a``` b\n")[0].kind, BlockKind::Paragraph);
    }

    /// <tyr-item id="5a0d8f53-3c1e-4f0b-9a57-61d2b7c90e14" type="unittest">
    /// The top-level blocks of Markdown text are its paragraphs, headings (ATX and setext),
    /// lists (tight, loose, with fences inside), tables, code (fenced with blank lines,
    /// indented), quotes, HTML comments, rules and front matter; and every non-blank line
    /// of every Markdown file of the repository and its examples is in exactly one block.
    /// <tyr-link type="verifies" target="20c9ed42-c82a-457d-b345-d3a8c8bf99b3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn blocks_are_top_level() {
        use BlockKind::*;
        let text = concat!(
            "---\n",
            "title: x\n",
            "---\n",
            "# Title\n",
            "Intro line one\n",
            "line two.\n",
            "\n",
            "Setext\n",
            "------\n",
            "\n",
            "- tight\n",
            "- list\n",
            "\n",
            "1. loose\n",
            "\n",
            "   continued\n",
            "\n",
            "   ```\n",
            "   code\n",
            "\n",
            "   more\n",
            "   ```\n",
            "2. second\n",
            "\n",
            "| a | b |\n",
            "|---|---|\n",
            "| 1 | 2 |\n",
            "\n",
            "```rust\n",
            "fn x() {}\n",
            "\n",
            "fn y() {}\n",
            "```\n",
            "\n",
            "    indented\n",
            "\n",
            "    code\n",
            "\n",
            "> quote\n",
            "> more\n",
            "\n",
            "<!-- a\n",
            "comment -->\n",
            "\n",
            "***\n",
            "Last paragraph.\n",
        );
        let got: Vec<(BlockKind, usize, usize)> = blocks(text)
            .into_iter()
            .map(|b| (b.kind, b.lines.start, b.lines.end))
            .collect();
        assert_eq!(
            got,
            vec![
                (FrontMatter, 0, 3),
                (Heading(1), 3, 4),
                (Paragraph, 4, 6),
                (Heading(2), 7, 9),
                (List, 10, 12),
                (List, 13, 23),
                (Table, 24, 27),
                (Code, 28, 33),
                (Code, 34, 37),
                (Quote, 38, 40),
                (Html, 41, 43),
                (Rule, 44, 45),
                (Paragraph, 45, 46),
            ]
        );

        // Every Markdown file of the repository: each non-blank line in one block, in order.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        let mut dirs = vec![root.join("docs"), root.join("examples"), root.join("reqs")];
        files.push(root.join("README.md"));
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "md") {
                    files.push(p);
                }
            }
        }
        assert!(files.len() > 40, "{}", files.len());
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            let lines: Vec<&str> = text.lines().collect();
            let mut seen = vec![false; lines.len()];
            let mut last = 0;
            for b in blocks(&text) {
                assert!(
                    b.lines.start >= last && b.lines.start < b.lines.end,
                    "{f:?} {b:?}"
                );
                last = b.lines.end;
                for k in b.lines.clone() {
                    seen[k] = true;
                }
            }
            for (k, l) in lines.iter().enumerate() {
                assert!(
                    seen[k] || l.trim().is_empty(),
                    "{f:?}:{} in no block",
                    k + 1
                );
            }
        }
    }
}
