//! Links written by key, and the text between a link's tags (ADR 0016).
//!
//! A link holds its target's id. One written by key, unique field value or short id is an
//! error (`link-by-key`) that `tyr check --fix` turns into the id. With `link_text: true` in
//! the model, a link carries its target's key between its tags, text tyr owns: checked
//! (`stale-link-text`) and written by `check --fix`, `link` and `create`.

use crate::diagnostic::{GIVE_ID_FIRST, SETTLE_FIRST};
use std::collections::BTreeMap;

use crate::graph::{ItemRef, World, is_local};
use crate::scan::Link;
use crate::users::Listed;

/// The text a link to `r` carries: the target's key, else its short id.
pub fn text_for(w: &World, r: ItemRef) -> String {
    let m = w.member(r.project).expect("a ref to a loaded project");
    crate::graph::key_or_short(m.project, w.item(r))
}

/// The item a link written in project `k` names by key, unique field value or short id
/// instead of its id: in the project its `project` attribute names, else in project `k`,
/// else in exactly one of the projects that one's model lists. `None` for a target written as an id.
pub fn by_key(w: &World, k: usize, l: &Link) -> Option<ItemRef> {
    if uuid::Uuid::parse_str(&l.target).is_ok() {
        return by_id_elsewhere(w, k, l);
    }
    let src = w.member(k)?.project;
    let search = |j: usize| -> Option<ItemRef> {
        let m = w.member(j)?;
        crate::refs::resolve(m.graph, &l.target)
            .filter(|&(_, by_key)| by_key)
            .map(|(i, _)| ItemRef {
                project: j,
                item: i,
            })
    };
    if !is_local(src, l) {
        return search(w.index_of(l.project.as_deref()?)?);
    }
    if let Some(r) = search(k) {
        return Some(r);
    }
    match others(w, k, l).as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The items of the projects that `k`'s model lists that a link's key (unique field value,
/// short id) names, one per project at most: a link leads into no other.
fn others(w: &World, k: usize, l: &Link) -> Vec<ItemRef> {
    let listed = Listed::of(w, k);
    (listed.loaded.iter().copied())
        .filter_map(|j| {
            let m = w.member(j)?;
            crate::refs::resolve(m.graph, &l.target)
                .filter(|&(_, by_key)| by_key)
                .map(|(i, _)| ItemRef {
                    project: j,
                    item: i,
                })
        })
        .collect()
}

/// For a link written in project `k` without a `project` attribute whose target, a key, is
/// not in `k` but in several other projects: their ids, to name in the message.
pub fn ambiguous(w: &World, k: usize, l: &Link) -> Vec<String> {
    let Some(src) = w.member(k).map(|m| m.project) else {
        return Vec::new();
    };
    if !is_local(src, l) || uuid::Uuid::parse_str(&l.target).is_ok() {
        return Vec::new();
    }
    let hits = others(w, k, l);
    if hits.len() < 2 {
        return Vec::new();
    }
    hits.iter()
        .map(|r| w.ids[r.project].unwrap_or_default().to_string())
        .collect()
}

/// A link written as an id that is not in the project it names (or, without a `project`
/// attribute, in its own), or not written in lowercase: the item with that id when exactly
/// one of it and the projects it lists has it, for `check --fix` to write the id and project as
/// they belong.
fn by_id_elsewhere(w: &World, k: usize, l: &Link) -> Option<ItemRef> {
    if by_id(w, k, l).is_some() {
        return None;
    }
    let id = crate::scan::canonical_id(&l.target);
    let listed = Listed::of(w, k);
    let hits: Vec<ItemRef> = (0..w.members.len())
        .filter(|&j| listed.sees(j))
        .filter_map(|j| {
            let m = w.member(j)?;
            m.graph.by_id.get(id.as_str()).map(|&i| ItemRef {
                project: j,
                item: i,
            })
        })
        .collect();
    match hits.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The item a link written in project `k` points to by its id, if it is loaded.
pub fn by_id(w: &World, k: usize, l: &Link) -> Option<ItemRef> {
    let src = w.member(k)?.project;
    let j = if is_local(src, l) {
        k
    } else {
        w.index_of(l.project.as_deref()?)?
    };
    let m = w.member(j)?;
    m.graph.by_id.get(&l.target).map(|&i| ItemRef {
        project: j,
        item: i,
    })
}

/// What `tyr check --fix` changes in one link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkFix {
    /// The item the link is written in: its place in the project, its place among the items
    /// of its file, and its id, which another item may have too.
    pub host: usize,
    pub at: usize,
    pub item: String,
    /// The link's index among that item's `<tyr-link>` tags as written.
    pub nth: usize,
    /// The target as read.
    pub was: String,
    /// The id to write as `target`, and the project to write as `project` when the link
    /// has none, for a link written by key.
    pub target: Option<(String, Option<String>)>,
    /// The text to write between the tags, with `link_text: true`.
    pub text: Option<String>,
}

/// Whether the id of `r` may be written for it ([`crate::graph::Graph::sound_id`]).
pub(crate) fn sound(w: &World, r: ItemRef) -> bool {
    w.member(r.project)
        .is_some_and(|m| m.graph.sound_id(&m.project.items, r.item))
}

/// Why the id of `r` is not written for it ([`sound`]), and what to do first; `None` where it
/// is, or where it has none yet.
pub(crate) fn unsettled(w: &World, r: ItemRef) -> Option<String> {
    let m = w.member(r.project)?;
    let (items, it) = (&m.project.items, w.item(r));
    if it.id.is_empty() || m.graph.sound_id(items, r.item) {
        return None;
    }
    let name = crate::graph::key_or_short(m.project, it);
    let project = match (r.project, w.ids[r.project]) {
        (0, _) | (_, None) => String::new(),
        (_, Some(id)) => format!(" in project '{id}'"),
    };
    Some(match m.graph.other_with_id(r.item).map(|o| &items[o]) {
        Some(x) => {
            let other = crate::graph::key_or_short(m.project, x);
            let at = x.location();
            // A copy whose key was left as it is, too.
            let other = if other == name {
                format!("another item ({at})")
            } else {
                format!("{other} ({at})")
            };
            format!("{name} shares its id with {other}{project}: {SETTLE_FIRST}")
        }
        None => format!(
            "the id of {name} ({}){project} is '{}', which is no UUID: {GIVE_ID_FIRST}",
            it.location(),
            it.id
        ),
    })
}

/// Whether the model allows link `l` of item `it` to item `r` (true when it does not know
/// the link type or one of the item types: that is reported on its own).
pub(crate) fn allowed(w: &World, it: &crate::scan::Item, l: &Link, r: ItemRef) -> bool {
    let model = &w.own().project.model;
    let to = w.type_name(r, 0);
    let known = model.item_type(&it.item_type).is_some()
        && (r.project != 0 || model.item_type(&to).is_some());
    !known
        || !model.has_link(&l.link_type)
        || model.link_rule(&l.link_type, &it.item_type, &to).is_some()
}

/// The links of the opened project to fix, by file: those written by key, and with
/// `link_text: true` those whose text is not their target's key. A link whose target has no
/// id that stands for it ([`sound`]) is left whole: the key it names says what is meant.
pub fn fixes(w: &World) -> BTreeMap<String, Vec<LinkFix>> {
    let p = w.own().project;
    let mut out: BTreeMap<String, Vec<LinkFix>> = BTreeMap::new();
    let mut places: std::collections::HashMap<&str, usize> = Default::default();
    for (host, it) in p.items.iter().enumerate() {
        let place = places.entry(it.file.as_str()).or_default();
        let at = *place;
        *place += 1;
        if it.id.is_empty() {
            continue;
        }
        for l in &it.links {
            let (found, target) = match by_id(w, 0, l) {
                Some(r) => (Some(r), None),
                None => match by_key(w, 0, l) {
                    // A link the model does not allow is left as written: `check` reports
                    // it as `link-not-allowed`.
                    Some(r) if !allowed(w, it, l, r) => (None, None),
                    Some(r) => {
                        let id = w.item(r).id.clone();
                        let project = (r.project != 0 && l.project.is_none())
                            .then(|| w.ids[r.project].map(str::to_string))
                            .flatten();
                        (Some(r), Some((id, project)))
                    }
                    None => (None, None),
                },
            };
            if found.is_some_and(|r| !sound(w, r)) {
                continue;
            }
            // `check` says to get the version named first: what stands there may be right. An
            // id is the same in every version.
            let waits = found.is_some_and(|r| w.other_version(r.project));
            let target = target.filter(|_| !waits || uuid::Uuid::parse_str(&l.target).is_ok());
            let text = match found {
                Some(r) if p.model.link_text && !waits => {
                    Some(text_for(w, r)).filter(|t| l.text.as_deref() != Some(t.as_str()))
                }
                _ => None,
            };
            if target.is_some() || text.is_some() {
                out.entry(it.file.clone()).or_default().push(LinkFix {
                    host,
                    at,
                    item: it.id.clone(),
                    nth: l.nth,
                    was: l.target.clone(),
                    target,
                    text,
                });
            }
        }
    }
    out
}
