//! The history of an item that is not here any more, asked for by the key or id it had: which
//! item that was, and how it went (ADR 0007, 0068).
//!
//! Version control is searched for the newest commit that wrote the name as a value, once, and
//! for a limited time. Then its versions say which item had it, and the item's own log goes on
//! from there. The name may be another item's in an older commit: the one that had it last is
//! meant, and the answer names it by its id.

use std::time::{Duration, Instant};

use super::item::{ItemReads, ItemWalk, whole};
use super::pair::{self, Untouched};
use super::{At, ScanCache, changes, in_project, version, versions};
use crate::api::merge::What;
use crate::api::{ItemSummary, Workspace};
use crate::graph::{key_in, value_text};
use crate::model::Model;
use crate::scan::{Item, canonical_id};
use crate::vcs::{Commit, FileChange, Vcs};
use crate::{Error, Result, err};

/// How long the history is searched.
pub(super) const AT_MOST: Duration = Duration::from_secs(2);

/// An item that a name was written for, and what became of it.
pub(super) struct Gone {
    pub(super) id: String,
    pub(super) item: ItemSummary,
    /// The files it was in when it was last written.
    pub(super) paths: Vec<String>,
    /// How it went, in words.
    pub(super) words: String,
    /// It is in the last commit, and only the files lack it.
    pub(super) uncommitted: bool,
    /// It is here, under another name.
    pub(super) here: bool,
    /// The item as it was then, or as it is here.
    pub(super) then: Item,
    /// The commit its history starts at, when that is not the last one.
    pub(super) start: Option<String>,
    /// Another item had its id too, and is not meant.
    pub(super) apart: bool,
}

/// The item that had `name` last, when no item here has it now: `missing` says so, and is the
/// error where none is found. It then says also when the search stopped before its end.
pub(super) fn find(
    ws: &Workspace,
    vcs: &dyn Vcs,
    name: &str,
    missing: Error,
    within: Duration,
) -> Result<Gone> {
    let until = Instant::now() + within;
    let name = name.trim();
    if !may_be_a_name(ws, name) {
        return Err(missing);
    }
    let (found, stopped) = match written(ws, vcs, &canonical_id(name), until) {
        Ok(found) => found,
        // The item is not here all the same, but it may have been.
        Err(e) => {
            return Err(err!(
                NotFound,
                "{}; the history was not searched for it: {}",
                missing.message,
                e.message
            ));
        }
    };
    let Some(mut found) = found else {
        return Err(match stopped {
            None => missing,
            Some(back) => stopped_early(missing, within, back.as_deref()),
        });
    };
    let id = found.item.id.clone();
    let project = ws.project();
    let model = &project.model;
    if let Some(now) = project.items.iter().find(|i| i.id == id) {
        match went(ws, vcs, &found, now)? {
            Went::On => {}
            Went::As(key) => {
                if let Some(gone) = later(ws, vcs, name, &key, now, until) {
                    return Ok(gone);
                }
            }
            Went::Apart(from) => return apart(ws, vcs, name, *from, now),
        }
        let item = ItemSummary::new(project, now);
        return Ok(Gone {
            words: format!(
                "no item is called {name} any more: it is {} now",
                item.name()
            ),
            id,
            paths: vec![found.path],
            then: now.clone(),
            item,
            uncommitted: false,
            here: true,
            start: None,
            apart: false,
        });
    }
    // It may have gone on under another key, or in another file: as it was last written.
    if canonical_id(name) != id
        && let (Some(last), _) = written(ws, vcs, &id, until)?
    {
        if pair::called_otherwise(model, &last.item, &found.item) {
            match went(ws, vcs, &found, &last.item)? {
                Went::On => {}
                Went::As(key) => {
                    if let Some(gone) = later(ws, vcs, name, &key, &last.item, until) {
                        return Ok(gone);
                    }
                }
                Went::Apart(from) => return apart(ws, vcs, name, *from, &last.item),
            }
        }
        found = last;
    }
    let Written { item, path, .. } = found;
    let mut cache = ScanCache::default();
    let head = At::Rev(vcs.head());
    let there = version(model, vcs, &mut cache, None, head, &path)?
        .and_then(|v| v.items.iter().find(|i| i.id == id).cloned());
    let (words, last) = match &there {
        Some(_) => (NOT_COMMITTED.to_string(), there.clone()),
        None => how(ws, vcs, (&item, false), &path, None)?,
    };
    let then = last.unwrap_or(item);
    Ok(Gone {
        words: format!("{name} is not here any more: {words}"),
        id,
        item: ItemSummary::new(project, &then),
        then,
        paths: vec![path],
        uncommitted: there.is_some(),
        here: false,
        start: None,
        apart: false,
    })
}

