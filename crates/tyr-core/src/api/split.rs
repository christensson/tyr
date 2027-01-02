//! An item split in two in one write, for the UIs (ADR 0064): its text dealt out piece by piece
//! ([`pieces`]), a new item like it made of what goes, and each link to it left, pointed at the
//! new one, or written for both. In no registry: the command line does the same with `create
//! --like --prose` and `link`.

pub mod form;
pub(in crate::api) mod own;
pub mod undo;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use super::create::like::pieces;
pub use super::create::like::pieces::Answer;
use super::create::like::split::{Split, apart_elsewhere, solid};
use super::create::like::{Taken, placed, taken};
use super::create::{self, CreateArgs, CreateOutput, CreateResult};
use super::set::SetOne;
use super::{ItemSummary, Workspace};
use crate::edit::{Change, ItemChanges, NewLink};
use crate::graph::ItemRef;
use crate::scan::{Item, Link, canonical_id};
use crate::users::{Listed, Users};
use crate::{Result, bail, err};

/// Which way a link that is dealt out leads, seen from the item that is split.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// Written in another item, to the one split.
    #[default]
    To,
    /// The item's own, to one upstream.
    Up,
    /// The item's own, to one downstream, such as its test.
    Down,
}

/// A link of the item that is split, to it or its own, which somebody has to say of which part
/// it is about.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// The item at its other end.
    pub from: ItemSummary,
    pub link_type: String,
    #[serde(default)]
    pub way: Way,
    /// The hash of `from` as it was read: goes back with the answer.
    pub hash: String,
    /// Links of this type are reviewed: with no answer the review asks later. Else it has to be
    /// answered, since nothing would ask again.
    pub review: bool,
}

/// What a form shows before a split.
#[derive(Debug, Clone)]
pub struct Look {
    pub item: ItemSummary,
    /// Of the item as it was read: goes back as [`SplitArgs::expected`].
    pub hash: String,
    /// Its text, of which [`pieces::pieces`] gives the pieces.
    pub text: String,
    /// Its own links that each part may keep, and the links to it in this project, those from
    /// items downstream (its tests) first.
    pub links: Vec<Asked>,
    /// The items of other projects that link to it: nothing is written there.
    pub elsewhere: Vec<ItemSummary>,
    /// Projects that are not available, whose items may link to it too.
    pub unavailable: Vec<String>,
    /// What the new item takes of it, and what not.
    pub taken: Taken,
}

/// Links to an obsolete item count for nothing: none of them would be asked about.
fn not_obsolete(ws: &Workspace, i: usize) -> Result<()> {
    let it = ws.item(i);
    if it.obsolete {
        let name = crate::graph::key_or_short(ws.project(), it);
        bail!(
            InvalidInput,
            "{name} is obsolete: bring it back before you split it"
        );
    }
    Ok(())
}

/// What the split of item `item` is about; the project stays as it is.
pub fn look(ws: &Workspace, item: &str) -> Result<Look> {
    let i = ws.resolve_own(item, "split")?;
    not_obsolete(ws, i)?;
    let (it, me) = (ws.item(i), ItemRef::local(i));
    let w = ws.snapshot().world();
    let listed = Listed::new(&w);
    let mut elsewhere: Vec<ItemRef> = (w.edges(me).iter())
        .filter(|e| !e.outgoing && !e.other.is_local() && listed.sees(e.other.project))
        .map(|e| e.other)
        .filter(|r| !w.item(*r).obsolete)
        .collect();
    elsewhere.sort();
    elsewhere.dedup();
    Ok(Look {
        item: ws.summary(i),
        hash: it.hash(),
        text: it.data.clone(),
        links: (own::dealt(ws, i).into_iter())
            .map(|d| Asked {
                from: d.link.to,
                way: d.way,
                review: d.link.review,
                hash: w.item(d.to).hash(),
                link_type: d.link.link_type,
            })
            .chain(
                (incoming(ws, i).into_iter()).map(|(from, link_type)| Asked {
                    from: ws.summary(from),
                    way: Way::To,
                    review: ws.project().model.reviewed_type(&link_type),
                    hash: ws.item(from).hash(),
                    link_type,
                }),
            )
            .collect(),
        elsewhere: elsewhere.into_iter().map(|r| ws.summary_ref(r)).collect(),
        unavailable: (Users::new(&w).unknown.iter())
            .map(|p| p.to_string())
            .collect(),
        taken: taken(ws, i),
    })
}

/// The links of this project to its item `i`, each with the item that has it and its place
/// there, those from items downstream first; none of an obsolete item, whose links count for
/// nothing. Also one written with the item's key, which `check --fix` turns into its id.
fn links_to(ws: &Workspace, i: usize) -> Vec<(usize, usize)> {
    let (w, me) = (ws.snapshot().world(), ItemRef::local(i));
    let mut out: Vec<(bool, usize, usize)> = (w.edges(me).iter())
        .filter(|e| !e.outgoing && e.other.is_local())
        .map(|e| {
            let up = w.direction(me, e) == crate::model::Direction::Up;
            (up, e.other.item, e.link)
        })
        .collect();
    for (f, it) in ws.project().items.iter().enumerate() {
        for (n, l) in it.links.iter().enumerate() {
            let known = |x: &(bool, usize, usize)| (x.1, x.2) == (f, n);
            if crate::linktext::by_key(&w, 0, l) == Some(me) && !out.iter().any(known) {
                out.push((false, f, n));
            }
        }
    }
    out.retain(|(_, f, _)| *f != i && !ws.item(*f).obsolete);
    out.sort();
    out.into_iter().map(|(_, f, n)| (f, n)).collect()
}

/// [`links_to`] by item and link type: what somebody answers for.
fn incoming(ws: &Workspace, i: usize) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    for (f, n) in links_to(ws, i) {
        let link = (f, ws.item(f).links[n].link_type.clone());
        if !out.contains(&link) {
            out.push(link);
        }
    }
    out
}

