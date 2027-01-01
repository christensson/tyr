//! What a UI asks before links of one item, or of several chosen together, are pointed at
//! another item or removed: which links there are ([`linked`]), and what would change, in
//! words, with the call of `link` or `unlink` that does it ([`look`]). Both UIs show these
//! words and make this call, and say what was done with [`LinkResult::pointed`] and
//! [`LinkManyResult::said`].

use serde::{Deserialize, Serialize};

use super::{LinkArgs, LinkManyResult, LinkResult, UnlinkArgs, look_unlink, removing};
use crate::api::chosen::CodeCount;
use crate::api::{ItemSummary, Workspace};
use crate::graph::World;
use crate::scan::{Link, canonical_id};
use crate::{Result, bail, err};

/// What `POST /api/v1/projects/{project}/ops/links` takes: a read for the web UI alone as
/// `places` is. It answers with [`LinksLook`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinksArgs {
    /// The ids of the items whose links are to change.
    pub items: Vec<String>,
    /// The links that are to change, and how: what that would do is looked at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ask: Option<LinkAsk>,
}

/// Links to point at another item, or to remove: those of one type that lead to one item.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkAsk {
    pub link_type: String,
    /// Where they lead ([`Linked::target`]).
    pub old: String,
    /// The item to point them at, by its id, `PROJECT:ID` in another project; none: they are
    /// removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
}

/// The answer to [`LinksArgs`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LinksLook {
    /// The links the items have now.
    pub links: Vec<Linked>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<Look>,
    /// Why what is asked for cannot be.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refused: Option<String>,
}

/// The links of one type to one item that some of the items have.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Linked {
    pub link_type: String,
    /// Where they lead; an item that is gone, or whose project is not available, is named as
    /// the links are written.
    pub to: ItemSummary,
    /// The same as `instead_of` and `unlink` take it: its id, `PROJECT:ID` in another project.
    pub target: String,
    /// How many of the items have it.
    pub items: usize,
    /// The types of these items: a new target must be allowed from each.
    pub types: Vec<String>,
}

impl Linked {
    /// `verifies → SW-1 Title`, as both UIs list it.
    pub fn shown(&self) -> String {
        let gone = if self.to.obsolete { " (obsolete)" } else { "" };
        let (ty, name) = (&self.link_type, self.to.full_name());
        format!("{ty} → {name} {}{gone}", self.to.title)
    }

    /// `3 of 5 items`: how many of `all` items have it.
    pub fn of(&self, all: usize) -> String {
        format!("{} of {all} items", self.items)
    }
}

/// What a change of links would do, and how it is made.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Look {
    /// What happens.
    pub main: String,
    /// The links, by what they change from and to, with the first of their items.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
    /// What stays as it is, or is not taken over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    /// What to think of before: above all that a pointed link needs a review.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warns: Vec<String>,
    /// How many links change.
    pub links: usize,
    /// The operation that makes the change, and its arguments: with the hashes of all the
    /// items looked at, so that it is refused when one of them changed since.
    pub op: String,
    pub args: serde_json::Value,
    /// The hash of the item they are to point at, as it was looked at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_hash: Option<String>,
}

/// The call that makes a change of links.
#[derive(Debug, Clone)]
pub enum Call {
    Point(LinkArgs),
    Remove(UnlinkArgs),
}

/// Whether `n` things take the word for one.
fn one<'a>(n: usize, one: &'a str, more: &'a str) -> &'a str {
    if n == 1 { one } else { more }
}

fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", one(n, "", "s"))
}

/// The first of the items `names`, and how many of `count` are not named.
fn some(names: &[String], count: usize) -> String {
    const SHOWN: usize = 3;
    let first = names[..names.len().min(SHOWN)].join(", ");
    match count.saturating_sub(SHOWN) {
        0 => first,
        n => format!("{first} and {n} more"),
    }
}

