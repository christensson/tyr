//! Results, the view of Check that shows a run (`z e`), and what the run says of the item in the
//! item pane: what `tyr events --strict` finds in the files the terminal UI was started with,
//! or that were named in it (`z f`; ADR 0060). They are looked at and judged on a
//! thread of its own, so that no key waits for them; an answer that something changed under
//! says so until it is judged again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime};

use tyr_core::api::events::OpenRow;
use tyr_core::api::events::results::{
    self, ByItem, Files, Kept, Next, Results, ResultsArgs, Watch,
};
use tyr_core::api::{Snapshot, Workspace};

/// When each file version control writes at a commit last changed ([`tyr_core::vcs`]).
pub type History = Vec<(std::path::PathBuf, Option<SystemTime>)>;

/// The files named, and what they were last judged as.
#[derive(Default)]
pub struct ResultsView {
    pub args: ResultsArgs,
    /// Those tyr was started with.
    pub started: ResultsArgs,
    pub shown: Results,
    /// What `shown` says of each item.
    pub by_item: ByItem,
    /// The files typed in the dialog (`z f`), being judged: they become `args` unless refused.
    pub trial: Option<Trial>,
    /// When that was judged, in seconds since 1970; 0 before.
    pub at: u64,
    /// Why `shown` is out of date, until it is judged again.
    pub stale: Option<&'static str>,
    /// Why no answer came of the last judgement.
    pub failed: Option<&'static str>,
    /// The selected row, and the first one drawn.
    pub sel: usize,
    pub offset: Cell<usize>,
    pub watch: Watch,
    /// The files are to be judged once no job runs.
    pub due: bool,
    /// They are written still: nothing is judged until they stay as they are.
    pub waits: bool,
    /// The files changed since what is shown: said once they are judged again.
    pub changed: bool,
    /// The project and its history `shown` was judged by.
    by: (Weak<Snapshot>, History),
    /// Those of the judgement under way, or of one that gave no answer.
    judged_by: (Weak<Snapshot>, History),
    /// A judgement that ended while a dialog was open: taken after it.
    pub held: Option<Judged>,
    /// What was said last of one item, by its project and id: it is drawn with every frame.
    of_item: RefCell<Option<OfOne>>,
    pub job: Option<Job>,
    /// When the files were last looked at, and their names last looked up.
    looked: Option<Instant>,
    walked: Option<Instant>,
    kept: Kept,
}

/// As [`Found::Judged`].
type Judged = (Files, Box<(Results, ByItem)>, u64);

type OfOne = ((Option<String>, String), Rc<Results>);

/// Files being tried, and the project and history they are judged by.
pub struct Trial {
    pub args: ResultsArgs,
    by: (Weak<Snapshot>, History),
    pub job: Job,
}

/// What a [`Job`] found.
pub enum Found {
    Looked(Files),
    /// The files as they were before they were read, what they say, and when they were read.
    Judged(Files, Box<(Results, ByItem)>, u64),
}

/// A look at the files, or a judgement, on a thread of its own. Dropped, it stops.
pub struct Job {
    _waiting: tyr_core::stop::Waiting,
    found: Receiver<Found>,
    /// It judges; else it looks at the files.
    pub judges: bool,
}

impl Job {
    fn start(judges: bool, f: impl FnOnce() -> Found + Send + 'static) -> std::io::Result<Job> {
        let waiting = tyr_core::stop::Waiting::default();
        let flag = waiting.flag();
        let (tell, found) = channel();
        std::thread::Builder::new()
            .name("results".into())
            .stack_size(crate::STACK_SIZE)
            .spawn(move || {
                if let Some(r) = tyr_core::stop::with(&flag, f) {
                    // Nobody waits for it any more.
                    let _ = tell.send(r);
                }
            })?;
        Ok(Job {
            _waiting: waiting,
            found,
            judges,
        })
    }

    /// What it found, within `wait`; `None` while it still runs.
    pub fn take(&self, wait: Duration) -> Option<Result<Found, &'static str>> {
        match self.found.recv_timeout(wait) {
            Ok(f) => Some(Ok(f)),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => Some(Err(match self.judges {
                true => "judging them ended without an answer: r tries again",
                false => "looking at the files ended without an answer: r tries again",
            })),
        }
    }
}

impl ResultsView {
    /// Whether result files were named for this terminal UI.
    pub fn named(&self) -> bool {
        !self.args.paths.is_empty()
    }

    pub fn row(&self, k: usize) -> Option<&OpenRow> {
        self.shown.rows.get(k)
    }

    /// The row whose item the row `k` is about.
    pub fn row_of_item(&self, k: usize) -> Option<&OpenRow> {
        self.shown.item_row(k)
    }

    /// Whether what is shown was judged by another state of the project or its history.
    pub fn other_project(&self, now: &Arc<Snapshot>, history: &History) -> bool {
        !Weak::ptr_eq(&self.by.0, &Arc::downgrade(now)) || self.by.1 != *history
    }

