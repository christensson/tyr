//! The keys of the Log perspective, of one item or of all, with the diff beside it.

use super::*;
use tyr_core::api::ItemSummary;
use tyr_core::model::DOC_TYPE;

impl App {
    /// The Log of this item or of all items (`z a`).
    pub(super) fn switch_log_subject(&mut self) -> Action {
        // The log of an item that is gone cannot be read again.
        let gone = self.hist.as_ref().is_some_and(|h| {
            h.log.subject == Subject::Project
                && h.log.item.as_ref().is_some_and(|i| self.by_id(i).is_none())
        });
        if gone {
            self.status = "the item of this log is gone: this is the log of all items".into();
            return Action::None;
        }
        let Some(h) = self.hist.as_mut() else {
            return Action::None;
        };
        if !h.log.switch() {
            self.status = "no item of this project is focused: this is the log of all items".into();
            return Action::None;
        }
        h.diff.item = match &h.log.subject {
            Subject::Item(id) => Some(id.clone()),
            Subject::Project => None,
        };
        h.diff.result = None;
        h.diff.note.clear();
        self.status = "reading history…".into();
        Action::Load
    }

    /// Open the Log perspective (`6`): the log of the focused item, or of all items
    /// in the tree's scope when no item of this project is focused. A log already open
    /// on the same item, or on all items, is shown as it was left.
    pub(super) fn open_log(&mut self) -> Action {
        if !self.has_vcs() {
            self.status = NO_LOG.into();
            return Action::None;
        }
        let item = match self.focus {
            Some(f) if f.is_local() => Some(self.ws.item_ref(f).id.clone()),
            Some(f) => {
                self.status = format!("{}: this is the log of all items here", self.elsewhere(f));
                None
            }
            None => None,
        };
        if let Some(h) = &mut self.hist {
            let same = match &h.log.subject {
                // Not when it was opened on one document's diff.
                Subject::Project => h.diff.item.is_none(),
                Subject::Item(id) => item.as_ref() == Some(id),
            };
            if same {
                if item.is_some() {
                    h.log.item = item;
                }
                self.perspective = Perspective::Log;
                self.tree.visible = true;
                h.pane = super::log::Pane::Log;
                return Action::None;
            }
        }
        let subject = item.clone().map_or(Subject::Project, Subject::Item);
        let diff = DiffView::new(item.clone(), Versions::WorkingTree);
        self.open_history(subject, item, diff, false, false)
    }

    /// Show the Log perspective on `subject`, `diff` beside it. With `match_rows`, the
    /// versions of `diff` are compared and selected in the log once it is read; else
    /// what the newest row changed. With `explain`, an item with no uncommitted change
    /// shows its last commit, with a note.
    pub fn open_history(
        &mut self,
        subject: Subject,
        item: Option<String>,
        mut diff: DiffView,
        match_rows: bool,
        explain: bool,
    ) -> Action {
        diff.paths = self.scope_paths.clone();
        diff.loading = true;
        diff.result = None;
        diff.rendered = self.rendered;
        // The layout and parts chosen in the last log stay.
        if let Some(old) = &self.hist {
            diff.side_by_side = old.diff.side_by_side;
            diff.show = old.diff.show;
            diff.ignore_whitespace = old.diff.ignore_whitespace;
            diff.words = old.diff.words;
        }
        let mut h = History::new(subject, item, diff);
        h.match_rows = match_rows;
        h.explain = explain;
        if !self.tree.visible {
            h.pane = super::log::Pane::Diff;
        }
        self.hist = Some(h);
        self.perspective = Perspective::Log;
        if self.status.is_empty() {
            self.status = "reading history…".into();
        }
        Action::Load
    }

    /// Where the history of external item `f` is: `CUS-1 is in project acme/x: run tyr
    /// log CUS-1 there`.
    pub(super) fn elsewhere(&self, f: ItemRef) -> String {
        let sum = self.ws.summary_ref(f);
        let name = sum.key.unwrap_or(sum.short_id);
        tyr_core::hint!(
            "{name} is in project {}: run `tyr log {}` there for its history",
            sum.project.unwrap_or_default(),
            tyr_core::api::name_word(&name)
        )
    }

