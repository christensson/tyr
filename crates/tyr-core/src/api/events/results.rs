//! What a UI shows of a run (ADR 0060): `tyr events --strict` of the files a person named to
//! it, as one flat list with the lines around it, and when it has to be judged again. The
//! terminal UI and the web UI draw it line by line: neither decides a verdict, an order or a
//! word of its own, nor when an answer is out of date.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

use super::outdated::Versions;
use super::words::{
    count_of, judged_line, outdated_lines, qualified, section_counts, verdict_words,
};
use super::{
    EventsArgs, EventsResult, OpenRow, Status, TypeSection, Verdict, glob_dir, letter, open, plain,
};
use crate::api::coverage::may_be_in_line;
use crate::api::{Workspace, command_word};
use crate::diagnostic::{Code, Severity};
use crate::disk::{Stamp, racy};

/// The files a person named, and the version to judge them at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResultsArgs {
    /// Files or globs, as `tyr events` takes them.
    pub paths: Vec<String>,
    /// As `tyr events --head`; the working tree without.
    pub head: Option<String>,
}

/// A run as a UI shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Results {
    /// Why nothing is judged: no file matches, the model has no event types. Every other field
    /// but `command` is empty then.
    pub refused: Option<String>,
    /// The last line of `tyr events --strict`; where that says `ok`, `nothing open`.
    pub verdict: String,
    /// `--strict` fails.
    pub failed: bool,
    /// What makes the verdict less sure than it looks, in one line.
    pub alert: Option<String>,
    /// The counts of each event type, a line each.
    pub counts: Vec<String>,
    /// What it was judged by: "against the project as it is now", or "at v0.9 (…): …".
    pub against: String,
    /// The command whose output is the evidence.
    pub command: String,
    /// What is open ([`open`]) with what the model excuses, then the problems, notes and files
    /// read, then what is not open: so each item and target judged is in a row.
    pub rows: Vec<OpenRow>,
    /// How many of the rows, the first ones, are of what is open.
    pub open: usize,
    /// Where each file named in the rows is.
    files: Vec<(String, PathBuf)>,
}

/// The groups after what [`open`] gives.
const PROBLEMS: &str = "problems in the events";
const NOTES: &str = "notes";
const FILES: &str = "files read";
const NOT_JUDGED: &str = "listed only, since the model gives no outcome";
const TARGETS_PASS: &str = "other targets that pass";

/// Beside when it was judged; and beside the command.
pub const NOT_THE_EVIDENCE: &str = "this view is not the evidence";
pub const THE_EVIDENCE: &str = "the evidence is what this gives:";
/// Why an answer shown is out of date, until it is judged again.
pub const FILES_CHANGED: &str = "the result files changed";
pub const PROJECT_CHANGED: &str = "the project changed";
/// The project as it lies on disk does not load: nothing can be judged by it.
pub const PROJECT_UNREAD: &str = "the project cannot be read as it is now";
/// An answer shown again after another view, until the files were looked at.
pub const LOOKING: &str = "looking whether the result files changed";
/// Said once it is.
pub const JUDGED_AGAIN: &str = "result files changed: judged again";
/// Where nobody named files.
pub const NONE_NAMED: &str = "no result files named: start with `tyr events PATH… --tui`";

impl Results {
    /// Where the file a row names is.
    pub fn path(&self, file: &str) -> Option<&Path> {
        let found = self.files.iter().find(|(name, _)| name == file);
        found.map(|(_, path)| path.as_path())
    }

    /// The row that is what `was` was in an earlier answer, near place `k`: the same item,
    /// target or line of a file, below the same item and in the same group where it can be.
    pub fn row_again(&self, was: &[OpenRow], k: usize) -> Option<usize> {
        let row = was.get(k)?;
        let same = |r: &OpenRow| {
            (r.level, &r.id, &r.project, &r.name) == (row.level, &row.id, &row.project, &row.name)
                && r.file == row.file
                && (!row.id.is_empty() || (r.line, &r.text) == (row.line, &row.text))
        };
        let above = |rows: &[OpenRow], k: usize, level: u8| {
            let at = rows[..k].iter().rposition(|r| r.level < level)?;
            Some((rows[at].id.clone(), rows[at].word.clone()))
        };
        let under = above(was, k, row.level);
        let mut all = (0..self.rows.len()).filter(|&n| same(&self.rows[n]));
        let first = all.clone().next();
        all.find(|&n| above(&self.rows, n, row.level) == under)
            .or(first)
    }
}

/// The project's items as earlier commits held them, kept from one judgement to the next.
#[derive(Clone, Default)]
pub struct Kept(Arc<Mutex<Versions>>);

/// How many commits [`Kept`] holds at most when a judgement starts: each holds every item.
const COMMITS_KEPT: usize = 8;

