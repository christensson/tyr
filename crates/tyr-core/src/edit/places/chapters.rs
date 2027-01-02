//! A document's chapters and the places one can go to (ADR 0053). A chapter is a heading with
//! everything below it, up to the next heading of the same or a higher level; an item whose
//! title is at such a level ends it too. It takes the level of its place, its other headings
//! with it, and no item changes: a place where an item would then stand under another heading
//! than before is left out. All of it is told from the [`Outline`], so that a form in the
//! browser needs no read of its own.

use super::*;

/// A place for a chapter, its headings by their line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChapterAt {
    /// Before this heading, at its level.
    Before { line: usize },
    /// After the whole chapter of this heading, at its level.
    After { line: usize },
    /// The last subchapter of this heading, one level below it.
    Under { line: usize },
    /// At the end of the document.
    End,
}

/// A chapter of a document, and what goes along when it moves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterOf {
    pub heading: Heading,
    /// The items in it, in order: id and name (key, else short id).
    pub items: Vec<(String, String)>,
    /// The headings of its subchapters, in order.
    pub chapters: Vec<String>,
    /// The items below it that stay behind.
    pub stays: Option<Stays>,
    /// It is the document's title, the only heading of level 1: renamed, not moved.
    pub title: bool,
}

/// Items that stand below a chapter's text and are not in it: the first one's title is at the
/// chapter's own level, or a higher one, which ends it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Stays {
    /// The first of them.
    pub item: String,
    /// The level of its title.
    pub level: usize,
    /// How many they are.
    pub items: usize,
}

/// Whether a heading of `level` is the document's title: the only one of level 1 of `all`.
pub fn is_title(level: usize, all: &[usize]) -> bool {
    level == 1 && all.iter().filter(|l| **l == 1).count() == 1
}

/// A place a chapter can go to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterPlace {
    pub at: ChapterAt,
    /// In words: `after Safety`, `under Tests (in Doors)`.
    pub text: String,
    /// The level the chapter has there.
    pub level: usize,
    /// Where it is now.
    pub here: bool,
}

/// The places a chapter can go to in a document, down the page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterPlaces {
    pub places: Vec<ChapterPlace>,
    /// How many are left out, since an item would stand under another heading there or a
    /// heading would be too deep.
    pub left_out: usize,
    /// Why, of the first of them.
    pub why: Option<String>,
}

impl ChapterPlaces {
    /// What to say below the list of places, if any is left out.
    pub fn left_out_words(&self) -> Option<String> {
        let why = self.why.as_ref()?;
        Some(match self.left_out {
            1 => format!("1 place is left out: {why}."),
            n => format!("{n} places are left out: {why}."),
        })
    }
}

/// The arguments of `edit_doc` that move a chapter to a place ([`Outline::chapter_args`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChapterArgs {
    pub file: String,
    #[serde(rename = "move")]
    pub heading: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub under: Option<String>,
    /// The other document, when it goes to one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// The hash of the chapter that was looked at ([`crate::api::chapter::ChapterLook`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
}

/// Where a chapter goes in the text: a [`ChapterAt`], or beside an item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Beside {
    At(ChapterAt),
    /// Before or after the item with this id, the chapter's level kept.
    Item {
        id: String,
        after: bool,
    },
}

/// What a move does to the document's structure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Landing {
    pub level: usize,
    /// The names of the items and headings below it that stand right under it from then on: only
    /// beside an item, anywhere else such a move is refused.
    pub takes: Vec<String>,
}

/// A heading or an item, in the order of the document.
#[derive(Clone, Copy)]
struct Entry<'a> {
    kind: Kind<'a>,
    /// Of an item, its title's.
    level: Option<usize>,
}

#[derive(Clone, Copy)]
enum Kind<'a> {
    Head(&'a Heading),
    Item { id: &'a str, name: &'a str },
}

