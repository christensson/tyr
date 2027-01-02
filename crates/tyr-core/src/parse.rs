//! Tolerant scanner for `<tyr-item>`, `<tyr-link>`, `<tyr-field>`, `<tyr-doc>`,
//! `<tyr-ref>`, `<tyr-list>`, `<tyr-query>` and `<tyr-table>` nodes.
//!
//! This is deliberately not an XML parser: item bodies are Markdown or source code and are
//! full of stray `<` characters. Only the tyr tags are recognised; everything else is text,
//! and a tag of tyr's form but not of its names is reported too (`parse/unknown.rs`).

mod unknown;

use std::ops::Range;

pub use unknown::UnknownTag;
pub(crate) use unknown::{
    may_hold_tags, swapped, tag_name_at, tags_as_text, unknown_in_text, written_otherwise,
};

use crate::diagnostic::Code;
use crate::formats::{Views, clean_block};
use crate::model::{TagStyle, WrittenStyle};

#[derive(Debug, Clone, PartialEq)]
pub struct RawLink {
    pub link_type: Option<String>,
    pub target: Option<String>,
    /// The id of the project the target is in, for a link into another project.
    pub project: Option<String>,
    /// The fingerprint of the target as last reviewed (`reviewed="v2:sha256:…"`).
    pub reviewed: Option<String>,
    /// The whole node, from `<tyr-link` to the end of its closing tag.
    pub span: Range<usize>,
    /// The opening tag.
    pub open: Range<usize>,
    /// Between the opening and the closing tag, for a paired tag: the link's text
    /// (ADR 0016).
    pub content: Option<Range<usize>>,
    /// That text, cleaned as a field's value is; `None` when self-closing or empty.
    pub text: Option<String>,
    /// The attributes tyr does not know, as [`RawItem::attrs`]: every edit keeps them.
    pub unknown: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawField {
    pub name: Option<String>,
    pub value: String,
    /// Written with a `value` attribute and with text, which is reported and not read.
    pub unread_text: bool,
    pub span: Range<usize>,
    /// The attributes tyr does not know, as [`RawItem::attrs`]: every edit keeps them.
    pub unknown: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RawItem {
    /// All attributes of the open tag, in order, entity-decoded.
    pub attrs: Vec<(String, String)>,
    pub open: Range<usize>,
    /// Between the open and close tag. Empty for a self-closing item.
    pub body: Range<usize>,
    /// `None` if the item is not terminated.
    pub close: Option<Range<usize>>,
    pub links: Vec<RawLink>,
    pub fields: Vec<RawField>,
    pub data: String,
}

impl RawItem {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    /// Whether the item is written with visible tags (its open tag is a `code span`).
    /// How the item's tags are written: in tag blocks, as code spans, plain, or mixed.
    /// `views` are the file's views (for its tag blocks).
    pub fn written_style(&self, text: &str, views: &Views) -> WrittenStyle {
        let mut style = None;
        for r in self.tags() {
            let s = span_style(text, views, &r);
            match style {
                None => style = Some(s),
                Some(prev) if prev != s => return WrittenStyle::Mixed,
                _ => {}
            }
        }
        style.unwrap_or(WrittenStyle::Hidden)
    }

    /// The tag spans of the item: open tag, fields, links and close tag, in file order.
    pub fn tag_spans(&self) -> Vec<Range<usize>> {
        let mut spans: Vec<Range<usize>> = self.tags().collect();
        spans.sort_by_key(|r| r.start);
        spans
    }

    /// [`Self::tag_spans`] in no particular order, for questions about all of them.
    pub(crate) fn tags(&self) -> impl Iterator<Item = Range<usize>> + '_ {
        std::iter::once(self.open.clone())
            .chain(self.fields.iter().map(|f| f.span.clone()))
            .chain(self.links.iter().map(|l| l.span.clone()))
            .chain(self.close.clone().filter(|c| !c.is_empty()))
    }

    /// Whether a tag of the item is in a Markdown blockquote ([`quoted`]). A `>` that starts
    /// a line as the end of a wrapped tag is none.
    pub fn in_quote(&self, text: &str) -> bool {
        self.tags().any(|r| {
            quoted(text, &r) && {
                let ls = text[..r.start].rfind('\n').map_or(0, |p| p + 1);
                let mark = ls + text[ls..].find('>').unwrap_or(0);
                !self.tags().any(|t| t.contains(&mark))
            }
        })
    }

    /// The item's tags in groups: tags with only whitespace between them belong together.
    pub fn tag_groups(&self, text: &str) -> Vec<Vec<Range<usize>>> {
        let mut groups: Vec<Vec<Range<usize>>> = Vec::new();
        for span in self.tag_spans() {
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

    /// Whether the item's tags can be rewritten in the style `want`: they can be moved
    /// ([`Self::movable`]), and for `fenced` each group of them can stand in a tag
    /// block ([`Self::block_keeps`]) or is in one.
    pub fn convertible(&self, text: &str, views: &Views, want: TagStyle) -> bool {
        self.movable(text)
            && (want != TagStyle::Fenced
                || self
                    .tag_groups(text)
                    .iter()
                    .all(|g| views.in_tag_block(g[0].start) || self.block_keeps(text, g[0].start)))
    }

    /// Whether a tag block for the group of tags starting at `at` is read, and leaves the
    /// opening tag's values as they are: a line within a value has to stand as far in as the
    /// block, whose lines are moved there.
    fn block_keeps(&self, text: &str, at: usize) -> bool {
        let Some(indent) = block_indent(text, at) else {
            return false;
        };
        let far = |l: &str| l.len() - l.trim_start_matches(' ').len() >= indent;
        indent == 0
            || self.open.start != at
            || attr_spans(text, self.open.clone()).is_none_or(|(attrs, _)| {
                (attrs.iter()).all(|a| text[a.span.clone()].split('\n').skip(1).all(far))
            })
    }

    /// Whether the item is terminated, each tag but the opening one (which may be wrapped)
    /// fits on one line, and no tag is in a Markdown blockquote, where tyr does not read
    /// fences.
    pub fn movable(&self, text: &str) -> bool {
        self.close.is_some()
            && self
                .tags()
                .all(|r| !quoted(text, &r) && (r == self.open || !text[r.clone()].contains('\n')))
    }
}

/// What is said of an item in a blockquote, after its name.
pub const IN_QUOTE: &str = "in a blockquote, where tyr does not read tag blocks: its title and text may be wrong, and edits of it are refused; take its lines out of the quote";

/// How one tag is written: in a tag block, as a code span, or plain.
pub fn span_style(text: &str, views: &Views, r: &Range<usize>) -> WrittenStyle {
    if views.in_tag_block(r.start) {
        WrittenStyle::Fenced
    } else if text[..r.start].ends_with('`') {
        WrittenStyle::Spans
    } else {
        WrittenStyle::Hidden
    }
}

/// Whether a tag block written for the tag at `at` would be read: it takes the indentation of
/// the tag's line, or behind a list marker that of its content, and Markdown reads a fence
/// after at most three spaces and no tab.
pub fn block_fits(text: &str, at: usize) -> bool {
    block_indent(text, at).is_some()
}

/// How far in a tag block written for the tag at `at` stands, where it would be read.
fn block_indent(text: &str, at: usize) -> Option<usize> {
    let ls = text[..at].rfind('\n').map_or(0, |p| p + 1);
    let before = text[ls..at]
        .trim_start_matches('\u{feff}')
        .trim_end_matches('`');
    let indent = match is_container_prefix(before) {
        true => before.len(),
        false => before.len() - before.trim_start_matches([' ', '\t']).len(),
    };
    (indent <= 3 && !before[..indent].contains('\t')).then_some(indent)
}

/// Whether `before` (the text before a tag on its line) is one Markdown list marker (`-`,
/// `*`, `+`, `1.`, `1)`). Blockquotes are not containers here: tyr does not read fences
/// inside them.
pub fn is_container_prefix(before: &str) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"^(?:[-*+]|\d[.)]) {1,2}$").expect("valid regex")
    });
    RE.is_match(before)
}

/// Whether the tag at `r` is in a Markdown blockquote, where tyr does not read fences.
fn quoted(text: &str, r: &Range<usize>) -> bool {
    let ls = text[..r.start].rfind('\n').map_or(0, |p| p + 1);
    text[ls..r.start].trim_start().starts_with('>')
}