/// Where link `l` leads, as [`Linked::target`] has it. Two links are one here where
/// `instead_of` would move both: they lead to one item, or are written alike and lead nowhere.
fn target(w: &World, l: &Link) -> String {
    match removing::leads_as_written(w, l) {
        Some(r) => {
            let id = &w.item(r).id;
            match w.ids[r.project].filter(|_| !r.is_local()) {
                Some(p) => format!("{p}:{id}"),
                None => id.clone(),
            }
        }
        None => match l.project.as_deref().filter(|p| Some(*p) != w.ids[0]) {
            Some(p) => format!("{p}:{}", canonical_id(&l.target)),
            None => canonical_id(&l.target),
        },
    }
}

/// `ask` with where its links lead as [`linked`] says it, when `old` is what one of them is
/// written with instead: `show` gives a link to an item that is gone, or named by its key, as
/// it is written.
fn as_listed(ws: &Workspace, items: &[usize], links: &[Linked], ask: &LinkAsk) -> LinkAsk {
    let of_type = |l: &&Linked| l.link_type == ask.link_type;
    if (links.iter().filter(of_type)).any(|l| l.target == ask.old) {
        return ask.clone();
    }
    let w = ws.snapshot().world();
    let written = |l: &&Link| match &l.project {
        Some(p) => format!("{p}:{}", l.target) == ask.old,
        None => l.target == ask.old,
    };
    let found = (items.iter().flat_map(|&i| &ws.item(i).links))
        .find(|l| l.link_type == ask.link_type && written(l));
    LinkAsk {
        old: found.map_or_else(|| ask.old.clone(), |l| target(&w, l)),
        ..ask.clone()
    }
}

/// The links that `items` have, each type and target once: those most items have first, else
/// in the order they are written.
pub fn linked(ws: &Workspace, items: &[usize]) -> Vec<Linked> {
    let w = ws.snapshot().world();
    let mut out: Vec<Linked> = Vec::new();
    let mut at: std::collections::HashMap<(String, String), (usize, usize)> = Default::default();
    for &i in items {
        crate::stop::here();
        let it = ws.item(i);
        for l in &it.links {
            let target = target(&w, l);
            let key = (l.link_type.clone(), target.clone());
            let (k, last) = *at.entry(key).or_insert_with(|| {
                let to = match removing::leads_as_written(&w, l) {
                    Some(r) => ws.summary_ref(r),
                    None => ItemSummary::missing(&canonical_id(&l.target), l.project.clone()),
                };
                out.push(Linked {
                    link_type: l.link_type.clone(),
                    to,
                    target,
                    items: 0,
                    types: Vec::new(),
                });
                (out.len() - 1, usize::MAX)
            });
            // Written twice in one item: that item once.
            if last == i {
                continue;
            }
            at.insert((l.link_type.clone(), out[k].target.clone()), (k, i));
            out[k].items += 1;
            if !out[k].types.contains(&it.item_type) {
                out[k].types.push(it.item_type.clone());
            }
        }
    }
    out.sort_by_key(|l| std::cmp::Reverse(l.items));
    out
}

/// The call that changes the links `ask` names of `items`, as they are now. All of several
/// items are sent, also those without such a link, so that one that got or lost a link since
/// they were shown refuses it; so does the item they are to point at, when it changed.
pub fn call(ws: &Workspace, items: &[usize], ask: &LinkAsk) -> Call {
    let from: Vec<String> = items.iter().map(|&i| ws.item(i).id.clone()).collect();
    let expected: Vec<String> = items.iter().map(|&i| ws.item(i).hash()).collect();
    let link_type = Some(ask.link_type.clone());
    let count_without = items.len() > 1;
    let hash = |to: &String| Some(ws.item_ref(ws.resolve_named(to).ok()?).hash());
    match &ask.to {
        Some(to) => Call::Point(LinkArgs {
            from,
            link_type,
            to: vec![to.clone()],
            instead_of: Some(ask.old.clone()),
            expected,
            expected_to: hash(to),
            count_without,
            ..Default::default()
        }),
        None => Call::Remove(UnlinkArgs {
            from,
            link_type,
            to: vec![ask.old.clone()],
            expected,
            count_without,
            ..Default::default()
        }),
    }
}

