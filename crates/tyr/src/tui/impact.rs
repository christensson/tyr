//! The Impact perspective: the items a change added, modified or removed since a base
//! version, and the items affected downstream of them, from `api::history::impact`.
//! It exists only when the model names a version control system.

use std::collections::HashSet;

use tyr_core::api::ItemSummary;
use tyr_core::api::Workspace;
use tyr_core::api::from_text::Prose;
use tyr_core::api::history::{self, AffectedItem, Change, ImpactArgs};
use tyr_core::graph::ItemRef;
use tyr_core::model::DOC_TYPE;

/// A row of the Impact pane.
#[derive(Debug, Clone)]
pub enum Row {
    Group {
        label: String,
        count: usize,
        /// Of items that changed, not of those only reviewed or that a change reaches.
        changed: bool,
    },
    Item {
        item: Box<ItemSummary>,
        /// The item as it is now, here or in another project; none for a removed one, nor for
        /// a document.
        at: Option<ItemRef>,
        /// Why it is listed, for an affected item: `via SW-1 (refines)`; the values of a
        /// document's fields that changed.
        note: String,
        /// Whether its link needs a review: `suspect`, `unreviewed`, `reviewed since`.
        mark: Option<String>,
    },
    /// What the rows above leave out, in words; passed over as a heading.
    Said(String),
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
    /// When nothing changed: what shows the reach of a change not yet made.
    pub note: Option<String>,
    /// Why there is nothing to show, when the comparison failed.
    pub error: Option<String>,
    pub selected: usize,
}

#[cfg(test)]
thread_local! {
    /// Run once an Impact was computed: a test's commit made meanwhile.
    pub static AFTER_COMPUTE: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
struct AfterCompute;

#[cfg(test)]
impl Drop for AfterCompute {
    fn drop(&mut self) {
        let f = AFTER_COMPUTE.take();
        f.into_iter().for_each(|mut f| f());
    }
}

impl Impact {
    /// Compare the working tree with `base` (the last commit when `None`), within `paths`.
    pub fn compute(ws: &Workspace, base: Option<String>, paths: &[String]) -> Impact {
        let _once = tyr_core::vcs::once();
        #[cfg(test)]
        let _then = AfterCompute;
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
        r.notes = (res
            .reached_words()
            .map(|w| format!("Reaches {w}"))
            .into_iter())
        .chain(res.notes)
        .collect();
        r.note = res.note;
        let w = ws.snapshot().world();
        let at = |i: &ItemSummary| {
            let project = (i.project.as_deref()).map_or(Some(0), |p| w.index_of(p))?;
            let item = *w.member(project)?.graph.by_id.get(&i.id)?;
            Some(ItemRef { project, item })
        };
        for (change, label) in [
            (Change::Modified, "Modified"),
            (Change::Added, "Added"),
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
                changed: change != Change::Reviewed,
            });
            for c in items {
                // Reviewed items did not change: not marked so in the lists.
                if change != Change::Removed && change != Change::Reviewed {
                    r.changed.insert(c.item.id.clone());
                }
                r.rows.push(Row::Item {
                    at: at(&c.item).filter(|_| change != Change::Removed),
                    item: Box::new(c.item.clone()),
                    // What changed in it; or made from the text, or turned back into it.
                    note: match (&c.prose, change) {
                        _ if c.is_document() => c.document.words(change == Change::Modified),
                        (Some(_), _) => Prose::row(change == Change::Added),
                        (None, Change::Modified) => {
                            match history::modified_words(&c.parts, c.affects) {
                                w if w.is_empty() => w,
                                w => format!("({w})"),
                            }
                        }
                        _ => String::new(),
                    },
                    mark: c.review.clone(),
                });
            }
        }
        let also = (res.also_changed > 0)
            .then(|| history::also_changed_line(res.also_changed, res.affected.is_empty()));
        let mut reached = |label: &str, list: Vec<AffectedItem>, also: Option<String>| {
            if list.is_empty() && also.is_none() {
                return;
            }
            r.rows.push(Row::Group {
                label: label.into(),
                count: list.len(),
                changed: false,
            });
            for a in list {
                r.rows.push(Row::Item {
                    at: at(&a.item),
                    note: format!("via {} ({})", a.via, a.link),
                    mark: history::review_mark(a.review.as_deref(), a.reviewed).map(str::to_string),
                    item: Box::new(a.item),
                });
            }
            r.rows.extend(also.map(Row::Said));
        };
        reached("Affected downstream", res.affected, also);
        reached("Upstream, linked to a change", res.upstream, None);
        if !res.refers.is_empty() {
            r.rows.push(Row::Group {
                label: "Refer to a change".into(),
                count: res.refers.len(),
                changed: false,
            });
        }
        for x in res.refers {
            let to = format!("ref → {}", x.to.join(", "));
            r.rows.push(match x.item {
                Some(item) => Row::Item {
                    at: at(&item),
                    item: Box::new(item),
                    note: to,
                    mark: None,
                },
                None => Row::Said(format!("{}:{}  {to}", x.file, x.line)),
            });
        }
        r.selected = r.first_item().unwrap_or(0);
        r
    }

    /// Select the first row of the item `of`; false when no row is about it. By project
    /// too: one copied from the other has items with the same ids.
    pub fn select(&mut self, of: ItemRef) -> bool {
        let at =
            (self.rows.iter()).position(|r| matches!(r, Row::Item { at, .. } if *at == Some(of)));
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
                Row::Group { changed, .. } => counting = *changed,
                Row::Item { .. } if counting => n += 1,
                _ => {}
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

    /// The selected row's document, one whose own fields changed.
    pub fn document(&self) -> Option<&ItemSummary> {
        (self.current().map(|(item, _)| item)).filter(|i| i.item_type == DOC_TYPE)
    }

    /// The selected item: its summary, and the item itself, if it is there.
    pub fn current(&self) -> Option<(&ItemSummary, Option<ItemRef>)> {
        match self.rows.get(self.selected)? {
            Row::Item { item, at, .. } => Some((item, *at)),
            _ => None,
        }
    }
}
