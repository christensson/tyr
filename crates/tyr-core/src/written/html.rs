//! The writer of a page: a [`super::tree`] as one HTML file for a reader without tyr, which
//! loads nothing and runs nothing. All text goes through [`escape`], so none of it becomes
//! markup, and a link leads only to a place in the page, or to tyr's list of known issues
//! (ADR 0074).

use std::collections::{HashMap, HashSet};
use std::fmt::Write;

use super::MARKER;
use super::tree::*;
use crate::diff::Op;

/// How a page starts, by which `--out` knows one.
pub const START: &str = "<!DOCTYPE html>\n";

/// The whole style: small beside any report.
const STYLE: &str = include_str!("page.css");

/// Nothing is fetched, run or sent, whatever a text of the project holds.
const POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'";

/// The whole report as a page.
pub fn page(r: &Report) -> String {
    let mut p = Page {
        places: Places::of(r),
        ..Page::default()
    };
    let title = escaped(&r.page_title);
    p.out = format!(
        "{START}{MARKER}\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n\
         <meta name=\"viewport\" content=\"width=device-width\">\n\
         <title>{title}</title>\n<style>\n{STYLE}</style>\n</head>\n<body>\n<header>\n<h1>"
    );
    p.text(&r.page_title);
    p.out.push_str("</h1>\n");
    // The verdict is above the contents: it is what a reader looks for first.
    let top = (r.blocks.iter())
        .position(|b| matches!(b, Block::Section(_)))
        .unwrap_or(r.blocks.len());
    let (verdict, sections) = r.blocks.split_at(top);
    p.blocks(verdict);
    p.out.push_str("</header>\n");
    p.contents(sections);
    p.out.push_str("<main>\n");
    p.blocks(sections);
    if let Some(l) = &r.last {
        p.paragraph(l);
    }
    p.out.push_str("</main>\n</body>\n</html>\n");
    p.out
}

#[derive(Default)]
struct Page<'a> {
    out: String,
    places: Places<'a>,
    /// The anchor of each section, in order.
    sections: std::vec::IntoIter<String>,
    /// The items whose row of the trace has its anchor.
    traced: HashSet<&'a str>,
}

/// Where the page tells of an item, by its name.
#[derive(Default)]
struct Places<'a> {
    homes: HashSet<&'a str>,
    trace: HashSet<&'a str>,
}

impl<'a> Places<'a> {
    fn of(r: &'a Report) -> Places<'a> {
        let mut homes: HashMap<&str, usize> = HashMap::new();
        let mut trace = HashSet::new();
        let mut see = |l: &'a Line| match named_first(l) {
            Some((name, At::Home)) => *homes.entry(name).or_default() += 1,
            Some((name, At::Trace)) => {
                trace.insert(name);
            }
            Some((_, At::Mention | At::Bare)) | None => {}
        };
        for b in &r.blocks {
            let Block::Section(s) = b else { continue };
            for b in &s.body {
                match b {
                    Block::Heading(_, l) => see(l),
                    Block::Table(t) => t.rows.iter().filter_map(|r| r.first()).for_each(&mut see),
                    _ => {}
                }
            }
        }
        let links = |name: &str| is_anchor(name) && !r.shared.contains(name);
        trace.retain(|name| links(name) && homes.get(name).is_none_or(|n| *n == 1));
        Places {
            homes: (homes.into_iter())
                .filter(|(name, n)| *n == 1 && links(name))
                .map(|(name, _)| name)
                .collect(),
            trace,
        }
    }

    /// The address in the page that a name leads to from a place, where there is one.
    fn link(&self, name: &str, at: At) -> Option<String> {
        let home = || (self.homes.contains(name)).then(|| address("", name));
        let trace = || (self.trace.contains(name)).then(|| address("t.", name));
        match at {
            At::Home => trace(),
            At::Trace => home(),
            At::Mention => home().or_else(trace),
            At::Bare => None,
        }
    }
}

/// The item that a heading or a row starts with.
fn named_first(l: &Line) -> Option<(&str, At)> {
    match l.0.first()? {
        Inline::Item(name, at) => Some((name, *at)),
        Inline::Strong(l) => named_first(l),
        _ => None,
    }
}

/// Whether `name` can be an anchor: none with white space, none that a section or a row of
/// the trace may have, and none that reads otherwise as part of an address.
fn is_anchor(name: &str) -> bool {
    let other = |c: char| c.is_whitespace() || c.is_control() || c == '%';
    !name.is_empty() && !name.contains(other) && !name.starts_with("s.") && !name.starts_with("t.")
}

/// `#` and the anchor `name` after `before`, percent-encoded but for letters, digits, `-._~`.
fn address(before: &str, name: &str) -> String {
    let mut out = format!("#{before}");
    for b in name.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(b))
            }
            b => _ = write!(out, "%{b:02X}"),
        }
    }
    out
}