/// What the change `ask` of the links of `items` would do; the project stays as it is.
pub fn look(ws: &Workspace, items: &[usize], ask: &LinkAsk) -> Result<Look> {
    let links = linked(ws, items);
    let ask = &as_listed(ws, items, &links, ask);
    // Of links this project's model still has the type and the target of; else as asked.
    let old = (links.iter())
        .find(|l| l.link_type == ask.link_type && l.target == ask.old)
        .map(|l| l.to.full_name());
    let Some(old) = old else {
        bail!(
            NotFound,
            "{} no '{}' link there any more",
            match items {
                [i] => format!("{} has", ws.summary(*i).name()),
                _ => "the items have".to_string(),
            },
            ask.link_type
        );
    };
    let json = |v: serde_json::Result<serde_json::Value>| v.map_err(|e| err!(Internal, "{e}"));
    let (r, op, args) = match call(ws, items, ask) {
        Call::Point(a) => (
            super::look(ws, &a)?,
            "link",
            json(serde_json::to_value(&a))?,
        ),
        Call::Remove(a) => (
            look_unlink(ws, &a)?,
            "unlink",
            json(serde_json::to_value(&a))?,
        ),
    };
    let to = (ask.to.as_ref())
        .map(|to| ws.resolve_named(to))
        .transpose()?;
    let name = to.map(|r| ws.summary_ref(r).full_name());
    let lt = &ask.link_type;
    let (n, files) = (r.links, counted(r.files, "file"));
    let from: &[String] = r.changed.first().map_or(&[], |c| &c.from);
    let single = match items {
        [i] => Some(ws.summary(*i).name()),
        _ => None,
    };
    let main = match (&name, &single) {
        (Some(to), Some(it)) if n == 0 => format!(
            "{it} {lt} {to} already: its link to {old} goes, and the one to {to} stays as it is."
        ),
        (Some(to), Some(it)) => format!("{it} {lt} {old} → {to}."),
        (None, Some(it)) => format!("{it} {lt} {old} is removed."),
        (Some(to), None) if n == 0 => format!("No link has to be pointed at {to}."),
        (Some(to), None) => format!(
            "{} {} at {to} instead of {old}, in {files}.",
            counted(n, "link"),
            one(n, "points", "point")
        ),
        (None, None) => format!(
            "{} to {old} {} removed, in {files}.",
            counted(n, "link"),
            one(n, "is", "are")
        ),
    };
    let mut rows = Vec::new();
    if single.is_none() && n > 0 {
        let change = match &name {
            Some(to) => format!("{lt} {old} → {to}"),
            None => format!("{lt} → {old}"),
        };
        rows.push(format!("{change}  {n}: {}", some(from, n)));
    }
    let mut notes = Vec::new();
    if let (Some(to), None, k @ 1..) = (&name, &single, r.kept) {
        notes.push(kept(k, to, &old));
    }
    if r.without > 0 {
        notes.push(format!(
            "{} of the {} items {} no such link: nothing changes in {}.",
            r.without,
            items.len(),
            one(r.without, "has", "have"),
            one(r.without, "it", "them"),
        ));
    }
    if !r.dropped.is_empty() {
        let dropped = r.dropped.join(", ");
        notes.push(format!("Not taken over from the link to {old}: {dropped}."));
    }
    let mut warns = Vec::new();
    match &name {
        Some(_) if r.unreviewed > 0 => {
            let who = one(r.unreviewed, "It", "They");
            warns.push(format!("{who} will need a review."));
        }
        Some(to) if n > 0 && r.not_reviewed.is_empty() => {
            warns.push(format!(
                "{to} is obsolete: the check warns of a link to it."
            ));
        }
        _ => {}
    }
    if !r.not_reviewed.is_empty() {
        warns.push(format!("{}.", capital(&unasked(&r.not_reviewed))));
    }
    Ok(Look {
        main,
        rows,
        notes,
        warns,
        links: n + r.kept,
        op: op.to_string(),
        args,
        to_hash: to.map(|r| ws.item_ref(r).hash()),
    })
}

