//! The form that splits an item, as both UIs hold it (ADR 0064): what is shown ([`Shown`]), what
//! was answered ([`Form`]), and from these the two texts, what is still to say, how many reviews
//! come, and the arguments of the write. Pure, so that the browser has it without asking the
//! server, and the same words and results stand in both.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::pieces::{self, Answer, Piece};
use super::{Asked, NewOne, SplitResult, Way, look};
use crate::api::create::CreateResult;
use crate::api::create::like::look::{LikeLook, LookLink};
use crate::api::create::like::split::{as_read, solid};
use crate::api::review::card::{self, Code};
use crate::api::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::users::Listed;
use crate::{Result, markdown};

/// What `POST /api/v1/projects/{project}/ops/split_look` takes: a read for the UIs alone. It
/// answers with [`Shown`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownArgs {
    /// The item to split: its id or key.
    pub item: String,
}

/// A link that is dealt out, with what the person reads to say which part it is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShownLink {
    #[serde(flatten)]
    pub link: Asked,
    /// The text of the item at its other end, and the code below its comment.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<Code>,
    /// How many links it stands for that a review looks at (the same may be written twice), and
    /// how many of them wait for one already.
    pub reviewed: usize,
    pub waiting: usize,
    /// Pointed at the new item, it is one a review looks at.
    pub asks: bool,
}

impl ShownLink {
    /// What its item is called, by its title where it has no key.
    pub fn name(&self) -> String {
        called(&self.link.from)
    }

    /// One of the item's own as it is written there: `refines → SYS-2`.
    pub fn words(&self) -> String {
        format!("{} → {}", self.link.link_type, self.link.from.full_name())
    }

    /// The same with the title: `refines → SYS-2 Stop the fan`.
    pub fn whole(&self) -> String {
        format!("{} {}", self.words(), self.link.from.title)
    }

    fn own(&self) -> bool {
        self.link.way != Way::To
    }

    /// Nobody has to say anything of it: both keep it, as an item like another has its links,
    /// and Review asks about each later.
    pub fn at_both(&self) -> bool {
        self.link.way == Way::Up && self.link.review
    }

    /// The same link has the same, whatever became of the item at its other end.
    fn key(&self) -> (LinkKey<'_>, bool) {
        (key_of(&self.link.link_type, &self.link.from), self.own())
    }
}

/// A link's type, and the id and project of the item at its other end.
type LinkKey<'a> = (&'a str, &'a str, Option<&'a str>);

fn key_of<'a>(link_type: &'a str, to: &'a ItemSummary) -> LinkKey<'a> {
    (link_type, &to.id, to.project.as_deref())
}

/// What an item is called in a sentence: by its title where it has no key.
pub(super) fn called(s: &ItemSummary) -> String {
    match (&s.key, s.title.is_empty()) {
        (None, false) => format!("“{}”", s.title),
        _ => s.full_name(),
    }
}

/// What the form shows of an item before a split.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shown {
    /// What the new item takes of it, and its hash.
    pub like: LikeLook,
    /// Its text with its title, as it is read.
    pub text: String,
    /// The item's own links upstream, where there are two or more, those downstream, and the
    /// links to it.
    pub links: Vec<ShownLink>,
    /// The items of other projects that link to it, whose links stay; how many of those links a
    /// review looks at, and how many wait for one.
    pub elsewhere: Vec<ItemSummary>,
    pub elsewhere_reviewed: usize,
    pub elsewhere_waiting: usize,
    /// The same of the links it has itself that are not among `links`.
    #[serde(default)]
    pub own_reviewed: usize,
    #[serde(default)]
    pub own_waiting: usize,
}

/// `2 links stay, 1 leads to both`: each number with what one and what more of them do; `None`
/// without any.
fn counted_links(all: [(usize, String, String); 3]) -> Option<String> {
    let mut out: Vec<String> = Vec::new();
    for (n, one, more) in all.into_iter().filter(|(n, ..)| *n > 0) {
        let what = if out.is_empty() {
            links(n)
        } else {
            n.to_string()
        };
        out.push(format!("{what} {}", if n == 1 { one } else { more }));
    }
    (!out.is_empty()).then(|| out.join(", "))
}

/// What a form shows before the split of `item`; the project stays as it is.
pub fn shown(ws: &Workspace, item: &str) -> Result<Shown> {
    let l = look(ws, item)?;
    let i = ws.resolve(&l.item.id)?;
    let dealt = super::own::dealt(ws, i);
    let own: Vec<(&str, ItemRef)> = (dealt.iter())
        .map(|d| (d.link.link_type.as_str(), d.to))
        .collect();
    let dealt_out: HashSet<(&str, ItemRef)> = own.iter().copied().collect();
    let (w, me) = (ws.snapshot().world(), ItemRef::local(i));
    let listed = Listed::new(&w);
    let reviewed = |of: &dyn Fn(ItemRef, &str) -> bool| {
        let (mut all, mut waiting) = (0, 0);
        for e in w.edges(me).iter().filter(|e| !e.outgoing) {
            let other = w.item(e.other);
            if other.obsolete || !of(e.other, &other.links[e.link].link_type) {
                continue;
            }
            if crate::review::edge_review(&w, me, e).is_some() {
                all += 1;
                waiting += usize::from(crate::review::edge_word(&w, me, e).is_some());
            }
        }
        (all, waiting)
    };
    // The reviews of its own links, by type and target.
    let own_reviews = super::own::reviews(ws, i);
    let mut counts: HashMap<(&str, ItemRef), (usize, usize)> = HashMap::new();
    let (mut own_reviewed, mut own_waiting) = (0, 0);
    for (t, to, waits) in &own_reviews {
        let at = (t.as_str(), *to);
        let of = counts.entry(at).or_default();
        *of = (of.0 + 1, of.1 + usize::from(*waits));
        if !dealt_out.contains(&at) {
            own_reviewed += 1;
            own_waiting += usize::from(*waits);
        }
    }
    let links = l.links.into_iter().enumerate().map(|(k, link)| {
        // The own ones come first, as they were dealt.
        let from = match own.get(k) {
            Some((_, to)) => *to,
            None => ItemRef::local(ws.resolve(&link.from.id)?),
        };
        let it = w.item(from);
        let ours = |t: &str, r: ItemRef| r == from && t == link.link_type;
        let ((reviewed, waiting), allowed) = match link.way {
            Way::To => {
                let one = it.links.iter().find(|x| x.link_type == link.link_type);
                let allowed = one.is_none_or(|x| {
                    crate::review::not_reviewable(ws.project(), it, x, ws.item(i)).is_none()
                });
                (reviewed(&|r, t| ours(t, r)), allowed)
            }
            _ => {
                let at = (link.link_type.as_str(), from);
                let of = counts.get(&at).copied().unwrap_or_default();
                (of, listed.sees(from.project))
            }
        };
        // Its code is only shown: a file that cannot be read now is said by the write.
        let member = w.member(from.project).expect("a ref to a loaded project");
        let below = crate::edit::text_below(&member.project.model, &it.path, &it.id);
        Ok(ShownLink {
            text: match crate::api::heading_and_rest(&it.data) {
                Some((_, rest, _)) => rest.trim().to_string(),
                None => it.data.trim().to_string(),
            },
            code: below.ok().flatten().as_ref().and_then(card::code),
            asks: link.review && allowed,
            reviewed,
            waiting,
            link,
        })
    });
    let links = links.collect::<Result<Vec<_>>>()?;
    let (elsewhere_reviewed, elsewhere_waiting) =
        reviewed(&|r, _| !r.is_local() && listed.sees(r.project));
    let mut like = crate::api::create::like::look::look(ws, &l.item.id)?;
    // Those asked about are not left out.
    let asked: HashSet<String> = dealt.iter().map(|d| d.link.words()).collect();
    let name = |x: &str| x.rsplit_once(" (").map_or(x, |(name, _)| name).to_string();
    like.left_out.retain(|x| !asked.contains(&name(x)));
    Ok(Shown {
        like,
        text: l.text,
        links,
        elsewhere: l.elsewhere,
        elsewhere_reviewed,
        elsewhere_waiting,
        own_reviewed,
        own_waiting,
    })
}

