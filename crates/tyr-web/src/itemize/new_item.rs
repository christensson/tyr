//! New item under a heading of the document shown, or at its end (ADR 0051): the buttons
//! beside the headings, which places the form offers and how they follow a change on disk.
//! The places and their words are tyr-core's (`places`, [`Outline`]); the form is
//! [`super::form_body`]'s.

use super::*;
use crate::latest::{Latest, Question};
use serde::{Deserialize, Serialize};
use tyr_core::api::ItemSummary;
use tyr_core::api::create::like::look::LikeLook;
pub(crate) use tyr_core::api::place::At as Spot;
use tyr_core::api::place::{Heading, Outline, Part as Held, is_title, told_apart};
use tyr_core::api::wire::{DownstreamArgs, FilesArgs, ForNew, PlacesArgs, Way};

/// A heading of the document drawn, of any level.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DrawnHead {
    /// The part of the document it is in, and the block of it.
    pub part: usize,
    pub block: usize,
    pub line: usize,
    pub text: String,
    /// With what tells it from its equals: `Tests (in Limits)`.
    pub label: String,
    /// It is the document's title.
    pub title: bool,
    /// No item stands in its own text.
    empty: bool,
}

/// The headings of a Markdown document's `parts`, as `doc` gives them.
pub(crate) fn drawn_heads(parts: &[Value]) -> Vec<DrawnHead> {
    let mut out: Vec<DrawnHead> = Vec::new();
    let mut levels = Vec::new();
    for (k, p) in parts.iter().enumerate() {
        if p.get("item").is_some()
            && p["listed"] != true
            && let Some(h) = out.last_mut()
        {
            h.empty = false;
        }
        let Some(t) = p["text"].as_str().filter(|_| p["listed"] != true) else {
            continue;
        };
        let first = p["line"].as_u64().unwrap_or(1) as usize;
        let blocks = choosable(t);
        for (at, level, text) in tyr_core::markdown::headings(t) {
            let Some(block) = blocks.iter().position(|b| b.lines.start == at) else {
                continue;
            };
            levels.push(level);
            out.push(DrawnHead {
                part: k,
                block,
                line: first + at,
                label: text.clone(),
                text,
                title: false,
                empty: true,
            });
        }
    }
    let all: Vec<(usize, &str, usize)> = (levels.iter().zip(&out))
        .map(|(l, h)| (*l, h.text.as_str(), h.line))
        .collect();
    let apart = told_apart(&all);
    for (h, level) in out.iter_mut().zip(&levels) {
        h.title = is_title(*level, &levels);
    }
    for (h, a) in out.iter_mut().zip(apart) {
        if let Some(a) = a {
            h.label = format!("{} ({a})", h.text);
        }
    }
    out
}

/// Where the form stands in the document: below a part, or below a block within one.
pub(crate) type Stand = (usize, Option<usize>);

/// Where the form for a new item under the heading on `line` stands: where the item will
/// be, before the next heading; else (`None`: at the end) below the last of `parts`.
pub(super) fn stand(heads: &[DrawnHead], line: Option<usize>, parts: usize) -> Stand {
    let next = line
        .and_then(|l| heads.iter().position(|h| h.line == l))
        .and_then(|n| heads.get(n + 1));
    match next {
        Some(h) if h.block > 0 => (h.part, Some(h.block - 1)),
        Some(h) => (h.part.saturating_sub(1), None),
        None => (parts.saturating_sub(1), None),
    }
}

/// The button after a heading. Always shown where no item stands under it: there it
/// answers how to add the first.
pub(super) fn button(h: &DrawnHead) -> String {
    let name = escape(&format!("New item under {}", h.label));
    format!(
        "<button type=\"button\" class=\"sm ghost new-item{}\" data-line=\"{}\" aria-label=\"{name}\" title=\"New item under this heading (tyr create --under)\"><svg class=\"i\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"2\" stroke-linecap=\"round\" stroke-linejoin=\"round\" aria-hidden=\"true\">{}</svg>New item</button>",
        if h.empty { " always" } else { "" },
        h.line,
        Icon::Plus.body()
    )
}

/// What a new item is asked for by.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) enum Ask {
    /// Under this heading of the document.
    Under(Heading),
    /// At the document's end.
    End,
    /// After the item `id`.
    After { id: String, name: String },
    /// Downstream of the item `id`, with a link of type `link`, at a file's end.
    Down {
        id: String,
        name: String,
        link: String,
        /// The hash of the item then; none in a draft of an earlier tyr.
        #[serde(default)]
        read: String,
    },
    /// In a document to be named, one that is there or a new one, at its end.
    File,
}

/// A file as places for an item.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Places {
    pub file: String,
    /// Its headings, or a source file's code; `None` while it is being read.
    pub outline: Option<Outline>,
    /// Not there yet: the item makes it.
    pub fresh: bool,
    /// Why the server does not read it, such as a link to a file outside the project.
    #[serde(default)]
    pub refused: Option<String>,
    /// The type of the new item it was read for, which its start depends on; empty: any.
    #[serde(default)]
    pub ty: String,
}

impl Places {
    /// Where a new item starts in it, as the server said.
    fn start(&self) -> Option<&Spot> {
        self.outline.as_ref()?.start.as_ref()
    }
}

/// A new item asked for: the places of its file as last read, and the one chosen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct New {
    pub ask: Ask,
    pub file: Places,
    /// What it was asked for by is gone from the file: its name.
    pub gone: Option<String>,
    /// `None` until chosen again, once the one chosen is gone.
    pub at: Option<Spot>,
    /// Downstream: what it may be, the likeliest first, as the server said when the form was
    /// opened. Kept while it is open, so that no choice moves away under the pointer.
    #[serde(default)]
    pub ways: Vec<Way>,
    /// The item it is filled in from, as last read.
    #[serde(default)]
    pub like: Option<LikeLook>,
}

impl New {
    pub fn open(file: Places, ask: Ask) -> New {
        let start = || file.start().cloned();
        let at = Some(match &ask {
            Ask::Under(h) => under_line(h.line, false),
            Ask::After { id, .. } => start().unwrap_or_else(|| Spot::After(id.clone())),
            Ask::Down { .. } | Ask::File => start().unwrap_or(Spot::End),
            Ask::End => Spot::End,
        });
        New {
            ask,
            file,
            gone: None,
            at,
            ways: Vec::new(),
            like: None,
        }
    }

    /// The types it may have downstream, each with its link: `may`, the model's, in the order
    /// the form was opened with, those the model got since last.
    pub fn in_order(&self, mut may: Vec<(String, String)>) -> Vec<(String, String)> {
        let place = |(t, l): &(String, String)| {
            let is = |w: &Way| w.item_type == *t && w.link == *l && !w.down;
            self.ways.iter().position(is).unwrap_or(usize::MAX)
        };
        crate::sort::by_key(&mut may, place);
        may
    }

    /// The file an item of type `t` downstream most likely goes in, empty when no file holds
    /// one.
    pub fn down_file(&self, t: &str) -> String {
        let way = self.ways.iter().find(|w| w.item_type == t);
        way.and_then(|w| w.file.clone()).unwrap_or_default()
    }

    /// The form's title.
    pub fn title(&self) -> String {
        if let Some(l) = &self.like {
            return format!("New item like {}", l.item.name());
        }
        match &self.ask {
            Ask::Under(h) => format!("New item under {}", h.label()),
            Ask::End => "New item".to_string(),
            // Where it goes there is a choice of its own.
            Ask::After { .. } if self.in_source() => format!("New item in {}", self.file_name()),
            Ask::After { name, .. } => format!("New item after {name}"),
            Ask::Down { name, .. } => format!("New item downstream of {name}"),
            Ask::File => "New item in a document".to_string(),
        }
    }

    /// Whether its file is a source file, as read.
    pub fn in_source(&self) -> bool {
        (self.file.outline.as_ref()).is_some_and(|o| o.source)
    }

    fn file_name(&self) -> &str {
        self.file.file.rsplit('/').next().unwrap_or_default()
    }

    /// Whether the form asks for the file.
    pub fn asks_file(&self) -> bool {
        matches!(self.ask, Ask::Down { .. } | Ask::File)
    }

    /// Whether the item makes a document, which is asked for its title.
    pub fn makes_document(&self) -> bool {
        self.asks_file() && self.file.fresh && is_markdown(&self.file.file)
    }

    /// Whether it is not known yet if the file asked for is there.
    pub fn reading(&self) -> bool {
        let f = &self.file;
        self.asks_file() && !f.fresh && f.outline.is_none() && f.refused.is_none()
    }

