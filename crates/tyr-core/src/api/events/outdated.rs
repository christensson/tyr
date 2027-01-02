//! Whether a pass is of the present wording (ADR 0054): with version control, the items as
//! the commit a run names holds them, compared with the items now by what a review counts
//! (`review::fingerprint`). Nothing is read when every run names the last commit; else one
//! scan per commit, whatever the number of events.
//!
//! A run of another project whose `version` the model names is compared with that version's
//! commit, where the copy here has its items and model (ADR 0058): these are what is judged,
//! whatever commit is checked out. Where the copy is not that version, or this is not known,
//! the copy's own commit stays, since its items are judged then.
//!
//! Only what is known marks a pass. What the run read is not known without version
//! control, without a commit in its source, when the commit is not here (a shallow clone)
//! or cannot be read, for an item of a project the commit is not of, and for a test the
//! commit does not hold (the run's files were not that commit's): such a pass counts as
//! always, and a line or the `events-other-commit` warning says so.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use super::words::first_names;
use super::younger::{Beside, Younger};
use super::{Ev, Judged, TargetRow, Through, TypeSection, Verdict, Whose};
use crate::api::Workspace;
use crate::api::version::AtVersion;
use crate::api::version::named::CopyIs;
use crate::diagnostic::{Code, Severity};
use crate::graph::ItemRef;
use crate::model::Model;
use crate::review;
use crate::scan::{Item, Project};
use crate::shell::Word;
use crate::vcs::{Apart, FileStatus, Reads, Vcs};
use crate::{hint, words};

/// Name at each target that passed the items through a link for which that pass is outdated, each
/// once.
pub(super) fn name_items(ws: &Workspace, targets: &mut [TargetRow], through: &[Through]) {
    let mut of: HashMap<(Option<String>, String), Vec<String>> = HashMap::new();
    for i in through.iter().flat_map(|x| &x.items) {
        for l in i.targets.iter().filter(|l| l.outdated()) {
            let at = ws.summary_ref(l.at);
            let names = of.entry((at.project, at.id)).or_default();
            let name = super::words::qualified(&i.item);
            if !names.contains(&name) {
                names.push(name);
            }
        }
    }
    if of.is_empty() {
        return;
    }
    for t in targets
        .iter_mut()
        .filter(|t| t.outcome == Some(Verdict::Pass))
    {
        let at = (t.item.project.clone(), t.item.id.clone());
        t.outdated_for = of.remove(&at).unwrap_or_default();
        t.outdated_for.sort();
    }
}

/// The items of a project as one commit holds them, by id, with copies of one id.
pub(crate) struct Then {
    pub(super) items: HashMap<String, Vec<Item>>,
    /// The names of the link types of its model.
    pub(super) links: HashSet<String>,
}

/// What was read at commits, by the project's root and the commit. A commit never
/// changes, so a front end that judges again may keep it.
pub(crate) type Versions = HashMap<(PathBuf, String), Arc<Then>>;

/// The commit a project's runs are compared with: its last one, the one that is judged
/// (`head`), or that of the version the model names; and the version control that knows it.
pub(super) struct Head {
    pub(super) vcs: Box<dyn Vcs>,
    pub(super) commit: String,
    /// The version named whose commit it is, by its name; the copy may be at another one that
    /// has the same items.
    pub(super) version: Option<String>,
    dirty: bool,
    /// Only outside the project's folder.
    outside: bool,
    /// How many files of the project the work tree leaves out.
    left_out: usize,
}

/// The version a source's events were made on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Run {
    /// The commit its project (its index in the world) is compared at ([`Head`]).
    Last(usize),
    /// Another commit: an index into `Judged::others`.
    Other(usize),
    /// Its source names no commit.
    NoCommit,
    /// It names one of this project, which has none to compare it with.
    NoVersions(usize),
}

/// A commit named by sources that is not the one its project is compared at.
pub(super) struct Other {
    /// The project it is of, by its index in the world.
    pub(super) project: usize,
    /// As the first source wrote it, where, and in which field.
    written: String,
    field: String,
    at: (String, usize, usize),
    /// How many sources name it.
    sources: usize,
    /// Its whole id, or why it is not known here.
    pub(super) commit: Result<String, String>,
    /// Whether it is a commit of this copy, also one whose items cannot be read.
    found: bool,
    /// The files that it (their old side) and the commit compared with hold differently, where
    /// that is known.
    pub(super) apart: Option<Vec<Apart>>,
    /// The items there, once read.
    pub(super) then: Option<Arc<Then>>,
    /// It and the commit compared with differ only in results of the run: no other version.
    pub(super) only_results: bool,
}

/// An item now beside the item a commit holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    Same,
    Changed,
    /// The commit does not have it.
    NotThere,
    NotKnown,
}

/// The runs in which a target passed, none of which read it, and the item it links to, as
/// they read now.
#[derive(Debug, Clone, Default)]
pub(super) struct Since {
    /// The names of what changed.
    pub(super) changed: Vec<String>,
    /// The commits of the runs.
    pub(super) commits: Vec<String>,
    /// When neither changed: the runs that carry the pass do not hold the link.
    pub(super) younger: Option<Younger>,
}

/// What was compared, each once: a requirement may have many tests.
#[derive(Default)]
pub(super) struct Readings {
    known: RefCell<HashMap<(usize, ItemRef), Reading>>,
    /// The files version control holds at a project's last commit.
    held: RefCell<HashMap<usize, Option<HashSet<String>>>>,
    /// Whether every file another commit holds otherwise than now could be read there.
    readable: RefCell<HashMap<usize, bool>>,
    /// The projects of items whose passes are of runs that name another project's commit.
    foreign: RefCell<BTreeSet<usize>>,
    /// The items that a run's commit does not hold, or not so that they could be compared.
    unread: RefCell<BTreeSet<ItemRef>>,
    /// The commits beside those of the runs, where a link is looked for.
    pub(super) beside: RefCell<Beside>,
}

