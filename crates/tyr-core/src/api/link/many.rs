//! `link` and `unlink` of many items (ADR 0052): every item of `from` with every item of
//! `to`, all or nothing. A link to write that is there already is counted; one to remove
//! that is not there refuses the call ([`removing`]). Several links are written to be
//! reviewed: nobody read each pair.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::{LinkOne, removing};
use crate::api::chosen::{self, CodeCount};
use crate::api::set::many::{plan_all, write_all};
use crate::api::{ItemSummary, Workspace};
use crate::edit::{Change, FilesPlan};
use crate::{Result, bail};

/// How many different links the answer lists, and how many sources each names.
const GROUPS: usize = 50;
const NAMED: usize = 20;

/// The links of one type to one item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LinkChange {
    pub link_type: String,
    /// The target's key or short id, `PROJECT:KEY` in another project.
    pub to: String,
    /// How many links were written or removed.
    pub count: usize,
    /// The first 20 items they are written in.
    pub from: Vec<String>,
}

/// What `link` or `unlink` of several items changed.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct LinkManyResult {
    /// How many links were written, or removed; with `instead_of` how many point at `to` now.
    pub links: usize,
    /// How many items and files they are in.
    pub items: usize,
    pub files: usize,
    /// How many of the links were there already. `unlink` has none to count.
    pub unchanged: usize,
    /// How many obsolete items the query finds that were left out.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub obsolete: usize,
    /// The links by type and target, at most 50.
    pub changed: Vec<LinkChange>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub more: usize,
    /// How many of the new links record their target as reviewed: only where one item was
    /// named for one target.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub reviewed: usize,
    /// How many new links of a reviewed type need `tyr review`: all of several, since nobody
    /// read each pair.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub unreviewed: usize,
    /// Why, where a form linked a text of the one target that nobody saw in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_review: Option<String>,
    /// With a query: how many of the items it finds have no such link to remove or point.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub without: usize,
    /// The item that the links pointed at, as `instead_of` named it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instead_of: Option<ItemSummary>,
    /// How many links to `to` were there already: only the one to `instead_of` went, which is
    /// not counted in `links`.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub kept: usize,
    /// What the links to `instead_of` had that the new ones have not: attributes tyr does
    /// not know, by name, and `text`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<String>,
    /// The types of the links pointed that the model does not review: nothing asks later
    /// whether they hold.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_reviewed: Vec<String>,
    /// Items decided as before, though without a link they had.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<crate::api::still_decided::StillDecided>,
    /// What `check --strict` now reports of the project that it did not before, counted by
    /// code.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<CodeCount>,
    /// What the write before this one left when it was cut off (tyr killed, the computer off).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What a call of many items is about.
pub(super) struct Many<'a> {
    pub from: &'a [String],
    pub query: Option<&'a str>,
    pub link_type: Option<&'a str>,
    pub to: &'a [String],
    pub unreviewed: bool,
    pub expected: &'a [String],
    /// The hash of the one item in `to` as it was read ([`super::LinkArgs::to_read`]).
    pub read: Option<&'a str>,
    /// Sources without a link to remove are counted, as with a query.
    pub count_without: bool,
}

/// The links of a call as they are planned, before a file is written.
#[derive(Default)]
pub(super) struct Plan {
    /// The items that change, with their changes.
    pub out: Vec<(usize, Vec<Change>)>,
    groups: Vec<LinkChange>,
    at: HashMap<(String, String), usize>,
    more: usize,
    links: usize,
}

impl Plan {
    pub fn add(&mut self, link_type: &str, to: &str, from: &str) {
        self.links += 1;
        let key = (link_type.to_string(), to.to_string());
        let (groups, more) = (&mut self.groups, &mut self.more);
        let at = *self.at.entry(key).or_insert_with(|| {
            if groups.len() == GROUPS {
                *more += 1;
                return usize::MAX;
            }
            groups.push(LinkChange {
                link_type: link_type.to_string(),
                to: to.to_string(),
                count: 0,
                from: Vec::new(),
            });
            groups.len() - 1
        });
        if let Some(g) = groups.get_mut(at) {
            g.count += 1;
            if g.from.len() < NAMED {
                g.from.push(from.to_string());
            }
        }
    }