    /// The id of the item it was asked for from.
    pub fn from(&self) -> Option<&str> {
        match &self.ask {
            Ask::After { id, .. } | Ask::Down { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The end of the file, in the core's words where it can say them.
    fn end(&self) -> (Spot, String) {
        let known = (self.file.outline.as_ref()).and_then(|o| o.place(&Spot::End));
        let name = self.file_name();
        let words = match known {
            Some(p) => p.text,
            None if self.file.fresh => format!("in {name}, a new file"),
            None => format!("at the end of {name}"),
        };
        (Spot::End, words)
    }

    /// The places offered, with their words: under the heading, first under it above its
    /// text, before its first item; after the item, before it, and under the heading around
    /// it; every place of a source file; the file's end where no other was asked for; under
    /// every heading once what was asked for is gone.
    pub fn offered(&self) -> Vec<(Spot, String)> {
        let outline = self.file.outline.as_ref();
        match (&self.ask, outline) {
            (Ask::After { .. } | Ask::Down { .. } | Ask::File, Some(o)) if o.source => {
                let all = o.places_down().into_iter();
                all.map(|(at, p)| (at, p.text)).collect()
            }
            (_, Some(o)) if self.gone.is_some() => {
                // The last of them is the file's end.
                let under: Vec<_> = (o.places().into_iter())
                    .filter(|(at, _)| matches!(at, Spot::Under { first: false, .. }))
                    .map(|(at, p)| (at, p.text))
                    .collect();
                match under.is_empty() {
                    true => vec![self.end()],
                    false => under,
                }
            }
            _ if self.gone.is_some() => vec![self.end()],
            (Ask::Under(h), Some(o)) => {
                let mut before = false;
                (o.places().into_iter())
                    .filter(|(at, p)| match at {
                        Spot::Under { line, .. } => *line == h.line,
                        Spot::Before(_) => {
                            p.line == Some(h.line) && !std::mem::replace(&mut before, true)
                        }
                        _ => false,
                    })
                    .map(|(at, p)| (at, p.text))
                    .collect()
            }
            (Ask::After { id, name }, None) => {
                vec![(Spot::After(id.clone()), format!("after {name}"))]
            }
            (Ask::After { id, name }, Some(o)) => {
                let beside = [Spot::After(id.clone()), Spot::Before(id.clone())];
                let beside: Vec<(Spot, String)> = (beside.into_iter())
                    .filter_map(|at| o.place(&at).map(|p| (at, p.text)))
                    .collect();
                let line = o.place(&Spot::After(id.clone())).and_then(|p| p.line);
                // Under its heading, unless that is right after the item.
                let around = (o.places().into_iter())
                    .filter(|(at, p)| match at {
                        Spot::Under { line: l, .. } => {
                            Some(*l) == line && p.after.as_ref() != Some(name)
                        }
                        Spot::End => p.after.as_ref() != Some(name),
                        _ => false,
                    })
                    .map(|(at, p)| (at, p.text));
                beside.into_iter().chain(around).collect()
            }
            _ => vec![self.end()],
        }
    }

    /// The words of the places offered, and which of them is the one chosen: of two that read
    /// the same but for their line, the other is chosen once they change places.
    pub fn shown(&self) -> (Vec<String>, Option<usize>) {
        let all = self.offered();
        let chosen = (self.at.as_ref()).and_then(|at| all.iter().position(|(a, _)| a == at));
        (all.into_iter().map(|(_, w)| w).collect(), chosen)
    }

    /// The same request in the file as it is `now`: under the same heading wherever it
    /// went, beside the item (`there`: its name now, where the project still has it), at the
    /// place chosen while that is offered (another file, or another type while the place is
    /// the one it started at: where it starts there); no place once the heading or the item
    /// is gone.
    /// While the document itself is missing nothing changes: its headings are what tells
    /// the place when it is back (**Create** is refused meanwhile).
    pub fn follow(&self, now: Places, there: Option<&str>) -> New {
        let same_file = now.file == self.file.file;
        let placed = matches!(self.ask, Ask::Under(_) | Ask::After { .. });
        if placed && same_file && self.file.outline.is_some() && now.outline.is_none() {
            return self.clone();
        }
        let (ask, gone) = match (&self.ask, &self.file.outline, &now.outline) {
            (Ask::Under(h), Some(was), Some(is)) => match same_heading(was, h, is) {
                Some(h) => (Ask::Under(h), None),
                None => (Ask::End, Some(format!("The heading {}", h.label()))),
            },
            (Ask::After { id, name }, _, o) => {
                let has = (o.as_ref()).map_or(there.is_some(), |o| {
                    o.place(&Spot::After(id.clone())).is_some()
                });
                let name = there.unwrap_or(name).to_string();
                let gone = (!has).then(|| name.clone());
                (
                    Ask::After {
                        id: id.clone(),
                        name,
                    },
                    gone,
                )
            }
            (Ask::Down { .. }, ..) => {
                let mut ask = self.ask.clone();
                if let (Ask::Down { name, .. }, Some(there)) = (&mut ask, there) {
                    *name = there.to_string();
                }
                (ask, None)
            }
            (ask, ..) => (ask.clone(), self.gone.clone()),
        };
        let started = self.at.as_ref() == self.file.start().or(Some(&Spot::End));
        let other_type = now.ty != self.file.ty && started;
        let anew = self.at.is_some() && (self.file.outline.is_none() || other_type);
        let mut new = New {
            gone,
            ways: self.ways.clone(),
            like: self.like.clone(),
            ..New::open(now, ask)
        };
        let first = new.at.take();
        new.at = match (&self.at, &new.ask) {
            _ if anew && new.asks_file() => first.clone(),
            (Some(Spot::Under { first, .. }), Ask::Under(h)) => Some(under_line(h.line, *first)),
            (Some(Spot::Under { line, first }), _) if same_file => {
                let h = (self.file.outline.as_ref())
                    .and_then(|o| Some((o, o.headings().find(|h| h.line == *line)?)));
                let h = h.zip(new.file.outline.as_ref());
                h.and_then(|((was, h), is)| same_heading(was, h, is))
                    .map(|h| under_line(h.line, *first))
            }
            (Some(Spot::Line(l)), _) if same_file => same_code(&self.file, *l, &new.file),
            (at, _) => at.clone(),
        };
        let offered = new.offered();
        if !offered.iter().any(|(at, _)| Some(at) == new.at.as_ref()) {
            // What is above the heading's text, or the item it went before, is gone. Above
            // code that is gone, or once refused, the user says where.
            let asked = matches!(self.at, None | Some(Spot::Line(_)));
            // Not where the file is another one, only read now.
            let read = self.file.outline.is_some();
            let asked = asked && same_file && read && self.gone.is_none();
            new.at = first.filter(|_| new.gone.is_none() && !asked);
        }
        new
    }

    /// The ids of the document's items, nearest first (above, then below), and whether the
    /// first is above.
    pub fn near(&self) -> (Vec<String>, bool) {
        let from = self.from();
        let Some(o) = &self.file.outline else {
            return match &self.ask {
                Ask::After { id, .. } => (vec![id.clone()], true),
                _ => (Vec::new(), false),
            };
        };
        let line = self.line();
        let (mut above, mut below) = (Vec::new(), Vec::new());
        let mut passed = false;
        for c in &o.chapters {
            passed |= line.is_some_and(|l| c.heading.as_ref().is_some_and(|h| h.line > l));
            for p in &c.parts {
                let Held::Item { id, .. } = p else { continue };
                if passed { &mut below } else { &mut above }.push(id.clone());
                passed |= from == Some(id);
            }
        }
        above.reverse();
        let first = !above.is_empty();
        above.extend(below);
        (above, first)
    }

    /// As it is kept in a draft: its headings find the place again; the items under them do
    /// not matter, and would be written at every key.
    fn to_keep(&self) -> New {
        let mut new = self.clone();
        for c in new.file.outline.iter_mut().flat_map(|o| &mut o.chapters) {
            c.parts.clear();
        }
        new
    }

    /// Whether `other` is asked for at the same place: a draft of it is gone on with.
    fn same(&self, other: &New) -> bool {
        let file = self.file.file == other.file.file;
        if self.like.is_some() != other.like.is_some() {
            return false;
        }
        match (&self.ask, &other.ask) {
            (Ask::Under(a), Ask::Under(b)) => file && a.label() == b.label(),
            (Ask::End, Ask::End) => file,
            (Ask::File, Ask::File) => true,
            (Ask::After { id: a, .. }, Ask::After { id: b, .. })
            | (Ask::Down { id: a, .. }, Ask::Down { id: b, .. }) => a == b,
            _ => false,
        }
    }

    /// The new item, of type `ty`, as the server is asked where it starts.
    pub fn wanted(&self, ty: &str) -> Option<ForNew> {
        let mut new = ForNew::default();
        match &self.ask {
            Ask::After { id, .. } => new.after = Some(id.clone()),
            Ask::Down { id, .. } => new.down = Some(id.clone()),
            Ask::File => {}
            Ask::Under(_) | Ask::End => return None,
        }
        // After an item it starts by that one alone.
        if self.asks_file() {
            new.item_type = ty.to_string();
        }
        Some(new)
    }

    /// `file` in place of its own, not read yet.
    pub fn go_to(&mut self, file: Places) {
        self.file = file;
        self.at = Some(Spot::End);
    }

    /// The heading's line.
    pub fn line(&self) -> Option<usize> {
        match &self.ask {
            Ask::Under(h) => Some(h.line),
            _ => None,
        }
    }

    /// `create`'s arguments for the place chosen. The line only where the heading's text
    /// is there twice: without it a heading moved by a change just now is still found.
    pub fn args(&self) -> Value {
        let mut a = json!({});
        match &self.at {
            None => return a,
            Some(Spot::After(id)) => a["after"] = json!(id),
            Some(Spot::Before(id)) => a["before"] = json!(id),
            Some(at) => {
                a["file"] = json!(self.file.file);
                if let Some(o) = &self.file.outline {
                    under_args(o, at, &mut a);
                    // Above code: refused when the file changed and other code stands there.
                    if let Some(code) = o.code_at(at) {
                        a["expected"] = json!(code);
                    }
                }
            }
        }
        a
    }
}

/// The arguments of `create` and `move` for a place under a heading of `o`, put into `a`:
/// its line only where its text is there twice; or the line of the code it is above.
pub(crate) fn under_args(o: &Outline, at: &Spot, a: &mut Value) {
    let Some(p) = o.args(at) else { return };
    let Some(under) = p.under else {
        // Above code.
        if p.line.is_some() {
            a["line"] = json!(p.line);
        }
        return;
    };
    a["under"] = json!(under);
    if p.first {
        a["first"] = json!(true);
    }
    let twice = |h: &Heading| Some(h.line) == p.line && h.apart.is_some();
    if o.headings().any(twice) {
        a["line"] = json!(p.line);
    }
}

pub(crate) fn under_line(line: usize, first: bool) -> Spot {
    Spot::Under { line, first }
}

/// The code of `was` on `line` as a place of `now`, the same file read again.
pub(crate) fn same_code(was: &Places, line: usize, now: &Places) -> Option<Spot> {
    let (was, now) = (was.outline.as_ref()?, now.outline.as_ref()?);
    now.same_code(was, line).map(Spot::Line)
}

/// The words of places, the title of the item each names behind them: a test's name is an
/// id, which says nothing.
pub(crate) fn titled(words: &[String]) -> Vec<String> {
    (store().index).with_untracked(|i| {
        let title = |name: &str| i.find(name)?.title.clone();
        words.iter().map(|w| with_title(w, title)).collect()
    })
}

/// `words` of a place with the `title` of the item they end with: `after SW-1 · Too hot`.
fn with_title(words: &str, title: impl Fn(&str) -> Option<String>) -> String {
    let mut last = words.rsplit(' ');
    let (name, before) = (last.next().unwrap_or_default(), last.next());
    let named = matches!(before, Some("after" | "before"));
    match title(name).filter(|t| named && !t.is_empty()) {
        Some(t) if t.chars().count() > 60 => {
            format!("{words} · {}…", t.chars().take(59).collect::<String>())
        }
        Some(t) => format!("{words} · {t}"),
        None => words.to_string(),
    }
}

/// The heading `h` of `was` in `now`: the one with its text, of several the one under the
/// same heading, else the one with as many before it; `None` when that cannot be said.
pub(crate) fn same_heading(was: &Outline, h: &Heading, now: &Outline) -> Option<Heading> {
    let equal = |o: &Outline| -> Vec<Heading> {
        (o.headings().filter(|x| x.text == h.text))
            .cloned()
            .collect()
    };
    let (old, new) = (equal(was), equal(now));
    if let [one] = new.as_slice()
        && old.len() == 1
    {
        return Some(one.clone());
    }
    // Not told apart by its line, which moves.
    let by_line = format!("line {}", h.line);
    if let Some(apart) = h.apart.as_ref().filter(|a| !a.ends_with(&by_line))
        && let Some(x) = new.iter().find(|x| x.apart.as_ref() == Some(apart))
    {
        return Some(x.clone());
    }
    // It was the only one: of those there now, the one still under the same heading.
    let around = |o: &Outline, h: &Heading| {
        let up = |x: &&Heading| x.line < h.line && x.level < h.level;
        o.headings().filter(up).last().map(|x| x.text.clone())
    };
    let mut there = (new.iter()).filter(|x| around(now, x) == around(was, h));
    if old.len() == 1
        && let (Some(x), None) = (there.next(), there.next())
    {
        return Some(x.clone());
    }
    let nth = old.iter().position(|x| x.line == h.line)?;
    new.get(nth).filter(|_| new.len() == old.len()).cloned()
}

/// The command `create`'s arguments `a` for one item stand for, a long text shortened to its
/// first line; `name` gives an item's name for its id.
pub(super) fn command(a: &Value, name: &dyn Fn(&str) -> String) -> String {
    let s = |k: &str| a[k].as_str().map(str::to_string);
    let like = s("like").map(|id| format!("--like {}", shell_word(&name(&id))));
    let mut cmd = format!("tyr create {}", s("type").or(like).unwrap_or_default());
    let mut add = |flag: &str, v: &str| {
        cmd.push_str(&format!(" {flag}{}", shell_word(v)));
    };
    if let Some(f) = s("file") {
        add("", &f);
    }
    if let Some(h) = s("under") {
        add("--under ", &h);
    }
    if a["first"] == true {
        add("", "--first");
    }
    if let Some(p) = s("prose") {
        add("--prose ", &first_line(&p));
    }
    if let Some(l) = a["line"].as_u64() {
        add("--line ", &l.to_string());
    }
    for (k, flag) in [("before", "--before "), ("after", "--after ")] {
        if let Some(id) = s(k) {
            add(flag, &name(&id));
        }
    }
    if let Some(t) = s("doc_title") {
        add("--doc-title ", &t);
    }
    if let Some(t) = s("title") {
        add("--title ", &t);
    }
    if let Some(t) = s("text") {
        add("--text ", &first_line(&t));
    }
    let list = |k: &str| -> Vec<String> {
        (a[k].as_array().into_iter().flatten())
            .filter_map(|x| x.as_str().map(str::to_string))
            .collect()
    };
    for x in list("fields") {
        add("-f ", &first_line(&x));
    }
    for x in list("link") {
        let named = x.split_once('=').map(|(l, id)| format!("{l}={}", name(id)));
        add("-l ", &named.unwrap_or(x));
    }
    cmd
}

/// The one heading chosen, when `blocks` of a part are nothing else: its line in the file.
pub(super) fn heading_alone(part_line: u64, blocks: &[Block]) -> Option<usize> {
    match blocks {
        [b] if matches!(b.kind, BlockKind::Heading(_)) => Some(part_line as usize + b.lines.start),
        _ => None,
    }
}

/// Whether a form with typed answers is open: it says so and is shown again, so that another
/// one does not take its place. An untouched one is closed.
pub fn in_the_way() -> bool {
    if crate::chapters::in_the_way() {
        return true;
    }
    if !opened_now() {
        return false;
    }
    if !typed() {
        let_go();
        return false;
    }
    let said = "This form is still open with what you typed: finish it or cancel it first";
    st().said.set(said.to_string());
    reveal();
    true
}

/// Show the open form again, where it stands: in its document, or in Browse on its item.
pub fn reveal() {
    let (s, state) = (store(), st());
    let mut r = s.route.get_untracked();
    r.project = state.home.get_untracked();
    match state.page.get_untracked() {
        Some(item) => {
            s.panes.drawer.set(None);
            s.go(crate::edit::editor_route(&r, &item, false).unwrap_or(r));
        }
        None => {
            r.persp = crate::state::Persp::Document;
            let file = match state.aside.get_untracked() {
                Some((c, _)) => c.file,
                None if state.new.with_untracked(Option::is_some) => state.host.get_untracked(),
                None => DRAWN.with(|d| d.borrow().file.clone()),
            };
            r.file = Some(file).filter(|f| !f.is_empty());
            (r.q, r.sort) = (None, None);
            s.go(r);
        }
    }
    show_form(false);
}

thread_local! {
    /// The files read for a form to open, of a new item or of a chapter: the one asked for
    /// last opens.
    pub(crate) static OPENS: Latest = Latest::default();
}

/// Open the form for a new item under the heading on `line` of the document shown (`None`:
/// at its end), once its places are read.
pub fn open_new(line: Option<usize>) {
    if let Some(why) = blocked() {
        store().toast(why, true);
        return;
    }
    if in_the_way() {
        return;
    }
    let ((project, file), head) = DRAWN.with(|d| {
        let d = d.borrow();
        let head = line.and_then(|l| d.heads.iter().find(|h| h.line == l).cloned());
        ((d.project.clone(), d.file.clone()), head)
    });
    OPENS.with(Clone::clone).ask(0, places(&file), move |read| {
        // Another document meanwhile, or another form.
        if !drawn(&project, &file) || opened_now() {
            return;
        }
        let read = match read {
            Ok(o) => o,
            Err(e) => return store().toast(e.message, true),
        };
        let ask = match &head {
            None if line.is_none() => Some(Ask::End),
            _ => (head.as_ref().zip(read.outline.as_ref())).and_then(|(h, outline)| {
                let of = |x: &&Heading| x.text == h.text;
                let at_line = outline.headings().filter(of).find(|x| x.line == h.line);
                // Moved by a change not drawn yet.
                let label = |x: &&Heading| x.label() == h.label;
                let found = at_line.or_else(|| outline.headings().find(label));
                found.cloned().map(Ask::Under)
            }),
        };
        let Some(ask) = ask else {
            store().toast(
                "The document changed just now: choose the heading again",
                true,
            );
            return;
        };
        let opener = match line {
            Some(l) => format!(".doc .new-item[data-line=\"{l}\"]"),
            None => ".doc-bar .new-item".to_string(),
        };
        open_or_go_on(New::open(read, ask), opener, None);
    });
}

/// How a new item is asked for from another.
#[derive(Clone, Copy, PartialEq)]
pub enum Beside {
    After,
    Down,
    /// After it, filled in from it.
    Like,
}

/// New item like the focused one… of Go to, or why not.
pub fn like_focused() {
    let s = store();
    if let Some(why) = crate::edit::read_only_why(None) {
        return s.toast(why, true);
    }
    let item = (s.route.with_untracked(|r| r.item.clone())).and_then(|n| {
        s.index
            .with_untracked(|i| i.find(&n).map(|r| (r.id.clone(), r.name())))
    });
    match item.filter(|_| crate::edit::writable()) {
        Some((id, name)) => open_beside(&id, &name, Beside::Like),
        None => s.toast("Nothing to make one like: focus an item", false),
    }
}

/// Open the form for a new item after the item `id` named `name`, like it, or downstream of
/// it: in its document where that is shown and the item will be in it, else in Browse, below
/// the item.
pub fn open_beside(id: &str, name: &str, how: Beside) {
    let down = how == Beside::Down;
    if in_the_way() {
        return;
    }
    let s = store();
    let Some(row) = s.index.with_untracked(|i| i.find(id).cloned()) else {
        return;
    };
    let (project, name) = (s.project(), name.to_string());
    let may = match down {
        true => ways(&row.ty),
        false => Vec::new(),
    };
    if down && may.is_empty() {
        return;
    }
    let read = match down {
        true => below(project.clone(), &row, name, may),
        false => {
            let id = row.id.clone();
            let ask = Ask::After { id, name };
            let wanted = New::open(Places::default(), ask.clone()).wanted("");
            let like = (how == Beside::Like).then(|| like::like_of(&row.id));
            (places_for(&row.file, wanted).and(like)).map(|(file, like)| {
                let mut new = New::open(file?, ask);
                new.like = like.transpose()?;
                Ok(new)
            })
        }
    };
    OPENS.with(Clone::clone).ask(0, read, move |new| {
        let new = match new {
            Ok(new) => new,
            Err(e) => return s.toast(e.message, true),
        };
        if opened_now() {
            return;
        }
        let page = row.name();
        let opener = match how {
            Beside::After => "after",
            Beside::Down => "down",
            Beside::Like => "like",
        };
        let file = new.file.file.clone();
        let shown = s.route.with_untracked(|r| {
            r.persp == crate::state::Persp::Document && r.file.as_deref() == Some(&file)
        });
        let here = shown
            && drawn(&project, &file)
            && DRAWN.with(|d| stand_of(&d.borrow(), &new).is_some());
        let page = (!here).then_some(page);
        open_or_go_on(new, format!(".inspector [data-new={opener}]"), page);
    });
}

/// The form for a new item downstream of the item `id` named `name`, of one of the types it
/// `may` have by the model: the likeliest first, as the server says, in the file it names.
fn below(
    project: String,
    from: &crate::state::Row,
    name: String,
    may: Vec<(String, String)>,
) -> Question<Result<New, crate::api::ApiError>> {
    let (id, read) = (from.id.clone(), from.hash.clone());
    let args = DownstreamArgs { item: id.clone() };
    let args = serde_json::to_value(args).unwrap_or_default();
    let asked = Question::new(async move {
        let ways = crate::api::op_as(&project, "downstream", args).await;
        ways.map(|(ways, _)| ways)
    });
    asked.then(move |ways| {
        let ways = match ways {
            Ok(ways) => ways,
            Err(e) => return Question::new(std::future::ready(Err(e))),
        };
        let ask = Ask::Down {
            id,
            name,
            link: String::new(),
            read,
        };
        let mut new = New {
            ways,
            ..New::open(Places::default(), ask)
        };
        let (ty, first) = new.in_order(may).into_iter().next().unwrap_or_default();
        if let Ask::Down { link, .. } = &mut new.ask {
            *link = first;
        }
        places_for(&new.down_file(&ty), new.wanted(&ty)).map(|r| {
            r.map(|file| New {
                ways: new.ways,
                ..New::open(file, new.ask)
            })
        })
    })
}

/// Whether a new item can be started in a document to be named: some type may be in one,
/// and the project may be written (tracked).
fn starts() -> bool {
    crate::edit::writable() && (store().model).with(|m| !document_types(m).is_empty())
}

/// Open the form for a new item in a document to be named, on Document's page without one.
pub fn open_file() {
    let s = store();
    if !untrack(starts) {
        let why = crate::edit::read_only_why(None);
        s.toast(why.unwrap_or_else(|| NO_TYPE.to_string()), true);
        return;
    }
    if in_the_way() {
        return;
    }
    let first = (s.model).with_untracked(|m| document_types(m).into_iter().next());
    let file = start_file(&first.unwrap_or_default());
    OPENS.with(Clone::clone).ask(0, places(&file), move |read| {
        let read = match read {
            Ok(o) => o,
            Err(e) => return s.toast(e.message, true),
        };
        if !opened_now() {
            open_or_go_on(New::open(read, Ask::File), ".start-new".to_string(), None);
        }
    });
}

/// Said where no document can be started.
const NO_TYPE: &str = "No item type may be in a Markdown document (the model's files)";

/// **New item** where no document is shown, and, while the project has none, that; why not
/// where nothing can be written.
pub fn start() -> AnyView {
    use crate::state::Wait;
    let s = store();
    let none = crate::effects::memo(move || {
        s.reading.with(|w| matches!(w, Wait::Done))
            && s.index.with(|i| i.rows.is_empty() && i.docs.is_empty())
    });
    let can = crate::effects::memo(starts);
    crate::effects::part(move || {
        let none = none.get();
        let button = can.get().then(|| {
            view! {
                <button class="sm start-new" title="New item in a document, there or new (tyr create TYPE FILE)"
                    on:click=move |_| open_file()>{icon(Icon::Plus)}"New item"</button>
            }
        });
        let why = (none && button.is_none()).then(|| {
            let why = crate::edit::read_only_why(None);
            crate::edit::read_only_note(why.unwrap_or_else(|| NO_TYPE.to_string()), "no-new")
        });
        view! { <div class="nothing">{none.then(|| view! { <span class="muted">"No documents yet."</span> })}{button}{why}</div> }
    })
}

/// The form of a new item in a document to be named, on the page without one, else `page`.
pub fn or_page(page: impl Fn() -> AnyView + Send + 'static) -> AnyView {
    let here = crate::effects::memo(|| {
        let s = st();
        at_home()
            && s.new
                .with(|n| n.as_ref().is_some_and(|n| n.ask == Ask::File))
            && s.host.with(String::is_empty)
    });
    crate::effects::part(move || match here.get() {
        true => {
            view! { <div class="pad"><div class="form-slot">{form_body()}</div></div> }.into_any()
        }
        false => page(),
    })
}

/// Whether the document drawn is `file` of `project`.
fn drawn(project: &str, file: &str) -> bool {
    DRAWN.with(|d| {
        let d = d.borrow();
        d.file == file && d.project == project
    })
}

/// The form for `new` is opened: in the document drawn, or on the page of the item `page` in
/// Browse. `opener` finds the button that asked for it.
fn opened(new: New, opener: String, page: Option<String>) {
    let (s, state) = (store(), st());
    let_go();
    state.made.set(None);
    state.opener.set(opener);
    state.home.set(s.project());
    // Over the main column in a narrow window.
    s.panes.drawer.set(None);
    state.draft.set(drafts::name());
    let stand = DRAWN.with(|d| stand_of(&d.borrow(), &new));
    let on_no_document = new.ask == Ask::File;
    let was = store().route.get_untracked();
    if let Some(l) = &new.like {
        like::fill(None, l);
    }
    state.new.set(Some(new));
    if on_no_document {
        state.host.set(String::new());
        state.stand.set(Some((0, None)));
        state.back.set(Some(was));
        return reveal();
    }
    if let Some(item) = page {
        let r = s.route.get_untracked();
        if let Some(to) = crate::edit::editor_route(&r, &item, false) {
            s.go(to);
        }
        state.page.set(Some(item));
        return;
    }
    state.host.set(DRAWN.with(|d| d.borrow().file.clone()));
    state.stand.set(stand);
    drawn_or_not();
}

/// The form's place is in a text that is being edited: nothing is drawn there. Said, and the
/// form goes; what was typed before stays its draft.
fn drawn_or_not() {
    request_animation_frame(|| {
        let has = |sel| doc().is_some_and(|d| d.query_selector(sel).ok().flatten().is_some());
        if opened_now() && has(".doc") && !has(".make-items") {
            match typed() {
                true => put_aside(),
                false => let_go(),
            }
            store().toast(
                "The new item goes into the text you are editing: finish that first",
                true,
            );
        }
    });
}

/// Where the form for `new` stands in the document drawn; `None` when the item it goes after
/// is not written there.
pub(super) fn stand_of(d: &Drawn, new: &New) -> Option<Stand> {
    match &new.ask {
        Ask::After { id, .. } => {
            let (_, k) = d.at.iter().find(|(i, _)| i == id)?;
            Some((*k, None))
        }
        _ => Some(stand(&d.heads, new.line(), d.count)),
    }
}

/// [`stand_of`], at the document's end where the item it goes after is not in it any more.
pub(super) fn stand_in(d: &Drawn, new: &New) -> Stand {
    stand_of(d, new).unwrap_or((d.count.saturating_sub(1), None))
}

/// Whether Browse, on the item it shows, shows the form of a new item too.
pub fn on_page(item: Option<&str>) -> bool {
    at_home() && st().page.with(|p| p.is_some() && p.as_deref() == item)
}

/// The item whose page shows the form has another name `now`.
pub fn page_renamed(now: &dyn Fn(&str) -> Option<String>) {
    let page = st().page;
    if untrack(at_home)
        && let Some(k) = page.get_untracked().and_then(|n| now(&n))
    {
        page.set(Some(k));
    }
}

/// Whether the project shown is the one the form was opened in.
fn at_home() -> bool {
    let shown = store().route.with(|r| r.project.clone());
    st().home.with(|h| *h == shown)
}

/// A form as it is kept: what was asked for, where, and every answer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Kept {
    pub new: New,
    page: Option<String>,
    host: String,
    opener: String,
    title: String,
    text: String,
    #[serde(default)]
    doc_title: String,
    ty: String,
    answered: bool,
    values: Vec<(String, String)>,
    per_item: Vec<Vec<(String, String)>>,
    links: Vec<(String, String)>,
    #[serde(default)]
    seen: crate::finder::Seen,
    file_typed: bool,
    /// The targets in other projects, which the index can't name.
    far: Vec<ItemSummary>,
}

impl Kept {
    /// The form open for a new item (followed).
    fn now() -> Option<Kept> {
        let s = st();
        let new = s.new.get()?.to_keep();
        let links = s.links.get();
        let far = links.iter().filter(|(_, t)| t.contains(':'));
        Some(Kept {
            far: far.filter_map(|(_, t)| crate::finder::known(t)).collect(),
            new,
            page: s.page.get(),
            host: s.host.get(),
            opener: s.opener.get(),
            title: s.title.get(),
            text: s.text.get(),
            doc_title: s.doc_title.get(),
            ty: s.ty.get(),
            answered: s.answered.get(),
            values: s.values.get(),
            per_item: s.per_item.get(),
            links,
            seen: s.seen.get(),
            file_typed: s.file_typed.get(),
        })
    }

    /// Into the form, under its draft's name; where it stands is set by who shows it.
    fn put(self, name: &str) {
        let s = st();
        crate::finder::remember(&self.far);
        s.made.set(None);
        s.home.set(store().project());
        s.draft.set(name.to_string());
        s.restored.set(true);
        s.opener.set(self.opener);
        s.title.set(self.title);
        s.text.set(self.text);
        s.doc_title.set(self.doc_title);
        s.ty.set(self.ty);
        s.answered.set(self.answered);
        s.values.set(self.values);
        s.per_item.set(self.per_item);
        s.links.set(self.links);
        s.seen.set(self.seen);
        s.file_typed.set(self.file_typed);
        // On the page without a document there is one place for it.
        let no_document = self.page.is_none() && self.host.is_empty();
        s.stand.set(no_document.then_some((0, None)));
        s.host.set(self.host);
        s.page.set(self.page);
        s.new.set(Some(self.new));
    }
}

/// The new items not finished in the project shown: their drafts, named by their keys, and the
/// forms.
fn kept() -> Vec<(drafts::Left, Kept)> {
    (drafts::all(&store().project(), drafts::NEW).into_iter())
        .filter_map(|l| {
            let form = serde_json::from_str(&l.draft.text).ok()?;
            Some((l, form))
        })
        .collect()
}

/// What is typed in the form for a new item is kept as its draft while the form is shown.
pub(super) fn keep_draft() {
    let here = || {
        (
            st().home.get_untracked(),
            Of::New(st().draft.get_untracked()),
        )
    };
    // What the user gave last. The places follow the project by themselves: that alone
    // brings back no draft that is gone.
    let last = StoredValue::new(None::<Kept>);
    crate::effects::effect(move || {
        let Some(now) = Kept::now() else { return };
        let (home, of) = here();
        let given = last.with_value(|l| {
            l.as_ref().is_none_or(|l| {
                let new = l.new.clone();
                Kept { new, ..now.clone() } != *l
            })
        });
        last.set_value(Some(now.clone()));
        match (typed(), serde_json::to_string(&now)) {
            (true, Ok(form)) => {
                if given || drafts::mine(&home, &of).is_some() {
                    drafts::keep(&home, &of, "", &form);
                }
            }
            _ => drafts::drop(&home, &of),
        }
    });
}

/// The form for `new` is opened, with what was typed for the same place before, if any.
fn open_or_go_on(new: New, opener: String, page: Option<String>) {
    match kept().into_iter().find(|(_, k)| k.new.same(&new)) {
        Some((left, _)) => go_on(left.place),
        None => opened(new, opener, page),
    }
}

/// Whether the draft `left` is of the form that is open, or put aside, here.
fn is_ours(left: &drafts::Left) -> bool {
    left.mine && opened_now() && st().draft.with_untracked(|d| *d == left.key)
}

/// [`is_ours`] of the draft at `place`.
fn has_form(place: &str) -> bool {
    (kept().iter()).any(|(l, _)| l.place == place && is_ours(l))
}

/// **Continue**: the form of the draft at `at` is shown again, at its place as that is now.
fn go_on(at: String) {
    let state = st();
    let find = |at: &str| kept().into_iter().find(|(l, _)| l.place == at);
    let Some((left, k)) = find(&at) else {
        store().toast("That item was created or dropped in another window", false);
        return;
    };
    if is_ours(&left) {
        return reveal();
    }
    // A form of chosen text has no draft: it is shown instead. Another new item's stays one.
    if state.new.with_untracked(Option::is_none) && in_the_way() {
        return;
    }
    let project = store().project();
    let row = |id: &str| store().index.with_untracked(|i| i.find(id).cloned());
    let from = k.new.from().and_then(row);
    let file = match &from {
        Some(r) if matches!(k.new.ask, Ask::After { .. }) => r.file.clone(),
        _ => k.new.file.file.clone(),
    };
    let host = (k.page.is_none() && k.host != file).then(|| places(&k.host));
    // Asked as it was read last: another type would start anew.
    let read = places_for(&file, k.new.wanted(&k.new.file.ty)).and(host);
    OPENS.with(Clone::clone).ask(0, read, move |(now, host)| {
        let host = host.unwrap_or_else(|| now.clone());
        // Dropped meanwhile.
        let Some((left, mut k)) = find(&at) else {
            return;
        };
        if let Ok(now) = now {
            let there = from.as_ref().map(|r| r.name());
            k.new = k.new.follow(now, there.as_deref());
        }
        // On the page of the item it was asked for from, whose name may be another now; also
        // where its document is gone.
        let gone = k.page.is_none() && !host.is_ok_and(|h| !h.fresh);
        if let Some(r) = from.filter(|_| k.page.is_some() || gone) {
            k.page = Some(r.name());
        } else if gone {
            let all = [k.title.trim(), k.text.trim()].join("\n\n");
            crate::shell::copy(all.trim(), "the title and text, to paste into a new item");
            store().toast(format!("{} is gone", k.host), true);
            return;
        }
        put_aside();
        drafts::take(&at);
        let (host, page) = (k.host.clone(), k.page.is_some());
        k.put(&left.key);
        // In the document drawn already, else once it is.
        let shown = store().route.with_untracked(|r| {
            r.persp == crate::state::Persp::Document && r.file.as_deref() == Some(&host)
        });
        if !page && shown && drawn(&project, &host) {
            let at = DRAWN.with(|d| {
                let d = d.borrow();
                state
                    .new
                    .with_untracked(|n| n.as_ref().map(|n| stand_in(&d, n)))
            });
            state.stand.set(at);
            drawn_or_not();
        }
        reveal();
    });
}

/// A line of what is not finished is gone: the keyboard to the next, else to the tree.
pub fn to_next_line() {
    crate::keyboard::to(&[".left-form button", ".tree"]);
}

/// What is not finished: a new item, by its draft's place, a chapter's move, or items of
/// chosen text.
#[derive(Clone, PartialEq)]
enum Left {
    New(String),
    /// The chapter form's, and whether what is kept was chosen or typed.
    Chapter(String, &'static str),
    Aside,
}

/// The lines over Browse and Document that name the new items and moves not finished, each with
/// **Continue** and **Drop it**, but not of the form that is shown.
pub fn unfinished() -> AnyView {
    let s = store();
    // A form in Browse nothing was typed in goes with its item.
    crate::effects::effect(move || {
        let item = s.route.with(|r| r.item.clone());
        let page = st().page.with_untracked(Option::is_some);
        if page && !untrack(|| on_page(item.as_deref())) && !typed() {
            let_go();
        }
    });
    let left = crate::effects::memo(move || {
        let state = st();
        drafts::follow();
        let r = s.route.get();
        let doc = r.persp == crate::state::Persp::Document;
        let shown = match state.page.with(Option::is_some) {
            true => !doc && on_page(r.item.as_deref()),
            false => {
                let file = r.file.unwrap_or_default();
                doc && state.new.with(Option::is_some) && state.host.with(|h| *h == file)
            }
        };
        let shown = shown.then(|| state.draft.get());
        let mut out: Vec<(Left, String)> = (untrack(kept).into_iter())
            .filter(|(l, _)| !l.mine || Some(&l.key) != shown.as_ref())
            .map(|(l, k)| {
                let title = match k.new.ask {
                    Ask::End => format!("New item at the end of {}", k.new.file.file),
                    _ => k.new.title(),
                };
                (Left::New(l.place), title)
            })
            .collect();
        let chapters = crate::chapters::unfinished().into_iter();
        out.extend(chapters.map(|(n, title, did)| (Left::Chapter(n, did), title)));
        if let Some((c, _)) = state.aside.get().filter(|_| at_home()) {
            out.push((Left::Aside, format!("Items of chosen text in {}", c.file)));
        }
        out
    });
    let lines = move || {
        (left.get().into_iter())
            .map(|(left, title)| {
                let kept = if let Left::Chapter(_, did) = left { did } else { "typed" };
                let left = StoredValue::new(left);
                let sure = RwSignal::new(false);
                view! {
                    <p class="notice left-form">{format!("{title}: not finished, what you {kept} is kept.")}
                        <button class="sm" on:click=move |_| match left.get_value() {
                            Left::New(n) => go_on(n),
                            Left::Chapter(n, _) => crate::chapters::go_on(n, false),
                            Left::Aside => reveal(),
                        }>"Continue"</button>
                        <button class="sm ghost" on:click=move |_| {
                            if !sure.get_untracked() {
                                return sure.set(true);
                            }
                            match left.get_value() {
                                Left::Chapter(n, _) => crate::chapters::drop_draft(&n),
                                Left::New(n) => {
                                    // In memory too, on the page of an item left meanwhile.
                                    if has_form(&n) {
                                        let_go();
                                    }
                                    drafts::discard(&n);
                                }
                                Left::Aside => let_go(),
                            }
                            to_next_line();
                        }>{crate::effects::part(move || if sure.get() { "Really drop it" } else { "Drop it" })}</button></p>
                }
            })
            .collect_view()
    };
    view! { {crate::splitting::bar()}{lines}{crate::unsaved::lines()} }.into_any()
}

/// The item a form in Browse was opened from.
pub fn page_of() -> Option<String> {
    let new = st().new;
    new.with_untracked(|n| n.as_ref().and_then(|n| n.from().map(str::to_string)))
}

/// The types an item downstream of one of type `ty` may have, with the link type of each.
pub fn ways(ty: &str) -> Vec<(String, String)> {
    (store().model).with_untracked(|m| crate::edit::downstream_choices(m, ty))
}

/// The files a new item of type `ty` may go in, downstream of the item `down`, as the core
/// offers them.
pub(super) fn files_for(ty: String, down: Option<String>) -> Question<Vec<String>> {
    let project = store().project();
    Question::new(async move {
        let item_type = ty;
        let args = serde_json::to_value(FilesArgs { item_type, down }).unwrap_or_default();
        let files = crate::api::op_as(&project, "files", args).await;
        files.map(|(f, _)| f).unwrap_or_default()
    })
}

/// A Markdown file no `paths` are asked of, to find the types a document may hold.
const DOCUMENT: &str = "x.md";

/// The item types that may be in some Markdown document.
pub(super) fn document_types(m: &Value) -> Vec<String> {
    let mut m = m.clone();
    for t in m["items"].as_array_mut().into_iter().flatten() {
        t["paths"] = Value::Null;
    }
    types_for(&m, DOCUMENT)
        .into_iter()
        .map(|(t, _)| t)
        .collect()
}

/// The file a new item of type `ty` starts in where no document is shown: `requirements.md`
/// in the folder its `paths` name; empty, to be chosen, where they name none, or when
/// documents hold the type already.
pub(super) fn start_file(ty: &str) -> String {
    let s = store();
    if s.index
        .with_untracked(|i| i.rows.iter().any(|r| r.ty == ty))
    {
        return String::new();
    }
    s.model.with_untracked(|m| start_file_in(m, ty))
}

fn start_file_in(m: &Value, ty: &str) -> String {
    let of = |t: &&Value| t["name"] == ty;
    let def = (m["items"].as_array().into_iter().flatten()).find(of);
    let paths = def.and_then(|t| t["paths"].as_array());
    (paths.into_iter().flatten())
        .filter_map(Value::as_str)
        .filter_map(|p| {
            let Some(at) = p.find(['*', '?', '[', '{', '\\']) else {
                return Some(p.to_string());
            };
            let dir = &p[..=p[..at].rfind('/')?];
            Some(format!("{dir}requirements.md"))
        })
        .find(|f| is_markdown(f) && types_for(m, f).iter().any(|(t, _)| t == ty))
        .unwrap_or_default()
}

/// What keeps an item of type `ty` out of `file` as typed, by the model `m`, and whether that
/// is wrong or only not complete yet; none for a file it may go in, or an empty one. The
/// path is not repeated: the words are read out when they change, not at every letter.
pub(super) fn file_note(m: &Value, ty: &str, file: &str) -> Option<(String, bool)> {
    let file = file.trim();
    if file.is_empty() {
        return None;
    }
    let drive = file.as_bytes().get(1) == Some(&b':');
    if file.starts_with(['/', '\\']) || drive {
        let why = "Give the path within the project, such as reqs/new.md";
        return Some((why.to_string(), true));
    }
    let mut parts: Vec<&str> = Vec::new();
    for p in file.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    let why = "Outside the project: give a path within it, such as reqs/new.md";
                    return Some((why.to_string(), true));
                }
            }
            p => parts.push(p),
        }
    }
    let ended = parts.last().is_some_and(|n| n.contains('.')) && !file.ends_with('/');
    if !ended {
        let why = "A file with its ending, .md for a document";
        return Some((why.to_string(), false));
    }
    let path = parts.join("/");
    let types: Vec<String> = types_for(m, &path).into_iter().map(|(t, _)| t).collect();
    if types.iter().any(|t| t == ty) {
        return None;
    }
    // The file types and paths of the one chosen, then the types that may be there.
    let of = |t: &&Value| t["name"] == ty;
    let def = (m["items"].as_array().into_iter().flatten()).find(of);
    let list = |k: &str| -> Vec<&str> {
        let l = def.and_then(|t| t[k].as_array());
        l.into_iter().flatten().filter_map(Value::as_str).collect()
    };
    let (files, paths) = (list("files"), list("paths"));
    let mut why = format!("No {ty} may be in this file");
    let only = [
        (!files.is_empty()).then(|| format!("{} files", files.join(" or "))),
        (!paths.is_empty()).then(|| paths.join(" or ")),
    ];
    let only: Vec<String> = only.into_iter().flatten().collect();
    why.push_str(&match only.is_empty() {
        true => ": tyr reads no items from such a file".to_string(),
        false => format!(", only in {}", only.join(" at ")),
    });
    if !types.is_empty() {
        why.push_str(&format!("; {} may", types.join(", ")));
    }
    Some((why, true))
}

