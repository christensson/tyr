//! The results of a run in the web UI (ADR 0060): the files named when the server started,
//! judged when a browser asks and something changed since, one judgement at a time. While a
//! window is open the files are looked at every 2 s, and each change is told as an event
//! ([`Event::Results`]), upon which the windows that show the results ask again. No request
//! names a file: a browser sees what the user named on the command line, nothing else.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tyr_core::api::events::results::{
    self, FILES_CHANGED, Files, Kept, NONE_NAMED_WEB, Next, PROJECT_CHANGED, PROJECT_UNREAD,
    Results, ResultsArgs, Shown, Watch,
};
use tyr_core::api::wire::Event;
use tyr_core::api::{AsOpened, Snapshot, Workspace};

use crate::Hub;
use crate::hub::{Project, VcsState};

/// The result files a user named for a server (`tyr webui --events`).
#[derive(Clone)]
pub struct Named {
    pub args: ResultsArgs,
    /// The workspace the command was started in: the names are looked up as it would.
    pub opened: AsOpened,
    /// Where they are, whole ([`results::places`]), to tell them from those of another start.
    pub places: Vec<String>,
}

/// The run named, and what it was last judged as.
pub(crate) struct Run {
    pub named: Named,
    /// Held by who looks or judges, until that is done.
    turn: Arc<tokio::sync::Mutex<()>>,
    state: Mutex<State>,
    kept: Kept,
}

#[derive(Default)]
struct State {
    watch: Watch,
    shown: Arc<Results>,
    /// When it was judged; 0: not yet.
    at: u64,
    /// The project and its history it was judged by.
    by: (Weak<Snapshot>, VcsState),
    files: Changed,
    /// What of `files` the windows were told.
    told: Changed,
}

/// What a look at the files found, since they were judged.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Changed {
    /// They are others than those judged.
    changed: bool,
    /// They are to be judged again.
    due: bool,
    /// They are written still: nothing is judged until they stay as they are.
    waits: bool,
}

impl State {
    fn seen(&mut self, now: &Files) {
        let f = &mut self.files;
        let next = self.watch.looked(now);
        f.waits = next == Next::Wait;
        match next {
            Next::Stands => f.changed = false,
            Next::Wait => f.changed = true,
            Next::Judge { changed } => (f.changed, f.due) = (f.changed || changed, true),
        }
    }

    /// Why what is kept is out of date.
    fn stale(&self, other_project: bool, unread: bool) -> Option<&'static str> {
        match (unread, other_project, self.files.changed) {
            (true, ..) => Some(PROJECT_UNREAD),
            (_, true, _) => Some(PROJECT_CHANGED),
            (.., true) => Some(FILES_CHANGED),
            _ => None,
        }
    }

    /// The event for what the windows were not told yet.
    fn news(&mut self, project: &Project) -> Option<Event> {
        if self.files == self.told {
            return None;
        }
        self.told = self.files;
        Some(Event::Results {
            project: project.id.clone(),
            stale: self.files.changed.then(|| FILES_CHANGED.to_string()),
        })
    }
}