/// What was said of one of [`Look::links`]: of which part it is about.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkAnswer {
    /// The id of the item at its other end, and the project of one of another project.
    pub from: String,
    #[serde(default)]
    pub project: Option<String>,
    /// It is the item's own link, not one to it.
    #[serde(default)]
    pub own: bool,
    pub link_type: String,
    /// The `hash` of that item as it was shown.
    pub expected: String,
    /// `None`: not said. The link stays, to be reviewed; one of its own upstream is at both.
    #[serde(default)]
    pub answer: Option<Answer>,
    /// With [`SplitArgs::each`], which of these it is about, from 0.
    #[serde(default)]
    pub of: Vec<usize>,
}

/// The item one piece gets for itself.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewOne {
    pub title: String,
    /// Its text, only where that was edited.
    #[serde(default)]
    pub text: Option<String>,
}

/// A split as it was answered.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SplitArgs {
    pub item: String,
    /// The `hash` of the item as it was shown.
    pub expected: String,
    /// An answer for each piece of its text ([`pieces::pieces`]), in order.
    pub answers: Vec<Answer>,
    /// The text it keeps, below its title, where that was edited: written in place of the one
    /// dealt.
    #[serde(default)]
    pub kept: Option<String>,
    /// The new item: its title, and what is given beside what it takes. Its `text` only where
    /// that was edited, else it is what was dealt.
    pub new: CreateArgs,
    /// An item for each of [`pieces::ones`], in that order, in place of a single one: `new` has
    /// what they all get, then, without a title or text, and the key of the first; the others
    /// take the next free ones.
    #[serde(default)]
    pub each: Vec<NewOne>,
    /// One for every link of [`Look::links`].
    #[serde(default)]
    pub links: Vec<LinkAnswer>,
}

/// What a split did.
#[derive(Debug, Clone)]
pub struct SplitResult {
    /// The item split, as it is now.
    pub item: ItemSummary,
    /// The new one, with what it took (`like`), and in `like.split` what became of the old one:
    /// its text now, the links to it that need a review, the words that are in neither.
    pub new: CreateResult,
    /// Those after the first, where each piece got one.
    pub more: Vec<CreateResult>,
    /// How many of the links to the item stay there, answered or not, went to the new one, and
    /// lead to both now; and the same of its own that were asked about.
    pub stay: usize,
    pub went: usize,
    pub both: usize,
    pub own: [usize; 3],
    /// How many of those to the item that stay nobody answered for.
    pub open: usize,
    /// How many links to the two items, and from them, need a review.
    pub to_review: usize,
    /// The attributes of links that went which tyr does not know, such as who reviewed them:
    /// they belong to the old link and are not on the new one.
    pub dropped: Vec<String>,
    /// All that in words, for both UIs; and what else to know of it (the words in neither text, among others).
    pub said: String,
    pub notes: Vec<String>,
    /// What takes it back ([`undo::UndoArgs`]).
    pub undo: Option<String>,
    /// The first of the links that need a review.
    pub first: Option<form::ToReview>,
}

