//! The log view: the commits that changed the focused item, or the items of the project.
//!
//! The history comes from `tyr_core::api::history`, as for `tyr log`; nothing here knows
//! which version control system is used.

use tyr_core::api::Workspace;
use tyr_core::api::history::{self, ChangedItem, LogArgs};
use tyr_core::vcs::Commit;

/// Commits read at a time.
pub const PAGE: usize = 50;

/// Whose history the view shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// The item with this id.
    Item(String),
    /// Every item of the project, within the tree's scope.
    Project,
}

#[derive(Debug, Clone)]
pub struct Row {
    /// `None` for the changes not committed yet.
    pub commit: Option<Commit>,
    /// The items the commit changed (project log only).
    pub changed: Vec<ChangedItem>,
}

#[derive(Debug, Clone)]
pub struct LogView {
    pub subject: Subject,
    /// The id of the item the view was opened on, to switch back to it.
    pub item: Option<String>,
    /// What the log is of, for the pane title.
    pub heading: String,
    pub rows: Vec<Row>,
    pub selected: usize,
    /// Whether the keys act on the selected commit's items instead of the commits.
    pub in_items: bool,
    pub item_sel: usize,
    /// How many commits to read.
    pub limit: usize,
    /// Whether there may be older commits than those read.
    pub more: bool,
    /// The history is still to be read (see `App::load`).
    pub loading: bool,
    /// A row marked as one of two versions to compare.
    pub mark: Option<usize>,
}

impl LogView {
    pub fn new(subject: Subject, item: Option<String>) -> LogView {
        LogView {
            subject,
            item,
            heading: String::new(),
            rows: Vec::new(),
            selected: 0,
            in_items: false,
            item_sel: 0,
            limit: PAGE,
            more: false,
            loading: true,
            mark: None,
        }
    }

    /// Read the history; `paths` limit the project log.
    pub fn load(&mut self, ws: &Workspace, paths: &[String]) -> tyr_core::Result<()> {
        let args = match &self.subject {
            Subject::Item(id) => LogArgs {
                item: Some(id.clone()),
                limit: Some(self.limit),
                ..LogArgs::default()
            },
            Subject::Project => LogArgs {
                paths: paths.to_vec(),
                limit: Some(self.limit),
                ..LogArgs::default()
            },
        };
        let r = history::log(ws, &args)?;
        self.heading = match &r.item {
            Some(it) => it.key.clone().unwrap_or_else(|| it.title.clone()),
            None if r.scope.is_empty() => "all items".to_string(),
            None => r.scope.join(" "),
        };
        self.more = r.commits.len() >= self.limit;
        self.rows.clear();
        if r.uncommitted == Some(true) || !r.working_tree.is_empty() {
            self.rows.push(Row {
                commit: None,
                changed: r.working_tree,
            });
        }
        self.rows.extend(r.commits.into_iter().map(|c| Row {
            commit: Some(c.commit),
            changed: c.changed,
        }));
        self.selected = self.selected.min(self.rows.len().saturating_sub(1));
        self.loading = false;
        Ok(())
    }

    /// The revision of a row: its commit, or `None` for the working tree.
    pub fn rev(&self, row: usize) -> Option<String> {
        self.rows.get(row)?.commit.as_ref().map(|c| c.id.clone())
    }

    /// Mark the selected row, or with a row marked already, give the two to compare:
    /// the older as base and the newer as head (`None`: the working tree). Marking the
    /// marked row again removes the mark.
    pub fn mark_or_pair(&mut self) -> Option<(String, Option<String>)> {
        match self.mark {
            Some(m) if m == self.selected => self.mark = None,
            Some(m) => {
                // Rows are newest first.
                let (newer, older) = (m.min(self.selected), m.max(self.selected));
                self.mark = None;
                return Some((self.rev(older)?, self.rev(newer)));
            }
            None => self.mark = Some(self.selected),
        }
        None
    }

    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.selected)
    }

    /// Start reading from the top again, for another subject.
    fn restart(&mut self, subject: Subject) {
        *self = LogView::new(subject, self.item.take());
    }

    /// Switch between the item's log and the project's. False when no item was focused.
    pub fn switch(&mut self) -> bool {
        match (&self.subject, &self.item) {
            (Subject::Item(_), _) => self.restart(Subject::Project),
            (Subject::Project, Some(id)) => self.restart(Subject::Item(id.clone())),
            (Subject::Project, None) => return false,
        }
        true
    }

    /// Move the selection by `by` rows. True when older commits must be read first.
    pub fn step(&mut self, by: isize) -> bool {
        if self.in_items {
            let n = self.current().map_or(0, |r| r.changed.len());
            self.item_sel = self
                .item_sel
                .saturating_add_signed(by)
                .min(n.saturating_sub(1));
            return false;
        }
        let last = self.rows.len().saturating_sub(1);
        if by > 0 && self.selected == last && self.more {
            self.limit += PAGE;
            self.loading = true;
            self.selected += 1;
            return true;
        }
        self.selected = self.selected.saturating_add_signed(by).min(last);
        self.item_sel = 0;
        false
    }
}
