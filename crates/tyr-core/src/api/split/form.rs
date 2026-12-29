//! The form that splits an item, as both UIs hold it (ADR 0064): what is shown ([`Shown`]), what
//! was answered ([`Form`]), and from these the two texts, what is still to say, how many reviews
//! come, and the arguments of the write. Pure, so that the browser has it without asking the
//! server, and the same words and results stand in both.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::pieces::{self, Answer, Piece};
use super::{Incoming, SplitResult, look};
use crate::api::create::like::look::LikeLook;
use crate::api::create::like::split::solid;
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

/// A link to the item, with what the person reads to say which part it is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShownLink {
    #[serde(flatten)]
    pub link: Incoming,
    /// The text of the item that has it, and the code below its comment.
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
    pub links: Vec<ShownLink>,
    /// The items of other projects that link to it, whose links stay; how many of those links a
    /// review looks at, and how many wait for one.
    pub elsewhere: Vec<ItemSummary>,
    pub elsewhere_reviewed: usize,
    pub elsewhere_waiting: usize,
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
    let model = &ws.project().model;
    let links = l.links.into_iter().map(|link| {
        let f = ws.resolve(&link.from.id)?;
        let it = ws.item(f);
        let ours = |r: ItemRef, t: &str| r == ItemRef::local(f) && t == link.link_type;
        let (reviewed, waiting) = reviewed(&ours);
        let one = it.links.iter().find(|x| x.link_type == link.link_type);
        let allowed = one.is_none_or(|x| {
            crate::review::not_reviewable(ws.project(), it, x, ws.item(i)).is_none()
        });
        // Its code is only shown: a file that cannot be read now is said by the write.
        let below = crate::edit::text_below(model, &it.path, &it.id);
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
    Ok(Shown {
        like: crate::api::create::like::look::look(ws, &l.item.id)?,
        text: l.text,
        links,
        elsewhere: l.elsewhere,
        elsewhere_reviewed,
        elsewhere_waiting,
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

/// `1 link` or `2 links`.
fn links(n: usize) -> String {
    format!("{n} link{}", if n == 1 { "" } else { "s" })
}

impl Form {
    pub fn new(shown: Shown) -> Form {
        Form {
            given: vec![None; pieces::pieces(&shown.text).len()],
            links: vec![None; shown.links.len()],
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
            || !self.fields.is_empty()
    }

    pub fn pieces(&self) -> Vec<Piece> {
        pieces::pieces(&self.shown.text)
    }

    /// The answer of every piece, those not given too.
    pub fn answers(&self) -> Vec<Answer> {
        pieces::answers(&self.pieces(), &self.given)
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
        if self.kept.is_none() && self.text.is_none() {
            return Vec::new();
        }
        let kept = format!("{}\n\n{}", self.heading(), self.keeps());
        let new = format!("{}\n\n{}", self.title, self.takes());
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
        for (whose, text) in [
            (self.name(), self.keeps()),
            ("The new one".into(), self.takes()),
        ] {
            if let Some(led) = pieces::leads_nothing(&self.shown.text, &text) {
                out.push(format!("{whose} has “{led}” without the list it led"));
            }
        }
        out
    }

    /// `1 of 4 still to say`, or that all are said; `None` where nothing links to the item.
    pub fn to_say(&self) -> Option<String> {
        let (all, open) = (self.links.len(), self.open().count());
        match (all, open) {
            (0, _) => None,
            (_, 0) => Some(format!("All {all} said").replace("All 1 said", "Said")),
            _ => Some(format!("{open} of {all} still to say")),
        }
    }

    /// The links nobody answered for.
    fn open(&self) -> impl Iterator<Item = &ShownLink> {
        (self.shown.links.iter().zip(&self.links))
            .filter(|(_, a)| a.is_none())
            .map(|(l, _)| l)
    }

    /// What is still to do about the two texts first.
    pub fn waits_for_text(&self) -> Option<String> {
        let name = self.name();
        if !self.changed.is_empty() {
            return Some("Read what changed on disk first".into());
        }
        if self.takes().trim().is_empty() {
            return Some("Say what goes to the new one first".into());
        }
        if self.keeps().trim().is_empty() {
            return Some(format!(
                "{name} would keep nothing but its title: say what stays"
            ));
        }
        let all = self.pieces();
        let answers = self.answers();
        let reads = |takes: fn(Answer) -> bool, text: &str| {
            pieces::reads_as(&self.shown.text, &all, &answers, takes, text)
        };
        let otherwise = |whose: &str| {
            format!(
                "The text of {whose} would read otherwise, its parts beside each other: edit it first"
            )
        };
        if self.kept.is_none() && !reads(Answer::stays, &self.keeps()) {
            return Some(otherwise(&name));
        }
        if self.text.is_none() && !reads(Answer::goes, &self.takes()) {
            return Some(otherwise("the new one"));
        }
        None
    }

    /// Why it cannot be split yet: what is to do first. `missing`: the fields that still need a
    /// value, by the names the UI shows.
    pub fn waits(&self, missing: &[String]) -> Option<String> {
        if let Some(why) = self.waits_for_text() {
            return Some(why);
        }
        let mut give: Vec<String> = Vec::new();
        if self.title.trim().is_empty() {
            give.push("Title".into());
        }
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

    /// Whether the item's own text is another after the split, not only given to both.
    fn changes_it(&self) -> bool {
        let stays = vec![Answer::Stays; self.given.len()];
        let (whole, _) = pieces::deal(&self.shown.text, &self.pieces(), &stays);
        self.keeps().trim() != whole.trim()
    }

    /// How many links will need a review: of those to the two items, and from the new one, as
    /// [`SplitResult::to_review`] counts them.
    pub fn to_review(&self) -> usize {
        let changed = self.changes_it();
        let old = |all: usize, waiting: usize| if changed { all } else { waiting };
        let of_link = |(l, a): (&ShownLink, &Option<Answer>)| {
            let a = a.unwrap_or_default();
            let stays = if a.stays() {
                old(l.reviewed, l.waiting)
            } else {
                0
            };
            stays + usize::from(a.goes() && l.asks)
        };
        let s = &self.shown;
        s.links.iter().zip(&self.links).map(of_link).sum::<usize>()
            + old(s.elsewhere_reviewed, s.elsewhere_waiting)
            + s.like.links.iter().filter(|l| l.review).count()
    }

    /// How the links are dealt out, the new one called `new`: `2 links stay, 1 goes to SW-19,
    /// 1 leads to both.` One not answered stays.
    pub fn deals(&self, new: &str) -> String {
        let (mut stay, mut go, mut both) = (0, 0, 0);
        for a in &self.links {
            match a.unwrap_or_default() {
                Answer::Stays => stay += 1,
                Answer::New => go += 1,
                Answer::Both => both += 1,
            }
        }
        let said = counted_links([
            (stay, "stays".into(), "stay".into()),
            (go, format!("goes to {new}"), format!("go to {new}")),
            (both, "leads to both".into(), "lead to both".into()),
        ]);
        said.map_or(format!("Nothing links to {}.", self.name()), |s| s + ".")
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
        let mut new = json!({"title": self.title.trim(), "after": item, "fields": self.fields});
        if let Some(text) = &self.text {
            new["text"] = json!(text);
        }
        let links: Vec<Value> = (self.shown.links.iter().zip(&self.links))
            .map(|(l, a)| {
                json!({
                    "from": l.link.from.id,
                    "link_type": l.link.link_type,
                    "expected": l.link.hash,
                    "answer": a,
                })
            })
            .collect();
        json!({
            "item": item,
            "expected": self.shown.like.hash,
            "answers": self.answers(),
            "kept": self.kept,
            "new": new,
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
            for (text, answer) in old.iter().zip(&self.given) {
                let at = (0..new.len()).find(|&k| !taken[k] && solid(&new[k]) == solid(text));
                match at {
                    Some(k) => (given[k], taken[k]) = (*answer, true),
                    None if answer.is_some() => said.push(format!(
                        "“{}” is no longer in {name}: say again what goes",
                        short(text, 60)
                    )),
                    None => {}
                }
            }
            self.given = given;
            for (edited, whose) in [(&self.kept, "what it keeps"), (&self.text, "the new text")] {
                if edited.is_some() {
                    said.push(format!(
                        "The text of {name} changed after you edited {whose}: read both again"
                    ));
                }
            }
        }
        let mut answers = Vec::new();
        for l in &self.shown.links {
            let same = |x: &ShownLink| {
                x.link.from.id == l.link.from.id && x.link.link_type == l.link.link_type
            };
            let before = was.links.iter().position(same);
            let who = l.name();
            answers.push(match before {
                Some(k) if was.links[k].link.hash == l.link.hash => self.links[k],
                Some(k) => {
                    if self.links[k].is_some() {
                        said.push(format!("{who} changed: say again which part it is about"));
                    }
                    None
                }
                None => {
                    said.push(format!("{who} links to {name} now too"));
                    None
                }
            });
        }
        for (l, a) in was.links.iter().zip(&self.links) {
            let there = |x: &&ShownLink| {
                x.link.from.id == l.link.from.id && x.link.link_type == l.link.link_type
            };
            if a.is_some() && !self.shown.links.iter().any(|x| there(&x)) {
                said.push(format!("{} no longer links to {name}", l.name()));
            }
        }
        self.links = answers;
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
            findings: (self.new.findings.iter())
                .filter(|f| {
                    !["[unreviewed-link]", "[suspect-link]"]
                        .iter()
                        .any(|c| f.contains(c))
                })
                .cloned()
                .collect(),
            to_review: self.to_review,
            first: self.first.clone(),
            new: self.new.key.clone().unwrap_or_else(|| self.new.id.clone()),
            undo: self.undo.clone(),
        }
    }

    /// What was done, in a sentence or two for the person who did it.
    pub(super) fn say(&self, old: &str, title: &str) -> String {
        let title = if title.is_empty() {
            String::new()
        } else {
            format!(" {title}")
        };
        let dealt = self.dealt().map_or(String::new(), |d| format!(" {d}."));
        format!("{old} is split: {}{title} is new.{dealt}", self.new_name())
    }

    /// `2 links stay, 1 went to SW-19, 1 leads to both`; `None` where nothing linked to it.
    pub fn dealt(&self) -> Option<String> {
        let went = format!("went to {}", self.new_name());
        counted_links([
            (self.stay, "stays".into(), "stay".into()),
            (self.went, went.clone(), went),
            (self.both, "leads to both".into(), "lead to both".into()),
        ])
    }

    /// What the new item is called.
    pub fn new_name(&self) -> String {
        let short = || crate::scan::short_id(&self.new.id).to_string();
        self.new.key.clone().unwrap_or_else(short)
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
        if !self.dropped.is_empty() {
            out.push(format!(
                "not on the links that went: {}",
                self.dropped.join(", ")
            ));
        }
        out
    }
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
    /// before, for a type that is not reviewed, and where the old text stays as it was.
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
            "5 links will need a review. 4 links are not given: they stay at R-1, to review."
        );
        f.links = vec![Some(Stays), Some(New), Some(Both), None];
        assert_eq!(f.to_say().unwrap(), "1 of 4 still to say");
        assert_eq!(
            f.comes(),
            "6 links will need a review. 1 link is not given: it stays at R-1, to review."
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
        assert_eq!(r.to_review, 6);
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
}