/// Split the item: every file written, or on any error none. Nothing is reviewed by it: each
/// link pointed or added is without a fingerprint, and one that stays is not touched. The item's
/// own links that were reviewed with a text it no longer has lose their review.
pub fn run(ws: &mut Workspace, args: &SplitArgs) -> Result<SplitResult> {
    ws.require_write("split items")?;
    // A test that somebody linked to it a moment ago is to be asked about too.
    ws.refresh()?;
    let i = ws.resolve_own(&args.item, "split")?;
    not_obsolete(ws, i)?;
    let it = ws.item(i);
    let name = crate::graph::key_or_short(ws.project(), it);
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "{name} has no id; run `tyr check --fix` first"
        );
    }
    if args.expected.is_empty() {
        bail!(InvalidInput, "give `expected`: the hash of {name} as shown");
    }
    ws.check_expected(i, Some(&args.expected))?;
    let wrong = [
        (args.new.like.is_some(), "like"),
        (args.new.prose.is_some(), "prose"),
        (!args.new.items.is_empty(), "items"),
    ];
    if let Some((_, what)) = wrong.iter().find(|(given, _)| *given) {
        bail!(InvalidInput, "`{what}` does not go with a split");
    }

    let (id, path, data, title) = (
        it.id.clone(),
        it.path.clone(),
        it.data.clone(),
        it.title.clone(),
    );
    let all = pieces::pieces(&data);
    if args.answers.len() != all.len() {
        bail!(
            Conflict,
            "the text of {name} has {} pieces and {} answers; look at it again",
            all.len(),
            args.answers.len()
        );
    }
    let kept = pieces::deal(&data, &all, &args.answers).0;
    let keeps = args.kept.as_ref().unwrap_or(&kept);
    let news = news(ws, i, &data, &all, args)?;
    if keeps.trim().is_empty() {
        bail!(
            InvalidInput,
            "{name} would keep nothing but its title: say what stays"
        );
    }
    if args.kept.is_none() && !pieces::reads_as(&data, &all, &args.answers, Answer::stays, &kept) {
        return Err(otherwise(&name));
    }
    for n in &news {
        if let Some(why) = apart_elsewhere(ws, it, &placed(ws, &n.args)?, keeps, &n.text)? {
            bail!(InvalidInput, "{why}");
        }
    }
    let changes = changes(ws, i, &name, args)?;
    let mut said = own::said(ws, i, &name, args)?;
    let own = own::Own::before(ws, i);
    // Those whose text or links it changes.
    let was: Vec<Item> = std::iter::once(it)
        .chain((changes.0.keys()).filter_map(|id| Some(ws.item(ws.resolve(id).ok()?))))
        .cloned()
        .collect();

    let heading = |data: &str| (crate::markdown::headings(data).first()).map(|h| h.2.clone());
    let had = heading(&data);
    let findings = |ws: &Workspace| ws.findings(&[id.as_str()], true, true);
    let before = findings(ws)?;
    let (mut done, back) = ws.all_or_nothing_back(|ws| {
        // First, so that a line it is put at means the file as it was read.
        let mut made: Vec<CreateResult> = Vec::new();
        let mut takes = said.new.take().into_iter().flatten();
        for n in &news {
            let mut new = placed(ws, &n.args)?;
            new.like_links = takes.next();
            if let Some(last) = made.last() {
                (new.after, new.file, new.line) = (Some(last.id.clone()), None, None);
                ws.refresh_written()?;
            }
            let CreateOutput::One(one) = create::run_any(ws, &new)? else {
                bail!(Internal, "internal error: a split made several items");
            };
            made.push(*one);
        }
        let ids: Vec<String> = made.iter().map(|m| m.id.clone()).collect();
        match &args.kept {
            Some(kept) => {
                let one = SetOne {
                    item: id.clone(),
                    text: Some(kept.clone()),
                    ..Default::default()
                };
                super::set::run_one(ws, &one)?;
            }
            None => {
                let going: Vec<_> = (all.iter().zip(&args.answers))
                    .filter(|(_, a)| !a.stays())
                    .map(|(p, _)| (p.range.clone(), false))
                    .collect();
                if !going.is_empty() {
                    crate::edit::cut_text(&ws.project().model, &path, &id, &data, &going, false)?;
                }
            }
        }
        ws.refresh_written()?;
        let mut links = changes.of(ws, &ids)?;
        links.extend(own.gone(ws, ws.resolve(&id)?));
        if !said.gone.is_empty() {
            let (id, changes) = (id.clone(), own::without(&said.gone));
            links.push((path.clone(), ItemChanges { id, changes }));
        }
        if !links.is_empty() {
            crate::edit::change_files(&ws.project().model, links)?;
            ws.refresh_written()?;
        }

        let i = ws.resolve(&id)?;
        let old = ws.item(i);
        let lost = |whose: &str| err!(InvalidInput, "the text of {whose} would read otherwise");
        let body = (pieces::pieces(&old.data).iter())
            .map(|p| solid(&old.data[p.range.clone()]))
            .collect::<String>();
        let keeps = solid(keeps);
        if heading(&old.data) != had || body != keeps && solid(&old.data) != keeps {
            return Err(lost(&name));
        }
        let mut split = Split::of(ws, i, &title);
        let mut ns = Vec::new();
        let mut texts = Vec::new();
        for (made, n) in made.iter_mut().zip(&news) {
            let at = ws.resolve(&made.id)?;
            let new = ws.item(at);
            let own = super::heading_and_rest(&n.text).filter(|_| n.titled);
            let own = own.map_or(n.text.clone(), |(_, rest, _)| rest);
            if !solid(&new.data).contains(&solid(&own)) {
                return Err(lost(NEW));
            }
            (made.line, made.end_line) = (Some(new.line), Some(new.end_line));
            texts.push(new.data.clone());
            if let Some(like) = &mut made.like {
                like.settle(ws, at);
            }
            made.findings = ws.findings(&[made.id.as_str()], false, false)?;
            ns.push(at);
        }
        // Dealt as they were, every word is there.
        if args.kept.is_some() || news.iter().any(|n| n.edited) {
            split.gone = pieces::gone(&data, &split.text, &texts.join("\n\n"));
        }
        split.leads_nothing = pieces::leads_nothing(&data, &split.text);
        split.still = super::still_decided::of(ws, &was, &[]);
        let title = ws.item(ns[0]).title.clone();
        let mut made = made.into_iter();
        let Some(mut first) = made.next() else {
            bail!(Internal, "internal error: a split made no item");
        };
        let more: Vec<CreateResult> = made.collect();
        if let Some(like) = &mut first.like {
            like.split = Some(split);
        }
        let of_old = super::new_findings(&before, findings(ws)?);
        let told =
            |l: &String| first.findings.contains(l) || more.iter().any(|m| m.findings.contains(l));
        let of_old: Vec<String> = (of_old.into_iter().filter(|l| !told(l)))
            .map(|l| l.replacen("]: ", &format!("]: {name}: "), 1))
            .collect();
        first.findings.extend(of_old);
        let to_it = || args.links.iter().filter(|l| !l.own);
        let count = |a: Answer| {
            to_it()
                .filter(|l| l.answer.unwrap_or_default() == a)
                .count()
        };
        let mut review = to_review(ws, i, &ns);
        let mut done = SplitResult {
            item: ws.summary(i),
            stay: count(Answer::Stays),
            went: count(Answer::New),
            both: count(Answer::Both),
            own: said.counts,
            open: to_it().filter(|l| l.answer.is_none()).count(),
            to_review: review.len(),
            dropped: changes.dropped(&said.gone),
            new: first,
            more,
            undo: None,
            said: String::new(),
            notes: Vec::new(),
            first: (!review.is_empty()).then(|| review.swap_remove(0)),
        };
        done.said = done.say(&name, &title);
        done.notes = done.what_else();
        Ok(done)
    })?;
    let home = ws.home_findings(&[(id, name.clone())]);
    done.new.findings.extend(home);
    done.undo = back.map(|b| {
        let made = (done.made().map(|m| m.id.clone()).zip(done.new_names())).collect();
        undo::keep(ws, b, &done.item.id, &name, made)
    });
    Ok(done)
}

const NEW: &str = "the new item";

fn otherwise(whose: &str) -> crate::Error {
    err!(
        InvalidInput,
        "the text of {whose} would read otherwise, its parts beside each other; edit it first"
    )
}

/// One of the new items, before it is made.
struct New {
    args: CreateArgs,
    /// Its text, as it was dealt or edited.
    text: String,
    edited: bool,
    /// Its title is the heading its text starts with.
    titled: bool,
}

