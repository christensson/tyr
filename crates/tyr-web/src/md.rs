//! Markdown to HTML for showing items and documents: the subset tyr's documents use
//! (headings, paragraphs, lists, quotes and alerts, code, tables, rules, footnotes) and
//! tyr's own tags. Everything taken from the text is escaped; the only markup in the
//! output is the renderer's own. Links to items become in-app links: `resolve` names an
//! item by the text of a link or a reference's target.

use std::borrow::Cow;

use tyr_core::markdown::{Marks, address_at, bracketed_address, fence_words, link_address};

use crate::icons::Icon;

mod notes;
pub use notes::{Noted, WithNotes};

/// Finds an item for a reference: its target (a UUID or key), or the text of a link
/// that starts with a key. Answers the item's key (or short id), for an in-app link.
pub trait Resolve {
    fn item(&self, target: &str) -> Option<(String, String)>;
    /// Whether the items are read: before, one not found is not missing.
    fn read(&self) -> bool {
        true
    }
    /// For a link's address that names a Markdown file of the project relative to the
    /// document read: the in-app address that opens it, the file and the anchor.
    fn doc(&self, _url: &str) -> Option<(String, String, String)> {
        None
    }
    /// Why the query of a `<tyr-query>` with these attributes, as written, lists nothing;
    /// `None` while it is not known to fail, and in an editor, whose text is saved.
    fn query_fails(&self, _attrs: &str) -> Option<String> {
        None
    }
    /// What stands above the table known by `_key` ([`tyr_core::refs::table_key`]); `None`
    /// where that is not known, and in an editor and a diff.
    fn table(&self, _key: &str) -> Option<tyr_core::refs::Caption> {
        None
    }
    /// What stands where the image `_url` is written; `None` for its label.
    fn image(&self, _url: &str) -> Option<Image> {
        None
    }
    /// Whether the text is read, and what the ids of its footnotes start with: formulas are
    /// drawn, footnotes numbered and code blocks labelled. `None` in an editor and in a diff,
    /// which show the source.
    fn reads(&self) -> Option<&str> {
        None
    }
    /// In the text of a link, which holds no other.
    fn in_link(&self) -> bool {
        false
    }
    /// The footnotes of the text around, whose numbers these are.
    fn notes(&self) -> Option<&Noted> {
        None
    }
}

/// What stands in the text where an image is written.
#[derive(Debug, Clone, PartialEq)]
pub enum Image {
    Shown {
        src: String,
        /// In CSS pixels.
        width: f64,
        height: f64,
        /// A click opens it in full size; not one in a link, which leads there.
        opens: bool,
    },
    /// Why it isn't shown.
    Not(String),
}

/// `r` inside something else: in a link (`true`) an image is shown and does not open by
/// itself; in a heading, a table or a list it stays a label.
struct Inside<'a>(&'a dyn Resolve, bool);

impl Resolve for Inside<'_> {
    fn item(&self, target: &str) -> Option<(String, String)> {
        self.0.item(target)
    }
    fn read(&self) -> bool {
        self.0.read()
    }
    fn doc(&self, url: &str) -> Option<(String, String, String)> {
        self.0.doc(url)
    }
    fn query_fails(&self, attrs: &str) -> Option<String> {
        self.0.query_fails(attrs)
    }
    fn table(&self, key: &str) -> Option<tyr_core::refs::Caption> {
        self.0.table(key)
    }
    fn image(&self, url: &str) -> Option<Image> {
        let mut image = self.0.image(url).filter(|_| self.1)?;
        if let Image::Shown { opens, .. } = &mut image {
            *opens = false;
        }
        Some(image)
    }
    fn reads(&self) -> Option<&str> {
        self.0.reads()
    }
    fn in_link(&self) -> bool {
        self.1 || self.0.in_link()
    }
    fn notes(&self) -> Option<&Noted> {
        self.0.notes()
    }
}

impl Resolve for () {
    fn item(&self, _: &str) -> Option<(String, String)> {
        None
    }
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

/// A message as HTML: escaped, with what stands between two backticks (a command, a name)
/// as code. No other Markdown; a backtick without its pair stays as it is.
pub fn code_spans(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('`')
        && let Some((code, tail)) = after.split_once('`')
    {
        out.push_str(&escape(before));
        match code.is_empty() {
            true => out.push_str("``"),
            false => out.push_str(&format!("<code>{}</code>", escape(code))),
        }
        rest = tail;
    }
    out + &escape(rest)
}

/// [`render`] for reading: the autolinks `links` names made links first (ADR 0031), a
/// mention `is_key` knows left to the item. Only reading views call it; editors render
/// with [`render`], so that a link is never written back into the text.
pub fn render_read(
    text: &str,
    r: &dyn Resolve,
    skip_title: bool,
    links: Option<(&tyr_core::autolink::Autolinks, tyr_core::autolink::Which)>,
    is_key: &dyn Fn(&str) -> bool,
) -> String {
    render(&linked(text, links, is_key), r, skip_title)
}

/// What tells the footnotes of `text` from those of another on the page: a number of its own.
pub fn text_id(text: &str) -> String {
    let hash = text.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    format!("{hash:x}")
}

/// `text` with the autolinks `links` names made links (ADR 0031), for reading.
pub fn linked<'a>(
    text: &'a str,
    links: Option<(&tyr_core::autolink::Autolinks, tyr_core::autolink::Which)>,
    is_key: &dyn Fn(&str) -> bool,
) -> std::borrow::Cow<'a, str> {
    match links {
        Some((rules, which)) => rules.apply(text, which, is_key),
        None => text.into(),
    }
}

/// Plain text as HTML, escaped, with the autolinks found in it as links that open in a new
/// tab (a `text` field that names rules; ADR 0031).
pub fn plain_read(text: &str, found: &[tyr_core::autolink::Found]) -> String {
    let mut out = String::new();
    let mut last = 0;
    for f in found {
        if f.range.start < last || !f.url.starts_with("http") {
            continue;
        }
        out.push_str(&escape(&text[last..f.range.start]));
        out.push_str(&format!(
            "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}</a>",
            escape(&f.url),
            escape(&f.text)
        ));
        last = f.range.end;
    }
    out.push_str(&escape(&text[last..]));
    out
}

/// Render `text` as HTML. `skip_title` leaves out a first heading (an item's title is
/// shown by the card around it).
pub fn render(text: &str, r: &dyn Resolve, skip_title: bool) -> String {
    let noted = match (r.reads(), r.notes()) {
        (Some(id), None) => Noted::take(text, id),
        _ => None,
    };
    let Some((body, noted)) = noted else {
        return render_blocks(text, r, skip_title);
    };
    let r = WithNotes(r, &noted);
    let mut out = render_blocks(&body, &r, skip_title);
    noted.list(&r, &mut out);
    out
}

