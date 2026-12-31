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
use crate::{Result, bail, scan::Item};

/// A text tyr writes from a key: its file and its place there among those of its kind, as
/// [`crate::refs::fixes`] and the others count them.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Place {
    /// The place of its item among those of the file, and its own among that item's links: a
    /// copy of an item has the same id.
    Link(String, usize, usize),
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
    /// The key and other unique values that find it now and no more after.
    lost: BTreeSet<String>,
    /// The fields its key is made of, by their place in the plan.
    pub fields: Vec<usize>,
}

/// The key of `it` and its other unique values: what a target may name it by.
fn names(project: &crate::scan::Project, it: &Item) -> BTreeSet<String> {
    let def = project.model.item_type(&it.item_type);
    (def.iter().flat_map(|d| &d.fields))
        .filter(|f| f.unique)
        .filter_map(|f| it.fields.get(&f.name).map(crate::graph::value_text))
        .chain(item_key(project, it))
        .collect()
}

/// What `write` did, and what it left.
pub(super) struct Outcome {
    /// The places rewritten.
    pub done: BTreeSet<Place>,
    /// Those out of date before, and so left.
    pub stale: BTreeSet<Place>,
    /// The queries whose list held an item with a new key, and holds it no more.
    pub dropped: BTreeSet<Place>,
    /// Where things stand after the write, in the files it changed.
    pub now: super::names::Lines,
}