    /// The diff of the focused item (`d`): its uncommitted changes, else its last commit.
    pub(super) fn open_diff(&mut self) -> Action {
        let Some(f) = self.focus else {
            self.status = "no item to compare".into();
            return Action::None;
        };
        if !self.has_vcs() {
            self.status = NO_LOG.into();
            return Action::None;
        }
        if !f.is_local() {
            self.status = self.elsewhere(f);
            return Action::None;
        }
        let id = self.ws.item_ref(f).id.clone();
        let diff = DiffView::new(Some(id.clone()), Versions::WorkingTree);
        self.open_history(Subject::Item(id.clone()), Some(id), diff, true, true)
    }

    /// Move the log's selection by `by` rows (positive: older) and compare what it now
    /// says. With `tell`, say so when there is no row further that way.
    fn move_head(&mut self, by: isize, tell: bool) -> Action {
        let Some(h) = &mut self.hist else {
            return Action::None;
        };
        let before = h.log.selected;
        if h.log.step(by) {
            return Action::Load;
        }
        if tell && h.log.selected == before {
            self.status = if by > 0 {
                "this is the oldest version in the log"
            } else {
                "this is the newest version in the log"
            }
            .into();
        }
        h.follow();
        if h.pending() {
            Action::Load
        } else {
            Action::None
        }
    }