const NOT_COMMITTED: &str = "removed from the files, not committed yet";

/// The answer for an item called `name` that got the key `key` and then went from beside
/// `other`, which had its id too; `None` where it is `other` itself, by this name or a later one.
fn later(
    ws: &Workspace,
    vcs: &dyn Vcs,
    name: &str,
    key: &str,
    other: &Item,
    until: Instant,
) -> Option<Gone> {
    let left = until.saturating_duration_since(Instant::now());
    if key == name || key_in(&ws.project().model, other).as_deref() == Some(key) || left.is_zero() {
        return None;
    }
    let missing = err!(NotFound, "no item matches '{key}'");
    let gone = find(ws, vcs, key, missing, left).ok()?;
    (gone.apart && gone.id == other.id).then(|| Gone {
        words: format!("{name} became {key}. {}", gone.words),
        ..gone
    })
}

/// The answer for the item `found`, called `name`, that went from beside `other`, which had its
/// id too.
fn apart(ws: &Workspace, vcs: &dyn Vcs, name: &str, found: Written, other: &Item) -> Result<Gone> {
    let project = ws.project();
    // Written by its last commit: what took it away is not committed.
    let uncommitted = found.after && {
        let there = version(
            &project.model,
            vcs,
            &mut ScanCache::default(),
            None,
            At::Rev(vcs.head()),
            &found.path,
        )?;
        let mut its = there.iter().flat_map(|v| &v.items);
        its.any(|i| i.id == found.item.id && names(ws, i, name))
    };
    let start = (!found.after).then(|| found.commit.id.clone());
    let words = match uncommitted {
        true => NOT_COMMITTED.to_string(),
        false => how(ws, vcs, (&found.item, true), &found.path, start.as_deref())?.0,
    };
    Ok(Gone {
        words: format!(
            "{name} is not here any more: {words}; its id is also that of {}, another item",
            ItemSummary::new(project, other).name()
        ),
        id: found.item.id.clone(),
        item: ItemSummary::new(project, &found.item),
        then: found.item,
        paths: vec![found.path],
        uncommitted,
        here: false,
        start,
        apart: true,
    })
}

/// What became of an item when its name went.
enum Went {
    /// It went on, or nothing says otherwise.
    On,
    /// It went on under this key.
    As(String),
    /// It went, as this says, and the other item of its id, which was there before, stayed.
    Apart(Box<Written>),
}

/// What became of the item `found` when its name went, as the two versions of the files that
/// this changed say. `other`: the item that had its id since.
fn went(ws: &Workspace, vcs: &dyn Vcs, found: &Written, other: &Item) -> Result<Went> {
    let project = ws.project();
    let model = &project.model;
    let id = other.id.as_str();
    let mut found = found.clone();
    let in_last = || -> Result<bool> {
        let (head, mut cache) = (At::Rev(vcs.head()), ScanCache::default());
        let there = version(model, vcs, &mut cache, None, head, &found.path)?;
        let mut its = there.iter().flat_map(|v| &v.items);
        Ok(its.any(|it| is_it(model, &found, it)))
    };
    let files = match found.after {
        // All the commit changed: the search names only the files that lost or gained the name.
        false => whole(vcs, &found.commit)?.files.clone(),
        true if in_last()? => changes(project, vcs, vcs.head(), None)?.files,
        true => match by_a_merge(ws, vcs, &found)? {
            Some((taken, files)) => {
                found = taken;
                files
            }
            None => return Ok(Went::On),
        },
    };
    let commit = found.commit.id.clone();
    let at = match found.after {
        false => (At::Nowhere, At::Made(commit.as_str())),
        true => (At::Rev(vcs.head()), At::WorkingTree),
    };
    let files: Vec<_> = (files.into_iter())
        .filter(|f| in_project(model, &f.path))
        .collect();
    let v = versions(model, vcs, &mut ScanCache::default(), at, &files)?;
    let its = |it: &Item| is_it(model, &found, it);
    let Some(was) = pair::names(&v.before, id).find(|n| its(&v.before[*n].0)) else {
        return Ok(Went::On);
    };
    if let Some((now, _)) = v.now.get(was) {
        return Ok(key_in(model, now).map_or(Went::On, Went::As));
    }
    // Another one in the files of this change, or in one that it did not touch: that is the
    // file where the other item is now, or one where it was.
    let untouched = Untouched::between(model, vcs, at);
    let stays = pair::names(&v.now, id).next().is_some() || untouched.has(&v, &other.file, id) || {
        let mut reads = ItemReads::of(id);
        let paths = vec![other.file.clone()];
        let mut walk = ItemWalk::new((model, vcs), &mut reads, id, paths, None).of(other, true);
        while walk.next()?.is_some() {}
        let paths = walk.position().paths;
        paths.iter().any(|p| untouched.has(&v, p, id))
    };
    Ok(match stays {
        true => Went::Apart(Box::new(found)),
        false => Went::On,
    })
}