fn render_blocks(text: &str, r: &dyn Resolve, skip_title: bool) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = String::new();
    let mut i = 0;
    if skip_title {
        while i < lines.len() && lines[i].trim().is_empty() {
            i += 1;
        }
        if i < lines.len() && heading(lines[i]).is_some() {
            i += 1;
        }
    }
    blocks(&lines[i..], r, &mut out);
    out
}

/// A document's front matter (`---` … `---` at the start of `text`) as written and
/// dimmed, never a rule and a heading, and the text after it; `None` without one.
pub fn front_matter(text: &str) -> Option<(String, &str)> {
    let n = tyr_core::markdown::front_matter_lines(text);
    if n == 0 {
        return None;
    }
    let end: usize = text.split_inclusive('\n').take(n).map(str::len).sum();
    Some((
        format!(
            "<pre class=\"front\">{}</pre>",
            escape(text[..end].trim_end())
        ),
        &text[end..],
    ))
}

/// A block as the renderer reads it, its inlines already HTML.
pub enum Block<'a> {
    /// A paragraph; `tight`: a list item's text drawn without one.
    Para {
        html: &'a str,
        tight: bool,
    },
    Heading(usize, &'a str),
    /// A footnote: its name (a `<sup>`) and its text.
    Footnote(&'a str),
    /// A code block's text, as written, its language and the words above it, where it has any.
    Code {
        lang: &'a str,
        code: &'a str,
        label: Option<&'a str>,
    },
    /// A formula on lines of its own, drawn.
    Math {
        src: &'a str,
        html: &'a str,
    },
    Rule,
    /// The title of an alert or of a tyr block, its class naming which.
    Label {
        class: &'static str,
        /// The icon before it, also in no [`Leaf`]: decoration.
        icon: Option<Icon>,
        html: &'a str,
    },
    /// A table's row: its cells' HTML.
    Row(&'a str),
    /// A task list item's box, before its text.
    Task(bool),
}

/// The icon of an alert's kind, one of `tyr_core::markdown::ALERT_TYPES`.
fn alert_icon(kind: &str) -> Icon {
    match kind {
        "Note" => Icon::Info,
        "Tip" => Icon::Tip,
        "Important" => Icon::Important,
        "Warning" => Icon::Warning,
        _ => Icon::Caution,
    }
}

/// Where the renderer writes: the markup that holds blocks (lists, quotes, tables) and the
/// blocks themselves.
pub trait Sink {
    fn markup(&mut self, html: &str);
    fn block(&mut self, b: Block);
    /// The blocks after this, up to the matching [`Sink::close`], are held by `h`; a list
    /// item gives its marker.
    fn open(&mut self, _h: Holder, _marker: Option<Bullet>) {}
    fn close(&mut self) {}
}

/// What holds a block: a list item, a quote, an alert (of its kind), a tyr block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Holder {
    Item,
    Quote,
    Alert(String),
    Frame,
}

/// A list item's marker: a bullet, or its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bullet {
    Bullet,
    Number(u32),
}

/// What a [`Leaf`] is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Para,
    Heading(usize),
    Footnote,
    /// A line of a code block, with the block's language.
    Code(String),
    Rule,
    /// An alert's or a tyr block's title, by its class.
    Label(&'static str),
    Row,
}

/// A block that holds no other block, as a rich diff compares it: a heading, a paragraph
/// (also a list item's text), a table row, a line of code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leaf {
    pub kind: Kind,
    /// Its HTML inside its element, as [`render`] writes it (a row's cells).
    pub html: String,
    /// What holds it, outermost first.
    pub holders: Vec<Holder>,
    /// On a list item's first block: the item's marker.
    pub marker: Option<Bullet>,
}

/// The leaves of a text, in order, as a [`Sink`] is given them.
#[derive(Default)]
struct Leaves {
    out: Vec<Leaf>,
    holders: Vec<Holder>,
    marker: Option<Bullet>,
    task: Option<bool>,
}

impl Leaves {
    fn push(&mut self, kind: Kind, html: &str) {
        let mut task = String::new();
        if let Some(done) = self.task.take() {
            task.block(Block::Task(done));
        }
        self.out.push(Leaf {
            kind,
            html: task + html,
            holders: self.holders.clone(),
            marker: self.marker.take(),
        });
    }
}

impl Sink for Leaves {
    fn markup(&mut self, _: &str) {}

    fn open(&mut self, h: Holder, marker: Option<Bullet>) {
        self.holders.push(h);
        // An item whose first block is a list or a quote keeps its marker for that block.
        if marker.is_some() {
            self.marker = marker;
        }
    }

    fn close(&mut self) {
        self.holders.pop();
        self.marker = None;
    }

    fn block(&mut self, b: Block) {
        match b {
            Block::Task(done) => self.task = Some(done),
            Block::Code { lang, code, .. } => {
                for line in code.split('\n') {
                    self.push(Kind::Code(lang.to_string()), &escape(line));
                }
            }
            Block::Para { html, .. } => self.push(Kind::Para, html),
            Block::Heading(n, html) => self.push(Kind::Heading(n), html),
            Block::Footnote(html) => self.push(Kind::Footnote, html),
            // A diff shows the source: `leaves` has none drawn.
            Block::Math { src, .. } => self.push(Kind::Code("math".into()), &escape(src)),
            Block::Rule => self.push(Kind::Rule, ""),
            Block::Label { class, html, .. } => self.push(Kind::Label(class), html),
            Block::Row(cells) => self.push(Kind::Row, cells),
        }
    }
}

/// `text` rendered into its [`Leaf`]s.
pub fn leaves(text: &str, r: &dyn Resolve) -> Vec<Leaf> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Leaves::default();
    blocks(&lines, r, &mut out);
    out.out
}

/// HTML, as [`render`] writes it.
impl Sink for String {
    fn markup(&mut self, html: &str) {
        self.push_str(html);
    }

    fn block(&mut self, b: Block) {
        match b {
            Block::Para { html, tight: true } => self.push_str(html),
            Block::Para { html, tight: false } => {
                self.push_str("<p>");
                self.push_str(html);
                self.push_str("</p>");
            }
            Block::Heading(n, html) => {
                self.push_str(&format!("<h{n} class=\"md-h\">{html}</h{n}>"));
            }
            Block::Footnote(html) => {
                self.push_str(&format!("<p class=\"footnote\">{html}</p>"));
            }
            Block::Code { lang, code, label } => {
                let lang = match lang {
                    "" => String::new(),
                    l => format!(" data-lang=\"{}\"", escape(l)),
                };
                let pre = format!(
                    "<pre class=\"code\"{lang}><code>{}</code></pre>",
                    escape(code)
                );
                self.push_str(&match label {
                    Some(l) => format!(
                        "<div class=\"code-block\"><div class=\"code-label\">{}</div>{pre}</div>",
                        escape(l)
                    ),
                    None => pre,
                });
            }
            Block::Math { src, html } => {
                self.push_str("<div class=\"math-block\">");
                self.push_str(&drawn(&format!("$$ {src} $$"), html));
                self.push_str("</div>");
            }
            Block::Rule => self.push_str("<hr>"),
            Block::Label { class, icon, html } => {
                let icon = icon.map(crate::icons::html).unwrap_or_default();
                self.push_str(&format!("<div class=\"{class}\">{icon}{html}</div>"));
            }
            Block::Row(cells) => {
                self.push_str("<tr>");
                self.push_str(cells);
                self.push_str("</tr>");
            }
            Block::Task(done) => self.push_str(if done {
                "<span class=\"task done\">☑</span> "
            } else {
                "<span class=\"task\">☐</span> "
            }),
        }
    }
}