/// The new items `args` ask for, of item `i` with the text `data` and its pieces `all`.
fn news(
    ws: &Workspace,
    i: usize,
    data: &str,
    all: &[pieces::Piece],
    args: &SplitArgs,
) -> Result<Vec<New>> {
    if args.each.is_empty() {
        return Ok(vec![one(data, all, &args.answers, &args.new, &args.item)?]);
    }
    let it = ws.item(i);
    let name = crate::graph::key_or_short(ws.project(), it);
    let def = ws.project().model.item_type(&it.item_type);
    let unique =
        |field: &str| def.is_some_and(|d| d.fields.iter().any(|f| f.unique && f.name == field));
    let ones = pieces::ones(all, &args.answers);
    if ones.len() != args.each.len() {
        bail!(
            Conflict,
            "{} pieces of {name} get an item of their own and {} are given; look at it again",
            ones.len(),
            args.each.len()
        );
    }
    if args.new.title.is_some() || args.new.text.is_some() {
        bail!(
            InvalidInput,
            "with `each`, `new` has no `title` and no `text`"
        );
    }
    (ones.iter().zip(&args.each).enumerate())
        .map(|(k, (&at, each))| {
            let mut new = args.new.clone();
            (new.title, new.text) = (Some(each.title.clone()), each.text.clone());
            if k > 0 {
                // The key of the first, and the next free ones after it.
                for f in &mut new.fields {
                    let Some((field, v)) = f.split_once('=').filter(|(f, _)| unique(f)) else {
                        continue;
                    };
                    let Some(prefix) = create::key::number_prefix(v) else {
                        bail!(
                            InvalidInput,
                            "{field} '{v}' ends in no number: the other new items could not get \
                             the next ones"
                        );
                    };
                    *f = format!("{field}={prefix}#");
                }
            }
            one(
                data,
                all,
                &pieces::alone(all, &args.answers, at),
                &new,
                &args.item,
            )
        })
        .collect()
}

/// The new item of the pieces that go by `answers`.
fn one(
    data: &str,
    all: &[pieces::Piece],
    answers: &[Answer],
    new: &CreateArgs,
    item: &str,
) -> Result<New> {
    let dealt = pieces::deal(data, all, answers).1;
    let text = new.text.clone().unwrap_or_else(|| dealt.clone());
    if text.trim().is_empty() {
        bail!(InvalidInput, "nothing goes to the new item: say what does");
    }
    let edited = new.text.is_some();
    if !edited && !pieces::reads_as(data, all, answers, Answer::goes, &dealt) {
        return Err(otherwise(NEW));
    }
    let headed = super::heading_and_rest(&text).is_some();
    let given = (new.title.as_deref().map(str::trim)).filter(|t| !t.is_empty());
    if given.is_none() && !headed {
        bail!(InvalidInput, "give the new item a `title`");
    }
    let titled = given.is_none();
    let mut args = CreateArgs {
        like: Some(item.to_string()),
        text: Some(text.clone()),
        ..new.clone()
    };
    // A heading that goes there first is one below its title, not another title.
    let level = crate::markdown::headings(data).first().map(|h| h.1);
    if let (true, Some(level), Some(t)) = (!edited && headed, level, given) {
        args.text = Some(format!("{} {t}\n\n{text}", "#".repeat(level)));
        args.title = None;
    }
    Ok(New {
        args,
        text,
        edited,
        titled,
    })
}

/// The links to item `i` and the items `new`, and from them, that need a review.
fn to_review(ws: &Workspace, i: usize, new: &[usize]) -> Vec<form::ToReview> {
    let w = ws.snapshot().world();
    let listed = Listed::new(&w);
    let of = |r: ItemRef, out: bool| {
        (w.edges(r).iter())
            // One from an item to itself is there from both of its ends.
            .filter(|e| e.outgoing == out && (out || e.other != r))
            .filter(|e| listed.sees(e.other.project) && !w.item(e.other).obsolete)
            .filter(|e| crate::review::edge_word(&w, r, e).is_some())
            .map(|e| {
                let (from, to) = if e.outgoing {
                    (r, e.other)
                } else {
                    (e.other, r)
                };
                form::ToReview {
                    item: w.item(from).id.clone(),
                    name: ws.name_across(from),
                    link_type: w.link(e).link_type.clone(),
                    target: w.item(to).id.clone(),
                }
            })
            .collect::<Vec<_>>()
    };
    let all = std::iter::once(&i).chain(new).map(|n| ItemRef::local(*n));
    all.flat_map(|r| [of(r, false), of(r, true)].concat())
        .collect()
}

/// The links that change, by the item that has them, with whether the old one goes and which of
/// the new items it leads to.
struct Changes(BTreeMap<String, Vec<(Link, bool, Vec<usize>)>>);

/// What the answers of `args` change of the links to item `i`: refused where they are not those the item has
/// now, one is of an item that changed since it was shown, or one that nothing would ask about
/// again was not answered.
fn changes(ws: &Workspace, i: usize, name: &str, args: &SplitArgs) -> Result<Changes> {
    let now = incoming(ws, i);
    let all = links_to(ws, i);
    let named = |f: usize| {
        let it = ws.item(f);
        match crate::graph::item_key(ws.project(), it) {
            Some(key) => key,
            None if it.title.is_empty() => it.short_id().to_string(),
            None => format!("{} ({})", it.short_id(), it.title),
        }
    };
    let mut answered: Vec<(usize, &str)> = Vec::new();
    let mut out = Changes(BTreeMap::new());
    let mut open = Vec::new();
    for a in args.links.iter().filter(|a| !a.own) {
        let from = canonical_id(&a.from);
        let at = (now.iter())
            .find(|(f, t)| ws.item(*f).id == from && *t == a.link_type)
            .map(|(f, _)| *f);
        let Some(f) = at else {
            bail!(
                Conflict,
                "{} has no '{}' link to {name} any more; look at the split again",
                (ws.resolve(&from)).map_or_else(|_| a.from.clone(), named),
                a.link_type
            );
        };
        if answered.contains(&(f, &a.link_type)) {
            bail!(
                InvalidInput,
                "the '{}' link from {} is answered twice",
                a.link_type,
                named(f)
            );
        }
        answered.push((f, &a.link_type));
        let Some(answer) = a.answer else {
            if !ws.project().model.reviewed_type(&a.link_type) {
                open.push(named(f));
            }
            continue;
        };
        ws.check_shown(ItemRef::local(f), &a.expected)?;
        let to = parts(a, answer, args.each.len(), &named(f))?;
        if to.is_empty() {
            continue;
        }
        let it: &Item = ws.item(f);
        let links = (all.iter().filter(|(g, _)| *g == f))
            .map(|(_, n)| &it.links[*n])
            .filter(|l| l.link_type == a.link_type);
        (out.0.entry(it.id.clone()).or_default())
            .extend(links.map(|l| (l.clone(), !answer.stays(), to.clone())));
    }
    if let Some((f, t)) = (now.iter()).find(|(f, t)| !answered.contains(&(*f, t.as_str()))) {
        bail!(
            Conflict,
            "{} has a '{t}' link to {name} that was not there before; look at the split again",
            named(*f)
        );
    }
    if !open.is_empty() {
        bail!(
            InvalidInput,
            "say which part {} {} about: nothing will ask later, since the model does not review \
             these links",
            open.join(", "),
            if open.len() == 1 { "is" } else { "are" }
        );
    }
    Ok(out)
}

