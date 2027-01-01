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

/// Commits listed at a time.
pub const PAGE: usize = 50;

/// Commits of the history looked at a time: a page stops there even when it found
/// fewer than [`PAGE`], so that a long stretch without changes is crossed a step at a
/// time.
pub const DEPTH: usize = 300;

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
    /// Of a merge, what it did with the item (an item's log only): `not kept` a change of it, or
    /// `joined` what no branch had together.
    pub merged: Option<&'static str>,
    /// Whether it changed the model (project log only).
    pub model: bool,
    /// The external project whose repository holds the commit, when not this project's.
    pub project: Option<String>,
    /// The other projects the commit changed, when it changed none of this one.
    pub whose: Option<String>,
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
    /// Commits listed, and looked at, a page at most ([`PAGE`], [`DEPTH`]).
    pub page: (usize, usize),
    /// Where the history read goes on, while it does.
    pub next: Option<String>,
    /// The date of the oldest commit looked at.
    pub read_to: Option<String>,
    /// How many commits looked at are not listed: of the first page, and of the others.
    pub unlisted: (usize, usize),
    /// Only those of some paths are asked for.
    pub asked: bool,
    /// The history is still to be read (see `App::load`).
    pub loading: bool,
    /// What is to be read: the next page (`true`), else the first again.
    pub older: bool,
    /// How many commits the last page read added, `None` before one was.
    pub added: Option<usize>,
    /// A row marked as the other version to compare with the selected one.
    pub mark: Option<usize>,
    /// A version to compare with that is not one of the rows (Impact's base, or
    /// `tyr diff --base`): it acts as the mark.
    pub base: Option<String>,
}

impl LogView {
    pub fn new(subject: Subject, item: Option<String>) -> LogView {
        LogView {
            subject,
            item,
            heading: String::new(),
            rows: Vec::new(),
            selected: 0,
            page: (PAGE, DEPTH),
            next: None,
            read_to: None,
            unlisted: (0, 0),
            asked: false,
            loading: true,
            older: false,
            added: None,
            mark: None,
            base: None,
        }
    }

    /// Whether the history goes on past the rows read.
    pub fn more(&self) -> bool {
        self.next.is_some()
    }

    /// Read the history: its next page, or its first again; `paths` limit the project
    /// log. The pages read stay when the first one starts with the same commit (a rescan
    /// that changed files but not the history): only the uncommitted changes are new.
    pub fn load(&mut self, ws: &Workspace, paths: &[String]) -> tyr_core::Result<()> {
        let older = self.older && self.next.is_some();
        let args = LogArgs {
            item: match &self.subject {
                Subject::Item(id) => Some(id.clone()),
                Subject::Project => None,
            },
            paths: match &self.subject {
                Subject::Item(_) => Vec::new(),
                Subject::Project => paths.to_vec(),
            },
            limit: Some(self.page.0),
            depth: Some(history::Depth::Commits(self.page.1)),
            next: if older { self.next.clone() } else { None },
            ..LogArgs::default()
        };
        let r = history::log(ws, &args)?;
        self.loading = false;
        self.older = false;
        let rows = r.commits.into_iter().map(|c| Row {
            whose: c.whose(),
            commit: Some(c.commit),
            changed: c.changed,
            merged: c.not_kept.as_ref().map(|n| match n.keeps_all() {
                true => "joined",
                false => "not kept",
            }),
            model: !c.model.is_empty(),
            project: c.project,
        });
        if older {
            let before = self.rows.len();
            self.rows.extend(rows);
            self.added = Some(self.rows.len() - before);
            self.next = r.next;
            self.unlisted.1 += r.unlisted;
            if r.read_to.is_some() {
                self.read_to = r.read_to;
            }
            let last = self.rows.len().saturating_sub(1);
            self.selected = self.selected.min(last);
            return Ok(());
        }
        self.unlisted.0 = r.unlisted;
        self.asked = r.asked;
        self.heading = match &r.item {
            Some(it) => it.key.clone().unwrap_or_else(|| it.title.clone()),
            None if r.scope.is_empty() => "all items".to_string(),
            None => r.scope.join(" "),
        };
        let uncommitted = (r.uncommitted == Some(true)
            || !r.working_tree.is_empty()
            || !r.working_tree_model.is_empty())
        .then_some(Row {
            commit: None,
            changed: r.working_tree,
            merged: None,
            model: !r.working_tree_model.is_empty(),
            project: None,
            whose: None,
        });
        let rows: Vec<Row> = rows.collect();
        let ids = |rows: &[Row]| -> Vec<String> {
            (rows.iter())
                .filter_map(|r| r.commit.as_ref().map(|c| c.id.clone()))
                .collect()
        };
        // The rows selected and marked, by their versions, to find them again.
        let at = |i: usize| {
            self.rows
                .get(i)
                .map(|r| r.commit.as_ref().map(|c| c.id.clone()))
        };
        let (selected, mark) = (at(self.selected), self.mark.and_then(at));
        let (new, old) = (ids(&rows), ids(&self.rows));
        if self.added.is_some() && old.starts_with(&new) {
            // The same history: keep the pages; only the uncommitted changes are new.
            if self.rows.first().is_some_and(|r| r.commit.is_none()) {
                self.rows.remove(0);
            }
            if let Some(u) = uncommitted {
                self.rows.insert(0, u);
            }
        } else {
            self.rows.clear();
            self.rows.extend(uncommitted);
            self.rows.extend(rows);
            self.next = r.next;
            self.read_to = r.read_to;
            self.unlisted.1 = 0;
            self.added = Some(self.rows.len());
        }
        let row = |v: &Option<Option<String>>| v.as_ref().and_then(|v| self.row_of(v.as_deref()));
        let (sel, marked) = (row(&selected), row(&mark));
        self.selected = sel.unwrap_or(0);
        // A marked commit no longer read stays the version compared with; a mark on
        // uncommitted changes that are gone goes.
        if marked.is_none()
            && let Some(Some(id)) = mark
        {
            self.base = Some(id);
        }
        self.mark = marked;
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
        if let Some(base) = &self.base {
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
        self.base = None;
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
        self.base = None;
    }

    /// Remove the mark, or the base version. False when there was neither.
    pub fn clear_mark(&mut self) -> bool {
        let had = self.mark.is_some() || self.base.is_some();
        self.mark = None;
        self.base = None;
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

    /// Move the selection by `by` rows. True when the next page of the history must be
    /// read first: moving down from the last row while it goes on.
    pub fn step(&mut self, by: isize) -> bool {
        let last = self.rows.len().saturating_sub(1);
        // A page asked for and not read yet: down waits for it, up gives it up.
        if self.loading && self.older {
            if by > 0 {
                return false;
            }
            self.loading = false;
            self.older = false;
            self.selected = last;
        }
        if by > 0 && self.selected == last && self.more() {
            self.older = true;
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
    /// The mark (or base version) was set when the Log opened, by what opened it (the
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
        !self.mark_given && (self.log.mark.is_some() || self.log.base.is_some())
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
                        None => self.log.base = Some(base.clone()),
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
            // One document's diff was of the versions left: another commit changed others.
            if self.log.subject == Subject::Project {
                self.diff.item = None;
            }
            self.diff.result = None;
            self.diff.loading = true;
            self.diff.note.clear();
            self.diff.scroll = 0;
            self.item_sel = 0;
            self.error = None;
        }
    }
}
