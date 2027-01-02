//! The places of a file an item can go to: in a Markdown document under a heading, next to
//! an item, at the end; in a source file next to an item, above code, at the end
//! ([`source`]). One reading of them ([`outline`]) and one wording ([`Place`]) for every
//! front end (ADR 0051).

use serde::{Deserialize, Serialize};

use super::*;

mod at_test;
mod chapters;
mod source;
mod test_code;

pub use at_test::NoTest;
pub(crate) use at_test::no_test;
pub(crate) use chapters::{Beside, Stand};
pub use chapters::{
    ChapterArgs, ChapterAt, ChapterOf, ChapterPlace, ChapterPlaces, Stays, is_title,
};
pub use source::{Code, tests_left};
pub(crate) use test_code::test_code;

/// Where an item is or would go: in words, and as data.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Place {
    /// In words: `under Limits, after SW-PED-1`.
    pub text: String,
    /// The heading above it, the nearest outside items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<String>,
    /// That heading's line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    /// Right below the heading, above its text and items.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first: bool,
    /// The item right above it under that heading, no text between.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    /// The item right below it under that heading, no text between.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Said when its title's level is not that of the item beside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// A place asked for in a document or a source file, items by id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum At {
    /// Under the heading on this line (1-based): last in its own text, before its first
    /// subheading, or with `first` right below it.
    Under {
        line: usize,
        first: bool,
    },
    Before(String),
    After(String),
    /// In a source file: above the code on this line (1-based), after the items there.
    Line(usize),
    /// At the end of the document.
    End,
}

/// The arguments of `create` and `move` that ask for a place ([`Outline::args`]); none of
/// them for the end of the document.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaceArgs {
    pub before: Option<String>,
    pub after: Option<String>,
    pub under: Option<String>,
    pub first: bool,
    pub line: Option<usize>,
    /// Above code: that line as it was read, for the write to refuse another one.
    pub code: Option<String>,
}

/// A heading of a document, outside items and code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Heading {
    pub text: String,
    pub level: usize,
    /// Its (first) line, 1-based.
    pub line: usize,
    /// As written, with its `#`s or its underline: what `under` takes too.
    pub whole: String,
    /// What tells it from the document's other headings of the same text: `in Limits`, the
    /// heading around it, or its line where that is the same too.
    pub apart: Option<String>,
}

impl Heading {
    /// Its text, with what tells it from its equals: `Tests (in Limits)`.
    pub fn label(&self) -> String {
        match &self.apart {
            Some(a) => format!("{} ({a})", self.text),
            None => self.text.clone(),
        }
    }

    /// The title's level of a new item under it: one below.
    pub fn item_level(&self) -> u8 {
        (self.level + 1).min(6) as u8
    }
}

/// A heading named with its own line, `Tests:38`: its text and the line. For one of several
/// that read the same, where a line apart from it already says something else.
pub(super) fn with_line(want: &str) -> Option<(&str, usize)> {
    let (text, line) = want.trim().rsplit_once(':')?;
    let digits = !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit());
    (digits && !text.trim().is_empty()).then(|| Some((text.trim(), line.parse().ok()?)))?
}

/// That line `n` of `file` is not the heading `text`, which is on `lines`.
pub(super) fn not_on_line(
    file: &str,
    text: &str,
    n: usize,
    lines: impl Iterator<Item = usize>,
) -> crate::Error {
    let lines: Vec<String> = lines.map(|l| l.to_string()).collect();
    let rest = match lines.as_slice() {
        [] => "; no heading reads so".to_string(),
        [one] => format!(", which is on line {one}"),
        many => format!(", which is on lines {}", many.join(", ")),
    };
    err!(
        NotFound,
        "line {n} of {file} is not the heading '{text}'{rest}"
    )
}

/// What stands under a heading before the next one, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Part {
    Item {
        id: String,
        /// Its key, else its short id.
        name: String,
        /// The level of its title, when that is a heading.
        level: Option<usize>,
    },
    /// Text outside items, lists and tables of items too.
    Text,
}

/// A heading with its own text: what stands before the next heading of any level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    /// `None` above the document's first heading.
    pub heading: Option<Heading>,
    /// In a source file, which has no headings: the code its items stand above, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Code>,
    pub parts: Vec<Part>,
}

/// A Markdown document or a source file as the places an item can go to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outline {
    /// Its path in the project.
    pub file: String,
    /// A source file: each chapter is a piece of code with the items above it, the last
    /// one the file's end.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub source: bool,
    pub chapters: Vec<Chapter>,
    /// Where the new item it was read for starts ([`crate::api::place::start`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<At>,
}

/// A heading line of a document's text, of an item only its title.
pub(super) struct Head {
    /// Where its line starts; on the first line the start of the file, a byte order mark
    /// included.
    pub at: usize,
    /// Where its own text starts: after its line, or its underline.
    pub end: usize,
    pub level: usize,
    pub text: String,
    /// Its whole line; a setext heading's with its underline.
    pub whole: String,
    /// 1-based.
    pub line: usize,
    /// The item it is the title of, which its text starts with: where that starts.
    pub item: Option<usize>,
}

/// Whether an item's text (its data view) starts with a heading: blank lines and comments
/// may stand above it.
fn starts_with_heading(data: &str) -> bool {
    let hidden = crate::markdown::comments(data);
    let hidden = |k: usize| hidden.iter().any(|h| h.contains(&k));
    let heads = crate::markdown::heading_lines(data);
    let Some(first) = heads.iter().map(|h| h.0).find(|&k| !hidden(k)) else {
        return false;
    };
    (data.lines().take(first).enumerate()).all(|(k, l)| l.trim().is_empty() || hidden(k))
}