/// Which of the new items, `each` of them or, with 0, one, the link `what` leads to by `answer`:
/// none where it stays.
fn parts(a: &LinkAnswer, answer: Answer, each: usize, what: &str) -> Result<Vec<usize>> {
    let mut to = a.of.clone();
    to.sort_unstable();
    to.dedup();
    let fits = match (answer.goes(), each) {
        (false, _) | (_, 0) => to.is_empty(),
        (true, n) => to.last().is_some_and(|k| *k < n),
    };
    if !fits {
        bail!(
            InvalidInput,
            "say in `of` which of the new items {what} is about"
        );
    }
    if answer.goes() && to.is_empty() {
        to.push(0);
    }
    Ok(to)
}

impl Workspace {
    /// Refuse an answer about item `r` where it is not as it was shown, or that was not said.
    fn check_shown(&self, r: ItemRef, expected: &str) -> Result<()> {
        if expected.is_empty() {
            let name = self.name_across(r);
            bail!(InvalidInput, "give `expected`: the hash of {name} as shown");
        }
        self.check_expected_ref(r, expected)
    }
}

impl Changes {
    /// The change that takes off the link `l` as it is written.
    fn unlink(l: &Link) -> Change {
        Change::Unlink {
            link_type: Some(l.link_type.clone()),
            target: canonical_id(&l.target),
            project: Some(l.project.clone()),
        }
    }

    /// The unknown attributes of the links that go, and of the `own` ones that do.
    fn dropped(&self, own: &[Link]) -> Vec<String> {
        let went = self.0.values().flatten().filter(|(_, goes, _)| *goes);
        let went = went.map(|(l, ..)| l).chain(own);
        let all = went.flat_map(|l| l.unknown.iter().map(|(a, _)| a.clone()));
        all.collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    /// The changes with the new items `ids` as the targets, by the files as they are now.
    fn of(&self, ws: &Workspace, ids: &[String]) -> Result<Vec<(std::path::PathBuf, ItemChanges)>> {
        let w = ws.snapshot().world();
        let texts: Vec<Option<String>> = (ids.iter())
            .map(|id| {
                let new = ItemRef::local(ws.resolve(id)?);
                let text = ws.project().model.link_text;
                Ok(text.then(|| crate::linktext::text_for(&w, new)))
            })
            .collect::<Result<_>>()?;
        let mut out = Vec::new();
        for (from, links) in &self.0 {
            let mut changes = Vec::new();
            let mut pointed: Vec<&str> = Vec::new();
            for (l, goes, to) in links {
                let to = to.iter().map(|&k| NewLink {
                    link_type: l.link_type.clone(),
                    target: ids[k].clone(),
                    project: None,
                    reviewed: None,
                    text: texts[k].clone(),
                    unknown: Vec::new(),
                });
                let first = !pointed.contains(&l.link_type.as_str());
                pointed.push(&l.link_type);
                let (link_type, target) = (l.link_type.clone(), canonical_id(&l.target));
                // The same link written twice points there once.
                let mut to = to.filter(|_| first);
                if *goes {
                    changes.push(match to.next() {
                        Some(to) => Change::Retarget {
                            link_type,
                            target,
                            project: l.project.clone(),
                            to,
                        },
                        None => Changes::unlink(l),
                    });
                }
                changes.extend(to.map(Change::Link));
            }
            let path = ws.item(ws.resolve(from)?).path.clone();
            let id = from.clone();
            out.push((path, ItemChanges { id, changes }));
        }
        Ok(out)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ErrorKind;
    use crate::api::Access;
    use std::path::Path;

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n  - {name: rust, syntax: rust}\nitems:\n",
        "  - name: req\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-[0-9]+'}, unique: true, required: true}\n",
        "      - {name: prio, type: string}\n      - {name: status, type: string, suspect: false}\n",
        "  - {name: test}\n",
        "links:\n  - {name: refines, from: [req], to: [req], review: true}\n",
        "  - {name: verifies, from: [test], to: [req], review: true, require_incoming: true}\n",
        "  - {name: covers, from: [test], to: [req]}\n",
    );
    pub(crate) const TEXT: &str = "It turns on the lamp.\nIt logs it. The limit is 5 K.";
    pub(super) const SEEN: &str = "v2:sha256:0011223344556677";

    pub(super) fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-0000000000aa")
    }

    pub(super) fn link(of: &str, to: usize, reviewed: bool) -> String {
        let seen = match reviewed {
            true => format!(" reviewed=\"{SEEN}\""),
            false => String::new(),
        };
        format!("<tyr-link type=\"{of}\" target=\"{}\"{seen}/>", id(to))
    }

    fn req(n: usize, text: &str, links: &str) -> String {
        let id = id(n);
        format!(
            "<tyr-item id=\"{id}\" type=\"req\" key=\"R-{n}\" prio=\"high\" status=\"done\">\n\n## Title {n}\n\n{text}\n\n{links}\n</tyr-item>\n"
        )
    }