/// Whether `it` is the item `found`, in the file it was in.
fn is_it(model: &Model, found: &Written, it: &Item) -> bool {
    it.id == found.item.id
        && it.file == found.path
        && key_in(model, it) == key_in(model, &found.item)
}

/// The merge that took away the item `found`, which the last ordinary commit that wrote its name
/// still had and the last commit has not, with the files it changed against a version that had
/// the item; `None` where no merge is found.
fn by_a_merge(
    ws: &Workspace,
    vcs: &dyn Vcs,
    found: &Written,
) -> Result<Option<(Written, Vec<FileChange>)>> {
    let model = &ws.project().model;
    let mut reads = ItemReads::of(&found.item.id);
    let paths = vec![found.path.clone()];
    let mut walk =
        ItemWalk::new((model, vcs), &mut reads, &found.item.id, paths, None).of(&found.item, true);
    let Some(c) = walk.next()? else {
        return Ok(None);
    };
    for files in c.sides(model, vcs)? {
        let at = (At::Nowhere, At::Made(c.commit.id.as_str()));
        let v = versions(model, vcs, &mut ScanCache::default(), at, &files)?;
        let was = pair::names(&v.before, &found.item.id)
            .map(|n| &v.before[n].0)
            .find(|it| is_it(model, found, it));
        if let Some(was) = was {
            let taken = Written {
                item: was.clone(),
                path: found.path.clone(),
                commit: c.commit.clone(),
                after: false,
            };
            return Ok(Some((taken, files)));
        }
    }
    Ok(None)
}

/// Whether an item could be called `name`: what is no id and no value of a unique field is not
/// searched for.
fn may_be_a_name(ws: &Workspace, name: &str) -> bool {
    let hex = canonical_id(name).replace('-', "");
    if hex.len() >= 8 && hex.len() <= 32 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return true;
    }
    let types = ws.project().model.items.iter();
    (types.flat_map(|t| &t.fields)).any(|f| f.unique && f.kind.parse(name).is_ok())
}

/// Whether `item` is called `name`: by a unique field, or by its id or the beginning of it.
fn names(ws: &Workspace, item: &Item, name: &str) -> bool {
    let def = ws.project().model.item_type(&item.item_type);
    let unique = def.into_iter().flat_map(|d| &d.fields).filter(|f| f.unique);
    let mut unique = unique.filter_map(|f| item.fields.get(&f.name));
    let id = canonical_id(name).to_ascii_lowercase();
    unique.any(|v| value_text(v) == name) || id.len() >= 8 && item.id.starts_with(&id)
}

/// An item that a name was written for, in the commit that did that last, or took it away.
#[derive(Clone)]
struct Written {
    item: Item,
    path: String,
    commit: Commit,
    /// The item is as it was after the commit, not before it.
    after: bool,
}

/// What was found, with how far back the search came when time ended it.
type Search = (Option<Written>, Option<Option<String>>);

/// The item called `name` that a commit last wrote, or took away.
fn written(ws: &Workspace, vcs: &dyn Vcs, name: &str, until: Instant) -> Result<Search> {
    let model = &ws.project().model;
    let within = until.saturating_duration_since(Instant::now());
    if within.is_zero() {
        return Ok((None, Some(None)));
    }
    let mut search = vcs.wrote(name, within)?;
    let mut cache = ScanCache::default();
    let mut back = None;
    while let Some(c) = search.commits.next() {
        let c = c?;
        // What was read when time ended it may be cut short.
        if search.stopped() {
            break;
        }
        cache.next_generation();
        // As it is after the commit, else as the commit took it away.
        for new in [true, false] {
            for f in c.files.iter().filter(|f| in_project(model, &f.path)) {
                let Some(handle) = super::item::handle(f, new) else {
                    continue;
                };
                let v = version(model, vcs, &mut cache, Some(handle), At::Nowhere, &f.path)?;
                let items = v.iter().flat_map(|v| &v.items);
                if let Some(it) = items.into_iter().find(|i| names(ws, i, name)) {
                    let found = Written {
                        item: it.clone(),
                        path: f.path.clone(),
                        commit: c.commit.clone(),
                        after: new,
                    };
                    return Ok((Some(found), None));
                }
            }
        }
        back = Some(c.commit.date);
        if Instant::now() >= until {
            return Ok((None, Some(back)));
        }
    }
    Ok((None, search.stopped().then_some(back)))
}

