//! What a new key rewrites (ADR 0015): the references, lists, tables and link texts that
//! show the old one, and the id where a link or reference names the item by it. Exactly
//! what `tyr check --fix` would write because of the key: text that was out of date before
//! stays, still reported. Run in memory ([`Workspace::all_or_nothing`],
//! [`Workspace::tried`]), so that it is written with the key or not at all.

use std::collections::{BTreeMap, BTreeSet};

use super::Planned;
use crate::api::Workspace;
use crate::graph::item_key;
use crate::linktext::LinkFix;
use crate::refs::{QueryFix, RefFix, TableFix};
use crate::{Result, scan::Item};

/// A text tyr writes from a key: its file and its place there among those of its kind, as
/// [`crate::refs::fixes`] and the others count them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Place {
    /// The item it is in, and its place among that item's links.
    Link(String, String, usize),
    Ref(String, usize),
    Query(String, usize),
    Table(String, usize),
}

impl Place {
    pub fn file(&self) -> &str {
        match self {
            Place::Link(f, ..) | Place::Ref(f, _) | Place::Query(f, _) | Place::Table(f, _) => f,
        }
    }
}

/// An item whose key changes.
pub(super) struct Changed {
    /// Its place in the project.
    pub item: usize,
    pub old: Option<String>,
    /// The fields its key is made of, by their place in the plan.
    pub fields: Vec<usize>,
}

/// The items whose key `plans` change: given itself, or computed of a field that is given.
pub(super) fn changed<'a>(
    ws: &Workspace,
    plans: impl Iterator<Item = (usize, &'a [Planned])>,
) -> Vec<Changed> {
    let project = ws.project();
    let with = |it: &Item, plan: &[&Planned]| {
        let mut it = it.clone();
        for p in plan {
            match &p.typed {
                Some(v) => it.fields.insert(p.name.clone(), v.clone()),
                None => it.fields.remove(&p.name),
            };
        }
        crate::derive::again(project, &mut it);
        item_key(project, &it)
    };
    let mut out = Vec::new();
    for (item, plan) in plans {
        let it = ws.item(item);
        let old = item_key(project, it);
        let all: Vec<&Planned> = plan.iter().filter(|p| p.changes()).collect();
        if all.is_empty() || with(it, &all) == old {
            continue;
        }
        let changing = |alone: bool| -> Vec<usize> {
            (plan.iter().enumerate())
                .filter(|(_, p)| p.changes() && (!alone || with(it, &[p]) != old))
                .map(|(n, _)| n)
                .collect()
        };
        let mut fields = changing(true);
        if fields.is_empty() {
            // Only together.
            fields = changing(false);
        }
        out.push(Changed { item, old, fields });
    }
    out
}

/// The texts of the project that are not as tyr writes them.
#[derive(Default)]
struct Stale {
    links: BTreeMap<String, Vec<LinkFix>>,
    refs: BTreeMap<String, Vec<RefFix>>,
    queries: BTreeMap<String, Vec<QueryFix>>,
    tables: BTreeMap<String, Vec<TableFix>>,
}

/// The places of `fixes`.
fn places<F>(fixes: &BTreeMap<String, Vec<F>>, at: impl Fn(&str, &F) -> Place) -> BTreeSet<Place> {
    (fixes.iter())
        .flat_map(|(file, l)| l.iter().map(|f| at(file, f)).collect::<Vec<_>>())
        .collect()
}

fn link_at(file: &str, f: &LinkFix) -> Place {
    Place::Link(file.into(), f.item.clone(), f.nth)
}

fn ref_at(file: &str, f: &RefFix) -> Place {
    Place::Ref(file.into(), f.nth)
}

fn query_at(file: &str, f: &QueryFix) -> Place {
    Place::Query(file.into(), f.nth)
}

fn table_at(file: &str, f: &TableFix) -> Place {
    Place::Table(file.into(), f.nth)
}

/// Write those of `fixes` that `take` takes, a file at a time with `write`, and read the
/// files again; their places are added to `done`.
fn write_fixes<F: Clone>(
    ws: &mut Workspace,
    fixes: BTreeMap<String, Vec<F>>,
    at: fn(&str, &F) -> Place,
    take: impl Fn(&Place, &F) -> bool,
    write: fn(&crate::model::Model, &std::path::Path, &[F]) -> Result<usize>,
    done: &mut BTreeSet<Place>,
) -> Result<()> {
    let mut wrote = false;
    for (file, list) in fixes {
        let mut these = Vec::new();
        let mut seen = BTreeSet::new();
        for f in list {
            let place = at(&file, &f);
            // A copy of an item has its id: the first is meant, as everywhere.
            if take(&place, &f) && seen.insert(place) {
                these.push(f);
            }
        }
        if these.is_empty() {
            continue;
        }
        let model = &ws.project().model;
        let path = model.root.join(&file);
        write(model, &path, &these).map_err(|e| {
            let message = (e.message).replace("; run `tyr check --fix` again", "; try again");
            crate::Error::new(
                e.kind,
                format!("the references in {file} cannot get the new key: {message}"),
            )
        })?;
        done.extend(seen);
        wrote = true;
    }
    match wrote {
        true => ws.refresh_written(),
        false => Ok(()),
    }
}