/// A form that splits an item: what it shows, and what was answered in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Form {
    pub shown: Shown,
    /// What was said of each piece of the text ([`Form::pieces`]).
    pub given: Vec<Option<Answer>>,
    /// The text the item keeps, and the new one's, where they were edited: no answer of a piece
    /// changes them then.
    #[serde(default)]
    pub kept: Option<String>,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub title: String,
    /// The fields of the new item that were given, by name.
    #[serde(default)]
    pub fields: BTreeMap<String, String>,
    /// What was said of each link of [`Shown::links`].
    pub links: Vec<Option<Answer>>,
    /// One item per piece in place of a single new one ([`Form::ones`]).
    #[serde(default)]
    pub each: bool,
    /// Their titles, and texts where these were edited, by piece; kept while the piece stays.
    #[serde(default)]
    pub own: BTreeMap<usize, NewOne>,
    /// Which of them each link is about, by piece.
    #[serde(default)]
    of: Vec<BTreeSet<usize>>,
    /// What changed on disk under an answer, until somebody has read it ([`Form::go_on`]).
    #[serde(default)]
    pub changed: Vec<String>,
}

/// `text` on one line, at most `n` characters of it.
pub fn short(text: &str, n: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match line.char_indices().nth(n) {
        Some((at, _)) => format!("{}…", line[..at].trim_end()),
        None => line,
    }
}

/// How the item's own links are dealt out, after a sentence: empty where none was asked about.
/// `go`, `goes`: where one, and more of them, went; `all`: who has the others.
fn own_dealt([stay, went, both]: [usize; 3], go: &str, goes: &str, all: &str) -> String {
    let said = counted_links([
        (stay, "stays".into(), "stay".into()),
        (went, go.into(), goes.into()),
        (both, format!("is at {all}"), format!("are at {all}")),
    ]);
    said.map_or(String::new(), |s| format!(" Its own: {s}."))
}

/// `1 link` or `2 links`.
fn links(n: usize) -> String {
    format!("{n} link{}", if n == 1 { "" } else { "s" })
}

impl Form {
    pub fn new(shown: Shown) -> Form {
        Form {
            given: vec![None; pieces::pieces(&shown.text).len()],
            links: vec![None; shown.links.len()],
            each: false,
            own: BTreeMap::new(),
            of: vec![BTreeSet::new(); shown.links.len()],
            shown,
            kept: None,
            text: None,
            title: String::new(),
            fields: BTreeMap::new(),
            changed: Vec::new(),
        }
    }

    /// What the item is called.
    pub fn name(&self) -> String {
        self.shown.like.item.name()
    }

    /// Whether anything was answered or typed: what is thrown away by closing it.
    pub fn answered(&self) -> bool {
        self.given.iter().chain(&self.links).any(Option::is_some)
            || self.kept.is_some()
            || self.text.is_some()
            || !self.title.trim().is_empty()
            || (self.own.values()).any(|o| o.text.is_some() || !o.title.trim().is_empty())
            || !self.fields.is_empty()
    }

    pub fn pieces(&self) -> Vec<Piece> {
        pieces::pieces(&self.shown.text)
    }

    /// The answer of every piece, those not given too.
    pub fn answers(&self) -> Vec<Answer> {
        pieces::answers(&self.pieces(), &self.given)
    }

    /// Give piece `k` an answer. A link that was about a new item which is none any more is asked
    /// about again.
    pub fn give(&mut self, k: usize, answer: Answer) {
        if let Some(given) = self.given.get_mut(k) {
            *given = Some(answer);
        }
        self.settle();
    }

    /// The pieces that get an item each, in the order of the text; none where one new item gets
    /// all.
    pub fn ones(&self) -> Vec<usize> {
        match self.each {
            true => pieces::ones(&self.pieces(), &self.answers()),
            false => Vec::new(),
        }
    }

    /// One item per piece, or one for all. A link given to the new one is asked about again where
    /// there are several.
    pub fn set_each(&mut self, each: bool) {
        if self.each == each {
            return;
        }
        self.each = each;
        let ones = self.ones();
        let links = self.links.iter_mut().zip(&mut self.of);
        for ((answer, of), l) in links.zip(&self.shown.links) {
            of.clear();
            // Not asked about while each piece gets one ([`Form::asks`]): kept for after it.
            if l.at_both() {
                continue;
            }
            if each && answer.is_some_and(Answer::goes) {
                match ones.as_slice() {
                    [one] => drop(of.insert(*one)),
                    _ => *answer = None,
                }
            }
        }
    }

    /// Whether link `k` is asked about: with one item per piece all have the links upstream, each
    /// to be reviewed.
    pub fn asks(&self, k: usize) -> bool {
        !(self.each && self.shown.links.get(k).is_some_and(ShownLink::at_both))
    }

    /// What holds for link `k`: what was said, or that both have it where nobody has to say.
    pub fn said(&self, k: usize) -> Option<Answer> {
        let both = self.shown.links.get(k)?.at_both().then_some(Answer::Both);
        self.links[k].filter(|_| self.asks(k)).or(both)
    }

    /// Every link, by its place, with [`Form::said`] of it.
    fn sayings(&self) -> impl Iterator<Item = (usize, &ShownLink, Option<Answer>)> {
        (self.shown.links.iter().enumerate()).map(|(k, l)| (k, l, self.said(k)))
    }

    /// Links about items that are none any more are not answered.
    fn settle(&mut self) {
        self.of.resize(self.links.len(), BTreeSet::new());
        if !self.each {
            return;
        }
        let ones = self.ones();
        for (answer, of) in self.links.iter_mut().zip(&mut self.of) {
            if of.iter().any(|k| !ones.contains(k)) {
                of.clear();
                *answer = None;
            }
        }
    }

    /// Whether link `k` was said to be about the item of piece `one`, or, `None`, about what the
    /// item keeps.
    pub fn is_about(&self, k: usize, one: Option<usize>) -> bool {
        match one {
            None => self.said(k).is_some_and(Answer::stays),
            Some(one) => self.of.get(k).is_some_and(|of| of.contains(&one)),
        }
    }

    /// Say that ([`Form::is_about`]), or take it back: with none of them left, nothing is said.
    pub fn about(&mut self, k: usize, one: Option<usize>, is: bool) {
        let ones = self.ones();
        let mut stays = self.is_about(k, None);
        let (Some(answer), Some(of)) = (self.links.get_mut(k), self.of.get_mut(k)) else {
            return;
        };
        match one {
            None => stays = is,
            Some(one) if is && ones.contains(&one) => drop(of.insert(one)),
            Some(one) => drop(of.remove(&one)),
        }
        *answer = match (stays, of.is_empty()) {
            (true, true) => Some(Answer::Stays),
            (true, false) => Some(Answer::Both),
            (false, false) => Some(Answer::New),
            (false, true) => None,
        };
    }