impl Run {
    pub fn new(named: Named) -> Run {
        Run {
            named,
            turn: Default::default(),
            state: Default::default(),
            kept: Kept::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the results are now: judged when they are out of date, unless the files are
    /// written still or the project on disk does not load (`unread`). The windows that are to
    /// ask again are told through `tell`.
    pub(crate) fn answer(
        &self,
        p: &Project,
        ws: Workspace,
        unread: bool,
        tell: impl Fn(Event),
    ) -> Shown {
        let ws = ws.opened_as(&self.named.opened);
        let args = &self.named.args;
        // Before it is judged by it: a commit made meanwhile has the next question judge again.
        let history = history(&ws);
        let was = self.state().watch.files().cloned();
        let files = match was {
            Some(f) => f.again(&ws, args, true),
            None => Files::find(&ws, args),
        };
        let judge = {
            let mut s = self.state();
            s.seen(&files);
            // Told before they are judged: that takes a while, and ends unfinished when who asked
            // is gone. The windows ask again, and wait for this answer.
            s.news(p).into_iter().for_each(&tell);
            let by = Arc::downgrade(ws.snapshot());
            let other = s.at > 0 && (!Weak::ptr_eq(&s.by.0, &by) || s.by.1 != history);
            if unread || s.files.waits || !(s.files.due || other) {
                let stale = s.stale(other, unread).map(str::to_string);
                return Shown {
                    none: None,
                    at: s.at,
                    stale,
                    results: (*s.shown).clone(),
                };
            }
            by
        };
        let at = crate::point::now();
        let r = results::results(&ws, args, &self.kept);
        let mut s = self.state();
        s.watch.judged(files);
        s.shown = Arc::new(r.clone());
        (s.at, s.by) = (at, (judge, history));
        (s.files, s.told) = Default::default();
        Shown {
            none: None,
            at,
            stale: None,
            results: r,
        }
    }
}

/// When the history of each project loaded last changed: a pass may be out of date by a commit
/// in a library too, while no file of its items changes.
fn history(ws: &Workspace) -> VcsState {
    let world = ws.snapshot().world();
    let mut paths: Vec<_> = (world.members.iter().flatten())
        .flat_map(|m| tyr_core::vcs::watch_paths_of(&m.project.model))
        .collect();
    paths.sort();
    paths.dedup();
    tyr_core::vcs::watch_state(&paths)
}

impl Hub {
    /// The files named for the results, whole; none when none are.
    pub(crate) fn named_results(&self) -> &[String] {
        self.run.as_ref().map_or(&[], |r| &r.named.places)
    }

    /// What the results shown for `project` are now, and its revision.
    pub(crate) async fn results(
        self: &Arc<Self>,
        project: &str,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        let p = match self.project(project) {
            Ok(p) => p,
            Err(e) => return (Err(e), 0),
        };
        let none = |why: String| Shown {
            none: Some(why),
            ..Shown::default()
        };
        let Some(run) = self.run.clone() else {
            return (Ok(none(NONE_NAMED_WEB.into()).to_json()), p.revision());
        };
        if !p.home {
            let why = results::named_elsewhere(&self.home().name);
            return (Ok(none(why).to_json()), p.revision());
        }
        // Another window's judgement is waited for, and is then most likely this one's too.
        // The turn goes with the work, which ends a little after the request does.
        let turn = run.turn.clone().lock_owned().await;
        let hub = self.clone();
        let done = self.reading(move || {
            let _turn = turn;
            let (ws, revision) = p.workspace()?;
            let unread = p.served().broken.is_some();
            let shown = run.answer(&p, ws, unread, |ev| hub.emit(ev));
            Ok((shown.to_json(), revision))
        });
        match done.await.flatten() {
            Ok((v, revision)) => (Ok(v), revision),
            Err(e) => (Err(e), 0),
        }
    }

    /// Look whether the result files changed since they were judged, and tell the windows.
    /// Not while none is open, nor once they are to be judged: a window that asks then has
    /// them looked at again. `walk`: also for another file in a folder that says nothing.
    pub(crate) fn look_at_results(&self, walk: bool) {
        let Some(run) = self.run.as_ref().filter(|_| self.windows() > 0) else {
            return;
        };
        let Ok(_turn) = run.turn.try_lock() else {
            return;
        };
        let home = self.home();
        let Ok((ws, _)) = home.workspace() else {
            return;
        };
        let was = {
            let s = run.state();
            if s.files.due && !s.files.waits {
                return;
            }
            s.watch.files().cloned()
        };
        // Nobody asked for them yet.
        let Some(was) = was else { return };
        let ws = ws.opened_as(&run.named.opened);
        let now = was.again(&ws, &run.named.args, walk);
        let mut s = run.state();
        s.seen(&now);
        let news = s.news(&home);
        drop(s);
        news.into_iter().for_each(|ev| self.emit(ev));
    }
}

/// Look at the result files every `look`, and look up their names every `walk`.
pub(crate) fn watch(hub: Arc<Hub>, look: Duration, walk: Duration) {
    if hub.run.is_none() {
        return;
    }
    tokio::spawn(async move {
        let mut looks = tokio::time::interval(look);
        looks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut walked = std::time::Instant::now();
        loop {
            looks.tick().await;
            let walks = walked.elapsed() >= walk;
            if walks {
                walked = std::time::Instant::now();
            }
            let hub = hub.clone();
            let _ = tokio::task::spawn_blocking(move || hub.look_at_results(walks)).await;
        }
    });
}
