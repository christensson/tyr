//! A report as a tree of blocks, which a writer turns into Markdown or a page: the words, their
//! order and what each of them is (a name, a status, code), and no syntax of either. So what
//! a report says is decided once, and each writer escapes in one place.

use std::collections::BTreeSet;
use std::ops::AddAssign;

use crate::api::events::{Overall, Status, Verdict};
use crate::diagnostic::Severity;
use crate::diff::Op;

/// Where the current list of tyr's known issues is: issues found after a build are added there.
pub const KNOWN_ISSUES: &str = "https://github.com/christensson/tyr/blob/main/docs/known-issues.md";

/// A whole report.
pub struct Report {
    /// Its first heading, in tyr's words.
    pub title: String,
    /// The title of a page, which stands by itself: with the project's name, where it has one.
    pub page_title: String,
    /// Names that two items have, here or in the version compared with: none of them is a link.
    pub shared: BTreeSet<String>,
    pub blocks: Vec<Block>,
    /// The verdict, where the report has one: a line of text that ends it.
    pub last: Option<Line>,
}

pub enum Block {
    /// A heading within a section, of the level 3 or 4 (the report's title has 1).
    Heading(u8, Line),
    Section(Section),
    /// Parts of the verdict under a label each, in one paragraph.
    Verdict(Vec<Labelled>),
    /// What the report was made from: a name and a value each.
    Facts(Vec<(Line, Line)>),
    Table(Table),
    List(Vec<Entry>),
    Para(Line),
    /// What the reader must know of the report itself, a line each.
    Notes(Vec<Line>),
    /// The text of an item, compared.
    Quote(Quote),
    /// Lines of a program's output compared, each with its own sign, in the letters of code.
    Diff(Vec<(Op, String)>),
}

/// What the verdict says under one label.
pub struct Labelled {
    pub label: Line,
    /// What stands between the two where they share a line: a colon, or nothing.
    pub sign: &'static str,
    pub words: Line,
}

/// A part of the report under a title of its own.
pub struct Section {
    /// Whether the Markdown folds it.
    pub folded: bool,
    pub title: Line,
    /// What is in it, beside its title in parentheses; may be empty.
    pub count: Line,
    pub body: Vec<Block>,
}

pub struct Table {
    pub heads: Vec<Line>,
    /// The first column that holds numbers; `heads.len()` when none does.
    pub numbers: usize,
    pub rows: Vec<Vec<Line>>,
}

/// An entry of a list, with the lines or the text below it.
#[derive(Default)]
pub struct Entry {
    pub line: Line,
    pub below: Vec<Line>,
    pub quote: Option<Quote>,
}

/// Two texts compared: a line each, or a code block.
pub struct Quote {
    pub lines: Vec<Quoted>,
    /// The text is no Markdown: each line stands on its own, its signs as [`Part::Sign`].
    pub plain: bool,
}

pub enum Quoted {
    /// A line of text in pieces, each in both texts, or in one: its marker (heading, list) and
    /// the white space around a changed word are never marked.
    Words(Vec<Piece>),
    /// A code block that is the same in both, a line each, with its fences as they are.
    Code(Vec<String>),
    /// A code block that changed, a line each, without its fences where these did not.
    Diff(Vec<(Op, String)>),
}

pub struct Piece {
    /// `Equal` also in a text that is all new or all gone, which is said beside it.
    pub op: Op,
    pub parts: Vec<Part>,
}

pub enum Part {
    /// The text as its author wrote it, mark-up included.
    Text(String),
    /// Of a text that is no Markdown, a character that Markdown would read as markup; a
    /// no-break space for an indent.
    Sign(char),
}

/// A line of text in its parts.
#[derive(Default)]
pub struct Line(pub Vec<Inline>);

pub enum Inline {
    /// Text on one line.
    Text(String),
    /// Text that stands in no table and whose `|` is left as it is.
    Said(String),
    Code(String),
    Strong(Line),
    /// The name of an item: its key or short id, with its project where that is another.
    Item(String, At),
    /// The title of an item, plain text.
    Title(String),
    /// The word of a status, a verdict or a severity.
    Status(&'static str, State),
    /// Where the current list of tyr's known issues is: the one address that a page links to,
    /// [`KNOWN_ISSUES`], and so none that a text brings.
    KnownIssues,
    /// What is said beside a heading, in parentheses.
    Aside(Line),
    /// A line break that the reader sees.
    Break,
    /// Where the source may break the line; a space to the reader.
    Soft,
}

/// What a place that names an item is to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// Where the report tells of the item: its row in the list of items, its heading among the
    /// changed ones.
    Home,
    /// A row of the trace that says what is linked to it.
    Trace,
    /// Any other place.
    Mention,
    /// The item of another project, without that project's name: it leads nowhere.
    Bare,
}

/// What a status means for the reader, whatever its word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Good,
    Bad,
    /// Neither: a warning, not concluded, without a result.
    Open,
    /// Not asked for.
    Aside,
}

impl From<Overall> for Inline {
    fn from(o: Overall) -> Inline {
        let state = match o {
            Overall::Ok => State::Good,
            Overall::Failed => State::Bad,
            Overall::NoEvents | Overall::NotAllPass => State::Open,
        };
        Inline::Status(o.word(), state)
    }
}

impl From<Verdict> for Inline {
    fn from(v: Verdict) -> Inline {
        let state = match v {
            Verdict::Pass => State::Good,
            Verdict::Fail => State::Bad,
            Verdict::NotConcluded | Verdict::Partly | Verdict::None => State::Open,
        };
        Inline::Status(v.word(), state)
    }
}