/// The headings of the Markdown document `doc` outside code: those outside items, and
/// each item's title, when its text starts with it. A heading further down in an item's
/// text is no place in the document, though `tyr` calls an item without another title by it.
pub(super) fn heads(doc: &Doc) -> Vec<Head> {
    let items: Vec<(Range<usize>, &RawItem)> = (doc.parsed.raw.iter())
        .map(|r| (doc.item_span(r), r))
        .collect();
    // `markdown::headings` knows code blocks and front matter; its lines as offsets here.
    let bom = doc.text.len() - doc.text.trim_start_matches('\u{feff}').len();
    let text = &doc.text[bom..];
    let mut starts = vec![0];
    starts.extend(text.match_indices('\n').map(|(p, _)| p + 1));
    let line = |k: usize| {
        let end = starts.get(k + 1).map_or(text.len(), |e| e - 1);
        text[starts[k]..end].trim()
    };
    // Lines in an HTML comment: an item under a heading there would not be seen.
    let hidden = crate::markdown::comments(text);
    let mut out: Vec<Head> = Vec::new();
    let mut titled: Option<usize> = None;
    for (k, level, title) in crate::markdown::headings(text) {
        // A section starting on the first line takes the byte order mark along.
        let at = if k == 0 { 0 } else { bom + starts[k] };
        let within = items.iter().find(|(r, _)| r.contains(&at));
        let item = within.map(|(r, _)| r.start);
        if hidden.iter().any(|h| h.contains(&k)) {
            continue;
        }
        // Of an item only the one its text starts with counts: its title. The others are
        // its text.
        if let Some((_, raw)) = within
            && (std::mem::replace(&mut titled, item) == item || !starts_with_heading(&raw.data))
        {
            continue;
        }
        let (whole, last) = if crate::markdown::heading(line(k)).is_some() {
            (line(k).to_string(), k)
        } else {
            let under = (k + 1..starts.len())
                .find(|&l| crate::markdown::setext_underline(line(l)).is_some());
            let l = under.unwrap_or(k);
            (format!("{title}\n{}", under.map_or("", line)), l)
        };
        out.push(Head {
            at,
            end: starts.get(last + 1).map_or(doc.text.len(), |e| bom + e),
            level,
            text: title,
            whole,
            line: k + 1,
            item,
        });
    }
    out
}

/// The lines of the document's `<tyr-doc>` tag (its tag block's, when in one).
fn doc_tag(doc: &Doc) -> Option<Range<usize>> {
    let span = doc.parsed.doc.as_ref()?.span.clone();
    let start = match doc.block_at(span.start) {
        Some(b) => doc.fence_open_start(b.start),
        None => doc.text[..span.start].rfind('\n').map_or(0, |p| p + 1),
    };
    Some(start..(doc.item_end(&span) + 1).min(doc.text.len()))
}

/// The document or source file at `path` as the places an item can go to.
pub fn outline(model: &Model, path: &Path) -> Result<Outline> {
    if !crate::store::exists(path) {
        bail!(NotFound, "{} does not exist", model.rel_path(path));
    }
    let doc = Doc::load(model, path)?;
    if !doc.layout.markdown {
        return Ok(source::outline_of(model, &doc));
    }
    Ok(outline_of(model, &doc))
}

/// The document at `path` with this text, not the one it has.
pub(crate) fn outline_in(model: &Model, path: &Path, text: &str) -> Result<Outline> {
    let doc = Doc::from_text(model, path, text.to_string())?;
    Ok(outline_of(model, &doc))
}

/// The name of `it` in the words of a place: its key, else its short id, else its line.
fn name_of(model: &Model, it: &crate::scan::Item) -> String {
    crate::graph::key_in(model, it)
        .or_else(|| (!it.id.is_empty()).then(|| it.short_id().to_string()))
        .unwrap_or_else(|| format!("the item on line {}", it.line))
}

/// What tells each heading (level, text, line; in document order) from the others of the
/// same text ([`Heading::apart`]); `None` for a text that occurs once.
pub fn told_apart(heads: &[(usize, &str, usize)]) -> Vec<Option<String>> {
    // The heading around each.
    let around: Vec<Option<&str>> = (heads.iter().enumerate())
        .map(|(n, h)| heads[..n].iter().rev().find(|a| a.0 < h.0).map(|a| a.1))
        .collect();
    (heads.iter().enumerate())
        .map(|(n, &(_, text, line))| {
            let mut equal = (0..heads.len())
                .filter(|&m| m != n && heads[m].1 == text)
                .peekable();
            equal.peek()?;
            let told = equal.all(|m| around[m] != around[n]);
            Some(match around[n] {
                Some(a) if told => format!("in {a}"),
                Some(a) => format!("in {a}, line {line}"),
                None => format!("line {line}"),
            })
        })
        .collect()
}