/// [`linked`] and [`look`] of the items the web UI names; one that is gone is left out.
pub fn asked(ws: &Workspace, args: &LinksArgs) -> LinksLook {
    let items: Vec<usize> = (args.items.iter())
        .filter_map(|id| ws.resolve(id).ok())
        .collect();
    let look = (args.ask.as_ref()).map(|ask| look(ws, &items, ask));
    let (look, refused) = match look {
        Some(Err(e)) => (None, Some(e.message)),
        Some(Ok(l)) => (Some(l), None),
        None => (None, None),
    };
    LinksLook {
        links: linked(ws, &items),
        look,
        refused,
    }
}

/// `s` with its first letter in capitals.
pub fn capital(s: &str) -> String {
    let mut c = s.chars();
    let first: String = c.next().into_iter().flat_map(char::to_uppercase).collect();
    first + c.as_str()
}

/// That `n` links to `to` were there already.
fn kept(n: usize, to: &str, old: &str) -> String {
    let its = one(n, "its link", "their links");
    let links = one(n, "links", "link");
    format!(
        "{n} {links} to {to} already: only {its} to {old} {}.",
        one(n, "goes", "go")
    )
}

/// That nothing asks later whether links of these types hold.
fn unasked(types: &[String]) -> String {
    let types: Vec<String> = types.iter().map(|t| format!("'{t}'")).collect();
    let types = types.join(", ");
    format!("read both items: links of type {types} are not reviewed")
}

/// What follows the links that point at another item now: that they wait for a review.
fn after(unreviewed: bool, not_reviewed: &[String], dropped: &[String]) -> String {
    let mut out = String::new();
    if unreviewed {
        out.push_str(": to review");
    }
    if !not_reviewed.is_empty() {
        out.push_str(&format!("; {}", unasked(not_reviewed)));
    }
    if !dropped.is_empty() {
        out.push_str(&format!("; not taken over: {}", dropped.join(", ")));
    }
    out
}

/// The code of the finding that a UI does not repeat after [`LinkResult::pointed`], which says it.
pub const SAID: &str = "unreviewed-link";

impl LinkResult {
    /// `T-1 verifies → SW-9 (was SW-1): to review`, for a link that was pointed at another
    /// item; `None` for any other answer.
    pub fn pointed(&self) -> Option<String> {
        let old = self.instead_of.as_ref()?.full_name();
        let (from, to) = (self.from.name(), self.to.full_name());
        let types = self.link_types.join(", ");
        let link = match self.kept > 0 {
            true => format!("{from} {types} → {to} was there: only the link to {old} went"),
            false => format!("{from} {types} → {to} (was {old})"),
        };
        Some(link + &after(self.unreviewed, &self.not_reviewed, &self.dropped))
    }

    /// Its findings less the one [`LinkResult::pointed`] says already.
    pub fn other_findings(&self) -> Vec<String> {
        let said = format!("[{SAID}]");
        let mut out = self.findings.clone();
        out.retain(|f| !(self.instead_of.is_some() && f.contains(&said)));
        out
    }
}

impl LinkManyResult {
    /// The command that lists its links to review: those to the one target or, of one item,
    /// its own, else all there are.
    pub fn review_list(&self) -> String {
        let word = crate::api::command_word;
        match self.changed.as_slice() {
            [c] if self.more == 0 => crate::hint!("`tyr review --list --to {}`", word(&c.to)),
            [c, ..] if self.items == 1 => crate::hint!("`tyr review {} --list`", word(&c.from[0])),
            _ => "`tyr review --list`".to_string(),
        }
    }

    /// Its findings less the one [`LinkManyResult::said`] says already.
    pub fn other_findings(&self) -> Vec<CodeCount> {
        let mut out = self.findings.clone();
        out.retain(|f| !(self.instead_of.is_some() && f.code == SAID));
        out
    }