impl From<Status> for Inline {
    fn from(s: Status) -> Inline {
        let state = match s {
            Status::Pass => State::Good,
            Status::Fail => State::Bad,
            Status::OutOfScope | Status::NoLinkNeeded => State::Aside,
            Status::NotConcluded
            | Status::Partly
            | Status::None
            | Status::NoLink
            | Status::OutdatedPass => State::Open,
        };
        Inline::Status(s.word(), state)
    }
}

impl From<Severity> for Inline {
    fn from(s: Severity) -> Inline {
        match s {
            Severity::Error => Inline::Status("error", State::Bad),
            Severity::Warning => Inline::Status("warning", State::Open),
        }
    }
}

/// The state of a link whose review does not stand, by its word.
pub(super) fn link_state(word: &str) -> Line {
    let known = ["suspect", "unreviewed"].into_iter().find(|w| *w == word);
    match known {
        Some(w) => Line(vec![Inline::Status(w, State::Open)]),
        None => data(word),
    }
}

/// `word` as the status it is, or as text.
pub(super) fn status_or_text(word: &str) -> Line {
    let verdict = (Verdict::ALL.into_iter())
        .find(|v| v.word() == word)
        .map(Inline::from);
    let status = || {
        (Status::ALL.into_iter())
            .find(|s| s.word() == word)
            .map(Inline::from)
    };
    match verdict.or_else(status) {
        Some(i) => Line(vec![i]),
        None => data(word),
    }
}

/// `t` on one line: its words with a space between them.
pub(super) fn joined(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    for w in t.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(w);
    }
    out
}

/// tyr's own words, with their spaces.
pub fn say(t: impl Into<String>) -> Line {
    Line::default().say(t)
}

/// Text of the project or a file, or a sentence that holds such.
pub fn data(t: &str) -> Line {
    Line::default().data(t)
}

pub fn code(t: impl Into<String>) -> Line {
    Line::default().code(t)
}

pub(super) fn item(name: &str) -> Line {
    Line::default().item(name)
}

/// The name of an item where the report tells of it.
pub(super) fn home(name: &str) -> Line {
    Line(vec![Inline::Item(joined(name), At::Home)])
}

/// The name of another project's item without the project.
pub(super) fn bare(name: &str) -> Line {
    Line(vec![Inline::Item(joined(name), At::Bare)])
}

pub fn strong(l: Line) -> Line {
    Line(vec![Inline::Strong(l)])
}

impl Line {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn put(mut self, i: Inline) -> Line {
        self.0.push(i);
        self
    }

    pub fn say(mut self, t: impl Into<String>) -> Line {
        let t = t.into();
        match self.0.last_mut() {
            _ if t.is_empty() => {}
            Some(Inline::Text(before)) => before.push_str(&t),
            _ => self.0.push(Inline::Text(t)),
        }
        self
    }

    pub fn data(self, t: &str) -> Line {
        self.say(joined(t))
    }

    pub fn code(self, t: impl Into<String>) -> Line {
        self.put(Inline::Code(t.into()))
    }

    pub fn item(self, name: &str) -> Line {
        self.put(Inline::Item(joined(name), At::Mention))
    }

    pub fn title(self, t: &str) -> Line {
        self.put(Inline::Title(t.to_string()))
    }

    pub fn strong(self, l: Line) -> Line {
        self.put(Inline::Strong(l))
    }

    pub(super) fn aside(self, l: Line) -> Line {
        self.put(Inline::Aside(l))
    }

    pub fn status(self, s: impl Into<Inline>) -> Line {
        self.put(s.into())
    }

    /// Text of a list, as it is, its white space too.
    pub fn said(self, t: impl Into<String>) -> Line {
        self.put(Inline::Said(t.into()))
    }

    /// A sentence of tyr's for a list, whose code stands between backticks.
    pub fn sentence(self, t: &str) -> Line {
        self.split(t, '`')
    }

    /// A sentence of tyr's for a list, whose code stands between two of `sign`.
    pub(super) fn split(mut self, t: &str, sign: char) -> Line {
        for (k, part) in t.split(sign).enumerate() {
            match k % 2 {
                0 if part.is_empty() => {}
                0 => self = self.said(part),
                _ => self = self.code(part),
            }
        }
        self
    }

    pub(super) fn line_break(self) -> Line {
        self.put(Inline::Break)
    }

    pub(super) fn soft(self) -> Line {
        self.put(Inline::Soft)
    }

    pub(super) fn and(mut self, l: Line) -> Line {
        self += l;
        self
    }

    /// `lines` with `between` them.
    pub fn join(lines: impl IntoIterator<Item = Line>, between: &str) -> Line {
        let mut out = Line::default();
        for (k, l) in lines.into_iter().enumerate() {
            if k > 0 {
                out = out.say(between);
            }
            out += l;
        }
        out
    }

    /// `lines` below each other.
    pub(super) fn stacked(lines: impl IntoIterator<Item = Line>) -> Line {
        let mut out = Line::default();
        for (k, l) in lines.into_iter().enumerate() {
            if k > 0 {
                out = out.line_break();
            }
            out += l;
        }
        out
    }
}

impl AddAssign for Line {
    fn add_assign(&mut self, l: Line) {
        for i in l.0 {
            match (i, self.0.last_mut()) {
                (Inline::Text(t), Some(Inline::Text(before))) => before.push_str(&t),
                (i, _) => self.0.push(i),
            }
        }
    }
}

impl Table {
    pub fn new<'a>(heads: impl IntoIterator<Item = &'a str>, rows: Vec<Vec<Line>>) -> Table {
        let heads: Vec<Line> = heads.into_iter().map(data).collect();
        Table {
            numbers: heads.len(),
            heads,
            rows,
        }
    }
}

impl From<Line> for Entry {
    fn from(line: Line) -> Entry {
        Entry {
            line,
            ..Entry::default()
        }
    }
}
