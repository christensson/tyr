//! The project's row in Browse and its page: how far the project is, and the projects that use
//! it.

use super::place::{A_PROJECT, NonItem};
use super::*;
use crate::tui::project::{self, Page};
use tyr_core::api::how_far::{HowFar, Open};

impl App {
    /// The project whose row is selected in Browse, while its page stands beside the tree:
    /// 0 this one.
    pub fn tree_project(&self) -> Option<usize> {
        if self.perspective != Perspective::Browse
            || !self.tree.visible
            || (self.project.away && self.pane != Pane::Tree)
        {
            return None;
        }
        self.tree.selected()?.project()
    }

    /// Whether a project's row has the keys beside Search, where no page is shown.
    fn project_row_in_search(&self) -> bool {
        self.perspective == Perspective::Search
            && self.tree.visible
            && self.pane == Pane::Tree
            && self.tree.selected().is_some_and(|r| r.project().is_some())
    }

    /// The page shown and where the keys are, to come back to.
    pub(super) fn project_page(&self) -> Option<Page> {
        self.tree_project().map(|k| (k, self.pane))
    }

    pub(super) fn back_to_page(&mut self, (k, pane): Page) {
        if self.tree.select_project(k) {
            (self.project.away, self.pane) = (false, pane);
        }
    }

    /// How far this project is, as the page shows it, or why nothing can be said.
    pub fn how_far(&self) -> std::result::Result<HowFar, String> {
        match &*self.project.info(&self.ws, &self.scope_paths) {
            Ok(info) => Ok(project::lines(
                &self.ws,
                info,
                &self.results,
                tyr_server_now(),
            )),
            Err(e) => Err(e.clone()),
        }
    }

