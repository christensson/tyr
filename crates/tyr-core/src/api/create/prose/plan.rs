//! What becomes of each block of a document's text when items are made of it: the one plan both
//! UIs show and write, and the numbers the text carries as keys (ADR 0039).

use std::collections::HashMap;
use std::ops::Range;

use super::super::key::number_prefix;
use crate::markdown::{Block, BlockKind};

/// How chosen blocks of a document's text are made items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    /// All of them one item: only without a heading after the first block (headings
    /// stay the document's structure).
    One,
    /// One per section of the deepest heading level, its heading the title; higher
    /// headings stay the document's.
    Sections,
    /// One per paragraph, list, table or code block; one without a number of its own and without
    /// the type's required words joins the item before it, as its note.
    Paragraphs,
    /// As per paragraph, but each entry of a list on its own (with the lists nested in it).
    Entries,
    /// Each paragraph, list, table or code block, whatever its words.
    Every,
    /// Where only lists are chosen: each of their entries, whatever its words.
    EveryEntry,
}

impl Split {
    pub const ALL: [Split; 6] = [
        Split::One,
        Split::Sections,
        Split::Paragraphs,
        Split::Entries,
        Split::Every,
        Split::EveryEntry,
    ];

    /// Its name in both UIs.
    pub fn label(self) -> &'static str {
        match self {
            Split::One => "One item",
            Split::Sections => "One per section",
            Split::Paragraphs => "One per paragraph",
            Split::Entries => "One per list entry",
            Split::Every => "Every paragraph",
            Split::EveryEntry => "Every list entry",
        }
    }
}

/// An item to make of chosen blocks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proposal {
    /// Its lines of the text given (0-based): whole blocks, or whole entries of a list.
    pub lines: Range<usize>,
    /// Whether it starts with a heading, which is its title.
    pub headed: bool,
    /// Its title: the heading it starts with, else its first line.
    pub title: String,
    /// The key its text starts with, if that is its own number and the only one.
    pub number: Option<String>,
    /// Said when it may be more than one requirement: its text (headings left out) holds the
    /// type's required words more than once ("2 × shall: one requirement per item?"), or
    /// another number. Never split by itself.
    pub mark: Option<String>,
}

/// What becomes of a block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Becomes {
    /// It starts this item.
    Item(Proposal),
    /// It is part of the item above; why, where its words decided it.
    Joined(Option<String>),
    /// It stays the document's text, and why.
    Left(String),
    /// A heading, which stays the document's structure.
    Heading,
}

/// One chosen block, or an entry of a list where those are taken each, in the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Its first line of the text given (0-based).
    pub line: usize,
    /// Its first line in plain words; of an item its title.
    pub text: String,
    pub becomes: Becomes,
}

impl Row {
    /// What both UIs say of a block that is no item of its own: "joined (no shall or must)",
    /// "left out (a rule)".
    pub fn said(&self) -> Option<String> {
        Some(match &self.becomes {
            Becomes::Item(_) => return None,
            Becomes::Joined(None) => "joined".to_string(),
            Becomes::Joined(Some(why)) => format!("joined ({why})"),
            Becomes::Left(why) => format!("left out ({why})"),
            Becomes::Heading => "stays a heading".to_string(),
        })
    }
}

/// The items `rows` make.
pub fn items(rows: &[Row]) -> impl Iterator<Item = &Proposal> {
    rows.iter().filter_map(|r| match &r.becomes {
        Becomes::Item(p) => Some(p),
        _ => None,
    })
}

/// How many blocks of `rows` are left out, and how many joined to an item for their words:
/// "1 left out, 2 joined"; empty where none is.
pub fn beside_items(rows: &[Row]) -> String {
    let of = |f: fn(&Becomes) -> bool, what: &str| {
        let n = rows.iter().filter(|r| f(&r.becomes)).count();
        (n > 0).then(|| format!("{n} {what}"))
    };
    let left = of(|b| matches!(b, Becomes::Left(_)), "left out");
    let joined = of(|b| matches!(b, Becomes::Joined(Some(_))), "joined");
    let both: Vec<String> = left.into_iter().chain(joined).collect();
    both.join(", ")
}