    /// Link `k` is about every one of the parts.
    pub fn about_all(&mut self, k: usize) {
        self.about(k, None, true);
        for one in self.ones() {
            self.about(k, Some(one), true);
        }
    }

    /// The text of the item that piece `one` gets, below its title.
    pub fn takes_of(&self, one: usize) -> String {
        let own = self.own.get(&one).and_then(|o| o.text.clone());
        own.unwrap_or_else(|| self.dealt_to(one))
    }

    fn dealt_to(&self, one: usize) -> String {
        let all = self.pieces();
        let answers = pieces::alone(&all, &self.answers(), one);
        pieces::deal(&self.shown.text, &all, &answers).1
    }

    /// The text of that item as somebody left it: the dealt one is none of theirs.
    pub fn edit_of(&mut self, one: usize, text: String) {
        let own = (text.trim() != self.dealt_to(one).trim()).then_some(text);
        self.own.entry(one).or_default().text = own;
    }

    pub fn title_of(&self, one: usize) -> &str {
        self.own.get(&one).map_or("", |o| &o.title)
    }

    pub fn set_title_of(&mut self, one: usize, title: String) {
        self.own.entry(one).or_default().title = title;
    }

    /// The texts of the new items, each with what a sentence calls it.
    fn new_texts(&self) -> Vec<(String, String)> {
        match self.each {
            false => vec![("The new one".into(), self.takes())],
            true => (self.ones().into_iter().enumerate())
                .map(|(n, k)| (format!("New item {}", n + 1), self.takes_of(k)))
                .collect(),
        }
    }

    /// Start the pieces that a selection in the text touches on the new item: its letters
    /// `from..to`, counted from the start of the text below its title. `letters`: how many a
    /// piece has as it is shown, without the signs of Markdown.
    pub fn select(&mut self, from: usize, to: usize, letters: &dyn Fn(&str) -> usize) {
        let mut at = 0;
        for (p, given) in self.pieces().iter().zip(&mut self.given) {
            let end = at + letters(&self.shown.text[p.range.clone()]);
            if from < end && at < to {
                *given = Some(Answer::New);
            }
            at = end;
        }
    }

    /// The two texts as dealt, without what was edited.
    fn dealt(&self) -> (String, String) {
        pieces::deal(&self.shown.text, &self.pieces(), &self.answers())
    }

    /// The text the item keeps, below its title.
    pub fn keeps(&self) -> String {
        self.kept.clone().unwrap_or_else(|| self.dealt().0)
    }

    /// The text of the new item, below its title.
    pub fn takes(&self) -> String {
        self.text.clone().unwrap_or_else(|| self.dealt().1)
    }

    /// The text of one of the two as somebody left it: the dealt one is none of theirs.
    pub fn edit(&mut self, new: bool, text: String) {
        let (kept, dealt) = self.dealt();
        let was = if new { dealt } else { kept };
        let own = (text.trim() != was.trim()).then_some(text);
        *(if new { &mut self.text } else { &mut self.kept }) = own;
    }

    /// The heading that is the item's title, as it stands in its text.
    fn heading(&self) -> String {
        let first = markdown::headings(&self.shown.text).into_iter().next();
        first.map_or(String::new(), |h| h.2)
    }

    /// The words of the item that stand in neither text now; none where nobody edited one.
    pub fn gone(&self) -> Vec<String> {
        let ones = self.ones();
        let edited = match self.each {
            true => ones
                .iter()
                .any(|k| self.own.get(k).is_some_and(|o| o.text.is_some())),
            false => self.text.is_some(),
        };
        if self.kept.is_none() && !edited {
            return Vec::new();
        }
        let kept = format!("{}\n\n{}", self.heading(), self.keeps());
        let new = match self.each {
            false => format!("{}\n\n{}", self.title, self.takes()),
            true => (ones.iter())
                .map(|k| format!("{}\n\n{}\n\n", self.title_of(*k), self.takes_of(*k)))
                .collect(),
        };
        pieces::gone(&self.shown.text, &kept, &new)
    }

