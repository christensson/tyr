//! `link` and `unlink` of many items (ADR 0052): every item of `from` with every item of
//! `to`, all or nothing. A link that is there already, or none to remove, is counted.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use super::{LinkOne, Target};
use crate::api::Workspace;
use crate::api::chosen::{self, CodeCount};
use crate::api::set::many::{plan_all, write_all};
use crate::edit::{Change, FilesPlan};
use crate::{Result, bail, err};

/// How many different links the answer lists, and how many sources each names.
const GROUPS: usize = 50;
const NAMED: usize = 20;

/// The links of one type to one item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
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
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct LinkManyResult {
    /// How many links were written, or removed.
    pub links: usize,
    /// How many items and files they are in.
    pub items: usize,
    pub files: usize,
    /// How many pairs of items had the link already, or none to remove.
    pub unchanged: usize,
    /// How many obsolete items the query finds that were left out.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub obsolete: usize,
    /// The links by type and target, at most 50.
    pub changed: Vec<LinkChange>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub more: usize,
    /// How many of the new links record their target as reviewed.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub reviewed: usize,
    /// How many new links of a reviewed type need `tyr review`, as `unreviewed` asked or
    /// because the target's file holds an unresolved merge conflict.
    #[serde(default, skip_serializing_if = "crate::api::set::is_zero")]
    pub unreviewed: usize,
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
}

/// The links of a call as they are planned, before a file is written.
#[derive(Default)]
struct Plan {
    /// The items that change, with their changes.
    out: Vec<(usize, Vec<Change>)>,
    groups: Vec<LinkChange>,
    at: HashMap<(String, String), usize>,
    more: usize,
    links: usize,
}

impl Plan {
    fn add(&mut self, link_type: &str, to: &str, from: &str) {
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
    fn made(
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
    let mut to: Vec<Target> = Vec::new();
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
    let targets: Vec<(Option<String>, Option<String>, String)> = (to.iter())
        .map(|t| {
            (
                crate::review::fingerprint_for_link(&w, t.item),
                (model.link_text).then(|| crate::linktext::text_for(&w, t.item)),
                ws.name_across(t.item),
            )
        })
        .collect();
    let mut plan = Plan::default();
    let (mut unchanged, mut reviewed, mut unreviewed) = (0, 0, 0);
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
            let print =
                (fingerprint.clone()).filter(|_| model.reviewed_type(&lt) && !args.unreviewed);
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
        ..done
    };
    Ok((done, files))
}

pub(super) fn unlink(ws: &mut Workspace, args: &Many) -> Result<LinkManyResult> {
    ws.require_write("remove links")?;
    if args.to.is_empty() {
        bail!(InvalidInput, "name the items whose links to remove");
    }
    if let Some(t) = args.link_type
        && !ws.project().model.has_link(t)
        && !(ws.project().items.iter()).any(|it| it.links.iter().any(|l| l.link_type == t))
    {
        bail!(InvalidInput, "unknown link type '{t}'");
    }
    let what = "remove a link from";
    let chosen = chosen::chosen(ws, args.from, None, args.expected, what)?;
    let total = chosen.items.len() + chosen.refused.len();
    if !chosen.refused.is_empty() {
        return Err(chosen::in_the_way(total, chosen.refused));
    }
    // The ids to remove links to, each with its name.
    let mut to: Vec<(String, String)> = Vec::new();
    for t in args.to {
        let (id, name) = match ws.resolve_named(t) {
            Ok(r) => (ws.summary_ref(r).id, ws.name_across(r)),
            // Gone, or its project is: by the id a link is written with.
            Err(e) => {
                let id = crate::scan::canonical_id(t);
                let links = |i: &&usize| ws.item(**i).links.iter().any(|l| l.target == id);
                if !chosen.items.iter().any(|i| links(&i)) {
                    return Err(e);
                }
                (id, t.clone())
            }
        };
        if !to.iter().any(|(o, _)| *o == id) {
            to.push((id, name));
        }
    }
    let mut plan = Plan::default();
    let mut unchanged = 0;
    for &f in &chosen.items {
        let from = ws.item(f);
        let name = chosen::name(ws, f);
        let mut changes = Vec::new();
        for (id, to_name) in &to {
            let have: Vec<&str> = (from.links.iter())
                .filter(|l| l.target == *id && args.link_type.is_none_or(|t| l.link_type == t))
                .map(|l| l.link_type.as_str())
                .collect();
            if have.is_empty() {
                unchanged += 1;
                continue;
            }
            for lt in have {
                plan.add(lt, to_name, &name);
            }
            changes.push(Change::Unlink {
                link_type: args.link_type.map(str::to_string),
                target: id.clone(),
            });
        }
        if !changes.is_empty() {
            plan.out.push((f, changes));
        }
    }
    if plan.out.is_empty() {
        return Err(err!(NotFound, "none of the items has such a link"));
    }
    let made = plan.made(ws, unchanged, 0, total)?;
    write(ws, made)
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
