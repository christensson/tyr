//! Which item of one version is which of another, where two items have one id (`duplicate-id`):
//! a comparison tells each as itself (ADR 0007).

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::ops::Bound;
use std::rc::Rc;

use super::{At, ItemsById, ScanCache, Scanned, Versions, version};
use crate::graph::key_in;
use crate::model::Model;
use crate::scan::{Item, Project};
use crate::vcs::Vcs;

/// An item of one version, with the key it has there.
pub(in crate::api) struct Copy<'a> {
    key: Option<String>,
    it: &'a Item,
}

impl<'a> Copy<'a> {
    pub(in crate::api) fn of(model: &Model, it: &'a Item) -> Copy<'a> {
        Copy {
            key: key_in(model, it),
            it,
        }
    }

    /// Whether `other` has another key: then only its place may say that it is this one.
    fn is_called_otherwise(&self, other: &Copy) -> bool {
        self.key.is_some() && other.key.is_some() && self.key != other.key
    }
}

/// The items of one id in two versions, by their places in the lists given: those that are one
/// item, the surest first, and those that only one version has.
#[derive(Debug, Default, PartialEq)]
pub(in crate::api) struct Paired {
    pub(in crate::api) both: Vec<(usize, usize)>,
    /// Their keys tell all of them: each has one, which no other of its version has, and those
    /// that are one item have the same. Else file, text or order decided.
    pub(in crate::api) sure: bool,
    pub(in crate::api) before: Vec<usize>,
    pub(in crate::api) now: Vec<usize>,
}

/// What may tell that two items of one id are the same, the surest first.
type Alike<'c> = (Option<&'c str>, Option<&'c str>, Option<&'c str>);

const STEPS: usize = 8;

/// What `c` has to share with an item of the other version in step `n`: its key, file and text.
fn alike<'c>(c: &'c Copy, n: usize) -> Option<Alike<'c>> {
    let key = c.key.as_deref();
    let (file, text) = (Some(c.it.file.as_str()), Some(c.it.data.as_str()));
    match n {
        0 => Some((key, file, text)),
        1 => Some((Some(key?), file, None)),
        2 => Some((Some(key?), None, text)),
        3 => Some((Some(key?), None, None)),
        // Another key, or none in one of them, from here on.
        4 => Some((None, file, text)),
        5 => Some((None, file, None)),
        // Only those without a key can have moved and be known by nothing else.
        6 => key.is_none().then_some((None, None, text)),
        _ => key.is_none().then_some((None, None, None)),
    }
}

/// Pairs the items `before` and `now`, all of one id. One alone in both versions is one item,
/// whatever changed in it. Else an item is the one with its key, or the one in its file, of
/// several the one with its text; and where nothing tells, the first is the first. Each step
/// goes through the items once.
pub(in crate::api) fn pair(before: &[Copy], now: &[Copy]) -> Paired {
    let mut out = Paired::default();
    if let ([_], [_]) = (before, now) {
        (out.both, out.sure) = (vec![(0, 0)], true);
        return out;
    }
    let mut left = [
        (0..before.len()).collect::<Vec<_>>(),
        (0..now.len()).collect(),
    ];
    for n in 0..STEPS {
        if left.iter().any(Vec::is_empty) {
            break;
        }
        let mut free: HashMap<Alike, VecDeque<usize>> = HashMap::new();
        for &j in &left[1] {
            #[cfg(test)]
            crate::growth::step();
            if let Some(like) = alike(&now[j], n) {
                free.entry(like).or_default().push_back(j);
            }
        }
        let mut taken = vec![false; now.len()];
        left[0].retain(|&i| {
            #[cfg(test)]
            crate::growth::step();
            let like = alike(&before[i], n).and_then(|like| free.get_mut(&like)?.pop_front());
            if let Some(j) = like {
                taken[j] = true;
                out.both.push((i, j));
            }
            like.is_none()
        });
        left[1].retain(|&j| !taken[j]);
    }
    let [mut b, mut n] = left;
    if out.both.is_empty() && !b.is_empty() && !n.is_empty() {
        out.both.push((b.remove(0), n.remove(0)));
    }
    (out.before, out.now) = (b, n);
    let own_keys = |all: &[Copy]| {
        let mut seen = HashSet::new();
        (all.iter()).all(|c| c.key.as_ref().is_some_and(|k| seen.insert(k)))
    };
    out.sure = own_keys(before)
        && own_keys(now)
        && (out.both.iter()).all(|&(i, j)| before[i].key == now[j].key);
    out
}