/// Judge the files `args` names, as `tyr events --strict` does.
pub fn results(ws: &Workspace, args: &ResultsArgs, kept: &Kept) -> Results {
    let command = command(ws, args);
    match judge(ws, args, kept) {
        Ok(r) => Results { command, ..r },
        Err(e) => Results {
            refused: Some(e.message),
            command,
            ..Results::default()
        },
    }
}

fn judge(ws: &Workspace, args: &ResultsArgs, kept: &Kept) -> crate::Result<Results> {
    let args = EventsArgs {
        paths: args.paths.clone(),
        head: args.head.clone(),
        strict: true,
        ..EventsArgs::default()
    };
    let at = super::at_version(ws, &args)?;
    let judged = at.as_ref().map_or(ws, |a| &a.ws);
    // Taken out while it is used: a judgement that is stopped leaves none half read.
    let lock = || kept.0.lock().unwrap_or_else(PoisonError::into_inner);
    let mut versions = std::mem::take(&mut *lock());
    if versions.len() > COMMITS_KEPT {
        versions.clear();
    }
    let r = super::judge_at(judged, at.as_ref(), &args, &mut versions)?;
    *lock() = versions;
    let found = super::files(judged, &args.paths)?;
    let names = super::labels(judged, &found).into_iter().map(|(n, _)| n);
    let files = names.zip(found.into_iter().map(|(p, _)| p)).collect();
    let (rows, open) = rows(judged, &r);
    Ok(Results {
        refused: None,
        failed: !r.ok,
        verdict: match r.ok {
            true => format!("nothing open: {}", verdict_words(&r)),
            false => format!("{}: {}", r.overall().word(), verdict_words(&r)),
        },
        alert: alert(&r, notes(&r).len()),
        counts: (r.types.iter())
            .map(|t| match r.types.len() {
                1 => section_counts(t),
                _ => format!("{}: {}", t.label, section_counts(t)),
            })
            .collect(),
        against: match &r.head {
            Some(h) => judged_line(h).trim_start_matches("judged ").to_string(),
            None => "against the project as it is now".to_string(),
        },
        command: String::new(),
        rows,
        open,
        files,
    })
}

/// `tyr events PATH… --strict`, from the directory the UI was started in.
fn command(ws: &Workspace, args: &ResultsArgs) -> String {
    let named: Vec<String> = (args.paths.iter())
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(command_word)
        .collect();
    let project = ws.home_id().map(|id| format!("--project {id} "));
    let head = args.head.as_deref().map(command_word);
    format!(
        "tyr {}events {}{} --strict",
        project.unwrap_or_default(),
        named.join(" "),
        head.map_or(String::new(), |h| format!(" --head {h}")),
    )
}

/// What a reader must know beside the verdict, whatever row is in sight.
fn alert(r: &EventsResult, notes: usize) -> Option<String> {
    let sources = || r.types.iter().flat_map(|t| &t.sources);
    let mut places = HashSet::new();
    let mut other = HashSet::new();
    for s in sources() {
        places.insert((&s.file, s.line));
        if s.other_commit {
            other.insert((&s.file, s.line));
        }
    }
    let mut said = Vec::new();
    if !other.is_empty() {
        said.push(match places.len() {
            1 => "made on another commit".to_string(),
            n => format!("{} of {n} sources made on another commit", other.len()),
        });
    }
    if (r.diagnostics.iter()).any(|d| d.code == Code::ExternalVersionUnnamed) {
        said.push("not every project is judged at its version then".to_string());
    }
    let mut below = Vec::new();
    if !r.diagnostics.is_empty() {
        below.push(count_of(r.diagnostics.len(), "problem"));
    }
    if notes > 0 {
        below.push(count_of(notes, "note"));
    }
    if !below.is_empty() {
        said.push(format!("{} below", below.join(" and ")));
    }
    (!said.is_empty()).then(|| said.join("; "))
}

/// The lines of `tyr events` that stand beside its lists: what to do about outdated passes,
/// where a missing link may be, whose run it is, files that hold nothing, and what is not known.
fn notes(r: &EventsResult) -> Vec<String> {
    let of_type = |t: &TypeSection| {
        let may_be = t.through.iter().filter_map(|x| {
            let line = may_be_in_line(&x.may_be_in)?;
            Some(format!("through {}: {line}", x.link))
        });
        outdated_lines(t)
            .into_iter()
            .chain(may_be)
            .collect::<Vec<_>>()
    };
    (r.types.iter().flat_map(of_type))
        .chain(r.whose_run.clone())
        .chain(r.without_events())
        .chain(r.notes.iter().cloned())
        .collect()
}