/// Write the keys of `changed` with `keys`, and with them every text that shows one: the
/// places rewritten. In memory only: a part that fails leaves what was written before it.
pub(super) fn write(
    ws: &mut Workspace,
    changed: &[Changed],
    keys: impl FnOnce(&mut Workspace) -> Result<()>,
) -> Result<BTreeSet<Place>> {
    let mut done = BTreeSet::new();
    let w = ws.snapshot().world();
    let mut before = Stale {
        links: crate::linktext::fixes(&w),
        refs: crate::refs::fixes(&w),
        queries: crate::refs::query_fixes(&w),
        tables: crate::refs::table_fixes(&w),
    };
    drop(w);

    // Written by the old key: the id, while the key still finds the item.
    {
        let project = ws.project();
        let olds: BTreeMap<&str, &str> = (changed.iter())
            .filter_map(|c| Some((project.items[c.item].id.as_str(), c.old.as_deref()?)))
            .collect();
        let by_old = |id: Option<&str>, target: Option<&str>| {
            id.and_then(|id| olds.get(id)).copied() == target && target.is_some()
        };
        let mut links = BTreeMap::new();
        for (file, l) in &mut before.links {
            let (by_key, rest) = std::mem::take(l).into_iter().partition(|f| {
                let target = (project.items.iter())
                    .find(|it| it.id == f.item && it.file == *file)
                    .and_then(|it| it.links.iter().find(|l| l.nth == f.nth))
                    .map(|l| l.target.as_str());
                by_old(f.target.as_ref().map(|(id, _)| id.as_str()), target)
            });
            *l = rest;
            links.insert(file.clone(), by_key);
        }
        let mut refs = BTreeMap::new();
        for (file, l) in &mut before.refs {
            let here: Vec<&crate::scan::Ref> =
                project.refs.iter().filter(|r| r.file == *file).collect();
            let (by_key, rest) = std::mem::take(l).into_iter().partition(|f: &RefFix| {
                by_old(
                    f.target.as_deref(),
                    here.get(f.nth).map(|r| r.target.as_str()),
                )
            });
            *l = rest;
            refs.insert(file.clone(), by_key);
        }
        let all = |_: &Place, _: &_| true;
        write_fixes(
            ws,
            links,
            link_at,
            all,
            crate::edit::update_links,
            &mut done,
        )?;
        let all = |_: &Place, _: &_| true;
        write_fixes(ws, refs, ref_at, all, crate::edit::update_refs, &mut done)?;
    }

    keys(ws)?;
    ws.refresh_written()?;

    // What is out of date now and was not before, in the order `tyr check --fix` writes. A
    // target written by key that is found only now was broken before.
    let was = places(&before.links, link_at);
    let fixes = crate::linktext::fixes(&ws.snapshot().world());
    let take = |p: &Place, f: &LinkFix| f.target.is_none() && !was.contains(p);
    write_fixes(
        ws,
        fixes,
        link_at,
        take,
        crate::edit::update_links,
        &mut done,
    )?;
    let was = places(&before.refs, ref_at);
    let fixes = crate::refs::fixes(&ws.snapshot().world());
    let take = |p: &Place, f: &RefFix| f.target.is_none() && !was.contains(p);
    write_fixes(ws, fixes, ref_at, take, crate::edit::update_refs, &mut done)?;
    let was = places(&before.queries, query_at);
    let fixes = crate::refs::query_fixes(&ws.snapshot().world());
    let take = |p: &Place, _: &QueryFix| !was.contains(p);
    write_fixes(
        ws,
        fixes,
        query_at,
        take,
        crate::edit::update_queries,
        &mut done,
    )?;
    let was = places(&before.tables, table_at);
    let fixes = crate::refs::table_fixes(&ws.snapshot().world());
    let take = |p: &Place, _: &TableFix| !was.contains(p);
    write_fixes(
        ws,
        fixes,
        table_at,
        take,
        crate::edit::update_tables,
        &mut done,
    )?;
    Ok(done)
}