/// `file` as it is on disk now, for [`Latest`] to ask.
pub(crate) fn places(file: &str) -> Question<Result<Places, crate::api::ApiError>> {
    places_for(file, None)
}

/// [`places`] with where the `new` item starts there.
fn places_for(file: &str, new: Option<ForNew>) -> Question<Result<Places, crate::api::ApiError>> {
    let mut out = Places {
        file: file.to_string(),
        ty: new
            .as_ref()
            .map(|n| n.item_type.clone())
            .unwrap_or_default(),
        ..Default::default()
    };
    let project = store().project();
    Question::new(async move {
        if out.file.trim().is_empty() {
            return Ok(out);
        }
        let args = PlacesArgs {
            file: out.file.clone(),
            new,
        };
        let args = serde_json::to_value(args).unwrap_or_default();
        match crate::api::op_as(&project, "places", args).await {
            Ok((o, _)) => out.outline = o,
            Err(e) if e.kind == "not-found" => out.fresh = true,
            // One the model has no type for, or outside the project: `create` says so.
            Err(_) if !is_markdown(&out.file) => {}
            Err(e) => return Err(e),
        }
        Ok(out)
    })
}

/// Follow the project while the form is open: a change on disk, another file, and the item
/// it was asked for from moved elsewhere read its places again.
pub(super) fn follow_changes() {
    let s = store();
    // The project's revision too: the file need not be the document shown. All in one memo: an
    // effect reading the file and one made of it is not run when only the file changes.
    let read = crate::effects::memo(move || {
        let file = st().new.with(|n| n.as_ref().map(|n| n.file.file.clone()));
        // Another type may start elsewhere in the same file.
        let ty = st().ty.get();
        let key = crate::state::doc_key(&s.project(), file.as_deref().unwrap_or_default());
        let v = s.doc_versions.with(|v| v.get(&key).copied().unwrap_or(0));
        // And again once the server is back.
        (file, ty, v, s.rev.get(), s.live.get())
    });
    let follows = Latest::of_view();
    crate::effects::effect(move || {
        // At once too: the file may have changed while the form was not shown.
        let (Some(mut file), ty, ..) = read.get() else {
            return;
        };
        // The view of another project is about to take this one's place.
        if !untrack(at_home) {
            return;
        }
        let from = |n: &New| Some((n.from()?.to_string(), matches!(n.ask, Ask::After { .. })));
        let from = st().new.with_untracked(|n| n.as_ref().and_then(from));
        let row = from.and_then(|(id, after)| {
            Some((s.index.with_untracked(|i| i.find(&id).cloned())?, after))
        });
        let there = row.as_ref().map(|(r, _)| r.name());
        let was = file.clone();
        if let Some((r, true)) = row {
            file = r.file;
        }
        let wanted = (st().new).with_untracked(|n| n.as_ref().and_then(|n| n.wanted(&ty)));
        follows.ask(0, places_for(&file, wanted), move |now| {
            let asks = st()
                .new
                .with_untracked(|n| n.as_ref().is_some_and(New::asks_file));
            let now = match now {
                Ok(now) => now,
                // Said at the file that is asked for.
                Err(e) if asks && !matches!(e.kind.as_str(), "io" | "unauthorized") => Places {
                    file,
                    refused: Some(e.message),
                    ty,
                    ..Default::default()
                },
                Err(_) => return,
            };
            if !untrack(at_home) {
                return;
            }
            let new = st().new;
            let next = new.with_untracked(|n| {
                (n.as_ref().filter(|n| n.file.file == was)).map(|n| n.follow(now, there.as_deref()))
            });
            if next.is_some() && new.with_untracked(|n| *n != next) {
                let asks = |n: &Option<New>| n.as_ref().is_some_and(|n| n.at.is_none());
                let turned = asks(&next) != new.with_untracked(asks);
                new.set(next);
                // The same places, but one is asked for now, or no longer.
                if turned {
                    st().placed.update(|n| *n += 1);
                }
            }
        });
    });
}