/// Every row, and how many are of what is open.
fn rows(ws: &Workspace, r: &EventsResult) -> (Vec<OpenRow>, usize) {
    let mut out = open(ws, r);
    let excused = (out.iter()).position(|r| r.level == 0 && r.word == super::EXCUSED);
    let n = excused.unwrap_or(out.len());
    let mut group = |word: &str, title: String, rows: Vec<OpenRow>, n: usize| {
        if !rows.is_empty() {
            out.push(OpenRow {
                word: word.to_string(),
                title,
                text: n.to_string(),
                ..OpenRow::default()
            });
            out.extend(rows);
        }
    };
    let problems: Vec<OpenRow> = (r.diagnostics.iter())
        .map(|d| OpenRow {
            level: 1,
            word: match d.severity {
                Severity::Error => format!("error[{}]", d.code),
                Severity::Warning => format!("warning[{}]", d.code),
            },
            text: match &d.item {
                Some(item) => format!("{item}: {}", d.message),
                None => d.message.clone(),
            },
            file: d.file.clone(),
            line: d.line,
            ..OpenRow::default()
        })
        .collect();
    let count = problems.len();
    group(PROBLEMS, String::new(), problems, count);
    let notes: Vec<OpenRow> = (notes(r).into_iter())
        .map(|text| OpenRow {
            level: 1,
            text,
            ..OpenRow::default()
        })
        .collect();
    let count = notes.len();
    group(NOTES, String::new(), notes, count);
    let files: Vec<OpenRow> = (r.files.iter())
        .map(|f| OpenRow {
            level: 1,
            text: format!(
                "{} in {}",
                count_of(f.events, "event"),
                count_of(f.sources, "source")
            ),
            file: f.file.clone(),
            line: 1,
            ..OpenRow::default()
        })
        .collect();
    let count = files.len();
    group(FILES, String::new(), files, count);
    // What is not open: the items of each status `--strict` accepts, each with its targets.
    let several = r.types.len() > 1;
    for status in Status::ALL.into_iter().filter(|s| s.accepted()) {
        for t in &r.types {
            for x in &t.through {
                let items = || x.items.iter().filter(|i| i.status == status);
                let mut held = Vec::new();
                for i in items() {
                    held.push(OpenRow {
                        level: 1,
                        id: i.item.id.clone(),
                        project: i.item.project.clone(),
                        name: qualified(&i.item),
                        title: i.item.title.clone(),
                        text: (i.excused_by())
                            .map_or(String::new(), |k| format!("rule {}", letter(k))),
                        ..OpenRow::default()
                    });
                    held.extend(i.targets.iter().map(|l| {
                        let of = ws.summary_ref(l.at);
                        let (word, text) = match l.out_of_scope {
                            Some(k) => (Status::OutOfScope.word(), format!("rule {}", letter(k))),
                            None => (l.outcome.word(), String::new()),
                        };
                        OpenRow {
                            level: 2,
                            word: word.to_string(),
                            id: l.id.clone(),
                            project: of.project,
                            name: l.name.clone(),
                            title: of.title,
                            text,
                            ..OpenRow::default()
                        }
                    }));
                }
                let title = match (several, t.through.len() > 1) {
                    (_, true) => format!("{} through {}", t.label, x.link),
                    (true, false) => t.label.clone(),
                    _ => String::new(),
                };
                group(status.word(), title, held, items().count());
            }
        }
    }
    // The targets that no row names yet for their type: those that pass beside another that does
    // not, or link to nothing, and those the model does not judge.
    for t in &r.types {
        let through = format!("{} through ", t.label);
        let mut of_type = false;
        let named: HashSet<(Option<String>, String)> = (out.iter())
            .filter(|r| {
                if r.level == 0 {
                    of_type = !several || r.title == t.label || r.title.starts_with(&through);
                }
                of_type && r.level == 2
            })
            .map(|r| (r.project.clone(), r.id.clone()))
            .collect();
        let title = if several {
            t.label.clone()
        } else {
            String::new()
        };
        let judged = t.outcome.is_some();
        let left: Vec<OpenRow> = (t.targets.iter())
            .filter(|t| !judged || t.outcome == Some(Verdict::Pass))
            .filter(|t| !judged || !named.contains(&(t.item.project.clone(), t.item.id.clone())))
            .map(|t| OpenRow {
                level: 2,
                word: t.outcome.map_or("", Verdict::word).to_string(),
                id: t.item.id.clone(),
                project: t.item.project.clone(),
                name: qualified(&t.item),
                title: t.item.title.clone(),
                text: count_of(t.events.len(), "event"),
                ..OpenRow::default()
            })
            .collect();
        let count = left.len();
        let word = if judged { TARGETS_PASS } else { NOT_JUDGED };
        if !left.is_empty() {
            out.push(OpenRow {
                word: word.to_string(),
                title,
                text: count.to_string(),
                ..OpenRow::default()
            });
            out.extend(left);
        }
    }
    (out, n)
}