pub(super) fn outline_of(model: &Model, doc: &Doc) -> Outline {
    let heads = heads(doc);
    let tag = doc_tag(doc);
    let mut items: Vec<(Range<usize>, Part)> = (doc.parsed.raw.iter().zip(&doc.parsed.items))
        .map(|(raw, it)| {
            let span = doc.item_span(raw);
            let name = name_of(model, it);
            let level = (heads.iter())
                .find(|h| h.item == Some(span.start))
                .map(|h| h.level);
            let id = it.id.clone();
            // Nothing goes next to one in a blockquote ([`Doc::editable`]).
            let part = match raw.in_quote(&doc.text) {
                true => Part::Text,
                false => Part::Item { id, name, level },
            };
            (span, part)
        })
        .collect();
    crate::sort::by_key(&mut items, |(r, _)| r.start);
    // Text between `from` and `to`, front matter and the document's own tag left out.
    let front = (doc.text.split_inclusive('\n'))
        .take(crate::markdown::front_matter_lines(&doc.text))
        .map(str::len)
        .sum::<usize>();
    let text = |from: usize, to: usize| {
        let has = |a: usize, b: usize| {
            let a = a.max(front);
            a < b && !doc.text[a..b].trim_matches('\u{feff}').trim().is_empty()
        };
        match &tag {
            Some(t) if from <= t.start && t.end <= to => has(from, t.start) || has(t.end, to),
            _ => has(from, to),
        }
    };
    let parts = |from: usize, to: usize| {
        let mut out = Vec::new();
        let mut at = from;
        for (r, item) in items
            .iter()
            .filter(|(r, _)| from <= r.start && r.start < to)
        {
            let after_text = |out: &[Part]| matches!(out.last(), Some(Part::Text));
            if text(at, r.start) && !after_text(&out) {
                out.push(Part::Text);
            }
            if !matches!(item, Part::Text) || !after_text(&out) {
                out.push(item.clone());
            }
            at = at.max(r.end);
        }
        if text(at, to) && !matches!(out.last(), Some(Part::Text)) {
            out.push(Part::Text);
        }
        out
    };
    let own: Vec<&Head> = heads.iter().filter(|h| h.item.is_none()).collect();
    let end = |n: usize| own.get(n).map_or(doc.text.len(), |h| h.at);
    let apart = told_apart(
        &own.iter()
            .map(|h| (h.level, h.text.as_str(), h.line))
            .collect::<Vec<_>>(),
    );
    let mut chapters = vec![Chapter {
        heading: None,
        code: None,
        parts: parts(0, end(0)),
    }];
    for ((n, h), apart) in own.iter().enumerate().zip(apart) {
        chapters.push(Chapter {
            heading: Some(Heading {
                text: h.text.clone(),
                level: h.level,
                line: h.line,
                whole: h.whole.clone(),
                apart,
            }),
            code: None,
            parts: parts(h.end, end(n + 1)),
        });
    }
    Outline {
        file: model.rel_path(&doc.path),
        source: false,
        chapters,
        start: None,
    }
}

/// How a place was asked for: which neighbour its words name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum How {
    Under,
    First,
    Before,
    After,
    Line,
    End,
}

impl From<&At> for How {
    fn from(at: &At) -> How {
        match at {
            At::Under { first: false, .. } => How::Under,
            At::Under { first: true, .. } => How::First,
            At::Before(_) => How::Before,
            At::After(_) => How::After,
            At::Line(_) => How::Line,
            At::End => How::End,
        }
    }
}

impl Outline {
    /// Where the text (or chapter) that starts on `line` stands: the nearest heading above
    /// it, for a heading itself the one it is a subheading of, and what is right above it
    /// there: an item of `items` (name, last line), or the chapter before it.
    pub fn text_at(&self, line: usize, items: &[(String, usize)]) -> Place {
        let own = self.headings().find(|h| h.line == line).map(|h| h.level);
        let above = || self.headings().filter(|h| h.line < line);
        let under = above().filter(|h| own.is_none_or(|l| h.level < l)).last();
        let from = under.map_or(0, |h| h.line);
        // The chapter that ends where a heading starts, not a subheading of it.
        let section = (own.is_some())
            .then(|| above().filter(|h| h.line > from))
            .and_then(|hs| hs.min_by_key(|h| (h.level, std::cmp::Reverse(h.line))));
        let after = (items.iter())
            .filter(|(_, end)| section.is_none() && *end < line && *end > from)
            .max_by_key(|(_, end)| *end)
            .map(|(name, _)| name.clone());
        let beside = match section {
            Some(h) => Some(format!("after the chapter {}", h.label())),
            None => after.as_ref().map(|n| format!("after {n}")),
        };
        let words: Vec<String> = (under.map(|h| format!("under {}", h.label())).into_iter())
            .chain(beside)
            .collect();
        Place {
            text: match words.is_empty() {
                true => "at the start".to_string(),
                false => words.join(", "),
            },
            under: under.map(|h| h.text.clone()),
            line: under.map(|h| h.line),
            after,
            ..Place::default()
        }
    }

    /// The headings, in document order.
    pub fn headings(&self) -> impl Iterator<Item = &Heading> {
        self.chapters.iter().filter_map(|c| c.heading.as_ref())
    }

    /// The heading `want` (its text, or its whole line), with `line` the first such heading
    /// on or after it; `Tests:38` is the one on that line. Refused: none, or several without
    /// `line`.
    pub fn heading(&self, want: &str, line: Option<usize>) -> Result<&Heading> {
        let want = want.trim().replace("\r\n", "\n");
        if want.is_empty() {
            bail!(InvalidInput, "name the heading: `under` is empty");
        }
        let file = &self.file;
        if self.source {
            bail!(
                InvalidInput,
                "`under` is for Markdown documents; {file} is not one"
            );
        }
        let equal: Vec<&Heading> = self
            .headings()
            .filter(|h| h.text == want || h.whole == want)
            .collect();
        match (equal.as_slice(), line) {
            ([], _) if with_line(&want).is_some() => {
                let (text, n) = with_line(&want).expect("has one");
                let equal = || self.headings().filter(|h| h.text == text || h.whole == text);
                (equal().find(|h| h.line == n))
                    .ok_or_else(|| not_on_line(file, text, n, equal().map(|h| h.line)))
            }
            ([], _) => bail!(
                NotFound,
                "no heading '{want}' outside items in {file}{}",
                self.close_to(&want)
            ),
            (many, Some(n)) => many.iter().find(|h| h.line >= n).copied().ok_or_else(|| {
                let last = many.last().expect("one at least");
                err!(
                    NotFound,
                    "no heading '{want}' on or after line {n} of {file}; the last one is on line {}",
                    last.line
                )
            }),
            ([one], None) => Ok(one),
            (many, None) => {
                let each: Vec<String> = (many.iter())
                    .map(|h| match h.apart.as_deref() {
                        Some(a) if a.starts_with("in ") => {
                            let a = a.split_once(", line ").map_or(a, |(a, _)| a);
                            format!("line {} ({a})", h.line)
                        }
                        _ => format!("line {}", h.line),
                    })
                    .collect();
                bail!(
                    Ambiguous,
                    "{} headings read '{want}' in {file}: {}; say which with `--line`, such as {}",
                    many.len(),
                    each.join(", "),
                    many[1].line
                )
            }
        }
    }

