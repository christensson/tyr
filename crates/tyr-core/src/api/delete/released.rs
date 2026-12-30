//! Which items a release holds, so that `delete` keeps them (ADR 0062): an item is released
//! when its id is in a tag, wherever its file was then and whatever its key. Only of a model with
//! `vcs:`, and only of items in documents: that of a test goes with its function.
//!
//! The newest tag is searched whole, by one search for all items. Only for those not in it,
//! mostly drafts, are the files of every tag read that may be documents, each text once. So the number of
//! questions to git grows neither with the items nor with the tags.

use std::collections::HashMap;

use super::super::Workspace;
use crate::Result;
use crate::vcs::{Ref, RefKind, Vcs};

/// Files of these names hold no text.
const NO_TEXT: [&str; 14] = [
    "png", "jpg", "jpeg", "gif", "webp", "ico", "pdf", "docx", "xlsx", "pptx", "zip", "gz", "jar",
    "woff2",
];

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
    let mut unread = None;
    if let Some(newest) = tags.first() {
        // Also as it is written without its hyphens.
        let written = |i: &usize| [id(*i).to_string(), id(*i).replace('-', "")];
        let ids: Vec<String> = items.iter().flat_map(written).collect();
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        for path in vcs.files_holding(&newest.commit, &ids)? {
            crate::stop::here();
            let Some(text) = vcs.read_from_top(&newest.commit, &path)? else {
                unread = Some(format!("{path} in {} cannot be read", newest.name));
                continue;
            };
            let there = item_ids(&text);
            for i in not_yet(found) {
                if there.iter().any(|t| t == id(i)) {
                    found.insert(i, newest.name.clone());
                }
            }
        }
    }
    let commits: Vec<&str> = tags.iter().skip(1).map(|t| t.commit.as_str()).collect();
    if !commits.is_empty() && !not_yet(found).is_empty() {
        let model = &ws.project().model;
        // A file of any other name may have been a document, or be the same as one: git names
        // each content once. Only code and what is no text are left out.
        let no_document = |path: &str| {
            let path = std::path::Path::new(path);
            let ext = path.extension().and_then(|e| e.to_str());
            (model.file_type_for(path)).is_some_and(|ft| !ft.is_markdown())
                || ext.is_some_and(|e| NO_TEXT.iter().any(|n| n.eq_ignore_ascii_case(e)))
        };
        for (path, content) in vcs.contents_of(&commits)? {
            crate::stop::here();
            let left = not_yet(found);
            if left.is_empty() {
                break;
            }
            if no_document(&path) {
                continue;
            }
            let text = vcs.read_content(&content)?.unwrap_or_default();
            let there = item_ids(&text);
            for i in left
                .into_iter()
                .filter(|i| there.iter().any(|t| t == id(*i)))
            {
                // None: the file's name is not one that git can be asked for as text.
                let tag = newest_with(vcs, &tags, &path, id(i))?;
                found.insert(i, tag.unwrap_or_else(|| "an older tag".into()));
            }
        }
    }
    if not_yet(found).is_empty() || !vcs.cut_off()? {
        return Ok(unread);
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
        if text.is_some_and(|text| item_ids(&text).iter().any(|t| t == id)) {
            return Ok(Some(t.name.clone()));
        }
    }
    Ok(None)
}

/// The ids of the items in `text`, as tyr reads them; those of links and references are not.
fn item_ids(text: &str) -> Vec<String> {
    let mut ids = Vec::new();
    for (at, open) in text.match_indices("<tyr-item") {
        let mut rest = &text[at + open.len()..];
        // Its attributes, up to the end of the tag.
        while let Some(q) = rest.find(['"', '\'', '>']) {
            let Some(quote) = rest[q..].chars().next().filter(|c| *c != '>') else {
                break;
            };
            let Some((value, after)) = rest[q + 1..].split_once(quote) else {
                break;
            };
            let name = rest[..q].trim_end().strip_suffix('=').map(str::trim_end);
            let name = name.and_then(|n| n.strip_suffix("id"));
            if name.is_some_and(|n| n.ends_with(char::is_whitespace)) {
                ids.push(crate::scan::canonical_id(value));
                break;
            }
            rest = after;
        }
    }
    ids
}

#[cfg(test)]
mod tests;