    /// Judge the files in the snapshot of `ws`; a look under way gives way.
    pub fn judge(&mut self, ws: &Workspace, history: &History) -> std::io::Result<()> {
        let (ws, args, kept) = (ws.clone(), self.args.clone(), self.kept.clone());
        // Not `by` yet: what is shown meanwhile is of the project before.
        self.judged_by = (Arc::downgrade(ws.snapshot()), history.clone());
        (self.due, self.failed) = (false, None);
        self.job = Some(Job::start(true, move || judge(&ws, &args, &kept))?);
        Ok(())
    }

    /// Judge them here and now, before the first draw.
    pub fn judge_now(&mut self, ws: &Workspace, history: &History) {
        self.judged_by = (Arc::downgrade(ws.snapshot()), history.clone());
        if let Found::Judged(files, r, at) = judge(ws, &self.args, &self.kept) {
            self.take(files, *r, at);
        }
    }

    /// Judge the files `paths` beside what is shown, at the same version.
    pub fn try_files(
        &mut self,
        ws: &Workspace,
        history: &History,
        paths: Vec<String>,
    ) -> std::io::Result<()> {
        let head = self.args.head.clone();
        let args = ResultsArgs { paths, head };
        let (ws2, args2, kept) = (ws.clone(), args.clone(), self.kept.clone());
        self.trial = Some(Trial {
            args,
            by: (Arc::downgrade(ws.snapshot()), history.clone()),
            job: Job::start(true, move || judge(&ws2, &args2, &kept))?,
        });
        Ok(())
    }

    /// Show the files tried from now on, judged as `r`: nothing of the ones before stays.
    pub fn adopt(&mut self, trial: Trial, files: Files, r: (Results, ByItem), at: u64) {
        self.name(trial.args);
        self.judged_by = trial.by;
        self.take(files, r, at);
    }

    /// Name other files, not judged yet.
    pub fn name(&mut self, args: ResultsArgs) {
        *self = ResultsView {
            args,
            started: std::mem::take(&mut self.started),
            kept: self.kept.clone(),
            ..ResultsView::default()
        };
    }

    /// Look whether the files changed, unless they were looked at within `every`; whether
    /// another one came in a folder that says nothing, only each `walk_every`.
    pub fn look(
        &mut self,
        ws: &Workspace,
        every: Duration,
        walk_every: Duration,
    ) -> std::io::Result<()> {
        let within = |t: Option<Instant>, d: Duration| t.is_some_and(|t| t.elapsed() < d);
        if within(self.looked, every) {
            return Ok(());
        }
        let walk = !within(self.walked, walk_every);
        self.looked = Some(Instant::now());
        if walk {
            self.walked = self.looked;
        }
        let was = self.watch.files().cloned();
        let (ws, args) = (ws.clone(), self.args.clone());
        self.job = Some(Job::start(false, move || {
            Found::Looked(match was {
                Some(f) => f.again(&ws, &args, walk),
                None => Files::find(&ws, &args),
            })
        })?);
        Ok(())
    }

    /// Look at the files, and look up their names, at the next chance.
    pub fn look_soon(&mut self) {
        (self.looked, self.walked) = (None, None);
    }

    /// What a look found: whether what is shown still stands.
    pub fn seen(&mut self, now: &Files) {
        let next = self.watch.looked(now);
        self.waits = next == Next::Wait;
        match next {
            Next::Stands => {
                self.changed = false;
                self.stale = None;
            }
            Next::Wait | Next::Judge { changed: true } => {
                self.changed = true;
                self.stale = Some(results::FILES_CHANGED);
            }
            Next::Judge { changed: false } => {}
        }
        self.due |= matches!(next, Next::Judge { .. });
    }

    /// Show `r`, read from `files`, the row selected before kept.
    pub fn take(&mut self, files: Files, (r, by_item): (Results, ByItem), at: u64) {
        let again = r.row_again(&self.shown.rows, self.sel);
        self.watch.judged(files);
        self.by = std::mem::take(&mut self.judged_by);
        self.of_item.take();
        (self.shown, self.by_item) = (r, by_item);
        self.at = at;
        (self.stale, self.failed) = (None, None);
        (self.changed, self.waits) = (false, false);
        self.sel = again
            .or_else(|| self.shown.nearest(self.sel, true))
            .unwrap_or(0);
    }

    /// The judgement under way gave no answer, and `why`: it is not begun again by itself for
    /// the same project.
    pub fn no_answer(&mut self, why: &'static str) {
        self.by = std::mem::take(&mut self.judged_by);
        self.failed = Some(why);
    }

    /// What is shown says of the item `id` of `project`.
    pub fn item(&self, project: Option<String>, id: &str) -> Rc<Results> {
        let mut last = self.of_item.borrow_mut();
        if let Some((_, r)) = last.as_ref().filter(|((p, i), _)| *p == project && i == id) {
            return r.clone();
        }
        let r = Rc::new(self.by_item.item(&self.shown, project.as_deref(), id));
        *last = Some(((project, id.to_string()), r.clone()));
        r
    }

    /// Why what is shown may not be what the files say now.
    pub fn doubt(&self) -> Option<&'static str> {
        self.failed.or(self.stale)
    }
}

fn judge(ws: &Workspace, args: &ResultsArgs, kept: &Kept) -> Found {
    let (files, at) = (Files::find(ws, args), super::app::tyr_server_now());
    Found::Judged(files, Box::new(results::judged(ws, args, kept)), at)
}