    /// `; close to it: 'Limits' (line 23)`, to end the message that no heading reads `want`:
    /// up to three, else where to look.
    fn close_to(&self, want: &str) -> String {
        let want = want.trim_start_matches('#').trim().to_lowercase();
        let mut close: Vec<(usize, &Heading)> = (self.headings())
            .filter_map(|h| {
                let text = h.text.to_lowercase();
                let within = want.chars().count() >= 3 && text.contains(&want)
                    || text.chars().count() >= 3 && want.contains(&text);
                let d = match within {
                    true => 0,
                    false => crate::diagnostic::edit_distance(&want, &text),
                };
                (d <= (want.chars().count() / 3).clamp(1, 4)).then_some((d, h))
            })
            .collect();
        crate::sort::by_key(&mut close, |(d, _)| *d);
        if close.is_empty() {
            return match self.headings().next() {
                Some(_) => crate::hint!(
                    "; `tyr doc {} --outline` shows them",
                    crate::api::name_word(&self.file)
                ),
                None => ": it has no headings".to_string(),
            };
        }
        let named: Vec<String> = (close.iter().take(3))
            .map(|(_, h)| format!("'{}' (line {})", h.text, h.line))
            .collect();
        format!("; close to it: {}", named.join(", "))
    }

    /// The outline without the items `ids`: where items being moved can go.
    pub fn without(&self, ids: &[String]) -> Outline {
        let ids: std::collections::HashSet<&String> = ids.iter().collect();
        let mut out = self.clone();
        for c in &mut out.chapters {
            c.parts
                .retain(|p| !matches!(p, Part::Item { id, .. } if ids.contains(id)));
        }
        // What stood alone in the last comment of a source file stood at its end.
        if let [.., before, _] = out.chapters.as_slice()
            && out.source
            && before.code.is_none()
            && before.parts.is_empty()
        {
            out.chapters.pop();
        }
        out
    }

    /// The level of the title of the item `id`, when that is a heading.
    pub fn title_level(&self, id: &str) -> Option<usize> {
        let (c, i) = self.find(id)?;
        match &self.chapters[c].parts[i] {
            Part::Item { level, .. } => *level,
            Part::Text => None,
        }
    }

    /// The chapter of the item `id`, and its index there.
    pub fn find(&self, id: &str) -> Option<(usize, usize)> {
        self.chapters.iter().enumerate().find_map(|(c, ch)| {
            let at = |p: &Part| matches!(p, Part::Item { id: i, .. } if i == id);
            Some((c, ch.parts.iter().position(at)?))
        })
    }

    /// The chapter `at` is in, and the index an item put there gets.
    pub fn index(&self, at: &At) -> Option<(usize, usize)> {
        match at {
            At::Under { line, first } => {
                let c = (self.chapters.iter())
                    .position(|c| c.heading.as_ref().is_some_and(|h| h.line == *line))?;
                Some((
                    c,
                    if *first {
                        0
                    } else {
                        self.chapters[c].parts.len()
                    },
                ))
            }
            At::Before(id) => self.find(id),
            At::After(id) => self.find(id).map(|(c, i)| (c, i + 1)),
            At::Line(line) => {
                let on = |c: &Code| (c.from..=c.line).contains(line);
                let c = (self.chapters.iter()).position(|c| c.code.as_ref().is_some_and(on))?;
                Some((c, self.chapters[c].parts.len()))
            }
            At::End => {
                let c = self.chapters.len().checked_sub(1)?;
                Some((c, self.chapters[c].parts.len()))
            }
        }
    }

    /// The place `at`, before anything is written there; `None` when its heading or item is
    /// not in the document.
    pub fn place(&self, at: &At) -> Option<Place> {
        let (c, i) = self.index(at)?;
        Some(self.describe(c, i, at.into(), None))
    }

    /// The arguments that ask for the place `at`; `None` when its heading is not in the
    /// document.
    pub fn args(&self, at: &At) -> Option<PlaceArgs> {
        let none = PlaceArgs::default();
        Some(match at {
            At::Under { line, first } => PlaceArgs {
                under: Some(self.headings().find(|h| h.line == *line)?.text.clone()),
                first: *first,
                line: Some(*line),
                ..none
            },
            At::Before(id) => PlaceArgs {
                before: Some(id.clone()),
                ..none
            },
            At::After(id) => PlaceArgs {
                after: Some(id.clone()),
                ..none
            },
            At::Line(line) => PlaceArgs {
                line: Some(*line),
                code: self.code_at(at).map(str::to_string),
                ..none
            },
            At::End => none,
        })
    }

    /// The line of code that the place `at` is above, as it was read.
    pub fn code_at(&self, at: &At) -> Option<&str> {
        let mut codes = self.chapters.iter().filter_map(|c| c.code.as_ref());
        let code = codes.find(|c| *at == At::Line(c.line))?;
        // A draft of the web UI from before the text was kept has none.
        Some(code.text.as_str()).filter(|t| !t.is_empty())
    }

