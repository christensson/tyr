//! The results of a run in the web UI (ADR 0060): the files named when the server started, or
//! by a window for itself, judged when a browser asks and something changed since, one
//! judgement at a time. While a window is open the files are looked at every 2 s, and each
//! change is told as an event ([`Event::Results`]) to the windows that show them, which ask
//! again. A window gets the files it named, or those of the start: never another window's.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use tyr_core::api::events::results::{
    self, ByItem, FILES_CHANGED, Files, Kept, LOOKING, NONE_NAMED_WEB, Next, PROJECT_CHANGED,
    PROJECT_UNREAD, Results, ResultsArgs, Shown, Watch,
};
use tyr_core::api::how_far::{Page, Run as HowFarRun};
use tyr_core::api::wire::Event;
use tyr_core::api::{AsOpened, Snapshot, Workspace};
use tyr_core::vcs::Watched;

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
    /// The version it named to judge them at, as `tyr events --head`; empty: the project as it is
    /// now. Without both, those of the start.
    head: Option<String>,
    /// The user typed them just now: they become the window's once they are not refused.
    #[serde(rename = "try")]
    tries: bool,
    /// Only what is said of the item of this id, of project `of` when that is one it uses.
    item: Option<String>,
    of: Option<String>,
}

/// What a window asks of how far a project is: its files, as in [`Ask`].
#[derive(Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AskHowFar {
    window: u64,
    turn: u64,
    files: Option<String>,
    head: Option<String>,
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

    /// The version of the start.
    pub(crate) fn started_at(&self) -> Option<String> {
        self.start.as_ref()?.named.args.head.clone()
    }

    /// The workspace the server was started in, where the files of a run are looked up.
    pub(crate) fn opened(&self) -> Option<&AsOpened> {
        self.opened.as_ref()
    }

    /// The files in the line `files` of a window, else those of the start, for a report: kept for
    /// no window. Refused where none are named, never left out.
    pub(crate) fn named_by(&self, files: Option<&str>) -> tyr_core::Result<Vec<String>> {
        let mut named = results::names(files.unwrap_or_default())?;
        named.retain(|f| !f.trim().is_empty());
        if let (true, Some(start)) = (named.is_empty(), &self.start) {
            named.clone_from(&start.named.args.paths);
        }
        match named.is_empty() {
            true => Err(tyr_core::err!(InvalidInput, "{NONE_NAMED_WEB}")),
            false => Ok(named),
        }
    }

    /// The run `ask` is about, kept for its window unless it only tries it; `None`: no files
    /// are named. A window whose stream is gone is answered, and nothing kept for it.
    fn of(&self, ask: &Ask, ws: &Workspace) -> Result<Option<Arc<Run>>, String> {
        let paths = results::names(ask.files.as_deref().unwrap_or_default());
        let mut paths = paths.map_err(|e| e.message)?;
        let mut n = self.named();
        let open = match n.windows.get_mut(&ask.window) {
            Some(turn) if !ask.tries && *turn <= ask.turn => {
                *turn = ask.turn;
                true
            }
            _ => false,
        };
        let blank = paths.iter().all(|p| p.trim().is_empty());
        // The files of the start, at another version than that of the start.
        if let (true, Some(_), Some(start)) = (blank, &ask.head, &self.start) {
            paths = start.named.args.paths.clone();
        } else if blank {
            if open {
                n.let_go(ask.window, false);
            }
            return Ok(self.start.clone());
        }
        let head = ask.head.as_deref().map(str::trim);
        let head = head.filter(|h| !h.is_empty()).map(str::to_string);
        let args = ResultsArgs { paths, head };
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

/// How long until git is asked again where the history is of a project in no repository.
const ASK_AGAIN: Duration = Duration::from_secs(15);

/// The run named, and what it was last judged as.
pub(crate) struct Run {
    pub named: Named,
    /// Held by who looks or judges, until that is done.
    pub(crate) turn: Arc<tokio::sync::Mutex<()>>,
    state: Mutex<State>,
    /// Where the histories are, and when git was last asked again for a project in no repository.
    history: Mutex<(Watched, Option<Instant>)>,
    kept: Kept,
    /// Held by an answer that looks and does not judge: two of them must not take each other
    /// for a judgement, which would be waited for and told, and so asked after again.
    peeks: Mutex<()>,
    /// It is judged, or is to be, beside the answers that do not wait for it
    /// ([`Hub::judge_beside`]); the windows are told after that.
    beside: std::sync::atomic::AtomicBool,
    /// How long a look at the files takes at least.
    #[cfg(test)]
    pub(crate) slow: Mutex<Duration>,
}

#[derive(Default)]
struct State {
    watch: Watch,
    shown: Arc<Results>,
    by_item: ByItem,
    /// When it was judged; 0: not yet.
    at: u64,
    by: By,
    files: Changed,
    /// What of `files` the windows were told.
    told: Changed,
}

/// The project and its history a run was judged by.
type By = (Weak<Snapshot>, VcsState);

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

    /// What is kept was judged by another project than `ws`, or another history of it.
    fn is_of_another(&self, ws: &Workspace, history: &VcsState) -> bool {
        let same = Weak::ptr_eq(&self.by.0, &Arc::downgrade(ws.snapshot()));
        self.at > 0 && (!same || self.by.1 != *history)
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
            history: Default::default(),
            kept,
            peeks: Default::default(),
            beside: Default::default(),
            #[cfg(test)]
            slow: Default::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Looks at the files, and tells the windows what that finds through `tell`. What is kept is
    /// to be judged again by what this gives, unless it stands, the files are written still or the
    /// project on disk does not load (`unread`); and why it is out of date until then.
    /// `find`: their names are looked up too.
    fn look(
        &self,
        ws: &Workspace,
        unread: bool,
        find: bool,
        tell: impl Fn(Option<String>),
    ) -> (Option<(Files, By)>, Option<&'static str>) {
        #[cfg(test)]
        std::thread::sleep(*self.slow.lock().unwrap());
        let args = &self.named.args;
        // Before it is judged by it: a commit made meanwhile has the next question judge again.
        let history = self.history(ws);
        let was = self.state().watch.files().cloned();
        let files = match was {
            Some(f) => f.again(ws, args, find),
            None => Files::find(ws, args),
        };
        let mut s = self.state();
        s.seen(&files);
        // Told before they are judged: that takes a while, and ends unfinished when who asked
        // is gone. The windows ask again, and wait for this answer.
        s.news().into_iter().for_each(&tell);
        let other = s.is_of_another(ws, &history);
        let stale = s.stale(other, unread);
        if unread || s.files.waits || !(s.files.due || other) {
            return (None, stale);
        }
        let by = (Arc::downgrade(ws.snapshot()), history);
        (Some((files, by)), stale)
    }

    /// Judges the results where they are out of date and can be judged ([`Run::look`]), and
    /// why they still are out of date.
    fn bring_up(
        &self,
        ws: &Workspace,
        unread: bool,
        find: bool,
        tell: impl Fn(Option<String>),
    ) -> Option<&'static str> {
        let (due, stale) = self.look(ws, unread, find, tell);
        let Some((files, by)) = due else { return stale };
        let at = crate::point::now();
        let (r, by_item) = results::judged(ws, &self.named.args, &self.kept);
        let mut s = self.state();
        s.watch.judged(files);
        (s.shown, s.by_item) = (Arc::new(r), by_item);
        (s.at, s.by) = (at, by);
        (s.files, s.told) = Default::default();
        None
    }

    /// When the history of each project loaded last changed: a pass may be out of date by a commit
    /// in a library too, while no file of its items changes.
    fn history(&self, ws: &Workspace) -> VcsState {
        let world = ws.snapshot().world();
        let models = (world.members.iter().flatten()).map(|m| &m.project.model);
        let mut h = self.history.lock().unwrap_or_else(PoisonError::into_inner);
        let (watched, asked) = &mut *h;
        let walk = asked.is_none_or(|t| t.elapsed() >= ASK_AGAIN);
        if walk {
            *asked = Some(Instant::now());
        }
        watched.look(models, walk)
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
        // From item to item the names are not looked up each time: the look every 2 s does.
        let stale = self.bring_up(&ws, unread, ask.item.is_none(), tell);
        self.state().shown(ask, stale)
    }

    /// What is kept, without its rows, and whether it is to be judged: never here, nor is a
    /// judgement under way waited for. It has its doubt whenever it may not be the results of now.
    fn peek(&self, ws: Workspace, unread: bool, tell: impl Fn(Option<String>)) -> (Shown, bool) {
        let ws = ws.opened_as(&self.named.opened);
        let _peek = self.peeks.lock().unwrap_or_else(PoisonError::into_inner);
        let mine = self.turn.try_lock();
        let known = self.state().watch.files().is_some();
        let (due, stale) = match mine {
            // Their names may be slow to look up the first time.
            Ok(_) if !known && !unread => (true, None),
            Ok(_) if known => {
                let (due, stale) = self.look(&ws, unread, false, tell);
                (due.is_some(), stale)
            }
            // Another one looks at them or judges them: asked again after that.
            _ => {
                let s = self.state();
                let other = s.is_of_another(&ws, &self.history(&ws));
                (!unread, s.stale(other, unread))
            }
        };
        let s = self.state();
        // Only another read can tell whether they are those that were judged.
        let stale = stale.or((due && s.at > 0).then_some(LOOKING));
        let shown = Shown {
            none: None,
            at: s.at,
            stale: stale.map(str::to_string),
            results: s.shown.without_rows(),
        };
        (shown, due)
    }
}

