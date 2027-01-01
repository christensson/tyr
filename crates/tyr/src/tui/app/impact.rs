//! The keys of the Impact perspective, and the choice of the version it compares with.

use super::*;
use tyr_core::vcs::{Ref, RefKind};

/// The last row of the base picker `p`: what is typed, compared with as it stands, or the
/// way to type something.
pub(super) fn impact_base_typed(p: &mut Picker) {
    let typed = p.input.trim().to_string();
    if let Some(last) = p.options.last_mut() {
        (last.label, last.value) = match typed.is_empty() {
            true => ("  Type a branch, tag or commit…".into(), TYPE_BASE.into()),
            false => (format!("  Compare with `{typed}`"), typed),
        };
    }
}

/// The first characters of a commit's id, as lists show it.
fn short_commit(id: &str) -> &str {
    &id[..id.len().min(8)]
}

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
                if let Some(d) = r.document().cloned() {
                    return Some(self.open_changed_document(&d));
                }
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
                if let Some(d) = r.document().cloned() {
                    return Some(self.open_document_diff(&d, DiffView::new(None, versions)));
                }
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

    /// The versions the Impact can compare with: the last commit, this project's commits that
    /// changed items in its scope, not those that changed only another project's, the tags and the branches (each newest first), and last what is
    /// typed; the current one marked and selected.
    pub(super) fn base_options(&self) -> tyr_core::Result<Picker> {
        let log = tyr_core::api::history::log(
            &self.ws,
            &tyr_core::api::history::LogArgs {
                paths: self.scope_paths.clone(),
                limit: Some(BASE_COMMITS),
                own: true,
                ..Default::default()
            },
        )?;
        let model = &self.ws.project().model;
        let vcs = tyr_core::vcs::open(model, &model.root)?;
        // One that cannot be read leaves the commits to choose from.
        let (refs, below) = match vcs.refs() {
            Ok(refs) => (refs, None),
            Err(e) => (Vec::new(), Some(format!("no tags and branches: {e}"))),
        };
        // A list without commits says that there is none, and how far that was looked for.
        let none = log.commits.is_empty().then(|| match log.next {
            Some(_) => format!(
                "no commit changed an item here in the last {} looked at",
                log.looked_at
            ),
            None => "no commit changed an item here".into(),
        });
        let below = match (none, below) {
            (Some(a), Some(b)) => Some(format!("{a}; {b}")),
            (a, b) => a.or(b),
        };
        let base = self.impact.as_ref().and_then(|r| r.base.clone());
        // The base is a tag or branch (as chosen, else by its name, a tag before a branch, as
        // git reads one), else a commit by the start of its id.
        let base_ref = base.as_ref().and_then(|b| {
            let tag = |r: &&Ref| r.name == *b && r.kind == RefKind::Tag;
            (refs.iter().find(|r| r.rev == *b))
                .or_else(|| refs.iter().find(tag))
                .or_else(|| refs.iter().find(|r| r.name == *b))
        });
        let is_base = |id: &str| {
            base_ref.is_none() && base.as_ref().is_some_and(|b| id.starts_with(b.as_str()))
        };
        let row = |text: &str, here: bool| match here {
            true => format!("● {text}  (now)"),
            false => format!("  {text}"),
        };
        let mut names = Vec::new();
        let mut headers = Vec::new();
        let mut options = vec![Opt {
            aside: String::new(),
            names: Vec::new(),
            label: row("the last commit", base.is_none()),
            search: format!("the last commit {}", vcs.head()),
            value: String::new(),
        }];
        names.push(Named {
            option: 0,
            name: vcs.head().into(),
            said: "the last commit".into(),
            only_typed: false,
        });
        if !log.commits.is_empty() {
            headers.push((options.len(), "Commits".to_string()));
        }
        for c in &log.commits {
            let id = short_commit(&c.commit.id);
            let date = &c.commit.date[..c.commit.date.len().min(10)];
            let n = c.changed.len();
            let text = format!(
                "{id}  {date}  {}  {}  {n} item{}",
                c.commit.summary,
                c.commit.author,
                if n == 1 { "" } else { "s" }
            );
            names.push(Named {
                option: options.len(),
                name: id.to_string(),
                said: id.to_string(),
                only_typed: false,
            });
            options.push(Opt {
                aside: String::new(),
                names: Vec::new(),
                label: row(&text, is_base(&c.commit.id)),
                search: text,
                value: id.to_string(),
            });
        }
        for (kind, title) in [(RefKind::Tag, "Tags"), (RefKind::Branch, "Branches")] {
            let of: Vec<_> = refs.iter().filter(|r| r.kind == kind).collect();
            match of.len() {
                0 => {}
                n if n > BASE_REFS => headers.push((
                    options.len(),
                    format!("{title}: the newest {BASE_REFS} of {n}, type to find any"),
                )),
                _ => headers.push((options.len(), title.to_string())),
            }
            for (k, r) in of.into_iter().enumerate() {
                let (kind, id) = (kind.name(), short_commit(&r.commit));
                let date = &r.date[..r.date.len().min(10)];
                names.push(Named {
                    option: options.len(),
                    name: r.name.clone(),
                    said: format!("{} ({kind}, {id})", r.name),
                    only_typed: k >= BASE_REFS,
                });
                options.push(Opt {
                    aside: String::new(),
                    names: Vec::new(),
                    label: row(
                        &format!("{kind:<6}  {}  {date}  {id}", r.name),
                        base_ref.is_some_and(|b| std::ptr::eq(b, r)),
                    ),
                    search: format!("{} {kind}", r.name),
                    value: r.rev.clone(),
                });
            }
        }
        options.push(Opt::new("", ""));
        let mut p = Picker::new(BASE_TITLE, options);
        (p.headers, p.keep_last) = (headers, true);
        p.typed.names = names;
        p.typed.below = below;
        // A name or an id typed that is none of them is no other one, but the last row's.
        p.typed.as_typed = true;
        p.refilter();
        impact_base_typed(&mut p);
        let now = |&i: &usize| p.options[i].label.starts_with('●');
        p.selected = p.filtered.iter().position(now).unwrap_or(0);
        Ok(p)
    }

    #[cfg(test)]
    pub(in crate::tui) fn set_base_for_test(&mut self, base: &str) {
        self.set_impact_base(Some(base.into())).unwrap();
    }

    /// Use the version chosen in the base picker, which stays open with one that is refused.
    pub(super) fn choose_base(&mut self, p: Picker) {
        let Some(o) = p.current() else {
            self.mode = Mode::BasePicker(p);
            return;
        };
        if o.value == TYPE_BASE {
            self.type_base();
            return;
        }
        let said = (p.filtered.get(p.selected))
            .and_then(|&i| p.named(i))
            .map(|n| n.said.clone());
        let base = Some(o.value.clone()).filter(|v| !v.is_empty());
        self.status = match self.set_impact_base(base) {
            Ok(changed) => match said {
                Some(name) => format!("{changed} {name}"),
                None => format!("{changed} {}", o.value),
            },
            Err(e) => {
                self.mode = Mode::BasePicker(p);
                format!("error: {e:#}")
            }
        };
    }

    /// Ask for a version to compare with, typed in.
    pub(super) fn type_base(&mut self) {
        let mut w = Wizard::new(WizardKind::ImpactBase, String::new());
        self.ask(
            &mut w,
            Prompt::Input(Input {
                title: "Impact: changes since".into(),
                hint: "a branch, tag or commit; empty: the last commit".into(),
                value: self
                    .impact
                    .as_ref()
                    .and_then(|r| r.base.clone())
                    .unwrap_or_default(),
            }),
        );
        self.mode = Mode::Wizard(Box::new(w));
    }

    /// Compare the Impact with `base` (the last commit when `None`): `3 items changed
    /// since`. On failure the Impact stays as it was.
    pub(in crate::tui) fn set_impact_base(&mut self, base: Option<String>) -> Result<String> {
        let r = Impact::compute(&self.ws, base, &self.scope_paths);
        if let Some(e) = &r.error {
            anyhow::bail!("{e}");
        }
        let n = r.changes();
        self.impact = Some(r);
        self.follow_impact();
        let s = if n == 1 { "" } else { "s" };
        Ok(format!("{n} item{s} changed since"))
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
        if r.select(f) {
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

    /// Focus the item of the selected Impact row, here or in another project, when it is
    /// still there.
    pub(super) fn follow_impact(&mut self) {
        if let Some((_, Some(r))) = self.impact.as_ref().and_then(|r| r.current())
            && self.focus != Some(r)
        {
            self.focus_only(r, false);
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