impl Entry<'_> {
    fn line(&self) -> Option<usize> {
        match self.kind {
            Kind::Head(h) => Some(h.line),
            Kind::Item { .. } => None,
        }
    }
}

/// An item, or a heading, that would stand under another heading than before.
struct Torn<'a> {
    name: &'a str,
    level: Option<usize>,
    /// The heading it stands under now.
    under: Option<&'a Heading>,
    /// It is one of the chapter's own.
    own: bool,
}

/// Why a chapter cannot go to a place.
enum Refused<'a> {
    Torn(Torn<'a>),
    /// A heading would be at this level.
    TooDeep(usize),
}

/// The heading each of `all` stands under (`None`: none), as an address: the nearest above it
/// of a higher level than its own, or its title's, that no item's title in between ended.
fn parents<'a>(all: impl Iterator<Item = Entry<'a>>) -> Vec<Option<&'a Heading>> {
    let mut open: Vec<(&Heading, usize)> = Vec::new();
    let mut out = Vec::new();
    for e in all {
        if let Some(level) = e.level {
            while open.last().is_some_and(|(_, l)| *l >= level) {
                open.pop();
            }
        }
        out.push(open.last().map(|(h, _)| *h));
        if let Kind::Head(h) = e.kind {
            open.push((h, e.level.unwrap_or(h.level)));
        }
    }
    out
}

/// A heading or an item of a document, in its order, apart from the [`Outline`] it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Stand {
    /// Of an item its id.
    pub id: Option<String>,
    /// An item's name, a heading's text.
    pub name: String,
    /// What tells a heading from its equals ([`Heading::label`]).
    pub label: String,
    /// Of an item, its title's.
    pub level: Option<usize>,
    /// Of a heading.
    pub line: Option<usize>,
    /// The number of the heading it stands under.
    pub under: Option<usize>,
}

impl Outline {
    /// Its headings and items, each with the heading it stands under, by the rule of a
    /// chapter's move.
    pub(crate) fn stands(&self) -> Vec<Stand> {
        let all = self.entries();
        let under = parents(all.iter().copied());
        (all.iter().zip(under))
            .map(|(e, under)| {
                let (id, name, label) = match e.kind {
                    Kind::Head(h) => (None, h.text.clone(), h.label()),
                    Kind::Item { id, name } => (Some(id.to_string()), name.into(), name.into()),
                };
                Stand {
                    id,
                    name,
                    label,
                    level: e.level,
                    line: e.line(),
                    under: under.and_then(|h| all.iter().position(|e| e.line() == Some(h.line))),
                }
            })
            .collect()
    }
}

/// The index after the chapter of the heading `k` of `all`.
fn end_of(all: &[Entry], k: usize) -> usize {
    let own = all[k].level.unwrap_or(1);
    (k + 1..all.len())
        .find(|&n| all[n].level.is_some_and(|l| l <= own))
        .unwrap_or(all.len())
}

/// A chapter taken out of its document, and the document it goes to without it.
struct Taken<'a> {
    from: Vec<Entry<'a>>,
    span: Range<usize>,
    /// The entries of the document it goes to, the chapter left out.
    rest: Vec<Entry<'a>>,
    same_file: bool,
    /// The heading each entry stands under now: of `from`, and of another document.
    now: (Vec<Option<&'a Heading>>, Vec<Option<&'a Heading>>),
}