    /// What was done to the links to `old`: `pointed 3 links at SW-9 (was SW-1) in 1 file: to
    /// review`, or with no `to`, `removed 3 links to SW-1 in 1 file`.
    pub fn said(&self, old: &str, to: Option<&str>) -> String {
        let (n, files) = (counted(self.links, "link"), counted(self.files, "file"));
        let mut out = match to {
            None => format!("removed {n} to {old} in {files}"),
            Some(to) if self.links == 0 => {
                let n = counted(self.kept, "link");
                format!("removed {n} to {old} in {files}: linked to {to} already")
            }
            Some(to) => {
                let link = format!("pointed {n} at {to} (was {old}) in {files}");
                link + &after(self.unreviewed > 0, &self.not_reviewed, &self.dropped)
            }
        };
        if let (Some(to), true, k @ 1..) = (to, self.links > 0, self.kept) {
            out.push_str(&format!("; {}", kept(k, to, old).trim_end_matches('.')));
        }
        if self.without > 0 {
            out.push_str(&format!(
                "; {} without such a link",
                counted(self.without, "item")
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ErrorKind;
    use crate::api::Access;
    use crate::api::link::{self, LinkOutput};

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n",
        "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        "links:\n  - {name: refines, review: true}\n  - {name: relates}\n"
    );

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-0000000000aa")
    }

    /// Requirement `n`, with links of these types to these.
    fn item(n: usize, links: &[(&str, usize)]) -> String {
        let links: String = (links.iter())
            .map(|(ty, to)| {
                let reviewed = match *ty {
                    "refines" => " reviewed=\"v2:sha256:0011223344556677\"",
                    _ => "",
                };
                let to = id(*to);
                format!("<tyr-link type=\"{ty}\" target=\"{to}\"{reviewed}/>\n")
            })
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\nText {n}.\n\n{links}</tyr-item>\n\n",
            id(n)
        )
    }

    fn open(d: &std::path::Path, text: &str) -> Workspace {
        std::fs::write(d.join("tyr-model.yaml"), MODEL).unwrap();
        std::fs::write(d.join("a.md"), text).unwrap();
        Workspace::open(d, Access::ReadWrite).unwrap()
    }

    fn ask(ty: &str, old: usize, to: Option<usize>) -> LinkAsk {
        LinkAsk {
            link_type: ty.into(),
            old: id(old),
            to: to.map(id),
        }
    }

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a11" type="unittest">
    /// The links of several items are listed by type and target, each with how many of the
    /// items have it, an item that has it twice counted once. What pointing them would do is
    /// the call with the hashes of all the items: one of them that got the link since then,
    /// though it was only counted, refuses the write, and no file changes. The words say how
    /// many change, that they need a review and how many have none, and no other type's link
    /// to that item moves.
    /// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_shown_is_what_is_written() {
        let d = tempfile::tempdir().unwrap();
        let four = |links: &[(&str, usize)]| item(6, links);
        let text = item(1, &[])
            + &item(2, &[])
            + &item(3, &[("relates", 1), ("refines", 1), ("refines", 1)])
            + &item(4, &[("refines", 1)])
            + &item(5, &[("relates", 1)]);
        let mut ws = open(d.path(), &(text.clone() + &four(&[])));
        let items: Vec<usize> = (2..6).collect();
        let all: Vec<_> = (linked(&ws, &items).iter())
            .map(|l| (l.shown(), l.of(4)))
            .collect();
        let row = |s: &str, n: &str| (s.to_string(), format!("{n} of 4 items"));
        let (refines, relates) = ("refines → R-1 Text 1.", "relates → R-1 Text 1.");
        assert_eq!(all, [row(relates, "2"), row(refines, "2")]);

        let l = look(&ws, &items, &ask("refines", 1, Some(2))).unwrap();
        assert_eq!(l.main, "2 links point at R-2 instead of R-1, in 1 file.");
        assert_eq!(l.rows, ["refines R-1 → R-2  2: R-3, R-4"]);
        assert_eq!(
            l.notes,
            ["2 of the 4 items have no such link: nothing changes in them."]
        );
        assert_eq!(l.warns, ["They will need a review."]);
        assert_eq!((l.op.as_str(), l.links), ("link", 2));
        assert_eq!(l.args["expected"].as_array().unwrap().len(), 4);
        let args: LinkArgs = serde_json::from_value(l.args).unwrap();

        // R-6 has it now.
        let theirs = text + &four(&[("refines", 1)]);
        std::fs::write(d.path().join("a.md"), &theirs).unwrap();
        ws.refresh().unwrap();
        let read = || std::fs::read_to_string(d.path().join("a.md")).unwrap();
        let e = link::run_link(&mut ws, &args).unwrap_err();
        assert_eq!((e.kind, read()), (ErrorKind::Conflict, theirs), "{e}");

        let args = look(&ws, &items, &ask("refines", 1, Some(2))).unwrap().args;
        let args: LinkArgs = serde_json::from_value(args).unwrap();
        let LinkOutput::Many(r) = link::run_link(&mut ws, &args).unwrap() else {
            panic!("one")
        };
        assert_eq!(
            r.said("R-1", Some("R-2")),
            "pointed 3 links at R-2 (was R-1) in 1 file: to review; 1 item without such a link"
        );
        assert!(!read().contains("reviewed="), "{}", read());
        assert_eq!(read().matches("type=\"relates\"").count(), 2);
        assert_eq!(linked(&ws, &items)[0].shown(), "refines → R-2 Text 2.");
    }

