//! `create --like ITEM`: a new item with the type, the short field values and the links
//! upstream of another (ADR 0064). [`taken`] is the one rule of what is taken, for every
//! front end; nothing is left out or taken that the answer does not name.

pub mod look;
pub mod pieces;
pub mod split;

use std::collections::BTreeSet;

use super::*;
use crate::api::{self, ItemSummary};
use crate::exceptions;
use crate::graph::{ItemRef, World};
use crate::model::Direction;
use crate::query::Query;
use crate::scan::{Item, Link};
use crate::users::{Listed, Users};

/// Why something of the original is not in the new item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// A unique field: no two items have the same value.
    Unique,
    /// Text over several lines: it says what the original says.
    LongText,
    /// Read by an exception that excuses the original from a link it would otherwise need.
    Excuses,
    /// Its type names values that mean an item is decided (`done:`).
    Decided,
    /// Left out of reviews (`suspect: false`), as states such as a status are.
    NotReviewed,
    /// A link to an item downstream, such as a test.
    Downstream,
    /// A link to an obsolete item.
    Obsolete,
    /// A link to an item that is not there, or whose project is not available.
    Missing,
    /// A link to the original itself.
    Itself,
    /// A field, link type or attribute the model or tyr does not know.
    Unknown,
    /// A value or link the model does not allow.
    NotAllowed,
}

impl Why {
    /// The words of every front end, after the name in brackets.
    pub fn words(self) -> &'static str {
        match self {
            Why::Unique => "unique",
            Why::LongText => "long text",
            Why::Excuses => "excuses it from a link",
            Why::Decided => "a status is never taken",
            Why::NotReviewed => "outside a review",
            Why::Downstream => "downstream",
            Why::Obsolete => "obsolete",
            Why::Missing => "not found",
            Why::Itself => "to itself",
            Why::Unknown => "not known",
            Why::NotAllowed => "not allowed by the model",
        }
    }
}

/// Something of the original that the new item does not have.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LeftOut {
    /// The field's name, or the link as `LINKTYPE → ITEM`.
    pub name: String,
    pub why: Why,
}

/// A link of the original, for the new item: always without a fingerprint, since nobody has
/// compared the new text with the target.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LikeLink {
    pub link_type: String,
    pub to: ItemSummary,
    /// Links of this type are reviewed: this one needs a review.
    pub review: bool,
    #[serde(skip)]
    pub(crate) at: ItemRef,
    #[serde(skip)]
    pub(crate) link: edit::NewLink,
}

impl LikeLink {
    /// `refines → SYS-2`, as [`LeftOut::name`] names a link.
    pub(crate) fn words(&self) -> String {
        format!("{} → {}", self.link_type, self.to.full_name())
    }
}

/// What a new item like another takes of it, and what not, each with the reason.
#[derive(Debug, Clone, Default)]
pub struct Taken {
    /// Field values as written.
    pub fields: Vec<(String, String)>,
    pub links: Vec<LikeLink>,
    pub left_out: Vec<LeftOut>,
}

/// What `create` with `like` answers beside the item it made.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Like {
    /// The item the new one is like.
    pub item: ItemSummary,
    /// The field values taken; those given in the call are not among them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fields: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<LikeLink>,
    /// What the original has and the new item has not, nor was it given in the call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<LeftOut>,
    /// The items that link to the original, those downstream such as its tests first: none
    /// links to the new one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_from: Vec<ItemSummary>,
    /// How to point the link of the first of them at the new item, or to have it link to both.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// Projects that are not available, whose items may link to the original too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
    /// The links the new item needs not have by an exception of the model, with its reason:
    /// nobody has decided that for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excused: Vec<String>,
    /// With `prose`: the original without the piece.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<split::Split>,
}

