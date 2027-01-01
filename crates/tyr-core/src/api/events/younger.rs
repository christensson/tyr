//! Links younger than the run (ADR 0054): a target passed, and only afterwards somebody linked
//! it to the item its pass counts for, or gave the link another type. The pass stays, since both
//! read as they did; that the run tested this item is what nobody has said. Told only where it
//! is known: each run that carries the pass is of a commit that was read, holds the target, and
//! holds it without the link. What the judgement has read already answers; git is asked only
//! of a commit that lacks such a link, whether a branch joined since had it before.

use std::collections::{HashMap, HashSet};

use super::external::Via;
use super::outdated::{Run, Then};
use super::words::qualified;
use super::{Ev, Judged, LinkedSince, Status, StatusRow, Through, Verdict};
use crate::graph::ItemRef;
use crate::model::Model;
use crate::scan::{Link, Project};

/// The commits of the runs that a target passed in without its link to an item.
#[derive(Debug, Clone, Default)]
pub(super) struct Younger {
    pub(super) commits: Vec<String>,
    /// The type of its link to the item there, where it had one.
    pub(super) was: Option<String>,
}

/// What a commit holds of a link as it is now.
pub(super) enum Had {
    It,
    /// One to the same item, of this type.
    As(String),
    Nothing,
    /// A link there names its target by key or short id, which today's items may not have.
    NotKnown,
}

/// Whether `links`, of a target at a commit, hold the one of type `now` to the item with id
/// `x`: by id, wherever the item stands and whatever it is called. `names` are the link types of
/// the commit's model, where they are known: a type that is gone and one that is new since are one
/// that was renamed.
pub(super) fn had<'a>(
    links: impl IntoIterator<Item = &'a Link>,
    names: Option<&HashSet<String>>,
    x: &str,
    now: &str,
    model: &Model,
) -> Had {
    let (mut other, mut unclear) = (None, false);
    for l in links {
        if l.target.len() != 36 || uuid::Uuid::parse_str(&l.target).is_err() {
            unclear = true;
            continue;
        }
        if !l.target.eq_ignore_ascii_case(x) {
            continue;
        }
        let renamed = || {
            model.links.iter().all(|k| k.name != l.link_type)
                && names.is_none_or(|n| !n.contains(now))
        };
        if l.link_type == now || renamed() {
            return Had::It;
        }
        other.get_or_insert_with(|| l.link_type.clone());
    }
    match other {
        _ if unclear => Had::NotKnown,
        Some(was) => Had::As(was),
        None => Had::Nothing,
    }
}

/// The links of items, by the item's id.
type Links = HashMap<String, Vec<Link>>;

fn links_of(project: Project) -> Links {
    let mut of = Links::new();
    for it in project.items {
        of.entry(it.id).or_default().extend(it.links);
    }
    of
}

/// What was asked of the commits beside those of the runs, each once.
#[derive(Default)]
pub(super) struct Beside {
    /// By the run's commit; `None` where git does not tell.
    commits: HashMap<usize, Option<Vec<String>>>,
    /// By the project, its commit and the file.
    files: HashMap<(usize, String, String), Links>,
    /// By the project and its commit, read whole: where an item stands in another file there.
    whole: HashMap<(usize, String), Option<Links>>,
}

