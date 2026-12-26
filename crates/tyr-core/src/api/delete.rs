//! `tyr delete`: remove items that nothing refers to, such as samples or drafts that were
//! never released.
//!
//! A released item is retired with `obsolete` instead, so that its key is not handed out
//! again and its history stays readable. `delete` refuses an item that any item of a loaded
//! project links to, unless that item is deleted in the same call, and says which, since
//! those links would then lead nowhere. It refuses as well an item that a reference, a
//! list or a table of the project names, saying where, unless `force`: those then dangle,
//! and the answer's findings say so. Several items are deleted all or nothing, in
//! whatever order: links and references between them do not count.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteArgs {
    /// The items, one or a list.
    #[serde(alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// The items' `hash`es as last read, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expected: Vec<String>,
    /// Delete though references, lists or tables name them (they then dangle); links still
    /// refuse.
    #[serde(default)]
    pub force: bool,
    /// Keep each item's text as prose; only its tags, fields and links go.
    #[serde(default)]
    pub keep_text: bool,
}

/// With `keep_text`: where an item's text now stands as the document's prose.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct KeptText {
    /// The item it was: key, else short id.
    pub item: String,
    pub file: String,
    pub line: usize,
    pub end_line: usize,
    /// The heading the text starts with, which stays (also one `create` added).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DeleteResult {
    /// The items as they were.
    pub deleted: Vec<ItemSummary>,
    /// Files that held nothing else and were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
    /// With `keep_text`: each item's text, where it stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptText>,
    /// What the write changed in the check about the items and documents around the
    /// deleted ones (linked to them, or naming them in a reference), one line each as
    /// `check` prints it without the place: a `dangling-ref` with `force`, a coverage gap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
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
        // Said before anything else: no `--force` gets such an item deleted.
        let model = &ws.project().model;
        if !model
            .file_type_for(&ws.item(i).path)
            .is_some_and(|ft| ft.is_markdown())
        {
            bail!(
                InvalidInput,
                "{r} is in a source file: items in source files are deleted by editing the comment; delete removes Markdown items"
            );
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
    let ids: Vec<&str> = set.iter().map(|&i| ws.item(i).id.as_str()).collect();
    if !args.force {
        let mut named: Vec<String> = Vec::new();
        let mut removes: Vec<String> = Vec::new();
        for &i in &set {
            let me = name(ws.summary(i));
            let mut at: Vec<String> = Vec::new();
            for r in crate::refs::referrers(&w, ItemRef::local(i)) {
                if r.item.is_some_and(|j| set.contains(&j)) {
                    continue;
                }
                let place = format!("{}:{}", r.file, r.line);
                if !at.contains(&place) {
                    at.push(place);
                }
                let from = match r.item {
                    Some(j) => name(ws.summary(j)),
                    None => r.file.clone(),
                };
                let cmd = format!("`tyr ref {from} --remove {me}`");
                if !removes.contains(&cmd) {
                    removes.push(cmd);
                }
            }
            if !at.is_empty() {
                named.push(format!("{me} is named at {}", at.join(", ")));
            }
        }
        if !named.is_empty() {
            bail!(
                NotAllowed,
                "{}: remove those references first ({}), or delete anyway, leaving them dangling (`tyr delete {} --force`)",
                named.join("; "),
                removes.join(", "),
                args.items.join(" ")
            );
        }
    }
    // The items and documents around the deleted ones, whose check the write changes.
    let mut around: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    for &i in &set {
        let (n, f) = ws.neighbours(i);
        for x in n {
            if !ids.contains(&x.as_str()) && !around.contains(&x) {
                around.push(x);
            }
        }
        for x in f {
            if !files.contains(&x) {
                files.push(x);
            }
        }
    }
    let deleted: Vec<ItemSummary> = set.iter().map(|&i| ws.summary(i)).collect();
    // Opened as another project's external: that project's links to them count too.
    let named: Vec<(String, String)> = (deleted.iter())
        .map(|s| {
            (
                s.id.clone(),
                s.key.clone().unwrap_or_else(|| s.short_id.clone()),
            )
        })
        .collect();
    let mut before = ws.findings_around(&around, &files)?;
    before.extend(ws.home_findings(&named));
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
            saved.push((path.clone(), crate::store::read_string(path)?));
        }
    }
    let model = ws.project().model.clone();
    // How each stands in its file, said before the first is gone and the lines move.
    if targets.len() > 1 {
        for (path, id, _) in &targets {
            crate::edit::check_deletable(&model, path, id, args.keep_text)?;
        }
    }
    let mut files_removed = Vec::new();
    let mut kept = Vec::new();
    // Top down in each file, so that each kept text's lines are where it ends up.
    let mut order: Vec<usize> = (0..targets.len()).collect();
    order.sort_by_key(|&k| (targets[k].2.clone(), deleted[k].line));
    for ((path, id, file), s) in order.iter().map(|&k| (&targets[k], &deleted[k])) {
        let done = if args.keep_text {
            crate::edit::unwrap_item(&model, path, id).map(|k| {
                if let Some((line, end_line, heading)) = k {
                    kept.push(KeptText {
                        item: name(s.clone()),
                        file: file.clone(),
                        line,
                        end_line,
                        heading,
                    });
                }
                false
            })
        } else {
            crate::edit::delete_item(&model, path, id)
        };
        match done {
            Ok(true) => files_removed.push(file.clone()),
            Ok(false) => {}
            Err(e) => {
                // Put every file back, whatever fails, and report the first error.
                for (p, text) in &saved {
                    let _ = crate::edit::write_atomic(p, text);
                }
                let _ = ws.refresh_written();
                return Err(e);
            }
        }
    }
    ws.refresh_written()?;
    // A document the deletion removed has nothing left to report.
    files.retain(|f| !files_removed.contains(f));
    let mut after = ws.findings_around(&around, &files)?;
    after.extend(ws.home_findings(&named));
    let findings = super::new_findings(&before, after);
    Ok(DeleteResult {
        deleted,
        files_removed,
        kept,
        findings,
    })
}

fn name(s: ItemSummary) -> String {
    s.key.unwrap_or(s.short_id)
}