/// The form's slot below part `k` of the document.
pub fn slot(k: usize) -> AnyView {
    let s = st();
    // Not the one on the page without a document, on its way there from this one.
    let named = move || s.host.with(|h| !h.is_empty());
    crate::effects::part(move || {
        let form = match () {
            () if crate::chapters::stands_below(k) => crate::chapters::form(),
            () if s.stand.get() == Some((k, None)) && named() => form_body(),
            () => return ().into_any(),
        };
        view! { <div class="form-slot">{form}</div> }.into_any()
    })
}

/// The item `id` was moved to `line` of `file`: it stays the one shown, in Document where it
/// is now, with the keyboard on it.
pub fn land(id: &str, file: &str, line: Option<u64>) {
    use crate::state::Persp;
    let (s, state) = (store(), st());
    s.panes.drawer.set(None);
    let mut r = s.route.get_untracked();
    match r.persp {
        Persp::Document => {
            r.item = (s.index).with_untracked(|i| i.find(id).map(|r| r.name()));
            r.file = Some(file.to_string());
            state.landed_on.set(line);
        }
        Persp::Browse => {}
        _ => return,
    }
    state.landed.set(true);
    s.go(r);
    request_animation_frame(settle);
    // Never drawn there (changed again meanwhile): the keyboard is left alone.
    set_timeout(
        || {
            st().landed.set(false);
            st().landed_on.set(None);
        },
        std::time::Duration::from_secs(5),
    );
}