fn stopped_early(missing: Error, within: Duration, back: Option<&str>) -> Error {
    let to = back.map_or(String::new(), |d| {
        format!(", back to {}", d.get(..10).unwrap_or(d))
    });
    err!(
        NotFound,
        "{}; the history was searched for it for {} s only{to}: an older item may have had this name (`git log -S` searches all of it)",
        missing.message,
        within.as_secs()
    )
}

/// By which commit the item went that is not in the last one, and the item as it was then.
/// `apart`: another item has its id too. `start`: the commit to look from, else the last one.
fn how(
    ws: &Workspace,
    vcs: &dyn Vcs,
    (it, apart): (&Item, bool),
    path: &str,
    start: Option<&str>,
) -> Result<(String, Option<Item>)> {
    let model = &ws.project().model;
    let id = it.id.as_str();
    let mut reads = ItemReads::of(id);
    let mut walk = ItemWalk::new((model, vcs), &mut reads, id, vec![path.to_string()], start)
        .with_losses(ws)
        .of(it, apart);
    let short = |c: &str| c[..c.len().min(8)].to_string();
    let mut words: Option<String> = None;
    while let Some(c) = walk.next()? {
        let by = format!("{} {}", short(&c.commit.id), c.commit.summary);
        let lost = c.not_kept.as_ref().is_some_and(|n| {
            let mut of = n.sides.iter().flat_map(|s| &s.items);
            of.any(|l| l.change == What::Added) || !n.dropped.is_empty()
        });
        if lost {
            words.get_or_insert(format!("not kept by merge {by}"));
        }
        match &c.now {
            Some(item) => {
                let words = words.unwrap_or("no commit found that removed it".to_string());
                return Ok((words, Some(item.clone())));
            }
            // Of a branch's removal and a merge that took it, the removal says more.
            None if c.not_kept.is_none() => {
                words.get_or_insert(format!("removed by {by}"));
            }
            None => {}
        }
    }
    let words = words.unwrap_or("no commit found that removed it".to_string());
    Ok((words, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::vcs::testing::{git, has_git};

    /// <tyr-item id="4d6e4970-e207-4cab-ae59-0118c007d5e6" type="unittest">
    /// Where time ends the search, the answer is that no item is there, with how long the
    /// history was searched, not that there never was one; a search that ends by itself says
    /// only the former. A text that can be no key of the model is not searched for.
    /// <tyr-link type="verifies" target="da8e7620-2c92-4dd3-9417-d5da1cf4cded"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_search_that_stopped_says_so() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
        write(
            "tyr-model.yaml",
            "vcs: git\nitems:\n  - name: req\n    fields:\n      - name: key\n        type: {type: pattern, regex: 'S-[0-9]+'}\n        unique: true\n",
        );
        write(
            "a.md",
            "<tyr-item id=\"11111111-0000-4000-8000-000000000000\" type=\"req\" key=\"S-1\">\nOne.\n</tyr-item>\n",
        );
        git(d.path(), &["init", "-q"]);
        git(d.path(), &["add", "-A"]);
        git(d.path(), &["commit", "-qm", "one"]);
        write("a.md", "None.\n");
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let vcs = ws.vcs().unwrap();
        let look = |name: &str, within: Duration| {
            let missing = ws.resolve(name).unwrap_err();
            let _ = crate::vcs::take_runs();
            let said = find(&ws, vcs.as_ref(), name, missing, within);
            let runs = crate::vcs::take_runs().len();
            (said.map(|g| g.words).unwrap_or_else(|e| e.message), runs)
        };
        let long = Duration::from_secs(600);
        let (said, _) = look("S-1", Duration::ZERO);
        assert!(
            said.starts_with("no item matches 'S-1'; the history was searched for it for 0 s only"),
            "{said}"
        );
        assert_eq!(
            look("S-1", long).0,
            "S-1 is not here any more: removed from the files, not committed yet"
        );
        assert_eq!(look("S-2", long).0, "no item matches 'S-2'");
        assert_eq!(look("limits", long), ("no item matches 'limits'".into(), 0));
    }
}