/// Leading spaces and tabs: other whitespace is text (and slicing by it could split a
/// character).
fn ws(l: &str) -> &str {
    l.trim_start_matches([' ', '\t'])
}

fn heading(l: &str) -> Option<(usize, &str)> {
    let t = ws(l);
    if l.len() - t.len() > 3 {
        return None;
    }
    let n = t.chars().take_while(|&c| c == '#').count();
    if (1..=6).contains(&n) && (t.len() == n || t[n..].starts_with(' ')) {
        // Closing `#`s stand after a space: `C#` ends in its own.
        let rest = t[n..].trim();
        let open = rest.trim_end_matches('#');
        let closed = open.is_empty() || open.ends_with(' ');
        Some((n, if closed { open.trim_end() } else { rest }))
    } else {
        None
    }
}

fn fence(l: &str) -> Option<(&str, &str)> {
    let t = l.trim_start();
    for f in ["```", "~~~"] {
        if let Some(rest) = t.strip_prefix(f) {
            let marker = &t[..f.len()
                + rest
                    .chars()
                    .take_while(|&c| c == f.as_bytes()[0] as char)
                    .count()];
            let words = rest.trim_start_matches(f.as_bytes()[0] as char).trim();
            // Code in a line of text, not a fence.
            return (f != "```" || !words.contains('`')).then_some((marker, words));
        }
    }
    None
}

fn is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    t.len() >= 3
        && (t.chars().all(|c| c == '-')
            || t.chars().all(|c| c == '*')
            || t.chars().all(|c| c == '_'))
}

/// What a list item's marker is: a bullet (by its character) or a number (by the
/// delimiter after it). A list goes on while its items have the same kind; another kind
/// starts a new list, as CommonMark reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkerKind {
    Bullet(char),
    Ordered(char),
}

/// A list item's marker: its indent, kind, number (1 for a bullet) and width, the marker
/// with the spaces after it, so that `indent + width` is the column of the item's content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Marker {
    pub indent: usize,
    pub kind: MarkerKind,
    pub start: u32,
    pub width: usize,
}

impl Marker {
    pub fn ordered(&self) -> bool {
        matches!(self.kind, MarkerKind::Ordered(_))
    }

    /// Whether the item, with `rest` its text, may end a paragraph it follows without a
    /// blank line: not when empty, and a numbered one only when it starts at 1
    /// (CommonMark), so that a number in running text stays text.
    pub fn interrupts(&self, rest: &str) -> bool {
        !rest.trim().is_empty() && (!self.ordered() || self.start == 1)
    }
}

/// A list item's marker and the item's text after it: `- `, `* `, `+ `, or up to nine
/// digits and `.` or `)`, then a space. The content starts after up to four spaces;
/// with more, after one (the rest is indented code in CommonMark).
pub fn list_marker(l: &str) -> Option<(Marker, &str)> {
    let t = ws(l);
    let indent = l.len() - t.len();
    let c = t.chars().next()?;
    let (kind, start, len) = if matches!(c, '-' | '*' | '+') {
        (MarkerKind::Bullet(c), 1, 1)
    } else {
        let d = t.chars().take_while(char::is_ascii_digit).count();
        let delim = t[d..].chars().next()?;
        if !(1..=9).contains(&d) || !matches!(delim, '.' | ')') {
            return None;
        }
        (MarkerKind::Ordered(delim), t[..d].parse().ok()?, d + 1)
    };
    let after = &t[len..];
    if !after.starts_with(' ') {
        return None;
    }
    let spaces = after.len() - after.trim_start_matches(' ').len();
    let width = len + if spaces <= 4 { spaces } else { 1 };
    Some((
        Marker {
            indent,
            kind,
            start,
            width,
        },
        &t[width..],
    ))
}

fn table_row(l: &str) -> Option<Vec<&str>> {
    let t = l.trim();
    if !t.contains('|') {
        return None;
    }
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    Some(split_cells(t))
}