/// A `<tyr-ref>`: a reference to an item, written in text (ADR 0015).
#[derive(Debug, Clone, PartialEq)]
pub struct RawRef {
    pub target: Option<String>,
    /// The id of the project the target is in, for a reference into another project.
    pub project: Option<String>,
    /// How the reference shows its target (`show="…"`), as written.
    pub show: Option<String>,
    /// The opening tag (the whole tag when self-closing).
    pub open: Range<usize>,
    /// Between the opening and closing tag; `None` when self-closing.
    pub content: Option<Range<usize>>,
    /// The whole node, from `<tyr-ref` to the end of its closing tag.
    pub span: Range<usize>,
    /// The index (in [`Parsed::items`]) of the item it is written in, if any.
    pub item: Option<usize>,
    /// The index (in [`Parsed::lists`]) of the list it is a child of, if any.
    pub list: Option<usize>,
}

/// A `<tyr-query>`: the items a CEL query finds, as rows of the list it is a child of.
#[derive(Debug, Clone, PartialEq)]
pub struct RawQuery {
    /// The attributes as written: `q`, `project`, `sort`, `limit`, `show`, ….
    pub attrs: Vec<(String, String)>,
    /// The opening tag (the whole tag when self-closing).
    pub open: Range<usize>,
    /// Between the opening and closing tag (the rows tyr writes); `None` when self-closing.
    pub content: Option<Range<usize>>,
    /// The whole node, from `<tyr-query` to the end of its closing tag.
    pub span: Range<usize>,
    /// The index (in [`Parsed::items`]) of the item it is written in, if any.
    pub item: Option<usize>,
    /// The index (in [`Parsed::lists`]) of the list it is a child of.
    pub list: usize,
}

impl RawList {
    /// The tag as messages name it.
    pub fn tag(&self) -> &'static str {
        if self.columns.is_some() {
            "<tyr-table>"
        } else {
            "<tyr-list>"
        }
    }

    /// For a table: its text, between its last child and its closing tag.
    pub fn rows(&self) -> Option<Range<usize>> {
        (self.columns.is_some() && self.close.start > self.children_end)
            .then_some(self.children_end..self.close.start)
    }
}

impl RawQuery {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// A `<tyr-list>`: items shown as blocks, from its `<tyr-ref>` and `<tyr-query>` children;
/// or a `<tyr-table>`, which shows them as the rows of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct RawList {
    /// The layout it shows its items by (`layout="…"`).
    pub layout: Option<String>,
    /// For a `<tyr-table>`: its `columns` attribute, as written (`""` when it has none).
    pub columns: Option<String>,
    /// Where its children end: after the last `<tyr-ref>` or `<tyr-query>` in it, else
    /// after its opening tag. A table's text (the rows tyr writes) follows.
    pub children_end: usize,
    pub open: Range<usize>,
    /// The closing tag; empty at the end of the opening one when self-closing.
    pub close: Range<usize>,
    /// The index (in [`Parsed::items`]) of the item it is written in, if any.
    pub item: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ParseIssue {
    pub offset: usize,
    pub code: Code,
    pub message: String,
}

/// A `<tyr-doc …/>` tag: settings for the document it is written in.
#[derive(Debug, Clone, PartialEq)]
pub struct RawDoc {
    /// The layout of the document view it names (`tyr-layout="…"`).
    pub layout: Option<String>,
    /// Its attributes as written, in order: `id`, `tyr-layout` and the document's fields.
    pub attrs: Vec<(String, String)>,
    pub span: Range<usize>,
}

impl RawDoc {
    /// Whether the tag can be rewritten in the style `want`: on one line, not in a
    /// blockquote, and for `fenced` where a tag block is read ([`block_fits`]).
    pub fn convertible(&self, text: &str, want: TagStyle) -> bool {
        !quoted(text, &self.span)
            && !text[self.span.clone()].contains('\n')
            && (want != TagStyle::Fenced || block_fits(text, self.span.start))
    }

