//! The Impact perspective: the items a change added, modified or removed since a base
//! version, and the items affected downstream of them, from `api::history::impact`.
//! It exists only when the model names a version control system.

use std::collections::HashSet;

use tyr_core::api::ItemSummary;
use tyr_core::api::Workspace;
use tyr_core::api::from_text::Prose;
use tyr_core::api::history::{self, Change, ImpactArgs};

/// A row of the Impact pane.
#[derive(Debug, Clone)]
pub enum Row {
    Group {
        label: String,
        count: usize,
    },
    Item {
        item: ItemSummary,
        /// The item in the project now; none for a removed one.
        local: Option<usize>,
        /// Why it is listed, for an affected item: `via SW-1 (refines)`.
        note: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct Impact {
    /// The version compared with; `None` for the last commit.
    pub base: Option<String>,
    pub rows: Vec<Row>,
    /// Ids of the items added or modified, for the mark beside them.
    pub changed: HashSet<String>,
    /// What the comparison leaves out, and why: an external project not available, or in
    /// another repository.
    pub notes: Vec<String>,
    /// Why there is nothing to show, when the comparison failed.
    pub error: Option<String>,
    pub selected: usize,
}

impl Impact {
    /// Compare the working tree with `base` (the last commit when `None`), within `paths`.
    pub fn compute(ws: &Workspace, base: Option<String>, paths: &[String]) -> Impact {
        let mut r = Impact {
            base: base.clone(),
            ..Impact::default()
        };
        let args = ImpactArgs {
            base,
            head: None,
            paths: paths.to_vec(),
        };
        let res = match history::impact(ws, &args) {
            Ok(res) => res,
            Err(e) => {
                // Without a base given, the last commit is missing: there is none yet.
                r.error = Some(match (e.kind, &r.base) {
                    (tyr_core::ErrorKind::NotFound, None) => {
                        "no commits yet: nothing to compare with".into()
                    }
                    _ => e.message,
                });
                return r;
            }
        };
        r.notes = res.notes;
        let local = |id: &str| ws.graph().by_id.get(id).copied();
        for (change, label) in [
            (Change::Added, "Added"),
            (Change::Modified, "Modified"),
            (Change::Removed, "Removed"),
            (Change::Reviewed, "Reviewed"),
        ] {
            let items: Vec<_> = res.changed.iter().filter(|c| c.change == change).collect();
            if items.is_empty() {
                continue;
            }
            r.rows.push(Row::Group {
                label: label.into(),
                count: items.len(),
            });
            for c in items {
                // Reviewed items did not change: not marked so in the lists.
                if change != Change::Removed && change != Change::Reviewed {
                    r.changed.insert(c.item.id.clone());
                }
                r.rows.push(Row::Item {
                    local: local(&c.item.id).filter(|_| change != Change::Removed),
                    item: c.item.clone(),
                    // Made from the text, or turned back into it.
                    note: (c.prose.as_ref())
                        .map(|_| Prose::row(change == Change::Added))
                        .unwrap_or_default(),
                });
            }
        }
        if !res.affected.is_empty() {
            r.rows.push(Row::Group {
                label: "Affected downstream".into(),
                count: res.affected.len(),
            });
            for a in res.affected {
                r.rows.push(Row::Item {
                    local: local(&a.item.id),
                    note: format!("via {} ({})", a.via, a.link),
                    item: a.item,
                });
            }
        }
        r.selected = r.first_item().unwrap_or(0);
        r
    }

    /// Select the first row of the item `id`; false when no row is about it.
    pub fn select(&mut self, id: &str) -> bool {
        let at =
            (self.rows.iter()).position(|r| matches!(r, Row::Item { item, .. } if item.id == id));
        if let Some(k) = at {
            self.selected = k;
        }
        at.is_some()
    }

    fn first_item(&self) -> Option<usize> {
        self.rows.iter().position(|r| matches!(r, Row::Item { .. }))
    }

    /// The number of items added, modified or removed.
    pub fn changes(&self) -> usize {
        let mut n = 0;
        let mut counting = false;
        for r in &self.rows {
            match r {
                Row::Group { label, .. } => counting = !label.starts_with("Affected"),
                Row::Item { .. } if counting => n += 1,
                Row::Item { .. } => {}
            }
        }
        n
    }

    /// Move the selection by `by` rows, passing over headings.
    pub fn step(&mut self, by: isize) {
        let n = self.rows.len();
        if n == 0 {
            return;
        }
        let mut k = self.selected;
        let mut left = by.unsigned_abs();
        while left > 0 {
            let next = if by > 0 {
                (k + 1..n).find(|&i| matches!(self.rows[i], Row::Item { .. }))
            } else {
                (0..k)
                    .rev()
                    .find(|&i| matches!(self.rows[i], Row::Item { .. }))
            };
            match next {
                Some(i) => k = i,
                None => break,
            }
            left -= 1;
        }
        self.selected = k;
    }

    /// The selected item: its summary and its index in the project, if it is there.
    pub fn current(&self) -> Option<(&ItemSummary, Option<usize>)> {
        match self.rows.get(self.selected)? {
            Row::Item { item, local, .. } => Some((item, *local)),
            Row::Group { .. } => None,
        }
    }
}