impl<'a> Taken<'a> {
    fn new(from: &'a Outline, line: usize, to: &'a Outline) -> Option<Taken<'a>> {
        let all = from.entries();
        let k = all.iter().position(|e| e.line() == Some(line))?;
        let span = k..end_of(&all, k);
        let same_file = from.file == to.file;
        let rest = match same_file {
            true => [&all[..span.start], &all[span.end..]].concat(),
            false => to.entries(),
        };
        let now = parents(all.iter().copied());
        let there = match same_file {
            true => Vec::new(),
            false => parents(rest.iter().copied()),
        };
        Some(Taken {
            from: all,
            span,
            rest,
            same_file,
            now: (now, there),
        })
    }

    fn block(&self) -> &[Entry<'a>] {
        &self.from[self.span.clone()]
    }

    fn level(&self) -> usize {
        self.from[self.span.start].level.unwrap_or(1)
    }

    fn head(&self, line: usize) -> Option<usize> {
        self.rest.iter().position(|e| e.line() == Some(line))
    }

    /// The index in `rest` and the level the chapter gets at `at`.
    fn spot(&self, at: &Beside, empty: bool) -> Option<(usize, usize)> {
        let level = |k: usize| self.rest[k].level.unwrap_or(1);
        Some(match at {
            Beside::At(ChapterAt::Before { line }) => {
                let k = self.head(*line)?;
                (k, level(k))
            }
            Beside::At(ChapterAt::After { line }) => {
                let k = self.head(*line)?;
                (end_of(&self.rest, k), level(k))
            }
            Beside::At(ChapterAt::Under { line }) => {
                let k = self.head(*line)?;
                (end_of(&self.rest, k), level(k) + 1)
            }
            Beside::At(ChapterAt::End) => {
                // The title of an empty document, never a second one of a document.
                let titled = self
                    .rest
                    .iter()
                    .any(|e| e.line().is_some() && e.level == Some(1));
                let level = match self.level() {
                    _ if empty => 1,
                    1 if titled => 2,
                    own => own,
                };
                (self.rest.len(), level)
            }
            Beside::Item { id: want, after } => {
                let is = |e: &Entry| matches!(e.kind, Kind::Item { id, .. } if id == want);
                let k = self.rest.iter().position(is)?;
                (k + usize::from(*after), self.level())
            }
        })
    }

    /// What would stand under another heading with the chapter at `at` of `rest`, at `level`:
    /// items, and headings that are not the chapter's own; refused when a heading would be deeper than 6.
    fn torn(&self, at: usize, level: usize) -> std::result::Result<Vec<Torn<'a>>, Refused<'a>> {
        let was = self.level();
        let shifted = |e: &Entry<'a>| match e.kind {
            Kind::Head(_) => Entry {
                kind: e.kind,
                level: e.level.map(|l| l + level - was.min(l)),
            },
            Kind::Item { .. } => *e,
        };
        let block: Vec<Entry> = self.block().iter().map(shifted).collect();
        let heads = block.iter().filter(|e| e.line().is_some());
        if let Some(deep) = heads.filter_map(|e| e.level).max().filter(|l| *l > 6) {
            return Err(Refused::TooDeep(deep));
        }
        let after: Vec<Entry> = [&self.rest[..at], &block, &self.rest[at..]].concat();
        let then = parents(after.iter().copied());
        let (own, before) = (block.len(), self.span.start);
        let mut torn = Vec::new();
        for (n, e) in after.iter().enumerate() {
            // Its number before the move.
            let inside = (at..at + own).contains(&n);
            let now = if inside {
                self.now.0[before + n - at]
            } else {
                let k = if n < at { n } else { n - own };
                match self.same_file {
                    true => self.now.0[if k < before { k } else { k + own }],
                    false => self.now.1[k],
                }
            };
            let same = match (now, then[n]) {
                (Some(a), Some(b)) => std::ptr::eq(a, b),
                (None, None) => true,
                _ => false,
            };
            let name = match e.kind {
                Kind::Item { name, .. } => name,
                Kind::Head(h) if !inside => h.text.as_str(),
                Kind::Head(_) => continue,
            };
            if !same {
                torn.push(Torn {
                    name,
                    level: e.level,
                    under: now,
                    own: inside,
                });
            }
        }
        Ok(torn)
    }
}