    pub(super) fn test(n: usize, links: &str) -> String {
        let id = id(n);
        format!("<tyr-item id=\"{id}\" type=\"test\">\n\n## Test {n}\n\n{links}\n</tyr-item>\n")
    }

    /// R-1 refines R-2 and has the tests 11 to 14, each in a file of its own.
    pub(crate) fn project(text: &str) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let put = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
        put("tyr-model.yaml", MODEL);
        let reqs = format!(
            "# Reqs\n\n{}\n{}",
            req(1, text, &link("refines", 2, true)),
            req(2, "Parent.", "")
        );
        put("reqs.md", &reqs);
        for n in 11..15 {
            put(&format!("t{n}.md"), &test(n, &link("verifies", 1, true)));
        }
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn args(ws: &Workspace, answers: &[Answer], links: &[Option<Answer>]) -> SplitArgs {
        let look = look(ws, "R-1").unwrap();
        SplitArgs {
            item: look.item.id,
            expected: look.hash,
            answers: answers.to_vec(),
            kept: None,
            new: CreateArgs {
                title: Some("Log it".into()),
                ..Default::default()
            },
            each: Vec::new(),
            links: (look.links.iter().zip(links))
                .map(|(l, a)| LinkAnswer {
                    from: l.from.id.clone(),
                    link_type: l.link_type.clone(),
                    expected: l.hash.clone(),
                    answer: *a,
                    ..Default::default()
                })
                .collect(),
        }
    }