/// The files a person named as they are on disk, to see that they changed.
#[derive(Debug, Clone)]
pub struct Files {
    /// Each file found, or why there are none.
    found: Result<Vec<(PathBuf, Stamp)>, String>,
    /// The places where another one may appear: the directories of the globs and files, and
    /// each place a plain name may be at.
    around: Vec<(PathBuf, Stamp)>,
    /// The commit `--head` names: a tag or a branch may move.
    head: Option<String>,
    taken: SystemTime,
}

impl Files {
    /// Look the names up.
    pub fn find(ws: &Workspace, args: &ResultsArgs) -> Files {
        let paths = &args.paths;
        let taken = SystemTime::now();
        let mut around: Vec<PathBuf> = Vec::new();
        for raw in paths.iter().map(|p| p.trim()).filter(|p| !p.is_empty()) {
            let raw = &plain(Path::new(raw));
            let at = glob_dir(raw).unwrap_or(raw);
            around.extend(ws.bases().iter().map(|b| b.join(at)));
        }
        let mut stamp = |p: PathBuf| {
            let s = crate::store::stamp_followed(&p);
            (p, s)
        };
        // Before the lookup, so that a file that comes meanwhile is seen at the next look.
        let mut before: Vec<_> = around.into_iter().map(&mut stamp).collect();
        let found = super::files(ws, paths).map_err(|e| e.message);
        let found = found.map(|f| f.into_iter().map(|(p, _)| stamp(p)).collect::<Vec<_>>());
        for (p, _) in found.iter().flatten() {
            let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
            if !before.iter().any(|(b, _)| *b == dir) {
                before.push(stamp(dir));
            }
        }
        Files {
            found,
            around: before,
            head: head_commit(ws, args),
            taken,
        }
    }

    /// Them again: looked up again when a file may have come, else each looked at.
    pub fn again(&self, ws: &Workspace, args: &ResultsArgs, walk: bool) -> Files {
        let moved = |(p, s): &(PathBuf, Stamp)| crate::store::stamp_followed(p) != *s;
        if walk || self.found.is_err() || self.around.iter().any(moved) {
            return Files::find(ws, args);
        }
        let taken = SystemTime::now();
        let mut now = self.clone();
        for (p, s) in now.found.iter_mut().flatten() {
            *s = crate::store::stamp_followed(p);
        }
        now.head = head_commit(ws, args);
        now.taken = taken;
        now
    }

    fn same(&self, other: &Files) -> bool {
        self.found == other.found && self.head == other.head
    }

    /// Written so shortly before they were looked at that they may be written still, or be
    /// written again without a stamp of another time.
    fn fresh(&self) -> bool {
        (self.found.iter().flatten()).any(|(_, s)| racy(s, self.taken))
    }
}

fn head_commit(ws: &Workspace, args: &ResultsArgs) -> Option<String> {
    let shown = ws.vcs().ok()?.show(args.head.as_deref()?).ok()?;
    Some(shown.commit.id)
}

/// What to do after a look at the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// The answer stands.
    Stands,
    /// They changed, and may be written still: the answer is out of date.
    Wait,
    /// They are to be judged: `changed` when the answer is out of date by them.
    Judge { changed: bool },
}

/// How long files that go on changing are waited for before they are judged as they are.
pub const LONGEST_WAIT: Duration = Duration::from_secs(15);

/// When to judge again: once the files stay as they are for a while, at the latest after
/// [`LONGEST_WAIT`], and at once when there are none.
#[derive(Debug, Clone, Default)]
pub struct Watch {
    judged: Option<Files>,
    /// Since when they are other files than those judged.
    since: Option<SystemTime>,
}

impl Watch {
    /// They were judged as `files`, looked up before they were read.
    pub fn judged(&mut self, files: Files) {
        self.judged = Some(files);
        self.since = None;
    }

    /// The files as last judged, to be looked at again.
    pub fn files(&self) -> Option<&Files> {
        self.judged.as_ref()
    }

    pub fn looked(&mut self, now: &Files) -> Next {
        let Some(judged) = &mut self.judged else {
            return Next::Judge { changed: false };
        };
        if now.same(judged) {
            self.since = None;
            // Written in the same tick after they were read: only another read can tell.
            if judged.fresh() && !now.fresh() {
                return Next::Judge { changed: false };
            }
            judged.around.clone_from(&now.around);
            return Next::Stands;
        }
        let since = *self.since.get_or_insert(now.taken);
        let waited = now.taken.duration_since(since).unwrap_or_default();
        match now.found.is_err() || !now.fresh() || waited >= LONGEST_WAIT {
            true => Next::Judge { changed: true },
            false => Next::Wait,
        }
    }
}

#[cfg(test)]
mod tests;