    /// <tyr-item id="d07c3b52-9a4e-4e1b-8f26-7b5d1e0a9c34" type="unittest">
    /// The hash of the item linked to is compared for one such item, and refused with several,
    /// writing nothing; without a hash both are linked.
    /// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_hash_of_one_target_is_no_hash_of_two() {
        let d = tempfile::tempdir().unwrap();
        let mut ws = open(d.path(), &(1..4).map(|n| item(n, &[])).collect::<String>());
        let hash = ws.item(0).hash();
        let read = || std::fs::read_to_string(d.path().join("a.md")).unwrap();
        let was = read();
        let mut link = |to: &[usize], hash: &str| {
            let args = LinkArgs {
                from: vec![id(3)],
                link_type: Some("relates".into()),
                to: to.iter().map(|n| id(*n)).collect(),
                expected_to: Some(hash.into()),
                ..Default::default()
            };
            ws.refresh().unwrap();
            link::run_link(&mut ws, &args).map(drop).map_err(|e| e.kind)
        };
        assert_eq!(link(&[1, 2], &hash), Err(ErrorKind::InvalidInput));
        assert_eq!(link(&[1], "0"), Err(ErrorKind::Conflict));
        assert_eq!(read(), was);
        assert_eq!(link(&[1], &hash), Ok(()));
        assert_eq!(link(&[1, 2], ""), Ok(()));
        assert_eq!(read().matches("type=\"relates\"").count(), 2);
    }

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a12" type="unittest">
    /// Of one item, what is asked for is refused once the item has no such link any more, or
    /// only one of another type to the same item; removing says only what goes. That items
    /// without the link are counted is no argument of the tools.
    /// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_that_is_gone_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let text = item(1, &[]) + &item(2, &[]) + &item(3, &[("relates", 1)]);
        let ws = open(d.path(), &text);
        let e = look(&ws, &[2], &ask("refines", 1, Some(2))).unwrap_err();
        assert_eq!(e.message, "R-3 has no 'refines' link there any more");
        let answer = asked(
            &ws,
            &LinksArgs {
                items: vec![id(3), id(9)],
                ask: Some(ask("refines", 1, Some(2))),
            },
        );
        assert_eq!(answer.links.len(), 1);
        assert_eq!(answer.refused.as_deref(), Some(e.message.as_str()));
        let l = look(&ws, &[2], &ask("relates", 1, None)).unwrap();
        assert_eq!(
            (l.main.as_str(), l.op.as_str()),
            ("R-3 relates R-1 is removed.", "unlink")
        );
        assert!(l.warns.is_empty() && l.rows.is_empty() && l.args["count_without"].is_null());
        // At the item itself, or at the one it leads to.
        for to in [1, 3] {
            assert!(
                look(&ws, &[2], &ask("relates", 1, Some(to))).is_err(),
                "{to}"
            );
        }
        for schema in [
            schemars::schema_for!(LinkArgs),
            schemars::schema_for!(UnlinkArgs),
        ] {
            let schema = serde_json::to_string(&schema).unwrap();
            assert!(!schema.contains("count_without"), "{schema}");
            assert!(!schema.contains("expected_to"), "{schema}");
        }
    }

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a13" type="unittest">
    /// A link that `show` gives as it is written is found all the same: to an item that is gone,
    /// written with this project's own id, or to an item named by its key. The call names what
    /// the link leads to, and the link changes.
    /// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_asked_for_as_it_is_written() {
        let d = tempfile::tempdir().unwrap();
        let gone = id(9);
        let written = [
            (
                format!("target=\"{gone}\" project=\"demo/app\""),
                format!("demo/app:{gone}"),
            ),
            (format!("target=\"{gone}\""), gone.clone()),
            ("target=\"R-1\"".to_string(), "R-1".to_string()),
            (
                format!("target=\"{gone}\" project=\"demo/other\""),
                format!("demo/other:{gone}"),
            ),
        ];
        for (link, old) in written {
            let three = item(3, &[("refines", 1)]);
            let three = three.replace(&format!("target=\"{}\"", id(1)), &link);
            let text = item(1, &[]) + &item(2, &[]) + &three;
            open(d.path(), &text);
            let model = format!("id: demo/app\n{MODEL}");
            std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
            let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            let shown = serde_json::to_value(&ws.item(2).links).unwrap();
            let ask = LinkAsk {
                old,
                ..ask("refines", 1, Some(2))
            };
            let l = look(&ws, &[2], &ask).unwrap_or_else(|e| panic!("{link}: {e} {shown}"));
            let args: LinkArgs = serde_json::from_value(l.args).unwrap();
            link::run_link(&mut ws, &args).unwrap_or_else(|e| panic!("{link}: {e}"));
            ws.refresh().unwrap();
            assert_eq!(linked(&ws, &[2])[0].target, id(2), "{link}");
        }
    }

    /// <tyr-item id="8b0f7f3e-6c0d-4c37-9a55-1f2d3c4b5a14" type="unittest">
    /// The call that was shown is refused when the item the links are to lead to changed since,
    /// also when only its file did, and nothing is written.
    /// <tyr-link type="verifies" target="64a2e509-8475-4d81-a773-12dd43f33578"></tyr-link>
    /// <tyr-link type="verifies" target="96f0fc87-55c2-4079-ad08-44d40c85ee0e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_target_changed_since_is_refused() {
        let d = tempfile::tempdir().unwrap();
        let text = item(1, &[]) + &item(2, &[]) + &item(3, &[("refines", 1)]);
        let mut ws = open(d.path(), &text);
        let args = look(&ws, &[2], &ask("refines", 1, Some(2))).unwrap().args;
        let args: LinkArgs = serde_json::from_value(args).unwrap();
        let theirs = text.replace("Text 2.", "Other words.");
        std::fs::write(d.path().join("a.md"), &theirs).unwrap();
        for refreshed in [false, true] {
            if refreshed {
                ws.refresh().unwrap();
            }
            let e = link::run_link(&mut ws, &args).unwrap_err();
            assert_eq!(e.kind, ErrorKind::Conflict, "{e}");
            assert!(e.message.contains("R-2"), "{e}");
            let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
            assert_eq!(now, theirs);
        }
    }
}