impl Refused<'_> {
    /// Why, in words that end no sentence.
    fn words(&self, heading: &str) -> String {
        match self {
            Refused::TooDeep(level) => {
                format!("a heading would be at level {level}, and Markdown has 6")
            }
            Refused::Torn(t) => {
                let title = match t.level {
                    Some(l) => format!("{}'s title (level {l})", t.name),
                    None => t.name.to_string(),
                };
                match (t.own, t.under) {
                    (false, _) => format!("{title} would then stand under {heading}"),
                    (true, Some(h)) if h.text != heading => {
                        format!("{title} would no longer stand under {}", h.text)
                    }
                    _ => format!("{title} would no longer stand under its heading"),
                }
            }
        }
    }
}

impl Heading {
    /// How an argument names it: its text, with its line where others read the same
    /// (`Tests:38`).
    pub fn named(&self) -> String {
        match &self.apart {
            Some(_) => format!("{}:{}", self.text, self.line),
            None => self.text.clone(),
        }
    }

    /// How an argument names it where an item could be meant too: its whole line, since a
    /// heading `K-1` alone would be the item of that name, with its line where others read the
    /// same (`## Tests:38`).
    pub fn written(&self) -> String {
        match &self.apart {
            Some(_) => format!("{}:{}", self.whole, self.line),
            None => self.whole.clone(),
        }
    }
}