/// Chosen `blocks` in words, as both UIs say them: "2 paragraphs, 1 heading", each kind
/// in the order it first comes.
pub fn chosen_words(blocks: &[Block]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for b in blocks {
        let noun = b.kind.noun();
        match counts.iter_mut().find(|(n, _)| *n == noun) {
            Some((_, c)) => *c += 1,
            None => counts.push((noun, 1)),
        }
    }
    (counts.iter())
        .map(|(n, c)| match c {
            1 => format!("1 {n}"),
            _ => format!("{c} {n}s"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// How often `text` holds each of `required` (in lower case) as a whole word, in any case.
fn required_count(text: &str, required: &[String]) -> Vec<usize> {
    let mut out = vec![0; required.len()];
    if required.is_empty() {
        return out;
    }
    for w in text.split(|c: char| !c.is_alphanumeric()) {
        if w.is_empty() {
            continue;
        }
        let w = w.to_lowercase();
        for (r, n) in required.iter().zip(&mut out) {
            *n += usize::from(*r == w);
        }
    }
    out
}

/// The longest text looked at for a key, in bytes.
const KEY_MAX: usize = 40;

/// The key that `line` starts with, past a heading's `#`s, a list entry's marker and emphasis,
/// where it is the number of what follows and not a word of its sentence: `**R-5** The lamp`,
/// `R-5: the lamp`, not `R-5 applies here`, `R-5, R-6 and R-7` or `R-5.1`. A number is what
/// `is_key` takes, with something before its digits, exactly as it is written.
fn own_number(line: &str, is_key: &dyn Fn(&str) -> bool, needs_text: bool) -> Option<String> {
    let mut s = line.trim();
    if !s.bytes().take(2 * KEY_MAX).any(|b| b.is_ascii_digit()) {
        return None;
    }
    if let Some(n) = crate::markdown::entry_marker(s).filter(|n| *n <= s.len()) {
        s = s.get(n..).unwrap_or(s).trim_start();
        for b in ["[ ] ", "[x] ", "[X] "] {
            s = s.strip_prefix(b).unwrap_or(s);
        }
    }
    s = s.trim_start_matches('#').trim_start();
    s = s.trim_start_matches(['*', '_', '[', '(', '`']);
    let b = s.as_bytes();
    let ends = (1..=b.len().min(KEY_MAX)).filter(|&i| {
        b[i - 1].is_ascii_digit() && !b.get(i).is_some_and(|c: &u8| c.is_ascii_digit())
    });
    for end in ends {
        let key = &s[..end];
        if number_prefix(key).is_some_and(|p| !p.is_empty())
            && is_key(key)
            && numbers_text(&s[end..], is_key, needs_text)
        {
            return Some(key.to_string());
        }
    }
    None
}

/// Whether what follows a key at the start of a line, `rest`, is the text it numbers.
fn numbers_text(rest: &str, is_key: &dyn Fn(&str) -> bool, needs_text: bool) -> bool {
    const MARKS: [char; 5] = ['*', '_', ']', ')', '`'];
    // A link's text.
    if rest.starts_with("](") || rest.starts_with("][") {
        return false;
    }
    let rest = rest.trim_start_matches(MARKS);
    let (stop, rest) = match rest.strip_prefix([':', '.', ')', '|']) {
        Some(r) => (true, r.trim_start_matches(MARKS)),
        None => (false, rest),
    };
    if rest.trim().is_empty() {
        return !needs_text;
    }
    if !rest.starts_with(char::is_whitespace) {
        return false;
    }
    let text = rest.trim_start();
    if stop {
        return true;
    }
    // `R-5 – R-7 apply`, `R-5 R-6 apply`: several.
    let dash = text.strip_prefix(['-', '–', '—']);
    let after = dash.unwrap_or(text).trim_start();
    let another = (1..=after.len().min(KEY_MAX)).any(|i| {
        after.is_char_boundary(i)
            && after[..i].ends_with(|c: char| c.is_ascii_digit())
            && is_key(&after[..i])
    });
    if another || dash.is_some() {
        return !another;
    }
    // A sentence goes on in lower case: the key is a word of it.
    let text = text.trim_start_matches(['*', '_', '`', '[', '(', '"', '\'', '“', '„', '«', '‘']);
    text.starts_with(|c: char| c.is_alphanumeric() && !c.is_lowercase())
}

/// What a block says of what becomes of it.
struct Fact {
    kind: BlockKind,
    lines: Range<usize>,
    /// Holds a required word.
    holds: bool,
    /// How often each, without an alert's label.
    counts: Vec<usize>,
    /// The keys its lines start with, the first where its first line does.
    number: Option<String>,
    others: Vec<String>,
    /// A rule or a comment: never an item of its own.
    bare: Option<&'static str>,
}

impl Fact {
    fn level(&self) -> Option<usize> {
        match self.kind {
            BlockKind::Heading(l) => Some(l),
            _ => None,
        }
    }
}

/// Chosen blocks looked at for an item type, once for every way to make items of them.
pub struct Look<'t> {
    lines: Vec<&'t str>,
    required: Vec<String>,
    /// The words as the model writes them: "shall or must".
    words: String,
    /// The blocks, and the same with each entry of a list on its own.
    blocks: Vec<Fact>,
    entries: Vec<Fact>,
}

impl<'t> Look<'t> {
    /// `blocks`: top-level blocks of `text`, as [`crate::markdown::blocks`] gives them, contiguous.
    /// `required`: the type's `required_words`. `is_key`: whether a text is a key of the type by
    /// its pattern (never, for one without).
    pub fn new(
        text: &'t str,
        blocks: &[Block],
        required: &[String],
        is_key: &dyn Fn(&str) -> bool,
    ) -> Look<'t> {
        let lines: Vec<&str> = text.lines().collect();
        let words = match required {
            [] => String::new(),
            [one] => one.clone(),
            [some @ .., last] => format!("{} or {last}", some.join(", ")),
        };
        let required: Vec<String> = required.iter().map(|r| r.to_lowercase()).collect();
        let fact = |b: &Block| {
            let own = lines[b.lines.clone()].join("\n");
            let raw = required_count(&own, &required);
            let holds = raw.iter().any(|n| *n > 0);
            let counts = match own.contains("[!") {
                true => required_count(&crate::markdown::without_alerts(&own), &required),
                false => raw,
            };
            let numbered = !matches!(
                b.kind,
                BlockKind::Code | BlockKind::Html | BlockKind::Table | BlockKind::Rule
            );
            let mut number = None;
            let mut others = Vec::new();
            for (k, l) in own.lines().enumerate().filter(|_| numbered) {
                match own_number(l, is_key, k > 0) {
                    Some(n) if k == 0 => number = Some(n),
                    Some(n) => others.push(n),
                    None => {}
                }
            }
            let comment = || {
                b.kind == BlockKind::Html
                    && own.trim_start().starts_with("<!--")
                    && own.trim_end().ends_with("-->")
                    && own.matches("<!--").count() == 1
            };
            let bare = match b.kind {
                BlockKind::Rule => Some("a rule"),
                _ if comment() => Some("a comment"),
                _ => None,
            };
            Fact {
                kind: b.kind,
                lines: b.lines.clone(),
                holds: holds && bare.is_none(),
                counts,
                number,
                others,
                bare,
            }
        };
        let entries = match blocks.iter().any(|b| b.kind == BlockKind::List) {
            true => crate::markdown::with_entries(text, blocks),
            false => Vec::new(),
        };
        Look {
            blocks: blocks.iter().map(fact).collect(),
            entries: entries.iter().map(fact).collect(),
            lines,
            required,
            words,
        }
    }

    /// Whether every block chosen but headings is a list.
    fn only_lists(&self) -> bool {
        let list = |b: &&Fact| b.level().is_none();
        self.blocks
            .iter()
            .filter(list)
            .all(|b| b.kind == BlockKind::List)
            && self.blocks.iter().any(|b| b.kind == BlockKind::List)
    }

    fn facts(&self, split: Split) -> &[Fact] {
        match split {
            Split::Entries | Split::EveryEntry if !self.entries.is_empty() => &self.entries,
            _ => &self.blocks,
        }
    }

    /// What becomes of every block with `split`, in the document's order; empty where it makes
    /// no item.
    pub fn rows(&self, split: Split) -> Vec<Row> {
        let facts = self.facts(split);
        let no_word = || format!("no {}", self.words);
        // Each block's item, by the index of its first block, or why it is in none (empty: a
        // heading).
        let mut to: Vec<Result<(usize, Option<String>), String>> = Vec::new();
        match split {
            // Text under at most a heading first: a heading alone is no item.
            Split::One => {
                let headed = |b: &Fact| b.level().is_some();
                let text = facts.first().is_some_and(|b| !headed(b)) || facts.len() > 1;
                if !text
                    || facts.iter().skip(1).any(headed)
                    || facts.iter().all(|b| b.bare.is_some())
                {
                    return Vec::new();
                }
                to.extend(facts.iter().map(|_| Ok((0, None))));
            }
            Split::Sections => {
                let Some(deepest) = facts.iter().filter_map(Fact::level).max() else {
                    return Vec::new();
                };
                let mut open = None;
                for (k, b) in facts.iter().enumerate() {
                    to.push(match b.level() {
                        // One with no text after it in the choice stays the document's too.
                        Some(l) if l == deepest => {
                            let text = facts.get(k + 1).is_some_and(|b| b.level().is_none());
                            open = text.then_some(k);
                            open.map(|k| (k, None)).ok_or_else(String::new)
                        }
                        // A higher heading ends the section.
                        Some(_) => {
                            open = None;
                            Err(String::new())
                        }
                        None => open
                            .map(|k| (k, None))
                            .ok_or_else(|| format!("under no {} heading", "#".repeat(deepest))),
                    });
                }
            }
            Split::Paragraphs | Split::Entries | Split::Every | Split::EveryEntry => {
                let every =
                    matches!(split, Split::Every | Split::EveryEntry) || self.words.is_empty();
                let mut open = None;
                for (k, b) in facts.iter().enumerate() {
                    to.push(if b.level().is_some() {
                        open = None;
                        Err(String::new())
                    } else if b.bare.is_none() && (every || b.holds || b.number.is_some()) {
                        open = Some(k);
                        Ok((k, None))
                    } else if let Some(why) = b.bare.filter(|_| every) {
                        open = None;
                        Err(why.into())
                    } else {
                        let why = || b.bare.map_or_else(no_word, str::to_string);
                        match open {
                            Some(k) => Ok((k, Some(why()))),
                            // One before every item stays the document's.
                            None => Err(why()),
                        }
                    });
                }
            }
        }
        if !to.iter().any(Result::is_ok) {
            return Vec::new();
        }
        let mut rows = Vec::with_capacity(facts.len());
        let mut k = 0;
        for (i, t) in to.iter().enumerate() {
            let becomes = match t {
                Err(why) if why.is_empty() => Becomes::Heading,
                Err(why) => Becomes::Left(why.clone()),
                Ok((first, _)) if *first == i => {
                    k = k.max(i);
                    while k < to.len() && matches!(&to[k], Ok((f, _)) if *f == i) {
                        k += 1;
                    }
                    Becomes::Item(self.proposal(&facts[i..k]))
                }
                Ok((_, why)) => Becomes::Joined(why.clone()),
            };
            let text = match &becomes {
                Becomes::Item(p) => p.title.clone(),
                _ => self.title(&facts[i]),
            };
            rows.push(Row {
                line: facts[i].lines.start,
                text,
                becomes,
            });
        }
        rows
    }

    /// The text of the first line of `b`, in plain words.
    fn title(&self, b: &Fact) -> String {
        let first = self.lines.get(b.lines.start).copied().unwrap_or_default();
        if b.level().is_some() {
            let own = self.lines[b.lines.clone()].join("\n");
            let heading = crate::markdown::headings(&own).into_iter().next();
            return heading.map(|(_, _, t)| t).unwrap_or_default();
        }
        crate::formats::first_line_title(first).unwrap_or_else(|| first.trim().to_string())
    }

    /// The item made of `facts`.
    fn proposal(&self, facts: &[Fact]) -> Proposal {
        let first = &facts[0];
        let headed = first.level().is_some();
        let mut counts = vec![0; self.required.len()];
        for b in facts.iter().filter(|b| b.level().is_none()) {
            for (n, c) in counts.iter_mut().zip(&b.counts) {
                *n += c;
            }
        }
        let mut numbers: Vec<&String> = (facts.iter())
            .flat_map(|b| b.number.iter().chain(&b.others))
            .collect();
        // Its heading's number is its own; without one there, a number in its text only
        // where that is the only one.
        let own = match (&first.number, numbers.len()) {
            (Some(n), _) if headed => Some(n),
            (Some(n), 1) => Some(n),
            (None, 1) if headed => facts.get(1).and_then(|b| b.number.as_ref()),
            _ => None,
        };
        let several = match (headed, &first.number) {
            // Said again in its text, it is no other one.
            (true, Some(n)) => {
                numbers.retain(|x| *x != n);
                !numbers.is_empty()
            }
            _ => numbers.len() > 1,
        };
        let n: usize = counts.iter().sum();
        let mut marks = Vec::new();
        if n > 1 {
            let names: Vec<&str> = (self.required.iter().zip(&counts))
                .filter(|(_, n)| **n > 0)
                .map(|(w, _)| w.as_str())
                .collect();
            marks.push(format!("{n} × {}", names.join("/")));
        }
        if several {
            let more = numbers.len().saturating_sub(3);
            let names: Vec<&str> = numbers.iter().take(3).map(|n| n.as_str()).collect();
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            marks.push(format!("holds {}{more}", names.join(", ")));
        }
        Proposal {
            lines: first.lines.start..facts[facts.len() - 1].lines.end,
            headed,
            title: self.title(first),
            number: own.cloned(),
            mark: (!marks.is_empty())
                .then(|| format!("{}: one requirement per item?", marks.join(", "))),
        }
    }

    /// The ways the blocks may be split, each with how many items it makes: one item always,
    /// the others only where they differ from the ones before them.
    pub fn splits(&self) -> Vec<(Split, usize)> {
        let mut seen: Vec<Vec<Range<usize>>> = Vec::new();
        let mut out = Vec::new();
        for s in Split::ALL {
            match s {
                Split::Every if self.only_lists() => continue,
                Split::EveryEntry if !self.only_lists() => continue,
                _ => {}
            }
            let rows = self.rows(s);
            let shape: Vec<_> = items(&rows).map(|p| p.lines.clone()).collect();
            if shape.is_empty() || seen.contains(&shape) {
                continue;
            }
            out.push((s, shape.len()));
            seen.push(shape);
        }
        out
    }

    /// The split offered first: per list entry or per paragraph when two or more of them start
    /// with a number of their own; else per section when the blocks hold headings of one level,
    /// else per list entry or per paragraph when two or more entries, or blocks, hold the type's
    /// required words, else one item. Only one of `offered` ([`Look::splits`]).
    pub fn first(&self, offered: &[(Split, usize)]) -> Split {
        let has = |s: Split| offered.iter().any(|(o, _)| *o == s);
        let numbered = |f: &[Fact]| {
            (f.iter())
                .filter(|b| b.level().is_none() && b.number.is_some())
                .count()
        };
        let (blocks, entries) = (numbered(&self.blocks), numbered(&self.entries));
        if entries > blocks && entries >= 2 && has(Split::Entries) {
            return Split::Entries;
        }
        if blocks >= 2 && has(Split::Paragraphs) {
            return Split::Paragraphs;
        }
        let mut levels: Vec<usize> = self.blocks.iter().filter_map(Fact::level).collect();
        levels.sort_unstable();
        levels.dedup();
        let hold = |f: &[Fact], list: bool| {
            (f.iter())
                .filter(|b| b.level().is_none() && b.holds)
                .filter(|b| !list || b.kind == BlockKind::List)
                .count()
        };
        if levels.len() == 1 && has(Split::Sections) {
            Split::Sections
        } else if has(Split::Entries) && hold(&self.entries, true) >= 2 {
            Split::Entries
        } else if hold(&self.blocks, false) >= 2 && has(Split::Paragraphs) {
            Split::Paragraphs
        } else {
            offered.first().map_or(Split::One, |(s, _)| *s)
        }
    }
}

/// Whether a text is a key of the type `def` by its pattern; nothing is, for a type without one.
pub fn is_key_of(def: &crate::model::ItemType) -> impl Fn(&str) -> bool + '_ {
    let re = def.key_field().and_then(|f| match &f.kind {
        crate::model::FieldKind::Pattern(re) => Some(re),
        _ => None,
    });
    move |x| re.is_some_and(|re| re.is_match(x))
}

/// The values the items of a project have in `field`, each with what names the item.
pub fn taken_keys(p: &crate::scan::Project, field: &str) -> Vec<(String, String)> {
    let named = |it: &crate::scan::Item| match it.obsolete {
        true => format!("{} (obsolete)", it.short_id()),
        false => it.short_id().to_string(),
    };
    (p.items.iter())
        .filter_map(|it| Some((crate::graph::value_text(it.fields.get(field)?), named(it))))
        .collect()
}

/// The key that `text`, whole blocks of a document, starts with and that is its own number.
pub fn number_of(text: &str, is_key: &dyn Fn(&str) -> bool) -> Option<String> {
    let blocks = crate::markdown::blocks(text);
    let look = Look::new(text, &blocks, &[], is_key);
    (!look.blocks.is_empty())
        .then(|| look.proposal(&look.blocks))?
        .number
}

/// The numbers a text carries, as keys of its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FromText {
    /// No item starts with one: nothing to say.
    None,
    /// They can't be the keys, and why.
    No(String),
    /// One key for each item, in order.
    Keys(Vec<String>),
}

