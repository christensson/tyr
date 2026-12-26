//! What names an item by a key that changes (its id, and so its links, stay): what tyr
//! writes from the key, where it stands as plain words or in a query, and what other
//! projects hold. Only counted and listed; `tyr check --fix` writes the first.

use std::collections::{BTreeSet, HashMap};

use serde::Serialize;

use super::Planned;
use crate::api::Workspace;
use crate::graph::ItemRef;

/// How many places are listed.
const PLACES: usize = 20;

/// Where a key that changes is named. Links and references name the id, and stay.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct KeyNames {
    /// How many references, lists, tables and link texts show the old key: `tyr check
    /// --fix` writes the new one.
    pub shown: usize,
    /// The files they are in.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The places tyr leaves as they are, at most 20: those of `kind` `target` first.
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
    /// `text` (plain words), `query` (a `<tyr-query>`), `model`, or `target` (a link or
    /// reference written by key, which then leads nowhere: `tyr check --fix` first).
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
    words(text).find_map(|w| keys.get_key_value(w).map(|(k, _)| *k))
}

/// What of project `k` shows one of `keys`, each by its file: references to the items,
/// queries' rows and tables that hold a key, and with `link_text: true` the links.
fn shown(ws: &Workspace, k: usize, keys: &Keys) -> Vec<String> {
    let w = ws.snapshot().world();
    let Some(p) = w.member(k).map(|m| m.project) else {
        return Vec::new();
    };
    let ours: BTreeSet<usize> = keys.values().copied().collect();
    let is = |r: ItemRef| r.is_local() && ours.contains(&r.item);
    let mut out: Vec<String> = Vec::new();
    let mut tables: BTreeSet<usize> = BTreeSet::new();
    for r in &p.refs {
        // A table's rows are written together, below.
        if crate::refs::in_table(p, r) {
            continue;
        }
        let found = crate::refs::target_in(&w, k, &r.target, r.project.as_deref());
        if matches!(found, crate::refs::Target::Found { item, .. } if is(item))
            && (r.content.as_deref()).is_some_and(|c| held(keys, c).is_some())
        {
            out.push(r.file.clone());
        }
    }
    // A key alone is no proof in rows: another project may have the same.
    for q in p.queries.iter().filter(|q| q.valid) {
        let Some(rows) = q.content.as_ref() else {
            continue;
        };
        if rows.iter().any(|l| held(keys, l).is_some())
            && crate::refs::rows_of(&w, k, q).is_ok_and(|r| r.into_iter().any(is))
        {
            if p.lists[q.list].columns.is_none() {
                out.push(q.file.clone());
            } else {
                tables.insert(q.list);
            }
        }
    }
    for (li, l) in p.lists.iter().enumerate() {
        if l.columns.is_some()
            && (tables.contains(&li)
                || l.content.iter().any(|c| held(keys, c).is_some())
                    && crate::refs::table_rows(&w, k, li)
                        .iter()
                        .any(|r| matches!(r, crate::refs::Row::Item(t) if is(*t))))
        {
            out.push(l.file.clone());
        }
    }
    if p.model.link_text {
        for it in &p.items {
            for l in &it.links {
                if crate::linktext::by_id(&w, k, l).is_some_and(is)
                    && (l.text.as_deref()).is_some_and(|t| held(keys, t).is_some())
                {
                    out.push(it.file.clone());
                }
            }
        }
    }
    out
}

/// Where the keys that `plans` change are named, `None` when no item's key changes. Read
/// before the write.
pub(super) fn of<'a>(
    ws: &Workspace,
    plans: impl Iterator<Item = (usize, &'a [Planned])>,
) -> Option<KeyNames> {
    let project = ws.project();
    let mut keys = Keys::new();
    for (i, plan) in plans {
        let it = ws.item(i);
        let key = crate::graph::item_key(project, it);
        let unique = |n: &str| {
            (project.model.item_type(&it.item_type))
                .and_then(|t| t.field(n))
                .is_some_and(|f| f.unique || n == "key")
        };
        for p in plan {
            if p.old.is_some()
                && p.old == key
                && p.value != p.old
                && unique(&p.name)
                // Written in the file, so that it lives as long as the workspace.
                && let Some(raw) = it.raw_fields.iter().find(|f| f.name == p.name)
            {
                keys.insert(raw.value.trim(), i);
            }
        }
    }
    if keys.is_empty() {
        return None;
    }
    let mut out = KeyNames::default();
    let mine = shown(ws, 0, &keys);
    out.shown = mine.len();
    out.files = mine
        .into_iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let mut places: BTreeSet<KeyPlace> = BTreeSet::new();
    let mut place = |file: &str, line: usize, key: &str, kind: &str| {
        places.insert(KeyPlace {
            file: file.to_string(),
            line,
            key: key.to_string(),
            kind: kind.to_string(),
        });
    };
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
            place(file, p.line, &p.key, "text");
        }
    }
    let w = ws.snapshot().world();
    let ours = |r: ItemRef| r.is_local() && keys.values().any(|&i| i == r.item);
    for q in &project.queries {
        if let Some(k) = held(&keys, &q.spec.q) {
            place(&q.file, q.line, k, "query");
        }
    }
    for r in &project.refs {
        if let crate::refs::Target::Found { item, by_key: true } = crate::refs::target(&w, r)
            && ours(item)
            && let Some(k) = held(&keys, &r.target)
        {
            place(&r.file, r.line, k, "target");
        }
    }
    for it in &project.items {
        for l in &it.links {
            if let Some(k) = held(&keys, &l.target)
                && crate::linktext::by_id(&w, 0, l).is_none()
                && crate::linktext::by_key(&w, 0, l).is_some_and(ours)
            {
                place(&it.file, l.line, k, "target");
            }
        }
    }
    let model = &project.model;
    if let Ok(Some(text)) = crate::scan::read_text(&model.model_path) {
        for (n, line) in text.lines().enumerate() {
            if let Some(k) = held(&keys, line) {
                place(&model.rel_path(&model.model_path), n + 1, k, "model");
            }
        }
    }
    out.more = places.len().saturating_sub(PLACES);
    // What would lead nowhere first: never among those left out for the others.
    let (broken, kept): (Vec<_>, Vec<_>) = places.into_iter().partition(|p| p.kind == "target");
    out.places = broken.into_iter().chain(kept).take(PLACES).collect();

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
    Some(out)
}