    /// What the plan changes, and the files with it made in memory: refused when one of
    /// the `total` items cannot take its own.
    pub fn made(
        self,
        ws: &Workspace,
        unchanged: usize,
        obsolete: usize,
        total: usize,
    ) -> Result<(LinkManyResult, FilesPlan)> {
        let files: HashSet<_> = self.out.iter().map(|(i, _)| &ws.item(*i).path).collect();
        let done = LinkManyResult {
            note: None,
            links: self.links,
            items: self.out.len(),
            files: files.len(),
            unchanged,
            obsolete,
            changed: self.groups,
            more: self.more,
            reviewed: 0,
            unreviewed: 0,
            to_review: None,
            without: 0,
            instead_of: None,
            kept: 0,
            dropped: Vec::new(),
            not_reviewed: Vec::new(),
            still: crate::api::still_decided::by_changes(
                ws,
                self.out.iter().map(|(i, c)| (*i, c.as_slice())),
            ),
            findings: Vec::new(),
        };
        Ok((done, plan_all(ws, self.out, total)?))
    }
}

pub(super) fn link(ws: &mut Workspace, args: &Many) -> Result<LinkManyResult> {
    ws.require_write("add links")?;
    let made = linked(ws, args)?;
    write(ws, made)
}

/// Write the files of a plan, where it changes any.
fn write(
    ws: &mut Workspace,
    (mut done, files): (LinkManyResult, FilesPlan),
) -> Result<LinkManyResult> {
    if done.links > 0 {
        done.findings = write_all(ws, files)?;
    }
    Ok(done)
}

/// The links a call adds, and the files with them made in memory.
pub(super) fn linked(ws: &Workspace, args: &Many) -> Result<(LinkManyResult, FilesPlan)> {
    let mut to: Vec<super::Target> = Vec::new();
    for t in args.to {
        let t = super::resolve_target(ws, t)?;
        if !to.iter().any(|o| o.item == t.item) {
            to.push(t);
        }
    }
    if to.is_empty() {
        bail!(InvalidInput, "name the items to link to");
    }
    let what = "write a link into";
    let chosen = chosen::chosen(ws, args.from, args.query, args.expected, what)?;
    let total = chosen.items.len() + chosen.refused.len();
    let mut refused = chosen.refused;
    let w = ws.snapshot().world();
    let model = &ws.project().model;
    // Each target's fingerprint, text and name, once.
    type Print = std::result::Result<String, crate::review::Unread>;
    let read = ws.read_of(args.read);
    let targets: Vec<(Print, Option<String>, String)> = (to.iter())
        .map(|t| {
            (
                crate::review::fingerprint_for_link(&w, t.item, read),
                (model.link_text).then(|| crate::linktext::text_for(&w, t.item)),
                ws.name_across(t.item),
            )
        })
        .collect();
    // One item linked to one target, both named: whoever wrote it read them. Of several links
    // nobody read each pair, nor of what a query finds, be it one item.
    let one_pair = args.query.is_none() && total == 1 && to.len() == 1;
    let mut plan = Plan::default();
    let (mut unchanged, mut reviewed, mut unreviewed) = (0, 0, 0);
    let mut to_review = None;
    for &f in &chosen.items {
        let from = ws.item(f);
        let name = chosen::name(ws, f);
        let mut changes = Vec::new();
        for (t, (fingerprint, text, to_name)) in to.iter().zip(&targets) {
            let lt = match super::check_link(ws, f, t, args.link_type) {
                Ok(lt) => lt,
                Err(e) => {
                    refused.push((name.clone(), e));
                    break;
                }
            };
            if super::has_link(from, &lt, t) {
                unchanged += 1;
                continue;
            }
            let print = (one_pair && model.reviewed_type(&lt) && !args.unreviewed)
                .then(|| fingerprint.clone());
            if let Some(Err(why)) = &print {
                to_review = why.words().map(str::to_string);
            }
            let print = print.and_then(std::result::Result::ok);
            // A link to an obsolete item is not reviewed at all.
            match print {
                Some(_) => reviewed += 1,
                None if model.reviewed_type(&lt) && !w.item(t.item).obsolete => unreviewed += 1,
                None => {}
            }
            plan.add(&lt, to_name, &name);
            changes.push(Change::Link(crate::edit::NewLink {
                link_type: lt,
                target: t.id.clone(),
                project: t.project.clone(),
                reviewed: print,
                text: text.clone(),
                unknown: Vec::new(),
            }));
        }
        if !changes.is_empty() {
            plan.out.push((f, changes));
        }
    }
    if !refused.is_empty() {
        return Err(chosen::in_the_way(total, refused));
    }
    let (done, files) = plan.made(ws, unchanged, chosen.obsolete, total)?;
    let done = LinkManyResult {
        reviewed,
        unreviewed,
        to_review,
        ..done
    };
    Ok((done, files))
}