/// The answer for files that cannot be shown, or a line that names none.
fn refused(why: String) -> Shown {
    Shown {
        at: crate::point::now(),
        results: Results::refusal(why, tyr_core::shell::Word::default()),
        ..Shown::default()
    }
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
            let why = results::named_elsewhere(&self.home().name());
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
            let tell = |stale| hub.tell_of_run(&run, &p, stale);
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

    fn tell_of_run(&self, run: &Arc<Run>, p: &Project, stale: Option<String>) {
        let ev = self.runs.event(run, p, stale);
        ev.into_iter().for_each(|ev| self.emit(ev));
    }

    /// How far `project` is, for the first page of the window that asks ([`Page`]), and its
    /// revision. What a run says is what was judged last: the answer waits for no judgement,
    /// which goes on beside, and the window is told to ask again after it.
    pub(crate) async fn how_far(
        self: &Arc<Self>,
        project: &str,
        ask: AskHowFar,
    ) -> (tyr_core::Result<serde_json::Value>, u64) {
        let p = match self.project(project) {
            Ok(p) => p,
            Err(e) => return (Err(e), 0),
        };
        let ask = Ask {
            window: ask.window,
            turn: ask.turn,
            files: ask.files,
            head: ask.head,
            ..Ask::default()
        };
        let hub = self.clone();
        let read = move || {
            let (ws, revision) = p.workspace()?;
            // Files are named for the project the server was started in alone.
            let run = match p.home {
                true => hub.runs.of(&ask, &ws),
                false => Ok(None),
            };
            let shown = match run {
                Ok(None) => None,
                Ok(Some(run)) => Some(hub.kept(&p, &run, ws.clone())),
                Err(why) => Some(refused(why)),
            };
            let info = tyr_core::api::info::run(&ws, &Default::default())?;
            let now = crate::point::now();
            let run =
                (shown.as_ref()).map_or(HowFarRun::None, |shown| HowFarRun::Kept { shown, now });
            let page = Page {
                lines: tyr_core::api::how_far::lines(&ws, &info, run),
                info: serde_json::to_value(info).map_err(|e| tyr_core::err!(Internal, "{e}"))?,
                at: shown.map_or(0, |s| s.at),
            };
            Ok((page.to_json(), revision))
        };
        match self.reading(read).await.flatten() {
            Ok((v, revision)) => (Ok(v), revision),
            Err(e) => (Err(e), 0),
        }
    }

    /// What is kept of `run`, which is judged beside where it is out of date.
    fn kept(self: &Arc<Self>, p: &Arc<Project>, run: &Arc<Run>, ws: Workspace) -> Shown {
        let unread = p.served().broken.is_some();
        let tell = |stale| self.tell_of_run(run, p, stale);
        let (shown, due) = run.peek(ws, unread, tell);
        // Not for a window whose stream is not open: it asks again once it is.
        if due && self.runs.event(run, p, None).is_some() {
            self.judge_beside(p, run);
        }
        shown
    }

    /// Have `run` judged where it is to be, after whoever does so now, and tell its windows.
    fn judge_beside(self: &Arc<Self>, p: &Arc<Project>, run: &Arc<Run>) {
        use std::sync::atomic::Ordering::SeqCst;
        // The windows that ask until it is done are told then, and ask again.
        if run.beside.swap(true, SeqCst) {
            return;
        }
        let (hub, p, run) = (self.clone(), p.clone(), run.clone());
        tokio::spawn(async move {
            let turn = run.turn.clone().lock_owned().await;
            let work = {
                let (hub, p, run) = (hub.clone(), p.clone(), run.clone());
                move || {
                    let _turn = turn;
                    let (ws, _) = p.workspace().ok()?;
                    let ws = ws.opened_as(&run.named.opened);
                    let unread = p.served().broken.is_some();
                    let tell = |stale| hub.tell_of_run(&run, &p, stale);
                    Some(run.bring_up(&ws, unread, true, tell))
                }
            };
            let done = hub.reading(work).await;
            // Before they are told: who asks upon it looks anew.
            run.beside.store(false, SeqCst);
            // Not after one that failed: asked again, it would fail again.
            if let Ok(Some(stale)) = done {
                hub.tell_of_run(&run, &p, stale.map(str::to_string));
            }
        });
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
        if let Some(stale) = news {
            self.tell_of_run(run, &home, stale);
        }
    }
}

/// Look at the result files every `look`, and look up their names every `walk`.
pub(crate) fn watch(hub: Arc<Hub>, look: Duration, walk: Duration) {
    tokio::spawn(async move {
        let mut looks = tokio::time::interval(look);
        looks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut walked = Instant::now();
        loop {
            looks.tick().await;
            let walks = walked.elapsed() >= walk;
            if walks {
                walked = Instant::now();
            }
            let hub = hub.clone();
            let _ = tokio::task::spawn_blocking(move || hub.look_at_results(walks)).await;
        }
    });
}
