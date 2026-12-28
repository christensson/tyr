//! The results of a run in the web UI (ADR 0060): the files named when the server started, or
//! by a window for itself, judged when a browser asks and something changed since, one
//! judgement at a time. While a window is open the files are looked at every 2 s, and each
//! change is told as an event ([`Event::Results`]) to the windows that show them, which ask
//! again. A window gets the files it named, or those of the start: never another window's.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use tyr_core::api::events::results::{
    self, ByItem, FILES_CHANGED, Files, Kept, NONE_NAMED_WEB, Next, PROJECT_CHANGED,
    PROJECT_UNREAD, Results, ResultsArgs, Shown, Watch,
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

/// What a window asks: the results of its files, or what they say of one item.
#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ask {
    /// The window, as its event stream told it ([`Hello::window`]).
    ///
    /// [`Hello::window`]: tyr_core::api::wire::Hello::window
    window: u64,
    /// Counts the lines the window named: an older question that comes late changes nothing.
    turn: u64,
    /// The files it named, one line as a shell reads it; without, those of the start.
    files: Option<String>,
    /// The user typed `files` just now: they become the window's once they are not refused.
    #[serde(rename = "try")]
    tries: bool,
    /// Only what is said of the item of this id, of project `of` when that is one it uses.
    item: Option<String>,
    of: Option<String>,
}

/// How many lists of files the windows may have named at a time: each is looked at every 2 s.
pub const LISTS: usize = 4;

/// The runs shown: that of the start, and those the windows named.
#[derive(Default)]
pub(crate) struct Runs {
    start: Option<Arc<Run>>,
    opened: Option<AsOpened>,
    named: Mutex<ByWindow>,
    kept: Kept,
}

#[derive(Default)]
struct ByWindow {
    /// How many windows opened, which numbers them.
    opened: u64,
    /// The windows open, each with its latest turn.
    windows: BTreeMap<u64, u64>,
    lists: Vec<List>,
}

/// Files that windows named.
struct List {
    run: Arc<Run>,
    /// The windows, and whether each only tried them so far.
    of: BTreeMap<u64, bool>,
}

impl ByWindow {
    /// What `window` named goes, or only what it tried; a list nobody names is forgotten.
    fn let_go(&mut self, window: u64, only_tried: bool) {
        for l in &mut self.lists {
            l.of.retain(|w, tried| *w != window || (only_tried && !*tried));
        }
        self.lists.retain(|l| !l.of.is_empty());
    }

    /// `run` is one of `window` from now on; refused where too many are named.
    fn keep(&mut self, window: u64, run: &Arc<Run>, tried: bool) -> Result<(), String> {
        self.let_go(window, tried);
        let same = |l: &&mut List| l.run.named.args == run.named.args;
        if let Some(l) = self.lists.iter_mut().find(same) {
            let was = l.of.entry(window).or_insert(tried);
            *was &= tried;
            return Ok(());
        }
        // The one this window alone shows gives way to the one it tries.
        let own = |l: &&List| l.of.keys().all(|w| *w == window);
        if self.lists.iter().filter(|l| !own(l)).count() >= LISTS {
            return Err(format!(
                "other windows show {LISTS} other lists of files, the most there can be: close one, or empty its line"
            ));
        }
        self.lists.push(List {
            run: run.clone(),
            of: [(window, tried)].into(),
        });
        Ok(())
    }
}

impl Runs {
    pub(crate) fn new(start: Option<Named>, opened: Option<AsOpened>) -> Runs {
        let kept = Kept::default();
        let opened = opened.or_else(|| start.as_ref().map(|n| n.opened.clone()));
        Runs {
            start: start.map(|n| Arc::new(Run::new(n, kept.clone()))),
            opened,
            named: Default::default(),
            kept,
        }
    }

    fn named(&self) -> MutexGuard<'_, ByWindow> {
        self.named.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A window opened: its number.
    pub(crate) fn window(&self) -> u64 {
        let mut n = self.named();
        n.opened += 1;
        let window = n.opened;
        n.windows.insert(window, 0);
        window
    }

    /// It is gone, and the files only it named with it.
    pub(crate) fn gone(&self, window: u64) {
        let mut n = self.named();
        n.windows.remove(&window);
        n.let_go(window, false);
    }