    /// How it is written: in a tag block, as a code span, or plain.
    pub fn written_style(&self, text: &str, views: &Views) -> WrittenStyle {
        span_style(text, views, &self.span)
    }
}

#[derive(Debug, Default)]
pub struct Parsed {
    pub items: Vec<RawItem>,
    /// Every `<tyr-ref>`, in file order, inside items or not.
    pub refs: Vec<RawRef>,
    pub lists: Vec<RawList>,
    /// Every `<tyr-query>`, in file order; each is a child of a list.
    pub queries: Vec<RawQuery>,
    /// The document's `<tyr-doc>` tag; only the first one counts.
    pub doc: Option<RawDoc>,
    /// The tags of a `tyr-` name tyr does not know, in file order.
    pub unknown: Vec<UnknownTag>,
    pub issues: Vec<ParseIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum TagName {
    Item,
    Link,
    Field,
    Doc,
    Ref,
    List,
    Query,
    Table,
}

/// An event of a run, in the files `tyr events` reads (`events.rs`).
pub(crate) const EVENT: &str = "tyr-event";
/// What the events of a run have in common.
pub(crate) const EVENT_SOURCE: &str = "tyr-event-source";

/// The names of tyr's tags, every one. The two of events mean nothing in a scanned file,
/// which may hold them as an example: they are passed over there.
const TAGS: [(&str, Option<TagName>); 10] = [
    ("tyr-item", Some(TagName::Item)),
    ("tyr-link", Some(TagName::Link)),
    ("tyr-field", Some(TagName::Field)),
    ("tyr-doc", Some(TagName::Doc)),
    ("tyr-ref", Some(TagName::Ref)),
    ("tyr-list", Some(TagName::List)),
    ("tyr-query", Some(TagName::Query)),
    ("tyr-table", Some(TagName::Table)),
    (EVENT, None),
    (EVENT_SOURCE, None),
];

/// What may follow a tag's name.
fn ends_name(c: char) -> bool {
    c.is_ascii_whitespace() || c == '>' || c == '/'
}

#[derive(Debug)]
struct Tag {
    name: TagName,
    closing: bool,
    self_closing: bool,
    attrs: Vec<(String, String)>,
    span: Range<usize>,
}

/// The attributes a tag takes, for the tags whose attributes are fixed: an item's are its
/// fields (checked against the model), a query's are checked with its value
/// (`refs::QUERY_ATTRIBUTES`), and `<tyr-doc>` reports its own.
fn known_attributes(name: TagName) -> Option<(&'static str, &'static [&'static str])> {
    Some(match name {
        TagName::Link => ("<tyr-link>", &["type", "target", "project", "reviewed"]),
        TagName::Field => ("<tyr-field>", &["name", "value"]),
        TagName::Ref => ("<tyr-ref>", &["target", "project", "show"]),
        TagName::List => ("<tyr-list>", &["layout"]),
        TagName::Table => ("<tyr-table>", &["layout", "columns"]),
        TagName::Item | TagName::Doc | TagName::Query => return None,
    })
}

/// Find the next tyr tag at or after `from`. Malformed and unknown tags are kept in `out`
/// and skipped.
fn next_tag(s: &str, from: usize, out: &mut Parsed) -> Option<Tag> {
    let b = s.as_bytes();
    let mut i = from;
    while let Some(p) = s[i..].find('<') {
        let start = i + p;
        #[cfg(test)]
        crate::growth::step_by(p + 1);
        let (closing, name_at) = if b.get(start + 1) == Some(&b'/') {
            (true, start + 2)
        } else {
            (false, start + 1)
        };
        let rest = &s[name_at..];
        if !unknown::begins_as_tyrs(rest) {
            i = start + 1;
            continue;
        }
        // The whole name: `<tyr-items>` is not `<tyr-item>`.
        let len = rest.find(|c| ends_name(c) || c == '<');
        let after = name_at + len.unwrap_or(rest.len());
        let known = TAGS.iter().find(|(n, _)| *n == &s[name_at..after]);
        let Some((_, Some(name))) = known.filter(|_| b.get(after) != Some(&b'<')) else {
            out.unknown.extend(unknown::unknown_at(s, start));
            i = after;
            continue;
        };
        match parse_tag_rest(s, after, closing) {
            Ok((attrs, self_closing, end)) => {
                return Some(Tag {
                    name: *name,
                    closing,
                    self_closing,
                    attrs,
                    span: start..end,
                });
            }
            Err(msg) => {
                out.issues.push(ParseIssue {
                    offset: start,
                    code: Code::MalformedTag,
                    message: msg,
                });
                i = after;
            }
        }
    }
    None
}

/// An item's opening or closing tag, found by itself, for a text that does not parse as a
/// whole ([`item_tags`]).
pub(crate) struct ItemTag {
    pub closing: bool,
    pub self_closing: bool,
    /// The id it gives, in its canonical form.
    pub id: Option<String>,
    pub span: Range<usize>,
}

/// The well-formed tags of items in the scan view `s`, in order, whatever stands between
/// them.
pub(crate) fn item_tags(s: &str) -> Vec<ItemTag> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(t) = next_tag(s, at, &mut Parsed::default()) {
        at = t.span.end;
        if t.name == TagName::Item {
            let id = t.attrs.into_iter().find(|(n, _)| n == "id");
            out.push(ItemTag {
                closing: t.closing,
                self_closing: t.self_closing,
                id: id.map(|(_, v)| crate::scan::canonical_id(&v)),
                span: t.span,
            });
        }
    }
    out
}

type Attrs = Vec<(String, String)>;

/// Parse attributes up to `>` or `/>`. Returns (attrs, self_closing, end offset).
fn parse_tag_rest(s: &str, i: usize, closing: bool) -> Result<(Attrs, bool, usize), String> {
    let (attrs, self_closing, end) = parse_attrs(s, i, closing)?;
    Ok((
        attrs.into_iter().map(|a| (a.name, a.value)).collect(),
        self_closing,
        end,
    ))
}

/// One attribute of a tag, with where it is written.
#[derive(Debug, Clone, PartialEq)]
pub struct AttrSpan {
    pub name: String,
    pub value: String,
    /// `name="value"` as written, from the name to the closing quote.
    pub span: Range<usize>,
}

impl RawItem {
    /// The id as written; one of nothing but blanks is none.
    pub fn written_id(&self) -> Option<&str> {
        self.attr("id").filter(|id| !id.trim().is_empty())
    }
}

/// The attributes of the opening tag at `open` in `scan` (a scan view, or plain text), with
/// their source ranges, and where its final `>` or `/>` starts. `None` if it does not parse.
pub fn attr_spans(scan: &str, open: Range<usize>) -> Option<(Vec<AttrSpan>, usize)> {
    let tag = &scan[open.clone()];
    let name_end = tag.find(|c: char| c.is_ascii_whitespace() || c == '>' || c == '/')?;
    let (attrs, self_closing, end) = parse_attrs(scan, open.start + name_end, false).ok()?;
    (end == open.end).then_some((attrs, end - if self_closing { 2 } else { 1 }))
}

/// Where the opening tag of tyr's that starts at `at` (its `<`) of `s` ends; `None` where
/// none starts, `Some(None)` where it does not parse.
pub(crate) fn known_tag_end(s: &str, at: usize) -> Option<Option<usize>> {
    let rest = s[at + 1..].strip_prefix("tyr-")?;
    // A code span right behind the name ends it once it is masked. At a `<` it ends too, and
    // is no tag's: the search does not read on past the next one.
    let len = rest.find(|c| ends_name(c) || matches!(c, '`' | '<'));
    #[cfg(test)]
    crate::growth::step_by(len.unwrap_or(rest.len()));
    let len = len.filter(|&n| !rest[n..].starts_with('<'))?;
    let after = at + 1 + "tyr-".len() + len;
    let name = &s[at + 1..after];
    TAGS.iter().find(|(n, t)| *n == name && t.is_some())?;
    Some(parse_attrs(s, after, false).ok().map(|(_, _, end)| end))
}

/// Why the tag at `span`, which parses only with its code spans masked, is not read.
fn cut_by_code(views: &Views, span: &Range<usize>) -> String {
    let (attrs, _) = attr_spans(&views.scan, span.clone()).unwrap_or_default();
    let held = attrs.iter().find_map(|a| {
        let written = &views.data[a.span.clone()];
        let quote = written.chars().next_back()?;
        // One closes the value, one opens it.
        (written.matches(quote).count() > 2).then_some((a, quote))
    });
    match held {
        Some((a, quote)) => format!(
            "the value of attribute '{}' holds a {quote} between backticks, which ends it: write it \
             {} there",
            a.name,
            if quote == '"' { "&quot;" } else { "&apos;" }
        ),
        None => "code between backticks stands in the tag, outside the quotes of a value".into(),
    }
}

pub(crate) fn parse_attrs(
    s: &str,
    mut i: usize,
    closing: bool,
) -> Result<(Vec<AttrSpan>, bool, usize), String> {
    let b = s.as_bytes();
    let mut attrs: Vec<AttrSpan> = Vec::new();
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        match b.get(i) {
            None => return Err("tag is not closed with '>'".into()),
            Some(b'>') => return Ok((attrs, false, i + 1)),
            Some(b'/') if !closing && b.get(i + 1) == Some(&b'>') => {
                return Ok((attrs, true, i + 2));
            }
            Some(_) if closing => return Err("a closing tag cannot have attributes".into()),
            Some(c) if c.is_ascii_alphabetic() || *c == b'_' => {
                let start = i;
                while i < b.len()
                    && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'_' | b'-' | b'.' | b':'))
                {
                    i += 1;
                }
                let name = s[start..i].to_string();
                while i < b.len() && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                if b.get(i) != Some(&b'=') {
                    return Err(format!(
                        "attribute '{name}' has no value (expected {name}=\"...\")"
                    ));
                }
                i += 1;
                while i < b.len() && b[i].is_ascii_whitespace() {
                    i += 1;
                }
                let q = match b.get(i) {
                    Some(q @ (b'"' | b'\'')) => *q,
                    _ => return Err(format!("the value of attribute '{name}' must be quoted")),
                };
                let vstart = i + 1;
                let vend = s[vstart..].find(q as char);
                #[cfg(test)]
                crate::growth::step_by(vend.unwrap_or(s.len() - vstart));
                let vend = vend
                    .map(|p| vstart + p)
                    .ok_or_else(|| format!("the value of attribute '{name}' is not terminated"))?;
                if attrs.iter().any(|a| a.name == name) {
                    return Err(format!("attribute '{name}' is given twice"));
                }
                attrs.push(AttrSpan {
                    name,
                    value: decode_entities(&s[vstart..vend]),
                    span: start..vend + 1,
                });
                i = vend + 1;
            }
            Some(_) => {
                let ch = s[i..].chars().next().unwrap_or('?');
                return Err(format!("unexpected '{ch}' in tag"));
            }
        }
    }
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