impl Outline {
    fn entries(&self) -> Vec<Entry<'_>> {
        let mut out = Vec::new();
        for c in &self.chapters {
            if let Some(h) = &c.heading {
                out.push(Entry {
                    kind: Kind::Head(h),
                    level: Some(h.level),
                });
            }
            out.extend(c.parts.iter().filter_map(|p| match p {
                Part::Item { id, name, level } => Some(Entry {
                    kind: Kind::Item { id, name },
                    level: *level,
                }),
                Part::Text => None,
            }));
        }
        out
    }

    /// Whether it holds nothing: no heading, text or item.
    fn is_empty(&self) -> bool {
        (self.chapters.iter()).all(|c| c.heading.is_none() && c.parts.is_empty())
    }

    /// The chapter whose heading is on `line`, with what goes along when it moves.
    pub fn chapter(&self, line: usize) -> Option<ChapterOf> {
        let all = self.entries();
        let k = all.iter().position(|e| e.line() == Some(line))?;
        let Kind::Head(heading) = all[k].kind else {
            return None;
        };
        let end = end_of(&all, k);
        let levels: Vec<usize> = self.headings().map(|h| h.level).collect();
        let mut out = ChapterOf {
            heading: heading.clone(),
            items: Vec::new(),
            chapters: Vec::new(),
            stays: None,
            title: is_title(heading.level, &levels),
        };
        for e in &all[k + 1..end] {
            match e.kind {
                Kind::Head(h) => out.chapters.push(h.text.clone()),
                Kind::Item { id, name } => out.items.push((id.to_string(), name.to_string())),
            }
        }
        if let Some(Entry {
            kind: Kind::Item { name, .. },
            level: Some(level),
        }) = all.get(end)
        {
            let items = all[end..].iter().take_while(|e| e.line().is_none()).count();
            out.stays = Some(Stays {
                item: name.to_string(),
                level: *level,
                items,
            });
        }
        Some(out)
    }

    /// The places the chapter on `line` can go to in `to` (this document or another), down the
    /// page, at one spot the deeper first: before the first chapter under a heading, after each
    /// chapter, under a heading that has no subchapter; at the end of a document without
    /// headings. Of the level of a document's title only for a chapter of that level, or where
    /// the document has several.
    pub fn chapter_places(&self, line: usize, to: &Outline) -> ChapterPlaces {
        let Some(taken) = Taken::new(self, line, to) else {
            return ChapterPlaces::default();
        };
        if self.chapter(line).is_some_and(|c| c.title) {
            return ChapterPlaces::default();
        }
        to.places_for(&taken)
    }

    /// The places a new chapter, a heading with nothing below it yet, can go to in this
    /// document, as [`Outline::chapter_places`] gives them: one that would take an item from
    /// its heading is left out. In a document without headings it is the title, at the end.
    pub fn new_chapter_places(&self) -> ChapterPlaces {
        let level = if self.headings().next().is_some() {
            2
        } else {
            1
        };
        let heading = Heading {
            line: 0,
            level,
            text: "the new chapter".to_string(),
            whole: String::new(),
            apart: None,
        };
        let rest = self.entries();
        let now = parents(rest.iter().copied());
        self.places_for(&Taken {
            from: vec![Entry {
                kind: Kind::Head(&heading),
                level: Some(level),
            }],
            span: 0..1,
            rest,
            same_file: false,
            now: (vec![None], now),
        })
    }

    /// The places of this document `taken` can go to.
    fn places_for(&self, taken: &Taken) -> ChapterPlaces {
        let to = self;
        let mut out = ChapterPlaces::default();
        if to.source {
            return out;
        }
        let rest = &taken.rest;
        let heads: Vec<(usize, &Heading)> = (rest.iter().enumerate())
            .filter_map(|(k, e)| match e.kind {
                Kind::Head(h) => Some((k, h)),
                Kind::Item { .. } => None,
            })
            .collect();
        let titles = heads.iter().filter(|(_, h)| h.level == 1).count();
        let mut asked: Vec<(ChapterAt, String)> = Vec::new();
        for (n, &(k, h)) in heads.iter().enumerate() {
            let (line, label) = (h.line, h.label());
            if h.level > 1 || taken.level() == 1 || titles > 1 {
                // One of its level right above says the same place, `after` it.
                let above = heads[..n].iter().rev().find(|(_, a)| a.level <= h.level);
                let said = above.is_some_and(|&(j, a)| a.level == h.level && end_of(rest, j) == k);
                if !said {
                    asked.push((ChapterAt::Before { line }, format!("before {label}")));
                }
                asked.push((ChapterAt::After { line }, format!("after {label}")));
            }
            if (heads.get(n + 1)).is_none_or(|(_, b)| b.level <= h.level) {
                asked.push((ChapterAt::Under { line }, format!("under {label}")));
            }
        }
        if heads.is_empty() {
            let file = to.file.rsplit('/').next().unwrap_or(&to.file);
            asked.push((ChapterAt::End, format!("at the end of {file}")));
        }
        let heading = taken.block()[0];
        let Kind::Head(heading) = heading.kind else {
            return out;
        };
        let mut found: Vec<(usize, ChapterPlace)> = Vec::new();
        for (at, text) in asked {
            let Some((k, level)) = taken.spot(&Beside::At(at), to.is_empty()) else {
                continue;
            };
            let refused = match taken.torn(k, level) {
                Ok(torn) => torn.into_iter().next().map(Refused::Torn),
                Err(e) => Some(e),
            };
            if let Some(why) = refused {
                out.left_out += 1;
                out.why.get_or_insert_with(|| why.words(&heading.text));
                continue;
            }
            let here = taken.same_file && k == taken.span.start && level == taken.level();
            let place = ChapterPlace {
                at,
                text,
                level,
                here,
            };
            // In order as they come, the deeper first: a sort is 2 kB of the browser app.
            let after = |(n, p): &(usize, ChapterPlace)| *n > k || (*n == k && p.level < level);
            let i = found.iter().position(after).unwrap_or(found.len());
            found.insert(i, (k, place));
        }
        out.places = found.into_iter().map(|(_, p)| p).collect();
        out
    }

    /// The words of a place with its heading as an argument names it: `after Tests:5`.
    fn named(&self, p: &ChapterPlace) -> String {
        let (side, line) = match p.at {
            ChapterAt::Before { line } => ("before", line),
            ChapterAt::After { line } => ("after", line),
            ChapterAt::Under { line } => ("under", line),
            ChapterAt::End => return p.text.clone(),
        };
        match self.headings().find(|h| h.line == line) {
            Some(h) => format!("{side} {}", h.named()),
            None => p.text.clone(),
        }
    }

    /// The arguments of `edit_doc` that move the chapter on `line` to `at` in `to`.
    pub fn chapter_args(&self, line: usize, to: &Outline, at: &ChapterAt) -> Option<ChapterArgs> {
        let named = |o: &Outline, line: usize| {
            let h = o.headings().find(|h| h.line == line)?;
            Some(h.named())
        };
        let beside = |line: usize| Some(to.headings().find(|h| h.line == line)?.written());
        let mut args = ChapterArgs {
            file: self.file.clone(),
            heading: named(self, line)?,
            to: (self.file != to.file).then(|| to.file.clone()),
            ..ChapterArgs::default()
        };
        match at {
            ChapterAt::Before { line } => args.before = Some(beside(*line)?),
            ChapterAt::After { line } => args.after = Some(beside(*line)?),
            ChapterAt::Under { line } => args.under = Some(named(to, *line)?),
            ChapterAt::End => args.to = Some(to.file.clone()),
        }
        Some(args)
    }

    /// What moving the chapter on `line` to `at` in `to` does to both documents. Refused where
    /// an item would stand under another heading than before (beside an item, only one of the
    /// chapter's own), or a heading would be too deep, with a place that works.
    pub(crate) fn landing(&self, line: usize, to: &Outline, at: &Beside) -> Result<Landing> {
        let gone = || err!(Conflict, "the document changed meanwhile; look at it again");
        let taken = Taken::new(self, line, to).ok_or_else(gone)?;
        let (k, level) = taken.spot(at, to.is_empty()).ok_or_else(gone)?;
        let refused = match taken.torn(k, level) {
            Ok(torn) if matches!(at, Beside::Item { .. }) && torn.iter().all(|t| !t.own) => {
                return Ok(Landing {
                    level,
                    takes: torn.iter().map(|t| t.name.to_string()).collect(),
                });
            }
            Ok(torn) => torn.into_iter().next().map(Refused::Torn),
            Err(e) => Some(e),
        };
        let Some(why) = refused else {
            return Ok(Landing {
                level,
                takes: Vec::new(),
            });
        };
        let Kind::Head(heading) = taken.block()[0].kind else {
            return Err(gone());
        };
        let places = self.chapter_places(line, to).places;
        let other =
            (places.iter().filter(|p| !p.here)).min_by_key(|p| (p.level != taken.level(), p.level));
        let instead = match other {
            Some(p) => format!(
                "choose a place at level {}, such as {}",
                p.level,
                to.named(p)
            ),
            None => format!("no place in {} works for it", to.file),
        };
        bail!(
            NotAllowed,
            "at level {level}, {}: {instead}",
            why.words(&heading.text)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "11111111-1111-4111-8111-111111111111";
    const B: &str = "22222222-2222-4222-8222-222222222222";

    fn outline(file: &str, text: &str) -> Outline {
        let yaml =
            "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n";
        let root = Path::new("/p");
        let m = Model::from_str(yaml, root, &root.join("tyr-model.yaml")).unwrap();
        outline_of(
            &m,
            &Doc::from_text(&m, &root.join(file), text.into()).unwrap(),
        )
    }

    fn item(id: &str, key: &str, level: usize) -> String {
        let hashes = "#".repeat(level);
        format!(
            "<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\">\n\n{hashes} Title\n\n</tyr-item>\n\n"
        )
    }

    fn words(p: &ChapterPlaces) -> Vec<String> {
        let one = |p: &ChapterPlace| {
            let here = if p.here { ", here" } else { "" };
            format!("{} ({}{here})", p.text, p.level)
        };
        p.places.iter().map(one).collect()
    }

    /// <tyr-item id="d2a7f1c8-52b1-4a77-a6c9-3a0d5a1f6b27" type="unittest">
    /// The places a chapter can go to are named down the page with the level it takes there,
    /// the deeper first at one spot, its own marked; each keeps every item under the heading it
    /// stands under, and those left out are counted with the reason. The document's title has
    /// none, a document without headings one, at its end.
    /// <tyr-link type="verifies" target="0687785f-457d-44b1-93ad-8169130325dd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_places_of_a_chapter() {
        let text = format!(
            "# Kettle\n\n## Heating\n\n{}## Safety\n\n### Lid\n\n### Empty\n\n## Notes\n",
            item(A, "K-1", 3)
        );
        let o = outline("kettle.md", &text);
        let line = |t: &str| o.heading(t, None).unwrap().line;
        let of = |t: &str| o.chapter_places(line(t), &o);
        let heating = of("Heating");
        assert_eq!(
            words(&heating),
            [
                "before Safety (2, here)",
                "after Safety (2)",
                "after Notes (2)"
            ]
        );
        assert_eq!(
            heating.left_out_words().unwrap(),
            "6 places are left out: K-1's title (level 3) would no longer stand under its heading."
        );
        // Below Heating's item, a chapter of level 3 is as good as one of level 2.
        assert_eq!(
            words(&of("Lid")),
            [
                "before Heating (2)",
                "under Heating (3)",
                "after Heating (2)",
                "before Empty (3, here)",
                "under Empty (4)",
                "after Empty (3)",
                "after Safety (2)",
                "under Notes (3)",
                "after Notes (2)",
            ]
        );
        assert!(of("Kettle").places.is_empty() && o.chapter(1).unwrap().title);
        let c = o.chapter(line("Safety")).unwrap();
        assert_eq!(
            (c.chapters, c.items.len(), c.title),
            (vec!["Lid".into(), "Empty".into()], 0, false)
        );
        // Front matter alone is no text: the chapter is the title there.
        let empty = outline("e.md", "---\nowner: x\n---\n");
        assert_eq!(
            words(&o.chapter_places(line("Safety"), &empty)),
            ["at the end of e.md (1)"]
        );
        let none = outline("notes.md", "Only text.\n");
        assert_eq!(
            words(&o.chapter_places(line("Safety"), &none)),
            ["at the end of notes.md (2)"]
        );
        let args = |at| o.chapter_args(line("Lid"), &o, &at).unwrap();
        let under = args(ChapterAt::Under {
            line: line("Notes"),
        });
        assert_eq!(under.under.as_deref(), Some("Notes"));
        assert_eq!((under.heading.as_str(), under.to), ("Lid", None));
        // Beside a heading by its whole line: its text may be the name of an item.
        let line = line("Notes");
        assert_eq!(
            args(ChapterAt::After { line }).after,
            Some(o.headings().find(|h| h.line == line).unwrap().whole.clone())
        );
    }

    /// <tyr-item id="2fde773a-5ebd-4db4-b196-e88d6c3020e1" type="unittest">
    /// A new chapter can go beside every chapter and under one without subchapters, at the
    /// level of the place, but not where it would take an item from its heading; beside the
    /// title only where the document has several. It is the title of a document without
    /// headings.
    /// <tyr-link type="verifies" target="0687785f-457d-44b1-93ad-8169130325dd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_of_a_new_chapter() {
        let text = format!(
            "# Kettle\n\n## Heating\n\n{}{}### Lid\n\n## Empty\n",
            item(A, "K-1", 3),
            item(B, "K-2", 4)
        );
        let found = outline("kettle.md", &text).new_chapter_places();
        assert_eq!(
            words(&found),
            [
                "before Heating (2)",
                "before Lid (3)",
                "under Lid (4)",
                "after Lid (3)",
                "after Heating (2)",
                "under Empty (3)",
                "after Empty (2)"
            ]
        );
        assert_eq!(found.left_out, 0);
        // An item whose title ends a chapter stays under the heading it has.
        let text = format!("# Kettle\n\n## Heating\n\n{}", item(A, "K-1", 2));
        let found = outline("kettle.md", &text).new_chapter_places();
        assert_eq!(
            words(&found),
            [
                "before Heating (2)",
                "under Heating (3)",
                "after Heating (2)"
            ]
        );
        let deep = "# A\n\n## B\n\n### C\n\n#### D\n\n##### E\n\n###### F\n";
        let found = outline("deep.md", deep).new_chapter_places();
        assert!(!words(&found).iter().any(|w| w == "under F (7)"));
        assert_eq!(
            found.left_out_words().as_deref(),
            Some("1 place is left out: a heading would be at level 7, and Markdown has 6.")
        );
        let two = outline("two.md", "# A\n\n# B\n").new_chapter_places();
        assert_eq!(
            words(&two),
            [
                "before A (1)",
                "under A (2)",
                "after A (1)",
                "under B (2)",
                "after B (1)"
            ]
        );
        for text in ["", "Only text.\n", "---\nowner: x\n---\n"] {
            let all = outline("e.md", text).new_chapter_places();
            assert_eq!(words(&all), ["at the end of e.md (1)"], "{text}");
        }
    }

    /// <tyr-item id="5e3a4b9d-1c60-4b0f-9b43-8e2f7d5c6a18" type="unittest">
    /// A move that would put an item under another heading is refused with its name, the
    /// level and a place that works; beside an item, those below that then stand under the
    /// chapter are named instead. An item whose title ends the chapter stays behind, and a
    /// heading deeper than Markdown's six is refused.
    /// <tyr-link type="verifies" target="0687785f-457d-44b1-93ad-8169130325dd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_place_that_would_take_an_item() {
        let text = format!(
            "# Kettle\n\n## Heating\n\n{}## Safety\n\nS.\n\n### Lid\n\n{}## Deep\n\n### D3\n\n#### D4\n\n##### D5\n\n###### D6\n",
            item(A, "K-1", 3),
            item(B, "K-2", 3)
        );
        let o = outline("kettle.md", &text);
        let line = |t: &str| o.heading(t, None).unwrap().line;
        let to = |t: &str, at| o.landing(line(t), &o, &Beside::At(at)).unwrap_err().message;
        assert_eq!(
            to(
                "Heating",
                ChapterAt::Under {
                    line: line("Safety")
                }
            ),
            "at level 3, K-1's title (level 3) would no longer stand under its heading: choose a \
             place at level 2, such as after Safety"
        );
        assert!(
            to(
                "Deep",
                ChapterAt::Under {
                    line: line("Safety")
                }
            )
            .starts_with("at level 3, a heading would be at level 7, and Markdown has 6: ")
        );
        let id = |s: &str| Beside::Item {
            id: s.into(),
            after: false,
        };
        let l = o.landing(line("Safety"), &o, &id(A)).unwrap();
        assert_eq!((l.level, l.takes), (2, vec!["K-1".to_string()]));
        // A heading that goes under it is named too, not what is under that.
        let l = o.landing(
            line("Deep"),
            &o,
            &Beside::Item {
                id: A.into(),
                after: true,
            },
        );
        assert!(l.unwrap().takes.is_empty());
        let e = outline(
            "t.md",
            &format!(
                "# T\n\n## A\n\n## B\n\n{}### S\n\n{}",
                item(A, "K-1", 3),
                item(B, "K-2", 4)
            ),
        );
        let l = e
            .landing(
                3,
                &e,
                &Beside::Item {
                    id: A.into(),
                    after: true,
                },
            )
            .unwrap();
        assert_eq!(l.takes, ["S"]);
        let stays = o.chapter(line("Lid")).unwrap().stays.unwrap();
        assert_eq!(
            (stays.item.as_str(), stays.level, stays.items),
            ("K-2", 3, 1)
        );
        assert_eq!(o.chapter(line("Safety")).unwrap().items[0].1, "K-2");
    }
}
