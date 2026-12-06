//! `tyr delete`: remove items that nothing refers to, such as samples or drafts that were
//! never released.
//!
//! A released item is retired with `obsolete` instead, so that its key is not handed out
//! again and its history stays readable. `delete` refuses an item that any item of a loaded
//! project links to, unless that item is deleted in the same call, and says which, since
//! those links would then lead nowhere. Several items are deleted all or nothing, in
//! whatever order: links between them do not count.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DeleteArgs {
    /// The items to delete: each an id, unique id prefix, or value of a unique field. One
    /// string or a list.
    #[serde(alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// The items' hashes as last read (`show`, `list` with `full`), one per item in
    /// order: the write is refused with a conflict if any changed since (ADR 0022).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expected: Vec<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DeleteResult {
    /// The items as they were.
    pub deleted: Vec<ItemSummary>,
    /// Files that held nothing else and were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
}

pub fn run(ws: &mut Workspace, args: &DeleteArgs) -> Result<DeleteResult> {
    ws.require_write("delete items")?;
    if args.items.is_empty() {
        bail!(InvalidInput, "name the items to delete");
    }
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
        let i = ws.resolve_own(r, "delete")?;
        ws.check_expected(i, args.expected.get(n).map(String::as_str))?;
        if ws.item(i).id.is_empty() {
            bail!(InvalidInput, "{r} has no id; assign ids first");
        }
        if !set.contains(&i) {
            set.push(i);
        }
    }
    let w = ws.snapshot().world();
    let mut refused: Vec<String> = Vec::new();
    for &i in &set {
        let from: Vec<String> = w
            .edges(ItemRef::local(i))
            .into_iter()
            .filter(|e| !e.outgoing && e.other != ItemRef::local(i))
            .filter(|e| !(e.other.is_local() && set.contains(&e.other.item)))
            .map(|e| name(ws.summary_ref(e.other)))
            .collect();
        if !from.is_empty() {
            refused.push(format!(
                "{} is linked from {}",
                name(ws.summary(i)),
                from.join(", ")
            ));
        }
    }
    if !refused.is_empty() {
        bail!(
            NotAllowed,
            "{}: unlink those first, delete them together (`tyr delete ITEM ITEM`), or retire it (`tyr obsolete ITEM`)",
            refused.join("; ")
        );
    }
    let deleted: Vec<ItemSummary> = set.iter().map(|&i| ws.summary(i)).collect();
    let targets: Vec<(std::path::PathBuf, String, String)> = set
        .iter()
        .zip(&deleted)
        .map(|(&i, s)| {
            (
                ws.item(i).path.clone(),
                ws.item(i).id.clone(),
                s.file.clone(),
            )
        })
        .collect();
    let mut saved: Vec<(std::path::PathBuf, String)> = Vec::new();
    for (path, _, _) in &targets {
        if !saved.iter().any(|(p, _)| p == path) {
            saved.push((path.clone(), std::fs::read_to_string(path)?));
        }
    }
    let model = ws.project().model.clone();
    let mut files_removed = Vec::new();
    for (path, id, file) in &targets {
        match crate::edit::delete_item(&model, path, id) {
            Ok(true) => files_removed.push(file.clone()),
            Ok(false) => {}
            Err(e) => {
                // Put every file back, whatever fails, and report the first error.
                for (p, text) in &saved {
                    let _ = crate::edit::write_atomic(p, text);
                }
                let _ = ws.refresh();
                return Err(e);
            }
        }
    }
    ws.refresh()?;
    Ok(DeleteResult {
        deleted,
        files_removed,
    })
}

fn name(s: ItemSummary) -> String {
    s.key.unwrap_or(s.short_id)
}
