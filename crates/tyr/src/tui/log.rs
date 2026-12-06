//! The Log perspective: the commits that changed the focused item, or the items of the
//! project, with the selected commit and what it changed beside them.
//!
//! The history comes from `tyr_core::api::history`, as for `tyr log`, and the comparison
//! from `tyr_core::api::diff`, as for `tyr diff`; nothing here knows which version
//! control system is used.

use tyr_core::api::Workspace;
use tyr_core::api::history::{self, ChangedItem, LogArgs};
use tyr_core::vcs::Commit;

use super::diff::{DiffView, Versions};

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
    /// `None` for the uncommitted changes.
    pub commit: Option<Commit>,
    /// The items the commit changed (project log only).
    pub changed: Vec<ChangedItem>,
    /// Whether it changed the model (project log only).
    pub model: bool,
    /// The external project whose repository holds the commit, when not this project's.
    pub project: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LogView {
    pub subject: Subject,
    /// The id of the item the view was opened on, to switch back to it.
    pub item: Option<String>,
    /// What the log is of, for the pane title.
    pub heading: String,
    pub rows: Vec<Row>,
    /// The selected row: the newer version compared, or the commit shown.
    pub selected: usize,
    /// How many commits to read.
    pub limit: usize,
    /// Whether there may be older commits than those read.
    pub more: bool,
    /// The history is still to be read (see `App::load`).
    pub loading: bool,
    /// A row marked as the other version to compare with the selected one.
    pub mark: Option<usize>,
    /// A version to compare with that is not one of the rows (Impact's base, or
    /// `tyr diff --base`): it acts as the mark.
    pub pinned: Option<String>,
}

impl LogView {
    pub fn new(subject: Subject, item: Option<String>) -> LogView {
        LogView {
            subject,
            item,
            heading: String::new(),
            rows: Vec::new(),
            selected: 0,
            limit: PAGE,
            more: false,
            loading: true,
            mark: None,
            pinned: None,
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
        if r.uncommitted == Some(true)
            || !r.working_tree.is_empty()
            || !r.working_tree_model.is_empty()
        {
            self.rows.push(Row {
                commit: None,
                changed: r.working_tree,
                model: !r.working_tree_model.is_empty(),
                project: None,
            });
        }
        self.rows.extend(r.commits.into_iter().map(|c| Row {
            commit: Some(c.commit),
            changed: c.changed,
            model: !c.model.is_empty(),
            project: c.project,
        }));
        let last = self.rows.len().saturating_sub(1);
        self.selected = self.selected.min(last);
        self.mark = self.mark.map(|m| m.min(last));
        self.loading = false;
        Ok(())
    }

    /// The revision of a row: its commit, or `None` for the working tree.
    pub fn rev(&self, row: usize) -> Option<String> {
        self.rows.get(row)?.commit.as_ref().map(|c| c.id.clone())
    }

    /// The row of revision `rev` (a commit id or a prefix of one; `None`: the working
    /// tree), if it is one of those read.
    pub fn row_of(&self, rev: Option<&str>) -> Option<usize> {
        self.rows.iter().position(|r| match (&r.commit, rev) {
            (None, None) => true,
            (Some(c), Some(id)) => c.id.starts_with(id) || id.starts_with(&c.id),
            _ => false,
        })
    }

    /// The two versions compared: with a mark, from the older of the two rows to the
    /// newer; else what the selected commit changed, or the uncommitted changes. `None`
    /// before the history is read.
    pub fn versions(&self) -> Option<Versions> {
        let row = self.rows.get(self.selected)?;
        if let Some(m) = self.mark.filter(|&m| m != self.selected) {
            // Rows are newest first.
            let (newer, older) = (m.min(self.selected), m.max(self.selected));
            return Some(Versions::Range {
                base: self.rev(older)?,
                head: self.rev(newer),
            });
        }
        if let Some(base) = &self.pinned {
            return Some(Versions::Range {
                base: base.clone(),
                head: self.rev(self.selected),
            });
        }
        Some(match &row.commit {
            Some(c) => Versions::Commit(c.id.clone()),
            None => Versions::WorkingTree,
        })
    }

    /// Mark the selected row, or remove the mark when it is on it. True when marked.
    pub fn toggle_mark(&mut self) -> bool {
        self.pinned = None;
        if self.mark == Some(self.selected) {
            self.mark = None;
            false
        } else {
            self.mark = Some(self.selected);
            true
        }
    }

    /// Move the mark by `by` rows; without one, mark the row `by` from the selected one.
    pub fn move_mark(&mut self, by: isize) {
        let last = self.rows.len().saturating_sub(1);
        let from = self.mark.unwrap_or(self.selected);
        self.mark = Some(from.saturating_add_signed(by).min(last));
        self.pinned = None;
    }

    /// Remove the mark, or the pinned version. False when there was neither.
    pub fn clear_mark(&mut self) -> bool {
        let had = self.mark.is_some() || self.pinned.is_some();
        self.mark = None;
        self.pinned = None;
        had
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
        let last = self.rows.len().saturating_sub(1);
        if by > 0 && self.selected == last && self.more {
            self.limit += PAGE;
            self.loading = true;
            self.selected += 1;
            return true;
        }
        self.selected = self.selected.saturating_add_signed(by).min(last);
        false
    }
}

/// Which pane of the Log perspective the keys act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The commits, on the left.
    Log,
    /// The selected commit and the items it changed, top right.
    Commit,
    /// What changed, below the commit.
    Diff,
}

