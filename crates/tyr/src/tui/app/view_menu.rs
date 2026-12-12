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
            Perspective::Check => "the problems",
            Perspective::Impact => "the changes",
            Perspective::Review => "the list",
            Perspective::Log => "the log",
            Perspective::Model => "the outline",
        };
        let shown = if self.perspective == Perspective::Model {
            self.model.outline_shown()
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
                self.tree.switch_mode(&self.ws, self.focus);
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
                self.tree.fold_all(&self.ws, self.focus);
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
                    .collect();
                // In the order shown: the ones added first, in their order.
                let mut p = Picker::checklist("Columns (space ticks)", opts, &self.search.columns);
                p.title = "Columns of the matches (space ticks, enter applies)".into();
                self.mode = Mode::Columns(p);
            }
            'a' if self.perspective == Perspective::Search => {
                self.search.show_all = !self.search.show_all;
                self.status = if self.search.show_all {
                    "every chosen item is read".into()
                } else {
                    "the first 50 chosen items are read".into()
                };
            }
            'c' => self.toggle_coverage(),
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
}