/// The commit `written` names, whole; or why it is not known here. Only a hash names one:
/// a branch or a tag may have moved since the run.
fn resolve(vcs: &dyn Vcs, written: &str) -> Result<String, String> {
    let w = written.trim().to_ascii_lowercase();
    if w.len() < 7 || !w.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("that is no commit's hash (seven characters or more)".into());
    }
    match vcs.show(&w) {
        Ok(c) if c.commit.id.starts_with(&w) => Ok(c.commit.id),
        _ => Err("that is no commit of this repository (or this is a shallow clone)".into()),
    }
}

/// Whether `then` reads as `now` to a reviewer: the same fingerprint by today's model, or
/// the same as written, where only the model reads it otherwise (a field's type changed).
pub(super) fn reads_the_same(model: &Model, then: &Item, now: &Item) -> bool {
    if review::fingerprint(model, then) == review::fingerprint(model, now) {
        return true;
    }
    let written = |it: &Item| -> Vec<(String, String)> {
        let ty = model.item_type(&it.item_type);
        let mut fields: Vec<(String, String)> = (it.raw_fields.iter())
            .filter(|f| review::counts(ty, &f.name) && !f.value.trim().is_empty())
            .map(|f| (f.name.clone(), f.value.trim().replace("\r\n", "\n")))
            .collect();
        fields.sort();
        fields
    };
    then.item_type == now.item_type
        && then.ref_targets == now.ref_targets
        && crate::refs::without_contents(&then.data) == crate::refs::without_contents(&now.data)
        && written(then) == written(now)
}