fn split_cells(t: &str) -> Vec<&str> {
    let mut cells = Vec::new();
    let (mut start, mut code, mut prev) = (0, false, ' ');
    for (i, c) in t.char_indices() {
        match c {
            '`' if code || prev != '\\' => code = !code,
            '|' if !code && prev != '\\' => {
                cells.push(t[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        prev = c;
    }
    cells.push(t[start..].trim());
    cells
}

fn alignments(l: &str) -> Option<Vec<&'static str>> {
    let cells = table_row(l)?;
    let mut out = Vec::new();
    for c in cells {
        let c = c.trim();
        if c.is_empty() || !c.chars().all(|ch| matches!(ch, '-' | ':')) || !c.contains('-') {
            return None;
        }
        out.push(match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => "center",
            (false, true) => "right",
            _ => "",
        });
    }
    Some(out)
}

/// A list or table of items whose content tyr has not written yet (its references
/// self-closing, its query empty, a table without rows), as the editor shows one just
/// inserted: a frame saying what it is and that `check --fix` fills it when the text is
/// saved (as the model's `write_results` says). `None` for anything else, which is
/// rendered.
pub fn unfilled(src: &str) -> Option<String> {
    let lines: Vec<&str> = src.lines().map(str::trim).collect();
    let (name, _, _) = tyr_tag(lines.first()?)?;
    let table = match name {
        "table" => true,
        "list" => false,
        _ => return None,
    };
    let written = src.contains("</tyr-ref>")
        || src.contains("</tyr-query>")
        || lines[1..]
            .iter()
            .any(|l| !l.is_empty() && !l.starts_with('<') && !l.starts_with("- <tyr-ref"));
    if written {
        return None;
    }
    let mut parts = vec![
        if table {
            "Table of items"
        } else {
            "List of items"
        }
        .to_string(),
    ];
    let q = (lines.iter().filter_map(|l| tyr_tag(l)))
        .find(|(n, ..)| *n == "query")
        .and_then(|(_, attrs, _)| Some((attr(attrs, "q")?, attr(attrs, "project"))));
    if let Some((q, project)) = q {
        let of = project.map_or(String::new(), |p| format!(" of {}", escape(&unescape(p))));
        parts.push(format!("query{of} <code>{}</code>", escape(&unescape(q))));
    }
    let named = src.matches("<tyr-ref").count();
    if named > 0 {
        parts.push(format!(
            "{named} item{} named",
            if named == 1 { "" } else { "s" }
        ));
    }
    parts.push("tyr check --fix fills it when you save".into());
    Some(format!(
        "<div class=\"tyr-block unfilled\"><div class=\"tyr-block-label\">{}</div></div>",
        parts.join(" · ")
    ))
}

/// A tyr tag on a line of its own: its name, attributes, and whether it closes there.
fn tyr_tag(l: &str) -> Option<(&str, &str, bool)> {
    let t = l.trim();
    let rest = t.strip_prefix("<tyr-")?;
    let name_len = rest.chars().take_while(|c| c.is_ascii_alphabetic()).count();
    let name = &rest[..name_len];
    let end = rest.rfind('>')?;
    if end + 1 != rest.len() {
        return None;
    }
    let attrs = rest[name_len..end].trim();
    let closed = attrs.ends_with('/');
    Some((name, attrs.trim_end_matches('/').trim(), closed))
}

/// An attribute's value as it reads, its entities resolved.
fn unescape(v: &str) -> String {
    v.replace("&apos;", "'")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// What the check says of the queries of one item that fail: each query's text or the
/// project it names, and why ([`query_fails`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryFails {
    Query { q: String, why: String },
    Project { id: String, why: String },
}

/// The failing query a problem of the check, its code and message, is about.
pub fn query_fails(code: &str, message: &str) -> Option<QueryFails> {
    match code {
        "invalid-query" => {
            let (q, why) = message.strip_prefix("<tyr-query q='")?.split_once("'>: ")?;
            // The reason's first line: the next ones point into the query.
            let why = why
                .lines()
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_string();
            Some(QueryFails::Query { q: q.into(), why })
        }
        "unknown-project" => {
            let (id, _) = message
                .strip_prefix("query names project '")?
                .split_once("', ")?;
            let why = format!("project '{id}' is not listed under externals in the model");
            Some(QueryFails::Project { id: id.into(), why })
        }
        _ => None,
    }
}

/// What a `<tyr-query>` with `attrs` as written asks.
fn spec_of(attrs: &str) -> Result<tyr_core::refs::QuerySpec, String> {
    let given: Vec<(&str, String)> = (tyr_core::refs::QUERY_ATTRIBUTES.into_iter())
        .filter_map(|n| Some((n, unescape(attr(attrs, n)?))))
        .collect();
    tyr_core::refs::QuerySpec::from_attrs(given.iter().map(|(n, v)| (*n, v.as_str())))
}

/// By what the server knows a table with these lines ([`tyr_core::refs::table_key`]).
fn key_of(inner: &[&str]) -> String {
    let queries: Vec<_> = (inner.iter().filter_map(|l| tyr_tag(l)))
        .filter(|t| t.0 == "query")
        .map(|t| spec_of(t.1).ok())
        .collect();
    let refs = inner.iter().filter(|l| l.trim().starts_with("<tyr-ref"));
    tyr_core::refs::table_key(queries.iter().map(Option::as_ref), refs.count())
}

/// The line above a table, what it asks cut where that is long: whole in the tooltip.
pub fn caption_html(c: &tyr_core::refs::Caption) -> String {
    let (line, whole) = (escape(&c.line(120)), escape(&c.whole()));
    format!("<span title=\"{whole}\">{line}</span>")
}

/// Why the query of a `<tyr-query>` with `attrs` as written fails, by what the check says
/// of its item's queries, or by the attributes themselves.
pub fn why_query_fails(attrs: &str, known: &[QueryFails]) -> Option<String> {
    let spec = match spec_of(attrs) {
        Ok(spec) => spec,
        Err(why) => return Some(why),
    };
    known.iter().find_map(|k| match k {
        QueryFails::Query { q, why } => (*q == spec.q).then(|| why.clone()),
        QueryFails::Project { id, why } => (spec.project.as_ref() == Some(id)).then(|| why.clone()),
    })
}

fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let mut s = attrs;
    while let Some(at) = s.find(name) {
        let before_ok = at == 0 || s.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = &s[at + name.len()..];
        if before_ok && let Some(rest) = rest.strip_prefix('=') {
            let q = rest.chars().next()?;
            if q == '"' || q == '\'' {
                let v = &rest[1..];
                return v.find(q).map(|e| &v[..e]);
            }
        }
        s = &s[at + name.len()..];
    }
    None
}

fn blocks(lines: &[&str], r: &dyn Resolve, out: &mut dyn Sink) {
    let mut i = 0;
    let mut para: Vec<&str> = Vec::new();
    let flush = |para: &mut Vec<&str>, out: &mut dyn Sink| {
        if !para.is_empty() {
            let html = inline(para.join("\n").trim_end(), r);
            out.block(Block::Para {
                html: &html,
                tight: false,
            });
            para.clear();
        }
    };
    while i < lines.len() {
        let l = lines[i];
        if l.trim().is_empty() {
            flush(&mut para, out);
            i += 1;
            continue;
        }
        if let Some((marker, lang)) = fence(l) {
            flush(&mut para, out);
            let mut j = i + 1;
            let mut code = Vec::new();
            let closes = |l: &str| {
                fence(l).is_some_and(|(m, rest)| m.starts_with(marker) && rest.is_empty())
            };
            while j < lines.len() && !closes(lines[j]) {
                code.push(lines[j]);
                j += 1;
            }
            let words = (r.reads().filter(|_| !lang.is_empty())).map(|_| fence_words(lang));
            let lang = lang.split_whitespace().next().unwrap_or("");
            let code = code.join("\n");
            match lang {
                "math" if words.is_some() => formula(&code, out),
                _ => out.block(Block::Code {
                    lang,
                    code: &code,
                    label: words.as_deref(),
                }),
            }
            i = j + 1;
            continue;
        }
        if let Some((src, end)) = tyr_core::markdown::math_block(lines, i) {
            flush(&mut para, out);
            match r.reads() {
                Some(_) => formula(&src, out),
                None => out.block(Block::Code {
                    lang: "",
                    code: &lines[i..end].join("\n"),
                    label: None,
                }),
            }
            i = end;
            continue;
        }
        if let Some((n, t)) = heading(l) {
            flush(&mut para, out);
            out.block(Block::Heading(n, &inline(t, &Inside(r, false))));
            i += 1;
            continue;
        }
        if let Some((name, attrs, closed)) = tyr_tag(l)
            && matches!(name, "list" | "query" | "table")
        {
            flush(&mut para, out);
            let mut j = i + 1;
            let mut inner = Vec::new();
            if !closed {
                let close = format!("</tyr-{name}>");
                while j < lines.len() && lines[j].trim() != close {
                    inner.push(lines[j]);
                    j += 1;
                }
                j += 1;
            } else if name == "query" {
                // A self-closing query inside a table: the table follows.
                while j < lines.len() && !lines[j].trim().starts_with("</tyr-") {
                    inner.push(lines[j]);
                    j += 1;
                }
                j += 1;
            }
            let label = match name {
                "list" => "list".to_string(),
                "table" => match r.table(&key_of(&inner)) {
                    Some(c) => caption_html(&c),
                    None => "table".to_string(),
                },
                _ => match attr(attrs, "q") {
                    Some(q) => format!("query <code>{}</code>", escape(q)),
                    None => "query".to_string(),
                },
            };
            out.markup("<div class=\"tyr-block\">");
            out.open(Holder::Frame, None);
            out.block(Block::Label {
                class: "tyr-block-label",
                icon: None,
                html: &label,
            });
            // Why its queries list nothing, each reason once, below what it holds.
            let mut fails: Vec<String> = Vec::new();
            let queries = std::iter::once(l).chain(inner.iter().copied());
            for (_, attrs, _) in queries.filter_map(tyr_tag).filter(|t| t.0 == "query") {
                if let Some(why) = r.query_fails(attrs).filter(|w| !fails.contains(w)) {
                    fails.push(why);
                }
            }
            // A list inside its query: draw the query's label instead of a second frame.
            // A table's rows are named by self-closing references on lines of their own:
            // its Markdown rows show them.
            let inner: Vec<&str> = inner
                .into_iter()
                .filter(|l| {
                    let t = l.trim();
                    !t.starts_with("<tyr-query")
                        && t != "</tyr-query>"
                        && !(name == "table"
                            && t.starts_with("<tyr-ref ")
                            && t.ends_with("/>")
                            && t.matches('<').count() == 1)
                })
                .collect();
            blocks(&inner, r, out);
            for why in &fails {
                let html = format!("<span class=\"muted\">(query: {})</span>", code_spans(why));
                out.block(Block::Para {
                    html: &html,
                    tight: false,
                });
            }
            out.close();
            out.markup("</div>");
            i = j;
            continue;
        }
        // A setext heading: the paragraph above underlined with `=` or `-`, as
        // `tyr_core::markdown::headings` reads it (the Document outline points at it).
        if !para.is_empty()
            && let Some(n) = tyr_core::markdown::setext_underline(l)
            && para.iter().all(|p| tyr_core::markdown::paragraph_text(p))
        {
            let html = inline(para.join("\n").trim_end(), r);
            para.clear();
            out.block(Block::Heading(n, &html));
            i += 1;
            continue;
        }
        if is_rule(l) && para.is_empty() {
            out.block(Block::Rule);
            i += 1;
            continue;
        }
        if l.trim_start().starts_with('>') {
            flush(&mut para, out);
            let mut inner = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('>') {
                let t = lines[i].trim_start()[1..]
                    .strip_prefix(' ')
                    .unwrap_or(&lines[i].trim_start()[1..]);
                inner.push(t);
                i += 1;
            }
            match inner.first().and_then(|f| tyr_core::markdown::alert(f)) {
                Some((label, title)) => {
                    let k = label.to_ascii_lowercase();
                    out.markup(&format!("<div class=\"alert alert-{k}\">"));
                    out.open(Holder::Alert(k), None);
                    // The kind first, always: a title says more, not what it is.
                    let html = match title {
                        "" => label.to_string(),
                        t => format!("{label}: {}", inline(t, &Inside(r, false))),
                    };
                    out.block(Block::Label {
                        class: "alert-title",
                        icon: Some(alert_icon(label)),
                        html: &html,
                    });
                    blocks(&inner[1..], r, out);
                    out.close();
                    out.markup("</div>");
                }
                _ => {
                    out.markup("<blockquote>");
                    out.open(Holder::Quote, None);
                    blocks(&inner, r, out);
                    out.close();
                    out.markup("</blockquote>");
                }
            }
            continue;
        }
        if let Some((m, rest)) = list_marker(l)
            && (para.is_empty()
                || (m.interrupts(rest) && !l[..m.indent].contains('\t') && m.indent <= 3))
        {
            flush(&mut para, out);
            i = list(lines, i, r, out);
            continue;
        }
        if para.is_empty()
            && i + 1 < lines.len()
            && table_row(l).is_some()
            && let Some(al) = alignments(lines[i + 1])
        {
            let row = |tag: &str, cells: &[&str]| -> String {
                (cells.iter().enumerate())
                    .map(|(k, c)| cell(tag, c, al.get(k).copied().unwrap_or(""), r))
                    .collect()
            };
            let head = table_row(l).unwrap_or_default();
            out.markup("<div class=\"table-wrap\"><table><thead>");
            out.block(Block::Row(&row("th", &head)));
            out.markup("</thead><tbody>");
            let mut j = i + 2;
            while j < lines.len()
                && let Some(cells) = table_row(lines[j])
            {
                out.block(Block::Row(&row("td", &cells)));
                j += 1;
            }
            out.markup("</tbody></table></div>");
            i = j;
            continue;
        }
        if let Some(rest) = l.strip_prefix("[^")
            && let Some(close) = rest.find("]:")
        {
            flush(&mut para, out);
            let name = &rest[..close];
            let mut text = vec![rest[close + 2..].trim()];
            i += 1;
            while i < lines.len() && lines[i].starts_with("  ") && !lines[i].trim().is_empty() {
                text.push(lines[i].trim());
                i += 1;
            }
            notes::as_labelled(name, &inline(&text.join(" "), r), out);
            continue;
        }
        // Spaces at its end may be a line break.
        para.push(ws(l));
        i += 1;
    }
    flush(&mut para, out);
}

/// A formula on lines of its own: drawn, or its source and why it isn't.
fn formula(src: &str, out: &mut dyn Sink) {
    match crate::tex::mathml(src, true) {
        Ok(html) => out.block(Block::Math { src, html: &html }),
        Err(why) => out.block(Block::Code {
            lang: "math",
            code: src,
            label: Some(&format!("{}: {why}", fence_words("math"))),
        }),
    }
}

/// A drawn formula, `html`, with its source as written: that is what is copied, and what is
/// neither seen nor found nor read aloud.
fn drawn(written: &str, html: &str) -> String {
    let src = escape(written);
    format!(
        "<span class=\"math\" data-src=\"{src}\"><span class=\"math-src no-find\" aria-hidden=\"true\">{src}</span>{html}</span>"
    )
}

/// A formula in a line, `written` with its dollars: drawn where the text is read, else its source.
fn formula_in_line(src: &str, written: &str, r: &dyn Resolve) -> String {
    let code = |more: &str| {
        format!(
            "<code class=\"math-written\"{more}>{}</code>",
            escape(written)
        )
    };
    match r.reads().map(|_| crate::tex::mathml(src, false)) {
        None => code(""),
        Some(Ok(html)) => drawn(written, &html),
        Some(Err(why)) => code(&format!(" title=\"Shown as written: {}\"", escape(&why))),
    }
}

fn cell(tag: &str, c: &str, align: &str, r: &dyn Resolve) -> String {
    let style = if align.is_empty() {
        String::new()
    } else {
        format!(" style=\"text-align:{align}\"")
    };
    // A `|` of the cell's own is written `\|`, also in code and in a formula.
    let html = inline(&c.replace("\\|", "|"), &Inside(r, false));
    format!("<{tag}{style}>{html}</{tag}>")
}

/// A list starting at `i`; answers the line after it. The list goes on while its items
/// stand at its indent with a marker of its kind; a numbered list keeps its first number.
fn list(lines: &[&str], mut i: usize, r: &dyn Resolve, out: &mut dyn Sink) -> usize {
    let Some((head, _)) = list_marker(lines[i]) else {
        return i + 1;
    };
    let r: &dyn Resolve = &Inside(r, false);
    let (indent, kind) = (head.indent, head.kind);
    let same = |l: &str| list_marker(l).is_some_and(|(m, _)| m.indent == indent && m.kind == kind);
    if !head.ordered() {
        out.markup("<ul>");
    } else if head.start == 1 {
        out.markup("<ol>");
    } else {
        out.markup(&format!("<ol start=\"{}\">", head.start));
    }
    // The browser numbers on from the first number; so do the leaves.
    let mut number = head.start;
    while i < lines.len() && same(lines[i]) {
        let Some((m, first)) = list_marker(lines[i]) else {
            break;
        };
        // Lines under the item lose the indent of its content, at most.
        let content = indent + m.width;
        let mut body = vec![first.to_string()];
        i += 1;
        while i < lines.len() {
            let l = lines[i];
            let lind = l.len() - ws(l).len();
            if l.trim().is_empty() {
                if i + 1 < lines.len()
                    && lines[i + 1].len() - ws(lines[i + 1]).len() > indent
                    && !lines[i + 1].trim().is_empty()
                {
                    body.push(String::new());
                    i += 1;
                    continue;
                }
                break;
            }
            if lind <= indent && list_marker(l).is_some() {
                break;
            }
            if lind <= indent && list_marker(l).is_none() && lind < 2 {
                // A rule ends the list; a line that would underline a heading is text
                // here, as CommonMark reads a lazy line.
                if is_rule(l) {
                    break;
                }
                if tyr_core::markdown::setext_underline(l).is_some()
                    && let Some(last) = body.last_mut()
                {
                    last.push(' ');
                    last.push_str(l.trim());
                    i += 1;
                    continue;
                }
                // A lazy continuation line of the paragraph.
                body.push(ws(l).to_string());
                i += 1;
                continue;
            }
            let strip = content.min(lind);
            body.push(l[strip..].to_string());
            i += 1;
        }
        let refs: Vec<&str> = body.iter().map(String::as_str).collect();
        let (task, refs) = match refs.first().map(|f| f.trim_start()) {
            Some(f) if f.starts_with("[ ] ") || f.starts_with("[x] ") || f.starts_with("[X] ") => {
                let mut v = refs.clone();
                let checked = !f.starts_with("[ ]");
                v[0] = &refs[0].trim_start()[4..];
                (Some(checked), v)
            }
            _ => (None, refs),
        };
        out.markup("<li>");
        out.open(
            Holder::Item,
            Some(if head.ordered() {
                Bullet::Number(number)
            } else {
                Bullet::Bullet
            }),
        );
        number += 1;
        if let Some(c) = task {
            out.block(Block::Task(c));
        }
        if refs.len() == 1 {
            // A tight item's single paragraph is drawn without its margin.
            out.block(Block::Para {
                html: &inline(refs[0], r),
                tight: true,
            });
        } else {
            blocks(&refs, r, out);
        }
        out.close();
        out.markup("</li>");
        while i < lines.len() && lines[i].trim().is_empty() {
            if i + 1 < lines.len() && same(lines[i + 1]) {
                i += 1;
            } else {
                break;
            }
        }
    }
    out.markup(if head.ordered() { "</ol>" } else { "</ul>" });
    i
}

/// Inline markup: code spans, formulas, emphasis, links, addresses, footnote references, tyr's
/// references.
pub fn inline(s: &str, r: &dyn Resolve) -> String {
    let mut out = String::new();
    let b = s.as_bytes();
    let marks = Marks::of(s);
    let mut i = 0;
    let mut text_start = 0;
    while i < b.len() {
        let Some((html, len)) = piece(s, i, &marks, r) else {
            // Backticks without an end are text, all of them.
            i += match b[i] {
                b'`' => run(s, i),
                _ => s[i..].chars().next().map_or(1, char::len_utf8),
            };
            continue;
        };
        push_text(&mut out, &s[text_start..i]);
        out.push_str(&html);
        i += len;
        text_start = i;
    }
    push_text(&mut out, &s[text_start..]);
    out
}

/// Text escaped, its line ends as spaces.
fn push_text(out: &mut String, text: &str) {
    out.push_str(&escape(text).replace('\n', " "));
}

/// How many backticks stand at `i`.
fn run(s: &str, i: usize) -> usize {
    s[i..].bytes().take_while(|&x| x == b'`').count()
}

/// The markup at byte `i` of `s`, whose `marks` these are, as HTML, and its length; `None` for
/// text.
fn piece(s: &str, i: usize, marks: &Marks, r: &dyn Resolve) -> Option<(String, usize)> {
    let b = s.as_bytes();
    let rest = &s[i..];
    match b[i] {
        b'\\' => match b.get(i + 1)? {
            // At a line's end: a line break that is kept.
            b'\n' => Some(("<br>".into(), 2)),
            c if c.is_ascii_punctuation() => Some((escape(&s[i + 1..i + 2]), 2)),
            _ => None,
        },
        // Two spaces or more at a line's end: one too.
        b' ' if rest.starts_with("  ") => {
            let n = rest.len() - rest.trim_start_matches(' ').len();
            (b.get(i + n) == Some(&b'\n')).then(|| ("<br>".into(), n + 1))
        }
        // A `<` as text, as one before `tyr-` is written.
        b'&' => rest.starts_with("&lt;").then(|| ("&lt;".into(), 4)),
        b'`' => {
            let (n, len) = (run(s, i), marks.code_len(i)?);
            let code = escape(s[i + n..i + len - n].trim());
            Some((format!("<code>{code}</code>"), len))
        }
        b'$' => {
            let m = marks.math_at(i)?;
            Some((formula_in_line(m.src, &s[i..i + m.len], r), m.len))
        }
        b'h' | b'w' if !r.in_link() => address_at(s, i).map(web_link),
        b'<' => {
            if rest.starts_with("<tyr-ref")
                && let Some(done) = tyr_ref(rest, r)
            {
                return Some(done);
            }
            if let Some(n) = (["<br>", "<br/>", "<br />"].iter()).find(|t| rest.starts_with(**t)) {
                return Some(("<br>".into(), n.len()));
            }
            let a = bracketed_address(s, i)?;
            Some(match r.in_link() {
                true => (escape(&a.shown), a.len),
                false => web_link(a),
            })
        }
        b'!' if rest[1..].starts_with('[') => image(rest, r),
        b'[' => {
            if let Some(done) = footnote(rest, r) {
                return Some(done);
            }
            link(&marks.link_at(i)?, r)
        }
        b'*' => stars(s, i, marks, r).or_else(|| emphasis(s, i, marks, r)),
        b'_' => emphasis(s, i, marks, r),
        b'~' if rest.starts_with("~~") => {
            let end = closes(s, i + 2, "~~", marks)?;
            Some((
                format!("<del>{}</del>", inline(&s[i + 2..end], r)),
                end + 2 - i,
            ))
        }
        _ => None,
    }
}

/// A web or mail address as a link in a new tab, and its length.
fn web_link(a: tyr_core::markdown::Address) -> (String, usize) {
    let html = format!(
        "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}</a>",
        escape(&a.url),
        escape(&a.shown)
    );
    (html, a.len)
}

/// The footnote reference that `s` starts with. In a text that is read one without a note is
/// text as written.
fn footnote(s: &str, r: &dyn Resolve) -> Option<(String, usize)> {
    if r.reads().is_some() {
        let label = tyr_core::markdown::footnote_reference(s)?;
        let html = r.notes()?.reference(label, r.in_link())?;
        return Some((html, label.len() + 3));
    }
    let rest = s.strip_prefix("[^")?;
    let end = rest
        .find(['[', ']'])
        .filter(|e| rest[*e..].starts_with(']'))?;
    Some((
        format!("<sup class=\"fn\">{}</sup>", escape(&rest[..end])),
        end + 3,
    ))
}

/// The length of what holds no mark of emphasis at byte `i` of `s`: code, a formula, an address,
/// a link, a tag, an escaped character; else 0.
fn whole(s: &str, i: usize, marks: &Marks) -> usize {
    let len = match s.as_bytes()[i] {
        b'\\' => Some(1 + s[i + 1..].chars().next().map_or(0, char::len_utf8)),
        b'`' => Some(marks.code_len(i).unwrap_or_else(|| run(s, i))),
        b'$' => marks.math_at(i).map(|m| m.len),
        b'h' | b'w' => address_at(s, i).map(|a| a.len),
        b'[' => marks.link_at(i).map(|l| l.len),
        // A tag or an address, not a "less than".
        b'<' if s[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/') => {
            let end = s[i + 1..].find(['<', '>']);
            end.filter(|e| s[i + 1 + e..].starts_with('>'))
                .map(|e| e + 2)
        }
        _ => None,
    };
    len.unwrap_or(0)
}

/// Where `mark` first stands in `s` from byte `from`, outside what is [`whole`].
fn closes(s: &str, from: usize, mark: &str, marks: &Marks) -> Option<usize> {
    let mut i = from;
    while i < s.len() {
        if s[i..].starts_with(mark) {
            return Some(i);
        }
        i += match whole(s, i, marks) {
            0 => s[i..].chars().next().map_or(1, char::len_utf8),
            n => n,
        };
    }
    None
}

/// Bold or italic text between the marks at byte `i` and the next like them.
fn emphasis(s: &str, i: usize, marks: &Marks, r: &dyn Resolve) -> Option<(String, usize)> {
    let b = s.as_bytes();
    let c = b[i];
    let n = if *b.get(i + 1)? == c { 2 } else { 1 };
    let word_before = i > 0 && (b[i - 1] as char).is_alphanumeric();
    if s[i + n..].starts_with(' ') || c == b'_' && word_before {
        return None;
    }
    let end = closes(s, i + n, &s[i..i + n], marks)?;
    let text = &s[i + n..end];
    let word_after = (b.get(end + n)).is_some_and(|b| (*b as char).is_alphanumeric());
    if text.is_empty() || text.ends_with(' ') || c == b'_' && word_after {
        return None;
    }
    let tag = if n == 2 { "strong" } else { "em" };
    Some((format!("<{tag}>{}</{tag}>", inline(text, r)), end + n - i))
}

/// Bold and italic text from the `*`s at byte `at` of `s` to where all of them are closed,
/// also one in the other (`***both***`, `*a **b***`), and its length; `None` when they do
/// not close in order.
fn stars(s: &str, at: usize, marks: &Marks, r: &dyn Resolve) -> Option<(String, usize)> {
    let b = s.as_bytes();
    let tag = |bold: bool| if bold { "strong" } else { "em" };
    // The pieces: a text, or a tag opened or closed. `open`: the open marks (bold or not)
    // and the piece that opened each. Texts are read only once all is closed: a link in them may
    // hold marks again.
    enum Piece {
        Text(usize, usize),
        Tag(String),
    }
    let mut out: Vec<Piece> = Vec::new();
    let mut open: Vec<(bool, usize)> = Vec::new();
    let (mut i, mut from) = (at, at);
    while i < b.len() {
        if b[i] != b'*' {
            i += whole(s, i, marks).max(1);
            continue;
        }
        let n = b[i..].iter().take_while(|c| **c == b'*').count();
        let opens = s[i + n..]
            .chars()
            .next()
            .is_some_and(|c| !c.is_whitespace());
        let closes = s[at..i]
            .chars()
            .next_back()
            .is_some_and(|c| !c.is_whitespace());
        if n > 3 || i == at && !opens {
            return None;
        }
        if !(opens || closes) {
            i += n;
            continue;
        }
        out.push(Piece::Text(from, i));
        let mut left = n;
        while left > 0 {
            let k = open.len();
            let wanted = |bold: bool| left >= if bold { 2 } else { 1 } && (left != 2 || bold);
            // Two opened by one `***`: the one that closes first is the inner.
            if closes
                && k == 2
                && !wanted(open[1].0)
                && open[0].1 + 1 == open[1].1
                && wanted(open[0].0)
            {
                let (x, y) = (open[0].1, open[1].1);
                out.swap(x, y);
                open = vec![(open[1].0, x), (open[0].0, y)];
            }
            let k = open.len();
            let bold = if closes && k > 0 && wanted(open[k - 1].0) {
                let (bold, _) = open.pop()?;
                out.push(Piece::Tag(format!("</{}>", tag(bold))));
                bold
            } else {
                let bold = left > 1;
                if !opens || open.iter().any(|o| o.0 == bold) {
                    return None;
                }
                open.push((bold, out.len()));
                out.push(Piece::Tag(format!("<{}>", tag(bold))));
                bold
            };
            left -= if bold { 2 } else { 1 };
            if open.is_empty() {
                // What is left of the `*`s starts another.
                let html = out.iter().map(|p| match p {
                    Piece::Text(a, b) => inline(&s[*a..*b], r),
                    Piece::Tag(t) => t.clone(),
                });
                return Some((html.collect(), i + n - left - at));
            }
        }
        i += n;
        from = i;
    }
    None
}

fn item_link(key: &str, label: &str, title: Option<&str>) -> String {
    format!(
        // The address of the item in this view, for hovering and a new tab.
        "<a class=\"ref\" href=\"?item={}\" data-item=\"{}\"{}>{}</a>",
        escape(&crate::state::encode(key)),
        escape(key),
        title
            .map(|t| format!(" title=\"{}\"", escape(t)))
            .unwrap_or_default(),
        label
    )
}

fn link(l: &tyr_core::markdown::Link, r: &dyn Resolve) -> Option<(String, usize)> {
    let (text, url) = (l.label, &*l.url);
    let within = &Inside(r, true);
    // In another link's text it is that one's.
    if r.in_link() {
        return Some((inline(text, r), l.len));
    }
    let key = text.split(':').next().unwrap_or("").trim();
    let label = inline(text, within);
    let html = if !url.starts_with("http")
        && !key.is_empty()
        && let Some((k, title)) = r.item(key)
    {
        item_link(&k, &label, Some(&title))
    } else if url.starts_with("http://")
        || url.starts_with("https://")
        || url.starts_with("mailto:")
    {
        format!(
            "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{label}</a>",
            escape(url)
        )
    } else if let Some((href, file, anchor)) = r.doc(url) {
        format!(
            "<a class=\"doc-link\" href=\"{}\" data-doc=\"{}\" data-anchor=\"{}\" title=\"{}\">{label}</a>",
            escape(&href),
            escape(&file),
            escape(&anchor),
            escape(url)
        )
    } else {
        format!(
            "<span class=\"link\" title=\"{}\">{label}</span>",
            escape(url)
        )
    };
    Some((html, l.len))
}

/// An image's description, its address and its length in `s`, which starts with `![`.
fn image_parts(s: &str) -> Option<(&str, Cow<'_, str>, usize)> {
    let close = 2 + s[2..].find(['[', ']'])?;
    let (url, len) = link_address(s[close..].strip_prefix("](")?)?;
    Some((s[2..close].trim(), url, close + 2 + len))
}

/// The addresses of the images in `text`, with some that only look like one (in code).
pub fn image_addresses(text: &str) -> Vec<Cow<'_, str>> {
    (text.match_indices("!["))
        .filter_map(|(at, _)| Some(image_parts(&text[at..])?.1))
        .collect()
}

