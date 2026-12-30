//! `shared-ids`: two projects whose items have the same ids, as when one was made by copying
//! the other's folder. Inside one project a copy is a `duplicate-id`; between two of them no id
//! is wrong by itself, but reviews, known gaps and results are kept by id, so one's stand for
//! the other's. Only the opened project and those its own model lists are compared: another
//! customer of a product is no business of this one.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::{Code, Diagnostic, Severity, World, model_diag};
use crate::users::Listed;

// How many items were looked at, in tests: counted apart from the steps of the check around it,
// since this alone looks at every item of each project listed.
#[cfg(test)]
thread_local! {
    static LOOKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The projects that share ids, by their place in the world: how many of the second's items
/// have the id of one of the first. An id that several hold is counted for each of them against
/// the first that holds it, so that many copies of one project cost no comparison of each with
/// each: the opened one, then in the order of the model.
fn shared(w: &World) -> BTreeMap<(usize, usize), usize> {
    let listed = Listed::new(w);
    let mut out = BTreeMap::new();
    let own = &w.own().graph.by_id;
    let mut first: HashMap<&str, usize> = HashMap::new();
    let externals = &w.own().project.model.externals;
    let mut seen = HashSet::new();
    let others: Vec<usize> = (externals.iter())
        .filter_map(|x| w.index_of(&x.id))
        .filter(|k| listed.loaded.contains(k) && seen.insert(*k))
        .collect();
    for (n, &k) in others.iter().enumerate() {
        let Some(m) = w.member(k) else { continue };
        for id in m.graph.by_id.keys() {
            #[cfg(test)]
            LOOKED.with(|n| n.set(n.get() + 1));
            let with = match own.contains_key(id) {
                true => Some(0),
                false => first.get(id.as_str()).copied(),
            };
            match with {
                Some(j) => *out.entry((j, k)).or_default() += 1,
                // (Nobody asks for those of the last one.)
                None if n + 1 < others.len() => {
                    first.insert(id, k);
                }
                None => {}
            }
        }
    }
    out
}

/// A warning for each two projects that share ids, at the second one's entry in the model.
pub(super) fn shared_ids(w: &World) -> Vec<Diagnostic> {
    let model = &w.own().project.model;
    let shared = shared(w);
    if shared.is_empty() {
        return Vec::new();
    }
    let lines = crate::store::read_utf8(&model.model_path).ok().flatten();
    let entries = lines
        .map(|t| crate::model::lines::entries(&t))
        .unwrap_or_default();
    (shared.into_iter())
        .filter_map(|((j, k), n)| {
            let (this, all) = (w.ids[k]?, w.member(k)?.graph.by_id.len());
            let other = w.ids[j].unwrap_or("this project");
            let s = if all == 1 { "" } else { "s" };
            let have = if n == 1 {
                "has the id of an item"
            } else {
                "have ids of items"
            };
            let message = format!(
                "{n} of the {all} item{s} of {this} {have} of {other}: was one copied from the \
                 other? What is kept by id, such as reviews and known gaps, is taken for both"
            );
            let line = (entries.iter())
                .find(|e| e.section == "externals" && e.name == this)
                .map_or(1, |e| e.line);
            Some(Diagnostic {
                line,
                ..model_diag(model, Severity::Warning, Code::SharedIds, message)
            })
        })
        .collect()
}

#[cfg(test)]
mod tests;