/// A key as compared with others: `R-05` and `R-5` are one number.
fn canonical(key: &str) -> String {
    let prefix = number_prefix(key).unwrap_or(key);
    let mut out = prefix.to_string();
    out.push_str(key[prefix.len()..].trim_start_matches('0'));
    out
}

/// Whether the numbers that the items of `rows` start with can be their keys: each has one, all
/// differ, and none is that of an item of the project (`taken`: its key and what names it).
/// `line`: the line of the file the text starts on.
pub fn from_text(rows: &[Row], line: usize, taken: &[(String, String)]) -> FromText {
    let all: Vec<(usize, Option<&String>)> = (rows.iter())
        .filter_map(|r| match &r.becomes {
            Becomes::Item(p) => Some((line + r.line, p.number.as_ref())),
            _ => None,
        })
        .collect();
    if all.iter().all(|(_, n)| n.is_none()) {
        return FromText::None;
    }
    let no = |why: String| FromText::No(format!("not from the text: {why}"));
    // Each number, by its place in `all`.
    let mut own: HashMap<String, usize> = HashMap::new();
    for (k, (at, n)) in all.iter().enumerate() {
        let Some(n) = n else {
            return no(format!(
                "the item on line {at} starts with no number of its own"
            ));
        };
        if let Some(first) = own.insert(canonical(n), k) {
            let first = all[first].0;
            return no(format!("{n} stands on lines {first} and {at}"));
        }
    }
    let mut clash: Option<(usize, String)> = None;
    for (key, name) in taken {
        if let Some(&k) = own.get(&canonical(key))
            && clash.as_ref().is_none_or(|(first, _)| k < *first)
            && let Some(n) = all[k].1
        {
            let as_key = if key == n {
                String::new()
            } else {
                format!(" as {key}")
            };
            clash = Some((k, format!("{n} is taken by {name}{as_key}")));
        }
    }
    match clash {
        Some((_, why)) => no(why),
        None => FromText::Keys(all.into_iter().filter_map(|(_, n)| n.cloned()).collect()),
    }
}