/// The fields and link types that excuse item `r` from a link it would need without them:
/// what the queries of the exceptions true for it read, what a derived field is computed
/// from included.
fn excused_by(w: &World, r: ItemRef, def: &ItemType) -> (BTreeSet<String>, BTreeSet<String>, bool) {
    let (mut fields, mut links, mut all_links) = (BTreeSet::new(), BTreeSet::new(), false);
    let listed = Listed::new(w);
    for x in exceptions::excusing(w, r, &|k| listed.sees(k)) {
        let Ok(q) = Query::compile(&x.exception.items) else {
            continue;
        };
        let reads = q.reads_of();
        let named: Vec<&String> = reads.fields().chain(&reads.asked).collect();
        // `fields` as a whole: any of them may be why.
        if reads.names.contains("fields") && reads.in_fields.is_empty() && reads.asked.is_empty() {
            fields.extend(def.fields.iter().map(|f| f.name.clone()));
        }
        fields.extend(named.into_iter().cloned());
        links.extend(reads.links.iter().cloned());
        all_links |= reads.names.contains("links");
    }
    // A derived field is there as soon as what it is computed from is.
    let mut open: Vec<String> = fields.iter().cloned().collect();
    while let Some(name) = open.pop() {
        let derive = def.field(&name).and_then(|f| f.derive.as_ref());
        for d in derive.into_iter().flat_map(|d| &d.deps) {
            if fields.insert(d.clone()) {
                open.push(d.clone());
            }
        }
    }
    (fields, links, all_links)
}

/// What a new item like item `i` takes of it, and what not: the one rule for every front end.
pub fn taken(ws: &Workspace, i: usize) -> Taken {
    let mut out = Taken::default();
    let (it, model) = (ws.item(i), &ws.project().model);
    let Some(def) = model.item_type(&it.item_type) else {
        return out;
    };
    let w = ws.snapshot().world();
    let (excusing, excusing_links, any_link) = excused_by(&w, ItemRef::local(i), def);
    let mut left = |name: String, why: Why| {
        if !out.left_out.iter().any(|l| l.name == name) {
            out.left_out.push(LeftOut { name, why });
        }
    };
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    for f in &it.raw_fields {
        for (name, _) in &f.unknown {
            left(name.clone(), Why::Unknown);
        }
        // A field written twice is reported by the check: its first value counts.
        if !seen.insert(&f.name) || f.value.trim().is_empty() {
            continue;
        }
        let Some(fd) = def.field(&f.name) else {
            left(f.name.clone(), Why::Unknown);
            continue;
        };
        let value = f.value.trim();
        let why = if fd.derive.is_some() {
            Some(Why::NotAllowed)
        } else if fd.unique {
            Some(Why::Unique)
        } else if fd.kind.is_long() {
            Some(Why::LongText)
        } else if excusing.contains(&f.name) {
            Some(Why::Excuses)
        } else if !fd.done.is_empty() {
            Some(Why::Decided)
        } else if !fd.suspect {
            Some(Why::NotReviewed)
        } else if fd.parse(value).is_err() {
            Some(Why::NotAllowed)
        } else {
            None
        };
        match why {
            Some(why) => left(f.name.clone(), why),
            None => out.fields.push((f.name.clone(), value.to_string())),
        }
    }
    for (l, to) in it.links.iter().zip(targets(&w, i)) {
        let (name, link) = match to {
            Some(to) => (
                format!("{} → {}", l.link_type, ws.name_across(to)),
                link_like(ws, &w, it, l, to),
            ),
            None => (
                format!("{} → {}", l.link_type, crate::scan::short_id(&l.target)),
                Err(Why::Missing),
            ),
        };
        for (attribute, _) in &l.unknown {
            left(attribute.clone(), Why::Unknown);
        }
        let link = match link {
            Ok(_) if to == Some(ItemRef::local(i)) => Err(Why::Itself),
            Ok(_) if any_link || excusing_links.contains(&l.link_type) => Err(Why::Excuses),
            link => link,
        };
        match link {
            Err(why) => left(name, why),
            Ok(link) => {
                let same = |x: &LikeLink| {
                    x.link_type == link.link_type
                        && (&x.link.target, &x.link.project)
                            == (&link.link.target, &link.link.project)
                };
                if !out.links.iter().any(same) {
                    out.links.push(link);
                }
            }
        }
    }
    out
}

/// The item that each link of item `i` leads to, by its id or its key.
pub(in crate::api) fn targets(w: &World, i: usize) -> Vec<Option<ItemRef>> {
    let me = ItemRef::local(i);
    let mut out = vec![None; w.item(me).links.len()];
    for e in w.edges(me).iter().filter(|e| e.outgoing) {
        out[e.link] = Some(e.other);
    }
    for (l, to) in w.item(me).links.iter().zip(&mut out) {
        *to = to.or_else(|| crate::linktext::by_key(w, 0, l));
    }
    out
}

