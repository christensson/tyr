//! The keys of the Review perspective, and links marked as reviewed.

use super::*;
use tyr_core::api::review::{undo, when};

/// What tells link `l` from every other.
fn judged(l: &tyr_core::api::review::ReviewLink) -> Judged {
    (l.item.id.clone(), l.link_type.clone(), l.target.id.clone())
}

impl App {
    /// Open the Review perspective (`4`): the links to review, as they were left when it
    /// was open before, else from the first.
    pub(super) fn open_review(&mut self) -> Action {
        if !self.reviews_links() {
            self.status = NO_REVIEW.into();
            return Action::None;
        }
        self.perspective = Perspective::Review;
        // The focused item's link (SW-TUI-15).
        let want = self.focused_id();
        match &mut self.rev {
            Some(r) => {
                // Still the item focused beside the group selected: that stays.
                let want = want.filter(|id| r.beside_group.as_ref() != Some(id));
                if r.loading {
                    r.want = want;
                } else if let Some(id) = want {
                    r.select_item(&id);
                }
                r.pane = if r.list {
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
                self.rev = Some(r);
                self.status = "reading links to review…".into();
                Action::Load
            }
        }
    }

    /// Keys of the Review perspective: `None` for keys it leaves to browsing.
    pub(super) fn review_key(&mut self, key: KeyEvent) -> Option<Action> {
        use super::review::Pane as RevPane;
        let r = self.rev.as_mut()?;
        // The user is at work on what is selected.
        r.touched = true;
        // Pressed for what stood there before a rescan.
        if matches!(key.code, KeyCode::Char('R' | 'x')) && std::mem::take(&mut r.moved) {
            let key = if key.code == KeyCode::Char('R') {
                "R"
            } else {
                "x"
            };
            self.status = tyr_core::api::review::another_selected(key);
            return Some(Action::None);
        }
        if let Some(k) = r.small()
            && let Some(done) = self.group_key(k, key)
        {
            self.follow_review();
            return Some(done);
        }
        let r = self.rev.as_mut()?;
        let visible = r.list;
        let page = 10;
        match key.code {
            KeyCode::Tab | KeyCode::BackTab => {
                let mut order = match r.small() {
                    Some(_) => vec![RevPane::Diff],
                    None => vec![RevPane::Item, RevPane::Diff],
                };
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
                r.list = !visible;
                r.pane = match (visible, r.pane) {
                    (true, RevPane::List) => RevPane::Item,
                    (true, pane) => pane,
                    (false, _) => RevPane::List,
                };
                return Some(Action::None);
            }
            KeyCode::Char('R') => {
                return Some(self.review_one());
            }
            KeyCode::Char('U') => return Some(self.take_back()),
            KeyCode::Char('f') => return Some(self.open_narrow()),
            KeyCode::Char('F') => return Some(self.widen()),
            KeyCode::Left | KeyCode::Char('h') if r.pane == RevPane::List => {
                if r.out_of_group() {
                    self.follow_review();
                }
                return Some(Action::None);
            }
            KeyCode::Char('x') => {
                return Some(self.open_no());
            }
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
        let pane = match r.small() {
            Some(_) if r.pane == RevPane::Item => RevPane::Diff,
            _ => r.pane,
        };
        let (scroll, max) = match (pane, &mut r.diff) {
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
                KeyCode::PageUp => *scroll = (*scroll).min(max).saturating_sub(page as usize),
                KeyCode::PageDown => *scroll = scroll.saturating_add(page as usize).min(max),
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
        let Some(r) = &mut self.rev else {
            return Action::None;
        };
        let Some(l) = r.current().cloned() else {
            self.status = "nothing to review".into();
            return Action::None;
        };
        if let Some(name) = r.take_reworded() {
            self.status = tyr_core::api::review::changed_shown(&name);
            return Action::Load;
        }
        // Moved to with no time to read it: nothing of it was shown.
        let read = match r.target_hash.clone() {
            Some(Ok(read)) => vec![read, r.item_read.clone()],
            Some(Err(e)) => {
                self.status = e;
                return Action::None;
            }
            None => {
                self.status = tyr_core::api::review::STILL_READING.into();
                return Action::Load;
            }
        };
        let before = r.links.len();
        let args = tyr_core::api::review::ReviewArgs {
            items: vec![l.item.id.clone()],
            link_type: Some(l.link_type.clone()),
            to: Some(super::review::target(&l)),
            reviewed_version: false,
            ..Default::default()
        };
        let done = self.locked(&Seen::Hash(read), |app, read| {
            let mut read = read.into_iter();
            let args = tyr_core::api::review::ReviewArgs {
                expected: read.next(),
                expected_item: read.next(),
                ..args
            };
            let d = tyr_core::api::review::run(&mut app.ws, &args)?;
            app.marks_made.push(undo::made(&d.links));
            Ok(d)
        });
        let what = format!(
            "{} {} → {}",
            super::review::name(&l.item),
            l.link_type,
            super::review::name(&l.target)
        );
        let msg = match done {
            // Another writer reviewed it, or took it out, since the list was read.
            Ok(d) if d.links.is_empty() => {
                self.not_waiting(&l.item.id, &l.link_type, &super::review::target(&l))
            }
            Ok(d) => {
                self.marked += d.links.len();
                let left =
                    tyr_core::api::review::still_waiting(before.saturating_sub(d.links.len()));
                let said = format!("reviewed {what}; {left}; {}", undo::TAKES_BACK);
                with_findings(said, &d.findings)
            }
            Err(e) => {
                let refused = e.downcast_ref::<tyr_core::Error>();
                let (kind, message) = refused.map_or(("", ""), |e| (e.kind.name(), &e.message));
                let to = super::review::target(&l);
                let name = super::review::name(&l.target);
                let said = tyr_core::api::review::changed_while_read(&name, kind, message);
                // Found as the write began, and said now: not once more.
                if let (Some(r), Some(_)) = (&mut self.rev, &said) {
                    r.reworded = None;
                }
                match said {
                    // Changed back to what was reviewed, or gone: nothing to look at again.
                    Some(_) if !self.listed_in_review(&l.item.id, &l.link_type, &to) => {
                        self.not_waiting(&l.item.id, &l.link_type, &to)
                    }
                    Some(said) => said,
                    None => format!("{what}: {e:#}"),
                }
            }
        };
        self.status = self.after_write(msg);
        Action::Load
    }

    /// Take the last mark made here back (`U`), a group's whole, and select its link: what the
    /// files hold of it decides, not what was written then.
    fn take_back(&mut self) -> Action {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return Action::None;
        }
        let Some(made) = self.marks_made.last().cloned() else {
            self.status = undo::NONE_LEFT.into();
            return Action::None;
        };
        let seen = Seen::NotAsked("the files must hold the mark made here");
        let done = self.locked(&seen, |app, _| {
            let d = tyr_core::api::review::run(&mut app.ws, &undo::args(made.clone()))?;
            app.marks_made.forget(&made);
            Ok(d)
        });
        let msg = match done {
            Ok(d) => {
                self.marked = self.marked.saturating_sub(made.len());
                if let Some(r) = &mut self.rev {
                    r.want_back = d.links.iter().map(super::review::key).collect();
                }
                // That the link waits is all the check finds, and is said.
                undo::taken_back(&d.links)
            }
            Err(e) => match e.downcast_ref::<tyr_core::Error>() {
                Some(e) if undo::for_good(e.kind.name()) => {
                    self.marks_made.given_up(&made, &e.message)
                }
                _ => format!("{e:#}"),
            },
        };
        self.status = self.after_write(msg);
        Action::Load
    }

    /// The other answer (`x`): what there is to do about the selected link when it does not
    /// hold. Each entry is an action that exists; where nothing may be written, only going on.
    fn open_no(&mut self) -> Action {
        use tyr_core::api::review::card::{ANSWERS, Answer};
        // After a write the list is read again, and the link it leaves selected is another.
        if self.rev.as_ref().is_some_and(|r| r.loading) {
            self.status = tyr_core::api::review::STILL_READING.into();
            return Action::Load;
        }
        let Some(l) = self.rev.as_ref().and_then(|r| r.current()).cloned() else {
            self.status = "nothing to review".into();
            return Action::None;
        };
        let (item, to) = (super::review::name(&l.item), super::review::name(&l.target));
        let blocked = |a: Answer| match a {
            Answer::Leave => None,
            Answer::Title => self.focus.and_then(|f| self.title_blocked(f)),
            Answer::Text | Answer::Point | Answer::Unlink => self.write_blocked(),
            Answer::Target if self.ws.access() == tyr_core::api::Access::ReadOnly => {
                Some(self.read_only())
            }
            Answer::Target => (l.target.project.as_deref()).map(|p| self.change_elsewhere(p)),
        };
        let items: Vec<MenuItem> = (ANSWERS.iter())
            .map(|&a| MenuItem {
                on: None,
                key: a.key(),
                label: a.words(&item, &to, l.state == "suspect"),
                blocked: blocked(a),
            })
            .collect();
        self.mode = Mode::Actions(ActionsMenu {
            title: format!("No: {item} {} → {to}", l.link_type),
            selected: items.iter().position(|i| i.blocked.is_none()).unwrap_or(0),
            items,
            many: false,
            no: Some(Judging::Link(judged(&l))),
        });
        Action::None
    }

    /// Do what answer `c` of [`App::open_no`] says of `link`, the one it was asked of.
    pub(super) fn answer_no(&mut self, c: char, link: &Judged) -> Action {
        use tyr_core::api::review::card::{ANSWERS, Answer};
        let answer = ANSWERS.into_iter().find(|a| a.key() == c);
        let (Some(answer), Some(l)) =
            (answer, self.rev.as_ref().and_then(|r| r.current()).cloned())
        else {
            self.status = "no link is selected now: choose one, then x".into();
            return Action::None;
        };
        if judged(&l) != *link {
            self.status = "another link is selected now: x again answers for it".into();
            return Action::None;
        }
        match answer {
            Answer::Title => self.start(WizardKind::Title),
            Answer::Text => return self.edit_selected(),
            // Its own actions, in Browse, where it is the item looked at; Esc comes back.
            Answer::Target => {
                let Some(t) = self.by_id(&l.target.id) else {
                    return Action::None;
                };
                self.set_focus_ref(t, true);
                let action = self.set_perspective(Perspective::Browse);
                self.open_actions();
                return action;
            }
            Answer::Point => self.start_point(&l.link_type, &super::review::target(&l)),
            Answer::Unlink => {
                self.start(WizardKind::Unlink);
                self.choose_link(&l.link_type, &l.target.id);
            }
            Answer::Leave => return self.leave_link(&l),
        }
        Action::None
    }

    /// Select the link of type `ty` to `target` in the question which link to remove, so that
    /// Enter answers with the one judged.
    fn choose_link(&mut self, ty: &str, target: &str) {
        let same = |value: &str| {
            let Some((t, to)) = value.split_once('\t') else {
                return false;
            };
            t == ty && (self.ws.resolve_any(to)).is_ok_and(|r| self.ws.item_ref(r).id == target)
        };
        let at = match &self.mode {
            Mode::Wizard(w) => match &w.prompt {
                Prompt::Pick(p) => (p.filtered.iter()).position(|&i| same(&p.options[i].value)),
                _ => None,
            },
            _ => None,
        };
        if let (Some(at), Mode::Wizard(w)) = (at, &mut self.mode)
            && let Prompt::Pick(p) = &mut w.prompt
        {
            (p.selected, p.unchosen) = (at, false);
        }
    }

    /// Leave link `l` as it is, writing nothing, and go to the next one.
    fn leave_link(&mut self, l: &tyr_core::api::review::ReviewLink) -> Action {
        let link = format!(
            "{} {} → {}",
            super::review::name(&l.item),
            l.link_type,
            super::review::name(&l.target)
        );
        let moved = self.rev.as_mut().is_some_and(|r| r.step(1));
        self.status = tyr_core::api::review::card::left(&link, &l.state, !moved);
        if !moved {
            return Action::None;
        }
        self.follow_review();
        Action::Load
    }

    /// What to say of the link of type `ty` from `item` to `target` that is not among those
    /// to review.
    pub(super) fn not_waiting(&self, item: &str, ty: &str, target: &str) -> String {
        let (a, b) = (self.ws.resolve_any(item), self.ws.resolve_any(target));
        let name = |r: &tyr_core::Result<ItemRef>, given: &str| match r {
            Ok(r) => self.ws.summary_ref(*r).name(),
            Err(_) => given.to_string(),
        };
        let link = format!("{} {ty} → {}", name(&a, item), name(&b, target));
        let w = self.ws.snapshot().world();
        let waits = match (a, b) {
            (Ok(a), Ok(b)) => tyr_core::api::review::waits(&w, a, ty, b),
            _ => None,
        };
        match waits {
            // Not listed here: written in another project, or outside the paths shown.
            Some(true) => format!("{link} waits for review, but not among the items shown here"),
            there => tyr_core::api::review::not_waiting(&link, there.is_some()),
        }
    }

    /// Whether the link of type `ty` from `item` to `target` is among those Review lists: it
    /// waits, and is written in an item of this project and of the paths shown.
    pub(super) fn listed_in_review(&self, item: &str, ty: &str, target: &str) -> bool {
        let (Ok(a), Ok(b)) = (self.ws.resolve_any(item), self.ws.resolve_any(target)) else {
            return false;
        };
        let w = self.ws.snapshot().world();
        a.is_local()
            && self.scope.contains(&self.ws.item_ref(a).file)
            && tyr_core::api::review::waits(&w, a, ty, b) == Some(true)
    }

    /// Show `item` in Browse with its link of type `ty` to `target` selected, where it has
    /// one: a link pointed at that does not wait for review.
    pub(super) fn link_in_browse(&mut self, item: &str, ty: &str, target: &str) -> Action {
        if let Ok(r) = self.ws.resolve_any(item) {
            self.set_focus_ref(r, true);
        }
        let action = self.set_perspective(Perspective::Browse);
        let Ok(t) = self.ws.resolve_any(target) else {
            return action;
        };
        let at = |l: &[Entry]| (l.iter()).position(|e| e.outgoing && e.link == ty && e.item == t);
        if let Some(k) = at(&self.up) {
            (self.active, self.sel_up) = (Side::Up, k);
        } else if let Some(k) = at(&self.down) {
            (self.active, self.sel_down) = (Side::Down, k);
        } else {
            return action;
        }
        self.pane = Pane::Lists;
        action
    }

    /// Show the link of type `ty` from `item` to `target` selected in Review; one that is
    /// not listed there in Browse, with what to say of it. Never another link in its place,
    /// ready to be marked.
    pub(in crate::tui) fn open_in_review(
        &mut self,
        item: &str,
        ty: &str,
        target: &str,
    ) -> (Action, Option<String>) {
        if !self.listed_in_review(item, ty, target) {
            let note = self.not_waiting(item, ty, target);
            return (self.link_in_browse(item, ty, target), Some(note));
        }
        let id = |app: &App, name: &str| match app.ws.resolve_any(name) {
            Ok(r) => app.ws.item_ref(r).id.clone(),
            Err(_) => name.to_string(),
        };
        let link = (id(self, item), ty.to_string(), id(self, target));
        self.set_perspective(Perspective::Review);
        if let Some(rv) = &mut self.rev {
            // Read again when the list shown does not have it yet, or not narrowed as it is.
            if rv.loading || !rv.select_link(&link.0, &link.1, &link.2) {
                rv.narrow = None;
                rv.loading = true;
                rv.want_link = Some(link);
            }
        }
        self.follow_review();
        (Action::Load, None)
    }

    /// Go to the item the selected link is written in, in the Browse perspective (`Enter`).
    fn go_to_reviewed(&mut self) -> Action {
        // Nothing waits: what is reviewed, and when.
        if self.rev.as_ref().is_some_and(ReviewView::none_waits) {
            return self.ask_when(None);
        }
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

    /// Read the links whose review stands, of an item or of the project, and list them with the
    /// commit that recorded each (`space` `W`, `Enter` in an empty Review). Read by
    /// [`App::load`], once this is said: it reads the history.
    pub(super) fn ask_when(&mut self, item: Option<ItemRef>) -> Action {
        let w = self.ws.snapshot().world();
        self.when = Some(item.map(|r| {
            let at = tyr_core::refs::address(&w, r);
            at.strip_prefix("tyr:").unwrap_or(&at).to_string()
        }));
        self.status = when::READING.into();
        Action::Load
    }

    pub(super) fn read_when(&mut self, item: Option<&str>) {
        let once = tyr_core::vcs::once();
        let read = when::reviewed(&self.ws, item);
        drop(once);
        let r = match read {
            Ok(r) if !r.links.is_empty() => r,
            Ok(r) => return self.status = r.heading,
            Err(e) => return self.status = e.message,
        };
        self.status.clear();
        let mut options: Vec<Opt> = (r.links.iter())
            .map(|l| {
                // The row goes to the other end, of a link of the project to the item it is
                // written in.
                let (label, other) = match (item, l.to_it) {
                    (Some(_), true) => {
                        (format!("{} ← {}", l.link_type, l.item.full_name()), &l.item)
                    }
                    (Some(_), false) => {
                        let to = l.target.full_name();
                        (format!("{} → {to}", l.link_type), &l.target)
                    }
                    (None, _) => {
                        let (from, to) = (l.item.full_name(), l.target.full_name());
                        (format!("{from} {} → {to}", l.link_type), &l.item)
                    }
                };
                let at = match &other.project {
                    Some(p) => format!("tyr-show:{p}:{}", other.id),
                    None => format!("tyr-show:{}", other.id),
                };
                Opt::new(format!("{label}  {}  {}", l.when, other.title), at)
            })
            .collect();
        if let Some(more) = r.more {
            // No link: choosing it says where the rest is.
            options.push(Opt::new(more.clone(), format!("tyr-none:{more}")));
        }
        let mut p = Picker::new(&r.heading, options);
        p.headers = vec![(0, when::NOT_WHO.into())];
        self.mode = Mode::LinkPicker(p);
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

    /// Open Review on the first of the focused item's links that waits (`space` `r`), its
    /// change shown beside it: `R` marks it there.
    pub(super) fn review_links(&mut self) -> Action {
        let Some(f) = self.focus else {
            return Action::None;
        };
        let w = self.ws.snapshot().world();
        let mut edges: Vec<_> = (w.edges(f).into_iter())
            .filter(|e| e.outgoing && tyr_core::review::edge_word(&w, f, e).is_some())
            .collect();
        edges.sort_by_key(|e| e.link);
        let Some(e) = edges.first() else {
            self.status = "nothing to review".into();
            return Action::None;
        };
        let (ty, target) = (w.link(e).link_type.clone(), self.qualified(e.other));
        let item = self.qualified(f);
        let (action, note) = self.open_in_review(&item, &ty, &target);
        if let Some(note) = note {
            self.status = note;
        }
        action
    }

    /// Item `r` as arguments name it: its id, with its project for one of another project.
    pub(super) fn qualified(&self, r: ItemRef) -> String {
        let s = self.ws.summary_ref(r);
        match s.project {
            Some(p) => format!("{p}:{}", s.id),
            None => s.id,
        }
    }
}
