use super::*;

impl App {
    /// Keys of the Impact pane: `None` for keys it does not use, else what to do.
    pub(super) fn impact_key(&mut self, key: KeyEvent) -> Option<Action> {
        let r = self.impact.as_mut()?;
        match key.code {
            KeyCode::Up | KeyCode::Char('k') => r.step(-1),
            KeyCode::Down | KeyCode::Char('j') => r.step(1),
            KeyCode::PageUp => r.step(-10),
            KeyCode::PageDown => r.step(10),
            KeyCode::Home | KeyCode::Char('g') => r.step(-(r.rows.len() as isize)),
            KeyCode::End | KeyCode::Char('G') => r.step(r.rows.len() as isize),
            KeyCode::Enter => {
                self.pane = Pane::Lists;
                return Some(Action::None);
            }
            // What changed in the selected item since the base.
            KeyCode::Char('d') => {
                let Some((item, _)) = r.current() else {
                    self.status = "no item selected".into();
                    return Some(Action::None);
                };
                let versions = match &r.base {
                    Some(b) => Versions::Range {
                        base: b.clone(),
                        head: None,
                    },
                    None => Versions::WorkingTree,
                };
                let id = item.id.clone();
                let v = DiffView::new(Some(id.clone()), versions);
                return Some(self.open_history(
                    Subject::Item(id.clone()),
                    Some(id),
                    v,
                    true,
                    false,
                ));
            }
            // Compare with another version.
            // Pick the version to compare with from the log.
            KeyCode::Char('b') => {
                self.status = "reading history…".into();
                self.mode = Mode::BasePicker(Picker::new(BASE_TITLE, Vec::new()));
                return Some(Action::Load);
            }
            _ => return None,
        }
        self.follow_impact();
        Some(Action::None)
    }

    /// The versions the Impact can compare with: the last commit, the commits that changed
    /// items in its scope (newest first), and a way to type one; the current one marked
    /// and selected.
    pub(super) fn base_options(&self) -> tyr_core::Result<Picker> {
        let log = tyr_core::api::history::log(
            &self.ws,
            &tyr_core::api::history::LogArgs {
                paths: self.scope_paths.clone(),
                limit: Some(BASE_COMMITS),
                ..Default::default()
            },
        )?;
        let base = self.impact.as_ref().and_then(|r| r.base.clone());
        let is_base = |id: &str| match &base {
            None => id.is_empty(),
            Some(b) => !id.is_empty() && (id.starts_with(b.as_str()) || b.starts_with(id)),
        };
        let mark = |now: bool| if now { "● " } else { "  " };
        let now = |now: bool| if now { "  (now)" } else { "" };
        let mut options = vec![Opt {
            aside: String::new(),
            label: format!(
                "{}the last commit{}",
                mark(base.is_none()),
                now(base.is_none())
            ),
            search: "the last commit".into(),
            value: String::new(),
        }];
        for c in &log.commits {
            let id = &c.commit.id[..c.commit.id.len().min(8)];
            let date = &c.commit.date[..c.commit.date.len().min(10)];
            let n = c.changed.len();
            let here = is_base(&c.commit.id);
            let text = format!(
                "{id}  {date}  {}  {}  {n} item{}",
                c.commit.summary,
                c.commit.author,
                if n == 1 { "" } else { "s" }
            );
            options.push(Opt {
                aside: String::new(),
                label: format!("{}{text}{}", mark(here), now(here)),
                search: text,
                value: id.to_string(),
            });
        }
        options.push(Opt {
            aside: String::new(),
            label: "  Type a branch, tag or commit…".into(),
            search: "type a branch tag or commit".into(),
            value: TYPE_BASE.into(),
        });
        let mut p = Picker::new(BASE_TITLE, options);
        if let Some(k) = p.options.iter().position(|o| o.label.starts_with('●')) {
            p.selected = p.filtered.iter().position(|&i| i == k).unwrap_or(0);
        }
        Ok(p)
    }