    /// What to know of the two texts, in lines: the words that are gone, a lead-in without its
    /// list.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        let gone = self.gone();
        if !gone.is_empty() {
            let words: Vec<String> = gone.iter().map(|g| format!("“{g}”")).collect();
            out.push(format!("Neither has these words now: {}", words.join(", ")));
        }
        let mut texts = vec![(self.name(), self.keeps())];
        texts.extend(self.new_texts());
        for (whose, text) in texts {
            if let Some(led) = pieces::leads_nothing(&self.shown.text, &text) {
                out.push(format!("{whose} has “{led}” without the list it led"));
            }
        }
        out
    }

    /// The parts that would have none of the item's own links of a type, once all of these are
    /// said: `SW-1 would have no refines link`.
    pub fn lacks(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        for l in self.shown.links.iter().filter(|l| l.own()) {
            let t = l.link.link_type.as_str();
            if seen.contains(&t) {
                continue;
            }
            seen.push(t);
            let of: Vec<_> = self
                .sayings()
                .filter(|x| x.1.own() && x.1.link.link_type == t)
                .collect();
            let none = |takes: &dyn Fn(usize, Answer) -> bool| {
                (of.iter()).all(|(k, _, a)| a.is_some_and(|a| !takes(*k, a)))
            };
            let mut says = |whose: &str| out.push(format!("{whose} would have no {t} link"));
            // One that is not asked about stays.
            let more = |x: &String| x.starts_with(&format!("{t} → "));
            if none(&|_, a| a.stays()) && !self.shown.like.left_out.iter().any(more) {
                says(&self.name());
            }
            match self.each {
                false if none(&|_, a| a.goes()) => says("The new one"),
                false => {}
                true => (self.ones().into_iter().enumerate())
                    .filter(|(_, one)| none(&|k, _| !self.asks(k) || self.is_about(k, Some(*one))))
                    .for_each(|(n, _)| says(&format!("New item {}", n + 1))),
            }
        }
        out
    }

    /// `1 of 4 still to say`, or that all are said; `None` where nothing has to be said.
    pub fn to_say(&self) -> Option<String> {
        let all = self.shown.links.iter().filter(|l| !l.at_both()).count();
        let open = self.open().count();
        match (all, open) {
            (0, _) => None,
            (_, 0) => Some(format!("All {all} said").replace("All 1 said", "Said")),
            _ => Some(format!("{open} of {all} still to say")),
        }
    }

    /// The links nobody answered for.
    fn open(&self) -> impl Iterator<Item = &ShownLink> {
        self.sayings().filter(|x| x.2.is_none()).map(|x| x.1)
    }

    /// What is still to do about the two texts first.
    pub fn waits_for_text(&self) -> Option<String> {
        let name = self.name();
        if !self.changed.is_empty() {
            return Some("Read what changed on disk first".into());
        }
        let new = self.new_texts();
        if new.iter().all(|(_, t)| t.trim().is_empty()) {
            return Some(match self.each {
                true => "Say which pieces get an item of their own first".into(),
                false => "Say what goes to the new one first".into(),
            });
        }
        if let Some((whose, _)) = new.iter().find(|(_, t)| t.trim().is_empty()) {
            return Some(format!("{whose} has no text: write it first"));
        }
        if self.keeps().trim().is_empty() {
            return Some(format!(
                "{name} would keep nothing but its title: say what stays"
            ));
        }
        let all = self.pieces();
        let answers = self.answers();
        let reads = |answers: &[Answer], takes: fn(Answer) -> bool, text: &str| {
            pieces::reads_as(&self.shown.text, &all, answers, takes, text)
        };
        let otherwise = |whose: &str| {
            format!(
                "The text of {whose} would read otherwise, its parts beside each other: edit it first"
            )
        };
        if self.kept.is_none() && !reads(&answers, Answer::stays, &self.keeps()) {
            return Some(otherwise(&name));
        }
        if !self.each {
            let wrong = self.text.is_none() && !reads(&answers, Answer::goes, &self.takes());
            return wrong.then(|| otherwise("the new one"));
        }
        (self.ones().into_iter().enumerate()).find_map(|(n, k)| {
            let edited = self.own.get(&k).is_some_and(|o| o.text.is_some());
            let alone = pieces::alone(&all, &answers, k);
            (!edited && !reads(&alone, Answer::goes, &self.takes_of(k)))
                .then(|| otherwise(&format!("new item {}", n + 1)))
        })
    }

    /// Why it cannot be split yet: what is to do first. `missing`: the fields that still need a
    /// value, by the names the UI shows.
    pub fn waits(&self, missing: &[String]) -> Option<String> {
        if let Some(why) = self.waits_for_text() {
            return Some(why);
        }
        let mut give: Vec<String> = Vec::new();
        if !self.each && self.title.trim().is_empty() {
            give.push("Title".into());
        }
        let untitled = self.ones().into_iter().enumerate();
        let untitled = untitled.filter(|(_, k)| self.title_of(*k).trim().is_empty());
        give.extend(untitled.map(|(n, _)| format!("Title {}", n + 1)));
        give.extend(missing.iter().cloned());
        if !give.is_empty() {
            return Some(format!("Give {} first", give.join(", ")));
        }
        self.waits_for_links()
    }

    /// The links to be answered for, of a type nothing would ask about later.
    pub fn waits_for_links(&self) -> Option<String> {
        let open = self.open().filter(|l| !l.link.review).count();
        (open > 0).then(|| {
            let is = if open == 1 { "is" } else { "are" };
            format!(
                "Say which part {} {is} about: nothing will ask later",
                links(open)
            )
        })
    }

    /// Whether the item's own text is another after the split, not only given to both: as a
    /// review counts it, without the spaces at line ends, blank lines and names of references.
    fn changes_it(&self) -> bool {
        let stays = vec![Answer::Stays; self.given.len()];
        let (whole, _) = pieces::deal(&self.shown.text, &self.pieces(), &stays);
        let counted = |t: &str| crate::refs::without_contents(&as_read(t)).into_owned();
        counted(&self.keeps()) != counted(&whole)
    }

    /// How many links will need a review: of those to the two items, and from them, as
    /// [`SplitResult::to_review`] counts them.
    pub fn to_review(&self) -> usize {
        let changed = self.changes_it();
        let old = |all: usize, waiting: usize| if changed { all } else { waiting };
        let made = if self.each { self.ones().len() } else { 1 };
        let of_link = |(k, l, a): (usize, &ShownLink, Option<Answer>)| {
            let a = a.unwrap_or_default();
            let to = match self.asks(k) {
                true => self.of.get(k).map_or(0, BTreeSet::len).max(1),
                false => made,
            };
            let stays = if a.stays() {
                old(l.reviewed, l.waiting)
            } else {
                0
            };
            stays + if a.goes() && l.asks { to } else { 0 }
        };
        let s = &self.shown;
        self.sayings().map(of_link).sum::<usize>()
            + old(s.elsewhere_reviewed, s.elsewhere_waiting)
            + old(s.own_reviewed, s.own_waiting)
            + match self.asks_up() {
                true => 0,
                false => made * s.like.links.iter().filter(|l| l.review).count(),
            }
    }

    /// Whether the links upstream are dealt out: with a single one all have it.
    fn asks_up(&self) -> bool {
        self.shown.links.iter().any(|l| l.link.way == Way::Up)
    }

    /// What the new item takes of the item: its links as they are dealt out by now.
    pub fn takes_like(&self) -> LikeLook {
        let mut like = self.shown.like.clone();
        like.links.retain(|x| {
            let k = self.dealt_at(x);
            k.is_none_or(|k| self.said(k).is_some_and(Answer::goes))
        });
        like
    }

    /// Its links upstream, where they stand and what becomes of them; `None` without any.
    pub fn links_taken(&self) -> Option<String> {
        let mut like = self.shown.like.clone();
        let all = like.links.len();
        like.links
            .retain(|x| !self.dealt_at(x).is_some_and(|k| self.asks(k)));
        let have = if self.each { "All" } else { "Both" };
        let mut out = Vec::new();
        if !like.links.is_empty() {
            out.push(format!("{have} have {}.", like.taken_links()));
        }
        if like.links.len() < all {
            out.push("Its links: say below which part keeps each.".into());
        }
        (!out.is_empty()).then(|| out.join(" "))
    }

    /// Which of the links that are dealt out the link `x` of the item is.
    fn dealt_at(&self, x: &LookLink) -> Option<usize> {
        self.shown.links.iter().position(|l| {
            let l = &l.link;
            l.way == Way::Up && key_of(&l.link_type, &l.from) == key_of(&x.link_type, &x.to)
        })
    }

    /// How the links are dealt out, the new one called `new`: `2 links stay, 1 goes to SW-19,
    /// 1 leads to both.` One not answered stays.
    pub fn deals(&self, new: &str) -> String {
        let (mut to, mut own) = ([0; 3], [0; 3]);
        for (_, l, a) in self.sayings() {
            let of = if l.own() { &mut own } else { &mut to };
            of[a.unwrap_or_default() as usize] += 1;
        }
        let [stay, go, both] = to;
        let (new, all) = match self.each {
            true => ("new ones", format!("{} and new ones", self.name())),
            false => (new, "both".into()),
        };
        let said = counted_links([
            (stay, "stays".into(), "stay".into()),
            (go, format!("goes to {new}"), format!("go to {new}")),
            (both, format!("leads to {all}"), format!("lead to {all}")),
        ]);
        let said = said.map_or(format!("Nothing links to {}.", self.name()), |s| s + ".");
        said + &own_dealt(
            own,
            &format!("goes to {new}"),
            &format!("go to {new}"),
            &all,
        )
    }

    /// What comes of it, beside the button: the reviews, and the links not answered.
    pub fn comes(&self) -> String {
        let mut out = match self.to_review() {
            0 => "No link will need a review.".to_string(),
            n => format!("{} will need a review.", links(n)),
        };
        let open = self.open().count();
        if open > 0 {
            let (is, stay) = if open == 1 {
                ("is", "it stays")
            } else {
                ("are", "they stay")
            };
            // Its text as it was, a review of it holds.
            let review = if self.changes_it() { ", to review" } else { "" };
            out.push_str(&format!(
                " {} {is} not given: {stay} at {}{review}.",
                links(open),
                self.name()
            ));
        }
        out
    }

    /// What links to the item that cannot be written from here.
    pub fn elsewhere(&self) -> Option<String> {
        let (s, name) = (&self.shown, self.name());
        let mut out = Vec::new();
        if !s.elsewhere.is_empty() {
            let from: Vec<String> = s.elsewhere.iter().map(ItemSummary::full_name).collect();
            out.push(format!(
                "Links from other projects stay at {name}: {}.",
                from.join(", ")
            ));
        }
        if !s.like.unavailable.is_empty() {
            let projects = crate::users::in_unavailable(&s.like.unavailable);
            out.push(format!("Links to {name} may also be {projects}."));
        }
        (!out.is_empty()).then(|| out.join(" "))
    }

    /// The arguments of the write ([`super::SplitArgs`]), the new item right after the old one.
    pub fn args(&self) -> Value {
        let item = &self.shown.like.item.id;
        let mut new = json!({"after": item, "fields": self.fields});
        if !self.each {
            new["title"] = json!(self.title.trim());
        }
        if let Some(text) = self.text.as_ref().filter(|_| !self.each) {
            new["text"] = json!(text);
        }
        let ones = self.ones();
        let each: Vec<NewOne> = (ones.iter())
            .map(|k| NewOne {
                title: self.title_of(*k).trim().to_string(),
                text: self.own.get(k).and_then(|o| o.text.clone()),
            })
            .collect();
        let links: Vec<Value> = (self.shown.links.iter().zip(&self.links).enumerate())
            .map(|(k, (l, a))| {
                let about = |one: &usize| self.is_about(k, Some(*one));
                let of: Vec<usize> = (0..ones.len()).filter(|&n| about(&ones[n])).collect();
                json!({
                    "from": l.link.from.id,
                    "project": l.link.from.project,
                    "own": l.own(),
                    "link_type": l.link.link_type,
                    "expected": l.link.hash,
                    "answer": a.filter(|_| self.asks(k)),
                    "of": of,
                })
            })
            .collect();
        json!({
            "item": item,
            "expected": self.shown.like.hash,
            "answers": self.answers(),
            "kept": self.kept,
            "new": new,
            "each": each,
            "links": links,
        })
    }

    /// Follow the project as it is `now`: what nobody answered is as the item is now, an answer
    /// goes with the piece or link it was given for, and one whose piece or link is another by
    /// now is asked for again and said, so that nothing is written on what nobody has read.
    pub fn follow(&mut self, now: Shown) {
        if now == self.shown {
            return;
        }
        let name = now.like.item.name();
        let mut said = Vec::new();
        let was = std::mem::replace(&mut self.shown, now);
        if was.text != self.shown.text {
            let of = |text: &str| -> Vec<String> {
                (pieces::pieces(text).into_iter())
                    .map(|p| text[p.range].to_string())
                    .collect()
            };
            let (old, new) = (of(&was.text), of(&self.shown.text));
            let mut given = vec![None; new.len()];
            let mut taken = vec![false; new.len()];
            let mut went = BTreeMap::new();
            for (was, (text, answer)) in old.iter().zip(&self.given).enumerate() {
                let at = (0..new.len()).find(|&k| !taken[k] && solid(&new[k]) == solid(text));
                match at {
                    Some(k) => {
                        (given[k], taken[k]) = (*answer, true);
                        went.insert(was, k);
                    }
                    None if answer.is_some() => said.push(format!(
                        "“{}” is no longer in {name}: say again what goes",
                        short(text, 60)
                    )),
                    None => {}
                }
            }
            self.given = given;
            for of in &mut self.of {
                // One that is gone is none of the new items: asked again below.
                *of = (of.iter())
                    .map(|k| went.get(k).copied().unwrap_or(usize::MAX))
                    .collect();
            }
            let mut own = BTreeMap::new();
            for (k, o) in std::mem::take(&mut self.own) {
                match went.get(&k) {
                    Some(k) => drop(own.insert(*k, o)),
                    None if o == NewOne::default() => {}
                    None => said.push(match &o.text {
                        Some(t) => format!("Gone with its piece: “{}”, {t}", o.title),
                        None => format!("Gone with its piece: the title “{}”", o.title),
                    }),
                }
            }
            self.own = own;
            let new = self.text.is_some() || self.own.values().any(|o| o.text.is_some());
            for (edited, whose) in [
                (self.kept.is_some(), "what it keeps"),
                (new, "the new text"),
            ] {
                if edited {
                    said.push(format!(
                        "The text of {name} changed after you edited {whose}: read both again"
                    ));
                }
            }
        }
        let mut places = HashMap::new();
        for (k, l) in was.links.iter().enumerate() {
            places.entry(l.key()).or_insert(k);
        }
        // Those upstream that the new item took of it, asked about or not, and takes now.
        let taken = |x: &Shown| -> HashSet<(String, String, Option<String>)> {
            let key = |l: &LookLink| {
                let to = &l.to;
                (l.link_type.clone(), to.id.clone(), to.project.clone())
            };
            x.like.links.iter().map(key).collect()
        };
        let had = |all: &HashSet<_>, (t, id, project): LinkKey| {
            let at: (String, String, Option<String>) =
                (t.into(), id.into(), project.map(str::to_string));
            all.contains(&at)
        };
        let (took, takes) = (taken(&was), taken(&self.shown));
        let mut answers = Vec::new();
        let mut about = Vec::new();
        for l in &self.shown.links {
            let before = places.get(&l.key()).copied();
            let who = l.name();
            let of = before.and_then(|k| self.of.get(k)).cloned();
            about.push(of.unwrap_or_default());
            answers.push(match before {
                Some(k) if was.links[k].link.hash == l.link.hash => self.links[k],
                Some(k) => {
                    if self.links[k].is_some() {
                        said.push(format!("{who} changed: say again which part it is about"));
                    }
                    None
                }
                None => {
                    // Read by a tyr that did not ask about it, or a single one before.
                    let of = l.words();
                    let stayed = || {
                        let left = format!("{of} (downstream)");
                        l.link.way == Way::Down && was.like.left_out.contains(&left)
                    };
                    match l.own() {
                        true if had(&took, l.key().0) || stayed() => {}
                        true => said.push(format!("{name} has {of} now too")),
                        false => said.push(format!("{who} links to {name} now too")),
                    }
                    None
                }
            });
        }
        let now: HashSet<_> = self.shown.links.iter().map(ShownLink::key).collect();
        let left_out: HashMap<&str, &String> = (self.shown.like.left_out.iter())
            .filter_map(|x| Some((x.rsplit_once(" (")?.0, x)))
            .collect();
        // What became of a link of the item that is not among them any more.
        let became = |t: &str, to: &ItemSummary| {
            let of = format!("{t} → {}", to.full_name());
            // One that leads to nothing is named by what is written there: its id or its key.
            let written = [Some(&to.id), to.key.as_ref()];
            let lost = written.into_iter().flatten().any(|x| {
                let x = format!("{t} → {} (not found)", crate::scan::short_id(x));
                self.shown.like.left_out.contains(&x)
            });
            match left_out.get(of.as_str()) {
                Some(left) => format!("{left} stays at {name}"),
                None if lost => format!("{of} stays at {name}: its item is not found"),
                None => format!("{name} no longer has {of}"),
            }
        };
        for (l, a) in was.links.iter().zip(&self.links) {
            if a.is_none() || now.contains(&l.key()) {
                continue;
            }
            match l.link.way {
                Way::To => said.push(format!("{} no longer links to {name}", l.name())),
                Way::Down => said.push(became(&l.link.link_type, &l.link.from)),
                Way::Up if had(&takes, l.key().0) => {
                    said.push(format!("{} is the only one left: both have it", l.words()));
                }
                Way::Up => {}
            }
        }
        // Both were to have these, or one by an answer: said also where nobody was asked.
        for x in &was.like.links {
            if !had(&takes, key_of(&x.link_type, &x.to)) {
                said.push(became(&x.link_type, &x.to));
            }
        }
        for x in &self.shown.like.links {
            let at = key_of(&x.link_type, &x.to);
            if !had(&took, at) && !now.contains(&(at, true)) {
                said.push(format!(
                    "{name} has {} → {} now too",
                    x.link_type,
                    x.to.full_name()
                ));
            }
        }
        for (of, _) in about.iter_mut().zip(&answers).filter(|(_, a)| a.is_none()) {
            of.clear();
        }
        self.links = answers;
        self.of = about;
        self.settle();
        for s in said {
            if !self.changed.contains(&s) {
                self.changed.push(s);
            }
        }
    }

    /// What changed was read.
    pub fn go_on(&mut self) {
        self.changed.clear();
    }
}