    /// Keys of the Log perspective: `None` for keys it leaves to browsing.
    pub(super) fn log_key(&mut self, key: KeyEvent) -> Option<Action> {
        use super::log::Pane as LogPane;
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let visible = self.tree.visible;
        let h = self.hist.as_mut()?;
        let page = 10;
        // Keys of every pane.
        match key.code {
            // A mark the user set goes first; else back, as everywhere.
            KeyCode::Esc if h.esc_clears() && h.log.clear_mark() => {
                h.follow();
                self.status = "mark removed".into();
                return Some(Action::Load);
            }
            KeyCode::Esc => return None,
            KeyCode::Char('m') => {
                h.mark_given = false;
                self.status = if h.log.toggle_mark() {
                    "marked: move ↑↓ to compare it with another version"
                } else {
                    "mark removed"
                }
                .into();
                h.follow();
                return Some(Action::Load);
            }
            KeyCode::Char('<') | KeyCode::Char(',') => return Some(self.move_head(1, true)),
            KeyCode::Char('>') | KeyCode::Char('.') => return Some(self.move_head(-1, true)),
            KeyCode::Char('J') | KeyCode::Char('K') => {
                h.mark_given = false;
                h.log.move_mark(if key.code == KeyCode::Char('J') {
                    1
                } else {
                    -1
                });
                h.follow();
                return Some(Action::Load);
            }
            KeyCode::Down | KeyCode::Up if shift => {
                h.mark_given = false;
                h.log
                    .move_mark(if key.code == KeyCode::Down { 1 } else { -1 });
                h.follow();
                return Some(Action::Load);
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let mut order = vec![LogPane::Commit, LogPane::Diff];
                if visible {
                    order.insert(0, LogPane::Log);
                }
                let at = order.iter().position(|p| *p == h.pane).unwrap_or(0);
                let n = order.len();
                let next = if key.code == KeyCode::Tab {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                h.pane = order[next];
                return Some(Action::None);
            }
            KeyCode::Char('t') => {
                self.tree.visible = !visible;
                h.pane = match (visible, h.pane) {
                    (true, LogPane::Log) => LogPane::Diff,
                    (true, pane) => pane,
                    (false, _) => LogPane::Log,
                };
                return Some(Action::None);
            }
            // In the log of all items: the item selected in the commit pane, in its own log
            // with the same versions.
            KeyCode::Char('d') => {
                let item = (h.log.subject == Subject::Project)
                    .then(|| h.diff.result.as_ref()?.items.get(h.item_sel))
                    .flatten()
                    .map(|d| d.item.clone());
                if let Some(d) = item.as_ref().filter(|i| i.item_type == DOC_TYPE) {
                    let diff = h.diff.clone();
                    return Some(self.open_document_diff(d, diff));
                }
                let Some(id) = item.map(|i| i.id) else {
                    self.status = match h.log.subject {
                        Subject::Item(_) => "this is the item's diff already",
                        Subject::Project => "select an item in the commit pane first (tab)",
                    }
                    .into();
                    return Some(Action::None);
                };
                let mut diff = h.diff.clone();
                diff.item = Some(id.clone());
                return Some(self.open_history(
                    Subject::Item(id.clone()),
                    Some(id),
                    diff,
                    true,
                    false,
                ));
            }
            _ => {}
        }
        if let Some(action) = diff_key(&mut h.diff, &mut self.rendered, &mut self.status, key) {
            return Some(action);
        }
        match h.pane {
            LogPane::Log => match key.code {
                KeyCode::Up | KeyCode::Char('k') => return Some(self.move_head(-1, false)),
                KeyCode::Down | KeyCode::Char('j') => return Some(self.move_head(1, false)),
                KeyCode::PageUp => return Some(self.move_head(-page, false)),
                KeyCode::PageDown => {
                    // Never past the commits read: the next step down reads more.
                    let last = h.log.rows.len().saturating_sub(1);
                    let by = (last.saturating_sub(h.log.selected) as isize).min(page);
                    return Some(self.move_head(by, false));
                }
                KeyCode::Home | KeyCode::Char('g') => {
                    let by = -(h.log.selected as isize);
                    return Some(self.move_head(by, false));
                }
                KeyCode::End | KeyCode::Char('G') => {
                    let last = h.log.rows.len().saturating_sub(1);
                    let by = last.saturating_sub(h.log.selected) as isize;
                    return Some(self.move_head(by, false));
                }
                KeyCode::Enter => h.pane = LogPane::Diff,
                _ => {}
            },
            LogPane::Commit => {
                let n = h.diff.result.as_ref().map_or(0, |r| r.items.len());
                let to = match key.code {
                    KeyCode::Up | KeyCode::Char('k') => Some(h.item_sel.saturating_sub(1)),
                    KeyCode::Down | KeyCode::Char('j') => Some(h.item_sel + 1),
                    KeyCode::PageUp => Some(h.item_sel.saturating_sub(page as usize)),
                    KeyCode::PageDown => Some(h.item_sel + page as usize),
                    KeyCode::Home | KeyCode::Char('g') => Some(0),
                    KeyCode::End | KeyCode::Char('G') => Some(usize::MAX),
                    _ => None,
                };
                if let Some(to) = to {
                    h.item_sel = to.min(n.saturating_sub(1));
                    h.diff.scroll_to_item(h.item_sel);
                    return Some(Action::None);
                }
                if key.code == KeyCode::Enter {
                    return Some(self.go_to_compared());
                }
            }
            LogPane::Diff => {
                diff_scroll_key(&mut h.diff, key);
            }
        }
        // Keys of browsing that move the focus or change the tree do nothing here:
        // neither is shown.
        none_or_swallow(key)
    }

    /// The project's Log with `diff` narrowed to the document `d`: a document has no log of
    /// its own to open.
    pub(super) fn open_document_diff(&mut self, d: &ItemSummary, mut diff: DiffView) -> Action {
        // One of the project `diff` is asked of is named as there.
        let mut d = d.clone();
        d.project = d.project.filter(|p| diff.project.as_ref() != Some(p));
        diff.item = Some(tyr_core::api::history::document_name(&d));
        let item = (self.focus.filter(|f| f.is_local())).map(|f| self.ws.item_ref(f).id.clone());
        self.open_history(Subject::Project, item, diff, true, false)
    }

    /// Open the document `d`, whose fields changed, in Document, when it is still there.
    pub(super) fn open_changed_document(&mut self, d: &ItemSummary) -> Action {
        let snap = self.ws.snapshot().clone();
        let w = snap.world();
        let k = (d.project.as_deref()).map_or(Some(0), |p| w.index_of(p));
        let there = k.filter(|&k| {
            w.member(k)
                .is_some_and(|m| m.project.doc(&d.file).is_some())
        });
        let Some(k) = there else {
            self.status = format!("{} is not in the project any more", d.file);
            return Action::None;
        };
        let a = self.set_perspective(Perspective::Document);
        self.show_document(k, &d.file);
        a
    }

    /// Go to the item selected in the commit pane, in the Browse perspective; to a document
    /// in Document.
    fn go_to_compared(&mut self) -> Action {
        let Some(h) = &self.hist else {
            return Action::None;
        };
        let Some(d) = h.diff.result.as_ref().and_then(|r| r.items.get(h.item_sel)) else {
            self.status = "no item to go to".into();
            return Action::None;
        };
        if d.item.item_type == DOC_TYPE {
            let d = d.item.clone();
            return self.open_changed_document(&d);
        }
        let (id, name) = (
            d.item.id.clone(),
            d.item
                .key
                .clone()
                .unwrap_or_else(|| d.item.short_id.clone()),
        );
        match self.by_id(&id) {
            Some(r) => {
                self.set_focus_ref(r, true);
                self.set_perspective(Perspective::Browse)
            }
            None => {
                self.status = format!("{name} is not in the project any more");
                Action::None
            }
        }
    }
}