pub(super) fn unlink(ws: &mut Workspace, args: &Many) -> Result<LinkManyResult> {
    ws.require_write("remove links")?;
    let made = unlinked(ws, args)?;
    write(ws, made)
}

/// The links a call removes, and the files without them made in memory.
pub(super) fn unlinked(ws: &Workspace, args: &Many) -> Result<(LinkManyResult, FilesPlan)> {
    let counts = args.query.is_some() || args.count_without;
    if args.to.is_empty() {
        bail!(InvalidInput, "name the items whose links to remove");
    }
    removing::known_type(ws, args.link_type)?;
    let what = "remove a link from";
    let chosen = chosen::chosen(ws, args.from, args.query, args.expected, what)?;
    let total = chosen.items.len() + chosen.refused.len();
    if !chosen.refused.is_empty() {
        return Err(chosen::in_the_way(total, chosen.refused));
    }
    let mut to = removing::targets(ws, args.from, args.to)?;
    if counts {
        to = (to.into_iter())
            .map(|t| t.exact(ws))
            .collect::<Result<_>>()?;
    }
    let named = removing::Named {
        from: &chosen.items,
        words: args.from,
        to: &to,
        link_type: args.link_type,
    };
    match counts {
        true => named.each_found(ws)?,
        false => named.all_linked(ws)?,
    }
    let names: Vec<String> = (to.iter())
        .map(|t| (t.item).map_or(t.typed.to_string(), |r| ws.name_across(r)))
        .collect();
    let w = ws.snapshot().world();
    let mut plan = Plan::default();
    let mut without = 0;
    for &f in &chosen.items {
        let from = ws.item(f);
        let name = chosen::name(ws, f);
        // Each link once, also when two targets have the id it is written with.
        let mut links: Vec<&crate::scan::Link> = Vec::new();
        for (t, to_name) in to.iter().zip(&names) {
            for l in t.links(&w, from, args.link_type) {
                if !links.iter().any(|o| std::ptr::eq(*o, l)) {
                    plan.add(&l.link_type, to_name, &name);
                    links.push(l);
                }
            }
        }
        match links.is_empty() {
            true => without += 1,
            false => plan.out.push((f, removing::changes(&links))),
        }
    }
    let mut made = plan.made(ws, 0, chosen.obsolete, total)?;
    made.0.without = without;
    removing::as_looked_at(&made.1, made.0.links)?;
    Ok(made)
}

/// The one link a call names, when it names one: the answer is then about that link.
pub(super) fn one<'a>(
    from: &'a [String],
    query: Option<&str>,
    to: &'a [String],
    expected: &[String],
) -> Option<LinkOne> {
    match (from, query, to, expected) {
        ([from], None, [to], [] | [_]) => Some(LinkOne {
            from: from.clone(),
            to: to.clone(),
            expected: expected.first().cloned(),
            ..Default::default()
        }),
        _ => None,
    }
}
