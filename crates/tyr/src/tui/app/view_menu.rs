//! The view menu (`z`): the settings of the current perspective.

use super::*;

impl App {
    /// The view menu (`z`): the settings of the current perspective, each with its key
    /// and whether it is on.
    pub fn open_view_menu(&mut self) {
        let setting = |key: char, label: &str, on: bool| MenuItem {
            key,
            label: label.into(),
            blocked: None,
            on: Some(on),
        };
        let mut items = Vec::new();
        let left = match self.perspective {
            Perspective::Browse => "the tree",
            Perspective::Document => "the outline",
            Perspective::Search => "the tree",
            Perspective::Check if self.results_shown() => "the results",
            Perspective::Check => "the problems",
            Perspective::Impact => "the changes",
            Perspective::Review => "the list",
            Perspective::Log => "the log",
            Perspective::Model => "the outline",
        };
        let shown = if self.perspective == Perspective::Model {
            self.model.outline_shown()
        } else if let Some(r) = self.review() {
            r.list
        } else {
            self.tree.visible
        };
        items.push(setting('t', &format!("show {left}"), shown));
        match self.perspective {
            Perspective::Browse => {
                // Three layouts in turn: an action naming the one shown.
                items.push(MenuItem {
                    key: 'm',
                    label: format!(
                        "tree by trace, by files, current (now {})",
                        self.tree.mode.label()
                    ),
                    blocked: None,
                    on: None,
                });
                // Actions, as vim's z R and z M.
                for (key, label) in [
                    ('R', "unfold the whole tree"),
                    ('M', "fold the tree around the focused item"),
                ] {
                    items.push(MenuItem {
                        key,
                        label: label.into(),
                        blocked: None,
                        on: None,
                    });
                }
            }
            Perspective::Check => {
                items.push(setting(
                    'c',
                    "coverage of each rule (else the problems)",
                    self.check.options.coverage,
                ));
                if self.has_events() {
                    let mut item = setting(
                        'e',
                        "results of a test run (else the problems)",
                        self.check.options.results,
                    );
                    if !self.results.named() {
                        item.blocked = Some(tyr_core::api::events::results::NONE_NAMED.into());
                    }
                    items.push(item);
                    items.push(MenuItem {
                        key: 'f',
                        label: "files of a test run…".into(),
                        blocked: None,
                        on: None,
                    });
                }
            }
            Perspective::Document => {
                let only = self.doc.as_ref().is_some_and(|d| d.items_only);
                items.push(setting('i', "items only (hide the text around them)", only));
            }
            Perspective::Log => {
                let all = self
                    .hist
                    .as_ref()
                    .is_some_and(|h| h.log.subject == Subject::Project);
                items.push(setting('a', "log of all items (else of this item)", all));
            }
            Perspective::Search => {
                items.push(MenuItem {
                    key: 'c',
                    label: "columns of the matches…".into(),
                    blocked: None,
                    on: None,
                });
                items.push(MenuItem {
                    key: 'S',
                    label: "sort the matches…".into(),
                    blocked: None,
                    on: None,
                });
                items.push(setting(
                    'a',
                    "read every chosen item (else the first 50)",
                    self.search.show_all,
                ));
            }
            Perspective::Impact | Perspective::Review | Perspective::Model => {}
        }
        // Search finds obsolete items only when its query names `obsolete`, as `tyr list`.
        if !matches!(
            self.perspective,
            Perspective::Log | Perspective::Review | Perspective::Search | Perspective::Model
        ) {
            items.push(setting('o', "show obsolete items", self.tree.show_obsolete));
        }
        items.push(if self.perspective == Perspective::Model {
            setting(
                'v',
                "tyr-model.yaml as written (else the summary)",
                self.model.source,
            )
        } else {
            setting('v', "text rendered (else as written)", self.rendered)
        });
        let layout = match self.perspective {
            Perspective::Document => {
                let below = self
                    .doc
                    .as_ref()
                    .is_some_and(|d| d.below.unwrap_or(d.below_by_width.get()));
                Some(("item below the document (else beside)", below))
            }
            Perspective::Log | Perspective::Review | Perspective::Model => None,
            _ => Some((
                "panes side by side (else stacked)",
                self.split == Split::Vertical,
            )),
        };
        if let Some((label, on)) = layout {
            items.push(setting('s', label, on));
        }
        if matches!(self.perspective, Perspective::Log | Perspective::Review) {
            // The Review without the reviewed version shows the target as it is.
            let none = (self.perspective == Perspective::Review
                && self.rev.as_ref().is_some_and(|r| r.diff.is_none()))
            .then(|| "no change to compare: the target is shown as it is now".to_string());
            let d = self.shown_diff().map(|d| {
                (
                    d.is_side_by_side(d.seen.get().0),
                    d.show,
                    d.words,
                    d.ignore_whitespace,
                )
            });
            let (side, show, words, ws) = d.unwrap_or_default();
            for (key, label, on) in [
                ('s', "diff side by side (else inline)", side),
                ('f', "diff: fields", show.fields),
                ('l', "diff: links", show.links),
                ('x', "diff: text", show.text),
                (
                    'W',
                    "diff: compare the text by words (else by lines)",
                    words,
                ),
                ('w', "diff: ignore changes in whitespace", ws),
            ] {
                let mut item = setting(key, label, on);
                item.blocked = none.clone();
                items.push(item);
            }
        }
        self.mode = Mode::View(ActionsMenu {
            title: "View".into(),
            items,
            selected: 0,
            many: false,
            no: None,
        });
    }