    /// The line of the heading that item `id` stands under.
    pub fn heading_line(&self, id: &str) -> Option<usize> {
        let (c, _) = self.find(id)?;
        self.chapters[c].heading.as_ref().map(|h| h.line)
    }

    /// Where the item `id` is now, in the words of the place asked for, `at`; `None` when it
    /// is not in the document. Give the document as it is with the item in it.
    pub fn landed(&self, id: &str, at: &At) -> Option<Place> {
        let (c, i) = self.find(id)?;
        let level = self.title_level(id);
        let rest = self.without(&[id.to_string()]);
        let mut place = rest.describe(c, i, at.into(), level);
        // Next to an item of a source file: the code it is about now.
        if let (false, Some(code)) = (matches!(at, At::Line(_)), &rest.chapters[c].code) {
            place.text = format!("{}, above {}", place.text, code.label());
        }
        Some(place)
    }

    /// Whether the items `ids` stand at the place `at` already, in that order.
    pub fn stand_at(&self, ids: &[String], at: &At) -> bool {
        let rest = self.without(ids);
        let Some((c, i)) = rest.index(at) else {
            return false;
        };
        let now = &self.chapters[c].parts;
        now.len() == rest.chapters[c].parts.len() + ids.len()
            && now[i..i + ids.len()]
                .iter()
                .zip(ids)
                .all(|(p, want)| matches!(p, Part::Item { id, .. } if id == want))
    }

    /// Every place an item can go to, by chapter, each once and in the words of the
    /// nearest way to say it: under each heading; first under it where that is above its
    /// text; before and after its items (after the last one is `under`); and at the end of a
    /// document without headings. In a source file after each item, above code that has none,
    /// and at the end. For items being moved, those of [`Outline::without`].
    pub fn places(&self) -> Vec<(At, Place)> {
        let all = self.places_at().into_iter();
        all.map(|(_, at, place)| (at, place)).collect()
    }

    /// [`Outline::places`] in the order they have down the page: last under a heading after
    /// the places among its items.
    pub fn places_down(&self) -> Vec<(At, Place)> {
        let mut all = self.places_at();
        crate::sort::by_key(&mut all, |(index, ..)| *index);
        (all.into_iter())
            .map(|(_, at, place)| (at, place))
            .collect()
    }

    /// [`Outline::places`], each with its chapter and its index there.
    fn places_at(&self) -> Vec<((usize, usize), At, Place)> {
        let mut out = Vec::new();
        for (c, ch) in self.chapters.iter().enumerate() {
            let mut add = |at: At, i: usize| {
                let place = self.describe(c, i, (&at).into(), None);
                out.push(((c, i), at, place));
            };
            if let Some(h) = &ch.heading {
                let (line, n) = (h.line, ch.parts.len());
                add(At::Under { line, first: false }, n);
                if ch.parts.first() == Some(&Part::Text) {
                    add(At::Under { line, first: true }, 0);
                }
            }
            if self.source {
                for (i, p) in ch.parts.iter().enumerate() {
                    if let Part::Item { id, .. } = p
                        && !id.is_empty()
                    {
                        add(At::After(id.clone()), i + 1);
                    }
                }
                match &ch.code {
                    Some(code) if ch.parts.is_empty() => add(At::Line(code.line), 0),
                    None if c + 1 == self.chapters.len() => add(At::End, ch.parts.len()),
                    _ => {}
                }
                continue;
            }
            let last_said = ch.heading.is_some() || self.chapters.len() == 1;
            for (i, p) in ch.parts.iter().enumerate() {
                let Part::Item { id, .. } = p else { continue };
                // One without an id cannot be named.
                if id.is_empty() {
                    continue;
                }
                if i == 0 || ch.parts[i - 1] == Part::Text {
                    add(At::Before(id.clone()), i);
                }
                if i + 1 < ch.parts.len() || !last_said {
                    add(At::After(id.clone()), i + 1);
                }
            }
            if self.chapters.len() == 1 {
                add(At::End, ch.parts.len());
            }
        }
        out
    }