/// `t` as text, or as the value of an attribute in quotes: the one place that escapes. A
/// control character is shown as the sign for one that can't be, and so is one that turns the
/// direction of writing: it would turn tyr's words beside it.
fn escape(out: &mut String, t: &str) {
    for c in t.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\n' | '\t' => out.push(c),
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => out.push('\u{fffd}'),
            c if c.is_control() => out.push('\u{fffd}'),
            c => out.push(c),
        }
    }
}

fn escaped(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    escape(&mut out, t);
    out
}

/// The words of a line, for the contents.
fn plain(out: &mut String, l: &Line) {
    for i in &l.0 {
        match i {
            Inline::Text(t)
            | Inline::Said(t)
            | Inline::Code(t)
            | Inline::Item(t, _)
            | Inline::Title(t) => out.push_str(t),
            Inline::Strong(l) | Inline::Aside(l) => plain(out, l),
            Inline::Status(word, _) => out.push_str(word),
            Inline::KnownIssues => out.push_str(KNOWN_ISSUES),
            Inline::Break | Inline::Soft => out.push(' '),
        }
    }
}

/// Whether `l` has a word so long that a table with it may be wider than paper, where nobody
/// can scroll: it may break anywhere there.
fn holds_long_word(l: &Line) -> bool {
    const LONG: usize = 30;
    let mut text = String::new();
    plain(&mut text, l);
    let mut words = text.split(|c: char| c.is_whitespace() || c == '-');
    words.any(|w| w.len() > LONG && w.chars().count() > LONG)
}

/// The anchor of a section: the first words of its title, and a number where another has it.
fn section_anchor(title: &str, taken: &mut HashMap<String, usize>) -> String {
    let mut slug = String::from("s");
    let words = title.split(|c: char| !c.is_ascii_alphanumeric());
    for w in words.filter(|w| !w.is_empty()) {
        if slug.len() > 1 && slug.len() + w.len() > 40 {
            break;
        }
        slug.push(if slug.len() == 1 { '.' } else { '-' });
        slug.push_str(&w.to_ascii_lowercase());
    }
    let n = taken.entry(slug.clone()).or_default();
    *n += 1;
    match n {
        1 if slug.len() > 1 => slug,
        // `_` is in no anchor made of words.
        n => format!("{slug}._{n}"),
    }
}

impl<'a> Page<'a> {
    fn text(&mut self, t: &str) {
        escape(&mut self.out, t);
    }

    /// The sections with their counts, each a link to it.
    fn contents(&mut self, blocks: &[Block]) {
        let mut taken = HashMap::new();
        let mut anchors = Vec::new();
        self.out.push_str("<nav aria-label=\"Contents\"><ul>\n");
        for b in blocks {
            let Block::Section(s) = b else { continue };
            let (mut title, mut count) = (String::new(), String::new());
            plain(&mut title, &s.title);
            plain(&mut count, &s.count);
            let anchor = section_anchor(&title, &mut taken);
            _ = write!(self.out, "<li><a href=\"{}\">", address("", &anchor));
            self.text(&title);
            self.out.push_str("</a>");
            // What follows is of a part of it, and stands at the section.
            if let Some(count) = count.split(';').next().filter(|c| !c.is_empty()) {
                self.out.push_str(" <small>");
                self.text(count);
                self.out.push_str("</small>");
            }
            self.out.push_str("</li>\n");
            anchors.push(anchor);
        }
        self.out.push_str("</ul></nav>\n");
        self.sections = anchors.into_iter();
    }

    fn blocks(&mut self, all: &'a [Block]) {
        let mut k = 0;
        while let Some(b) = all.get(k) {
            k += 1;
            let Block::Verdict(parts) = b else {
                self.block(b);
                continue;
            };
            // Lines of the verdict below each other are one list of facts.
            self.out.push_str("<dl>\n");
            self.verdict(parts);
            while let Some(Block::Verdict(parts)) = all.get(k) {
                self.verdict(parts);
                k += 1;
            }
            self.out.push_str("</dl>\n");
        }
    }

    fn verdict(&mut self, parts: &'a [Labelled]) {
        for p in parts {
            self.fact(&p.label, &p.words);
        }
    }

    fn fact(&mut self, name: &'a Line, value: &'a Line) {
        self.within("dt", name);
        self.within("dd", value);
        self.out.push('\n');
    }

