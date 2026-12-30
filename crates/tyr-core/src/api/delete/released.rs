//! Which items a release holds, so that `delete` keeps them (ADR 0062): an item is released
//! when its id is in a tag, wherever its file was then and whatever its key. Only of a model with
//! `vcs:`, and only of items in documents: that of a test goes with its function.
//!
//! The newest tag is searched whole, by one search for all items. Only for those not in it,
//! mostly drafts, are the documents of every tag read, each text once. So the number of
//! questions to git grows neither with the items nor with the tags.

use std::collections::HashMap;

use super::super::Workspace;
use crate::Result;
use crate::vcs::{Ref, RefKind, Vcs};

/// What the tags say of some items.
#[derive(Debug, Default)]
pub(super) struct Released {
    /// The items that a tag holds, with the newest that does, as asked for.
    pub held: Vec<(usize, String)>,
    /// Of the others: why it is not known whether one was released.
    pub unknown: Option<String>,
}

/// The tags that hold `items` of the project.
pub(super) fn released(ws: &Workspace, items: &[usize]) -> Released {
    let model = &ws.project().model;
    if items.is_empty() || model.vcs.is_none() {
        return Released::default();
    }
    let _once = crate::vcs::once();
    let mut found = HashMap::new();
    let looked = crate::vcs::open(model, &model.root)
        .and_then(|vcs| look(ws, vcs.as_ref(), items, &mut found));
    let held: Vec<(usize, String)> = (items.iter())
        .filter_map(|i| Some((*i, found.remove(i)?)))
        .collect();
    let unknown = match looked {
        Ok(why) => why.filter(|_| held.len() < items.len()),
        Err(e) => Some(e.message),
    };
    Released { held, unknown }
}

/// Put the newest tag of each of `items` that has one into `found`; gives why the others may
/// be in one all the same, if so.
fn look(
    ws: &Workspace,
    vcs: &dyn Vcs,
    items: &[usize],
    found: &mut HashMap<usize, String>,
) -> Result<Option<String>> {
    let mut tags = vcs.refs()?;
    tags.retain(|r| r.kind == RefKind::Tag);
    let id = |i: usize| ws.item(i).id.as_str();
    let not_yet = |found: &HashMap<usize, String>| -> Vec<usize> {
        let left = items.iter().filter(|i| !found.contains_key(i));
        left.copied().collect()
    };
    if let Some(newest) = tags.first() {
        let ids: Vec<&str> = items.iter().map(|i| id(*i)).collect();
        for path in vcs.files_holding(&newest.commit, &ids)? {
            crate::stop::here();
            let text = vcs
                .read_from_top(&newest.commit, &path)?
                .unwrap_or_default();
            for i in not_yet(found) {
                if is_item(&text, id(i)) {
                    found.insert(i, newest.name.clone());
                }
            }
        }
    }
    let commits: Vec<&str> = tags.iter().skip(1).map(|t| t.commit.as_str()).collect();
    if !commits.is_empty() && !not_yet(found).is_empty() {
        let model = &ws.project().model;
        for (path, content) in vcs.contents_of(&commits)? {
            crate::stop::here();
            let left = not_yet(found);
            if left.is_empty() {
                break;
            }
            let ft = model.file_type_for(std::path::Path::new(&path));
            if !ft.is_some_and(|ft| ft.is_markdown()) {
                continue;
            }
            let text = vcs.read_content(&content)?.unwrap_or_default();
            for i in left.into_iter().filter(|i| is_item(&text, id(*i))) {
                if let Some(tag) = newest_with(vcs, &tags, &path, id(i))? {
                    found.insert(i, tag);
                }
            }
        }
    }
    if not_yet(found).is_empty() || !vcs.cut_off()? {
        return Ok(None);
    }
    Ok(Some(
        "this clone holds only a part of the history, so tags may be missing (`git fetch \
         --unshallow --tags` gets the rest)"
            .into(),
    ))
}

/// The newest of `tags` whose file `path` has the item `id`.
fn newest_with(vcs: &dyn Vcs, tags: &[Ref], path: &str, id: &str) -> Result<Option<String>> {
    for t in tags {
        let text = vcs.read_from_top(&t.commit, path)?;
        if text.is_some_and(|text| is_item(&text, id)) {
            return Ok(Some(t.name.clone()));
        }
    }
    Ok(None)
}

/// Whether `text` has the item `id`, not only a link or a reference to it.
fn is_item(text: &str, id: &str) -> bool {
    text.match_indices(id).any(|(at, _)| {
        let before = &text[..at];
        let Some(tag) = before.rfind("<tyr-") else {
            return false;
        };
        let (tag, attribute) = (&before[tag..], before.trim_end_matches(['"', '\'']));
        let name = (attribute.trim_end().strip_suffix('=')).map(str::trim_end);
        tag.starts_with("<tyr-item")
            && name
                .and_then(|n| n.strip_suffix("id"))
                .is_some_and(|n| n.ends_with(char::is_whitespace))
    })
}

#[cfg(test)]
mod tests;