/// The state of the Log perspective: the log, and the diff of the versions chosen in it.
#[derive(Debug, Clone)]
pub struct History {
    pub log: LogView,
    pub diff: DiffView,
    pub pane: Pane,
    /// The selected row of the commit pane's items.
    pub item_sel: usize,
    /// The versions of `diff` are to be matched to rows once the log is read: put the
    /// selection (and the mark) on them. Without this, they come from the selection.
    pub match_rows: bool,
    /// With no uncommitted change, show the newest commit and say so (`d`).
    pub explain: bool,
    /// Why the last comparison failed.
    pub error: Option<String>,
    /// The mark (or pinned version) was set when the Log opened, by what opened it (the
    /// Impact's base, `tyr diff --base`), not by the user: esc leaves instead of
    /// removing it.
    pub mark_given: bool,
}

impl History {
    /// The log of `subject` with `diff` beside it, comparing what the selected row
    /// changed; set `match_rows` to compare the versions `diff` has instead.
    pub fn new(subject: Subject, item: Option<String>, diff: DiffView) -> Self {
        History {
            log: LogView::new(subject, item),
            diff,
            pane: Pane::Log,
            item_sel: 0,
            match_rows: false,
            explain: false,
            error: None,
            mark_given: false,
        }
    }

    /// Whether esc removes a mark: one the user set.
    pub fn esc_clears(&self) -> bool {
        !self.mark_given && (self.log.mark.is_some() || self.log.pinned.is_some())
    }

    /// Whether something is still to be read.
    pub fn pending(&self) -> bool {
        self.log.loading || self.diff.loading
    }

    /// After the log is read the first time: select the rows of the versions given, or
    /// the newest row.
    pub fn settle(&mut self) {
        if self.match_rows {
            self.match_rows = false;
            let at = |l: &LogView, rev: Option<&str>| l.row_of(rev);
            match &self.diff.versions {
                Versions::WorkingTree => {
                    if self.log.row_of(None).is_none() && self.explain {
                        self.explain_clean();
                        return;
                    }
                }
                Versions::Commit(c) => {
                    if let Some(r) = at(&self.log, Some(c)) {
                        self.log.selected = r;
                    }
                }
                Versions::Range { base, head } => {
                    if let Some(r) = at(&self.log, head.as_deref()) {
                        self.log.selected = r;
                    }
                    match at(&self.log, Some(base)) {
                        Some(r) => self.log.mark = Some(r),
                        None => self.log.pinned = Some(base.clone()),
                    }
                    self.mark_given = true;
                }
            }
            // The versions stay as given, also when a row is not in the log.
            return;
        }
        self.log.selected = 0;
        if self.explain && self.log.row_of(None).is_none() {
            self.explain_clean();
            return;
        }
        self.follow();
    }

    /// No uncommitted change: the newest commit, with a note.
    fn explain_clean(&mut self) {
        self.log.selected = 0;
        self.follow();
        if matches!(self.diff.versions, Versions::Commit(_)) {
            self.diff.note = match self.log.subject {
                Subject::Item(_) => {
                    "no uncommitted changes: this is the last commit that changed it"
                }
                Subject::Project => "no uncommitted changes: this is the last commit",
            }
            .into();
        }
    }

    /// Compare what the log's selection now says, when that differs from what is shown.
    pub fn follow(&mut self) {
        let Some(v) = self.log.versions() else {
            return;
        };
        // A commit of an external project's own repository is compared there.
        let project = match &v {
            Versions::Commit(_) => self
                .log
                .rows
                .get(self.log.selected)
                .and_then(|r| r.project.clone()),
            _ => None,
        };
        if v != self.diff.versions || project != self.diff.project || self.diff.result.is_none() {
            self.diff.versions = v;
            self.diff.project = project;
            self.diff.result = None;
            self.diff.loading = true;
            self.diff.note.clear();
            self.diff.scroll = 0;
            self.item_sel = 0;
            self.error = None;
        }
    }
}