/// The keys taken from the text in words: "from the text (R-5 … R-9)".
pub fn from_text_words(keys: &[String]) -> String {
    match keys {
        [a, .., b] => format!("from the text ({a} … {b})"),
        [a] => format!("from the text ({a})"),
        [] => String::new(),
    }
}

/// `n` keys from `first` on, counting up: `R-07`, `R-08` … `R-10`.
pub fn counted_up(first: &str, n: usize) -> Vec<String> {
    let prefix = number_prefix(first).unwrap_or(first);
    let digits = &first[prefix.len()..];
    let start: u64 = digits.parse().unwrap_or(1);
    (0..n as u64)
        .map(|k| format!("{prefix}{:0w$}", start.saturating_add(k), w = digits.len()))
        .collect()
}

/// Said beside the key `key` of an item whose text starts with the number `number`, where they
/// differ: "≠ R-6 in the text".
pub fn differs(key: &str, number: Option<&String>) -> Option<String> {
    let n = number.filter(|n| *n != key)?;
    Some(format!("≠ {n} in the text"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(x: &str) -> bool {
        regex::Regex::new(r"^(?:(R|SW-[A-Z]+)-\d+)$")
            .unwrap()
            .is_match(x)
    }

    fn look(text: &str) -> Look<'_> {
        let blocks: Vec<Block> = (crate::markdown::blocks(text).into_iter())
            .filter(|b| b.kind != BlockKind::FrontMatter)
            .collect();
        Look::new(text, &blocks, &["shall".into(), "Must".into()], &key)
    }

    /// The rows as a user reads them.
    fn said(text: &str, split: Split) -> Vec<String> {
        (look(text).rows(split).iter())
            .map(|r| match &r.becomes {
                Becomes::Item(p) => format!("{} {}", p.number.as_deref().unwrap_or("-"), r.text),
                _ => format!("{}: {}", r.said().unwrap(), r.text),
            })
            .collect()
    }

    fn owned(taken: &[(&str, &str)]) -> Vec<(String, String)> {
        (taken.iter())
            .map(|(k, by)| (k.to_string(), by.to_string()))
            .collect()
    }

    const OLD: &str = concat!(
        "The level can be set.\n\n",
        "The lamp shall light.\n\n",
        "---\n\n",
        "At noon it is dark.\n\n",
        "## Night\n\n",
        "It is dark.\n\n",
        "- It must glow.\n- It can blink.\n\n",
        "<!-- page 2: it shall -->\n\n",
        "```\nshall\n```\n",
    );

    /// <tyr-item id="e1a64a68-0d06-4c95-931d-5182e93de475" type="unittest">
    /// Every chosen block has a row in the document's order, whatever the way: an item, joined
    /// to the one above or left out, with the reason, a heading staying one; a comment that
    /// says `shall` is no item. **Every paragraph** makes an item of each but a rule and a comment,
    /// and is offered only where it differs, **Every list entry** where only lists are chosen.
    /// The items hold exactly the lines of their rows.
    /// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
    /// <tyr-link type="verifies" target="6dd7e113-e82b-4dbe-9dad-c081b3000f0c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_block_has_a_row() {
        assert_eq!(
            said(OLD, Split::Paragraphs),
            [
                "left out (no shall or Must): The level can be set.",
                "- The lamp shall light.",
                "joined (a rule): ---",
                "joined (no shall or Must): At noon it is dark.",
                "stays a heading: Night",
                "left out (no shall or Must): It is dark.",
                "- It must glow.",
                "joined (a comment): <!-- page 2: it shall -->",
                "- ```",
            ]
        );
        let every = said(OLD, Split::Every);
        assert_eq!(every.iter().filter(|r| r.starts_with("- ")).count(), 6);
        assert_eq!(every[2], "left out (a rule): ---");
        assert_eq!(every[7], "left out (a comment): <!-- page 2: it shall -->");
        assert_eq!(
            said(OLD, Split::Sections)[..4],
            [
                "left out (under no ## heading): The level can be set.",
                "left out (under no ## heading): The lamp shall light.",
                "left out (under no ## heading): ---",
                "left out (under no ## heading): At noon it is dark.",
            ]
        );
        assert_eq!(said(OLD, Split::Entries).len(), 10);
        let l = look(OLD);
        assert_eq!(
            beside_items(&l.rows(Split::Paragraphs)),
            "2 left out, 3 joined"
        );
        assert_eq!(beside_items(&l.rows(Split::Every)), "2 left out");
        // No block of any way without a row, no line in two items or in another's row.
        for (split, n) in l.splits() {
            let rows = l.rows(split);
            let blocks = match split {
                Split::Entries => 10,
                _ => 9,
            };
            assert_eq!((rows.len(), items(&rows).count()), (blocks, n), "{split:?}");
            let made: Vec<&Proposal> = items(&rows).collect();
            assert!(made.windows(2).all(|w| w[0].lines.end <= w[1].lines.start));
            for (k, r) in rows.iter().enumerate() {
                let inside = made.iter().position(|p| p.lines.contains(&r.line));
                let above = items(&rows[..=k]).count().checked_sub(1);
                match r.becomes {
                    Becomes::Item(_) | Becomes::Joined(_) => assert_eq!(inside, above),
                    _ => assert_eq!(inside, None, "{r:?}"),
                }
            }
        }
        let ways = |t: &str| {
            look(t)
                .splits()
                .into_iter()
                .map(|(s, _)| s)
                .collect::<Vec<_>>()
        };
        assert!(ways(OLD).contains(&Split::Every));
        assert!(!ways("It shall.\n\nIt must.\n").contains(&Split::Every));
        let list = "- It shall a.\n- It is b.\n- c\n";
        assert_eq!(ways(list), [Split::One, Split::EveryEntry]);
        assert_eq!(items(&look(list).rows(Split::EveryEntry)).count(), 3);
    }

    /// <tyr-item id="55f2a4f7-03a8-4be1-b33e-da5fec754267" type="unittest">
    /// A key at the start of a paragraph is its number past a heading's `#`s, a list entry's
    /// marker, a task box and emphasis, exactly as written; not in another form, in the middle,
    /// as a word of the sentence, one of several, the start of a longer number, a link's text,
    /// or digits alone.
    /// <tyr-link type="verifies" target="85129867-158a-4aea-bc1b-c33b0e23f19a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_paragraphs_own_number() {
        for (line, number) in [
            ("R-5 The lamp", Some("R-5")),
            ("**R-5** The lamp", Some("R-5")),
            ("**R-5:** the lamp", Some("R-5")),
            ("R-5: the lamp", Some("R-5")),
            ("[R-5] The lamp", Some("R-5")),
            ("(R-5) *The* lamp", Some("R-5")),
            ("R-5. the lamp", Some("R-5")),
            ("R-5 - the lamp", Some("R-5")),
            ("R-5 – Die Lampe", Some("R-5")),
            ("R-5 \"The lamp\"", Some("R-5")),
            ("R-5\tDie Lampe", Some("R-5")),
            ("R-5 灯", Some("R-5")),
            ("### R-5", Some("R-5")),
            ("- [ ] R-5 The lamp", Some("R-5")),
            ("12. R-5 The lamp", Some("R-5")),
            ("SW-BRK-12 The lamp", Some("SW-BRK-12")),
            ("R-05 The lamp", Some("R-05")),
            ("R-5 applies here", None),
            ("R-5 and R-6 apply", None),
            ("R-5, R-6 and R-7 apply", None),
            ("R-5 – R-7 apply", None),
            ("R-5–R-7 apply", None),
            ("R-5 R-6 The lamp", None),
            ("R-5/R-6 The lamp", None),
            ("R-5.1 The lamp", None),
            ("R-5a The lamp", None),
            ("R-5's lamp", None),
            ("[R-5](x.md) The lamp", None),
            ("R 5 The lamp", None),
            ("r-5 The lamp", None),
            ("R- 5 The lamp", None),
            ("5 The lamp", None),
            ("The lamp R-5 shall", None),
            ("XR-5 The lamp", None),
            ("", None),
        ] {
            assert_eq!(own_number(line, &key, false).as_deref(), number, "{line}");
        }
        let digits = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
        assert_eq!(own_number("12 lamps", &digits, false), None);
        assert_eq!(own_number("12 Lamps", &digits, false), None);
        assert_eq!(number_of("# R-5\n\nText.\n", &key).as_deref(), Some("R-5"));
        assert_eq!(
            number_of("### Lamp\n\nR-5 Text.\n", &key).as_deref(),
            Some("R-5")
        );
        assert_eq!(number_of("R-5 Text.\nR-6 More.\n", &key), None);
        assert_eq!(number_of("```\nR-5 Text.\n```\n", &key), None);
        assert_eq!(number_of("", &key), None);
    }

    /// <tyr-item id="884b39fc-16a9-49ad-8bc9-a5ecab98b552" type="unittest">
    /// Paragraphs that start with a number are items whatever their words, one per paragraph
    /// first; their numbers are the keys when each has one, all differ and none is taken, an
    /// obsolete item's included. Else the reason names the line, or the item that has it:
    /// one missing, one twice, one taken, also as `R-5` for `R-05`. A text without any says
    /// nothing. Numbers of a list make one item per entry; an item with several of them is marked and has none.
    /// <tyr-link type="verifies" target="85129867-158a-4aea-bc1b-c33b0e23f19a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_texts_numbers_as_keys() {
        let old = "R-5 The user can.\n\nR-6 It shall.\n\nR-8 At noon.\n\nA note.\n";
        let l = look(old);
        let offered = l.splits();
        assert_eq!(l.first(&offered), Split::Paragraphs);
        assert_eq!(
            said(old, Split::Paragraphs),
            [
                "R-5 R-5 The user can.",
                "R-6 R-6 It shall.",
                "R-8 R-8 At noon.",
                "joined (no shall or Must): A note.",
            ]
        );
        let keys = |t: &str, split: Split, taken: &[(&str, &str)]| match from_text(
            &look(t).rows(split),
            11,
            &owned(taken),
        ) {
            FromText::None => "-".to_string(),
            FromText::No(why) => why,
            FromText::Keys(k) => k.join(" "),
        };
        let per = Split::Paragraphs;
        assert_eq!(keys(old, per, &[("R-7", "a"), ("Q-5", "b")]), "R-5 R-6 R-8");
        assert_eq!(
            keys(old, per, &[("R-8", "1a2b3c4d"), ("R-6", "9f (obsolete)")]),
            "not from the text: R-6 is taken by 9f (obsolete)"
        );
        assert_eq!(
            keys("R-05 It shall.\n\nR-06 It shall.\n", per, &[("R-5", "1a")]),
            "not from the text: R-05 is taken by 1a as R-5"
        );
        assert_eq!(
            keys("R-05 It shall.\n\nR-06 It shall.\n", per, &[]),
            "R-05 R-06"
        );
        assert_eq!(
            keys("R-5 It shall.\n\nR-05 It shall.\n", per, &[]),
            "not from the text: R-05 stands on lines 11 and 13"
        );
        assert_eq!(
            keys("R-5 It shall.\n\nThe lamp shall.\n", per, &[]),
            "not from the text: the item on line 13 starts with no number of its own"
        );
        assert_eq!(keys("It shall.\n\nR-5 applies, it shall.\n", per, &[]), "-");
        // Of a list: per entry; as one item it has none of them.
        let list = "- R-5 It can.\n- R-6 It is.\n";
        let l = look(list);
        assert_eq!(l.first(&l.splits()), Split::Entries);
        assert_eq!(keys(list, Split::Entries, &[]), "R-5 R-6");
        assert_eq!(keys(list, Split::One, &[]), "-");
        let one = l.rows(Split::One);
        let mark = items(&one).next().unwrap().mark.as_deref();
        assert_eq!(mark, Some("holds R-5, R-6: one requirement per item?"));

        assert_eq!(counted_up("R-099", 3), ["R-099", "R-100", "R-101"]);
        assert_eq!(counted_up("R-9", 2), ["R-9", "R-10"]);
        assert_eq!(
            differs("R-1", Some(&"R-6".into())).as_deref(),
            Some("≠ R-6 in the text")
        );
        assert_eq!(differs("R-6", Some(&"R-6".into())), None);
        assert_eq!(
            from_text_words(&["R-5".into(), "R-9".into()]),
            "from the text (R-5 … R-9)"
        );
    }

    /// <tyr-item id="22f556b5-fca1-46d3-aadc-1366c4d0fc4e" type="unittest">
    /// The work of planning a text grows with its paragraphs, not with their square: ten times
    /// as many take about ten times the allocations.
    /// <tyr-link type="verifies" target="bfb2989f-6cab-4f38-8435-c524defa9c99"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_text_is_planned_in_linear_time() {
        let cost = |n: usize| {
            let text: String = (0..n)
                .map(|k| format!("R-{k} The lamp shall light.\n\nA note.\n\n"))
                .collect();
            let blocks = crate::markdown::blocks(&text);
            crate::alloc_count::allocations(|| {
                let l = Look::new(&text, &blocks, &["shall".into()], &|x: &str| {
                    x.starts_with("R-")
                });
                let first = l.first(&l.splits());
                let rows = l.rows(first);
                let taken = owned(&[("R-x", "a")]);
                assert!(matches!(from_text(&rows, 1, &taken), FromText::Keys(_)));
            })
            .1
        };
        let (small, large) = (cost(100), cost(1000));
        assert!(large < small * 12, "{small} → {large}");
    }
}