    fn block(&mut self, b: &'a Block) {
        #[cfg(test)]
        crate::growth::step();
        match b {
            // A section has the level 2, and what stands in it the next, whatever it is in
            // Markdown.
            Block::Heading(_, l) => {
                self.out.push_str("<h3");
                self.anchor(l);
                self.out.push('>');
                self.line(l);
                self.out.push_str("</h3>\n");
            }
            Block::Section(s) => {
                let anchor = self.sections.next().unwrap_or_default();
                _ = write!(self.out, "<h2 id=\"{}\">", escaped(&anchor));
                self.line(&s.title);
                if !s.count.is_empty() {
                    self.out.push(' ');
                    self.within("small", &s.count);
                }
                self.out.push_str("</h2>\n");
                self.blocks(&s.body);
            }
            Block::Verdict(parts) => {
                self.out.push_str("<dl>\n");
                self.verdict(parts);
                self.out.push_str("</dl>\n");
            }
            Block::Facts(facts) => {
                self.out.push_str("<dl>\n");
                facts
                    .iter()
                    .for_each(|(name, value)| self.fact(name, value));
                self.out.push_str("</dl>\n");
            }
            Block::Table(t) => self.table(t),
            Block::List(entries) => {
                self.out.push_str("<ul>\n");
                entries.iter().for_each(|e| self.entry(e));
                self.out.push_str("</ul>\n");
            }
            Block::Para(l) => self.paragraph(l),
            Block::Notes(notes) => {
                for n in notes {
                    self.out.push_str("<p>note: ");
                    self.line(n);
                    self.out.push_str("</p>\n");
                }
            }
            Block::Quote(q) => self.quote(q),
            Block::Diff(lines) => {
                self.out.push_str("<pre>");
                lines.iter().for_each(|(op, l)| self.code_line(*op, "", l));
                self.out.push_str("</pre>\n");
            }
        }
    }

    fn paragraph(&mut self, l: &'a Line) {
        self.within("p", l);
        self.out.push('\n');
    }

    /// `l` as the element `tag`.
    fn within(&mut self, tag: &str, l: &'a Line) {
        _ = write!(self.out, "<{tag}>");
        self.line(l);
        _ = write!(self.out, "</{tag}>");
    }

    /// The `id` of a heading or a row that is the place of the item it starts with.
    fn anchor(&mut self, l: &'a Line) {
        let Some((name, at)) = named_first(l) else {
            return;
        };
        let before = match at {
            At::Home if self.places.homes.contains(name) => "",
            // The first of its rows.
            At::Trace if self.places.trace.contains(name) && self.traced.insert(name) => "t.",
            At::Home | At::Trace | At::Mention | At::Bare => return,
        };
        _ = write!(self.out, " id=\"{before}{}\"", escaped(name));
    }

    /// A table in a frame of its own, which scrolls where it is too wide; a row is a line.
    fn table(&mut self, t: &'a Table) {
        self.out.push_str("<div class=\"t\"><table>\n<thead><tr>");
        self.cells("th", &t.heads, t.numbers);
        self.out.push_str("</tr></thead>\n<tbody>\n");
        for r in &t.rows {
            #[cfg(test)]
            crate::growth::step();
            self.out.push_str("<tr");
            if let Some(first) = r.first() {
                self.anchor(first);
            }
            self.out.push('>');
            self.cells("td", r, t.numbers);
            self.out.push_str("</tr>\n");
        }
        self.out.push_str("</tbody>\n</table></div>\n");
    }

    fn cells(&mut self, tag: &str, cells: &'a [Line], numbers: usize) {
        for (k, c) in cells.iter().enumerate() {
            let class = match k < numbers {
                false => " class=\"n\"",
                true if holds_long_word(c) => " class=\"l\"",
                true => "",
            };
            _ = write!(self.out, "<{tag}{class}>");
            self.line(c);
            _ = write!(self.out, "</{tag}>");
        }
    }

    fn entry(&mut self, e: &'a Entry) {
        #[cfg(test)]
        crate::growth::step();
        self.out.push_str("<li>");
        self.line(&e.line);
        if !e.below.is_empty() {
            self.out.push_str("\n<ul>\n");
            for l in &e.below {
                self.within("li", l);
                self.out.push('\n');
            }
            self.out.push_str("</ul>\n");
        }
        if let Some(q) = &e.quote {
            self.out.push('\n');
            self.quote(q);
        }
        self.out.push_str("</li>\n");
    }

    fn line(&mut self, l: &'a Line) {
        l.0.iter().for_each(|i| self.inline(i));
    }

