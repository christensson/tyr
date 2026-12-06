//! `tyr move`: put items elsewhere, in the same file or another, keeping what they are.
//!
//! An item keeps its id, fields, links and text, so that links to it and its review
//! fingerprints stay as they were (ADR 0019). Between Markdown files its bytes move as
//! they are; into or out of a source file it is written again in the destination's style.
//! Several items keep the order they are given in. All or nothing: when one move fails, or
//! an item would read differently where it lands, every file is put back.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::edit::MoveTo;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct MoveArgs {
    /// The items to move: each an id, unique id prefix, or value of a unique field. One
    /// string or a list; several keep this order where they land.
    #[serde(alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// Put them just before this item (in a Markdown file).
    #[serde(default)]
    pub before: Option<String>,
    /// Put them just after this item.
    #[serde(default)]
    pub after: Option<String>,
    /// The file to move them to, created if missing: at its end, or with `before` or
    /// `after` naming an item in it.
    #[serde(default)]
    pub to: Option<String>,
    /// The items' hashes as last read (`show`, `list` with `full`), one per item in
    /// order: the write is refused with a conflict if any changed since (ADR 0022).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expected: Vec<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct MoveResult {
    /// The items where they are now, in the order given.
    pub moved: Vec<ItemSummary>,
    /// Files that held nothing else and were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
    /// What the move changed in the check, as `create` gives it: such as references to
    /// the items now out of date (`check --fix` rewrites them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