/// [`Copy`] of each of `all`.
pub(super) fn copies<'a>(model: &Model, all: &'a [Item]) -> Vec<Copy<'a>> {
    all.iter().map(|it| Copy::of(model, it)).collect()
}

/// The items of `project` that have an id, by it.
pub(in crate::api) fn places(project: &Project) -> BTreeMap<&str, Vec<usize>> {
    let mut all: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, it) in project
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| !it.id.is_empty())
    {
        all.entry(&it.id).or_default().push(i);
    }
    all
}

/// The items of one id in two versions of a project, paired: `was` and `is` are their places in
/// each.
pub(in crate::api) fn pair_at(
    (then, was): (&Project, &[usize]),
    (now, is): (&Project, &[usize]),
) -> Paired {
    if was.len().max(is.len()) < 2 {
        let one = |all: &[usize], other: &[usize]| {
            all.iter().filter(|_| other.is_empty()).copied().collect()
        };
        return Paired {
            both: was.iter().copied().zip(is.iter().copied()).collect(),
            sure: true,
            before: one(was, is),
            now: one(is, was),
        };
    }
    let b: Vec<Copy> = was
        .iter()
        .map(|&i| Copy::of(&then.model, &then.items[i]))
        .collect();
    let n: Vec<Copy> = is
        .iter()
        .map(|&i| Copy::of(&now.model, &now.items[i]))
        .collect();
    let p = pair(&b, &n);
    Paired {
        both: p.both.iter().map(|&(i, j)| (was[i], is[j])).collect(),
        sure: p.sure,
        before: p.before.iter().map(|&i| was[i]).collect(),
        now: p.now.iter().map(|&j| is[j]).collect(),
    }
}

/// Which of `all`, items of one id, is the item `known` from another version: with its key, else
/// in its file with its text, else in its file. `key`: the
/// one it has there, when that is known. `None` when each has another key.
pub(super) fn which<'i>(
    model: &Model,
    all: impl Iterator<Item = &'i Item>,
    known: &Item,
    key: Option<&str>,
) -> Option<usize> {
    let mut known = Copy::of(model, known);
    if let Some(key) = key {
        known.key = Some(key.to_string());
    }
    let rank = |it: &Item| {
        let c = Copy::of(model, it);
        let (file, text) = (it.file == known.it.file, it.data == known.it.data);
        (!known.is_called_otherwise(&c)).then_some((c.key == known.key, file, text))
    };
    let ranks = (all.enumerate()).filter_map(|(n, it)| Some((rank(it)?, n)));
    // The first of those as like it.
    ranks
        .max_by_key(|(rank, n)| (*rank, std::cmp::Reverse(*n)))
        .map(|(_, n)| n)
}

/// Whether the items `a` and `b` of one id have different keys.
pub(super) fn called_otherwise(model: &Model, a: &Item, b: &Item) -> bool {
    Copy::of(model, a).is_called_otherwise(&Copy::of(model, b))
}

/// The items of one version of some files by id, mostly one of each.
pub(super) type WithId = BTreeMap<String, Vec<(Item, Rc<Scanned>)>>;

/// Where the items that share an id stand in a version: in which file, at which line, under
/// which name in its [`ItemsById`]. Empty where each id is one item's.
#[derive(Default)]
pub(super) struct Shared(HashMap<String, HashMap<usize, String>>);

impl Shared {
    fn add(&mut self, it: &Item, name: &str) {
        let file = self.0.entry(it.file.clone()).or_default();
        file.insert(it.line, name.to_string());
    }

    /// The name of the item of id `id` at `line` of `file`: its id, but for one that shares it.
    pub(super) fn name<'s>(&'s self, id: &'s str, file: &str, line: usize) -> &'s str {
        let name = self.0.get(file).and_then(|f| f.get(&line));
        name.map_or(id, |n| n)
    }
}