pub fn escape_attr(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn parse(views: &Views) -> Parsed {
    let s = views.scan.as_str();
    let mut out = Parsed::default();
    let mut cur: Option<RawItem> = None;
    // The open `<tyr-list>`; pushed to `out.lists` when it closes.
    let mut list: Option<RawList> = None;
    let mut pos = 0;

    let issue = |out: &mut Parsed, offset, code, message: String| {
        out.issues.push(ParseIssue {
            offset,
            code,
            message,
        })
    };

    while let Some(tag) = next_tag(s, pos, &mut out) {
        pos = tag.span.end;
        // Read as it is, a value would lack what stands between the backticks.
        if !tag.closing && views.cut.binary_search(&tag.span.start).is_ok() {
            let why = cut_by_code(views, &tag.span);
            issue(&mut out, tag.span.start, Code::MalformedTag, why);
            continue;
        }
        if !tag.closing
            && let Some((name, known)) = known_attributes(tag.name)
        {
            for (k, _) in &tag.attrs {
                if !known.contains(&k.as_str()) {
                    issue(
                        &mut out,
                        tag.span.start,
                        Code::UnknownAttribute,
                        format!(
                            "{name} has no attribute '{k}', so it is ignored (it takes {}){}",
                            known.join(", "),
                            crate::diagnostic::suggestion(k, known)
                        ),
                    );
                }
            }
        }
        match (tag.name, tag.closing) {
            (TagName::Item, false) => {
                if list.is_some() && cur.is_none() {
                    issue(
                        &mut out,
                        tag.span.start,
                        Code::MisplacedRef,
                        "<tyr-item> inside a <tyr-list>; is the list missing </tyr-list>?".into(),
                    );
                }
                if cur.is_some() {
                    let what = tag
                        .attrs
                        .iter()
                        .find(|(k, _)| k == "id")
                        .map(|(_, v)| {
                            format!(
                                " (item {} is read as part of it, so it is missing)",
                                crate::scan::short_id(v)
                            )
                        })
                        .unwrap_or_default();
                    issue(
                        &mut out,
                        tag.span.start,
                        Code::NestedItem,
                        format!(
                            "<tyr-item> inside another item{what}; is the previous item \
                             missing </tyr-item>?"
                        ),
                    );
                    continue;
                }
                let item = RawItem {
                    attrs: tag.attrs,
                    open: tag.span.clone(),
                    body: tag.span.end..tag.span.end,
                    close: None,
                    links: Vec::new(),
                    fields: Vec::new(),
                    data: String::new(),
                };
                if tag.self_closing {
                    let mut item = item;
                    item.close = Some(tag.span.end..tag.span.end);
                    out.items.push(item);
                } else {
                    cur = Some(item);
                }
            }
            (TagName::Item, true) => match cur.take() {
                Some(mut it) => {
                    if list.as_ref().is_some_and(|l| l.item.is_some()) {
                        let l = list.take().expect("checked");
                        unterminated_list(&mut out, &l);
                    }
                    it.body = it.open.end..tag.span.start;
                    it.close = Some(tag.span.clone());
                    finish(&mut it, views);
                    out.items.push(it);
                }
                None => issue(
                    &mut out,
                    tag.span.start,
                    Code::StrayClose,
                    "</tyr-item> without a matching <tyr-item>".into(),
                ),
            },
            (TagName::Link | TagName::Field, false) => {
                // Find the end of the node: itself if self-closing, else its closing tag.
                let (end, inner) = if tag.self_closing {
                    (tag.span.end, None)
                } else {
                    let close = if tag.name == TagName::Link {
                        "</tyr-link>"
                    } else {
                        "</tyr-field>"
                    };
                    // The closing tag must come before the item ends.
                    let limit = s[tag.span.end..]
                        .find("</tyr-item>")
                        .map(|p| tag.span.end + p)
                        .unwrap_or(s.len());
                    #[cfg(test)]
                    crate::growth::step_by(limit - tag.span.end);
                    match s[tag.span.end..limit].find(close) {
                        Some(p) => {
                            let cstart = tag.span.end + p;
                            (cstart + close.len(), Some(tag.span.end..cstart))
                        }
                        None => {
                            issue(
                                &mut out,
                                tag.span.start,
                                Code::UnterminatedNode,
                                format!(
                                    "{} has no {close}; write it self-closing (ending in '/>') or close it",
                                    if tag.name == TagName::Link {
                                        "<tyr-link>"
                                    } else {
                                        "<tyr-field>"
                                    }
                                ),
                            );
                            continue;
                        }
                    }
                };
                pos = end;
                if let Some(inner) = &inner {
                    unknown::unknown_in(s, inner.clone(), &mut out.unknown);
                }
                // A reference in the node's body is read as its text: say so.
                if let Some(inner) = &inner
                    && let Some(at) = s[inner.clone()].find("<tyr-ref")
                {
                    issue(
                        &mut out,
                        inner.start + at,
                        Code::MisplacedRef,
                        format!(
                            "<tyr-ref> inside a {}; it is read as plain text there: move it into the item's text",
                            if tag.name == TagName::Link {
                                "<tyr-link>"
                            } else {
                                "<tyr-field>"
                            }
                        ),
                    );
                }
                let Some(it) = cur.as_mut() else {
                    issue(
                        &mut out,
                        tag.span.start,
                        Code::OutsideItem,
                        format!(
                            "{} outside of a <tyr-item>",
                            if tag.name == TagName::Link {
                                "<tyr-link>"
                            } else {
                                "<tyr-field>"
                            }
                        ),
                    );
                    continue;
                };
                // Each attribute is asked for once: its value is taken, not copied.
                let mut attrs = tag.attrs;
                let known = known_attributes(tag.name).map_or(&[][..], |(_, known)| known);
                let unknown = attrs
                    .extract_if(.., |(k, _)| !known.contains(&k.as_str()))
                    .collect();
                let mut get = |k: &str| {
                    attrs
                        .iter_mut()
                        .find(|(n, _)| n == k)
                        .map(|(_, v)| std::mem::take(v))
                };
                if tag.name == TagName::Link {
                    let text = inner
                        .clone()
                        .map(|r| clean_block(&views.data[r]))
                        .filter(|t| !t.is_empty());
                    it.links.push(RawLink {
                        link_type: get("type"),
                        target: get("target"),
                        project: get("project"),
                        reviewed: get("reviewed"),
                        span: tag.span.start..end,
                        open: tag.span.clone(),
                        content: inner,
                        text,
                        unknown,
                    });
                } else {
                    let mut unread_text = false;
                    let value = match (get("value"), inner) {
                        (Some(v), None) => v,
                        (Some(v), Some(r)) => {
                            if !clean_block(&views.data[r]).is_empty() {
                                unread_text = true;
                                issue(
                                    &mut out,
                                    tag.span.start,
                                    Code::MalformedTag,
                                    "<tyr-field> has both a value attribute and text".into(),
                                );
                            }
                            v
                        }
                        (None, Some(r)) => clean_block(&views.data[r]),
                        (None, None) => String::new(),
                    };
                    it.fields.push(RawField {
                        name: get("name"),
                        value,
                        unread_text,
                        span: tag.span.start..end,
                        unknown,
                    });
                }
            }
            (TagName::Doc, false) => {
                let misplaced = |msg: String| ParseIssue {
                    offset: tag.span.start,
                    code: Code::MisplacedDocTag,
                    message: msg,
                };
                if cur.is_some() {
                    out.issues.push(misplaced(
                        "<tyr-doc> inside an item; it belongs to the document, outside every item"
                            .into(),
                    ));
                } else if out.doc.is_some() {
                    out.issues.push(misplaced(
                        "a second <tyr-doc> in this document; keep one".into(),
                    ));
                } else if !tag.self_closing {
                    out.issues.push(misplaced(
                        "<tyr-doc> is written self-closing: <tyr-doc tyr-layout=\"…\"/>".into(),
                    ));
                } else {
                    out.doc = Some(RawDoc {
                        layout: tag
                            .attrs
                            .iter()
                            .find(|(k, _)| k == "tyr-layout")
                            .map(|(_, v)| v.clone()),
                        attrs: tag.attrs,
                        span: tag.span.clone(),
                    });
                }
            }
            (TagName::Ref, false) => {
                let (end, content) = if tag.self_closing {
                    (tag.span.end, None)
                } else {
                    // The closing tag must come before any other tyr tag.
                    let rest = &s[tag.span.end..];
                    let close = rest.find("</tyr-ref>");
                    let other = [rest.find("<tyr-"), rest.find("</tyr-")]
                        .into_iter()
                        .flatten()
                        .min();
                    match close {
                        Some(p) if other.is_none_or(|o| o >= p) => {
                            let cstart = tag.span.end + p;
                            (cstart + "</tyr-ref>".len(), Some(tag.span.end..cstart))
                        }
                        _ => {
                            issue(
                                &mut out,
                                tag.span.start,
                                Code::UnterminatedNode,
                                "<tyr-ref> has no </tyr-ref>; write it self-closing (ending in '/>') or close it"
                                    .into(),
                            );
                            continue;
                        }
                    }
                };
                pos = end;
                let get = |k: &str| {
                    tag.attrs
                        .iter()
                        .find(|(n, _)| n == k)
                        .map(|(_, v)| v.clone())
                };
                if let Some(l) = list.as_mut() {
                    l.children_end = end;
                }
                out.refs.push(RawRef {
                    target: get("target"),
                    project: get("project"),
                    show: get("show"),
                    open: tag.span.clone(),
                    content,
                    span: tag.span.start..end,
                    item: cur.is_some().then_some(out.items.len()),
                    list: list.is_some().then_some(out.lists.len()),
                });
            }
            (TagName::Ref, true) => issue(
                &mut out,
                tag.span.start,
                Code::StrayClose,
                "</tyr-ref> without a matching <tyr-ref>".into(),
            ),
            (TagName::Query, false) => {
                let (end, content) = if tag.self_closing {
                    (tag.span.end, None)
                } else {
                    // The closing tag must come before any other tyr tag.
                    let rest = &s[tag.span.end..];
                    let close = rest.find("</tyr-query>");
                    let other = [rest.find("<tyr-"), rest.find("</tyr-")]
                        .into_iter()
                        .flatten()
                        .min();
                    match close {
                        Some(p) if other.is_none_or(|o| o >= p) => {
                            let cstart = tag.span.end + p;
                            (cstart + "</tyr-query>".len(), Some(tag.span.end..cstart))
                        }
                        _ => {
                            issue(
                                &mut out,
                                tag.span.start,
                                Code::UnterminatedNode,
                                "<tyr-query> has no </tyr-query>; write it self-closing (ending in '/>') or close it"
                                    .into(),
                            );
                            continue;
                        }
                    }
                };
                pos = end;
                let Some(l) = list.as_mut() else {
                    issue(
                        &mut out,
                        tag.span.start,
                        Code::MisplacedRef,
                        "<tyr-query> outside a <tyr-list> or <tyr-table>; put it in one, where its items are listed"
                            .into(),
                    );
                    continue;
                };
                l.children_end = end;
                out.queries.push(RawQuery {
                    attrs: tag.attrs,
                    open: tag.span.clone(),
                    content,
                    span: tag.span.start..end,
                    item: cur.is_some().then_some(out.items.len()),
                    list: out.lists.len(),
                });
            }
            (TagName::Query, true) => issue(
                &mut out,
                tag.span.start,
                Code::StrayClose,
                "</tyr-query> without a matching <tyr-query>".into(),
            ),
            (TagName::List | TagName::Table, false) => {
                let name = if tag.name == TagName::Table {
                    "<tyr-table>"
                } else {
                    "<tyr-list>"
                };
                if let Some(open) = &list {
                    issue(
                        &mut out,
                        tag.span.start,
                        Code::MisplacedRef,
                        format!(
                            "{name} inside a {}; is it missing </{}?",
                            open.tag(),
                            &open.tag()[1..]
                        ),
                    );
                    continue;
                }
                let get = |k: &str| {
                    tag.attrs
                        .iter()
                        .find(|(n, _)| n == k)
                        .map(|(_, v)| v.clone())
                };
                let l = RawList {
                    layout: get("layout"),
                    columns: (tag.name == TagName::Table)
                        .then(|| get("columns").unwrap_or_default()),
                    children_end: tag.span.end,
                    open: tag.span.clone(),
                    close: tag.span.end..tag.span.end,
                    item: cur.is_some().then_some(out.items.len()),
                };
                if tag.self_closing {
                    out.lists.push(l);
                } else {
                    list = Some(l);
                }
            }
            (TagName::List | TagName::Table, true) => {
                let table = tag.name == TagName::Table;
                match list.take() {
                    Some(mut l) if l.columns.is_some() == table => {
                        l.close = tag.span.clone();
                        out.lists.push(l);
                    }
                    other => {
                        list = other;
                        issue(
                            &mut out,
                            tag.span.start,
                            Code::StrayClose,
                            if table {
                                "</tyr-table> without a matching <tyr-table>".into()
                            } else {
                                "</tyr-list> without a matching <tyr-list>".into()
                            },
                        );
                    }
                }
            }
            (TagName::Doc, true) => issue(
                &mut out,
                tag.span.start,
                Code::MisplacedDocTag,
                "</tyr-doc>: <tyr-doc> is written self-closing, with no closing tag".into(),
            ),
            (TagName::Link | TagName::Field, true) => issue(
                &mut out,
                tag.span.start,
                Code::StrayClose,
                "closing tag without a matching opening tag".into(),
            ),
        }
    }
    if let Some(l) = list.take() {
        unterminated_list(&mut out, &l);
    }
    if let Some(mut it) = cur {
        issue(
            &mut out,
            it.open.start,
            Code::UnterminatedItem,
            "<tyr-item> is not closed with </tyr-item>".into(),
        );
        it.body = it.open.end..s.len();
        finish(&mut it, views);
        out.items.push(it);
    }
    unknown::report(&mut out, s);
    out
}

/// Report a `<tyr-list>` that is not closed, and free its references.
fn unterminated_list(out: &mut Parsed, l: &RawList) {
    let k = out.lists.len();
    for r in out.refs.iter_mut().filter(|r| r.list == Some(k)) {
        r.list = None;
    }
    out.queries.retain(|q| q.list != k);
    out.issues.push(ParseIssue {
        offset: l.open.start,
        code: Code::UnterminatedNode,
        message: if l.item.is_some() {
            format!(
                "{} is not closed with </{} before its item ends",
                l.tag(),
                &l.tag()[1..]
            )
        } else {
            format!("{} is not closed with </{}", l.tag(), &l.tag()[1..])
        },
    });
}

/// Compute `data`: the body with link and field nodes removed.
fn finish(it: &mut RawItem, views: &Views) {
    let mut cuts: Vec<Range<usize>> = it
        .links
        .iter()
        .map(|l| l.span.clone())
        .chain(it.fields.iter().map(|f| f.span.clone()))
        .collect();
    cuts.sort_by_key(|r| r.start);
    let mut text = String::with_capacity(it.body.len());
    let mut at = it.body.start;
    for c in cuts {
        if c.start > at {
            text.push_str(&views.data[at..c.start]);
        }
        at = at.max(c.end);
    }
    if at < it.body.end {
        text.push_str(&views.data[at..it.body.end]);
    }
    it.data = clean_block(&text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::views;

    fn p(format: &str, t: &str) -> Parsed {
        parse(&views(format, t))
    }

    /// <tyr-item id="9af3b3df-937c-48d5-95c7-97d3b4b3fe1f" type="unittest">
    /// A Markdown item yields its attributes, fields, links, data and title.
    /// <tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"></tyr-link>
    /// </tyr-item>
    #[test]
    fn markdown_item_with_links_and_fields() {
        let t = r#"# Doc

<tyr-item id="a1" type="req" asil="B">

### Title here

Some text with <b>html</b> and a < b.
<tyr-field name="key">REQ-A-1</tyr-field>
<tyr-field name="x" value="1"/>
<tyr-link type="refines" target="b2"/>
<tyr-link type="relates" target="c3">
- relates to c3
</tyr-link>

</tyr-item>
"#;
        let r = p("markdown", t);
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        assert_eq!(r.items.len(), 1);
        let it = &r.items[0];
        assert_eq!(it.attr("asil"), Some("B"));
        assert_eq!(it.links.len(), 2);
        assert_eq!(it.links[1].target.as_deref(), Some("c3"));
        assert_eq!(it.fields[0].value, "REQ-A-1");
        assert_eq!(it.fields[1].value, "1");
        assert_eq!(
            it.data,
            "### Title here\n\nSome text with <b>html</b> and a < b."
        );
    }

    /// <tyr-item id="6d74ff7b-3afe-4632-ac6a-08a5d98501a4" type="unittest">
    /// An item spread over comment lines parses with markers stripped.
    /// <tyr-link type="verifies" target="7335ed05-2433-4fea-b261-212490165526"></tyr-link>
    /// <tyr-link type="verifies" target="9ef9e776-4cc3-4b73-87d0-95c702affe5d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_item_in_comments() {
        let t = "class X {\n    // <tyr-item id=\"t1\" type=\"test\">\n    // Checks\n    //   the thing\n    // <tyr-link type=\"verifies\"\n    //   target=\"r1\" />\n    // </tyr-item>\n    void f() { if (a < b) {} }\n};\n";
        let r = p("cpp", t);
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        let it = &r.items[0];
        assert_eq!(it.data, "Checks\n  the thing");
        assert_eq!(it.links[0].target.as_deref(), Some("r1"));
    }

    /// <tyr-item id="308ecffc-15f9-4438-a032-827776e478cd" type="unittest">
    /// Generics, HTML and comparisons are left as text.
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn java_generics_and_lookalikes() {
        let t = "List<String> a; a <tyr-> b\n<tyr-item id=\"1\" type=\"t\">\nMap<K, List<V>>\n</tyr-item>\n";
        let r = p("markdown", t);
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        assert_eq!(r.items[0].data, "Map<K, List<V>>");
    }

    /// <tyr-item id="efbed807-ed50-4d91-b53b-53b18deb31ac" type="unittest">
    /// Every tag name tyr knows is read: by the scan, or in events files, never by both.
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_tag_name_is_read_somewhere() {
        for (name, tag) in TAGS {
            let text = format!("<{name} target=\"a\"/>");
            let found = next_tag(&text, 0, &mut Parsed::default()).map(|t| t.name);
            assert_eq!(found, tag, "{name}");
            let read = crate::events::read(&text, false);
            let event = !read.events.is_empty() || !read.sources.is_empty();
            assert_eq!(event, tag.is_none(), "{name}");
        }
    }

    /// What `check` says of the unknown tags of `t`: their messages.
    fn unknown(format: &str, t: &str) -> Vec<String> {
        (p(format, t).issues.into_iter())
            .filter(|i| i.code == Code::UnknownTag)
            .map(|i| format!("{}: {}", i.offset, i.message))
            .collect()
    }

    /// <tyr-item id="0da58d55-b4cf-4d42-8fb7-96c65425d7b5" type="unittest">
    /// A tag whose name starts with `tyr-` and is none of tyr's is reported, at its place, and read
    /// as text: misspelt with the name it was meant to be, else as written for a newer tyr.
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unknown_tags_are_reported_and_read_as_text() {
        let item = |body: &str| format!("<tyr-item id=\"1\" type=\"t\">\nA. {body}\n</tyr-item>\n");
        let newer = "is no tag this tyr knows";
        for (tag, said) in [
            (
                "<tyr-lnik type=\"a\" target=\"b\"/>",
                "did you mean `<tyr-link>`?",
            ),
            (
                "<tyr-feild name=\"a\">b</tyr-feild>",
                "did you mean `<tyr-field>`?",
            ),
            (
                "<tyr-Field name=\"a\" value=\"b\"/>",
                "did you mean `<tyr-field>`?",
            ),
            ("<tyr-itme>x</tyr-itme>", "did you mean `<tyr-item>`?"),
            ("</tyr-itme>", "did you mean `</tyr-item>`?"),
            ("<tyr-items>", "did you mean `<tyr-item>`?"),
            ("<tyr-itemx a=b>", "did you mean `<tyr-item>`?"),
            (
                "<tyr_link type=\"a\" target=\"b\"/>",
                "did you mean `<tyr-link>`?",
            ),
            ("<tyr-events/>", "did you mean `<tyr-event>`?"),
            ("<tyr-1item/>", "did you mean `<tyr-item>`?"),
            ("<tyr--item/>", "did you mean `<tyr-item>`?"),
            ("<tyr-title/>", newer),
            ("<tyr-time/>", newer),
            ("<tyr-comment>x</tyr-comment>", newer),
            ("<tyr-test/>", newer),
            ("<tyr-field2x9/>", newer),
            ("\\<tyr-note>", "in backticks within a line"),
            ("<!-- <tyr-note> -->", newer),
            ("<tyr-note\n", newer),
            (
                "<tyr-link\u{a0}type=\"a\" target=\"b\"/>",
                "may follow the name",
            ),
        ] {
            let t = item(tag);
            let r = p("markdown", &t);
            assert_eq!(r.items.len(), 1, "{tag}");
            assert!(r.items[0].links.is_empty() && r.items[0].fields.is_empty());
            assert_eq!(r.items[0].data, format!("A. {}", tag.trim_end()), "{tag}");
            let found = unknown("markdown", &t);
            assert_eq!(
                (found.len(), r.issues.len()),
                (1, 1),
                "{tag}: {:?}",
                r.issues
            );
            let at = t.find(tag.trim_start_matches(['\\', '!', '-'])).unwrap();
            let at = at + t[at..].find("<tyr").or(t[at..].find("</tyr")).unwrap();
            assert!(
                found[0].starts_with(&format!("{at}: `<")),
                "{tag}: {found:?}"
            );
            assert!(found[0].contains(said), "{tag}: {found:?}");
        }
        // Two tags are two findings, also of one name; what is in a field's or a link's text
        // is read by no one else.
        for (t, n) in [
            (
                "<tyr-comment>a</tyr-comment> <tyr-comment>b</tyr-comment>",
                2,
            ),
            ("<tyr-comment/>\n<tyr-comment/>\n</tyr-comment>", 3),
            ("<tyr-comment><tyr-comment>a</tyr-comment></tyr-comment>", 2),
            ("<tyr-field name=\"a\">b <tyr-lnik/> c</tyr-field>", 1),
            (
                "<tyr-link type=\"a\" target=\"b\">b <tyr-note> c</tyr-link>",
                1,
            ),
        ] {
            assert_eq!(unknown("markdown", &item(t)).len(), n, "{t}");
        }
    }

    /// <tyr-item id="44933250-5280-42b7-8c85-6ba1f96adaf8" type="unittest">
    /// A tag of tyr's in capitals or mixed letters is reported with the right spelling and
    /// read as text, each tag that a scanned file holds, alone in backticks and directly
    /// after a word too; a pair is one finding. What only looks like one is text.
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tags_in_capitals_are_reported() {
        for (name, tag) in TAGS {
            let upper = name.to_uppercase();
            let mixed = name.replacen("tyr-", "Tyr-", 1);
            for written in [&upper, &mixed] {
                let found = unknown("markdown", &format!("A word<{written} id=\"1\"/>\n"));
                let said = format!(
                    "6: `<{written}>` is no tag tyr knows: it is read as text; did you mean `<{name}>`?"
                );
                // Those of events files mean nothing in a scanned one.
                let want: Vec<String> = tag.map(|_| said).into_iter().collect();
                assert_eq!(found, want);
            }
        }
        for (t, n) in [
            ("<TYR-ITEM id=\"1\" type=\"t\">\nA\n</TYR-ITEM>", 1),
            ("<TYR-ITEM id=\"1\" type=\"t\">\nA\n</tyr-item>", 1),
            ("<tyr-item id=\"1\" type=\"t\">\nA\n</Tyr-Item>", 1),
            ("</TYR-ITEM>", 1),
            ("<TYR-LINK\n  type=\"a\"/>", 1),
            ("<TYR-ITEM", 1),
            ("`<TYR-LINK type=\"a\"/>`", 1),
            ("```xml tyr\n<TYR-LINK type=\"a\"/>\n```", 1),
            ("<TYR_ITEM type=\"t\">", 1),
            ("<Tyr_Item type = 't'>", 1),
            // An example, a placeholder, an address, a program's own name.
            ("See `<TYR-ITEM id=\"1\">` here.", 0),
            ("```xml\n<TYR-ITEM type=\"t\">\n</TYR-ITEM>\n```", 0),
            ("&lt;TYR-ITEM>", 0),
            (
                "<TYR-HOME> <TYR-ITEMS> <TYR-ITME> <TYRITEM> <TYR-> <TYR ITEM>",
                0,
            ),
            (
                "<TYR-ITEM.h> <TYR-DOC/a.h> <TYR-LIST@example.org> <TYR-ITEM:x>",
                0,
            ),
            (
                "<TYR_ITEM> <TYR_LIST, 3> Vec<Tyr_Item> <Tyr_Item as Show>",
                0,
            ),
            ("if x <TYR-REF) y; <TYR_REF = 3>; Vec<TYR_ITEM a=\"b\">", 0),
            ("<Item> <DIV class=\"a\"> <TY-ITEM> <T> a<TYR b", 0),
        ] {
            for text in [format!("Text.\n\n{t}\n"), format!("Text.\r\n\r\n{t}")] {
                assert_eq!(unknown("markdown", &text).len(), n, "{text:?}");
                assert_eq!(p("markdown", &text).issues.len(), n, "{text:?}");
            }
        }
        let comment = "// Uses Map<TYR_ITEM, V> and <TYR-KEY>.\n// <Tyr-Item type=\"t\">\n// T\n// </Tyr-Item>\nint a = b <TYR-ITEM >c;\n";
        assert_eq!(unknown("cpp", comment).len(), 1);
    }

    /// <tyr-item id="c45ecf63-e527-4449-aa0a-8106661c9ff0" type="unittest">
    /// What tyr writes of a text that quotes a tag of its own, in any letters, holds none:
    /// its `<` is `&lt;`, and nothing else changes.
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn quoted_tags_are_written_as_text() {
        for (t, want) in [
            ("a <tyr-ref/> b </tyr-x>", "a &lt;tyr-ref/> b &lt;/tyr-x>"),
            (
                "<TYR-ITEM id=\"ä\">é</Tyr-Item>",
                "&lt;TYR-ITEM id=\"ä\">é&lt;/Tyr-Item>",
            ),
            ("<tyr_item>", "&lt;tyr_item>"),
            (
                "<b>ö</b> <TYR-HOME> <tyr_other> <",
                "<b>ö</b> <TYR-HOME> <tyr_other> <",
            ),
        ] {
            assert_eq!(tags_as_text(t), want);
            assert!(!may_hold_tags(want));
            assert_eq!(may_hold_tags(t), t != want);
        }
    }

    /// <tyr-item id="c52c4298-dc3b-40d1-a160-f8336ca448a2" type="unittest">
    /// What is an example, code, an address or a placeholder of no name is no unknown tag, and
    /// neither are the tags of events files.
    /// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
    /// </tyr-item>
    #[test]
    fn examples_and_code_are_no_unknown_tags() {
        for t in [
            "See `<tyr-foo>` and ``<tyr-lnik a=\"b\"/>`` here.",
            "- `<tyr-foo>`: an example",
            "```\n<tyr-foo>\n```",
            "~~~xml\n<tyr-itme>\n</tyr-itme>\n~~~",
            "&lt;tyr-foo>",
            "<tyr-> <tyr-…> <tyr-1> <tyr-*> </tyr-> <tyr> <tyrant-x> <TYR-x>",
            "<tyr_core::Item> Vec<tyr_item> <tyr_other> <tyr_item::Id>",
            "<tyr-users@example.org> <tyr-users+a@example.org> <tyr-list+a@example.org> <tyr-item.h> <tyr-lib/a.h> <tyr-x:y>",
            "<tyr-event target=\"a\"/> <tyr-event-source type=\"b\"></tyr-event-source>",
        ] {
            let text = format!("Text.\n\n{t}\n");
            assert!(
                p("markdown", &text).issues.is_empty(),
                "{t}: {:?}",
                p("markdown", &text).issues
            );
        }
        // Where a tag of tyr's is read, an unknown one is reported: alone on its line in a
        // code span, in a tag block, in an HTML comment, indented by four spaces.
        for t in [
            "`<tyr-lnik/>`",
            "`<tyr_link/>`",
            "```xml tyr\n<tyr-lnik/>\n```",
            "<!--\n<tyr-lnik/>\n-->",
            "    <tyr-lnik/>",
            "> <tyr-lnik/>",
        ] {
            for text in [
                format!("Text.\n\n{t}\n"),
                format!("Text.\r\n\r\n{}\r\n", t.replace('\n', "\r\n")),
            ] {
                assert_eq!(unknown("markdown", &text).len(), 1, "{text:?}");
            }
        }
    }

    /// <tyr-item id="b10d4b12-0ebe-4447-b32b-e6d0d91b0678" type="unittest">
    /// Looking for 8,000 unknown tags takes less than 64 times the steps and allocations of
    /// 500 (quadratic: 256 times), whatever the text repeats: that search does not read on
    /// from each to the end of the file.
    /// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn unknown_tags_are_found_in_linear_time() {
        for part in [
            "<tyr-",
            "<tyr-a",
            "<tyr-a ",
            "<tyr-a b='",
            "<tyr-a>",
            "</tyr-a>",
            "<tyr-a b=\"c\" ",
            "<tyr_item",
            "<TYR-ITEM",
            "<TYR-ITEM ",
            "<TYR_ITEM a=",
            "<tyr-itme></tyr-item>",
            "<tyr-item></tyr-itme>",
            "<tyr-link/>x</tyr-lnik>",
        ] {
            let [small, large] = [500, 8000].map(|n| part.repeat(n));
            let parse = |text: &str| drop(p("markdown", text));
            let g = crate::growth::growth(500, || parse(&small), || parse(&large));
            assert!(g.ratio() < crate::growth::LIMIT, "{part}: {g}");
        }
    }

    /// <tyr-item id="371365ec-1bb2-447c-b619-713925680090" type="unittest">
    /// A pair of which one tag is misspelt is one finding, at that tag, whichever of tyr's
    /// tags it is; a tag missing beside it, an item read into another and a field left
    /// outside an item are findings of their own.
    /// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_misspelt_tag_of_a_pair_is_one_finding() {
        use Code::*;
        let codes = |t: &str| -> Vec<Code> {
            let mut issues = p("markdown", t).issues;
            issues.sort_by_key(|i| i.offset);
            issues.into_iter().map(|i| i.code).collect()
        };
        let good = "<tyr-item id=\"2\" type=\"t\">\nB\n</tyr-item>\n";
        let item = |body: &str| format!("<tyr-item id=\"1\" type=\"t\">\nA {body}\n</tyr-item>\n");
        let link = "<tyr-link type=\"a\" target=\"b\"";
        for (t, found) in [
            (
                format!("<tyr-itme id=\"1\">\nA\n</tyr-itme>\n{good}"),
                vec![UnknownTag],
            ),
            (
                format!("<tyr-itme id=\"1\">\nA\n</tyr-item>\n{good}"),
                vec![UnknownTag],
            ),
            (
                format!("{good}<tyr-item id=\"1\">\nA\n</tyr-itme>\n"),
                vec![UnknownTag],
            ),
            (item(&format!("{link}>x</tyr-lnik>")), vec![UnknownTag]),
            (
                item("<tyr-lnik type=\"a\" target=\"b\">x</tyr-link>"),
                vec![UnknownTag],
            ),
            (
                item("<tyr-field name=\"a\">x</tyr-feild>"),
                vec![UnknownTag],
            ),
            (item("<tyr-ref target=\"a\">x</tyr-rfe>"), vec![UnknownTag]),
            (item("<tyr-lsit>\n- x\n</tyr-list>"), vec![UnknownTag]),
            (item("<tyr-list>\n- x\n</tyr-lits>"), vec![UnknownTag]),
            (
                item("<tyr-tabel columns=\"key\">\nx\n</tyr-table>"),
                vec![UnknownTag],
            ),
            // Two causes.
            (
                item(&format!("{link}>x <tyr-lnik/>")),
                vec![UnterminatedNode, UnknownTag],
            ),
            (
                format!("<tyr-itme id=\"1\">\nA\n{good}</tyr-item>\n"),
                vec![UnknownTag, StrayClose],
            ),
            (
                "<tyr-itme/>\n</tyr-item>\n".into(),
                vec![UnknownTag, StrayClose],
            ),
            (
                "</tyr-item>\n<tyr-itme>\n".into(),
                vec![StrayClose, UnknownTag],
            ),
            (
                "<tyr-comment>\nA\n</tyr-item>\n".into(),
                vec![UnknownTag, StrayClose],
            ),
            (
                format!(
                    "<tyr-item id=\"1\">\n{link}>x\n</tyr-item>\n<tyr-item id=\"2\">\nA</tyr-lnik>\n</tyr-item>\n"
                ),
                vec![UnterminatedNode, UnknownTag],
            ),
            // What follows from one that is worth its own word.
            (
                format!("<tyr-item id=\"1\">\nA\n</tyr-itme>\n{good}"),
                vec![UnknownTag, NestedItem],
            ),
            (
                format!("<tyr-itme id=\"1\">\nA {link}/>\n</tyr-itme>\n"),
                vec![UnknownTag, OutsideItem],
            ),
        ] {
            assert_eq!(codes(&t), found, "{t}");
            assert_eq!(codes(&t.replace('\n', "\r\n")), found, "CRLF: {t}");
        }
    }

    /// <tyr-item id="88431bc0-565f-4199-9c15-b95c7a1ce76d" type="unittest">
    /// Fenced, code-span and plain tags parse to the same item, and the style is told apart.
    /// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
    /// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fenced_spans_and_hidden_tags_parse_alike() {
        let hidden = "<tyr-item id=\"a\" type=\"r\" x=\"1\">\n\n### Title\n\nText.\n\n<tyr-field name=\"key\">K-1</tyr-field>\n<tyr-link type=\"refines\" target=\"b\"/>\n\n</tyr-item>\n";
        let spans = "`<tyr-item id=\"a\" type=\"r\" x=\"1\">`\n\n### Title\n\nText.\n\n`<tyr-field name=\"key\">K-1</tyr-field>`\n\n`<tyr-link type=\"refines\" target=\"b\"/>`\n\n`</tyr-item>`\n";
        let fenced = "```xml tyr\n<tyr-item id=\"a\" type=\"r\" x=\"1\">\n```\n\n### Title\n\nText.\n\n```xml tyr\n<tyr-field name=\"key\">K-1</tyr-field>\n<tyr-link type=\"refines\" target=\"b\"/>\n</tyr-item>\n```\n";
        let views = |t: &str| crate::formats::views("markdown", t);
        let mut styles = Vec::new();
        for t in [hidden, spans, fenced] {
            let r = p("markdown", t);
            assert!(r.issues.is_empty(), "{:?}", r.issues);
            let it = &r.items[0];
            assert_eq!(it.attrs[2], ("x".to_string(), "1".to_string()));
            assert_eq!(it.data, "### Title\n\nText.", "{t}");
            assert_eq!(it.fields[0].value, "K-1");
            assert_eq!(it.links[0].target.as_deref(), Some("b"));
            for want in [TagStyle::Hidden, TagStyle::Fenced] {
                assert!(it.convertible(t, &views(t), want));
            }
            styles.push(it.written_style(t, &views(t)));
        }
        assert_eq!(
            styles,
            [
                WrittenStyle::Hidden,
                WrittenStyle::Spans,
                WrittenStyle::Fenced
            ]
        );
        // A mix of styles in one item.
        let mixed = fenced.replace(
            "```xml tyr\n<tyr-item id=\"a\" type=\"r\" x=\"1\">\n```",
            "`<tyr-item id=\"a\" type=\"r\" x=\"1\">`",
        );
        let r = p("markdown", &mixed);
        assert_eq!(
            r.items[0].written_style(&mixed, &views(&mixed)),
            WrittenStyle::Mixed
        );
    }

    /// <tyr-item id="3d14ca37-ae95-44f4-bc09-83f5abd6532a" type="unittest">
    /// Structural errors are reported and scanning continues.
    /// <tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"></tyr-link>
    /// </tyr-item>
    #[test]
    fn errors() {
        let r = p(
            "markdown",
            "<tyr-link type=\"x\" target=\"y\"/>\n<tyr-item id=1>\n</tyr-item>\n</tyr-item>\n<tyr-item id=\"a\">\n<tyr-item id=\"b\">\n",
        );
        let codes: Vec<_> = r.issues.iter().map(|i| i.code.as_str()).collect();
        assert_eq!(
            codes,
            vec![
                "outside-item",
                "malformed-tag",
                "stray-close",
                "stray-close",
                "nested-item",
                "unterminated-item"
            ]
        );
        assert_eq!(r.items.len(), 1);
        assert!(r.items[0].close.is_none());
    }

    /// <tyr-item id="ac9e8b0d-4284-44ae-93f2-a9a457530ff8" type="unittest">
    /// Entities in attributes are decoded; a self-closing item is valid.
    /// <tyr-link type="verifies" target="8454cb39-8c77-495a-a5b4-a4a71848f773"></tyr-link>
    /// </tyr-item>
    #[test]
    fn entities_and_self_closing_item() {
        let r = p(
            "markdown",
            "<tyr-item id=\"x\" type=\"t\" note=\"a &amp; &quot;b&quot;\"/>",
        );
        assert_eq!(r.items[0].attr("note"), Some("a & \"b\""));
        assert_eq!(escape_attr("a & \"b\""), "a &amp; &quot;b&quot;");
    }

    /// <tyr-item id="2153ba9c-0c23-4f16-9404-e014cf210bd7" type="unittest">
    /// Attribute spans cover each attribute as written, across lines and quote styles.
    /// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn attribute_spans() {
        let t = "x <tyr-item id=\"a\" type='r'\n   note=\"a &amp; b\"  x-fp = \"1\" > y";
        let open = t.find('<').unwrap()..t.find('>').unwrap() + 1;
        let (attrs, end) = attr_spans(t, open.clone()).unwrap();
        let written: Vec<&str> = attrs.iter().map(|a| &t[a.span.clone()]).collect();
        assert_eq!(
            written,
            ["id=\"a\"", "type='r'", "note=\"a &amp; b\"", "x-fp = \"1\""]
        );
        assert_eq!(attrs[2].value, "a & b");
        assert_eq!(&t[end..open.end], ">");
        let s = "<tyr-item id=\"a\"/>";
        let (_, end) = attr_spans(s, 0..s.len()).unwrap();
        assert_eq!(&s[end..], "/>");
        assert!(attr_spans("<tyr-item id=a>", 0..15).is_none());
    }

    /// <tyr-item id="141711a9-cc21-4426-a7a3-19647e1193a0" type="unittest">
    /// References parse in an item and outside items, self-closing or with text, and know
    /// their item and list; an unclosed reference, a stray closing tag, a list in a list and
    /// a list left open when its item ends are reported.
    /// <tyr-link type="verifies" target="859d7fd0-797e-46b2-ba96-ea0868558036"></tyr-link>
    /// </tyr-item>
    #[test]
    fn references_and_lists() {
        let t = "See <tyr-ref target=\"a\"/>.\n<tyr-item id=\"1\" type=\"r\">\nAs <tyr-ref target=\"b\" show=\"key-title\">[B](x.md)</tyr-ref> says.\n<tyr-list layout=\"spec\">\n- <tyr-ref target=\"c\" project=\"p\"></tyr-ref>\n</tyr-list>\n</tyr-item>\n";
        let r = p("markdown", t);
        assert!(r.issues.is_empty(), "{:?}", r.issues);
        let refs: Vec<_> = r
            .refs
            .iter()
            .map(|x| {
                (
                    x.target.as_deref().unwrap(),
                    x.show.as_deref(),
                    x.project.as_deref(),
                    x.content.clone().map(|c| &t[c]),
                    x.item,
                    x.list,
                )
            })
            .collect();
        assert_eq!(
            refs,
            [
                ("a", None, None, None, None, None),
                (
                    "b",
                    Some("key-title"),
                    None,
                    Some("[B](x.md)"),
                    Some(0),
                    None
                ),
                ("c", None, Some("p"), Some(""), Some(0), Some(0)),
            ]
        );
        assert_eq!(r.lists.len(), 1);
        assert_eq!(
            (r.lists[0].item, r.lists[0].layout.as_deref()),
            (Some(0), Some("spec"))
        );
        // The item's text keeps its references as written.
        assert!(r.items[0].data.contains("<tyr-ref target=\"b\""));

        let codes =
            |t: &str| -> Vec<Code> { p("markdown", t).issues.iter().map(|i| i.code).collect() };
        assert_eq!(
            codes("<tyr-ref target=\"a\">no end <tyr-ref target=\"b\"/>"),
            [Code::UnterminatedNode]
        );
        assert_eq!(
            codes("x </tyr-ref> </tyr-list>"),
            [Code::StrayClose, Code::StrayClose]
        );
        assert_eq!(
            codes("<tyr-list>\n<tyr-list>\n</tyr-list>\n"),
            [Code::MisplacedRef]
        );
        let open = p(
            "markdown",
            "<tyr-item id=\"1\" type=\"r\">\n<tyr-list>\n- <tyr-ref target=\"a\"/>\n</tyr-item>\n",
        );
        assert_eq!(
            open.issues.iter().map(|i| i.code).collect::<Vec<_>>(),
            [Code::UnterminatedNode]
        );
        assert_eq!((open.lists.len(), open.refs[0].list), (0, None));
        let field = "<tyr-item id=\"1\" type=\"r\">\nT\n<tyr-field name=\"c\">see <tyr-ref target=\"a\"/></tyr-field>\n</tyr-item>\n";
        assert_eq!(codes(field), [Code::MisplacedRef]);
    }
}
