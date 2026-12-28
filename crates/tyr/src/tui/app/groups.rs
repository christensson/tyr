//! Review's groups of links with the same small change (ADR 0057): marking one after a
//! question that names it, the other answer, and narrowing the list (`f`).

use tyr_core::api::review::card::{GROUP_ANSWERS, GroupAnswer};
use tyr_core::api::review::{self as core, ReviewGroup, narrow};

use super::many::{Look, Tone};
use super::*;

/// The question before a group of links is marked: the group by its id, which the core
/// compares again, and what is asked.
#[derive(Debug, Clone)]
pub struct GroupQuestion {
    pub group: Box<ReviewGroup>,
    pub look: Look,
}

/// The choice that asks for a query, and the one that shows the whole list again.
const QUERY: &str = "query";
const ALL: &str = "all";

impl App {
    /// The keys of a selected group that a link has otherwise; `None` for the others.
    pub(super) fn group_key(&mut self, k: usize, key: KeyEvent) -> Option<Action> {
        let r = self.rev.as_mut()?;
        let list = r.pane == super::review::Pane::List;
        match key.code {
            KeyCode::Char('R') => return Some(self.ask_group(k)),
            KeyCode::Char('x') => return Some(self.open_no_group(k)),
            KeyCode::Enter => {
                r.set_open(k, !r.is_open(k));
                r.pane = super::review::Pane::List;
            }
            KeyCode::Right | KeyCode::Char('l') if list => r.set_open(k, true),
            KeyCode::Left | KeyCode::Char('h') if list => r.set_open(k, false),
            // What acts on one item or its change: none is shown.
            KeyCode::Char(
                ' ' | 'a' | 'c' | 'd' | 'e' | 'n' | 'N' | 'p' | 's' | 'u' | 'y' | 'Y',
            ) => {
                self.status =
                    "a group of links is selected: → shows them, then choose one for that".into();
            }
            _ => return None,
        }
        Some(Action::None)
    }

    /// Why nothing can be answered of a group now, if so.
    fn group_waits(&mut self) -> bool {
        let waits = (self.rev.as_ref()).is_none_or(ReviewView::finding_groups);
        if waits {
            self.status = core::STILL_LOOKING.into();
        }
        waits
    }

    /// Ask whether to mark group `k` (`R`): what changed, how many links and items.
    fn ask_group(&mut self, k: usize) -> Action {
        if self.ws.access() == tyr_core::api::Access::ReadOnly {
            self.status = self.read_only();
            return Action::None;
        }
        if self.group_waits() {
            return Action::Load;
        }
        let Some(g) = self.rev.as_ref().and_then(|r| r.groups.get(k)).cloned() else {
            return Action::None;
        };
        let look = Look::new(
            format!("Mark {} reviewed?", g.counts()),
            vec![
                (Tone::Main, g.words.clone()),
                (Tone::Faint, g.explained()),
                (Tone::Main, core::all_hold(false).into()),
            ],
            Some(format!("mark {} reviewed", links(g.links))),
        );
        self.mode = Mode::MarkGroup(GroupQuestion {
            group: Box::new(g),
            look,
        });
        Action::None
    }

