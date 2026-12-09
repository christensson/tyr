//! `tyr obsolete`: retire an item without deleting it, or bring it back.
//!
//! An obsolete item keeps its id, key, fields and links, so that history and references stay
//! valid and its key is never handed out again. Listings leave it out by default; `check`
//! still validates it, but it neither needs nor gives coverage, and links to it from active
//! items are reported (`link-to-obsolete`).

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct ObsoleteArgs {
    /// Item id, id prefix or key.
    pub item: String,
    /// Make it active again instead.
    #[serde(default)]
    pub undo: bool,
    /// The item's `hash` as last read: refused if it changed since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ObsoleteResult {
    pub item: ItemSummary,
    /// Whether the item is obsolete now.
    pub obsolete: bool,
    /// False when it already was (or was not).
    pub changed: bool,
    /// Active items that link to it, which `check` now warns about.
    pub linked_from: Vec<ItemSummary>,
    /// What the write changed in the check about the item and the items and documents
    /// around it (linked either way, or naming it in a reference), one line each as
    /// `check` prints it without the place: a `ref-to-obsolete` or a coverage gap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

pub fn run(ws: &mut Workspace, args: &ObsoleteArgs) -> Result<ObsoleteResult> {
    ws.require_write("mark items obsolete")?;
    let i = ws.resolve_own(&args.item, "change")?;
    ws.check_expected(i, args.expected.as_deref())?;
    let it = ws.item(i);
    if it.id.is_empty() {
        bail!(
            InvalidInput,
            "the item has no id; run `tyr check --fix` first"
        );
    }
    let (id, path) = (it.id.clone(), it.path.clone());
    let (mut ids, files) = ws.neighbours(i);
    ids.insert(0, id.clone());
    // Opened as another project's external: that project's links to it count too.
    let named = ws.named(&[id.as_str()]);
    let mut before = ws.findings_around(&ids, &files)?;
    before.extend(ws.home_findings(&named));
    let changed = crate::edit::set_obsolete(&ws.project().model, &path, &id, !args.undo)?;
    let mut findings = Vec::new();
    if changed {
        ws.refresh_written()?;
        let mut after = ws.findings_around(&ids, &files)?;
        after.extend(ws.home_findings(&named));
        findings = super::new_findings(&before, after);
    }
    let i = ws.resolve(&id)?;
    let linked_from = if args.undo {
        Vec::new()
    } else {
        ws.graph().incoming[i]
            .iter()
            .filter(|e| !ws.item(e.other).obsolete)
            .map(|e| ws.summary(e.other))
            .collect()
    };
    Ok(ObsoleteResult {
        item: ws.summary(i),
        obsolete: ws.item(i).obsolete,
        changed,
        linked_from,
        findings,
    })
}