    fn inline(&mut self, i: &'a Inline) {
        match i {
            Inline::Text(t) | Inline::Said(t) | Inline::Title(t) => self.text(t),
            Inline::Code(t) => self.code(t),
            Inline::Strong(l) => match l.0.as_slice() {
                // A name stands out by itself.
                [name @ Inline::Item(..)] => self.inline(name),
                _ => self.within("b", l),
            },
            Inline::Item(name, at) => match self.places.link(name, *at) {
                Some(to) => {
                    _ = write!(self.out, "<a href=\"{to}\">");
                    self.text(name);
                    self.out.push_str("</a>");
                }
                None => self.code(name),
            },
            Inline::Status(word, state) => {
                let class = match state {
                    State::Good => "ok",
                    State::Bad => "err",
                    State::Open => "warn",
                    State::Aside => return self.text(word),
                };
                _ = write!(self.out, "<b class=\"{class}\">");
                self.text(word);
                self.out.push_str("</b>");
            }
            Inline::KnownIssues => {
                _ = write!(self.out, "<a href=\"{KNOWN_ISSUES}\">{KNOWN_ISSUES}</a>");
            }
            Inline::Aside(l) => self.within("small", l),
            Inline::Break => self.out.push_str("<br>"),
            Inline::Soft => self.out.push(' '),
        }
    }

    fn code(&mut self, t: &str) {
        self.out.push_str("<code>");
        self.text(t);
        self.out.push_str("</code>");
    }

    /// The text of an item as its author wrote it, mark-up included, its changed words marked.
    fn quote(&mut self, q: &'a Quote) {
        let mut lines: &[Quoted] = &q.lines;
        while let Some((last, before)) = lines.split_last()
            && is_blank(last)
        {
            lines = before;
        }
        // Its white space is shown. Each line has its end: the last one's adds no line, before
        // a block of code as little as at the quote's end.
        self.out.push_str("<blockquote>");
        for l in lines {
            match l {
                Quoted::Words(pieces) => {
                    self.words(pieces, q.plain);
                    self.out.push('\n');
                }
                Quoted::Code(lines) => {
                    self.out.push_str("<pre>");
                    lines.iter().for_each(|l| self.code_line(Op::Equal, "", l));
                    self.out.push_str("</pre>");
                }
                Quoted::Diff(lines) => {
                    self.out.push_str("<pre>");
                    for (op, l) in lines {
                        let sign = match op {
                            Op::Equal => " ",
                            Op::Delete => "-",
                            Op::Insert => "+",
                        };
                        self.code_line(*op, sign, l);
                    }
                    self.out.push_str("</pre>");
                }
            }
        }
        self.out.push_str("</blockquote>\n");
    }

    fn code_line(&mut self, op: Op, sign: &str, l: &str) {
        #[cfg(test)]
        crate::growth::step();
        self.marked(op, |p| {
            p.out.push_str(sign);
            p.text(l.trim_end_matches('\r'));
        });
        self.out.push('\n');
    }

    /// A line in its pieces: a heading bold, a row of a table in the letters of code.
    fn words(&mut self, pieces: &[Piece], plain: bool) {
        #[cfg(test)]
        crate::growth::step_by(pieces.len());
        let mut start = String::new();
        for part in pieces.iter().flat_map(|p| &p.parts) {
            match part {
                Part::Text(t) => start.extend(t.trim_start().chars().take(8)),
                Part::Sign(_) => break,
            }
            if start.len() >= 8 {
                break;
            }
        }
        let hashes = start.len() - start.trim_start_matches('#').len();
        let tag = match hashes {
            _ if plain => None,
            1..=6 if start[hashes..].starts_with(' ') => Some("b"),
            _ if start.starts_with('|') => Some("code"),
            _ => None,
        };
        if let Some(tag) = tag {
            _ = write!(self.out, "<{tag}>");
        }
        for (k, p) in pieces.iter().enumerate() {
            let last = k + 1 == pieces.len();
            self.marked(p.op, |page| {
                for part in &p.parts {
                    match part {
                        Part::Text(t) if last => page.text(t.trim_end_matches('\r')),
                        Part::Text(t) => page.text(t),
                        Part::Sign(c) => page.text(c.encode_utf8(&mut [0; 4])),
                    }
                }
            });
        }
        if let Some(tag) = tag {
            _ = write!(self.out, "</{tag}>");
        }
    }

    fn marked(&mut self, op: Op, text: impl FnOnce(&mut Self)) {
        let tag = match op {
            Op::Equal => return text(self),
            Op::Delete => "del",
            Op::Insert => "ins",
        };
        _ = write!(self.out, "<{tag}>");
        text(self);
        _ = write!(self.out, "</{tag}>");
    }
}

/// A line of a compared text without a word.
fn is_blank(l: &Quoted) -> bool {
    match l {
        Quoted::Words(pieces) => (pieces.iter().flat_map(|p| &p.parts)).all(|p| match p {
            Part::Text(t) => t.trim().is_empty(),
            Part::Sign(_) => false,
        }),
        Quoted::Code(lines) => lines.is_empty(),
        Quoted::Diff(lines) => lines.is_empty(),
    }
}

#[cfg(test)]
pub(crate) mod tests;