    /// The words and data of the place at index `i` of chapter `c`, for an item whose title
    /// has `level`.
    fn describe(&self, c: usize, i: usize, how: How, level: Option<usize>) -> Place {
        let ch = &self.chapters[c];
        let name = |p: Option<&Part>| match p {
            Some(Part::Item { name, .. }) => Some(name.clone()),
            _ => None,
        };
        let above = i.checked_sub(1).and_then(|k| ch.parts.get(k));
        let below = ch.parts.get(i);
        let (after, before) = (name(above), name(below));
        let label = ch.heading.as_ref().map(Heading::label);
        let under = label.as_ref().map(|l| format!("under {l}"));
        let next_to = |word: &str, n: &Option<String>| n.as_ref().map(|n| format!("{word} {n}"));
        let text = match how {
            How::Under => {
                let beside = match above {
                    Some(Part::Text) => Some("after its text".to_string()),
                    _ => next_to("after", &after),
                };
                [under, beside]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ")
            }
            How::First => {
                let beside = match below {
                    Some(Part::Text) => Some("above its text".to_string()),
                    _ => next_to("before", &before),
                };
                match (under, beside) {
                    (Some(u), Some(b)) => format!("first {u}, {b}"),
                    (u, b) => u.or(b).unwrap_or_default(),
                }
            }
            How::After => next_to("after", &after).or(under).unwrap_or_default(),
            How::Before => next_to("before", &before).or(under).unwrap_or_default(),
            How::Line => (ch.code.as_ref())
                .map(|c| format!("above {}", c.label()))
                .unwrap_or_default(),
            How::End => {
                let file = self.file.rsplit('/').next().unwrap_or(&self.file);
                let end = format!("at the end of {file}");
                [Some(end), under]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        };
        // The item it is compared with: the one its words name, else the nearest on that
        // side under the heading.
        let level_of = |p: &Part| match p {
            Part::Item { name, level, .. } => Some((name.clone(), (*level)?)),
            Part::Text => None,
        };
        let beside = match how {
            How::First | How::Before => ch.parts[i..].iter().find_map(level_of),
            _ => ch.parts[..i].iter().rev().find_map(level_of),
        };
        let note = level.zip(beside).and_then(|(l, (n, b))| {
            (l != b).then(|| format!("its title is level {l}; {n} beside it is level {b}"))
        });
        Place {
            text,
            under: ch.heading.as_ref().map(|h| h.text.clone()),
            line: ch.heading.as_ref().map(|h| h.line),
            first: ch.heading.is_some() && i == 0 && !ch.parts.is_empty(),
            after,
            before,
            note,
        }
    }
}

/// Where an item goes under the heading on `line` of `doc`: after its own text, or with
/// `first` right below it (and below the document's own tag there).
pub(super) fn under_at(model: &Model, doc: &Doc, line: usize, first: bool) -> Result<usize> {
    let heads = heads(doc);
    let own: Vec<&Head> = heads.iter().filter(|h| h.item.is_none()).collect();
    let n = own.iter().position(|h| h.line == line).ok_or_else(|| {
        err!(
            Conflict,
            "line {line} of {} is no heading outside items any more",
            model.rel_path(&doc.path)
        )
    })?;
    let last = own.get(n + 1).map_or(doc.text.len(), |h| h.at);
    if !first {
        return Ok(last);
    }
    let mut top = own[n].end;
    if let Some(t) = doc_tag(doc)
        && t.start >= top
        && t.end <= last
        && doc.text[top..t.start].trim().is_empty()
        // Not a tag block it shares with an item.
        && !doc.parsed.raw.iter().any(|r| doc.item_span(r).start < t.end && t.start < doc.item_span(r).end)
    {
        top = t.end;
    }
    // Nothing under the heading: the same place, the same blank lines.
    Ok(match doc.text[top..last].trim().is_empty() {
        true => last,
        false => top,
    })
}

/// `text` with `block` (whole lines) put at `at`, the start of a line or the end, and a
/// blank line before and after it where there is none.
pub(super) fn put_at(text: &str, at: usize, block: &str, nl: &str) -> String {
    // Of several blank lines above a heading, all but the first stay above it.
    let mut at = at;
    let mut kept = "";
    if at < text.len() && text[..at].ends_with(&format!("{nl}{nl}{nl}")) {
        let above = text[..at].trim_end_matches(['\r', '\n']);
        let first = text[above.len()..].match_indices('\n').nth(1);
        if let (false, Some((p, _))) = (above.trim_start_matches('\u{feff}').is_empty(), first) {
            at = above.len() + p + 1;
            kept = nl;
        }
    }
    let (before, after) = text.split_at(at);
    let lead = match before.strip_suffix('\n') {
        None if before.is_empty() => String::new(),
        None => format!("{nl}{nl}"),
        Some(b) if b.rsplit('\n').next().unwrap_or(b).trim().is_empty() => String::new(),
        Some(_) => nl.to_string(),
    };
    let next = after.split('\n').next().unwrap_or(after);
    let trail = match after.is_empty() || next.trim().is_empty() {
        true => "",
        false => nl,
    };
    format!("{before}{lead}{block}{kept}{trail}{after}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";
    const C: &str = "33333333-3333-4333-8333-333333333333";

    fn model(dir: &Path) -> Model {
        let yaml =
            "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n";
        Model::from_str(yaml, dir, &dir.join("tyr-model.yaml")).unwrap()
    }

    /// An item as it stands in a document, its title a heading of this level.
    fn item(id: &str, key: &str, level: usize) -> String {
        let hashes = "#".repeat(level);
        format!(
            "<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\">\n\n{hashes} Title\n\n~~~sh\n# a comment\n~~~\n\n</tyr-item>\n"
        )
    }

    fn doc(m: &Model, text: &str) -> Doc {
        Doc::from_text(m, &m.root.join("d.md"), text.to_string()).unwrap()
    }

    /// The document with `X` put under the heading on `line`.
    fn put(m: &Model, text: &str, line: usize, first: bool) -> String {
        let d = doc(m, text);
        let at = under_at(m, &d, line, first).unwrap();
        put_at(text, at, &format!("X{}", d.nl), d.nl)
    }

    /// <tyr-item id="df9cc79a-c11f-44e6-80c1-c92a30eee025" type="unittest">
    /// An item goes last in a heading's own text, before the next heading of any level, or
    /// with `first` right below the heading (and the document's own tag), a blank line
    /// around it where there is none and every other byte kept: with text, with items (whose
    /// titles, of any level, and comments in code end nothing), with neither, headings
    /// without blank lines, underlined ones, no line break at the end, front matter, a byte
    /// order mark and CRLF. A heading in an HTML comment is none.
    /// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_place_under_a_heading() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let a = item(A, "R-1", 1);
        let tag = "<tyr-doc tyr-layout=\"spec\"/>\n";
        // (the text, the heading's line, last under it, first under it)
        let cases: Vec<(String, usize, String, String)> = vec![
            (
                "# T\n\nIntro.\n\n## A\n\nText.\n\n### S\n\nSub.\n".into(),
                5,
                "# T\n\nIntro.\n\n## A\n\nText.\n\nX\n\n### S\n\nSub.\n".into(),
                "# T\n\nIntro.\n\n## A\n\nX\n\nText.\n\n### S\n\nSub.\n".into(),
            ),
            (
                format!("## A\n\n{a}\n## B\n"),
                1,
                format!("## A\n\n{a}\nX\n\n## B\n"),
                format!("## A\n\nX\n\n{a}\n## B\n"),
            ),
            (
                "## A\n## B\n".into(),
                1,
                "## A\n\nX\n\n## B\n".into(),
                "## A\n\nX\n\n## B\n".into(),
            ),
            (
                "## A\n\n\n## B\n".into(),
                1,
                "## A\n\nX\n\n\n## B\n".into(),
                "## A\n\nX\n\n\n## B\n".into(),
            ),
            (
                "## A\ntext\n## B".into(),
                1,
                "## A\ntext\n\nX\n\n## B".into(),
                "## A\n\nX\n\ntext\n## B".into(),
            ),
            ("## A".into(), 1, "## A\n\nX\n".into(), "## A\n\nX\n".into()),
            (
                "## A\n\ntext".into(),
                1,
                "## A\n\ntext\n\nX\n".into(),
                "## A\n\nX\n\ntext".into(),
            ),
            (
                "Under\nlined\n-----\ntext\n\nNext\n====\n".into(),
                1,
                "Under\nlined\n-----\ntext\n\nX\n\nNext\n====\n".into(),
                "Under\nlined\n-----\n\nX\n\ntext\n\nNext\n====\n".into(),
            ),
            (
                "---\ntitle: x\n---\n# T\n\ntext\n".into(),
                4,
                "---\ntitle: x\n---\n# T\n\ntext\n\nX\n".into(),
                "---\ntitle: x\n---\n# T\n\nX\n\ntext\n".into(),
            ),
            (
                format!("# T\n\n{tag}\ntext\n"),
                1,
                format!("# T\n\n{tag}\ntext\n\nX\n"),
                format!("# T\n\n{tag}\nX\n\ntext\n"),
            ),
            // A heading in a comment is none.
            (
                "## A\n\n<!--\n## Old\n\ntext\n-->\n\n## B\n".into(),
                1,
                "## A\n\n<!--\n## Old\n\ntext\n-->\n\nX\n\n## B\n".into(),
                "## A\n\nX\n\n<!--\n## Old\n\ntext\n-->\n\n## B\n".into(),
            ),
            (
                format!("# T\n\n{tag}"),
                1,
                format!("# T\n\n{tag}\nX\n"),
                format!("# T\n\n{tag}\nX\n"),
            ),
        ];
        for (text, line, last, first) in &cases {
            assert_eq!(&put(&m, text, *line, false), last, "{text}");
            assert_eq!(&put(&m, text, *line, true), first, "{text}");
            let (text, last) = (text.replace('\n', "\r\n"), last.replace('\n', "\r\n"));
            // A text without a line break has no CRLF to keep.
            if text.contains('\n') {
                assert_eq!(put(&m, &text, *line, false), last);
                let bom = format!("\u{feff}{text}");
                assert_eq!(put(&m, &bom, *line, false), format!("\u{feff}{last}"));
                let first = format!("\u{feff}{}", first.replace('\n', "\r\n"));
                assert_eq!(put(&m, &bom, *line, true), first);
            }
        }
        let gone = under_at(&m, &doc(&m, "## A\n\ntext\n"), 3, false).unwrap_err();
        assert_eq!(gone.kind, crate::ErrorKind::Conflict);
    }

    /// <tyr-item id="cc46bdd1-850c-455a-a153-5f2bf47178fb" type="unittest">
    /// A heading is found by its text or its whole line, outside items and code; several of
    /// one text are refused with their lines and the headings around them, or chosen by
    /// `line`; one not there names up to three close ones.
    /// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_heading_by_its_text_and_line() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let text = format!(
            "# Doc\n\n## Limits\n\n{}\n### Tests\n\n## R-1\n\n### Tests\n\nEnd\n---\n",
            item(A, "R-1", 3)
        );
        let o = outline_of(&m, &doc(&m, &text));
        let line = |w: &str, l| o.heading(w, l).map(|h| h.line);
        assert_eq!(line("Limits", None).unwrap(), 3);
        assert_eq!(line("## Limits", None).unwrap(), 3);
        assert_eq!(line("R-1", None).unwrap(), 17);
        assert_eq!(line("End\r\n---", None).unwrap(), 21);
        assert_eq!(line("Tests", Some(1)).unwrap(), 15);
        assert_eq!(line("Tests", Some(16)).unwrap(), 19);
        let e = |w: &str, l| line(w, l).unwrap_err().message;
        assert_eq!(
            e("Tests", None),
            "2 headings read 'Tests' in d.md: line 15 (in Limits), line 19 (in R-1); say which with `--line`, such as 19"
        );
        assert_eq!(
            e("Tests", Some(20)),
            "no heading 'Tests' on or after line 20 of d.md; the last one is on line 19"
        );
        assert_eq!(
            e("Lmits", None),
            "no heading 'Lmits' outside items in d.md; close to it: 'Limits' (line 3)"
        );
        // An item's title and a comment in code are none.
        for w in ["Title", "a comment"] {
            assert!(e(w, None).starts_with("no heading"), "{w}");
        }
        assert_eq!(
            e("Overview", None),
            "no heading 'Overview' outside items in d.md; `tyr doc d.md --outline` shows them"
        );
        assert!(e(" ", None).contains("name the heading"));
    }

    /// <tyr-item id="51d9e302-cbcf-40b4-8026-c2205a37244e" type="unittest">
    /// The places of a document, once each, in the words every front end shows, by chapter
    /// or as they come down the page (one without headings too); equal
    /// headings told apart by the heading around them, else by their line; those left when an
    /// item is moved; and a note when a title is not at the level of the item beside it.
    /// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_in_words() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let text = format!(
            "# Doc\n\n{}\n{}\n## Limits\n\nIntro.\n\n{}\n### Tests\n\n## Empty\n\n### Tests\n\nText.\n\n## Empty\n",
            item(A, "R-1", 3),
            item(B, "R-2", 3),
            item(C, "R-3", 3)
        );
        let o = outline_of(&m, &doc(&m, &text));
        let words =
            |o: &Outline| -> Vec<String> { o.places().into_iter().map(|(_, p)| p.text).collect() };
        assert_eq!(
            words(&o),
            [
                "under Doc, after R-2",
                "before R-1",
                "after R-1",
                "under Limits, after R-3",
                "first under Limits, above its text",
                "before R-3",
                "under Tests (in Limits)",
                "under Empty (in Doc, line 39)",
                "under Tests (in Empty), after its text",
                "first under Tests (in Empty), above its text",
                "under Empty (in Doc, line 45)",
            ]
        );
        // The same places as they come down the page.
        let down = |o: &Outline| -> Vec<String> {
            let (down, mut left) = (o.places_down(), o.places());
            for p in &down {
                left.remove(left.iter().position(|q| q == p).unwrap());
            }
            assert!(left.is_empty(), "{left:?}");
            let at: Vec<_> = down.iter().map(|(at, _)| o.index(at).unwrap()).collect();
            assert!(at.is_sorted(), "{at:?}");
            down.into_iter().map(|(_, p)| p.text).collect()
        };
        assert_eq!(
            down(&o)[..7],
            [
                "before R-1",
                "after R-1",
                "under Doc, after R-2",
                "first under Limits, above its text",
                "before R-3",
                "under Limits, after R-3",
                "under Tests (in Limits)",
            ]
        );
        let bare = outline_of(&m, &doc(&m, &item(A, "R-1", 3)));
        assert_eq!(down(&bare), ["before R-1", "at the end of d.md"]);
        // Each listed place is found again by what it answers.
        for (at, p) in o.places() {
            assert_eq!(o.place(&at).unwrap(), p);
            let args = o.args(&at).unwrap();
            if let (Some(under), At::Under { line, .. }) = (&args.under, &at) {
                assert_eq!(o.heading(under, args.line).unwrap().line, *line);
            }
        }
        // Without the item being moved.
        let rest = o.without(&[A.to_string(), B.to_string()]);
        assert_eq!(words(&rest)[..2], ["under Doc", "under Limits, after R-3"]);
        assert!(o.stand_at(
            &[A.into(), B.into()],
            &At::Under {
                line: 1,
                first: false
            }
        ));
        assert!(!o.stand_at(
            &[B.into(), A.into()],
            &At::Under {
                line: 1,
                first: false
            }
        ));
        assert!(!o.stand_at(
            &[B.into()],
            &At::Under {
                line: 1,
                first: true
            }
        ));

        let first = At::Under {
            line: 1,
            first: true,
        };
        let p = o.landed(A, &first).unwrap();
        assert_eq!(p.text, "first under Doc, before R-2");
        assert_eq!((p.first, p.line), (true, Some(1)));
        assert_eq!((p.after, p.before.as_deref()), (None, Some("R-2")));
        assert_eq!(p.note, None);
        assert_eq!(
            o.place(&At::End).unwrap().text,
            "at the end of d.md, under Empty (in Doc, line 45)"
        );

        // A level that is not the neighbour's, and a document without headings.
        let text = format!("# Doc\n\n{}\n{}", item(A, "R-1", 3), item(B, "R-2", 2));
        let o = outline_of(&m, &doc(&m, &text));
        let p = o
            .landed(
                B,
                &At::Under {
                    line: 1,
                    first: false,
                },
            )
            .unwrap();
        assert_eq!(
            p.note.as_deref(),
            Some("its title is level 2; R-1 beside it is level 3")
        );
        assert_eq!(
            words(&outline_of(&m, &doc(&m, "Text.\n"))),
            ["at the end of d.md"]
        );
        assert_eq!(words(&outline_of(&m, &doc(&m, ""))), ["at the end of d.md"]);
        let one = outline_of(&m, &doc(&m, &item(A, "R-1", 3)));
        assert_eq!(words(&one), ["before R-1", "at the end of d.md"]);
    }

    /// <tyr-item id="7ff85425-f946-4a40-b696-a3ba0655531d" type="unittest">
    /// Moving an item under a heading leaves the rest of its document as it was: a paragraph
    /// above it does not run into the text below it, a byte order mark stays first, and the
    /// line ends stay CRLF though the text left has none.
    /// <tyr-link type="verifies" target="bebb5b27-ed56-46b5-a6c4-9fcdd7d6cf06"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_move_leaves_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let m = model(d.path());
        let p = m.root.join("d.md");
        let a = item(A, "R-1", 3);
        for (text, line, want) in [
            (
                format!("Text.\n\n{a}H1\n---\n\n## K\n"),
                a.lines().count() + 3,
                format!("Text.\n\nH1\n---\n\n{a}\n## K\n"),
            ),
            (
                format!("\u{feff}{a}\n# K\n\ntext\n"),
                a.lines().count() + 2,
                format!("\u{feff}# K\n\ntext\n\n{a}"),
            ),
            (
                format!("{a}\n# K").replace('\n', "\r\n"),
                a.lines().count() + 2,
                format!("# K\n\n{a}").replace('\n', "\r\n"),
            ),
        ] {
            std::fs::write(&p, &text).unwrap();
            move_item(&m, &p, A, &p, &MoveTo::Under { line, first: false }).unwrap();
            assert_eq!(std::fs::read_to_string(&p).unwrap(), want);
        }
    }
}
