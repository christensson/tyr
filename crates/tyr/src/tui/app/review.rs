use super::*;

impl App {
    /// Open the Review perspective (`4`): the links to review, as they were left when it
    /// was open before, else from the first.
    pub(super) fn open_review(&mut self) -> Action {
        if !self.reviews_links() {
            self.status = NO_REVIEW.into();
            return Action::None;
        }
        self.perspective = Perspective::Review;
        // As the Log: the list stays hidden where the tree is (under 120 columns at start).
        let list = self.tree.visible;
        // The focused item's link (SW-TUI-15).
        let want = self.focused_id();
        match &mut self.rev {
            Some(r) => {
                if r.loading {
                    r.want = want;
                } else if let Some(id) = want {
                    r.select_item(&id);
                }
                r.pane = if list {
                    super::review::Pane::List
                } else {
                    super::review::Pane::Item
                };
                self.follow_review();
                if self.review().is_some_and(ReviewView::pending) {
                    return Action::Load;
                }
                Action::None
            }
            None => {
                let mut r = ReviewView::new();
                r.want = want;
                if !list {
                    r.pane = super::review::Pane::Item;
                }
                self.rev = Some(r);
                self.status = "reading links to review…".into();
                Action::Load
            }
        }
    }

    /// Keys of the Review perspective: `None` for keys it leaves to browsing.
    pub(super) fn review_key(&mut self, key: KeyEvent) -> Option<Action> {
        use super::review::Pane as RevPane;
        let visible = self.tree.visible;
        let r = self.rev.as_mut()?;
        let page = 10;
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => {
                let mut order = vec![RevPane::Item, RevPane::Diff];
                if visible {
                    order.insert(0, RevPane::List);
                }
                let at = order.iter().position(|p| *p == r.pane).unwrap_or(0);
                let n = order.len();
                let next = if key.code == KeyCode::Tab {
                    (at + 1) % n
                } else {
                    (at + n - 1) % n
                };
                r.pane = order[next];
                return Some(Action::None);
            }
            KeyCode::Char('t') => {
                self.tree.visible = !visible;
                r.pane = match (visible, r.pane) {
                    (true, RevPane::List) => RevPane::Item,
                    (true, pane) => pane,
                    (false, _) => RevPane::List,
                };
                return Some(Action::None);
            }
            KeyCode::Char('R') => return Some(self.review_one()),
            KeyCode::Enter => return Some(self.go_to_reviewed()),
            KeyCode::Char('d') => return Some(self.review_log()),
            // The text rendered or plain, in the item pane, the target and the diff.
            KeyCode::Char('v') if r.diff.is_none() => {
                self.rendered = !self.rendered;
                self.status = if self.rendered {
                    "text: rendered"
                } else {
                    "text: plain"
                }
                .into();
                return Some(Action::None);
            }
            _ => {}
        }
        match &mut r.diff {
            Some(d) => {
                if let Some(action) = diff_key(d, &mut self.rendered, &mut self.status, key) {
                    return Some(action);
                }
            }
            None => {
                if let KeyCode::Char('s' | 'n' | 'N') = key.code {
                    let r = self.rev.as_ref()?;
                    self.status = match r.no_diff_reason() {
                        Some(_) => "no change to compare: the target is shown as it is now".into(),
                        None => "no link selected".into(),
                    };
                    return Some(Action::None);
                }
            }
        }
        let r = self.rev.as_mut()?;
        let step = match (r.pane, key.code) {
            (RevPane::List, KeyCode::Up | KeyCode::Char('k')) => Some(-1),
            (RevPane::List, KeyCode::Down | KeyCode::Char('j')) => Some(1),
            (RevPane::List, KeyCode::PageUp) => Some(-page),
            (RevPane::List, KeyCode::PageDown) => Some(page),
            (RevPane::List, KeyCode::Home | KeyCode::Char('g')) => Some(-(r.rows.len() as isize)),
            (RevPane::List, KeyCode::End | KeyCode::Char('G')) => Some(r.rows.len() as isize),
            _ => None,
        };
        if let Some(by) = step {
            if r.step(by) {
                self.follow_review();
                return Some(Action::Load);
            }
            return Some(Action::None);
        }
        let (scroll, max) = match (r.pane, &mut r.diff) {
            (RevPane::Diff, Some(d)) => {
                diff_scroll_key(d, key);
                return none_or_swallow(key);
            }
            (RevPane::Diff, None) => (&mut r.target_scroll, r.target_max.get()),
            _ => (&mut r.item_scroll, r.item_max.get()),
        };
        if r.pane != RevPane::List {
            match key.code {
                KeyCode::Up | KeyCode::Char('k') => *scroll = (*scroll).min(max).saturating_sub(1),
                KeyCode::Down | KeyCode::Char('j') => *scroll = scroll.saturating_add(1).min(max),
                KeyCode::PageUp => *scroll = (*scroll).min(max).saturating_sub(page as u16),
                KeyCode::PageDown => *scroll = scroll.saturating_add(page as u16).min(max),
                KeyCode::Home | KeyCode::Char('g') => *scroll = 0,
                KeyCode::End | KeyCode::Char('G') => *scroll = max,
                _ => {}
            }
        }
        none_or_swallow(key)
    }

    /// Mark the selected link reviewed (`R`), as `tyr review ITEM --to TARGET --link TYPE`
    /// does, and move to the next one.
    fn review_one(&mut self) -> Action {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return Action::None;
        }
        let Some(r) = &self.rev else {
            return Action::None;
        };
        let Some(l) = r.current().cloned() else {
            self.status = "nothing to review".into();
            return Action::None;
        };
        let before = r.links.len();
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![l.item.id.clone()],
            link_type: Some(l.link_type.clone()),
            to: Some(l.target.id.clone()),
            list: false,
        };
        let done = self.locked(|app| {
            tyr_core::api::review::run(&mut app.ws, &args).map_err(anyhow::Error::from)
        });
        let what = format!(
            "{} {} → {}",
            super::review::name(&l.item),
            l.link_type,
            super::review::name(&l.target)
        );
        let msg = match done {
            Ok(d) => with_findings(
                match before.saturating_sub(d.links.len()) {
                    0 => format!("reviewed {what}; nothing left to review"),
                    1 => format!("reviewed {what}; 1 left"),
                    n => format!("reviewed {what}; {n} left"),
                },
                &d.findings,
            ),
            Err(e) => format!("{what}: {e:#}"),
        };
        self.status = self.after_write(msg);
        Action::Load
    }

    /// Go to the item the selected link is written in, in the Browse perspective (`Enter`).
    fn go_to_reviewed(&mut self) -> Action {
        let Some(l) = self.rev.as_ref().and_then(|r| r.current()) else {
            self.status = "no link selected".into();
            return Action::None;
        };
        let (id, name) = (l.item.id.clone(), super::review::name(&l.item));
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

    /// The selected link's target in the Log perspective (`d`), with the version it was
    /// reviewed against marked, when that is known. A target of another project has its
    /// history there, when it has one (`review --list` says whether: `history`), whatever
    /// this project's version control.
    fn review_log(&mut self) -> Action {
        let Some(l) = self.rev.as_ref().and_then(|r| r.current()).cloned() else {
            self.status = "no link selected".into();
            return Action::None;
        };
        if let Some(f) = self.by_id(&l.target.id).filter(|f| !f.is_local()) {
            self.status = match l.history {
                Some(true) => self.elsewhere(f),
                // As the core reads it: not known to have one.
                _ => {
                    let sum = self.ws.summary_ref(f);
                    format!(
                        "{} has no history: project {} has no version control",
                        sum.key.unwrap_or(sum.short_id),
                        sum.project.unwrap_or_default()
                    )
                }
            };
            return Action::None;
        }
        if !self.has_vcs() {
            self.status = NO_LOG.into();
            return Action::None;
        }
        let id = l.target.id.clone();
        let (versions, match_rows) = match &l.reviewed_version {
            Some(c) => (
                Versions::Range {
                    base: c.id.clone(),
                    head: None,
                },
                true,
            ),
            None => (Versions::WorkingTree, false),
        };
        let diff = DiffView::new(Some(id.clone()), versions);
        self.open_history(Subject::Item(id.clone()), Some(id), diff, match_rows, false)
    }

    /// Whether the model reviews links: some link type has `review: true`.
    pub fn reviews_links(&self) -> bool {
        !self.ws.project().model.reviewed_types().is_empty()
    }

    /// How many links of the project need review: suspect or unreviewed, as `tyr review
    /// --list` lists them.
    pub(super) fn count_to_review(&self) -> usize {
        if !self.reviews_links() {
            return 0;
        }
        let w = self.ws.snapshot().world();
        let p = self.ws.project();
        (0..p.items.len())
            .filter(|&i| self.scope.contains(&p.items[i].file))
            .map(|i| {
                let r = ItemRef::local(i);
                let mut edges: Vec<_> = w.edges(r).into_iter().filter(|e| e.outgoing).collect();
                edges.sort_by_key(|e| e.link);
                edges.dedup_by_key(|e| e.link);
                edges
                    .iter()
                    .filter(|e| tyr_core::review::edge_word(&w, r, e).is_some())
                    .count()
            })
            .sum()
    }

    /// How many links written in `r` are suspect, and how many unreviewed.
    pub fn link_reviews(&self, r: ItemRef) -> (usize, usize) {
        let w = self.ws.snapshot().world();
        let (mut suspect, mut unreviewed) = (0, 0);
        for e in w.edges(r).iter().filter(|e| e.outgoing) {
            match tyr_core::review::edge_word(&w, r, e) {
                Some("suspect") => suspect += 1,
                Some(_) => unreviewed += 1,
                None => {}
            }
        }
        (suspect, unreviewed)
    }

    /// Where the open document (in Document) shows `r` without holding it: named in a
    /// list or table, or found by its query. None when the document holds it, or shows it
    /// not at all.
    pub(super) fn shown_in_doc(&self, r: ItemRef) -> Option<DocShown> {
        if self.perspective != Perspective::Document {
            return None;
        }
        let v = self.doc.as_ref()?;
        let snap = self.ws.snapshot();
        let w = snap.world();
        let p = &w.member(v.project)?.project;
        // Whether a reference in list `li` names `r`.
        let names = |li: usize| {
            (p.refs.iter()).any(|rf| {
                rf.list == Some(li)
                    && matches!(
                        tyr_core::refs::target_in(&w, v.project, &rf.target, rf.project.as_deref()),
                        tyr_core::refs::Target::Found { item, .. } if item == r
                    )
            })
        };
        let shown = |li: usize, table: bool, named: bool| {
            Some(DocShown {
                project: v.project,
                file: v.doc.file.clone(),
                line: p.lists[li].line,
                table,
                named,
                written: tyr_core::refs::written_in(p, li),
            })
        };
        use tyr_core::api::document::Part;
        for part in &v.doc.parts {
            match part {
                Part::Item { index } if v.project == r.project && *index == r.item => {
                    return None;
                }
                Part::Listed { r: x } if v.listed_item(*x) == Some(r) => {
                    return shown(p.refs[*x].list?, false, true);
                }
                Part::Found { q, item } if *item == r => {
                    let li = p.queries[*q].list;
                    return shown(li, false, names(li));
                }
                Part::Table { li, rows } if super::document::table_items(rows).any(|t| t == r) => {
                    return shown(*li, true, names(*li));
                }
                _ => {}
            }
        }
        None
    }

    /// Take the focused item out of the open document's list or table (`space d`), as
    /// `tyr ref FILE ITEM --remove --line N` does; a list or table its query fills is
    /// removed whole, as `tyr ref FILE --remove --line N` does, after asking.
    pub(super) fn remove_from_doc(&mut self) {
        let Some(shown) = self.focus.and_then(|f| self.shown_in_doc(f)) else {
            return;
        };
        if !shown.named {
            return self.start(WizardKind::RemoveList);
        }
        let done = self.locked(Self::remove_shown);
        let msg = done.unwrap_or_else(|e| format!("{e:#}"));
        self.status = self.after_write(msg);
    }

    /// The removal [`App::remove_from_doc`] chose, under the write lock: what it did.
    pub(super) fn remove_shown(&mut self) -> Result<String> {
        let Some(f) = self.focus else {
            anyhow::bail!("no item in focus");
        };
        let Some(shown) = self.shown_in_doc(f) else {
            anyhow::bail!("the document no longer shows it");
        };
        let id = self.ws.item_ref(f).id.clone();
        let args = tyr_core::api::reference::RefArgs {
            from: shown.file.clone(),
            to: if shown.named { vec![id] } else { Vec::new() },
            remove: true,
            line: Some(shown.line),
            ..Default::default()
        };
        let r = tyr_core::api::reference::run(&mut self.ws, &args)?;
        self.reload_written()?;
        let (refs, lists) = r.removed.map_or((0, 0), |x| (x.refs, x.lists));
        let kind = if shown.table { "table" } else { "list" };
        let what = match (shown.named, lists) {
            (false, _) => format!("a {kind}"),
            (true, 0) => format!("{refs} reference{}", if refs == 1 { "" } else { "s" }),
            (true, _) => format!("a {kind} it emptied"),
        };
        // The item left the document: the document stays open, as one opened while the
        // focus is elsewhere.
        let open = self.doc.as_ref().is_some_and(|d| d.doc.file == shown.file);
        if (open || self.open_doc(shown.project, &shown.file))
            && let Some(d) = &mut self.doc
        {
            d.shown = Some(f);
            d.kept = true;
        }
        Ok(with_findings(
            format!("removed {what} from {}", shown.file),
            &r.findings,
        ))
    }

    /// Mark the focused item's links reviewed, as `tyr review ITEM` does.
    pub(super) fn review_links(&mut self) {
        let Some(id) = self.focused_id() else {
            return;
        };
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![id],
            ..Default::default()
        };
        let done = self.locked(|app| {
            tyr_core::api::review::run(&mut app.ws, &args).map_err(anyhow::Error::from)
        });
        let msg = match done {
            Ok(r) => {
                let n = r.links.len();
                let name = r.links.first().map(|l| l.item.name()).unwrap_or_default();
                let done = match n {
                    0 => "nothing to review".to_string(),
                    1 => format!("reviewed 1 link of {name}"),
                    n => format!("reviewed {n} links of {name}"),
                };
                let told = match r.skipped.first() {
                    // As `tyr review` says it: the link is retargeted or removed instead.
                    Some(k) => format!(
                        "{done}; not reviewed: {} → {}: {}{}",
                        k.link_type,
                        k.target.name(),
                        k.reason,
                        match r.skipped.len() {
                            1 => String::new(),
                            n => format!(", and {} more (`tyr review --list`)", n - 1),
                        }
                    ),
                    None => done,
                };
                with_findings(told, &r.findings)
            }
            Err(e) => format!("{e:#}"),
        };
        self.status = self.after_write(msg);
    }
}
