//! Check's view of a test run (ADR 0060): its files named, judged on a thread, and its keys.

use super::*;
use crate::tui::results::Found;
use tyr_core::api::events::results::{
    JUDGED_AGAIN, LOOKING, NONE_NAMED, PROJECT_CHANGED, PROJECT_UNREAD, ResultsArgs, line, names,
    results,
};
use tyr_core::api::how_far::Counted;

impl App {
    /// Name the files of a run for the view Results of Check, for as long as tyr runs.
    pub fn name_results(&mut self, args: ResultsArgs) {
        self.results.started = args.clone();
        self.results.name(args);
    }

    /// Ask for the files of a run (`z f`), the ones shown to begin with.
    pub(super) fn ask_result_files(&mut self) {
        if self.has_events() {
            self.mode = Mode::ResultFiles(FilesPrompt {
                value: line(&self.results.args.paths),
                error: None,
            });
        }
    }

    /// Keys of that dialog: every letter is typed, none is a command.
    pub(super) fn result_files_key(&mut self, mut p: FilesPrompt, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.results.trial = None;
                return;
            }
            KeyCode::Enter if self.results.trial.is_some() => {}
            KeyCode::Enter => match names(&p.value) {
                Err(e) => p.error = Some(e.message),
                Ok(paths) if paths.iter().all(|p| p.trim().is_empty()) => {
                    return self.results_of_the_start();
                }
                Ok(paths) => {
                    let tried = self.results.try_files(&self.ws, &self.vcs_disk, paths);
                    p.error = tried.err().map(|e| e.to_string());
                }
            },
            _ => {
                let before = p.value.clone();
                input_key(&mut p.value, key);
                if p.value != before {
                    // What is judged is not what is typed any more.
                    (self.results.trial, p.error) = (None, None);
                }
            }
        }
        self.mode = Mode::ResultFiles(p);
    }

    /// The files tyr was started with again, or none.
    fn results_of_the_start(&mut self) {
        let args = self.results.started.clone();
        if self.results.args != args {
            self.results.name(args);
        }
        if self.results.named() {
            self.show_results();
        } else {
            self.check.options.results = false;
            self.set_perspective(Perspective::Check);
            self.status = "no result files named any more".into();
        }
    }

    /// Check with the results in place of the problems and the coverage.
    pub(super) fn show_results(&mut self) {
        self.check.options.results = true;
        self.check.options.coverage = false;
        self.set_perspective(Perspective::Check);
    }

    /// The files typed are judged: shown, or why they are refused said where they were typed.
    fn take_trial(&mut self) {
        let of = |t: &crate::tui::results::Trial| t.job.take(Default::default());
        let Some(found) = self.results.trial.as_ref().and_then(of) else {
            return;
        };
        let Some(trial) = self.results.trial.take() else {
            return;
        };
        let refused = match found {
            Ok(Found::Judged(files, r, at)) => match r.0.refused.clone() {
                Some(why) => why,
                None => {
                    self.mode = Mode::Browse;
                    self.results.adopt(trial, files, *r, at);
                    self.show_results();
                    self.results.stale = None;
                    return;
                }
            },
            Ok(Found::Looked(_)) => return,
            Err(why) => why.to_string(),
        };
        if let Mode::ResultFiles(p) = &mut self.mode {
            p.error = Some(refused);
        }
    }

    /// Why the files named cannot be judged whatever they hold: the model has no events.
    pub fn results_refused(&self) -> Option<String> {
        if !self.results.named() || self.has_events() {
            return None;
        }
        results(&self.ws, &self.results.args, &Default::default()).refused
    }

    /// Show the results at the start, judged before the first draw: a file that is not there
    /// ends the start.
    pub fn open_results(&mut self) {
        self.results.judge_now(&self.ws, &self.vcs_disk);
        self.check.options.results = true;
        // On the worst row, not on the item in focus since nobody named another.
        self.focus = None;
        self.set_perspective(Perspective::Check);
        self.results.stale = None;
    }

    /// Whether the model says what a run's events are.
    pub fn has_events(&self) -> bool {
        !self.ws.project().model.events.is_empty()
    }

    /// Whether Check shows the results.
    pub fn results_shown(&self) -> bool {
        self.perspective == Perspective::Check && self.check.options.results
    }

    /// Switch Check between the problems and the results (`z e`).
    pub(super) fn toggle_results(&mut self) {
        if !self.has_events() {
            return;
        }
        if !self.results.named() {
            self.status = NONE_NAMED.into();
            return;
        }
        self.check.options.results = !self.check.options.results;
        self.check.options.coverage = false;
        self.check_sel = 0;
        self.status.clear();
        self.set_perspective(Perspective::Check);
    }

    /// The results are shown again: what they were is said to be so until the files were looked
    /// at, and the item in focus is selected, or that of the selected row focused.
    pub(super) fn enter_results(&mut self) {
        self.results.look_soon();
        if self.results.at == 0 {
            self.results.due = true;
        } else {
            self.results.stale = self.results.stale.or(Some(LOOKING));
        }
        let rows = &self.results.shown.rows;
        let of_focus = |k: usize| {
            self.focus.is_some()
                && self.results.row_of_item(k).and_then(|r| self.row_ref(r)) == self.focus
        };
        if !of_focus(self.results.sel)
            && let Some(k) = (0..rows.len()).find(|&k| rows[k].level > 0 && of_focus(k))
        {
            self.results.sel = k;
        }
        self.select_result(self.results.sel, true);
    }

    /// The item a row is about, in the project as it is now.
    fn row_ref(&self, row: &tyr_core::api::events::OpenRow) -> Option<ItemRef> {
        let w = self.ws.snapshot().world();
        let k = match &row.project {
            None => 0,
            Some(id) => w.ids.iter().position(|i| *i == Some(id.as_str()))?,
        };
        let item = *w.member(k)?.graph.by_id.get(&row.id)?;
        Some(ItemRef { project: k, item })
    }

    /// Whether the selected row is about an item that the project does not hold now: the item
    /// pane then shows another one.
    pub fn result_item_gone(&self) -> bool {
        (self.results.row_of_item(self.results.sel)).is_some_and(|r| self.row_ref(r).is_none())
    }

    /// Select row `k`, or the nearest one that is no heading, and focus its item.
    pub(super) fn select_result(&mut self, k: usize, down: bool) {
        self.results.sel = self.results.shown.nearest(k, down).unwrap_or(0);
        let of = self.results.row_of_item(self.results.sel);
        if let Some(r) = of.and_then(|r| self.row_ref(r))
            && self.focus != Some(r)
        {
            self.focus_only(r, false);
        }
    }

    /// Select the first of the rows that a number of the project's page counts, their heading
    /// first in the list.
    pub(super) fn select_counted(&mut self, c: &Counted) {
        let (k, said) = self.results.shown.counted(c);
        if let Some(k) = k {
            self.results.offset.set(k.saturating_sub(1));
            self.select_result(k, true);
        }
        self.status = said.unwrap_or_default();
    }

    /// Keys of the results. Returns false for keys it does not use.
    pub(super) fn results_key(&mut self, key: KeyEvent) -> bool {
        let sel = self.results.sel;
        let last = self.results.shown.rows.len().saturating_sub(1);
        let (to, down) = match key.code {
            KeyCode::Up | KeyCode::Char('k') => (sel.saturating_sub(1), false),
            KeyCode::Down | KeyCode::Char('j') => (sel + 1, true),
            KeyCode::PageUp => (sel.saturating_sub(10), false),
            KeyCode::PageDown => (sel + 10, true),
            KeyCode::Home | KeyCode::Char('g') => (0, true),
            KeyCode::End | KeyCode::Char('G') => (last, false),
            KeyCode::Enter => {
                match self.results.row_of_item(sel).and_then(|r| self.row_ref(r)) {
                    Some(_) => self.pane = Pane::Lists,
                    None if self.result_item_gone() => {
                        self.status = "this item is not in the project now".into()
                    }
                    None => self.status = "this row is about no item".into(),
                }
                return true;
            }
            _ => return false,
        };
        self.select_result(to, down);
        true
    }

    /// `e` on a row of the results: the file it names at its line, else its item.
    pub(super) fn edit_result(&mut self) -> Action {
        let Some(row) = self.results.row(self.results.sel) else {
            return Action::None;
        };
        if row.file.is_empty() {
            return match self.results.row_of_item(self.results.sel) {
                Some(_) if self.result_item_gone() => {
                    self.status = "this item is not in the project now".into();
                    Action::None
                }
                Some(_) => self.edit_selected(),
                None => {
                    self.status = "this row names no file".into();
                    Action::None
                }
            };
        }
        let path = match self.results.shown.path(&row.file) {
            Some(p) => p.to_path_buf(),
            // A finding in a file of the project.
            None => self.ws.project().model.root.join(&row.file),
        };
        let line = row.line.max(1);
        // Its project may be another, inside this one's directory or beside it.
        let world = self.ws.snapshot().world();
        let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        let file = real(&path);
        let project = (1..)
            .map_while(|k| Some((k, world.member(k)?)))
            .filter(|(_, m)| file.starts_with(real(&m.project.model.root)))
            .max_by_key(|(_, m)| m.project.model.root.components().count())
            .map_or(0, |(k, _)| k);
        self.edit_at(project, path, line, 1)
    }

    /// While files are named: take what was found of them, look at the files every
    /// [`crate::tui::LOOK`], and judge them again when they, the project or its history changed. A dialog
    /// open keeps the rows as they are, which then say that they are out of date.
    pub fn follow_results(&mut self) {
        self.take_trial();
        if !self.results.named() {
            return;
        }
        // Elsewhere only the item pane shows them: neither its item nor the status line changes.
        let shown = self.results_shown();
        let may = self.may_rescan();
        let v = &mut self.results;
        let waited = v.held.is_some();
        if let Some(found) = v.job.as_ref().and_then(|j| j.take(Default::default())) {
            let judged = v.job.take().is_some_and(|j| j.judges);
            match found {
                Ok(Found::Looked(now)) => v.seen(&now),
                // Taken below, or once the dialog is closed.
                Ok(Found::Judged(files, r, at)) => v.held = Some((files, r, at)),
                Err(why) if judged => v.no_answer(why),
                Err(why) => v.stale = Some(why),
            }
        }
        // The rows stay under a dialog, and say that they may be out of date.
        let v = &mut self.results;
        if v.held.is_some() && !may {
            v.stale = v.stale.or(Some(LOOKING));
        } else if let Some((files, r, at)) = v.held.take() {
            let said = v.changed;
            let was = v.sel;
            v.take(files, *r, at);
            v.due = false;
            if waited {
                // The files may have changed since: a change seen meanwhile was one to these.
                v.look_soon();
                v.stale = Some(LOOKING);
            }
            let sel = v.sel;
            if said && shown {
                self.status = JUDGED_AGAIN.into();
            }
            if shown && self.pane == Pane::Tree && (was != sel || self.focus.is_none()) {
                self.select_result(sel, true);
            }
        }
        let v = &mut self.results;
        let judging = v.held.is_some() || v.job.as_ref().is_some_and(|j| j.judges);
        // Named, and never judged: at once, unless that failed.
        v.due |= v.at == 0 && !judging && v.failed.is_none();
        if v.at > 0 && v.other_project(self.ws.snapshot(), &self.vcs_disk) {
            v.stale = v.stale.filter(|s| *s != LOOKING).or(Some(PROJECT_CHANGED));
            v.due |= !judging;
        }
        // Nothing is judged by a project that is not the one on disk.
        if self.project_unread {
            v.stale = Some(PROJECT_UNREAD);
            v.due = true;
        }
        let r = if v.due && !v.waits && !judging && may && !self.project_unread {
            v.judge(&self.ws, &self.vcs_disk)
        } else if v.job.is_none() {
            v.look(&self.ws, crate::tui::LOOK, self.walk_every)
        } else {
            Ok(())
        };
        if let Err(e) = r {
            self.results.failed = Some("cannot start a thread to judge them: r tries again");
            self.status = format!("error: {e}");
        }
    }

    /// How long to wait at most for a key while something is found out about the results.
    pub fn results_wait(&self) -> Option<std::time::Duration> {
        let busy = self.results.job.is_some() || self.results.trial.is_some();
        busy.then_some(std::time::Duration::from_millis(50))
    }
}