impl Judged<'_> {
    /// For target `t`, whose events `events` pass it, and `x`, an item it links to with `via`:
    /// the commits of the runs that carry the pass, when none of them holds that link. `None`
    /// where one does, or may.
    pub(super) fn younger(
        &self,
        t: ItemRef,
        x: ItemRef,
        via: &Via,
        events: &[&Ev],
    ) -> Option<Younger> {
        let (now, to) = (self.world.item(t), self.world.item(x));
        let model = &self.world.member(t.project)?.project.model;
        let mut seen: HashSet<usize> = HashSet::new();
        let mut without: Vec<(usize, Option<String>)> = Vec::new();
        for e in events.iter().filter(|e| e.outcome == Some(Verdict::Pass)) {
            let Run::Other(n) = self.sources[e.source?].run else {
                return None;
            };
            if !seen.insert(n) {
                continue;
            }
            let o = &self.others[n];
            let then = o.then.as_ref().filter(|_| o.project == t.project)?;
            let copies = then.items.get(&now.id)?;
            // One that read either of them otherwise does not carry the pass.
            if self.reads_otherwise(n, t) || self.reads_otherwise(n, x) {
                continue;
            }
            let links = copies.iter().flat_map(|it| &it.links);
            match had(links, Some(&then.links), &to.id, &via.name, model) {
                Had::It | Had::NotKnown => return None,
                Had::As(was) => without.push((n, Some(was))),
                Had::Nothing => without.push((n, None)),
            }
        }
        if (without.iter()).any(|(n, _)| self.stood_beside(*n, t, x, via)) {
            return None;
        }
        // A link of the other type that is still there is not the one that changed.
        let still = |ty: &str| {
            (self.world.edges(t).iter())
                .any(|e| e.outgoing && e.other == x && self.world.link(e).link_type == ty)
        };
        let was = without.first()?.1.clone();
        let was = was.filter(|w| without.iter().all(|(_, o)| o.as_ref() == Some(w)) && !still(w));
        Some(Younger {
            commits: (without.iter())
                .filter_map(|(n, _)| self.others[*n].commit.clone().ok())
                .collect(),
            was,
        })
    }

    /// Whether a commit as old as that of run `n`, or older, which the run's does not stand on or
    /// whose link it took out, has the link already: the link is no younger than the run.
    fn stood_beside(&self, n: usize, t: ItemRef, x: ItemRef, via: &Via) -> bool {
        let o = &self.others[n];
        let (Ok(commit), Ok(head), Some(m)) = (
            &o.commit,
            &self.heads[&o.project],
            self.world.member(t.project),
        ) else {
            return true;
        };
        let (now, model) = (self.world.item(t), &m.project.model);
        let mut beside = self.readings.beside.borrow_mut();
        let Beside {
            commits,
            files,
            whole,
        } = &mut *beside;
        let asked = commits
            .entry(n)
            .or_insert_with(|| head.vcs.joined_since(commit, &head.commit).ok());
        let Some(commits) = asked else { return true };
        if commits.is_empty() {
            return false;
        }
        let there = (o.then.iter())
            .filter_map(|then| then.items.get(&now.id))
            .flatten();
        let places: HashSet<&str> = (there.map(|it| it.file.as_str()))
            .chain([now.file.as_str()])
            .collect();
        let to = &self.world.item(x).id;
        let has = |links: &[Link]| {
            let had = had(links, None, to, &via.name, model);
            matches!(had, Had::It | Had::NotKnown)
        };
        commits.iter().any(|c| {
            let mut there = false;
            for file in &places {
                let key = (o.project, c.clone(), file.to_string());
                let of = files.entry(key).or_insert_with(|| {
                    crate::stop::here();
                    match head.vcs.read_at(Some(c), file) {
                        Ok(Some(text)) => {
                            links_of(Project::of_texts(model.clone(), [(*file, text.as_str())]))
                        }
                        _ => Links::new(),
                    }
                });
                if let Some(links) = of.get(&now.id) {
                    if has(links) {
                        return true;
                    }
                    there = true;
                }
            }
            if there {
                return false;
            }
            // In a file of another name there, or not there yet.
            let of = whole.entry((o.project, c.clone())).or_insert_with(|| {
                let model = self.model_read(o.project, model);
                let read = self.project_then(model, &*head.vcs, c);
                read.ok().map(links_of)
            });
            match of {
                Some(of) => of.get(&now.id).is_some_and(|links| has(links)),
                None => true,
            }
        })
    }
}

/// The links younger than the run that items of `through` pass over, by the names of their ends.
pub(super) fn linked_since(through: &[Through]) -> Option<LinkedSince> {
    const SHOWN: usize = 3;
    let mut out = LinkedSince::default();
    let pass = |i: &&StatusRow| i.status == Status::Pass;
    for i in through.iter().flat_map(|x| &x.items).filter(pass) {
        for l in i.targets.iter().filter(|l| !l.linked_since.is_empty()) {
            out.count += 1;
            out.runs = out.runs.max(l.linked_since.len());
            if out.links.len() == SHOWN {
                continue;
            }
            let was = (l.linked_as.as_ref()).map_or(String::new(), |w| format!(" ({w} before)"));
            (out.links).push(format!("{} ← {}{was}", qualified(&i.item), l.name));
            if out.target.is_empty() {
                out.target.clone_from(&l.name);
            }
        }
    }
    (out.count > 0).then_some(out)
}

impl Then {
    /// What a commit's `project` says of a later reading.
    pub(super) fn of(project: Project) -> Then {
        let mut items: HashMap<String, Vec<crate::scan::Item>> = HashMap::new();
        for it in project.items {
            items.entry(it.id.clone()).or_default().push(it);
        }
        Then {
            items,
            links: (project.model.links.iter())
                .map(|l| l.name.clone())
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests;