/// The link `l` of `it` to `to` for an item like it, or why it gets none.
fn link_like(
    ws: &Workspace,
    w: &World,
    it: &Item,
    l: &Link,
    to: ItemRef,
) -> std::result::Result<LikeLink, Why> {
    let model = &ws.project().model;
    if !model.has_link(&l.link_type) {
        return Err(Why::Unknown);
    }
    if model.direction(&l.link_type, &it.item_type, &w.type_name(to, 0)) == Direction::Down {
        return Err(Why::Downstream);
    }
    link_too(ws, w, it, l, to)
}

/// [`link_like`], also of a link to an item downstream.
pub(in crate::api) fn link_too(
    ws: &Workspace,
    w: &World,
    it: &Item,
    l: &Link,
    to: ItemRef,
) -> std::result::Result<LikeLink, Why> {
    let model = &ws.project().model;
    let (target, type_name) = (w.item(to), w.type_name(to, 0));
    if target.obsolete {
        return Err(Why::Obsolete);
    }
    if target.id.is_empty()
        || !(model.links_between(&it.item_type, &type_name)).contains(&l.link_type.as_str())
    {
        return Err(Why::NotAllowed);
    }
    Ok(LikeLink {
        link_type: l.link_type.clone(),
        to: ws.summary_ref(to),
        at: to,
        review: model.reviewed_type(&l.link_type),
        link: edit::NewLink {
            link_type: l.link_type.clone(),
            target: target.id.clone(),
            project: (!to.is_local())
                .then(|| w.ids[to.project].map(str::to_string))
                .flatten(),
            reviewed: None,
            text: (model.link_text).then(|| crate::linktext::text_for(w, to)),
            unknown: Vec::new(),
        },
    })
}

/// `args` with what `like` gives where the call says nothing: the type, the file of a heading
/// or line, and the place right after the original in a Markdown document.
pub(in crate::api) fn placed(ws: &Workspace, args: &CreateArgs) -> Result<CreateArgs> {
    let mut out = args.clone();
    let Some(like) = &args.like else {
        return Ok(out);
    };
    ws.require_write("create items")?;
    let it = ws.item(ws.resolve_own(like, "make an item like")?);
    let name = crate::graph::key_or_short(ws.project(), it);
    if out.item_type.is_empty() {
        out.item_type = it.item_type.clone();
    } else if out.item_type != it.item_type {
        bail!(
            InvalidInput,
            "{name} is a {}, not a {}: an item like it has its type, which can be left out",
            it.item_type,
            out.item_type
        );
    }
    if out.after.is_some() || out.before.is_some() || out.file.is_some() {
        return Ok(out);
    }
    if out.under.is_some() || out.line.is_some() {
        out.file = Some(it.path.clone());
        return Ok(out);
    }
    let markdown = (ws.project().model.file_type_for(&it.path)).is_some_and(FileType::is_markdown);
    if !markdown {
        bail!(
            InvalidInput,
            "{name} is in a source file, where the new item needs a place: give `line`, the \
             line of the code it is about (with `file` for another file), or `after` or `before` \
             an item, whose comment it then shares"
        );
    }
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "{name} has no id; run `tyr check --fix` first"
        );
    }
    out.after = Some(it.id.clone());
    Ok(out)
}