    pub(crate) fn files(dir: &Path) -> BTreeMap<String, String> {
        (std::fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_file())
            .map(|p| {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(&p).unwrap())
            })
            .collect()
    }

    use Answer::*;
    const DEALT: [Answer; 3] = [Stays, New, Both];
    const TESTS: [Option<Answer>; 4] = [Some(Stays), Some(New), Some(Both), None];

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c811" type="unittest">
    /// A split writes both texts, the new item right after the old with what it takes and
    /// without the status, and each link as answered: one that stays or was not answered leaves
    /// its file byte for byte, one that goes points at the new item, one for both is there
    /// twice. No link pointed or added, nor either item's own, has a fingerprint, and the
    /// answer counts them. The rest of the file and the old item's other bytes stay.
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_deals_text_and_links() {
        let (d, mut ws) = project(TEXT);
        // Its own link was reviewed with the text it has.
        let parent = ws.item(ws.resolve("R-2").unwrap());
        let print = crate::review::fingerprint(&ws.project().model, parent);
        let reqs = d.path().join("reqs.md");
        let text = std::fs::read_to_string(&reqs).unwrap();
        std::fs::write(&reqs, text.replace(SEEN, &print)).unwrap();
        ws.refresh().unwrap();
        let was = files(d.path());
        let seen = look(&ws, "R-1").unwrap();
        assert_eq!(seen.links.len(), 4);
        assert!(seen.links.iter().all(|l| l.review));
        let a = args(&ws, &DEALT, &TESTS);
        let r = run(&mut ws, &a).unwrap();
        let now = files(d.path());
        let new = &r.new.id;
        assert_eq!(r.new.key.as_deref(), Some("R-3"));
        assert_eq!((r.stay, r.went, r.both, r.open), (2, 1, 1, 1));
        // Three to the old one, two to the new, one from each to the parent.
        assert_eq!(r.to_review, 7);
        for f in ["t11.md", "t14.md"] {
            assert_eq!(now[f], was[f]);
        }
        let old_link = link("verifies", 1, true);
        let new_link = format!("<tyr-link type=\"verifies\" target=\"{new}\"/>");
        assert_eq!(now["t12.md"], was["t12.md"].replace(&old_link, &new_link));
        let both = format!("{old_link}\n{new_link}");
        assert_eq!(now["t13.md"], was["t13.md"].replace(&old_link, &both));
        let made = &now["reqs.md"];
        let old = req(
            1,
            "It turns on the lamp.\nThe limit is 5 K.",
            &link("refines", 2, false),
        );
        assert!(made.starts_with(&format!("# Reqs\n\n{old}")), "{made}");
        assert!(made.ends_with(&req(2, "Parent.", "")), "{made}");
        let it = ws.item(ws.resolve(new).unwrap());
        assert_eq!(it.data, "## Log it\n\nIt logs it. The limit is 5 K.");
        assert_eq!(it.links.len(), 1);
        assert!(it.links[0].reviewed.is_none());
        assert_eq!(
            it.raw_fields.iter().filter(|f| f.value == "high").count(),
            1
        );
        assert!(!it.fields.contains_key("status"));
        assert_eq!(made.matches("R-3").count(), 1);
        let split = r.new.like.unwrap().split.unwrap();
        assert!(split.gone.is_empty() && split.leads_nothing.is_none());
        assert_eq!((split.to_review, split.own_to_review), (3, 1));
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c812" type="unittest">
    /// When the write fails at any of the files, the last test's too, each file is as it was
    /// before, byte for byte, with no file more, and the workspace shows them so.
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_that_fails_changes_nothing() {
        let (d, mut ws) = project(TEXT);
        let all = args(&ws, &DEALT, &[Some(New); 4]);
        for file in ["reqs.md", "t11.md", "t14.md"] {
            let was = files(d.path());
            let path = d.path().join(file);
            let mut mode = std::fs::metadata(&path).unwrap().permissions();
            mode.set_readonly(true);
            std::fs::set_permissions(&path, mode.clone()).unwrap();
            let e = run(&mut ws, &all).unwrap_err();
            #[allow(clippy::permissions_set_readonly_false)]
            mode.set_readonly(false);
            std::fs::set_permissions(&path, mode).unwrap();
            assert!(e.message.contains(file), "{e}");
            assert_eq!(files(d.path()), was, "{file}");
            assert_eq!(ws.project().items.len(), 6);
        }
        let e = run(
            &mut ws,
            &SplitArgs {
                new: CreateArgs {
                    title: Some("X".into()),
                    fields: vec!["prio=high".into(), "nope=1".into()],
                    ..Default::default()
                },
                ..all.clone()
            },
        );
        assert!(e.unwrap_err().message.contains("nope"));
        assert_eq!(run(&mut ws, &all).unwrap().went, 4);
    }

    /// <tyr-item id="ad87623e-ef20-45d9-a4c0-d062ef0daf57" type="unittest">
    /// Into a new file in a new folder a split writes both, and taken back leaves neither. Where
    /// an ignore file keeps tyr from reading the new file, or its folder cannot be made, the
    /// split is refused with the reason, and no file or folder is left of it.
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_split_into_a_new_file() {
        let (d, mut ws) = project(TEXT);
        let was = files(d.path());
        let mut a = args(&ws, &DEALT, &TESTS);
        a.new.file = Some("a/b/new.md".into());
        let r = run(&mut ws, &a).unwrap();
        assert_eq!(r.new.file.as_deref(), Some("a/b/new.md"));
        let made = std::fs::read_to_string(d.path().join("a/b/new.md")).unwrap();
        assert!(made.contains("It logs it."), "{made}");
        assert!(!files(d.path())["reqs.md"].contains("It logs it."));
        assert_eq!(ws.item(ws.resolve(&r.new.id).unwrap()).file, "a/b/new.md");
        let undo = undo::UndoArgs {
            undo: r.undo.unwrap(),
        };
        undo::run(&mut ws, &undo).unwrap();
        assert_eq!(files(d.path()), was);
        assert!(!d.path().join("a").exists());

        std::fs::write(d.path().join(".tyrignore"), "a/\n").unwrap();
        let mut was = files(d.path());
        let e = run(&mut ws, &a).unwrap_err();
        assert!(e.message.contains("would not read a/b/new.md"), "{e}");
        assert!(e.message.contains(".tyrignore"), "{e}");
        assert_eq!(files(d.path()), was);
        assert!(!d.path().join("a").exists());
        std::fs::remove_file(d.path().join(".tyrignore")).unwrap();
        std::fs::write(d.path().join("a"), "").unwrap();
        was = files(d.path());
        run(&mut ws, &a).unwrap_err();
        assert_eq!(files(d.path()), was);
        assert_eq!(ws.project().items.len(), 6);
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c813" type="unittest">
    /// Refused, with nothing written, is a split of what is no longer so: the item changed, a
    /// test that was answered for changed on disk, lost its link or is new; also a test left
    /// unanswered whose link is not reviewed, nothing for either item, and no title.
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_changed_since_it_was_shown_is_refused() {
        let refused = |change: &dyn Fn(&Path), edit: &dyn Fn(&mut SplitArgs), why: &str| {
            let (d, mut ws) = project(TEXT);
            let mut a = args(&ws, &DEALT, &TESTS);
            edit(&mut a);
            change(d.path());
            let was = files(d.path());
            let e = run(&mut ws, &a).expect_err(why);
            assert!(e.message.contains(why), "{why}: {e}");
            assert_eq!(files(d.path()), was, "{why}");
        };
        let put = |p: &Path, f: &str, t: String| std::fs::write(p.join(f), t).unwrap();
        let same = |_: &Path| ();
        let asked = |_: &mut SplitArgs| ();
        let more = |t: &str| format!("{} More.", link(t, 1, true));
        refused(
            &|p| put(p, "reqs.md", req(1, "It turns on.", "") + &req(2, "", "")),
            &asked,
            "changed since",
        );
        refused(
            &|p| put(p, "t11.md", test(11, &more("verifies"))),
            &asked,
            "changed since",
        );
        refused(
            &|p| put(p, "t12.md", test(12, &link("verifies", 2, true))),
            &asked,
            "no 'verifies' link to R-1 any more",
        );
        let covers = link("covers", 1, false);
        let new = test(15, &covers);
        let has = |p: &Path| put(p, "t15.md", new.clone());
        refused(&has, &asked, "that was not there before");
        let nobody = |a: &mut SplitArgs| {
            a.links.push(LinkAnswer {
                from: id(15),
                link_type: "covers".into(),
                ..Default::default()
            });
        };
        let (d, _) = project(TEXT);
        has(d.path());
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let mut a = args(&ws, &DEALT, &TESTS);
        nobody(&mut a);
        let was = files(d.path());
        let e = run(&mut ws, &a).unwrap_err();
        assert!(
            e.message
                .contains("say which part 0000000f (Test 15) is about"),
            "{e}"
        );
        assert_eq!(files(d.path()), was);
        refused(
            &same,
            &|a| a.answers = vec![New; 3],
            "nothing but its title",
        );
        refused(&same, &|a| a.answers = vec![Stays; 3], "nothing goes");
        refused(&same, &|a| a.answers = vec![New], "3 pieces and 1 answers");
        refused(&same, &|a| a.new.title = None, "`title`");
        refused(&same, &|a| a.expected.clear(), "give `expected`");
        refused(&same, &|a| a.links[1].expected.clear(), "give `expected`");
        refused(&same, &|a| a.new.prose = Some("x".into()), "`prose`");
        let mut read_only = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let kind = run(&mut read_only, &a).unwrap_err().kind;
        assert_eq!(kind, ErrorKind::ReadOnly);
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c814" type="unittest">
    /// A sentence that says two things goes to both, and each text is written as it was edited:
    /// the title of the old item stays, the words in neither are named, and the new item has no
    /// test until a link says so, whatever tests the old one has.
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn edited_texts_are_written() {
        let (d, mut ws) = project("It turns on the lamp and logs the temperature.");
        let mut a = args(&ws, &[Both], &[Some(Stays); 4]);
        a.kept = Some("It turns on the lamp.".into());
        a.new.text = Some("The software logs the temperature.".into());
        let r = run(&mut ws, &a).unwrap();
        let text = |i: &str| ws.item(ws.resolve(i).unwrap()).data.clone();
        assert_eq!(text("R-1"), "## Title 1\n\nIt turns on the lamp.");
        assert_eq!(
            text("R-3"),
            "## Log it\n\nThe software logs the temperature."
        );
        let split = r.new.like.unwrap().split.unwrap();
        assert_eq!(split.gone, ["and"]);
        assert_eq!((r.stay, r.went, r.both), (4, 0, 0));
        let untested = |ws: &Workspace| -> Vec<String> {
            let r = crate::api::coverage::run(ws, &Default::default()).unwrap();
            let v = serde_json::to_value(&r).unwrap();
            let v = v.to_string();
            ["R-1", "R-3"]
                .iter()
                .filter(|k| v.contains(&format!("\"{k}\"")))
                .map(|k| k.to_string())
                .collect()
        };
        assert_eq!(untested(&ws), ["R-3"]);
        drop(d);
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c816" type="unittest">
    /// Parts below headings of their own are dealt with them: a heading that stays or goes, also
    /// as the first of the new text, stays a heading below the title. An attribute tyr does not
    /// know, such as who reviewed a link, does not go with it, and the answer names it.
    /// <tyr-link type="verifies" target="2073e7e4-ca68-4b7a-994b-c38a53f51cfa"></tyr-link>
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_in_a_text_are_dealt() {
        let text = "One. Two.\n\n### Notes\n\nN.";
        let split = |answers: &[Answer]| {
            let (d, mut ws) = project(text);
            let t = test(11, &link("verifies", 1, true).replace("/>", " by=\"me\"/>"));
            std::fs::write(d.path().join("t11.md"), t).unwrap();
            ws.refresh().unwrap();
            let a = args(&ws, answers, &TESTS.map(|_| Some(New)));
            let r = run(&mut ws, &a).unwrap();
            assert_eq!(r.dropped, ["by"]);
            assert!(!files(d.path())["t11.md"].contains("by="));
            let gone = r.new.like.unwrap().split.unwrap().gone;
            assert!(gone.is_empty(), "{gone:?}");
            ["R-1", "R-3"].map(|i| ws.item(ws.resolve(i).unwrap()).data.clone())
        };
        assert_eq!(
            split(&[Stays, New, Stays, Stays]),
            ["## Title 1\n\nOne.\n\n### Notes\n\nN.", "## Log it\n\nTwo."]
        );
        assert_eq!(
            split(&[Stays, Stays, New, New]),
            ["## Title 1\n\nOne. Two.", "## Log it\n\n### Notes\n\nN."]
        );
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c815" type="unittest">
    /// Entries of a list, a formula, a table, a reference and sentences dealt to either and to
    /// both leave every word in the item it was dealt to, in Markdown and in a `///` comment,
    /// with either line end; the other lines of the file, the code among them, stay as they
    /// are.
    /// <tyr-link type="verifies" target="2073e7e4-ca68-4b7a-994b-c38a53f51cfa"></tyr-link>
    /// <tyr-link type="verifies" target="8206cde1-e4f8-4693-94f0-a35a073f2e70"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_word_is_written() {
        let text = "It stops when:\n- one is\n  here,\n- two, or\n- three.\n\nThe force is $F = 1. A$. See `x. Y`! It is\nso.\n\n| a | b |\n|---|---|\n| 1. X | 2 |\n\nLast.";
        for (rust, crlf) in [(false, false), (false, true), (true, false), (true, true)] {
            let nl = |t: &str| match crlf {
                true => t.replace('\n', "\r\n"),
                false => t.to_string(),
            };
            for seed in 0..6usize {
                let d = tempfile::tempdir().unwrap();
                let put = |f: &str, t: &str| std::fs::write(d.path().join(f), nl(t)).unwrap();
                put("tyr-model.yaml", MODEL);
                let commented = |t: &str| -> String {
                    t.lines()
                        .map(|l| format!("/// {l}").trim_end().to_string() + "\n")
                        .collect()
                };
                let after = "fn a() { b(1); }\n\nfn c() {}\n";
                let item = req(1, text, "");
                match rust {
                    true => put("a.rs", &(commented(&item) + after)),
                    false => put("a.md", &(item + "\nAfter it.\n")),
                }
                let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
                let look = look(&ws, "R-1").unwrap();
                let all = pieces::pieces(&look.text);
                assert_eq!(all.len(), 9, "{all:?}");
                let answers: Vec<Answer> = (0..all.len())
                    .map(|k| [Both, Stays, New][(k + seed * (k / 2 + 1)) % 3])
                    .collect();
                let mut a = args(&ws, &answers, &[]);
                if rust {
                    let lines = commented(&req(1, text, "")).lines().count();
                    a.new.line = Some(lines + 3);
                    a.new.file = Some("a.rs".into());
                }
                let r = run(&mut ws, &a).unwrap_or_else(|e| panic!("{answers:?}: {e}"));
                for (id, takes) in [
                    (look.item.id, Answer::stays as fn(Answer) -> bool),
                    (r.new.id, Answer::goes),
                ] {
                    let now = &ws.item(ws.resolve(&id).unwrap()).data;
                    let due: String = (all.iter().zip(&answers))
                        .filter(|(_, a)| takes(**a))
                        .map(|(p, _)| solid(&look.text[p.range.clone()]))
                        .collect();
                    assert!(solid(now).ends_with(&due), "{answers:?} {due}: {now}");
                }
                let file = std::fs::read_to_string(d.path().join(match rust {
                    true => "a.rs",
                    false => "a.md",
                }))
                .unwrap();
                assert_eq!(crlf, file.contains("\r\n"));
                assert_eq!(file.matches('\n').count(), file.lines().count());
                if rust {
                    let code: String = (file.lines())
                        .filter(|l| !l.starts_with("///"))
                        .map(|l| l.to_string() + "\n")
                        .collect();
                    assert_eq!(code, after);
                } else {
                    assert!(file.ends_with(&nl("\nAfter it.\n")), "{file}");
                }
            }
        }
    }
}