/// The queries of the project whose list holds one of the items `ids`, each with the item.
fn listing(ws: &Workspace, ids: &BTreeSet<String>) -> BTreeSet<(Place, String)> {
    let w = ws.snapshot().world();
    let project = ws.project();
    let mut out = BTreeSet::new();
    let mut nth = super::names::counter();
    for q in &project.queries {
        let place = Place::Query(q.file.clone(), nth(&q.file));
        for r in crate::refs::rows_of(&w, 0, q).unwrap_or_default() {
            if r.is_local() && ids.contains(&project.items[r.item].id) {
                out.insert((place.clone(), project.items[r.item].id.clone()));
            }
        }
    }
    out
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
        it
    };
    let key = |it: &Item| item_key(project, it);
    let mut out = Vec::new();
    for (item, plan) in plans {
        let it = ws.item(item);
        let old = item_key(project, it);
        let all: Vec<&Planned> = plan.iter().filter(|p| p.changes()).collect();
        if all.is_empty() {
            continue;
        }
        let after = with(it, &all);
        if key(&after) == old {
            continue;
        }
        let changing = |alone: bool| -> Vec<usize> {
            (plan.iter().enumerate())
                .filter(|(_, p)| p.changes() && (!alone || key(&with(it, &[p])) != old))
                .map(|(n, _)| n)
                .collect()
        };
        let mut fields = changing(true);
        if fields.is_empty() {
            // Only together.
            fields = changing(false);
        }
        let now = names(project, &after);
        let lost = names(project, it).into_iter().filter(|n| !now.contains(n));
        out.push(Changed {
            item,
            old,
            lost: lost.collect(),
            fields,
        });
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

/// How many times the texts are looked at after a write of them. Rows that depend on each
/// other could go on for ever.
const ROUNDS: usize = 4;

impl Stale {
    fn now(ws: &Workspace) -> Stale {
        let w = ws.snapshot().world();
        Stale {
            links: crate::linktext::fixes(&w),
            refs: crate::refs::fixes(&w),
            queries: crate::refs::query_fixes(&w),
            tables: crate::refs::table_fixes(&w),
        }
    }

    fn places(&self) -> BTreeSet<Place> {
        let mut out = places(&self.links, link_at);
        out.extend(places(&self.refs, ref_at));
        out.extend(places(&self.queries, query_at));
        out.extend(places(&self.tables, table_at));
        out
    }
}

/// The places of `fixes`.
fn places<F>(fixes: &BTreeMap<String, Vec<F>>, at: impl Fn(&str, &F) -> Place) -> BTreeSet<Place> {
    (fixes.iter())
        .flat_map(|(file, l)| l.iter().map(|f| at(file, f)).collect::<Vec<_>>())
        .collect()
}

fn link_at(file: &str, f: &LinkFix) -> Place {
    Place::Link(file.into(), f.at, f.nth)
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

/// Write those of `fixes` that `take` takes, a file at a time with `write`; their places are
/// added to `done`. Whether any was.
fn write_fixes<F>(
    ws: &Workspace,
    fixes: BTreeMap<String, Vec<F>>,
    at: fn(&str, &F) -> Place,
    take: impl Fn(&Place, &F) -> bool,
    write: fn(&crate::model::Model, &std::path::Path, &[F]) -> Result<usize>,
    done: &mut BTreeSet<Place>,
) -> Result<bool> {
    let mut wrote = false;
    for (file, list) in fixes {
        let mut these = Vec::new();
        let mut seen = BTreeSet::new();
        for f in list {
            let place = at(&file, &f);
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
    Ok(wrote)
}

/// Refuse the new key of an item whose id is no UUID, which is written nowhere, while a link
/// or a reference names the item by the old key: it would lead nowhere.
fn by_key_alone(ws: &Workspace, c: &Changed) -> Result<()> {
    let (project, w) = (ws.project(), ws.snapshot().world());
    let me = crate::graph::ItemRef::local(c.item);
    let Some(why) = crate::linktext::unsettled(&w, me) else {
        return Ok(());
    };
    let links = (project.items.iter())
        .flat_map(|it| it.links.iter().map(move |l| (it, l)))
        .filter(|(_, l)| c.lost.contains(&l.target))
        .find(|(_, l)| crate::linktext::by_key(&w, 0, l) == Some(me))
        .map(|(it, l)| (it.file.as_str(), l.line));
    let found = links.or_else(|| {
        (project.refs.iter())
            .filter(|r| c.lost.contains(&r.target))
            .find(|r| crate::refs::item_of(&w, 0, r) == Some(me))
            .map(|r| (r.file.as_str(), r.line))
    });
    match found {
        Some((file, line)) => bail!(
            NotAllowed,
            "{file}:{line} names the item by the key that would go, and {why}"
        ),
        None => Ok(()),
    }
}

/// Write the keys of `changed` with `keys`, and with them every text that shows one. In
/// memory only: a part that fails leaves what was written before it.
pub(super) fn write(
    ws: &mut Workspace,
    changed: &[Changed],
    keys: impl FnOnce(&mut Workspace) -> Result<()>,
) -> Result<Outcome> {
    let mut done = BTreeSet::new();
    let mut before = Stale::now(ws);
    let ids: BTreeSet<String> = (changed.iter())
        .map(|c| ws.project().items[c.item].id.clone())
        .collect();
    let listed = listing(ws, &ids);

    for c in changed {
        by_key_alone(ws, c)?;
    }

    // Written by the old key: the id, while the key still finds the item.
    {
        let project = ws.project();
        let lost: BTreeMap<&str, &BTreeSet<String>> = (changed.iter())
            .map(|c| (project.items[c.item].id.as_str(), &c.lost))
            .collect();
        let by_old = |id: Option<&str>, target: Option<&str>| {
            let lost = id.and_then(|id| lost.get(id));
            (lost.zip(target)).is_some_and(|(lost, t)| lost.contains(t))
        };
        let mut links = BTreeMap::new();
        for (file, l) in &mut before.links {
            let (by_key, rest) = std::mem::take(l).into_iter().partition(|f| {
                by_old(
                    f.target.as_ref().map(|(id, _)| id.as_str()),
                    Some(f.was.as_str()),
                )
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
        let mut wrote = write_fixes(
            ws,
            links,
            link_at,
            |_, _| true,
            crate::edit::update_links,
            &mut done,
        )?;
        wrote |= write_fixes(
            ws,
            refs,
            ref_at,
            |_, _| true,
            crate::edit::update_refs,
            &mut done,
        )?;
        if wrote {
            ws.refresh_written()?;
        }
    }

    keys(ws)?;
    ws.refresh_written()?;

    // What is out of date now and was not before. A target written by key that is found
    // only now was broken before. Again after a write: rows can be of the text of other
    // items, and a list that grows in a source file moves the lines below it.
    let stale = before.places();
    for _ in 0..ROUNDS {
        let now = Stale::now(ws);
        let new = |p: &Place| !stale.contains(p);
        let mut wrote = write_fixes(
            ws,
            now.links,
            link_at,
            |p, f| f.target.is_none() && new(p),
            crate::edit::update_links,
            &mut done,
        )?;
        wrote |= write_fixes(
            ws,
            now.refs,
            ref_at,
            |p, f| f.target.is_none() && new(p),
            crate::edit::update_refs,
            &mut done,
        )?;
        wrote |= write_fixes(
            ws,
            now.queries,
            query_at,
            |p, _| new(p),
            crate::edit::update_queries,
            &mut done,
        )?;
        wrote |= write_fixes(
            ws,
            now.tables,
            table_at,
            |p, _| new(p),
            crate::edit::update_tables,
            &mut done,
        )?;
        if !wrote {
            break;
        }
        ws.refresh_written()?;
    }
    let dropped = (listed.difference(&listing(ws, &ids)))
        .map(|(place, _)| place.clone())
        .collect();
    let now = super::names::Lines::now(ws, changed, &done);
    Ok(Outcome {
        done,
        stale,
        dropped,
        now,
    })
}

#[cfg(test)]
mod tests {
    use crate::api::set::{KeyNames, SetArgs, SetOutput, run};
    use crate::api::{Access, Workspace};

    /// <tyr-item id="59bc3293-79b3-45d3-9016-19341d62ce7d" type="unittest">
    /// In a long-running front end, which reads again only the files whose time or length
    /// changed, a new key is written as anywhere: what is written in memory is read, not
    /// what it kept of the file on disk, so that the answer reports nothing out of date;
    /// after it, and after a look, it shows what a new start reads.
    /// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_key_in_a_watched_workspace() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().canonicalize().unwrap();
        let id = |n: u32| format!("0000000{n}-0000-4000-8000-0000000000aa");
        let item = |n: u32| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\" key=\"S-{n}\">\n\n# T{n}\n\n</tyr-item>\n\n",
                id(n)
            )
        };
        let refs = format!(
            "See <tyr-ref target=\"{}\"/> and <tyr-ref target=\"{}\"/>.\n",
            id(1),
            id(2)
        );
        for (name, text) in [
            (
                "tyr-model.yaml",
                "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
            ),
            ("a.md", &format!("{}{}", item(1), item(2))),
            ("b.md", &refs),
        ] {
            std::fs::write(root.join(name), text).unwrap();
        }
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap();
        crate::api::check::run(
            &mut ws,
            &crate::api::check::CheckArgs {
                fix: true,
                ..Default::default()
            },
        )
        .unwrap();
        // Long enough ago for their parses to be reused.
        let ago = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for name in ["a.md", "b.md"] {
            let f = std::fs::File::options().write(true).open(root.join(name));
            f.unwrap().set_modified(ago).unwrap();
        }
        let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap().watched();
        let mut set = |items: &[&str], key: &str, check: bool| -> (KeyNames, bool) {
            let args = SetArgs {
                items: items.iter().map(|i| i.to_string()).collect(),
                fields: vec![format!("key={key}")],
                check,
                ..Default::default()
            };
            let out = match run(&mut ws, &args).unwrap() {
                SetOutput::One(r) => (r.names.unwrap(), r.findings.is_empty()),
                SetOutput::Many(r) => (r.names.unwrap(), r.findings.is_empty()),
            };
            let fresh = Workspace::open(&root, Access::ReadOnly).unwrap();
            assert_eq!(ws.project().items, fresh.project().items);
            assert_eq!(ws.project().refs, fresh.project().refs);
            out
        };
        for (items, key, shown) in [(&["S-1"][..], "S-9", 1), (&["S-9", "S-2"], "N-#", 2)] {
            let (looked, _) = set(items, key, true);
            let (done, clean) = set(items, key, false);
            assert_eq!(looked, done);
            assert_eq!((done.shown, clean), (shown, true));
        }
        let b = std::fs::read_to_string(root.join("b.md")).unwrap();
        assert!(b.contains("[N-1](") && b.contains("[N-2]("), "{b}");
    }
}