pub fn run(ws: &mut Workspace, args: &MoveArgs) -> Result<MoveResult> {
    ws.require_write("move items")?;
    if args.items.is_empty() {
        bail!(InvalidInput, "name the items to move");
    }
    let anchor = match (&args.before, &args.after) {
        (Some(_), Some(_)) => bail!(InvalidInput, "give `before` or `after`, not both"),
        (Some(r), None) | (None, Some(r)) => Some(ws.resolve_own(r, "move next to")?),
        (None, None) => None,
    };
    if !args.expected.is_empty() && args.expected.len() != args.items.len() {
        bail!(
            InvalidInput,
            "expected has {} hashes for {} items: give one per item, in order",
            args.expected.len(),
            args.items.len()
        );
    }
    let mut set: Vec<usize> = Vec::new();
    for (n, r) in args.items.iter().enumerate() {
        let i = ws.resolve_own(r, "move")?;
        ws.check_expected(i, args.expected.get(n).map(String::as_str))?;
        if ws.item(i).id.is_empty() {
            bail!(
                InvalidInput,
                "{r} has no id; assign ids first (`tyr check --fix`)"
            );
        }
        if Some(i) == anchor {
            bail!(InvalidInput, "{r} cannot be moved next to itself");
        }
        if !set.contains(&i) {
            set.push(i);
        }
    }
    let model = ws.project().model.clone();
    let (to, place_of) = match (&args.to, anchor) {
        (Some(f), a) => {
            let (path, rel) = super::document::rel_file(ws, f)?;
            if let Some(a) = a
                && ws.item(a).path != path
            {
                bail!(
                    InvalidInput,
                    "item {} is in {}, not in {rel}",
                    name(ws.summary(a)),
                    ws.item(a).file
                );
            }
            (path, a)
        }
        (None, Some(a)) => (ws.item(a).path.clone(), Some(a)),
        (None, None) => bail!(
            InvalidInput,
            "say where: `before` or `after` an item, or `to` a file"
        ),
    };
    let rel = model.rel_path(&to);
    allowed_in(&model, set.iter().map(|&i| ws.item(i)), &to)?;

    let checked = {
        let ids: Vec<&str> = set.iter().map(|&i| ws.item(i).id.as_str()).collect();
        ws.findings(&ids, false, false)?
    };
    // What each item is now, to compare where it lands.
    let before: Vec<Shape> = set.iter().map(|&i| shape(ws, i)).collect();
    let ids: Vec<String> = set.iter().map(|&i| ws.item(i).id.clone()).collect();
    let anchor_id = place_of.map(|a| ws.item(a).id.clone());
    let mut saved: Vec<(std::path::PathBuf, Option<String>)> = Vec::new();
    let mut keep = |p: &std::path::Path| -> Result<()> {
        if !saved.iter().any(|(q, _)| q == p) {
            let text = if p.exists() {
                Some(std::fs::read_to_string(p)?)
            } else {
                None
            };
            saved.push((p.to_path_buf(), text));
        }
        Ok(())
    };
    keep(&to)?;
    for &i in &set {
        keep(&ws.item(i).path.clone())?;
    }
    let restore = |ws: &mut Workspace, saved: &[(std::path::PathBuf, Option<String>)]| {
        for (p, text) in saved {
            match text {
                Some(t) => {
                    let _ = crate::edit::write_atomic(p, t);
                }
                None => {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
        let _ = ws.refresh();
    };
    // In order: after the anchor, each after the one before; before it, each before it.
    let mut prev = anchor_id.clone();
    for id in &ids {
        let from = match ws.project().items.iter().find(|it| &it.id == id) {
            Some(it) => it.path.clone(),
            None => {
                restore(ws, &saved);
                bail!(
                    Internal,
                    "item {} was lost while moving",
                    crate::scan::short_id(id)
                );
            }
        };
        let place = match (&args.before, &prev) {
            (Some(_), _) => MoveTo::Before(anchor_id.clone().expect("an anchor")),
            (None, Some(p)) => MoveTo::After(p.clone()),
            (None, None) => MoveTo::End,
        };
        if let Err(e) = crate::edit::move_item(&model, &from, id, &to, &place) {
            restore(ws, &saved);
            return Err(e);
        }
        if args.after.is_some() {
            prev = Some(id.clone());
        }
        if let Err(e) = ws.refresh() {
            restore(ws, &saved);
            return Err(e);
        }
    }
    // Each item reads where it lands as it did: text, fields, links, fingerprint.
    for (id, was) in ids.iter().zip(&before) {
        let now = ws.project().items.iter().position(|it| &it.id == id);
        if now.map(|i| shape(ws, i)).as_ref() != Some(was) {
            restore(ws, &saved);
            bail!(
                NotAllowed,
                "{} would not read the same in {rel} (its text, fields or links would change); move it by editing the files",
                was.name
            );
        }
    }
    let moved = ids
        .iter()
        .filter_map(|id| ws.project().items.iter().position(|it| &it.id == id))
        .map(|i| ws.summary(i))
        .collect();
    let files_removed = saved
        .iter()
        .filter(|(p, t)| t.is_some() && !p.exists())
        .map(|(p, _)| model.rel_path(p))
        .collect();
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let findings = super::new_findings(&checked, ws.findings(&id_refs, false, false)?);
    Ok(MoveResult {
        moved,
        files_removed,
        findings,
    })
}

/// Refused unless the model allows each item's type in the file at `to`: its file types
/// and paths, as `create` checks them.
pub fn allowed_in<'a>(
    model: &crate::model::Model,
    items: impl Iterator<Item = &'a crate::scan::Item>,
    to: &std::path::Path,
) -> Result<()> {
    let rel = model.rel_path(to);
    let ft = model
        .file_type_for(to)
        .ok_or_else(|| crate::err!(NotAllowed, "{rel} has an extension the model does not know"))?;
    for it in items {
        let def = model
            .item_type(&it.item_type)
            .ok_or_else(|| crate::err!(InvalidInput, "{} has an unknown type", it.short))?;
        if !def.allows_file_type(&ft.name) {
            bail!(
                NotAllowed,
                "{} items may not be in {} files (allowed: {})",
                def.name,
                ft.name,
                def.files.join(", ")
            );
        }
        if !def.allows_path(&rel) {
            bail!(
                NotAllowed,
                "{} items may not be in {rel} (allowed: {})",
                def.name,
                def.paths.join(", ")
            );
        }
    }
    Ok(())
}

/// What must not change when an item moves.
#[derive(Debug, PartialEq)]
struct Shape {
    name: String,
    fingerprint: String,
    fields: std::collections::BTreeMap<String, serde_json::Value>,
    links: Vec<(String, String, Option<String>, Option<String>)>,
}

fn shape(ws: &Workspace, i: usize) -> Shape {
    let it = ws.item(i);
    Shape {
        name: name(ws.summary(i)),
        fingerprint: crate::review::fingerprint(&ws.project().model, it),
        fields: it.fields.clone(),
        links: (it.links.iter())
            .map(|l| {
                (
                    l.link_type.clone(),
                    l.target.clone(),
                    l.project.clone(),
                    l.reviewed.clone(),
                )
            })
            .collect(),
    }
}

fn name(s: ItemSummary) -> String {
    s.key.unwrap_or(s.short_id)
}
