//! What names an item by a key that changes (its id, and so its links, stay): what is
//! rewritten with it ([`super::keys`]), where it stays, as plain words or in a query, and
//! what other projects hold, which are only listed.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;

use super::keys::{Changed, Outcome, Place};
use crate::api::Workspace;
use crate::graph::ItemRef;

/// How many places are listed.
const PLACES: usize = 20;

/// Where a key that changes is named. Links and references name the id, and stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct KeyNames {
    /// How many references, lists, tables and link texts are rewritten with the new key.
    pub shown: usize,
    /// The files they are in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The places tyr leaves as they are, at most 20: those of `kind` `target` first, then
    /// `dropped`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<KeyPlace>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "super::is_zero")]
    pub more: usize,
    /// The listed projects that show the old key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<KeyProject>,
}

/// A place that has the old key and keeps it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, schemars::JsonSchema)]
pub struct KeyPlace {
    pub file: String,
    pub line: usize,
    /// The old key.
    pub key: String,
    /// `text` (plain words), `query` (a `<tyr-query>`), `dropped` (a `<tyr-query>` whose
    /// list loses the item, since it names the old key), `model`, `stale` (a reference, list
    /// or table out of date before: `tyr check --fix`), or `target` (a link written by key
    /// that the model does not allow, which then leads nowhere).
    pub kind: String,
}

/// What another project shows of the old key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct KeyProject {
    pub project: String,
    /// How many of its references, lists, tables and link texts.
    pub shown: usize,
    /// What writes the new key there.
    pub command: String,
}

/// The words of `text` a key can be, as [`crate::edit::plain_keys`] reads them.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
        .map(|w| w.trim_end_matches('-'))
        .filter(|w| !w.is_empty())
}

/// The old keys, each with its item.
type Keys<'a> = HashMap<&'a str, usize>;

/// The first of `keys` in `text`.
fn held<'k>(keys: &Keys<'k>, text: &str) -> Option<&'k str> {
    (words(text).find_map(|w| keys.get_key_value(w).map(|(k, _)| *k))).or_else(|| {
        // One of several words, such as `1.2`.
        let one = |k: &str| words(k).next() == Some(k);
        (keys.keys().copied()).find(|k| !k.is_empty() && !one(k) && stands_in(k, text))
    })
}

/// Whether `key` stands in `text` on its own, not inside a longer word or number.
fn stands_in(key: &str, text: &str) -> bool {
    let word = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(key).any(|(at, _)| {
        !word(text[..at].chars().next_back()) && !word(text[at + key.len()..].chars().next())
    })
}

/// Counts the places of one kind, file by file: the number of each in its file.
pub(super) fn counter<'f>() -> impl FnMut(&'f str) -> usize {
    let mut next: HashMap<&str, usize> = HashMap::new();
    move |file| {
        let n = next.entry(file).or_default();
        *n += 1;
        *n - 1
    }
}

/// What of project `k` shows one of `keys`, each with its line and the key: references to
/// the items, queries' rows and tables that hold a key, and with `link_text: true` the links.
fn shown<'k>(ws: &Workspace, k: usize, keys: &Keys<'k>) -> Vec<(Place, usize, &'k str)> {
    let w = ws.snapshot().world();
    let Some(p) = w.member(k).map(|m| m.project) else {
        return Vec::new();
    };
    let ours: BTreeSet<usize> = keys.values().copied().collect();
    let is = |r: ItemRef| r.is_local() && ours.contains(&r.item);
    let mut out = Vec::new();
    let mut tables: HashMap<usize, &str> = HashMap::new();
    let mut nth = counter();
    for r in &p.refs {
        let n = nth(&r.file);
        // A table's rows are written together, below.
        if crate::refs::in_table(p, r) {
            continue;
        }
        let found = crate::refs::target_in(&w, k, &r.target, r.project.as_deref());
        if matches!(found, crate::refs::Target::Found { item, .. } if is(item))
            && let Some(key) = (r.content.as_deref()).and_then(|c| held(keys, c))
        {
            out.push((Place::Ref(r.file.clone(), n), r.line, key));
        }
    }
    let mut nth = counter();
    // A key alone is no proof in rows: another project may have the same.
    for q in &p.queries {
        let n = nth(&q.file);
        let rows = q.content.iter().flatten();
        let Some(key) = rows.filter(|_| q.valid).find_map(|l| held(keys, l)) else {
            continue;
        };
        if crate::refs::rows_of(&w, k, q).is_ok_and(|r| r.into_iter().any(is)) {
            if p.lists[q.list].columns.is_none() {
                out.push((Place::Query(q.file.clone(), n), q.line, key));
            } else {
                tables.insert(q.list, key);
            }
        }
    }
    let mut nth = counter();
    for (li, l) in p.lists.iter().enumerate() {
        let n = nth(&l.file);
        if l.columns.is_none() {
            continue;
        }
        let key = tables.get(&li).copied().or_else(|| {
            let key = l.content.iter().find_map(|c| held(keys, c))?;
            (crate::refs::table_rows(&w, k, li).iter())
                .any(|r| matches!(r, crate::refs::Row::Item(t) if is(*t)))
                .then_some(key)
        });
        if let Some(key) = key {
            out.push((Place::Table(l.file.clone(), n), l.line, key));
        }
    }
    if p.model.link_text {
        for it in &p.items {
            for l in &it.links {
                if crate::linktext::by_id(&w, k, l).is_some_and(is)
                    && let Some(key) = (l.text.as_deref()).and_then(|t| held(keys, t))
                {
                    let place = Place::Link(it.file.clone(), it.id.clone(), l.nth);
                    out.push((place, l.line, key));
                }
            }
        }
    }
    out
}