impl Judged<'_> {
    /// The commit that runs of project `k` of the world (0: the opened one) are compared with,
    /// or why it has none: the last one, an external's as `tyr report`'s stamp reads it, or that
    /// of the version named of it where the copy has its items and model.
    fn head(&mut self, k: usize) -> &Result<Head, String> {
        // Version control is asked with the project as it is now, whatever version is judged.
        let ws = self.at.map_or(self.ws, |a| a.now());
        let (world, at, whose) = (&self.world, self.at, self.whose);
        self.heads.entry(k).or_insert_with(|| {
            let none = "its model has no `vcs: git`";
            let there = match at {
                Some(a) if k == 0 => Some(a.commit().to_string()),
                Some(a) => Some(a.external_commit(k)?.to_string()),
                None => None,
            };
            let vcs = match k {
                0 if ws.project().model.vcs.is_none() && ws.home_vcs.is_none() => {
                    return Err(none.into());
                }
                0 => ws.vcs().map_err(|e| e.message)?,
                _ => {
                    let own = ws.project().model.vcs.or(ws.home_vcs);
                    let Some(m) = world.member(k) else {
                        return Err("it is not available".into());
                    };
                    let model = (at.and_then(|a| a.model_now(k))).unwrap_or(&m.project.model);
                    if model.vcs.is_none() && own.is_none() {
                        return Err(none.into());
                    }
                    (crate::vcs::open_in(own, model).map_err(|e| e.message)?)
                        .ok_or("it is not in a git repository")?
                }
            };
            let named = world.versions[k].filter(|v| v.copy == CopyIs::Same);
            let named = named.and_then(|v| Some((v.commit.clone()?, v.name.clone())));
            // A version judged is a commit, which has no uncommitted changes. That of the
            // version named counts, as below: a submodule or this repository may record a later
            // one with the same items.
            if let Some(there) = there {
                let (commit, version) = match named {
                    // A report says it as in a checkout.
                    Some((commit, name)) if commit != there || whose == Whose::Report => {
                        (commit, Some(name))
                    }
                    _ => (there, None),
                };
                return Ok(Head {
                    commit,
                    version,
                    dirty: false,
                    outside: false,
                    left_out: 0,
                    vcs,
                });
            }
            let project = world.member(k).map_or(ws.project(), |m| m.project);
            let reads = Reads::new(&project.model, &project.known_files);
            let r = vcs.revision(&reads).map_err(|e| e.message)?;
            let last = r.commit.ok_or("it has no commit yet")?;
            let (commit, version) = match named {
                Some((commit, name)) => (commit, Some(name)),
                None => (last.clone(), None),
            };
            // A run on the version named did not see what is changed on top of another commit.
            let at_it = commit == last;
            let look = at_it && version.is_some() && !r.dirty;
            let opened = &ws.project().model.root;
            let outside = look && vcs.changed_outside(opened).map_err(|e| e.message)?;
            Ok(Head {
                dirty: at_it && (r.dirty || outside),
                outside,
                commit,
                version,
                left_out: r.left_out,
                vcs,
            })
        })
    }

    /// The version a source names: `written` in its field `field` at `at`, a commit of
    /// project `k`.
    pub(super) fn run_of(
        &mut self,
        k: usize,
        field: &str,
        written: &str,
        at: (&str, usize, usize),
    ) -> Run {
        let head = match self.head(k) {
            Ok(h) => h,
            Err(_) => return Run::NoVersions(k),
        };
        if super::same_commit(written, &head.commit) {
            return Run::Last(k);
        }
        let w = written.trim();
        let named = |o: &Other| o.project == k && o.written.trim().eq_ignore_ascii_case(w);
        if let Some(n) = self.others.iter().position(named) {
            self.others[n].sources += 1;
            return Run::Other(n);
        }
        let Ok(head) = &self.heads[&k] else {
            return Run::NoVersions(k);
        };
        let commit = resolve(&*head.vcs, written);
        // The same commit, written with more or fewer characters.
        let same = |o: &Other| o.project == k && commit.is_ok() && o.commit == commit;
        if let Some(n) = self.others.iter().position(same) {
            self.others[n].sources += 1;
            return Run::Other(n);
        }
        self.others.push(Other {
            project: k,
            written: written.to_string(),
            field: field.to_string(),
            at: (at.0.to_string(), at.1, at.2),
            sources: 1,
            found: commit.is_ok(),
            commit,
            then: None,
            apart: None,
            only_results: false,
        });
        Run::Other(self.others.len() - 1)
    }

    /// How many sources were made on another commit than the one judged. That none was made on it
    /// is known only where each file has its sources and each of them a commit of this project that
    /// is found here.
    pub(super) fn made(&self) -> super::Made {
        let elsewhere = |run: &Run| match run {
            Run::Other(n) => self.others[*n].project == 0 && self.others[*n].found,
            _ => false,
        };
        let sources = self.sources.len();
        let found = self.sources.iter().filter(|s| elsewhere(&s.run)).count();
        let of_a_source = || {
            self.files.iter().all(|f| f.sources > 0)
                && self.events.iter().all(|e| e.source.is_some())
        };
        super::Made {
            elsewhere: found,
            unknown: (self.sources.iter())
                .filter(|s| matches!(s.run, Run::Other(_)) && !elsewhere(&s.run))
                .count(),
            sources,
            none_here: sources > 0 && found == sources && of_a_source(),
        }
    }

    /// The model that another commit of project `k`, whose model as judged is `model`, is read with.
    pub(super) fn model_read<'m>(&'m self, k: usize, model: &'m Model) -> &'m Model {
        self.at.and_then(|a| a.model_now(k)).unwrap_or(model)
    }

    /// The project of `model` as `commit` holds it, or why it cannot be read.
    pub(super) fn project_then(
        &self,
        model: &Model,
        vcs: &dyn Vcs,
        commit: &str,
    ) -> Result<Project, String> {
        // What it could not read as it was (`notes`) are other projects' definitions
        // and ignore files: the items' text is read either way.
        let read = match self.at {
            // Judged at a version, nothing is of the working tree.
            Some(_) => AtVersion::project(model, vcs, commit),
            None => crate::api::version::project_at(model, vcs, commit, &mut Vec::new()),
        };
        read.map_err(|e| e.message).and_then(|r| r)
    }

    /// Read the items at each other commit that a pass was made on, or that may hold a target
    /// deleted since, those `versions` holds aside, and report each commit once.
    pub(super) fn read_others(&mut self, versions: &mut Versions) {
        self.take_results_only();
        let passed: BTreeSet<usize> = (self.events.iter())
            .filter(|e| e.outcome == Some(Verdict::Pass))
            .filter_map(|e| match self.sources[e.source?].run {
                Run::Other(n) => Some(n),
                _ => None,
            })
            .collect();
        let missing: BTreeSet<usize> = (self.missing.iter())
            .filter_map(|m| match self.sources[m.source].run {
                Run::Other(n) => Some(n),
                _ => None,
            })
            .collect();
        for n in passed.union(&missing).copied() {
            // A read that is stopped keeps no version half read: `versions` gets whole ones.
            crate::stop::here();
            let o = &self.others[n];
            let (Ok(commit), Ok(head), Some(m)) = (
                o.commit.clone(),
                &self.heads[&o.project],
                self.world.member(o.project),
            ) else {
                continue;
            };
            let model = self.model_read(o.project, &m.project.model);
            let key = (model.root.clone(), commit.clone());
            if let Some(then) = versions.get(&key) {
                self.others[n].then = Some(then.clone());
                continue;
            }
            match self.project_then(model, &*head.vcs, &commit) {
                Ok(project) => {
                    let then = Arc::new(Then::of(project));
                    versions.insert(key, then.clone());
                    self.others[n].then = Some(then);
                }
                // No pass depends on it.
                Err(_) if !passed.contains(&n) => {}
                Err(why) => {
                    // A model that does not load gives its place in several lines.
                    let why = why.lines().next().unwrap_or_default().trim_end_matches(':');
                    self.others[n].commit = Err(format!("that version cannot be read: {why}"));
                }
            }
        }
        for o in self.others.iter().filter(|o| !o.only_results) {
            let Ok(head) = &self.heads[&o.project] else {
                continue;
            };
            let short = &head.commit[..head.commit.len().min(12)];
            let id = self.world.ids[o.project].unwrap_or_default();
            let whose = match (self.named(), o.project) {
                _ if head.version.is_some() => {
                    let v = head.version.as_deref().unwrap_or_default();
                    format!("version {v} of {id} ({short}), which this model names")
                }
                (None, 0) if self.whose == Whose::Report => {
                    format!("commit {short}, which this report is of")
                }
                (None, _) if self.whose == Whose::Report => {
                    format!("commit {short} of {id}, as this report has it")
                }
                (None, 0) => format!("the project's last commit {short}"),
                (None, _) => format!("the last commit {short} of {id}"),
                (Some(a), 0) => format!("commit {short} of {}, which is judged", a.info.rev),
                (Some(_), _) => format!("commit {short} of {id}, which is judged"),
            };
            let more = match o.sources {
                1 => String::new(),
                n => format!(" (this source and {} more)", n - 1),
            };
            let known = match &o.commit {
                Ok(_) => String::new(),
                Err(why) => format!("; {why}, so whether the items changed since is not known"),
            };
            // Of another project's commit, no version of this one is known.
            let differ = match &o.commit {
                Ok(_) => self.what_differs(o),
                Err(_) => String::new(),
            };
            let way = match (&o.commit, o.project, &head.version) {
                (Ok(c), 0, _) => self.judge_there(&*head.vcs, c),
                (Ok(_), _, Some(v)) => format!(
                    "; run the tests on {v}, or name the version they were made on under `externals`"
                ),
                _ => String::new(),
            };
            let whole = o.sources == self.sources.len() && !way.is_empty();
            if let (Ok(c), 0, true) = (&o.commit, o.project, whole) {
                self.made_on = Some(c[..c.len().min(12)].to_string());
            }
            let (file, line, col) = &o.at;
            self.diagnostics.push(crate::diagnostic::Diagnostic {
                file: file.clone(),
                line: *line,
                col: *col,
                severity: Severity::Warning,
                code: Code::EventsOtherCommit,
                message: format!(
                    "field '{}' names commit '{}', not {whose}: these events were made on another version{more}{differ}{known}{way}",
                    o.field, o.written
                ),
                item: None,
            });
        }
    }

    /// Say of each target that no item has the id of what the run's commit holds under that id:
    /// it was deleted since where the version judged was made on that commit. As it was said
    /// where the commit is not known, is the version judged, or lacks it too.
    pub(super) fn name_deleted(&mut self) {
        // An item may be in what is not read: a listed project that is not available, a file
        // that a sparse checkout leaves out.
        let all = (crate::users::Listed::new(&self.world))
            .unavailable
            .is_empty();
        // Whether the version judged was made on that commit.
        let mut before: HashMap<usize, bool> = HashMap::new();
        for m in &self.missing {
            let Run::Other(n) = self.sources[m.source].run else {
                continue;
            };
            let o = &self.others[n];
            let (Some(then), Ok(commit), Ok(head)) = (&o.then, &o.commit, &self.heads[&o.project])
            else {
                continue;
            };
            let Some(it) = then.items.get(&m.id).and_then(|copies| copies.first()) else {
                continue;
            };
            let short = commit.get(..12).unwrap_or(commit);
            let title = match it.title.is_empty() {
                true => String::new(),
                false => format!(", \"{}\"", it.title),
            };
            let since = *(before.entry(n))
                .or_insert_with(|| head.vcs.in_history(commit, &head.commit).unwrap_or(false));
            let mut command = words!("tyr diff {} --base {short}", self.diff_id(then, it));
            // The name of the version judged is one of the opened project's history.
            match (self.named(), o.project) {
                (Some(a), 0) => {
                    let rev = crate::api::command_word(&a.info.rev);
                    command = words!("{} --head {}", command, rev);
                }
                (Some(_), _) => {
                    let at = head.commit.get(..12).unwrap_or(&head.commit);
                    command = words!("{} --head {}", command, at);
                }
                (None, _) => {}
            }
            if o.project > 0 {
                let id = self.world.ids[o.project].unwrap_or_default();
                command = words!("{} --project {}", command, id);
            }
            let what = match since {
                true if all && head.left_out == 0 => {
                    hint!(", so it was deleted since (`{}`)", command)
                }
                true => hint!(
                    ", but not every file and project is read here, so whether it was deleted is not known (`{}`)",
                    command
                ),
                false => hint!(
                    ", but that commit is not known to come before the version judged (`{}`)",
                    command
                ),
            };
            self.diagnostics[m.diagnostic].message = format!(
                "no item has the id {}: the run's commit {short} has it{title} ({}){what}",
                m.id, it.file
            );
        }
    }

    /// The id of `it`, which only an earlier version has, as a command takes it: its short one
    /// where no other item of that version or of any project now starts so.
    fn diff_id(&self, then: &Then, it: &Item) -> String {
        let short = it.short_id();
        let there = then.items.keys().filter(|id| id.starts_with(short)).count();
        let now = (self.world.members.iter().flatten())
            .any(|m| m.project.items.iter().any(|x| x.id.starts_with(short)));
        match there == 1 && !now {
            true => short.to_string(),
            false => it.id.clone(),
        }
    }

    /// The version judged, where the words name it.
    pub(super) fn named(&self) -> Option<&AtVersion> {
        self.at.filter(|_| self.whose == Whose::Named)
    }

    /// The command that judges the files given at `rev`.
    pub(super) fn command(&self, rev: &str) -> Word {
        let rev = crate::api::name_word(rev);
        let paths: Vec<Word> = (self.paths.iter().map(|p| p.trim()))
            .filter(|p| !p.is_empty())
            .map(crate::api::command_word)
            .collect();
        let project = (self.ws.home_id()).map(|id| format!(" --project {id}"));
        let project = project.unwrap_or_default();
        // A shell may have made the list of a pattern.
        match paths.len() {
            1..=3 => words!("tyr events {}{} --head {}", Word::all(&paths), project, rev),
            _ => words!("tyr events PATH…{} --head {}", project, rev),
        }
    }

    /// Item `r` now beside the item other commit `n` holds.
    fn reading(&self, n: usize, r: ItemRef) -> Reading {
        let o = &self.others[n];
        let (Some(then), Some(m)) = (&o.then, self.world.member(r.project)) else {
            return Reading::NotKnown;
        };
        if let Some(known) = self.readings.known.borrow().get(&(n, r)) {
            return *known;
        }
        crate::stop::here();
        let now = self.world.item(r);
        let read = match then.items.get(&now.id) {
            // Of copies with one id, any: which of them was this one is not known.
            Some(copies) => {
                match (copies.iter()).any(|it| reads_the_same(&m.project.model, it, now)) {
                    true => Reading::Same,
                    false => Reading::Changed,
                }
            }
            None if self.would_be_there(n, &now.file) => Reading::NotThere,
            None => Reading::NotKnown,
        };
        self.readings.known.borrow_mut().insert((n, r), read);
        read
    }

    /// Whether item `r` is known to read otherwise now than at other commit `n`, or not to be
    /// there yet.
    pub(super) fn reads_otherwise(&self, n: usize, r: ItemRef) -> bool {
        self.others[n].project == r.project
            && matches!(self.reading(n, r), Reading::Changed | Reading::NotThere)
    }

    /// Whether other commit `n` would hold an item of `file` if it had it: version control
    /// holds that file (not one it ignores, or one of a submodule), and each file there that
    /// is not as now could be read (its item may have been in another file).
    fn would_be_there(&self, n: usize, file: &str) -> bool {
        let o = &self.others[n];
        let (Ok(commit), Ok(head), Some(m)) = (
            &o.commit,
            &self.heads[&o.project],
            self.world.member(o.project),
        ) else {
            return false;
        };
        let mut held = self.readings.held.borrow_mut();
        let held = (held.entry(o.project))
            .or_insert_with(|| head.vcs.files_at(&head.commit).ok().flatten());
        if !held.as_ref().is_some_and(|h| h.contains(file)) {
            return false;
        }
        let mut readable = self.readings.readable.borrow_mut();
        *readable.entry(n).or_insert_with(|| {
            // Up to the version judged: the working tree, or the commit asked for.
            let to = self.at.map(|_| head.commit.as_str());
            let Ok(changes) = head
                .vcs
                .changed(commit, to, &Reads::new(&m.project.model, &[]))
            else {
                return false;
            };
            (changes.iter())
                .filter(|c| c.status != FileStatus::Added && c.old != c.new)
                .filter(|c| crate::api::history::in_project(&m.project.model, &c.path))
                .all(|c| {
                    crate::stop::here();
                    let text = match c.old.as_deref() {
                        Some(h) => head.vcs.read_content(h),
                        None => head.vcs.read_at(Some(commit), &c.path),
                    };
                    matches!(text, Ok(Some(t)) if !review::stands_for_a_file(&t))
                })
        })
    }

    /// For target `t`, whose events `events` pass it, and `x`, an item it links to: the runs
    /// it passed in when it, or `x`, reads otherwise now than in every one of them. `None`
    /// when one of them read both as they are, or may have; the latter is kept for
    /// [`Judged::unknowns`].
    pub(super) fn since(&self, t: ItemRef, x: Option<ItemRef>, events: &[&Ev]) -> Option<Since> {
        let mut out = Since::default();
        let mut runs = BTreeSet::new();
        let mut last = BTreeSet::new();
        // Whether a run may have read both as they are.
        let mut undecided = false;
        for e in events.iter().filter(|e| e.outcome == Some(Verdict::Pass)) {
            match self.sources[e.source?].run {
                Run::Other(n) => {
                    runs.insert(n);
                }
                Run::Last(k) => {
                    last.insert(k);
                }
                // `unknowns` and the warning about the commit say why.
                Run::NoCommit | Run::NoVersions(_) => undecided = true,
            }
        }
        let both = || std::iter::once(t).chain(x);
        let (mut foreign, mut unread) = (BTreeSet::new(), BTreeSet::new());
        for k in last {
            let of_others: Vec<usize> = both().map(|r| r.project).filter(|p| *p != k).collect();
            if of_others.is_empty() {
                return None;
            }
            foreign.extend(of_others);
            undecided = true;
        }
        for n in runs {
            let o = &self.others[n];
            if o.then.is_none() {
                undecided = true;
                continue;
            }
            // Of the two what is not known, and what changed: either is enough for a mark.
            let mut changed = Vec::new();
            let mut unknown = false;
            for r in both() {
                if r.project != o.project {
                    foreign.insert(r.project);
                    unknown = true;
                    continue;
                }
                match self.reading(n, r) {
                    Reading::Same => {}
                    Reading::Changed => changed.push(r),
                    // A commit without the test is not what the run read.
                    Reading::NotThere if r != t => changed.push(r),
                    Reading::NotThere | Reading::NotKnown => {
                        unread.insert(r);
                        unknown = true;
                        if r == t {
                            changed.clear();
                            break;
                        }
                    }
                }
            }
            match (changed.is_empty(), unknown) {
                (true, false) => return None,
                (true, true) => {
                    undecided = true;
                    continue;
                }
                (false, _) => {}
            }
            for r in changed {
                let name = self.name(r);
                if !out.changed.contains(&name) {
                    out.changed.push(name);
                }
            }
            out.commits.extend(o.commit.clone().ok());
        }
        if undecided {
            self.readings.foreign.borrow_mut().extend(foreign);
            self.readings.unread.borrow_mut().extend(unread);
            return None;
        }
        (!out.commits.is_empty()).then_some(out)
    }

    /// What cannot be known of a pass, each reason once: why no version is compared, items
    /// that none can be compared for, and changes no commit holds. After the statuses.
    pub(super) fn unknowns(&self, types: &[TypeSection]) -> Vec<String> {
        let mut out = Vec::new();
        let passed: BTreeSet<usize> = (self.events.iter())
            .filter(|e| e.outcome == Some(Verdict::Pass))
            .filter_map(|e| e.source)
            .collect();
        let unknown = "whether an item changed since its result is not known";
        let project = |k: usize| match k {
            0 => "the project".to_string(),
            k => format!("project {}", self.world.ids[k].unwrap_or_default()),
        };
        let runs = || passed.iter().map(|&s| self.sources[s].run);
        let without: BTreeSet<usize> = runs()
            .filter_map(|r| match r {
                Run::NoVersions(k) => Some(k),
                _ => None,
            })
            .collect();
        for k in without {
            if let Some(Err(why)) = self.heads.get(&k) {
                out.push(format!(
                    "{unknown}: {} has no version to compare with ({why})",
                    project(k)
                ));
            }
        }
        let unnamed = runs().filter(|r| *r == Run::NoCommit).count();
        if unnamed > 0 {
            let which = match (unnamed, unnamed == passed.len()) {
                (_, true) => "no source names".to_string(),
                (1, _) => "1 source names".to_string(),
                (n, _) => format!("{n} sources name"),
            };
            let which = match unnamed == passed.len() {
                true => format!("{which} the commit of its run"),
                false => format!("{which} no commit of the run"),
            };
            out.push(format!("{unknown}: {which} (a field with `role: commit`)"));
        }
        for &k in self.readings.foreign.borrow().iter() {
            out.push(format!(
                "{unknown} for items of {}: the run names a commit of another project",
                project(k)
            ));
        }
        let mut unread: Vec<String> = (self.readings.unread.borrow().iter())
            .map(|r| self.name(*r))
            .collect();
        unread.sort();
        if !unread.is_empty() {
            let more = match unread.len().saturating_sub(5) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            unread.truncate(5);
            out.push(format!(
                "{unknown} for {}{more}: not in the run's commit, or not readable there",
                unread.join(", ")
            ));
        }
        if passed.is_empty() {
            return out;
        }
        let mut left: Vec<(usize, usize)> = (self.heads.iter())
            .filter_map(|(k, h)| Some((*k, h.as_ref().ok()?.left_out)))
            .filter(|(_, n)| *n > 0)
            .collect();
        left.sort_unstable();
        for (k, n) in left {
            let (s, are, them) = match n {
                1 => ("", "is", "it"),
                _ => ("s", "are", "them"),
            };
            out.push(format!(
                "{n} file{s} of {} {are} left out of this sparse checkout: items in \
                 {them} are not judged",
                project(k)
            ));
        }
        let mut dirty: Vec<usize> = (self.heads.iter())
            .filter(|(_, h)| h.as_ref().is_ok_and(|h| h.dirty))
            .map(|(k, _)| *k)
            .collect();
        dirty.sort_unstable();
        for k in dirty {
            let Ok(h) = &self.heads[&k] else { continue };
            // Asked once, and only here: of files that differ from the commit.
            let changes = match self.world.member(k).filter(|_| !h.outside) {
                Some(m) => {
                    let reads = Reads::new(&m.project.model, &m.project.known_files);
                    let mut c = (h.vcs.changed(&h.commit, None, &reads)).unwrap_or_default();
                    // The files of the run itself are no change of the project.
                    c.retain(|c| {
                        c.status != FileStatus::LeftOut
                            && !c.beside
                            && (k != 0 || !self.inside.contains(&c.path))
                    });
                    if c.is_empty() {
                        continue;
                    }
                    c
                }
                None => Vec::new(),
            };
            let among = match self.reworded(k, h, &changes, types) {
                names if names.is_empty() => String::new(),
                names => format!(", {} among them", first_names(&names)),
            };
            out.push(format!(
                "{} has uncommitted changes{among}; whether the runs saw them is not known",
                project(k)
            ));
        }
        out
    }
}