/// All names that items of id `id` have in `all`.
pub(super) fn names<'m>(all: &'m ItemsById, id: &str) -> impl Iterator<Item = &'m String> {
    // A space is in no id, and comes before `!`.
    let range = all.range::<str, _>((
        Bound::Included(id),
        Bound::Excluded(format!("{id}!").as_str()),
    ));
    let id = id.to_string();
    (range.filter(move |(_, (it, _))| it.id == id)).map(|(name, _)| name)
}

/// Each id with its item in both versions, and where items share one. Of these, each that is in
/// both has one name in both, and the surest the id itself; the others have names of their own,
/// which are no ids.
pub(super) fn by_id(model: &Model, before: WithId, now: WithId) -> ([ItemsById; 2], [Shared; 2]) {
    let mut out: [ItemsById; 2] = Default::default();
    let mut shared: [Shared; 2] = Default::default();
    let mut put = |id: String, sides: [Vec<(Item, Rc<Scanned>)>; 2]| {
        if sides.iter().all(|all| all.len() < 2) {
            for (k, all) in sides.into_iter().enumerate() {
                // Not `extend`, which builds the whole map again.
                if let Some(x) = all.into_iter().next() {
                    out[k].insert(id.clone(), x);
                }
            }
            return;
        }
        let p = {
            let [b, n] = sides.each_ref().map(|all| -> Vec<Copy> {
                all.iter().map(|(it, _)| Copy::of(model, it)).collect()
            });
            pair(&b, &n)
        };
        let mut names = sides.each_ref().map(|all| vec![String::new(); all.len()]);
        let both = p.both.iter().map(|&(i, j)| [Some(i), Some(j)]);
        let one = (p.before.iter().map(|&i| [Some(i), None]))
            .chain(p.now.iter().map(|&j| [None, Some(j)]));
        for (n, at) in both.chain(one).enumerate() {
            for (k, i) in at.iter().enumerate() {
                if let Some(i) = i {
                    names[k][*i] = match n {
                        0 => id.clone(),
                        _ => format!("{id} {n}"),
                    };
                }
            }
        }
        for (k, (all, names)) in sides.into_iter().zip(names).enumerate() {
            for (x, name) in all.into_iter().zip(names) {
                shared[k].add(&x.0, &name);
                out[k].insert(name, x);
            }
        }
    };
    let mut left = now;
    for (id, b) in before {
        let n = left.remove(&id).unwrap_or_default();
        put(id, [b, n]);
    }
    for (id, n) in left {
        put(id, [Vec::new(), n]);
    }
    (out, shared)
}

/// Whether an item stands in a file that did not change between two versions: another item than
/// one of the same id in the files that did. Each file is read once.
pub(in crate::api) struct Untouched<'a> {
    model: &'a Model,
    vcs: &'a dyn Vcs,
    rev: Option<&'a str>,
    ids: RefCell<HashMap<String, HashSet<String>>>,
}

impl<'a> Untouched<'a> {
    pub(in crate::api) fn between(
        model: &'a Model,
        vcs: &'a dyn Vcs,
        (base, head): (At<'a>, At<'a>),
    ) -> Untouched<'a> {
        let rev = [base, head].into_iter().find_map(|at| match at {
            At::Rev(rev) | At::Made(rev) => Some(rev),
            At::WorkingTree | At::Nowhere => None,
        });
        Untouched {
            model,
            vcs,
            rev,
            ids: RefCell::default(),
        }
    }

    /// Whether `file`, none of those `v` compares, had an item of id `id` in both versions,
    /// beside one that `v` compares.
    pub(in crate::api) fn has(&self, v: &Versions, file: &str, id: &str) -> bool {
        // Mostly no item of this id is among the files that did: then there is nothing to tell
        // apart, and nothing is read.
        let compared = |all: &ItemsById| names(all, id).next().is_some();
        if v.has_file(file) || !(compared(&v.before) || compared(&v.now)) {
            return false;
        }
        let mut read = self.ids.borrow_mut();
        let ids = read.entry(file.to_string()).or_insert_with(|| {
            let at = self.rev.map_or(At::Nowhere, At::Rev);
            let then = version(
                self.model,
                self.vcs,
                &mut ScanCache::default(),
                None,
                at,
                file,
            );
            let then = then.ok().flatten();
            (then.iter().flat_map(|s| &s.items))
                .map(|it| it.id.clone())
                .collect()
        });
        ids.contains(id)
    }
}

#[cfg(test)]
mod tests;