/// One of the links that need a review after a split: `item` and `target` by their ids.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToReview {
    pub item: String,
    /// What `item` is called.
    pub name: String,
    pub link_type: String,
    pub target: String,
}

/// What the UIs are told of a split.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Done {
    /// What was done, in words.
    pub said: String,
    /// What else to know of it, such as the words in neither text.
    pub notes: Vec<String>,
    /// What `check --strict` now reports about the new item, without the links to review, which
    /// are counted.
    pub findings: Vec<String>,
    /// How many links need a review, and the first of them.
    pub to_review: usize,
    pub first: Option<ToReview>,
    /// What the new item is called: its key, or its id.
    pub new: String,
    /// What takes it back ([`super::undo::UndoArgs`]); none where another program wrote one of
    /// the files meanwhile.
    pub undo: Option<String>,
}

impl SplitResult {
    /// What the UIs are told of it.
    pub fn done(&self) -> Done {
        Done {
            said: self.said.clone(),
            notes: self.notes.clone(),
            findings: (self.made())
                .flat_map(|m| {
                    // Of several, each says which it is about.
                    let name = name_of(m);
                    let whose = |f: &String| match self.more.is_empty() || f.contains(&name) {
                        true => f.clone(),
                        false => f.replacen("]: ", &format!("]: {name}: "), 1),
                    };
                    m.findings.iter().map(whose).collect::<Vec<_>>()
                })
                .filter(|f| {
                    !["[unreviewed-link]", "[suspect-link]"]
                        .iter()
                        .any(|c| f.contains(c))
                })
                .collect(),
            to_review: self.to_review,
            first: self.first.clone(),
            new: self.new.key.clone().unwrap_or_else(|| self.new.id.clone()),
            undo: self.undo.clone(),
        }
    }

