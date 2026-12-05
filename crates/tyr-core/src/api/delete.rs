//! `tyr delete`: remove an item that nothing refers to, such as a sample or a draft that
//! was never released.
//!
//! A released item is retired with `obsolete` instead, so that its key is not handed out
//! again and its history stays readable. `delete` refuses an item that any item of a loaded
//! project links to, and says which, since those links would then lead nowhere.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct DeleteArgs {
    /// Item id, unique id prefix, or value of a unique field.
    pub item: String,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DeleteResult {
    /// The item as it was.
    pub deleted: ItemSummary,
    /// The file held nothing else and was removed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub file_removed: bool,
}

pub fn run(ws: &mut Workspace, args: &DeleteArgs) -> Result<DeleteResult> {
    ws.require_write("delete items")?;
    let i = ws.resolve_own(&args.item, "delete")?;
    let it = ws.item(i).clone();
    if it.id.is_empty() {
        bail!(InvalidInput, "the item has no id; assign ids first");
    }
    let summary = ws.summary(i);
    let w = ws.snapshot().world();
    let from: Vec<String> = w
        .edges(ItemRef::local(i))
        .into_iter()
        .filter(|e| !e.outgoing && e.other != ItemRef::local(i))
        .map(|e| {
            let s = ws.summary_ref(e.other);
            s.key.unwrap_or(s.short_id)
        })
        .collect();
    if !from.is_empty() {
        bail!(
            NotAllowed,
            "{} is linked from {}: unlink those first, or retire it with obsolete",
            summary.key.as_deref().unwrap_or(&summary.short_id),
            from.join(", ")
        );
    }
    let file_removed = crate::edit::delete_item(&ws.project().model, &it.path, &it.id)?;
    ws.refresh()?;
    Ok(DeleteResult {
        deleted: summary,
        file_removed,
    })
}