    pub(super) fn view_key(&mut self, mut m: ActionsMenu, key: KeyEvent) -> Action {
        self.status.clear();
        let pick = match key.code {
            KeyCode::Esc | KeyCode::Char('q') | KeyCode::Char('z') => return Action::None,
            KeyCode::Up | KeyCode::Char('k') => {
                m.selected = m.selected.saturating_sub(1);
                None
            }
            KeyCode::Down | KeyCode::Char('j') => {
                m.selected = (m.selected + 1).min(m.items.len().saturating_sub(1));
                None
            }
            KeyCode::Enter => m.items.get(m.selected).map(|i| i.key),
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                m.items.iter().find(|i| i.key == c).map(|i| i.key)
            }
            _ => None,
        };
        let Some(c) = pick else {
            self.mode = Mode::View(m);
            return Action::None;
        };
        if let Some(why) = m
            .items
            .iter()
            .find(|i| i.key == c)
            .and_then(|i| i.blocked.clone())
        {
            self.status = why;
            self.mode = Mode::View(m);
            return Action::None;
        }
        self.apply_view(c)
    }

    /// `.`: the tree in its layout current, the trace of the focused item.
    pub(super) fn trace_here(&mut self) {
        let Some(f) = self.focus else {
            self.status = "nothing to trace: focus an item".into();
            return;
        };
        self.tree.visible = true;
        self.tree.mode = super::tree::TreeMode::Current;
        self.tree.trace_from(&self.ws, f);
        let s = self.ws.summary_ref(f);
        self.status = format!(
            "current: the trace of {} (z m for the tree)",
            s.key.unwrap_or(s.short_id)
        );
    }

    /// Change setting `c` of the view menu.
    fn apply_view(&mut self, c: char) -> Action {
        match c {
            // Keys of their own too: as those, in whatever pane is active.
            't' | 's' | 'v' => {
                return self.browse_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
            }
            'm' => {
                let page = self.tree_project().is_some();
                self.tree.switch_mode(&self.ws, self.focus);
                if !page {
                    self.reveal_focus();
                }
                self.status = if self.tree.mode == super::tree::TreeMode::Current {
                    "current: the trace of the focused item (. traces from another)".into()
                } else {
                    format!("tree by {}", self.tree.mode.label())
                };
            }
            'R' => {
                self.tree.unfold_all(&self.ws);
                self.status = "the whole tree unfolded (z M folds it)".into();
            }
            'M' => {
                let page = self.tree_project().is_some();
                self.tree.fold_all(&self.ws, self.focus);
                if !page {
                    self.reveal_focus();
                }
                self.status = "the tree folded around the focused item (z R unfolds it)".into();
            }
            'o' => self.toggle_obsolete(),
            'c' if self.perspective == Perspective::Search => {
                let model = &self.ws.project().model;
                let opts = super::search::columns_offered(&self.ws)
                    .into_iter()
                    .map(|c| {
                        let shown = match self.rendered {
                            true => model.column_name(&c).into_owned(),
                            false => c.clone(),
                        };
                        Opt::new(shown.clone(), c.clone()).written(&shown, &c)
                    })
                    .collect::<Vec<_>>();
                // The columns shown first, in their order; a tick adds one at the end.
                let cols = &self.search.columns;
                let (mut opts, rest): (Vec<Opt>, Vec<Opt>) =
                    opts.into_iter().partition(|o| cols.contains(&o.value));
                opts.sort_by_key(|o| cols.iter().position(|c| *c == o.value));
                opts.extend(rest);
                let mut p = Picker::ordered_checklist("Columns (space ticks)", opts, cols);
                p.title = "Columns of the matches (space ticks, enter applies)".into();
                self.mode = Mode::Columns(p);
            }
            'S' if self.perspective == Perspective::Search => self.open_sort_menu(),
            'a' if self.perspective == Perspective::Search => {
                self.search.show_all = !self.search.show_all;
                self.status = if self.search.show_all {
                    "every chosen item is read".into()
                } else {
                    "the first 50 chosen items are read".into()
                };
            }
            'c' => self.toggle_coverage(),
            'e' => self.toggle_results(),
            'f' if self.perspective == Perspective::Check => self.ask_result_files(),
            'i' => {
                if let Some(d) = &mut self.doc {
                    d.items_only = !d.items_only;
                    self.status = if d.items_only {
                        "items only: the text around them is hidden (z i shows it)".into()
                    } else {
                        "the whole document (z i shows items only)".into()
                    };
                    d.shown = None;
                }
            }
            'a' => return self.switch_log_subject(),
            _ => {
                let mut status = String::new();
                let action = self
                    .shown_diff()
                    .and_then(|d| diff_setting(d, c, &mut status));
                if !status.is_empty() {
                    self.status = status;
                }
                return action.unwrap_or(Action::None);
            }
        }
        Action::None
    }

    /// `z S` in Search: what to sort the matches by, the sorted one marked.
    fn open_sort_menu(&mut self) {
        let model = &self.ws.project().model;
        let sortable = |c: &str| {
            tyr_core::api::list::sort::SORTABLE.contains(&c)
                || model.items.iter().any(|t| t.field(c).is_some())
        };
        // Key, Title and the columns shown first, then the rest.
        let mut names: Vec<String> = vec!["key".into(), "title".into()];
        let shown = self.search.columns.iter().map(String::as_str);
        let rest = (tyr_core::api::list::sort::SORTABLE.into_iter()).chain(
            model
                .items
                .iter()
                .flat_map(|t| t.fields.iter().map(|f| f.name.as_str())),
        );
        for c in shown.chain(rest) {
            if sortable(c) && !names.iter().any(|n| n == c) {
                names.push(c.to_string());
            }
        }
        let mut opts = vec![Opt::new("the list's order", "")];
        for c in names {
            let shown = self.sort_name(&c);
            let label = match &self.search.sort {
                Some((n, d)) if *n == c => {
                    let (now, next) = if *d {
                        ("↓", "ascending")
                    } else {
                        ("↑", "descending")
                    };
                    format!("{shown} {now} (again: {next})")
                }
                _ => shown.clone(),
            };
            opts.push(Opt::new(label, c.clone()).written(&shown, &c));
        }
        let mut p = Picker::new("Sort the matches by (enter; again: the other way)", opts);
        if let Some((n, _)) = &self.search.sort
            && let Some(i) = p.filtered.iter().position(|&i| p.options[i].value == *n)
        {
            p.selected = i;
        }
        self.mode = Mode::Sort(p);
    }

    /// A name `sort` takes as Search's heading shows it.
    pub(super) fn sort_name(&self, c: &str) -> String {
        match self.rendered {
            true => self.ws.project().model.column_name(c).into_owned(),
            false => c.to_string(),
        }
    }

    /// Sort Search's matches by `name` (again: the other way; empty: the list's order) and
    /// search again, the focused item's row kept.
    pub(super) fn sort_search(&mut self, name: &str) {
        let s = &mut self.search;
        s.sort = match &s.sort {
            _ if name.is_empty() => None,
            Some((n, d)) if n == name => Some((n.clone(), !d)),
            _ => Some((name.to_string(), false)),
        };
        s.rerun(&self.ws);
        if let Some(i) = (s.matches.iter()).position(|r| Some(*r) == self.focus) {
            s.cursor = i;
        }
        self.status = match &self.search.sort {
            None => "the matches in the list's order".into(),
            Some((n, d)) => format!(
                "sorted by {}, {}",
                self.sort_name(n),
                if *d { "descending" } else { "ascending" }
            ),
        };
    }
}