    /// Use the version chosen in the base picker.
    pub(super) fn choose_base(&mut self, value: &str) {
        if value == TYPE_BASE {
            self.type_base();
            return;
        }
        let base = Some(value.to_string()).filter(|v| !v.is_empty());
        self.status = match self.set_impact_base(base) {
            Ok(msg) => msg,
            Err(e) => format!("error: {e:#}"),
        };
    }

    /// Ask for a version to compare with, typed in.
    pub(super) fn type_base(&mut self) {
        let w = Wizard {
            kind: WizardKind::ImpactBase,
            origin: String::new(),
            answers: Vec::new(),
            later: Vec::new(),
            error: None,
            prompt: Prompt::Input(Input {
                title: "Impact: changes since".into(),
                hint: "a branch, tag or commit; empty: the last commit".into(),
                value: self
                    .impact
                    .as_ref()
                    .and_then(|r| r.base.clone())
                    .unwrap_or_default(),
            }),
        };
        self.mode = Mode::Wizard(w);
    }

    /// Compare the Impact with `base` (the last commit when `None`). On failure the
    /// Impact stays as it was.
    pub(super) fn set_impact_base(&mut self, base: Option<String>) -> Result<String> {
        let r = Impact::compute(&self.ws, base.clone(), &self.scope_paths);
        if let Some(e) = &r.error {
            anyhow::bail!("{e}");
        }
        let n = r.changes();
        self.impact = Some(r);
        self.follow_impact();
        Ok(format!(
            "{n} item{} changed since {}",
            if n == 1 { "" } else { "s" },
            base.as_deref().unwrap_or("the last commit")
        ))
    }

    /// Open Impact since `base` with the focused item's row selected; what to say when it
    /// could not, or when no row is about the item and the first one is selected instead.
    pub(super) fn open_impact_at(&mut self, base: Option<String>) -> Option<String> {
        let pointed = self.focus;
        // Impact may be open already, and stays as it was when the base cannot be read.
        if let Err(e) = self.set_impact_base(base) {
            return Some(e.to_string());
        }
        self.set_perspective(Perspective::Impact);
        let (f, r) = (pointed?, self.impact.as_mut()?);
        if r.select(&self.ws.item_ref(f).id) {
            // Also an external project's item, whose row focuses nothing.
            self.focus_only(f, false);
            return None;
        }
        let since = r.base.as_deref().unwrap_or("the last commit");
        let w = self.ws.snapshot().world();
        let name = w.member(f.project).map_or_else(String::new, |m| {
            tyr_core::refs::name(m.project, &m.project.items[f.item])
        });
        Some(match r.current() {
            Some(_) => {
                format!("{name} is not among the changes since {since}: the first one is shown")
            }
            None => format!("{name} is not among the changes since {since}: there are none"),
        })
    }

    /// Focus the item of the selected Impact row, when the project has it.
    pub(super) fn follow_impact(&mut self) {
        if let Some((_, Some(i))) = self.impact.as_ref().and_then(|r| r.current())
            && self.focus != Some(ItemRef::local(i))
        {
            self.focus_only(ItemRef::local(i), false);
        }
    }

    /// Compute Impact again (its base is HEAD unless one was chosen); without version
    /// control there is none.
    pub(super) fn recompute_impact(&mut self) {
        self.impact = self.has_vcs().then(|| {
            let old = self.impact.as_ref();
            let base = old.and_then(|r| r.base.clone());
            let mut r = Impact::compute(&self.ws, base, &self.scope_paths);
            // Keep the selection where it was, when that is still an item.
            if let Some(sel) = old.map(|o| o.selected)
                && matches!(r.rows.get(sel), Some(super::impact::Row::Item { .. }))
            {
                r.selected = sel;
            }
            r
        });
        if self.impact.is_none() && self.perspective == Perspective::Impact {
            self.perspective = Perspective::Browse;
        }
    }
}