/// The item just made, the first of several, takes the keyboard once it is drawn, in Document
/// or Browse; Document scrolls to it.
pub fn settle() {
    let landed = st().landed;
    if !landed.get_untracked() {
        return;
    }
    let sel = ".doc .doc-item.focused, .browse > .item-page";
    let Some(e) = doc().and_then(|d| d.query_selector(sel).ok().flatten()) else {
        return;
    };
    // One moved: not where it was before, in a document not drawn again yet.
    let on = st().landed_on;
    let in_doc = e.class_list().contains("doc-item");
    if in_doc && (on.get_untracked()).is_some_and(|l| e.id() != format!("l{l}")) {
        return;
    }
    landed.set(false);
    on.set(None);
    // Well inside the window, not at its edge: what stands above it in view too.
    if in_doc {
        crate::views::show_selected();
    }
    let _ = e.set_attribute("tabindex", "-1");
    if let Some(e) = e.dyn_ref::<web_sys::HtmlElement>() {
        crate::keyboard::give(e);
        // Drawn once more with the project's new state.
        crate::keyboard::after(&[]);
    }
}

/// Close the form; the button that opened a new item's has the keyboard again, or the item
/// where that is not shown (in a drawer closed meanwhile).
pub(super) fn close_form() {
    let state = st();
    if state.new.with_untracked(Option::is_none) {
        state.form.set(false);
        forget();
        return;
    }
    let opener = state.opener.get_untracked();
    let back = state.back.get_untracked();
    let_go();
    if let Some(r) = back {
        store().go(r);
    }
    crate::keyboard::after(&[&opener]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use tyr_core::api::place::Chapter;

    /// A document of `chapters` (level, text, line, what stands under it: `t` text, else an
    /// item of that name), nothing above its first heading.
    fn outline(chapters: &[(usize, &str, usize, &[&str])]) -> Outline {
        let all: Vec<(usize, &str, usize)> = chapters.iter().map(|c| (c.0, c.1, c.2)).collect();
        let apart = told_apart(&all);
        let held = |names: &[&str]| -> Vec<Held> {
            (names.iter())
                .map(|n| match *n {
                    "t" => Held::Text,
                    n => Held::Item {
                        id: format!("id-{n}"),
                        name: n.to_string(),
                        level: Some(3),
                    },
                })
                .collect()
        };
        let mut out = vec![Chapter {
            heading: None,
            code: None,
            parts: Vec::new(),
        }];
        out.extend(chapters.iter().zip(apart).map(|(c, apart)| Chapter {
            heading: Some(Heading {
                text: c.1.to_string(),
                level: c.0,
                line: c.2,
                whole: format!("{} {}", "#".repeat(c.0), c.1),
                apart,
            }),
            code: None,
            parts: held(c.3),
        }));
        Outline {
            file: "reqs/a.md".into(),
            source: false,
            start: None,
            chapters: out,
        }
    }

    fn file(o: Outline) -> Places {
        Places {
            file: o.file.clone(),
            outline: Some(o),
            ..Default::default()
        }
    }

    fn under(o: &Outline, line: usize) -> New {
        let h = o.headings().find(|h| h.line == line).cloned();
        New::open(file(o.clone()), Ask::Under(h.unwrap()))
    }

    /// The form follows the file as it is `now`, what it was opened from still there.
    fn follow(n: &New, now: Outline) -> New {
        n.follow(file(now), None)
    }

    fn words(n: &New) -> Vec<String> {
        n.offered().into_iter().map(|(_, w)| w).collect()
    }

    /// <tyr-item id="f92d1d20-2ba9-4776-8194-f9933bcb4a3d" type="unittest">
    /// A new item not finished is kept with every answer, and read back finds its place in
    /// the document as that is now: the heading moved, the place chosen, or the heading
    /// gone. The items under the headings are left out, which would make a draft as large
    /// as its document. New item asked for at the same place goes on with it; elsewhere it
    /// does not.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_unfinished_item_is_kept() {
        let was = outline(&[
            (1, "Water", 1, &["t", "R-1"]),
            (2, "Vents", 9, &["t", "R-2"]),
        ]);
        let mut new = under(&was, 9);
        new.at = Some(under_line(9, true));
        let kept = Kept {
            new: new.to_keep(),
            page: None,
            host: "reqs/a.md".into(),
            opener: ".x".into(),
            title: "Open the vents".into(),
            text: "At 25 °C.\n\n- \"slowly\"".into(),
            doc_title: "Cooling".into(),
            ty: "req".into(),
            answered: true,
            values: vec![("key".into(), "R-9".into())],
            per_item: vec![vec![("note".into(), "n".into())]],
            links: vec![("refines".into(), "demo/lib:1".into())],
            seen: {
                let mut seen = crate::finder::Seen::default();
                seen.chosen("demo/lib:1", "h1");
                seen
            },
            file_typed: false,
            far: Vec::new(),
        };
        let json = serde_json::to_string(&kept).unwrap();
        assert!(!json.contains("id-R-1"), "{json}");
        assert_eq!(serde_json::from_str::<Kept>(&json).unwrap(), kept);
        // Kept and put back with the versions chosen.
        let code = include_str!("new_item.rs");
        assert!(code.contains("seen: s.seen.get(),") && code.contains("s.seen.set(self.seen);"));
        // Moved down meanwhile; gone meanwhile.
        let moved = outline(&[
            (1, "Water", 1, &["t", "R-1"]),
            (2, "Vents", 14, &["t", "R-2"]),
        ]);
        assert_eq!(
            follow(&kept.new, moved.clone()).at,
            Some(under_line(14, true))
        );
        let gone = follow(&kept.new, outline(&[(1, "Water", 1, &["t"])]));
        assert!(gone.gone.is_some() && gone.at.is_none());
        assert!(kept.new.same(&under(&moved, 14)));
        assert!(!kept.new.same(&under(&moved, 1)));
        assert!(!kept.new.same(&New::open(file(moved), Ask::End)));
        // Filled in from an item: kept, and another form than New after of that item.
        let id = "id-R-1".to_string();
        let after = Ask::After {
            id,
            name: "R-1".into(),
        };
        let after = New::open(file(was.clone()), after);
        let like = New {
            like: serde_json::from_value(json!({
                "item": {"id": "id-R-1", "key": "R-1", "type": "req", "title": "T", "file": "a", "line": 1},
                "hash": "h", "text": "x", "fields": [], "links": [], "left_out": [], "linked": 0
            }))
            .ok(),
            ..after.clone()
        };
        assert_eq!(like.title(), "New item like R-1");
        assert!(like.same(&like) && !like.same(&after) && !after.same(&like));
        let json = serde_json::to_string(&like).unwrap();
        assert_eq!(serde_json::from_str::<New>(&json).unwrap(), like);
        assert_eq!(follow(&like, was).like, like.like);
    }

    /// <tyr-item id="22fe402a-c858-4bdb-bc10-2680024d96d3" type="unittest">
    /// The form keeps its draft while it is shown and drops it when the item is created or
    /// the form cancelled; a form left in another document, or for a page of Browse, is
    /// named over Browse and Document, with **Continue** and **Drop it**, and never closed
    /// with what was typed.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn leaving_a_form_drops_nothing() {
        let form = include_str!("form.rs");
        assert!(form.contains("new_item::keep_draft();"));
        assert!(form.contains("drafts::drop(&draft.0, &draft.1);"));
        let base = include_str!("../itemize.rs");
        let part = |of: &'static str, from: &str| {
            let s = &of[of.find(from).unwrap_or_else(|| panic!("{from}"))..];
            &s[..s.find("\n}\n").unwrap()]
        };
        assert!(part(base, "pub fn let_go()").contains("drafts::drop("));
        assert!(!part(base, "fn put_aside()").contains("drafts::"));
        let drawing = part(base, "pub fn drawing(");
        assert!(drawing.contains("None if untrack(open) && typed() => put_aside(),"));
        let new = include_str!("new_item.rs");
        let left = part(new, "pub fn unfinished()");
        for w in ["drafts::follow();", "\"Continue\"", "\"Really drop it\""] {
            assert!(left.contains(w), "{w}");
        }
    }

    /// <tyr-item id="4cf1ac37-2b40-4f7a-b5ad-2caae994cd28" type="unittest">
    /// Every heading of the prose, of any level and underlined too, gets a New item button
    /// named after it (equal headings told apart), always shown where no item stands in its
    /// own text; the form stands where the item will be: before the next heading, within a
    /// text or below an item, else at the document's end. Rows of a list are no items here.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_heading_gets_new_item() {
        let parts = [
            json!({"line": 1, "text": "# Doc\n\nIntro.\n\n## Limits\n\nText.\n"}),
            json!({"line": 9, "item": {"id": "i1", "type": "req"}}),
            json!({"line": 20, "text": "#### Tests\n\nOther\n---\n\n## Limits\n"}),
            json!({"line": 27, "listed": true, "item": {"id": "i2", "type": "req"}}),
            json!({"line": 27, "listed": true, "text": "# no heading: a note"}),
        ];
        let h = drawn_heads(&parts);
        let seen: Vec<(usize, &str, bool)> = h
            .iter()
            .map(|h| (h.line, h.label.as_str(), h.empty))
            .collect();
        assert_eq!(
            seen,
            [
                (1, "Doc", true),
                (5, "Limits (in Doc, line 5)", false),
                (20, "Tests", true),
                (22, "Other", true),
                (25, "Limits (in Doc, line 25)", true)
            ]
        );
        // Below the introduction, the item, the heading alone; the last at the end.
        assert_eq!(stand(&h, Some(1), 5), (0, Some(1)));
        assert_eq!(stand(&h, Some(5), 5), (1, None));
        assert_eq!(stand(&h, Some(20), 5), (2, Some(0)));
        assert_eq!(stand(&h, Some(25), 5), (4, None));
        assert_eq!(stand(&h, None, 5), (4, None));
        assert_eq!(stand(&[], None, 0), (0, None));

        let b = button(&h[1]);
        assert!(
            b.contains("aria-label=\"New item under Limits (in Doc, line 5)\""),
            "{b}"
        );
        assert!(
            b.contains("data-line=\"5\"") && !b.contains("always"),
            "{b}"
        );
        assert!(button(&h[2]).contains("new-item always"));
        // Beside the heading, not in it.
        let read = |t: &str| format!("<h2 class=\"md-h\">{}</h2>", escape(t));
        let drawn = prose_blocks(
            5,
            "## Limits\n\nText.\n",
            &read,
            &|l| (l == 5).then(|| button(&h[1])),
            None,
        );
        assert!(drawn[0].contains("</h2><button"), "{}", drawn[0]);
        assert!(!drawn[1].contains("new-item"));
        // In one column on a narrow window: that rule comes after the wide one's.
        let css = include_str!("../../static/tyr.css");
        let wide = css
            .find("\n.form-slot, .nothing { grid-column: 2;")
            .unwrap();
        let narrow = css
            .find(".form-slot, .nothing { grid-column: 1; }")
            .unwrap();
        assert!(wide < narrow);
        // Reached by the keyboard, it shows; without a pointer that hovers, always.
        assert!(css.contains(".new-item:focus-visible { opacity: 1; }"));
        assert!(css.contains(
            "@media (hover: none) { .md[data-part] > :is(.new-item, .chapter-more) { opacity: 1; } }"
        ));
    }

    /// <tyr-item id="094d6a72-f5b5-44de-bbaf-ff20c74ec480" type="unittest">
    /// The form offers, in the core's words, under the heading, first under it above its
    /// text and before its first item, each once; the document's end where no heading was
    /// chosen. What is sent names the heading, its line only for one of equal headings, and
    /// the command shown says the same, items by their keys.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn places_offered_and_sent() {
        let o = outline(&[
            (1, "Doc", 1, &["t"]),
            (2, "Limits", 5, &["t", "R-1", "t", "R-2"]),
            (2, "Empty", 30, &[]),
            (2, "Items", 34, &["R-3"]),
            (3, "Tests", 40, &[]),
            (3, "Tests", 44, &["t"]),
        ]);
        let n = under(&o, 5);
        assert_eq!(n.title(), "New item under Limits");
        assert_eq!(
            words(&n),
            [
                "under Limits, after R-2",
                "first under Limits, above its text",
                "before R-1"
            ]
        );
        assert_eq!(n.args(), json!({"file": "reqs/a.md", "under": "Limits"}));
        let at = |n: &New, k: usize| New {
            at: n.offered().into_iter().nth(k).map(|(at, _)| at),
            ..n.clone()
        };
        assert_eq!(
            at(&n, 1).args(),
            json!({"file": "reqs/a.md", "under": "Limits", "first": true})
        );
        assert_eq!(at(&n, 2).args(), json!({"before": "id-R-1"}));
        assert_eq!(words(&under(&o, 30)), ["under Empty"]);
        assert_eq!(
            words(&under(&o, 34)),
            ["under Items, after R-3", "before R-3"]
        );
        // One of two: with its line, and what tells it apart.
        let t = under(&o, 44);
        assert_eq!(t.title(), "New item under Tests (in Items, line 44)");
        assert_eq!(t.args()["line"], 44);
        let end = New::open(file(o.clone()), Ask::End);
        assert_eq!(end.title(), "New item");
        assert_eq!(end.args(), json!({"file": "reqs/a.md"}));
        assert!(words(&end)[0].starts_with("at the end of a.md, under Tests"));
        // The items nearest to the place: those above, the last first, then those below.
        assert_eq!(
            under(&o, 30).near(),
            (
                vec!["id-R-2".into(), "id-R-1".into(), "id-R-3".into()],
                true
            )
        );
        assert!(!under(&o, 1).near().1);

        let mut a = at(&t, 1).args();
        a["type"] = json!("req");
        a["title"] = json!("Stay dry");
        a["text"] = json!("One.\nTwo.");
        a["fields"] = json!(["key=R-4", "why=One.\nTwo."]);
        a["link"] = json!(["refines=id-S-1"]);
        let name = |id: &str| id.trim_start_matches("id-").to_string();
        assert_eq!(
            command(&a, &name),
            "tyr create req reqs/a.md --under Tests --first --line 44 --title 'Stay dry' --text 'One.…' -f key=R-4 -f 'why=One.…' -l refines=S-1"
        );
        let p = json!({"type": "req", "file": "a.md", "prose": "One.", "line": 3});
        assert_eq!(
            command(&p, &name),
            "tyr create req a.md --prose One. --line 3"
        );
        // A heading chosen alone is one to put an item under.
        let b = choosable("Text.\n\n## Limits\n");
        assert_eq!(heading_alone(5, &b[1..]), Some(7));
        assert_eq!(heading_alone(5, &b), None);
        assert_eq!(heading_alone(5, &b[..1]), None);
    }

    /// <tyr-item id="1ccb12c6-5d41-4ffc-8ead-253c52f72a45" type="unittest">
    /// A form open while the file changes stays with its heading wherever that went, also
    /// one of equal headings and after the file was missing for a while, and with the
    /// place chosen while it is offered; once the
    /// heading is gone, no place is chosen and every heading is offered, or the document's end
    /// where it has none; one of them chosen goes on with its heading.
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_form_follows_its_heading() {
        let was = outline(&[
            (2, "Limits", 5, &["t", "R-1"]),
            (3, "Tests", 20, &[]),
            (2, "Other", 24, &[]),
            (3, "Tests", 28, &["t"]),
        ]);
        let mut n = under(&was, 5);
        n.at = Some(under_line(5, true));
        // Lines added above; its text still there, then gone.
        let moved = outline(&[(2, "Limits", 9, &["t", "R-1"]), (3, "Tests", 24, &[])]);
        let f = follow(&n, moved);
        assert_eq!((f.line(), f.at), (Some(9), Some(under_line(9, true))));
        let bare = outline(&[(2, "Limits", 9, &["R-1"])]);
        assert_eq!(follow(&n, bare).at, Some(under_line(9, false)));
        n.at = Some(Spot::Before("id-R-1".into()));
        let without = outline(&[(2, "Limits", 5, &["t"])]);
        assert_eq!(follow(&n, without).at, Some(under_line(5, false)));
        assert_eq!(follow(&n, was.clone()).at, n.at);
        // Equal headings: as many before it, or told apart alike.
        let tests = under(&was, 28);
        let shifted = outline(&[
            (2, "Limits", 5, &[]),
            (3, "Tests", 7, &[]),
            (2, "Other", 9, &[]),
            (3, "Tests", 11, &[]),
        ]);
        assert_eq!(follow(&tests, shifted).line(), Some(11));
        let one_more = outline(&[
            (2, "Limits", 5, &[]),
            (3, "Tests", 7, &[]),
            (2, "New", 8, &[]),
            (3, "Tests", 9, &[]),
            (2, "Other", 10, &[]),
            (3, "Tests", 12, &[]),
        ]);
        assert_eq!(follow(&tests, one_more).line(), Some(12));
        // The chapters around them change places: under the same one still.
        let swapped = outline(&[
            (2, "Other", 5, &[]),
            (3, "Tests", 7, &["t"]),
            (2, "Limits", 12, &[]),
            (3, "Tests", 15, &[]),
        ]);
        assert_eq!(follow(&tests, swapped).line(), Some(7));
        // Told apart by their lines alone: the one with as many before it.
        let twins = outline(&[(2, "Tests", 5, &[]), (2, "Tests", 9, &[])]);
        let moved = outline(&[(2, "Tests", 9, &[]), (2, "Tests", 13, &[])]);
        assert_eq!(follow(&under(&twins, 9), moved).line(), Some(13));
        // The file missing for a while, and back with other lines: the heading is found
        // again, not whatever stands on its old line.
        let missing = Places {
            file: "reqs/a.md".into(),
            fresh: true,
            ..Default::default()
        };
        let other = under(&was, 24).follow(missing, None);
        let back = outline(&[(2, "Limits", 24, &[]), (2, "Other", 30, &[])]);
        let back = follow(&other, back);
        assert_eq!(
            (back.line(), back.title()),
            (Some(30), "New item under Other".into())
        );
        assert_eq!(back.args()["under"], "Other");
        // One of two left: which one it is cannot be said.
        let lost = follow(&tests, outline(&[(3, "Tests", 7, &[])]));
        assert_eq!((lost.line(), lost.at.clone()), (None, None));
        assert_eq!(lost.gone.as_deref(), Some("The heading Tests (in Other)"));
        assert_eq!(lost.args(), json!({}));
        assert_eq!(words(&lost), ["under Tests"]);
        // Still said, and nothing chosen for the user, at the next change; the end of
        // a document without headings.
        let next = follow(&lost, was.clone());
        assert!(next.gone.is_some() && next.at.is_none());
        let bare = follow(&lost, outline(&[]));
        assert_eq!(words(&bare), ["at the end of a.md"]);
        // Another heading chosen: that one, wherever it goes; none once it is gone too.
        let other = New {
            at: Some(under_line(24, false)),
            ..follow(&lost, was)
        };
        let moved = follow(
            &other,
            outline(&[(2, "New", 3, &[]), (2, "Other", 30, &[])]),
        );
        assert_eq!(moved.at, Some(under_line(30, false)));
        assert_eq!(moved.args()["under"], "Other");
        assert_eq!(follow(&moved, outline(&[(2, "New", 3, &[])])).at, None);
    }

    /// <tyr-item id="db88ccd0-2a61-404e-a314-b54b5e3798c0" type="unittest">
    /// New after offers, in the core's words, after the item, before it, and the end of the
    /// text under its heading where that is elsewhere; it stays with the item and the place
    /// chosen while the file changes, also into another file, and once the item is gone the
    /// headings are offered and nothing chosen. A source file has the place after the item only.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_after_offers_the_places_by_the_item() {
        let o = outline(&[
            (2, "Limits", 5, &["t", "R-1", "R-2"]),
            (2, "Other", 24, &["t"]),
        ]);
        let after = |o: &Outline, n: &str| {
            let ask = Ask::After {
                id: format!("id-{n}"),
                name: n.to_string(),
            };
            New::open(file(o.clone()), ask)
        };
        let n = after(&o, "R-1");
        assert_eq!(n.title(), "New item after R-1");
        let first = ["after R-1", "before R-1"];
        assert_eq!(words(&n)[..2], first);
        assert!(
            words(&n)[2].starts_with("under Limits, after R-2"),
            "{:?}",
            words(&n)
        );
        assert_eq!(n.args(), json!({"after": "id-R-1"}));
        // After the last under its heading: that place once.
        assert!(
            !words(&after(&o, "R-2"))
                .iter()
                .any(|w| w.starts_with("under"))
        );
        assert_eq!(n.near().0[0], "id-R-1");

        // The place chosen under its heading goes with that.
        let chosen = New {
            at: Some(under_line(5, false)),
            ..n.clone()
        };
        let moved = outline(&[(2, "New", 3, &[]), (2, "Limits", 9, &["R-1", "R-2"])]);
        assert_eq!(
            follow(&chosen, moved.clone()).at,
            Some(under_line(9, false))
        );
        assert_eq!(follow(&n, moved).at, n.at);
        let gone = follow(&n, outline(&[(2, "Limits", 5, &["R-2"])]));
        assert_eq!((gone.gone.as_deref(), &gone.at), (Some("R-1"), &None));
        assert_eq!(words(&gone), ["under Limits, after R-2"]);
        assert_eq!(gone.args(), json!({}));
        // Another key: the form names it so.
        let renamed = n.follow(file(o.clone()), Some("R-9"));
        assert_eq!(renamed.title(), "New item after R-9");
        // Its undo brings the place back.
        assert_eq!(follow(&gone, o.clone()).gone, None);

        let code = Places {
            file: "src/a.rs".into(),
            ..Default::default()
        };
        let n = New::open(code.clone(), n.ask);
        assert_eq!(words(&n), ["after R-1"]);
        assert!(n.follow(code.clone(), Some("R-1")).at.is_some());
        assert_eq!(n.follow(code, None).gone.as_deref(), Some("R-1"));
    }

    /// <tyr-item id="fa7a14d0-4097-468b-8392-fbb5d63de3e1" type="unittest">
    /// New downstream in a source file, with nothing said of its start, starts at its end and
    /// offers every place there: after each item and above the code without one, asked for by its line, which follows the
    /// code by its name while the file changes, and is sent with the code seen there; once
    /// that is gone, or the write was refused, the place is asked for again. A
    /// place that names an item has that one's
    /// title behind it, a long one cut; a heading's words get none.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// <tyr-link type="verifies" target="0c06c093-bf24-4ec5-9251-86704bf66bc3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_downstream_in_a_source_file() {
        let source = |line: usize| {
            let chapter = |name: &str, line: usize, item: Option<&str>| Chapter {
                heading: None,
                code: (line > 0).then(|| tyr_core::api::place::Code {
                    name: name.to_string(),
                    from: line,
                    line,
                    text: format!("{name}() {{"),
                    twice: false,
                    test: true,
                    inside: false,
                }),
                parts: (item.into_iter())
                    .map(|n| Held::Item {
                        id: format!("id-{n}"),
                        name: n.to_string(),
                        level: None,
                    })
                    .collect(),
            };
            file(Outline {
                file: "tests/a.rs".into(),
                source: true,
                start: None,
                chapters: vec![
                    chapter("fn a", 4, Some("T-1")),
                    chapter("fn b", line, None),
                    chapter("", 0, None),
                ],
            })
        };
        let ask = Ask::Down {
            id: "id-R-1".into(),
            name: "R-1".into(),
            link: "verifies".into(),
            read: "h".into(),
        };
        let n = New::open(source(9), ask);
        assert_eq!(words(&n), ["after T-1", "above fn b", "at the end of a.rs"]);
        assert_eq!(n.args(), json!({"file": "tests/a.rs"}));
        let above = New {
            at: n.offered().into_iter().nth(1).map(|(at, _)| at),
            ..n
        };
        assert_eq!(
            above.args(),
            json!({"file": "tests/a.rs", "line": 9, "expected": "fn b() {"})
        );
        // Refused, or that code gone: asked for again, whatever else changes.
        let refused = New {
            at: None,
            ..above.clone()
        };
        assert_eq!(refused.follow(source(12), Some("R-1")).at, None);
        assert_eq!(above.follow(source(0), Some("R-1")).at, None);
        // Another file typed, which had no places until it was read: its end, as ever.
        let mut other = above.clone();
        other.file.outline = None;
        assert_eq!(other.follow(source(0), Some("R-1")).at, Some(Spot::End));
        let later = above.follow(source(12), Some("R-1"));
        assert_eq!(
            later.args(),
            json!({"file": "tests/a.rs", "line": 12, "expected": "fn b() {"})
        );

        let title = |n: &str| match n {
            "T-1" => Some("Too hot".to_string()),
            "T-2" => Some("x".repeat(70)),
            _ => None,
        };
        assert_eq!(with_title("after T-1", title), "after T-1 · Too hot");
        assert_eq!(
            with_title("under Limits, after T-1", title),
            "under Limits, after T-1 · Too hot"
        );
        assert_eq!(with_title("under T-1", title), "under T-1");
        assert_eq!(with_title("above fn b", title), "above fn b");
        let long = with_title("before T-2", title);
        assert!(long.ends_with("x…") && long.chars().count() == 73, "{long}");
    }

    /// <tyr-item id="74b444fa-5689-4679-ac2b-8c487a1058fb" type="unittest">
    /// A new item in a document to be named starts in the folder its type's paths name, says
    /// what is wrong with a file while it is typed (outside the project, not one its type may
    /// be in, naming where that may be and which types may), and asks for the title of a
    /// document it makes, sent in the same `create`; it can be started where every type has
    /// `paths` too, and is offered on every page without a document; not of one that is there, nor of a source
    /// file. Its draft goes on wherever it was asked for, one kept before it had a document's title too.
    /// <tyr-link type="verifies" target="48b73bb8-2068-4f84-b378-bfb086bc5b08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_first_document_is_asked_for() {
        let m = json!({
            "files": [{"name": "markdown", "extensions": [".md"]}, {"name": "rust", "extensions": [".rs"]}],
            "items": [
                {"name": "need", "files": ["markdown"], "paths": ["reqs/system/**"]},
                {"name": "plan", "files": [], "paths": ["docs/plan.md"]},
                {"name": "spec", "files": [], "paths": ["reqs/*-spec.md"]},
                {"name": "note", "files": [], "paths": []},
                {"name": "test", "files": ["rust"], "paths": []}
            ]
        });
        assert_eq!(document_types(&m), ["need", "plan", "spec", "note"]);
        // Every type kept to a folder: none may be in just any document.
        let kept = json!({"files": m["files"], "items": [m["items"][0]]});
        assert!(types_for(&kept, DOCUMENT).is_empty());
        assert_eq!(document_types(&kept), ["need"]);
        let starts = include_str!("new_item.rs");
        let starts = &starts[starts.find("fn starts()").unwrap()..];
        assert!(starts[..300].contains("document_types(m)"));
        for page in [
            include_str!("../views/overview.rs"),
            include_str!("../views/document.rs"),
            include_str!("../shell/navigator.rs"),
        ] {
            assert!(page.contains("crate::itemize::start"));
        }
        assert_eq!(start_file_in(&m, "need"), "reqs/system/requirements.md");
        assert_eq!(start_file_in(&m, "plan"), "docs/plan.md");
        assert_eq!(start_file_in(&m, "spec"), "");
        assert_eq!(start_file_in(&m, "note"), "");
        let note = |ty: &str, f: &str| file_note(&m, ty, f);
        for ok in ["reqs/system/a.md", "./reqs/x/../system/A.MD", ""] {
            assert_eq!(note("need", ok), None, "{ok}");
        }
        assert_eq!(note("need", "reqs/system").map(|n| n.1), Some(false));
        assert_eq!(note("need", "reqs/v1.2/").map(|n| n.1), Some(false));
        for out in ["../a.md", "reqs/../../a.md"] {
            assert!(note("need", out).unwrap().0.contains("Outside the project"));
        }
        assert!(note("need", "/tmp/a.md").unwrap().0.contains("within"));
        assert_eq!(
            note("need", "a.md").unwrap().0,
            "No need may be in this file, only in markdown files at reqs/system/**; note may"
        );
        let unknown = "No note may be in this file: tyr reads no items from such a file";
        assert_eq!(note("note", "a.txt"), Some((unknown.to_string(), true)));

        let new = |file: &str, fresh| {
            let file = Places {
                file: file.into(),
                fresh,
                ..Default::default()
            };
            New::open(file, Ask::File)
        };
        let n = new("reqs/system/a.md", true);
        assert!(n.makes_document() && !n.reading());
        assert_eq!(n.args(), json!({"file": "reqs/system/a.md"}));
        assert_eq!(words(&n), ["in a.md, a new file"]);
        assert!(!new("src/a.rs", true).makes_document());
        let unread = new("reqs/system/a.md", false);
        assert!(unread.reading() && !unread.makes_document());
        let there = New::open(file(outline(&[(1, "Needs", 1, &[])])), Ask::File);
        assert!(!there.reading() && !there.makes_document());
        assert!(n.same(&there));
        let a =
            json!({"type": "need", "file": "reqs/a.md", "doc_title": "Our needs", "title": "Dry"});
        assert_eq!(
            command(&a, &|id: &str| id.to_string()),
            "tyr create need reqs/a.md --doc-title 'Our needs' --title Dry"
        );
        let old = json!({"new": n, "page": null, "host": "", "opener": "", "title": "", "text": "",
            "ty": "need", "answered": false, "values": [], "per_item": [], "links": [],
            "file_typed": false, "far": []});
        let old = serde_json::from_value::<Kept>(old).unwrap();
        assert_eq!((old.doc_title.as_str(), old.seen), ("", Default::default()));
        // One downstream of an item: the version it was asked for from is not known.
        let down = json!({"Down": {"id": "i", "name": "S-1", "link": "refines"}});
        let down = serde_json::from_value::<Ask>(down).unwrap();
        assert!(matches!(down, Ask::Down { read, .. } if read.is_empty()));
    }

    /// <tyr-item id="a79abb51-9d3f-459d-9a8d-b9a239db9f32" type="unittest">
    /// New downstream goes to its file's end, named in the core's words, also when the
    /// file is new or a source file, and sends that file.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_downstream_goes_to_the_end_of_its_file() {
        let ask = Ask::Down {
            id: "id-S-1".into(),
            name: "S-1".into(),
            link: "refines".into(),
            read: "h".into(),
        };
        let n = New::open(file(outline(&[(2, "Limits", 5, &["R-1"])])), ask.clone());
        assert_eq!(n.title(), "New item downstream of S-1");
        assert!(words(&n)[0].starts_with("at the end of a.md, under Limits"));
        assert_eq!(n.args(), json!({"file": "reqs/a.md"}));
        let new = Places {
            file: "reqs/new.md".into(),
            fresh: true,
            ..Default::default()
        };
        assert_eq!(
            words(&New::open(new.clone(), ask.clone())),
            ["in new.md, a new file"]
        );
        let code = Places {
            file: "src/a.rs".into(),
            ..Default::default()
        };
        let n = New::open(code, ask);
        assert_eq!(words(&n), ["at the end of a.rs"]);
        assert_eq!(n.follow(new, None).at, Some(Spot::End));
    }

    /// <tyr-item id="b4990909-d211-48e2-b79d-e08021015c31" type="unittest">
    /// The form of a new item in a source file opens where the server says it starts, New after
    /// as New downstream and New item in a file, with every place of the file to choose from;
    /// the place sent is the function shown, with its line as read. It follows that function
    /// when the file changes, wherever a new item would start by then, and is asked for again
    /// once the function is gone or has an item. Another file, or another type, starts anew,
    /// but a place the user chose stays with another type, and a draft keeps the one it had.
    /// Of two that read the same, the one chosen is shown so also after they changed places.
    /// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
    /// <tyr-link type="verifies" target="e0a6abde-56e7-4a0a-845b-d53ec5420ef1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_test_starts_where_the_server_says() {
        use tyr_core::api::place::Code;
        // Functions with their line and item; where a new item starts, for which type.
        let source = |fns: &[(&str, usize, Option<&str>)], start: usize, ty: &str| {
            let mut chapters: Vec<Chapter> = (fns.iter())
                .map(|&(name, line, item)| Chapter {
                    heading: None,
                    code: Some(Code {
                        name: name.to_string(),
                        from: line,
                        line,
                        text: format!("{name}() {{"),
                        twice: false,
                        test: true,
                        inside: false,
                    }),
                    parts: (item.into_iter())
                        .map(|n| Held::Item {
                            id: format!("id-{n}"),
                            name: n.to_string(),
                            level: None,
                        })
                        .collect(),
                })
                .collect();
            chapters.push(Chapter {
                heading: None,
                code: None,
                parts: Vec::new(),
            });
            Places {
                ty: ty.into(),
                ..file(Outline {
                    file: "tests/a.rs".into(),
                    source: true,
                    chapters,
                    start: Some(match start {
                        0 => Spot::End,
                        l => Spot::Line(l),
                    }),
                })
            }
        };
        let (id, name) = ("id-T-1".to_string(), "T-1".to_string());
        let link = "verifies".to_string();
        let after = Ask::After {
            id: id.clone(),
            name: name.clone(),
        };
        let read = String::new();
        let down = Ask::Down {
            id,
            name,
            link,
            read,
        };
        let was = [
            ("fn a", 4, Some("T-1")),
            ("fn b", 9, None),
            ("fn c", 14, None),
        ];
        for ask in [after.clone(), down.clone(), Ask::File] {
            let n = New::open(source(&was, 9, ""), ask.clone());
            assert_eq!(n.at, Some(Spot::Line(9)));
            let all = [
                "after T-1",
                "above fn b",
                "above fn c",
                "at the end of a.rs",
            ];
            assert_eq!(words(&n), all);
            let sent = json!({"file": "tests/a.rs", "line": 9, "expected": "fn b() {"});
            assert_eq!(n.args(), sent);
            // Another function would come first now.
            let more = [
                was[0],
                ("fn new", 7, None),
                ("fn b", 12, None),
                ("fn c", 17, None),
            ];
            let later = n.follow(source(&more, 7, ""), Some("T-1"));
            assert_eq!(later.args()["line"], 12);
            let taken = [was[0], ("fn b", 12, Some("T-2")), was[2]];
            for now in [&taken[..], &[was[0], was[2]][..]] {
                let asked = n.follow(source(now, 14, ""), Some("T-1"));
                assert_eq!(asked.at, None, "{ask:?}");
                assert_eq!(asked.follow(source(now, 14, ""), Some("T-1")).at, None);
            }
        }
        // The item it was asked for from gone: the function shown stays.
        let n = New::open(source(&was, 9, ""), after);
        let gone = n.follow(source(&[("fn a", 4, None), was[1], was[2]], 4, ""), None);
        assert_eq!(
            (gone.at, gone.gone.as_deref()),
            (Some(Spot::Line(9)), Some("T-1"))
        );
        // The file typed, not read yet; then another type.
        let mut typed = New::open(Places::default(), down);
        typed.go_to(Places {
            file: "tests/a.rs".into(),
            ..Default::default()
        });
        // Not written before its places are there: it would go to the end.
        assert!(typed.reading());
        let read = typed.follow(source(&was, 9, "test"), Some("T-1"));
        assert!(!read.reading());
        assert_eq!(read.at, Some(Spot::Line(9)));
        assert_eq!(
            read.follow(source(&was, 0, "part"), Some("T-1")).at,
            Some(Spot::End)
        );
        let chosen = New {
            at: Some(Spot::Line(14)),
            ..read.clone()
        };
        let part = chosen.follow(source(&was, 0, "part"), Some("T-1"));
        assert_eq!(part.at, Some(Spot::Line(14)));
        // Two that read the same change places: the words stay, another of them is chosen.
        let equal = |a: usize, b: usize| {
            let mut now = source(
                &[("fn o", a.min(b), None), ("fn o", a.max(b), None)],
                4,
                "test",
            );
            let codes = now.outline.iter_mut().flat_map(|o| &mut o.chapters);
            for c in codes.filter_map(|c| c.code.as_mut()) {
                c.twice = true;
                c.text = format!("mod {} {{\nfn o() {{", if c.line == a { "a" } else { "b" });
            }
            now
        };
        let n = New {
            at: Some(Spot::Line(14)),
            ..New::open(equal(4, 14), Ask::File)
        };
        let swapped = n.follow(equal(14, 4), None);
        assert_eq!((n.shown().1, swapped.shown().1), (Some(1), Some(0)));
        assert_eq!(n.shown().0, swapped.shown().0);
        // A draft gone on with has the place it was left with: it is read for the same type.
        let left: New = serde_json::from_value(json!(read.to_keep())).unwrap();
        let on = left.follow(source(&was, 14, "test"), Some("T-1"));
        assert_eq!(on.at, Some(Spot::Line(9)));
        let code = include_str!("new_item.rs");
        let go_on = &code[code.find("\nfn go_on(").unwrap()..];
        let go_on = &go_on[..go_on.find("\n}\n").unwrap()];
        assert!(go_on.contains("places_for(&file, k.new.wanted(&k.new.file.ty))"));
    }

    /// <tyr-item id="e620ae7e-31c7-46bd-a555-022c4a25663b" type="unittest">
    /// New downstream offers the types in the order the server gave as the form was opened,
    /// also after a change on disk, with those the model got since last; each type starts in
    /// the file given for it, none without one.
    /// <tyr-link type="verifies" target="dff2ec93-5cb2-42d2-8f64-e4b8b6ce5e31"></tyr-link>
    /// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
    /// </tyr-item>
    #[test]
    fn new_downstream_offers_the_likeliest_first() {
        let ask = Ask::Down {
            id: "id-S-1".into(),
            name: "S-1".into(),
            link: "verifies".into(),
            read: "h".into(),
        };
        let way = |t: &str, l: &str, file: Option<&str>| Way {
            item_type: t.into(),
            link: l.into(),
            down: false,
            file: file.map(str::to_string),
        };
        let n = New {
            ways: vec![
                way("test", "verifies", Some("t.py")),
                way("sw", "refines", Some("sw.md")),
                way("record", "reviews", None),
            ],
            ..New::open(file(outline(&[])), ask)
        };
        let pair = |t: &str, l: &str| (t.to_string(), l.to_string());
        let may = vec![
            pair("record", "reviews"),
            pair("decision", "decides"),
            pair("sw", "refines"),
            pair("test", "verifies"),
        ];
        let n = n.follow(file(outline(&[(2, "Limits", 5, &["R-1"])])), None);
        let types: Vec<String> = n.in_order(may).into_iter().map(|(t, _)| t).collect();
        assert_eq!(types, ["test", "sw", "record", "decision"]);
        assert_eq!(n.down_file("sw"), "sw.md");
        assert_eq!(n.down_file("record"), "");
        assert_eq!(n.down_file("decision"), "");
    }
}
