//! The gaps the project knows and accepts for now, for every front end: how many `check` left
//! out of its findings, by entry of the list, with the words for them. The list itself is
//! [`crate::known_gaps`] (ADR 0065).

use schemars::JsonSchema;
use serde::Serialize;

use super::scope::Scope;
use super::{ItemSummary, Workspace};
use crate::known_gaps::{Entry, Known};

/// How many gaps an entry of the list accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct KnownGapCount {
    /// What the items lack, as the list says it: `incoming verifies from test`,
    /// `field acceptance`.
    pub missing: String,
    /// Why that is accepted.
    pub reason: String,
    pub count: usize,
}

impl KnownGapCount {
    /// `2 without 'incoming verifies from test': The tests follow.`
    pub fn line(&self) -> String {
        format!("{} without '{}': {}", self.count, self.missing, self.reason)
    }
}

/// The gaps an entry of the list accepts, with their items.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct KnownGaps {
    pub missing: String,
    pub reason: String,
    pub count: usize,
    /// In the order of the project.
    pub items: Vec<ItemSummary>,
}

/// `known gaps, 2 items: REASON`: the heading of the items an entry accepts, in every front end.
pub fn heading(count: usize, reason: &str) -> String {
    format!(
        "known gaps, {count} item{}: {reason}",
        if count == 1 { "" } else { "s" }
    )
}

/// The known gaps in `scope`: all of them, or those of the items in its files.
pub(super) fn known<'a>(
    ws: &'a Workspace,
    scope: &'a Scope,
) -> impl Iterator<Item = (Known, &'a Entry)> {
    let snap = ws.snapshot();
    let entries = &ws.project().model.known_gaps.entries;
    (snap.checked().known.iter())
        .filter(|k| match k.item.is_local() {
            true => scope.contains(&ws.item(k.item.item).file),
            false => scope.is_all(),
        })
        .map(|&k| (k, &entries[k.entry]))
}

/// How many gaps each entry accepts in `scope`, in the order of the list; none for an entry
/// that accepts none there.
pub fn counts(ws: &Workspace, scope: &Scope) -> Vec<KnownGapCount> {
    (by_entry(ws, scope).into_iter())
        .map(|g| KnownGapCount {
            missing: g.missing,
            reason: g.reason,
            count: g.count,
        })
        .collect()
}

/// [`counts`], with the items.
pub fn by_entry(ws: &Workspace, scope: &Scope) -> Vec<KnownGaps> {
    let mut out: Vec<KnownGaps> = Vec::new();
    let mut last = None;
    for (k, e) in known(ws, scope) {
        if last != Some(k.entry) {
            last = Some(k.entry);
            out.push(KnownGaps {
                missing: e.missing.words(),
                reason: e.reason.clone(),
                count: 0,
                items: Vec::new(),
            });
        }
        let g = out.last_mut().expect("pushed");
        g.count += 1;
        g.items.push(ws.summary_ref(k.item));
    }
    out
}
