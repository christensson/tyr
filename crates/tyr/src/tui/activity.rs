//! Activity in the terminal UI: the changes since `tyr tui` started, by you, by an agent
//! (with `--mcp`) and on disk, and the items changed by others marked ● until you look at
//! them. The rules are the web UI's ([`tyr_core::api::activity`]); this module tells the
//! changes apart at each rescan.

use std::collections::HashSet;
use std::sync::Arc;

use tyr_core::api::Snapshot;
use tyr_core::api::activity::{Activity, By, Feed};
use tyr_core::api::delta::Delta;
use tyr_core::api::wire::Source;

/// The terminal UI's activity is of one project: rows carry no project's name.
const HERE: &str = "";

/// A change the MCP server reported (`tyr tui --mcp`): who made it and what it touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub source: Source,
    pub actor: String,
    /// The items it added, changed and removed, by id.
    pub ids: Vec<String>,
    pub files: Vec<String>,
}

/// The activity and what the next rescan is to put down to an agent.
#[derive(Default)]
pub struct Tracker {
    pub feed: Feed,
    /// The items and files the agent's writes touched since the last rescan.
    agent_ids: HashSet<String>,
    agent_files: HashSet<String>,
    actor: String,
    /// The project as last recorded: a write refreshes the workspace itself, so the scan
    /// before it is no base.
    base: Option<Arc<Snapshot>>,
}

impl Tracker {
    /// The server says what a change touched: an agent's is told apart at the next rescan.
    pub fn expect(&mut self, c: &Change) {
        if c.source == Source::Mcp {
            self.agent_ids.extend(c.ids.iter().cloned());
            self.agent_files.extend(c.files.iter().cloned());
            self.actor.clone_from(&c.actor);
        }
    }

    /// Start from the project as scanned first.
    pub fn start(&mut self, snapshot: &Arc<Snapshot>) {
        self.base = Some(snapshot.clone());
    }

    /// Note what changed since the last scan recorded, at `now` (seconds): made `outside`
    /// this UI (on disk, or by an agent) or by the user here. Returns what the status line
    /// says of a change made outside.
    pub fn record(&mut self, new: &Arc<Snapshot>, outside: bool, now: u64) -> Option<String> {
        let old = self.base.replace(new.clone())?;
        let (old, new) = (old.as_ref(), new.as_ref());
        let delta = Delta::between(old, new);
        let agent_ids = std::mem::take(&mut self.agent_ids);
        let agent_files = std::mem::take(&mut self.agent_files);
        self.feed.forget(&delta.removed);
        if delta == Delta::default() {
            return None;
        }
        // Changed items by their new name, removed ones by their old.
        let name = |id: &str| {
            [new, old]
                .iter()
                .find_map(|s| {
                    let &i = s.graph.by_id.get(id)?;
                    Some(tyr_core::graph::key_or_short(
                        &s.project,
                        &s.project.items[i],
                    ))
                })
                .unwrap_or_else(|| id[..8.min(id.len())].to_string())
        };
        if !outside {
            let row = Activity::from_delta(now, By::You, "", HERE, &delta, &delta.files, name);
            self.feed.record(row, HERE);
            return None;
        }
        let (agent, disk) = split(&delta, &agent_ids, &agent_files);
        let mut said = Vec::new();
        for (by, d) in [(By::Agent, agent), (By::Disk, disk)] {
            if d == Delta::default() {
                continue;
            }
            let actor = if by == By::Agent {
                self.actor.as_str()
            } else {
                ""
            };
            let row = Activity::from_delta(now, by, actor, HERE, &d, &d.files, name);
            said.push(format!(
                "{}: {}",
                by.who(),
                row.summary(|id| Some(name(id)))
            ));
            self.feed.record(row, HERE);
        }
        Some(format!("{} — A activity", said.join(" · ")))
    }

    /// Item `id` was looked at: its mark goes.
    pub fn looked_at(&mut self, id: &str) {
        self.feed.looked_at(id);
    }

    pub fn is_fresh(&self, id: &str) -> bool {
        self.feed.is_fresh(id)
    }

    /// How many items are marked ●.
    pub fn marked(&self) -> usize {
        self.feed.fresh.len()
    }
}

/// `delta` in two: what the agent touched (its items, and its files where they changed),
/// and the rest.
fn split(delta: &Delta, ids: &HashSet<String>, files: &HashSet<String>) -> (Delta, Delta) {
    let part = |v: &[String], set: &HashSet<String>| -> (Vec<String>, Vec<String>) {
        v.iter().cloned().partition(|x| set.contains(x))
    };
    let (aa, da) = part(&delta.added, ids);
    let (ac, dc) = part(&delta.changed, ids);
    let (ar, dr) = part(&delta.removed, ids);
    let (af, df) = part(&delta.files, files);
    (
        Delta {
            added: aa,
            changed: ac,
            removed: ar,
            files: af,
        },
        Delta {
            added: da,
            changed: dc,
            removed: dr,
            files: df,
        },
    )
}