    /// What was done, in a sentence or two for the person who did it.
    pub(super) fn say(&self, old: &str, title: &str) -> String {
        let mut dealt = self.dealt().map_or(String::new(), |d| format!(" {d}."));
        let (went, all) = self.where_to();
        dealt.push_str(&own_dealt(self.own, &went, &went, &all));
        if !self.more.is_empty() {
            let names = all_of(&self.new_names());
            return format!("{old} is split: {names} are new.{dealt}");
        }
        let title = if title.is_empty() {
            String::new()
        } else {
            format!(" {title}")
        };
        format!("{old} is split: {}{title} is new.{dealt}", self.new_name())
    }

    /// `went to SW-19`, and what has a link that did not go alone: `both`.
    fn where_to(&self) -> (String, String) {
        match self.more.is_empty() {
            true => (format!("went to {}", self.new_name()), "both".to_string()),
            false => {
                let old = self.item.name();
                ("went to new ones".into(), format!("{old} and new ones"))
            }
        }
    }

    /// `2 links stay, 1 went to SW-19, 1 leads to both`; `None` where nothing linked to it.
    pub fn dealt(&self) -> Option<String> {
        let (went, all) = self.where_to();
        counted_links([
            (self.stay, "stays".into(), "stay".into()),
            (self.went, went.clone(), went),
            (
                self.both,
                format!("leads to {all}"),
                format!("lead to {all}"),
            ),
        ])
    }

    /// The new items, in the order of the text.
    pub fn made(&self) -> impl Iterator<Item = &CreateResult> {
        std::iter::once(&self.new).chain(&self.more)
    }

    /// What the new item is called, the first of several.
    pub fn new_name(&self) -> String {
        name_of(&self.new)
    }

    pub fn new_names(&self) -> Vec<String> {
        self.made().map(name_of).collect()
    }

    /// What went with it that a person is to know: the words in neither text, attributes that
    /// stayed behind.
    pub(super) fn what_else(&self) -> Vec<String> {
        let mut out = Vec::new();
        let split = self.new.like.as_ref().and_then(|l| l.split.as_ref());
        if let Some(s) = split.filter(|s| !s.gone.is_empty()) {
            let words: Vec<String> = s.gone.iter().map(|g| format!("“{g}”")).collect();
            out.push(format!("in neither text: {}", words.join(", ")));
        }
        if let Some(still) = split.and_then(|s| s.still.as_ref()) {
            out.push(still.words(false));
        }
        if !self.dropped.is_empty() {
            out.push(format!(
                "not on the links that went: {}",
                self.dropped.join(", ")
            ));
        }
        out
    }
}

/// `A`, `A and B` or `A, B and C`.
pub(super) fn all_of(names: &[String]) -> String {
    match names {
        [most @ .., last] if !most.is_empty() => format!("{} and {last}", most.join(", ")),
        _ => names.concat(),
    }
}