/// An image `![alt](url)`: the picture where `r` has it, in the text's place for it, or why
/// it isn't shown; else a label naming it. One of another website is always a label, whose
/// link opens it in a new tab: nothing is fetched from there on reading (ADR 0020).
fn image(s: &str, r: &dyn Resolve) -> Option<(String, usize)> {
    let (alt, url, len) = image_parts(s)?;
    let url = &*url;
    let label = match alt {
        "" => "image".to_string(),
        a => format!("image: {}", escape(a)),
    };
    let html = if (url.starts_with("http://") || url.starts_with("https://")) && !r.in_link() {
        format!(
            "<a class=\"img\" href=\"{0}\" title=\"{0}\" target=\"_blank\" rel=\"noreferrer\">{label}</a>",
            escape(url)
        )
    } else {
        match r.image(url) {
            Some(Image::Shown {
                src,
                width,
                height,
                opens,
            }) => picture(alt, url, &escape(&src), (width, height), opens),
            Some(Image::Not(why)) => no_image(&why, alt, url),
            None => format!(
                "<span class=\"img\" title=\"{}\">{label}</span>",
                escape(url)
            ),
        }
    };
    Some((html, len))
}

/// A picture at `src` (escaped) in a box of its proportions, which `tyr.css` fits into the
/// column and the window: it is as large before it is loaded.
fn picture(alt: &str, url: &str, src: &str, (w, h): (f64, f64), opens: bool) -> String {
    let (url, alt) = (escape(url), escape(alt));
    let alt = if alt.is_empty() { &url } else { &alt };
    let img = format!(
        "<img src=\"{src}\" alt=\"{alt}\" data-address=\"{url}\" loading=\"lazy\" decoding=\"async\" style=\"--width:{w}px;--ratio:{:.5}\">",
        w / h
    );
    match opens {
        true => format!(
            "<a class=\"picture\" href=\"{src}\" title=\"{alt}\" target=\"_blank\" rel=\"noreferrer\">{img}</a>"
        ),
        false => format!("<span class=\"picture\" title=\"{alt}\">{img}</span>"),
    }
}