/// Where keys about to change are named, read before the write.
pub(super) struct Named {
    /// Each place, with what a rewrite calls it when it can be one.
    places: Vec<(Option<Place>, KeyPlace)>,
    /// The queries that name one, each with its place among those of its file.
    queries: Vec<(Place, KeyPlace)>,
    projects: Vec<KeyProject>,
}

impl Named {
    /// What became of the places, given what the write did.
    pub fn after(self, outcome: &Outcome) -> KeyNames {
        let rewritten = &outcome.done;
        let files: BTreeSet<&str> = rewritten.iter().map(Place::file).collect();
        // Text that only happens to hold the word, such as a title in a row, is current.
        let kept = |p: &Option<Place>, at: &KeyPlace| {
            p.as_ref().is_none_or(|p| {
                !rewritten.contains(p) && (at.kind != "stale" || outcome.stale.contains(p))
            })
        };
        let queries = self.queries.into_iter().map(|(p, mut at)| {
            if outcome.dropped.contains(&p) {
                at.kind = "dropped".into();
            }
            at
        });
        let places: BTreeSet<KeyPlace> = (self.places.into_iter())
            .filter(|(p, at)| kept(p, at))
            .map(|(_, at)| at)
            .chain(queries)
            .collect();
        let more = places.len().saturating_sub(PLACES);
        // What would lead nowhere first, then what is lost: never among those left out for
        // the others.
        let mut places: Vec<KeyPlace> = places.into_iter().collect();
        places.sort_by_key(|p| match p.kind.as_str() {
            "target" => 0,
            "dropped" => 1,
            _ => 2,
        });
        KeyNames {
            shown: rewritten.len(),
            files: files.into_iter().map(str::to_string).collect(),
            places: places.into_iter().take(PLACES).collect(),
            more,
            projects: self.projects,
        }
    }
}

/// Where the old keys of `changed` are named.
pub(super) fn of(ws: &Workspace, changed: &[Changed]) -> Named {
    let project = ws.project();
    let keys: Keys = (changed.iter())
        .filter_map(|c| Some((c.old.as_deref()?.trim(), c.item)))
        .collect();
    let mut out = Named {
        places: Vec::new(),
        queries: Vec::new(),
        projects: Vec::new(),
    };
    // They had none: nothing names the items but their ids.
    if keys.is_empty() {
        return out;
    }

    let mut place = |at: Option<Place>, file: &str, line: usize, key: &str, kind: &str| {
        let place = KeyPlace {
            file: file.to_string(),
            line,
            key: key.to_string(),
            kind: kind.to_string(),
        };
        out.places.push((at, place));
    };
    for (at, line, key) in shown(ws, 0, &keys) {
        let file = at.file().to_string();
        place(Some(at), &file, line, key, "stale");
    }
    // No item is left out: a key in its own item's text is a word like any other.
    let plain: HashMap<&str, &str> = keys.keys().map(|k| (*k, "")).collect();
    for file in project.documents() {
        let path = project.model.root.join(file);
        let found = match project.parses.get(file).and_then(|p| p.text()) {
            Some(text) => crate::edit::plain_keys_of(&project.model, &path, text, &plain),
            None => crate::edit::plain_keys(&project.model, &path, &plain),
        };
        // A file that cannot be read now is reported by the scan.
        for p in found.unwrap_or_default() {
            place(None, file, p.line, &p.key, "text");
        }
    }
    let w = ws.snapshot().world();
    let ours = |r: ItemRef| r.is_local() && keys.values().any(|&i| i == r.item);
    let mut nth = counter();
    for r in &project.refs {
        let at = Place::Ref(r.file.clone(), nth(&r.file));
        if let crate::refs::Target::Found { item, by_key: true } = crate::refs::target(&w, r)
            && ours(item)
            && let Some(k) = held(&keys, &r.target)
        {
            place(Some(at), &r.file, r.line, k, "target");
        }
    }
    for it in &project.items {
        for l in &it.links {
            if let Some(k) = held(&keys, &l.target)
                && crate::linktext::by_id(&w, 0, l).is_none()
                && crate::linktext::by_key(&w, 0, l).is_some_and(ours)
            {
                let at = Place::Link(it.file.clone(), it.id.clone(), l.nth);
                place(Some(at), &it.file, l.line, k, "target");
            }
        }
    }
    let mut nth = counter();
    for q in &project.queries {
        let at = Place::Query(q.file.clone(), nth(&q.file));
        if let Some(k) = held(&keys, &q.spec.q) {
            let place = KeyPlace {
                file: q.file.clone(),
                line: q.line,
                key: k.to_string(),
                kind: "query".into(),
            };
            out.queries.push((at, place));
        }
    }
    let model = &project.model;
    if let Ok(Some(text)) = crate::scan::read_text(&model.model_path) {
        for (n, line) in text.lines().enumerate() {
            if let Some(k) = held(&keys, line) {
                let file = model.rel_path(&model.model_path);
                place(None, &file, n + 1, k, "model");
            }
        }
    }
    for &k in &crate::users::Listed::new(&w).loaded {
        let n = shown(ws, k, &keys).len();
        if let (true, Some(id)) = (n > 0, w.ids[k]) {
            out.projects.push(KeyProject {
                project: id.to_string(),
                shown: n,
                command: format!("tyr --project {id} check --fix"),
            });
        }
    }
    out
}