    /// Keys while a project's row is selected: those of its page, and why one that acts on an
    /// item does nothing. `None`: the usual meaning applies.
    pub(super) fn project_key(&mut self, key: KeyEvent) -> Option<Action> {
        let shown = self.tree_project();
        if shown.is_none() && !self.project_row_in_search() {
            return None;
        }
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL) && !alt;
        // What acts on the item in focus, which is not what the user looks at.
        let kind = match key.code {
            KeyCode::Char('f') if ctrl && shown.is_some() => Some(WizardKind::SetField),
            _ if ctrl => None,
            // With no item at all there is none to choose first: they make one.
            KeyCode::Char('n' | 'c') if self.focus.is_none() => return None,
            KeyCode::Char('n') => Some(WizardKind::Sibling),
            KeyCode::Char('c') => Some(WizardKind::Child),
            KeyCode::Char('a') => Some(WizardKind::Link),
            KeyCode::Char(' ' | 'e' | 'p' | 'y' | 'Y' | 'u' | 'd' | '.') => {
                Some(WizardKind::SetField)
            }
            _ => None,
        };
        if let Some(kind) = kind {
            self.status = NonItem::Other(A_PROJECT).refusal(&kind);
            return Some(Action::None);
        }
        let k = shown?;
        match key.code {
            KeyCode::PageDown => self.project.scroll(10),
            KeyCode::PageUp => self.project.scroll(-10),
            KeyCode::Char('e') | KeyCode::Down if ctrl => self.project.scroll(1),
            KeyCode::Char('y') | KeyCode::Up if ctrl => self.project.scroll(-1),
            KeyCode::Tab | KeyCode::BackTab if self.pane == Pane::Tree => {
                self.project.away = false;
                match k {
                    0 => self.pane = Pane::Lists,
                    _ => self.status = "another project: its numbers are on its own page".into(),
                }
            }
            _ if self.pane == Pane::Tree => {
                self.project.away = false;
                return None;
            }
            KeyCode::Up | KeyCode::Char('k') => self.choose_number(-1),
            KeyCode::Down | KeyCode::Char('j') => self.choose_number(1),
            KeyCode::Char('u') if ctrl => self.choose_number(-10),
            KeyCode::Char('d') if ctrl => self.choose_number(10),
            KeyCode::Home | KeyCode::Char('g') => self.choose_number(isize::MIN),
            KeyCode::End | KeyCode::Char('G') => self.choose_number(isize::MAX),
            KeyCode::Enter => return Some(self.open_number()),
            // Alt+← and Alt+→ go through the items looked at.
            KeyCode::Left | KeyCode::Right if alt => return None,
            KeyCode::Right | KeyCode::Char('l') => {}
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => {
                self.pane = Pane::Tree
            }
            _ => return None,
        }
        Some(Action::None)
    }

    /// Choose the number `by` places further, or the first or last one.
    fn choose_number(&mut self, by: isize) {
        let Ok(h) = self.how_far() else { return };
        let places = project::places(&h);
        if let Some(at) = self.project.chosen(&places) {
            let to = at.saturating_add_signed(by).min(places.len() - 1);
            self.project.sel = places[to].0;
        }
        self.project.follow.set(true);
    }

    /// A click on a number of the page: choose it, or open it when it already was.
    pub(super) fn click_page(&mut self, n: usize) -> Action {
        let Ok(h) = self.how_far() else {
            return Action::None;
        };
        let places = project::places(&h);
        let Some((sel, _)) = places.get(n) else {
            return Action::None;
        };
        if self.pane == Pane::Lists && self.project.chosen(&places) == Some(n) {
            return self.open_number();
        }
        self.project.sel = *sel;
        (self.project.away, self.pane) = (false, Pane::Lists);
        Action::None
    }

    /// The list of what the chosen number counts.
    fn open_number(&mut self) -> Action {
        let Ok(h) = self.how_far() else {
            return Action::None;
        };
        let places = project::places(&h);
        let open = (self.project.chosen(&places)).and_then(|n| places[n].1.open.clone());
        let Some(open) = open else {
            return Action::None;
        };
        match open {
            Open::Search(q) => self.search_query(self.in_scope(q)),
            Open::Problems => self.open_counted(false),
            Open::Coverage => self.open_counted(true),
            Open::Results(c) => {
                self.on_its_first_row(App::show_results);
                if let Some(c) = c {
                    self.select_counted(&c);
                }
            }
            Open::Review => {
                // All links, as they are counted.
                if let Some(r) = &mut self.rev
                    && r.narrow.take().is_some()
                {
                    (r.loading, r.own) = (true, true);
                }
                return self.set_perspective(Perspective::Review);
            }
        }
        Action::None
    }

    /// Check as the page counts it, as `tyr check` and `tyr coverage` do without options, until
    /// it is left.
    fn open_counted(&mut self, coverage: bool) {
        let was = &self.check.options;
        let more = was.strict || was.require_externals || was.unscanned;
        let fewer = !(was.rules.is_empty() && was.types.is_empty());
        if more || fewer {
            self.project.check = Some(was.clone());
        }
        self.on_its_first_row(|app| {
            app.open_check(check::Options {
                coverage,
                ..Default::default()
            })
        });
        if more || (fewer && coverage) {
            self.status = format!(
                "as `tyr {}` finds it, without the options tyr was started with",
                if coverage { "coverage" } else { "check" }
            );
        }
    }

    /// Check is left: it takes the options again that it had before a number was opened.
    pub(super) fn check_as_started(&mut self) {
        if let Some(was) = self.project.check.take() {
            let now = &self.check.options;
            self.check.options = check::Options {
                coverage: now.coverage,
                results: now.results,
                ..was
            };
            self.recheck();
        }
    }

    /// Open a view of Check on its first row, not on the row of the item in focus, which is
    /// not what was looked at; that stays in focus where no row is about an item.
    fn on_its_first_row(&mut self, open: impl FnOnce(&mut App)) {
        let was = self.focus.take();
        self.results.sel = 0;
        open(self);
        self.focus = self.focus.or(was);
    }

    /// The query `q` for the items in the paths tyr was given, to which the page limits its
    /// numbers and Search does not.
    fn in_scope(&self, q: String) -> String {
        if self.scope.is_all() {
            return q;
        }
        let quoted = |s: &str| serde_json::Value::from(s).to_string();
        let mut any: Vec<String> = Vec::new();
        let mut files: std::collections::BTreeSet<&str> = Default::default();
        for label in self.scope.labels() {
            if label.contains(['*', '?', '[', '{']) {
                // A pattern has no word in a query: the files it finds that hold items.
                let items = &self.ws.project().items;
                files.extend(
                    (items.iter().map(|it| it.file.as_str())).filter(|f| self.scope.contains(f)),
                );
            } else if label.ends_with('/') {
                any.push(format!("file.startsWith({})", quoted(label)));
            } else {
                files.insert(label);
            }
        }
        match files.len() {
            0 => {}
            1 => any.extend(files.iter().map(|f| format!("file == {}", quoted(f)))),
            _ => {
                let list: Vec<String> = files.iter().map(|f| quoted(f)).collect();
                any.push(format!("file in [{}]", list.join(", ")));
            }
        }
        match any.as_slice() {
            [one] => format!("{q} && {one}"),
            _ => format!("{q} && ({})", any.join(" || ")),
        }
    }
}