    /// The files of the start in one line, as typed.
    pub(crate) fn started_with(&self) -> String {
        let paths = self
            .start
            .as_ref()
            .map(|r| results::line(&r.named.args.paths));
        paths.unwrap_or_default()
    }

    /// The run `ask` is about, kept for its window unless it only tries it; `None`: no files
    /// are named. A window whose stream is gone is answered, and nothing kept for it.
    fn of(&self, ask: &Ask, ws: &Workspace) -> Result<Option<Arc<Run>>, String> {
        let paths = results::names(ask.files.as_deref().unwrap_or_default());
        let paths = paths.map_err(|e| e.message)?;
        let mut n = self.named();
        let open = match n.windows.get_mut(&ask.window) {
            Some(turn) if !ask.tries && *turn <= ask.turn => {
                *turn = ask.turn;
                true
            }
            _ => false,
        };
        if paths.iter().all(|p| p.trim().is_empty()) {
            if open {
                n.let_go(ask.window, false);
            }
            return Ok(self.start.clone());
        }
        let args = ResultsArgs { paths, head: None };
        let known = n.lists.iter().find(|l| l.run.named.args == args);
        let run = known.map(|l| l.run.clone()).unwrap_or_else(|| {
            let named = Named {
                args,
                opened: self.opened.clone().unwrap_or_else(|| ws.as_opened()),
                places: Vec::new(),
            };
            Arc::new(Run::new(named, self.kept.clone()))
        });
        if open {
            n.keep(ask.window, &run, false)?;
        }
        Ok(Some(run))
    }

    /// The files `ask` tried were judged and are not refused: kept until its window asks for
    /// them as its own, which it does next.
    fn tried(&self, ask: &Ask, run: &Arc<Run>) -> Result<(), String> {
        let mut n = self.named();
        match n.windows.contains_key(&ask.window) {
            true => n.keep(ask.window, run, true),
            false => Ok(()),
        }
    }

    /// Every run that is looked at.
    pub(crate) fn all(&self) -> Vec<Arc<Run>> {
        let named = self.named();
        let named = named.lists.iter().map(|l| &l.run);
        self.start.iter().chain(named).cloned().collect()
    }

    /// The event that tells the windows showing `run` why it is out of date, `stale`; `None`
    /// where no window named it.
    pub(crate) fn event(
        &self,
        run: &Arc<Run>,
        project: &Project,
        stale: Option<String>,
    ) -> Option<Event> {
        let started = self.start.as_ref().is_some_and(|s| Arc::ptr_eq(s, run));
        let windows: Vec<u64> = (self.named().lists.iter())
            .filter(|l| Arc::ptr_eq(&l.run, run))
            .flat_map(|l| l.of.keys().copied())
            .collect();
        (started || !windows.is_empty()).then(|| Event::Results {
            project: project.id.clone(),
            stale,
            windows,
        })
    }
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
    by_item: ByItem,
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

    /// Whether the windows are to be told something, and why what they show is out of date.
    fn news(&mut self) -> Option<Option<String>> {
        if self.files == self.told {
            return None;
        }
        self.told = self.files;
        Some(self.files.changed.then(|| FILES_CHANGED.to_string()))
    }

    /// What a browser gets of it: all, or what it says of the item `ask` names.
    fn shown(&self, ask: &Ask, stale: Option<&str>) -> Shown {
        Shown {
            none: None,
            at: self.at,
            stale: stale.map(str::to_string),
            results: match &ask.item {
                Some(id) => self.by_item.item(&self.shown, ask.of.as_deref(), id),
                None => (*self.shown).clone(),
            },
        }
    }
}