/// Whether `expected` of `create` with `like` is an item's hash ([`Item::hash`]), and not the
/// code on a line.
pub(in crate::api) fn is_hash(expected: &str) -> bool {
    expected.starts_with(crate::review::PREFIX)
        || expected.len() == 16 && expected.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The active items of the projects listed that link to item `me`, those downstream of it (its
/// tests) first: whether it is upstream, the item, the type of its link.
fn linking(w: &World, me: ItemRef) -> Vec<(bool, ItemRef, String)> {
    let listed = Listed::new(w);
    let mut from: Vec<(bool, ItemRef, String)> = Vec::new();
    for e in w.edges(me) {
        if !e.outgoing
            && e.other != me
            && listed.sees(e.other.project)
            && !w.item(e.other).obsolete
            && !from.iter().any(|(_, r, _)| *r == e.other)
        {
            let up = w.direction(me, &e) == Direction::Up;
            from.push((up, e.other, w.link(&e).link_type.clone()));
        }
    }
    from.sort_by_key(|(up, r, _)| (*up, *r));
    from
}

impl Like {
    /// Of a new item like item `i`, of which `taken` is what the call left to take.
    pub(super) fn new(ws: &Workspace, i: usize, taken: Taken) -> Like {
        Like {
            item: ws.summary(i),
            fields: taken.fields.into_iter().collect(),
            links: taken.links,
            left_out: taken.left_out,
            linked_from: Vec::new(),
            hint: None,
            unavailable: Vec::new(),
            excused: Vec::new(),
            split: None,
        }
    }

    /// What to say when the new item `made`, right after the original, stands above items whose
    /// titles are below the original's: a reader now takes them for the new one's.
    pub(super) fn over_others(&self, ws: &Workspace, made: usize) -> Option<String> {
        let (new, old) = (
            ws.item(made),
            ws.item(*ws.graph().by_id.get(&self.item.id)?),
        );
        let next_to = |a: &Item, b: &Item| {
            !(ws.project().items.iter())
                .any(|x| x.path == a.path && x.line > a.line && x.line < b.line)
        };
        let markdown =
            (ws.project().model.file_type_for(&new.path)).is_some_and(FileType::is_markdown);
        if !markdown || new.path != old.path || old.line > new.line || !next_to(old, new) {
            return None;
        }
        let text = String::from_utf8(crate::store::read(&new.path).ok()?).ok()?;
        let headings = crate::markdown::headings(&text);
        let (_, level, _) =
            (headings.iter()).find(|h| h.0 + 1 >= new.line && h.0 < new.end_line)?;
        let end = (headings.iter())
            .find(|h| h.0 >= new.end_line && h.1 <= *level)
            .map_or(usize::MAX, |h| h.0);
        let below = |x: &&Item| {
            x.path == new.path
                && x.line > new.end_line
                && x.line <= end
                && (headings.iter()).any(|h| h.0 + 1 >= x.line && h.0 < x.end_line)
        };
        let items = || ws.project().items.iter().filter(below);
        let first = items().min_by_key(|x| x.line)?;
        let last = items().max_by_key(|x| x.line)?;
        // The original's only where the first heading below is one of an item, deeper.
        let deeper = (headings.iter())
            .find(|h| h.0 >= new.end_line)
            .is_some_and(|h| h.1 > *level && h.0 < first.end_line);
        let name = |x: &Item| crate::graph::key_or_short(ws.project(), x);
        let words = |x: &Item| api::command_word(&name(x));
        deeper.then(|| {
            crate::hint!(
                "{} below it stood under {} and now reads as part of the new item; \
                 `tyr move {} --after {}` puts it after them",
                name(first),
                name(old),
                words(new),
                words(last)
            )
        })
    }

    /// Once the new item `made` is written and read: who links to the original, and from
    /// which links an exception excuses the new item.
    pub(in crate::api) fn settle(&mut self, ws: &Workspace, made: usize) {
        let w = ws.snapshot().world();
        let Some(item) = ws.summary_of(&self.item.id) else {
            return;
        };
        self.item = item;
        let Some(&me) = ws.graph().by_id.get(&self.item.id) else {
            return;
        };
        let (me, new) = (ItemRef::local(me), ItemRef::local(made));
        let listed = Listed::new(&w);
        let mut from = linking(&w, me);
        from.retain(|(_, r, _)| *r != new);
        self.linked_from = from.iter().map(|(_, r, _)| ws.summary_ref(*r)).collect();
        self.unavailable = (Users::new(&w).unknown.iter())
            .map(|p| p.to_string())
            .collect();
        self.hint = (from.iter().find(|(_, r, _)| r.is_local())).map(|(_, r, link_type)| {
            let (one, new, old) = (ws.name_across(*r), ws.name_across(new), ws.name_across(me));
            let reviewed = ws.project().model.reviewed_type(link_type);
            let instead = api::point_at_command(std::slice::from_ref(&one), None, &new, &old);
            let both = api::link_command(&one, link_type, &new, reviewed);
            crate::hint!(
                "one that belongs to {new}: `{}`; to both: `{}`",
                instead,
                both
            )
        });
        self.excused = (exceptions::excusing(&w, new, &|k| listed.sees(k)).iter())
            .map(|x| {
                format!(
                    "'{}' link {} it: {}",
                    x.rule.name,
                    if x.incoming { "to" } else { "from" },
                    x.exception.reason
                )
            })
            .collect();
    }
}