/// What stands in the place of an image that can't be shown: `why`, and its description.
pub fn no_image(why: &str, alt: &str, url: &str) -> String {
    let alt = match alt {
        "" => String::new(),
        a => format!(" ({})", escape(a)),
    };
    format!(
        "<span class=\"img missing\" title=\"{}\">{}{alt}</span>",
        escape(url),
        escape(why)
    )
}

fn tyr_ref(s: &str, r: &dyn Resolve) -> Option<(String, usize)> {
    let open_end = s.find('>')?;
    let head = &s[..open_end];
    let target = attr(head, "target").unwrap_or("");
    let (inner, len) = if head.ends_with('/') {
        ("", open_end + 1)
    } else {
        let close = open_end + 1 + s[open_end + 1..].find("</tyr-ref>")?;
        (&s[open_end + 1..close], close + "</tyr-ref>".len())
    };
    let shown = if inner.trim().is_empty() {
        target
    } else {
        inner.trim()
    };
    // In a link's text it is that one's.
    if r.in_link() {
        return Some((inline(shown, r), len));
    }
    Some(match r.item(target) {
        // Its text is a link already, also where it holds one.
        Some((key, title)) => {
            let label = inline(shown, &Inside(r, true));
            (item_link(&key, &label, Some(&title)), len)
        }
        // Another project's item, or the items are not read yet: the index, which lacks it,
        // says nothing about it.
        None if attr(head, "project").is_some() || !r.read() => {
            let shown = match inner.trim() {
                "" => escape(&target.chars().take(8).collect::<String>()),
                _ => inline(shown, r),
            };
            let title = attr(head, "project")
                .map(|p| format!(" title=\"in {}\"", escape(p)))
                .unwrap_or_default();
            (format!("<span class=\"ref\"{title}>{shown}</span>"), len)
        }
        None => (
            format!(
                "<span class=\"ref missing\" title=\"no item {}\">{}</span>",
                escape(target),
                inline(shown, r)
            ),
            len,
        ),
    })
}

#[cfg(test)]
mod tests;