impl Run {
    fn new(named: Named, kept: Kept) -> Run {
        Run {
            named,
            turn: Default::default(),
            state: Default::default(),
            kept,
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
        ask: &Ask,
        ws: Workspace,
        unread: bool,
        tell: impl Fn(Option<String>),
    ) -> Shown {
        let ws = ws.opened_as(&self.named.opened);
        let args = &self.named.args;
        // Before it is judged by it: a commit made meanwhile has the next question judge again.
        let history = history(&ws);
        let was = self.state().watch.files().cloned();
        let files = match was {
            // From item to item the names are not looked up each time: the look every 2 s does.
            Some(f) => f.again(&ws, args, ask.item.is_none()),
            None => Files::find(&ws, args),
        };
        let judge = {
            let mut s = self.state();
            s.seen(&files);
            // Told before they are judged: that takes a while, and ends unfinished when who asked
            // is gone. The windows ask again, and wait for this answer.
            s.news().into_iter().for_each(&tell);
            let by = Arc::downgrade(ws.snapshot());
            let other = s.at > 0 && (!Weak::ptr_eq(&s.by.0, &by) || s.by.1 != history);
            if unread || s.files.waits || !(s.files.due || other) {
                return s.shown(ask, s.stale(other, unread));
            }
            by
        };
        let at = crate::point::now();
        let (r, by_item) = results::judged(&ws, args, &self.kept);
        let mut s = self.state();
        s.watch.judged(files);
        (s.shown, s.by_item) = (Arc::new(r), by_item);
        (s.at, s.by) = (at, (judge, history));
        (s.files, s.told) = Default::default();
        s.shown(ask, None)
    }
}

/// The answer for files that cannot be shown, or a line that names none.
fn refused(why: String) -> Shown {
    Shown {
        at: crate::point::now(),
        results: Results::refusal(why, String::new()),
        ..Shown::default()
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
        (self.runs.start.as_ref()).map_or(&[], |r| &r.named.places)
    }

    /// What the results `ask` is about are now, for `project`, and its revision.
    pub(crate) async fn results(
        self: &Arc<Self>,
        project: &str,
        ask: Ask,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        let p = match self.project(project) {
            Ok(p) => p,
            Err(e) => return (Err(e), 0),
        };
        let none = |why: String| Shown {
            none: Some(why),
            ..Shown::default()
        };
        if !p.home {
            let why = results::named_elsewhere(&self.home().name);
            return (Ok(none(why).to_json()), p.revision());
        }
        let run = match p.workspace().map(|(ws, _)| self.runs.of(&ask, &ws)) {
            Ok(Ok(Some(run))) => run,
            Ok(Ok(None)) => return (Ok(none(NONE_NAMED_WEB.into()).to_json()), p.revision()),
            Ok(Err(why)) => return (Ok(refused(why).to_json()), p.revision()),
            Err(e) => return (Err(e), 0),
        };
        // Another window's judgement is waited for, and is then most likely this one's too.
        // The turn goes with the work, which ends a little after the request does.
        let turn = run.turn.clone().lock_owned().await;
        let hub = self.clone();
        let of_item = ask.item.is_some();
        let work = move || {
            let _turn = turn;
            let (ws, revision) = p.workspace()?;
            let unread = p.served().broken.is_some();
            let tell = |stale| {
                let ev = hub.runs.event(&run, &p, stale);
                ev.into_iter().for_each(|ev| hub.emit(ev));
            };
            let mut shown = run.answer(&ask, ws, unread, tell);
            if ask.tries && shown.results.refused.is_none() {
                let not = match unread && shown.at == 0 {
                    // Whether they can be read is not known.
                    true => Err(PROJECT_UNREAD.to_string()),
                    false => hub.runs.tried(&ask, &run),
                };
                if let Err(why) = not {
                    shown = refused(why);
                }
            }
            Ok((shown.to_json(), revision))
        };
        // Stepping from item to item must not begin a long judgement anew each time: it goes on
        // when who asked is gone, and the next one has it.
        let hub = self.clone();
        let done = match of_item {
            true => (tokio::spawn(async move { hub.reading(work).await }).await)
                .unwrap_or_else(|e| Err(tyr_core::err!(Internal, "the read failed: {e}"))),
            false => self.reading(work).await,
        };
        match done.flatten() {
            Ok((v, revision)) => (Ok(v), revision),
            Err(e) => (Err(e), 0),
        }
    }

    /// Look whether the result files changed since they were judged, and tell the windows.
    /// Not while none is open, nor once they are to be judged: a window that asks then has
    /// them looked at again. `walk`: also for another file in a folder that says nothing.
    pub(crate) fn look_at_results(&self, walk: bool) {
        if self.windows() > 0 {
            self.runs.all().iter().for_each(|r| self.look_at(r, walk));
        }
    }

    fn look_at(&self, run: &Arc<Run>, walk: bool) {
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
        let news = s.news();
        drop(s);
        let ev = news.and_then(|stale| self.runs.event(run, &home, stale));
        ev.into_iter().for_each(|ev| self.emit(ev));
    }
}

/// Look at the result files every `look`, and look up their names every `walk`.
pub(crate) fn watch(hub: Arc<Hub>, look: Duration, walk: Duration) {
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