    pub(super) fn mark_group_key(&mut self, mut q: GroupQuestion, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => self.status = "cancelled: nothing written".into(),
            KeyCode::Enter => return self.mark_group(&q.group),
            _ => {
                q.look.key(key);
                self.mode = Mode::MarkGroup(q);
            }
        }
        Action::None
    }

    /// Mark the links of `g` reviewed, as `tyr review --group ID` does with what narrows the
    /// list here: refused, and shown anew, when no group has that id any more.
    fn mark_group(&mut self, g: &ReviewGroup) -> Action {
        let Some(r) = &self.rev else {
            return Action::None;
        };
        let before = r.links.len();
        let args = core::ReviewArgs {
            list: false,
            ..r.args(&self.scope_paths)
        };
        let done = self.locked(&Seen::Group(g.group.clone()), |app, read| {
            let args = core::ReviewArgs {
                group: read.into_iter().next(),
                ..args
            };
            core::run(&mut app.ws, &args).map_err(anyhow::Error::from)
        });
        let msg = match done {
            Ok(d) => {
                self.marked += d.links.len();
                if let Some(r) = &mut self.rev {
                    r.own = true;
                }
                let left = left(before.saturating_sub(d.links.len()));
                with_findings(format!("{}; {left}", g.reviewed()), &d.findings)
            }
            Err(e) => {
                let refused = e.downcast_ref::<tyr_core::Error>();
                match refused.and_then(|e| core::group_changed(e.kind.name(), &e.message)) {
                    Some(said) => {
                        // Every file is read, also one that kept its time.
                        let said = match self.rescan() {
                            Ok(_) => said.to_string(),
                            Err(e) => format!("{said} (rescan failed: {e:#})"),
                        };
                        if let Some(r) = &mut self.rev {
                            r.loading = true;
                        }
                        said
                    }
                    None => format!("{}: {e:#}", g.words),
                }
            }
        };
        self.status = self.after_write(msg);
        Action::Load
    }

    /// The other answer to group `k` (`x`). Neither writes, so a read-only session has both.
    fn open_no_group(&mut self, k: usize) -> Action {
        if self.group_waits() {
            return Action::Load;
        }
        let Some(g) = self.rev.as_ref().and_then(|r| r.groups.get(k)) else {
            return Action::None;
        };
        let items = (GROUP_ANSWERS.iter())
            .map(|a| MenuItem {
                on: None,
                key: a.key(),
                label: a.words().into(),
                blocked: None,
            })
            .collect();
        self.mode = Mode::Actions(ActionsMenu {
            title: format!("No: {}", g.words),
            selected: 0,
            items,
            many: false,
            no: Some(Judging::Group(g.group.clone())),
        });
        Action::None
    }

    /// Do what answer `c` of [`App::open_no_group`] says of the group `id`, the one it was
    /// asked of.
    pub(super) fn answer_no_group(&mut self, c: char, id: &str) -> Action {
        let answer = GROUP_ANSWERS.into_iter().find(|a| a.key() == c);
        let Some(r) = &mut self.rev else {
            return Action::None;
        };
        let k = r.small().filter(|&k| r.groups[k].group == id);
        let (Some(answer), Some(k)) = (answer, k) else {
            self.status = "another group is selected now: x again answers for it".into();
            return Action::None;
        };
        match answer {
            GroupAnswer::OneByOne => {
                r.pane = super::review::Pane::List;
                r.open_at_first(k);
            }
            GroupAnswer::Leave => {
                let g = &r.groups[k];
                let stay = if g.links == 1 { "stays" } else { "stay" };
                let mut said = format!("{} {stay} suspect: {}", links(g.links), g.words);
                if !r.past_group() {
                    said.push_str("; nothing comes after them");
                }
                self.status = said;
            }
        }
        self.follow_review();
        Action::Load
    }

    /// What the list of links can be narrowed to (`f` in Review).
    pub(super) fn open_narrow(&mut self) -> Action {
        let mut options = vec![Opt::new("Write a query…  (CEL, as in tyr list)", QUERY)];
        if self.rev.as_ref().is_some_and(|r| r.narrow.is_some()) {
            options.push(Opt::new("Show all links again", ALL));
        }
        for c in narrow::choices(&self.ws, &self.scope) {
            let label = format!("{}: {} ({})", c.by.word(), c.name, links(c.links));
            options.push(Opt::new(label, format!("{}\t{}", c.words(), c.query)));
        }
        self.mode = Mode::Narrow(Picker::new("Show only links written in", options));
        Action::None
    }

    pub(super) fn narrow_key(&mut self, mut p: Picker, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Esc => {}
            KeyCode::Enter => {
                let Some(o) = p.current() else {
                    self.mode = Mode::Narrow(p);
                    return Action::None;
                };
                match o.value.as_str() {
                    QUERY => {
                        let now = self.rev.as_ref().and_then(|r| r.narrow.as_ref());
                        self.mode = Mode::Filter(FilterPrompt {
                            value: now.map(|n| n.query.clone()).unwrap_or_default(),
                            review: true,
                            ..FilterPrompt::default()
                        });
                    }
                    ALL => return self.widen(),
                    choice => {
                        let (words, query) = choice.split_once('\t').unwrap_or_default();
                        let (words, query) = (words.to_string(), query.to_string());
                        if let Err(e) = self.narrow_to(query, words) {
                            self.status = e;
                        }
                        return Action::Load;
                    }
                }
            }
            _ => {
                picker_key(&mut p, key);
                self.mode = Mode::Narrow(p);
            }
        }
        Action::None
    }

    /// Show only the links written in items that `query` finds, which is `words`; what is
    /// wrong with the query when it finds none for that.
    pub(super) fn narrow_to(&mut self, query: String, words: String) -> Result<(), String> {
        let args = core::ReviewArgs {
            list: true,
            items: self.scope_paths.clone(),
            query: Some(query.clone()),
            reviewed_version: false,
            ..Default::default()
        };
        let n = match core::run(&mut self.ws, &args) {
            Ok(r) => r.links.len(),
            Err(e) => return Err(e.message),
        };
        let Some(r) = &mut self.rev else {
            return Ok(());
        };
        self.status = format!("{n} of {} to review, {words}", links(self.to_review));
        r.narrow = Some(super::review::Narrow { query, words });
        (r.loading, r.own) = (true, true);
        Ok(())
    }

    /// Show all links again (`F` in Review).
    pub(super) fn widen(&mut self) -> Action {
        let was = self.rev.as_mut().and_then(|r| {
            let was = r.narrow.take();
            if was.is_some() {
                (r.loading, r.own) = (true, true);
            }
            was
        });
        if was.is_none() {
            self.status = "all links are shown: f narrows the list".into();
            return Action::None;
        }
        self.status = format!("{} to review", links(self.to_review));
        Action::Load
    }
}

/// `1 link`, `2 links`.
fn links(n: usize) -> String {
    super::many::counted(n, "link")
}

/// What is said after links were marked: how many of the list are left.
pub(super) fn left(n: usize) -> String {
    match n {
        0 => "nothing left to review".into(),
        n => format!("{n} left"),
    }
}