fn name_of(made: &CreateResult) -> String {
    let short = || crate::scan::short_id(&made.id).to_string();
    made.key.clone().unwrap_or_else(short)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{TEXT, files, id, link, project, test};
    use super::super::{SplitArgs, run};
    use super::*;
    use crate::ErrorKind;
    use Answer::*;

    fn form(ws: &Workspace) -> Form {
        let mut f = Form::new(shown(ws, "R-1").unwrap());
        f.title = "Log it".into();
        f
    }

    fn split(ws: &mut Workspace, f: &Form) -> Result<SplitResult> {
        // As it goes over the wire, and as a draft is kept.
        let f: Form = serde_json::from_str(&serde_json::to_string(f).unwrap()).unwrap();
        run(ws, &serde_json::from_value::<SplitArgs>(f.args()).unwrap())
    }

    /// <tyr-item id="8f15e063-c4c5-4bf9-af52-4d1ff2eb84d7" type="unittest">
    /// The form says before the split what comes of it: the texts it shows are the ones
    /// written, and the number of links that will need a review is the one there is
    /// afterwards, for links that stay, go, lead to both or were not answered, reviewed or not
    /// before, for a type that is not reviewed, and where the old text stays as it was, or was
    /// edited in its spaces only.
    /// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_form_says_what_the_split_does() {
        let said = [None, Some(Stays), Some(New), Some(Both)];
        for n in 0..64 {
            let (d, mut ws) = project(TEXT);
            let now = crate::review::fingerprint(
                &ws.project().model,
                ws.item(ws.resolve("R-1").unwrap()),
            );
            // One is reviewed as the item is now, one never was, one is of a type no review asks for.
            let as_now = link("verifies", 1, true).replace(super::super::tests::SEEN, &now);
            for (n, l) in [
                (11, as_now),
                (12, link("verifies", 1, false)),
                (13, link("covers", 1, false)),
            ] {
                std::fs::write(d.path().join(format!("t{n}.md")), test(n, &l)).unwrap();
            }
            ws.refresh().unwrap();
            let mut f = form(&ws);
            f.given = match n % 4 {
                0 => vec![Some(Both); 3],
                1 => vec![Some(Stays), Some(New), Some(Both)],
                2 => vec![None, None, Some(New)],
                _ => vec![Some(New), Some(Both), None],
            };
            f.links = (0..4).map(|k| said[(n + n / 4 * k + k) % 4]).collect();
            if n % 5 == 0 {
                f.edit(false, "It turns on the lamp, in short.".into());
            }
            if n % 12 == 0 {
                f.given = vec![Some(Both); 3];
                let text = f
                    .shown
                    .text
                    .split_once("\n\n")
                    .unwrap()
                    .1
                    .replace('\n', "  \n");
                f.edit(false, format!("{text}\n\n\n"));
                assert!(!f.changes_it());
            }
            if n % 7 == 0 {
                f.edit(true, "It logs what it does.".into());
            }
            let covers = f.shown.links.iter().position(|l| !l.link.review).unwrap();
            if f.links[covers].is_none() {
                assert!(f.waits(&[]).unwrap().contains("nothing will ask later"));
                assert_eq!(
                    split(&mut ws, &f).unwrap_err().kind,
                    ErrorKind::InvalidInput
                );
                f.links[covers] = Some(Stays);
            }
            assert_eq!(f.waits(&[]), None, "{n}");
            let (keeps, takes, reviews, gone) = (f.keeps(), f.takes(), f.to_review(), f.gone());
            let r = split(&mut ws, &f).unwrap();
            assert_eq!(r.to_review, reviews, "{n}: {:?} {:?}", f.given, f.links);
            let text = |i: &str| ws.item(ws.resolve(i).unwrap()).data.clone();
            // Where sentences go, the lines around them are kept.
            let words = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
            assert_eq!(words(&text("R-1")), words(&format!("## Title 1 {keeps}")));
            assert_eq!(
                words(&text(&r.new.id)),
                words(&format!("## Log it {takes}"))
            );
            assert_eq!(r.new.like.unwrap().split.unwrap().gone, gone);
        }
    }

    /// <tyr-item id="6e30d15d-f1ec-4c00-a514-2cb0ec9f7d2d" type="unittest">
    /// What the form waits for is what the write refuses, one thing at a time: something for
    /// each item, a title, then an answer for each link that no review asks about; and what it
    /// says of the links names those that nobody answered for.
    /// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_waits_for_what_is_missing() {
        let (d, mut ws) = project(TEXT);
        let was = files(d.path());
        let mut f = form(&ws);
        f.title.clear();
        assert!(!f.answered());
        let mut waits = |f: &Form, why: &str| {
            let said = f.waits(&[]).unwrap();
            assert!(said.contains(why), "{said}");
            split(&mut ws, f).unwrap_err();
        };
        waits(&f, "Say what goes to the new one");
        f.given = vec![Some(New); 3];
        waits(&f, "R-1 would keep nothing but its title");
        // The second sentence, by its letters: from the middle of a word in it to its end.
        f.given = vec![None; 3];
        f.select(20, 24, &|t| {
            t.chars().filter(|c| c.is_alphanumeric()).count()
        });
        assert_eq!(f.given, [None, Some(New), None]);
        waits(&f, "Give Title first");
        assert_eq!(
            f.waits(&["Level".into()]).unwrap(),
            "Give Title, Level first"
        );
        f.title = "Log it".into();
        assert_eq!(f.waits(&[]), None);
        assert_eq!(f.to_say().unwrap(), "4 of 4 still to say");
        assert_eq!(
            f.comes(),
            "6 links will need a review. 4 links are not given: they stay at R-1, to review."
        );
        f.links = vec![Some(Stays), Some(New), Some(Both), None];
        assert_eq!(f.to_say().unwrap(), "1 of 4 still to say");
        assert_eq!(
            f.comes(),
            "7 links will need a review. 1 link is not given: it stays at R-1, to review."
        );
        assert_eq!(files(d.path()), was);
        let r = split(&mut ws, &f).unwrap();
        assert_eq!(
            r.dealt().unwrap(),
            "2 links stay, 1 went to R-3, 1 leads to both"
        );
        assert_eq!(
            r.said,
            "R-1 is split: R-3 Log it is new. 2 links stay, 1 went to R-3, 1 leads to both."
        );
        assert_eq!(r.to_review, 7);
        // The first of them, which Review is opened on.
        let first = r.first.unwrap();
        assert_eq!((first.item, first.target), (id(11), id(1)));
        assert_eq!(first.link_type, "verifies");
    }

    /// <tyr-item id="c2c72e37-b058-4193-a8cc-f4da96f8cb9f" type="unittest">
    /// An item or a link to it that changed on disk while the form is open: what nobody
    /// answered is as it is now, an answer stays with its sentence and its link, one whose
    /// sentence or test is another by now is asked for again and named, as is a test linked
    /// meanwhile; an edited text is kept and said to be read again. Until that was read the
    /// split waits, and nothing is written on the old state.
    /// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_form_follows_the_files() {
        let (d, mut ws) = project(TEXT);
        let mut f = form(&ws);
        f.given = vec![Some(Both), Some(New), None];
        f.links = vec![Some(New), Some(Both), Some(Stays), Some(Stays)];
        f.edit(false, "Mine.".into());
        let same = f.clone();
        f.follow(shown(&ws, "R-1").unwrap());
        assert_eq!(f, same);

        let reqs = std::fs::read_to_string(d.path().join("reqs.md")).unwrap();
        let text = "It is new. It logs it. It turns the lamp off.";
        std::fs::write(d.path().join("reqs.md"), reqs.replace(TEXT, text)).unwrap();
        let more = format!("{} More.", link("verifies", 1, true));
        std::fs::write(d.path().join("t12.md"), test(12, &more)).unwrap();
        std::fs::remove_file(d.path().join("t13.md")).unwrap();
        std::fs::write(
            d.path().join("t15.md"),
            test(15, &link("verifies", 1, true)),
        )
        .unwrap();
        let was = files(d.path());
        assert_eq!(split(&mut ws, &f).unwrap_err().kind, ErrorKind::Conflict);
        assert_eq!(files(d.path()), was);

        ws.refresh().unwrap();
        f.follow(shown(&ws, "R-1").unwrap());
        assert_eq!(f.given, [None, Some(New), None]);
        assert_eq!(f.links, [Some(New), None, Some(Stays), None]);
        assert_eq!((f.keeps().as_str(), f.title.as_str()), ("Mine.", "Log it"));
        let said = f.changed.join("\n");
        for what in [
            "“It turns on the lamp.” is no longer in R-1",
            "changed after you edited what it keeps",
            "“Test 12” changed",
            "“Test 15” links to R-1 now too",
            "“Test 13” no longer links",
        ] {
            assert!(said.contains(what), "{what}: {said}");
        }
        assert_eq!(f.waits(&[]).unwrap(), "Read what changed on disk first");
        f.go_on();
        assert_eq!(f.waits(&[]), None);
        split(&mut ws, &f).unwrap();
        assert_eq!(id(1), f.shown.like.item.id);
    }

    const LIST: &str = "It stops when:\n- it is hot,\n- it is wet,\n- it is late.\n\nWithin 5 s.";

    /// Entries 2 and 3 of the list get an item each, the limit is for all.
    fn each(ws: &Workspace) -> Form {
        let mut f = Form::new(shown(ws, "R-1").unwrap());
        f.set_each(true);
        for k in [2, 3] {
            f.give(k, New);
        }
        f.give(4, Both);
        assert_eq!(f.ones(), [2, 3]);
        f.set_title_of(2, "Stop when wet".into());
        f.set_title_of(3, "Stop when late".into());
        f
    }

    /// <tyr-item id="8b5b0c4d-e214-4108-a64b-230cf93dccbe" type="unittest">
    /// A list dealt out one item per piece: the new items stand in the order of the text with the
    /// line that leads the list, the next free keys and what they take, each link leads to exactly
    /// the parts that were ticked and has no fingerprint at a new one, one nothing was said of
    /// stays byte for byte; the count of reviews and the words are as the form said. One undo
    /// takes all of it back.
    /// <tyr-link type="verifies" target="9643fae3-dcd9-4253-a2fe-6dc9b86a5547"></tyr-link>
    /// </tyr-item>
    #[test]
    fn each_piece_becomes_an_item() {
        let (d, mut ws) = project(LIST);
        let was = files(d.path());
        let mut f = each(&ws);
        assert!(f.links.iter().all(Option::is_none));
        f.about(0, None, true);
        f.about(1, Some(3), true);
        f.about_all(2);
        assert_eq!(f.links, [Some(Stays), Some(New), Some(Both), None]);
        assert_eq!(f.waits(&[]), None);
        f.fields.insert("key".into(), "R-7".into());
        let r = split(&mut ws, &f).unwrap();
        assert_eq!(r.new_names(), ["R-7", "R-8"]);
        assert_eq!(r.to_review, f.to_review());
        assert_eq!(
            r.said,
            "R-1 is split: R-7 and R-8 are new. 2 links stay, 1 went to new ones, 1 leads to R-1 and new ones."
        );
        assert_eq!(
            f.deals("R-7"),
            "2 links stay, 1 goes to new ones, 1 leads to R-1 and new ones."
        );
        let now = files(d.path());
        assert_eq!(now["t11.md"], was["t11.md"]);
        assert_eq!(now["t14.md"], was["t14.md"]);
        let item = |k: &str| ws.item(ws.resolve(k).unwrap()).clone();
        let (one, two) = (item("R-7"), item("R-8"));
        assert!(item("R-1").line < one.line && one.line < two.line && two.line < item("R-2").line);
        assert_eq!(
            one.data,
            "## Stop when wet\n\nIt stops when:\n- it is wet,\n\nWithin 5 s."
        );
        assert_eq!(
            two.data,
            "## Stop when late\n\nIt stops when:\n- it is late.\n\nWithin 5 s."
        );
        assert_eq!(
            item("R-1").data,
            "## Title 1\n\nIt stops when:\n- it is hot,\n\nWithin 5 s."
        );
        let targets = |n: usize| -> Vec<(String, bool)> {
            let it = item(&id(n));
            (it.links.iter())
                .map(|l| (l.target.clone(), l.reviewed.is_some()))
                .collect()
        };
        assert_eq!(targets(12), [(two.id.clone(), false)]);
        assert_eq!(
            targets(13),
            [
                (id(1), true),
                (one.id.clone(), false),
                (two.id.clone(), false)
            ]
        );
        for new in [&one, &two] {
            assert_eq!(new.links.len(), 1);
            assert!(new.links[0].reviewed.is_none());
        }
        let undo = r.done().undo.unwrap();
        let undone = super::super::undo::run(&mut ws, &super::super::undo::UndoArgs { undo });
        assert!(undone.unwrap().said.ends_with("R-7 and R-8 are gone."));
        assert_eq!(files(d.path()), was);
    }

    /// <tyr-item id="12ad3099-4498-44ba-aac5-6fdc1d1c4da6" type="unittest">
    /// A link is not answered while no part is ticked for it, and is asked for again when an item
    /// it was said to be about is none any more: its piece dealt otherwise or gone from the text,
    /// or all in one again and apart later. An obsolete item is not split. Each title is asked for; a title or text typed for a
    /// piece goes along when the text moves, and is named when its piece is gone. A write that
    /// says nothing of which new item a link is about is refused, and one that fails at the last
    /// link, with every file as it was.
    /// <tyr-link type="verifies" target="9643fae3-dcd9-4253-a2fe-6dc9b86a5547"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_part_that_is_gone_is_asked_for_again() {
        let (d, mut ws) = project(LIST);
        let mut f = each(&ws);
        f.about(0, Some(2), true);
        f.about(0, None, true);
        f.about(1, Some(3), true);
        f.about(2, Some(2), true);
        f.about(2, Some(2), false);
        assert_eq!(f.links, [Some(Both), Some(New), None, None]);
        f.give(2, Stays);
        assert_eq!(f.links, [None, Some(New), None, None]);
        f.give(2, New);
        assert_eq!(f.links[0], None);
        assert_eq!(f.title_of(2), "Stop when wet");
        f.set_title_of(2, " ".into());
        assert_eq!(f.waits(&[]).unwrap(), "Give Title 1 first");
        f.set_title_of(2, "Stop when wet".into());
        // One for all, and apart again.
        f.set_each(false);
        assert_eq!(f.links[1], Some(New));
        f.set_each(true);
        assert_eq!(f.links[1], None);
        f.edit_of(3, "It stops at noon.".into());
        // `late` is in the title.
        assert_eq!(f.gone(), ["it is"]);
        f.about(0, Some(2), true);
        f.about(1, Some(3), true);

        let was = files(d.path());
        for wrong in [json!([]), json!([2])] {
            let mut a = f.args();
            a["links"][1]["of"] = wrong;
            let e = run(&mut ws, &serde_json::from_value(a).unwrap()).unwrap_err();
            assert_eq!(e.kind, ErrorKind::InvalidInput, "{}", e.message);
        }
        let mut a = f.args();
        a["each"].as_array_mut().unwrap().pop();
        let e = run(&mut ws, &serde_json::from_value(a).unwrap()).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Conflict, "{}", e.message);
        // The files of the links are written last.
        let args: SplitArgs = serde_json::from_value(f.args()).unwrap();
        let t12 = d.path().join("t12.md");
        crate::store::BEFORE_REPLACE.set(Some(Box::new(move |at| {
            if at == t12 {
                std::fs::write(&t12, "theirs").unwrap();
            }
        })));
        let r = run(&mut ws, &args);
        crate::store::BEFORE_REPLACE.set(None);
        assert!(r.unwrap_err().message.contains("t12.md"));
        let mut now = files(d.path());
        assert_eq!(
            now.insert("t12.md".into(), was["t12.md"].clone()).unwrap(),
            "theirs"
        );
        assert_eq!(now, was);
        std::fs::write(d.path().join("t12.md"), &was["t12.md"]).unwrap();

        // The entry before goes, and one of the new ones is another.
        let file = d.path().join("reqs.md");
        let text = was["reqs.md"].replace("- it is hot,\n- it is wet,", "- it is wet or hot,");
        std::fs::write(&file, text).unwrap();
        ws.refresh().unwrap();
        f.follow(shown(&ws, "R-1").unwrap());
        assert_eq!(f.ones(), [2]);
        assert_eq!(f.links[..2], [None, Some(New)]);
        assert!(f.is_about(1, Some(2)));
        assert_eq!(f.takes_of(2), "It stops at noon.");
        let said = f.changed.join("\n");
        assert!(said.contains("the title “Stop when wet”"), "{said}");

        // Nothing would ask about the links to an obsolete item.
        let text = std::fs::read_to_string(&file).unwrap();
        std::fs::write(
            &file,
            text.replacen("type=\"req\"", "type=\"req\" obsolete=\"true\"", 1),
        )
        .unwrap();
        ws.refresh().unwrap();
        assert!(
            shown(&ws, "R-1")
                .unwrap_err()
                .message
                .contains("is obsolete")
        );
        let e = run(&mut ws, &args).unwrap_err();
        assert!(e.message.contains("is obsolete"), "{}", e.message);
    }
}