#[cfg(test)]
mod versions;

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{EventsArgs, EventsResult, Status, judge_with};
    use super::Versions;
    use crate::api::{Access, Workspace};
    use crate::vcs::testing::{git, has_git};

    const MODEL: &str = concat!(
        "vcs: git\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: test\n  - name: req\n    fields:\n      - {name: limit, type: string}\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
        "event_sources:\n  - name: run\n    default_event: result\n",
        "    fields: [{name: commit, type: string, role: commit}]\n",
        "events:\n  - name: result\n    targets: test\n",
        "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
    );

    fn id(kind: char, n: usize) -> String {
        format!("{kind}{n:07x}-0000-4000-8000-000000000000")
    }

    /// `n` requirements in `reqs.md`, each with `text`, and a test of each in `tests.md`.
    fn items(dir: &Path, n: usize, text: &str) {
        let (mut reqs, mut tests) = (String::new(), String::new());
        for k in 0..n {
            reqs += &format!(
                "<tyr-item id=\"{}\" type=\"req\" limit=\"5\">\n{text}\n</tyr-item>\n\n",
                id('a', k)
            );
            tests += &format!(
                "<tyr-item id=\"{}\" type=\"test\">\nT\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n\n",
                id('b', k),
                id('a', k)
            );
        }
        std::fs::write(dir.join("reqs.md"), reqs).unwrap();
        std::fs::write(dir.join("tests.md"), tests).unwrap();
    }

    fn commit(dir: &Path) -> String {
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-qm", "c"]);
        git(dir, &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// A run in which the `n` tests passed at each of `commits`, judged with `versions`.
    fn judged(dir: &Path, n: usize, commits: &[&str], versions: &mut Versions) -> EventsResult {
        let mut log = String::new();
        for c in commits {
            log += &format!("<tyr-event-source type=\"run\" commit=\"{c}\"/>\n");
            for k in 0..n {
                log += &format!("<tyr-event target=\"{}\" status=\"passed\"/>\n", id('b', k));
            }
        }
        std::fs::write(dir.join("run.log"), log).unwrap();
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            ..Default::default()
        };
        judge_with(&ws, &args, versions).unwrap()
    }

    fn count(r: &EventsResult, s: Status) -> usize {
        r.types[0].through[0].counts.get(&s).copied().unwrap_or(0)
    }

    /// A repository of `n` requirements and tests, and the first commit.
    fn repository(dir: &Path, n: usize) -> String {
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        items(dir, n, "Within 9 s.");
        git(dir, &["init", "-q"]);
        commit(dir)
    }

    /// <tyr-item id="45dc35ec-7375-4c4a-83fc-1dee4a7a19bb" type="unittest">
    /// A run on an earlier commit starts as many git processes for 300 requirements as for
    /// 3, and one on the last commit reads no version; what was read at a commit is kept by
    /// who gives it back, so that judging again reads no version either, and the answer is
    /// the same.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_commit_is_read_once() {
        if !has_git() {
            return;
        }
        let runs = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            let dir = crate::store::canonical(d.path()).unwrap();
            let first = repository(&dir, n);
            items(&dir, n, "Within 5 s.");
            let last = commit(&dir);
            let mut versions = Versions::default();
            let mut told = Vec::new();
            for commits in [&[last.as_str()][..], &[&first, &first[..9]], &[&first]] {
                let _ = crate::vcs::take_runs();
                let r = judged(&dir, n, commits, &mut versions);
                let runs = crate::vcs::take_runs();
                let read = runs.iter().filter(|r| r[0] == "ls-tree");
                told.push((runs.len(), read.count(), count(&r, Status::OutdatedPass)));
            }
            assert_eq!(told[0].1, 0, "the last commit: {told:?}");
            assert!(told[1].1 > 0, "an earlier one: {told:?}");
            assert_eq!(told[2].2, n, "kept: {told:?}");
            assert_eq!(told[2].1, told[0].1, "kept: {told:?}");
            assert_eq!((told[0].2, told[1].2), (0, n));
            told.iter().map(|t| t.0).collect::<Vec<_>>()
        };
        assert_eq!(runs(3), runs(300));
    }

    /// <tyr-item id="59a00000-7c1e-4b52-9e0d-3f6a1b8c2d06" type="unittest">
    /// Judging a run at an earlier version starts as many git processes for 300 requirements as
    /// for 3, and nothing changed since is a mark there.
    /// <tyr-link type="verifies" target="ad2b3f7a-ad86-4006-8217-d183e52a3335"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_version_costs_no_process_per_item() {
        if !has_git() {
            return;
        }
        let runs = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            let dir = crate::store::canonical(d.path()).unwrap();
            let first = repository(&dir, n);
            items(&dir, n, "Within 5 s.");
            commit(&dir);
            // Writes the run's file.
            judged(&dir, n, &[&first], &mut Versions::default());
            let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let args = EventsArgs {
                paths: vec!["run.log".into()],
                head: Some(first),
                ..Default::default()
            };
            let _ = crate::vcs::take_runs();
            let r = judge_with(&ws, &args, &mut Versions::default()).unwrap();
            assert_eq!(count(&r, Status::Pass), n);
            assert_eq!(r.warnings, 0);
            crate::vcs::take_runs().len()
        };
        assert_eq!(runs(3), runs(300));
    }

    /// <tyr-item id="0041dbf6-2deb-49b9-98db-b596d064f55e" type="unittest">
    /// A target that no item has the id of is named, with its title and file, from the commit
    /// of the run it is in, also one that did not pass: as deleted since where the version
    /// judged was made on that commit, and not so on another branch. It is `deleted, or
    /// mistyped` for a commit that lacks it, though that of another run here has it, for the
    /// last commit, one that is not there and none; and a model without version control.
    /// <tyr-link type="verifies" target="549e47d4-5a71-4939-b3b0-430240b7986d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_target_deleted_since() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        let first = repository(&dir, 1);
        items(&dir, 2, "Within 9 s.");
        let second = commit(&dir);
        items(&dir, 1, "Within 9 s.");
        let last = commit(&dir);
        git(&dir, &["switch", "-qc", "side", &first]);
        items(&dir, 3, "Within 9 s.");
        let side = commit(&dir);
        git(&dir, &["switch", "-q", "-"]);
        // What is said of the target `t` of each run, in order.
        let said = |runs: &[(&str, usize)], head: Option<&str>| -> Vec<String> {
            let mut log = String::new();
            for (c, t) in runs {
                let commit = match c.is_empty() {
                    true => String::new(),
                    false => format!(" commit=\"{c}\""),
                };
                log += &format!("<tyr-event-source type=\"run\"{commit}/>\n");
                log += &format!(
                    "<tyr-event target=\"{}\" status=\"failed\"/>\n",
                    id('b', *t)
                );
            }
            std::fs::write(dir.join("run.log"), log).unwrap();
            let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let args = EventsArgs {
                paths: vec!["run.log".into()],
                head: head.map(str::to_string),
                ..Default::default()
            };
            let r = judge_with(&ws, &args, &mut Versions::default()).unwrap();
            let missing = |d: &&crate::diagnostic::Diagnostic| {
                d.code == crate::diagnostic::Code::EventTargetMissing
            };
            (r.diagnostics.iter().filter(missing))
                .map(|d| {
                    assert_eq!(d.severity, crate::diagnostic::Severity::Error);
                    d.message.clone()
                })
                .collect()
        };
        let unknown = |t: usize| format!("no item has the id {}: deleted, or mistyped", id('b', t));
        let has = |c: &str, t: usize| {
            let c = &c[..12];
            format!(
                "no item has the id {}: the run's commit {c} has it, \"T\" (tests.md)",
                id('b', t)
            )
        };
        let since = |c: &str, more: &str| {
            let command = format!("tyr diff b0000001 --base {}{more}", &c[..12]);
            format!("{}, so it was deleted since (`{command}`)", has(c, 1))
        };
        let gone = "0123456789abcdef";
        assert_eq!(
            said(
                &[
                    (&second, 1),
                    (&second[..9], 1),
                    (&first, 1),
                    (&last, 1),
                    (gone, 1),
                    ("", 1)
                ],
                None
            ),
            [
                since(&second, ""),
                since(&second, ""),
                unknown(1),
                unknown(1),
                unknown(1),
                unknown(1)
            ]
        );
        assert_eq!(
            said(&[(&side, 2), (&second, 2)], None),
            [
                format!(
                    "{}, but that commit is not known to come before the version judged (`tyr diff b0000002 --base {}`)",
                    has(&side, 2),
                    &side[..12]
                ),
                unknown(2)
            ]
        );
        // Judged at a version: that one has it, one after it does not, and one before it
        // was not made on the run's commit.
        assert!(said(&[(&last, 1)], Some(&second)).is_empty());
        let at = format!(" --head {last}");
        assert_eq!(said(&[(&second, 1)], Some(&last)), [since(&second, &at)]);
        let earlier = said(&[(&second, 1)], Some(&first));
        assert!(
            earlier[0].contains("not known to come before"),
            "{earlier:?}"
        );
        std::fs::write(dir.join("tyr-model.yaml"), MODEL.replace("vcs: git\n", "")).unwrap();
        assert_eq!(said(&[(&second, 1)], None), [unknown(1)]);
    }

    /// <tyr-item id="6b2cfff8-67c9-4794-93a7-8476b5cff129" type="unittest">
    /// Only a change of what a reviewer reads marks a pass: not an item moved to another
    /// file, a link or an item added, nor a field whose type the model changed, though
    /// its value then reads as another kind; a field's value does, but for a test that passed
    /// again in a run without a commit. A requirement new since the
    /// run is marked, and one whose file version control holds as a stand-in (Git LFS) is
    /// not, since what it said is not known.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_is_a_change() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        let first = repository(&dir, 2);
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).unwrap();
        let outdated = |commit: &str| {
            let r = judged(&dir, 2, &[commit], &mut Versions::default());
            count(&r, Status::OutdatedPass)
        };
        let model = MODEL.replace("name: limit, type: string", "name: limit, type: int");
        assert_ne!(model, MODEL);
        std::fs::write(dir.join("tyr-model.yaml"), &model).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        std::fs::rename(dir.join("reqs.md"), dir.join("sub/moved.md")).unwrap();
        let tests = read("tests.md");
        let link = format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id('a', 0));
        let more = format!("{link}{}", link.replace(&id('a', 0), &id('a', 1)));
        std::fs::write(dir.join("tests.md"), tests.replace(&link, &more)).unwrap();
        let second = commit(&dir);
        assert_eq!(outdated(&first), 0);
        let moved = read("sub/moved.md");
        std::fs::write(
            dir.join("sub/moved.md"),
            moved.replacen("limit=\"5\"", "limit=\"6\"", 1),
        )
        .unwrap();
        assert_eq!(outdated(&second), 0, "the last commit: not known");
        commit(&dir);
        assert_eq!(outdated(&second), 1, "a field's value");
        let r = judged(&dir, 2, &[&second, ""], &mut Versions::default());
        let counts = [Status::OutdatedPass, Status::Pass].map(|s| count(&r, s));
        assert_eq!(counts, [0, 2], "passed again, in a run without a commit");
        std::fs::write(dir.join("sub/moved.md"), &moved).unwrap();
        // The second requirement is not in the commit: its file there is empty, then a
        // pointer to what Git LFS keeps elsewhere.
        for (there, marked) in [
            ("", 1),
            (
                "version https://git-lfs.github.com/spec/v1\noid sha256:0\nsize 9\n",
                0,
            ),
        ] {
            let at = moved
                .find(&format!("<tyr-item id=\"{}\"", id('a', 1)))
                .unwrap();
            std::fs::write(dir.join("sub/moved.md"), &moved[..at]).unwrap();
            std::fs::write(dir.join("other.md"), there).unwrap();
            let c = commit(&dir);
            std::fs::write(dir.join("other.md"), &moved[at..]).unwrap();
            commit(&dir);
            assert_eq!(outdated(&c), marked, "{there}");
        }
    }

    /// <tyr-item id="0a1e0968-7053-492d-8ebf-10c183f55bef" type="unittest">
    /// Results committed after the run they are of are no other version: added in one commit
    /// or in two, or written over the results before, read here, in a repository above the
    /// project too. Everything beside them makes it another: a byte in a file that holds no
    /// item, also outside the project; a file only named like a result, or one that is one but
    /// was not given; a result renamed or removed; a link to one; a file with items and events
    /// in one; a merge, though it adds only results; a commit without a file; and a change
    /// taken back in the next commit.
    /// <tyr-link type="verifies" target="aa47f496-a2c4-4085-a968-7987a1ade370"></tyr-link>
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_results_are_no_other_version() {
        if !has_git() {
            return;
        }
        // What is done after the run at `first`, in the project below the repository, and
        // whether the last commit still counts as `first`.
        type Step<'a> = &'a dyn Fn(&Path, &str);
        let counts = |steps: &[Step]| -> bool {
            let d = tempfile::tempdir().unwrap();
            let top = crate::store::canonical(d.path()).unwrap();
            let dir = top.join("proj");
            std::fs::create_dir_all(dir.join("results")).unwrap();
            std::fs::write(top.join("lib.c"), "int limit = 9;\n").unwrap();
            std::fs::write(dir.join("results/old.log"), result("0000000")).unwrap();
            std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
            items(&dir, 1, "Within 9 s.");
            git(&top, &["init", "-q"]);
            let first = commit(&top);
            for s in steps {
                s(&dir, &first);
            }
            let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let mut args = EventsArgs {
                paths: vec!["results/*.log".into(), "results/*.md".into()],
                strict: true,
                ..Default::default()
            };
            args.paths
                .retain(|p| super::super::files(&ws, std::slice::from_ref(p)).is_ok());
            // Of what is read, `old.log` names a commit that is not there.
            let r = judge_with(&ws, &args, &mut Versions::default()).unwrap();
            let warned = |d: &&crate::diagnostic::Diagnostic| {
                d.code == crate::diagnostic::Code::EventsOtherCommit && d.message.contains(&first)
            };
            let told = r
                .notes
                .iter()
                .any(|n| n.contains("taken as the version tested"));
            let other = r.diagnostics.iter().filter(warned).count();
            assert_eq!(told, other == 0, "{:?} {:?}", r.notes, r.diagnostics);
            told
        };
        fn result(commit: &str) -> String {
            format!(
                "<tyr-event-source type=\"run\" commit=\"{commit}\"/>\n<tyr-event target=\"{}\" status=\"passed\"/>\n",
                id('b', 0)
            )
        }
        let write = |dir: &Path, f: &str, text: &str| std::fs::write(dir.join(f), text).unwrap();
        let run: Step = &|dir, c| write(dir, "results/a.log", &result(c));
        let save: Step = &|dir, _| {
            commit(dir);
        };
        assert!(counts(&[run, save]), "added");
        let again: Step = &|dir, c| write(dir, "results/b.log", &result(c));
        assert!(counts(&[run, save, again, save]), "in two commits");
        let over: Step = &|dir, c| write(dir, "results/old.log", &result(c));
        assert!(counts(&[over, save]), "written over");

        let outside: Step = &|dir, _| write(dir, "../lib.c", "int limit = 8;\n");
        assert!(!counts(&[run, outside, save]), "one other byte");
        assert!(
            !counts(&[run, save, outside, save]),
            "one other byte, later"
        );
        assert!(
            !counts(&[outside, save, run, save]),
            "one other byte, before"
        );
        let back: Step = &|dir, _| write(dir, "../lib.c", "int limit = 9;\n");
        assert!(!counts(&[outside, save, run, back, save]), "taken back");
        let named: Step = &|dir, _| write(dir, "results/c.log", "3 tests passed\n");
        assert!(!counts(&[run, named, save]), "only named like a result");
        let not_given: Step = &|dir, c| {
            write(dir, "results/a.txt", &result(c).replace("passed", "failed"));
        };
        assert!(!counts(&[run, not_given, save]), "not read here");
        let renamed: Step = &|dir, _| {
            std::fs::rename(dir.join("results/old.log"), dir.join("results/new.log")).unwrap();
        };
        assert!(!counts(&[run, renamed, save]), "renamed");
        let removed: Step = &|dir, _| std::fs::remove_file(dir.join("results/old.log")).unwrap();
        assert!(!counts(&[run, removed, save]), "removed");
        let both: Step = &|dir, c| {
            let item = format!(
                "{}\n<tyr-item id=\"{}\" type=\"req\">\nMore.\n</tyr-item>\n",
                result(c),
                id('a', 9)
            );
            write(dir, "results/d.md", &item);
        };
        assert!(!counts(&[run, both, save]), "a file of the project");
        let empty: Step = &|dir, _| {
            git(dir, &["commit", "-q", "--allow-empty", "-m", "c"]);
        };
        assert!(!counts(&[run, save, empty]), "without a file");
        // A merge of two commits that each only add results.
        let side: Step = &|dir, _| {
            git(dir, &["switch", "-qc", "side"]);
        };
        let join: Step = &|dir, c| {
            git(dir, &["switch", "-qc", "line", c]);
            write(dir, "results/b.log", &result(c));
            commit(dir);
            git(dir, &["merge", "-q", "--no-edit", "side"]);
        };
        assert!(!counts(&[side, run, save, join]), "a merge");
        // A link is made without the file system's leave: as version control holds it.
        let link: Step = &|dir, _| {
            let blob = git(dir, &["hash-object", "-w", "results/old.log"]);
            let entry = format!("120000,{},proj/results/link.log", blob.trim());
            git(dir, &["add", "-A"]);
            git(dir, &["update-index", "--add", "--cacheinfo", &entry]);
            git(dir, &["commit", "-qm", "c"]);
            write(dir, "results/link.log", &result("0000000"));
        };
        assert!(!counts(&[run, link]), "a link");
    }
}
