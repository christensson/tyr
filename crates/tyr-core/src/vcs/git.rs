//! Git, by running the `git` program (`git.exe` on Windows, found on `PATH`), from the
//! project root. Paths are given and read relative to that directory (`--relative`, `./`),
//! so a project inside a larger repository works, on every platform, without converting
//! repository paths. Output is read as UTF-8, lossily, and CRLF line ends are accepted.
//!
//! File contents come from one `git cat-file --batch` process, started on first use and
//! kept for the life of the [`Git`] value (shared by those of one folder within a command,
//! [`once`]), rather than one `git show` per file. History is
//! read from a single `git log --raw` as it runs, and the process is stopped when the
//! caller has enough. Content handles are blob ids.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use super::{
    Apart, Commit, CommitChanges, CommitStream, FileChange, FileStatus, Held, HeldAs, Hunk, Mode,
    Named, Position, Reads, Ref, RefKind, Revision, Search, Vcs, WatchPaths, When, once,
};
use crate::{Result, bail, err};

/// How many ids one call of git takes: Windows allows 32,767 characters in all.
const PER_CALL: usize = 400;

pub struct Git {
    root: PathBuf,
    cat: Cat,
    /// Set for a folder of a repository that need not be there any more ([`Git::held`]).
    /// Dropped after `cat`, which runs in its folder.
    held: Option<HeldIn>,
}

/// What stands in for the work tree of a repository, whose folder a [`Git`] tells of may be
/// gone, or another one by now: git names paths from the folder it runs in, so that an empty
/// one is made for it at the same place of an empty work tree. Nothing of the real one is read.
struct HeldIn {
    /// The top of the real work tree.
    top: PathBuf,
    git_dir: PathBuf,
    tree: crate::store::Scratch,
}

/// A `git cat-file --batch`, once it was needed.
pub(super) type Cat = Rc<RefCell<Option<CatFile>>>;

/// A running `git cat-file --batch`.
pub(super) struct CatFile {
    child: Child,
    stdin: ChildStdin,
    out: BufReader<ChildStdout>,
}

impl CatFile {
    /// The blob `spec` names (`<oid>` or `<rev>:./<path>`), with its id; `None` when it is
    /// missing or not a blob.
    fn read(&mut self, spec: &str) -> std::io::Result<Option<(String, String)>> {
        writeln!(self.stdin, "{spec}")?;
        self.stdin.flush()?;
        let mut header = String::new();
        if self.out.read_line(&mut header)? == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "git cat-file stopped",
            ));
        }
        // `<oid> <type> <size>`, or `<spec> missing` / `<spec> ambiguous`.
        let mut f = header.trim_end().rsplitn(3, ' ');
        let (Some(size), Some(kind), Some(oid)) = (f.next(), f.next(), f.next()) else {
            return Ok(None);
        };
        let Ok(size) = size.parse::<usize>() else {
            return Ok(None);
        };
        let mut bytes = vec![0; size + 1];
        self.out.read_exact(&mut bytes)?;
        bytes.pop();
        Ok((kind == "blob").then(|| {
            (
                oid.to_string(),
                String::from_utf8_lossy(&bytes).into_owned(),
            )
        }))
    }
}

impl Drop for CatFile {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A running `git log`, read one commit at a time; stopped when dropped.
struct LogStream {
    child: Arc<Mutex<Child>>,
    /// While it lives, git runs for a limited time ([`stop_after`]).
    _until: Option<mpsc::Sender<()>>,
    /// The record read after the last commit given.
    ahead: Option<CommitChanges>,
    out: BufReader<ChildStdout>,
    done: bool,
    /// Give a merge that is the same as one of those it joined with its files against the
    /// others, not without any.
    every_side: bool,
}

impl LogStream {
    /// The next record: a commit, or a merge against one of the commits it joined.
    fn record(&mut self) -> Option<Result<CommitChanges>> {
        if let Some(ahead) = self.ahead.take() {
            return Some(Ok(ahead));
        }
        while !self.done {
            // Each record starts with \x1e; reading up to the next one gives the record
            // before it.
            let mut buf = Vec::new();
            match self.out.read_until(0x1e, &mut buf) {
                Ok(0) => self.done = true,
                Ok(_) => {
                    if buf.last() == Some(&0x1e) {
                        buf.pop();
                    } else {
                        self.done = true;
                    }
                    let text = String::from_utf8_lossy(&buf);
                    if let Some((parents, rec)) = text.split_once('\x1f')
                        && let Some(mut c) = parse_raw_record(rec)
                    {
                        c.parents = parents.split_whitespace().map(str::to_string).collect();
                        return Some(Ok(c));
                    }
                }
                Err(e) => {
                    self.done = true;
                    return Some(Err(err!(Io, "cannot read git log: {e}")));
                }
            }
        }
        None
    }
}

impl Iterator for LogStream {
    type Item = Result<CommitChanges>;

    fn next(&mut self) -> Option<Self::Item> {
        crate::stop::here();
        let mut commit = match self.record()? {
            Ok(r) => r,
            Err(e) => return Some(Err(e)),
        };
        let parents = commit.parents.len();
        if parents < 2 {
            return Some(Ok(commit));
        }
        loop {
            match self.record() {
                Some(Ok(c)) if c.commit.id == commit.commit.id => {
                    commit.other_sides.push(c.files);
                }
                Some(Ok(next)) => {
                    self.ahead = Some(next);
                    break;
                }
                Some(Err(e)) => return Some(Err(e)),
                None => break,
            }
        }
        // The same as one of those it joined: git leaves that one out.
        if commit.other_sides.len() + 1 < parents {
            if self.every_side {
                commit.other_sides.resize(parents - 1, Vec::new());
            } else {
                commit.files.clear();
                commit.other_sides.clear();
            }
        }
        Some(Ok(commit))
    }
}

impl Drop for LogStream {
    fn drop(&mut self) {
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        if self._until.is_some() {
            end(&mut child);
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// End `child` and what it started: on Windows the `git` found first may be a small program
/// that starts the real one, which would go on alone and hold the pipe that is read.
fn end(child: &mut Child) {
    #[cfg(windows)]
    if matches!(child.try_wait(), Ok(None)) {
        let _ = Command::new("taskkill")
            .args(["/PID", &child.id().to_string(), "/T", "/F"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
}

/// How the history is listed.
#[derive(Default)]
struct Listing<'a> {
    options: &'a [&'a str],
    /// See [`LogStream`].
    every_side: bool,
    /// Also what is outside the project's folder.
    whole: bool,
    /// For so long, and where to note that it was cut short.
    limit: Option<(Duration, &'a Arc<AtomicBool>)>,
}

impl<'a> Listing<'a> {
    fn of(options: &'a [&'a str]) -> Listing<'a> {
        Listing {
            options,
            ..Listing::default()
        }
    }
}

/// Stop `child` after `within`, and note that in `stopped`, unless what is returned was dropped
/// before: its output then ends, and what reads it goes on.
fn stop_after(
    child: &Arc<Mutex<Child>>,
    within: Duration,
    stopped: &Arc<AtomicBool>,
) -> mpsc::Sender<()> {
    let (until, ended) = mpsc::channel();
    let (child, stopped) = (child.clone(), stopped.clone());
    std::thread::spawn(move || {
        if ended.recv_timeout(within) == Err(mpsc::RecvTimeoutError::Timeout) {
            let mut child = child.lock().unwrap_or_else(|e| e.into_inner());
            // One that ended by itself has said all.
            if matches!(child.try_wait(), Ok(None)) {
                stopped.store(true, Ordering::SeqCst);
                end(&mut child);
            }
        }
    });
    until
}

/// Whether a merge in the work tree that `root` is in waits for its commit: `MERGE_HEAD`
/// stands in its git directory, which a `.git` file names in a further worktree or a
/// submodule. A rebase that merges (`--rebase-merges`) has the file too, so one under way
/// counts as no merge.
pub(super) fn merging(root: &Path) -> bool {
    merge_head(root).is_some()
}

/// [`Vcs::made_on`] of the last commit, without asking first whether `root` is in a work tree.
pub(super) fn last_made_on(root: &Path) -> Option<(String, Vec<String>)> {
    let g = Git {
        root: root.to_path_buf(),
        cat: Cat::default(),
        held: None,
    };
    g.made_on(g.head()).ok()
}

/// Where the commits are named that a merge under way joins ([`merging`]).
fn merge_head(root: &Path) -> Option<PathBuf> {
    let root = std::path::absolute(root).ok()?;
    let top = (root.ancestors()).find(|d| crate::store::exists(&d.join(".git")))?;
    let git = top.join(".git");
    let dir = match crate::store::is_file(&git) {
        true => {
            // `gitdir: PATH`, relative to where the file is.
            let text = crate::store::read_string(&git).unwrap_or_default();
            top.join(text.trim_end().strip_prefix("gitdir: ")?)
        }
        false => git,
    };
    let has = |name: &str| crate::store::exists(&dir.join(name));
    let merge = has("MERGE_HEAD")
        && ["rebase-merge", "rebase-apply", "CHERRY_PICK_HEAD"]
            .iter()
            .all(|name| !has(name));
    merge.then(|| dir.join("MERGE_HEAD"))
}

/// What on the disk says which repository a folder is in: each `.git` from the folder upwards,
/// up to the first that git can use.
pub(super) type Place = Vec<(PathBuf, DotGit)>;

/// A `.git`, as far as it says which repository it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum DotGit {
    /// A further work tree or a submodule: where the repository is, as written and where that
    /// leads.
    File(String, Option<PathBuf>),
    /// The folder it leads to, and whether it has what git asks for: while it is being made, git
    /// looks further up.
    Folder(PathBuf, bool),
}

/// The [`Place`] of `root`, without running git; equal for as long as git would find the same
/// repository. A commit does not change it.
pub(super) fn place(root: &Path) -> Place {
    // Git goes upwards from where a link leads.
    let root = crate::store::canonical(root).unwrap_or_else(|_| root.to_path_buf());
    let mut found = Place::new();
    for git in root.ancestors().map(|d| d.join(".git")) {
        let (dot, last) = if crate::store::is_dir(&git) {
            let whole = names_a_commit(&git.join("HEAD"))
                && ["objects", "refs"]
                    .iter()
                    .all(|d| crate::store::is_dir(&git.join(d)));
            let real = crate::store::canonical(&git).unwrap_or_else(|_| git.clone());
            (DotGit::Folder(real, whole), whole)
        } else if crate::store::is_file(&git) {
            let text = crate::store::read_string(&git).unwrap_or_default();
            let to = text.strip_prefix("gitdir: ").map(|t| t.trim_end());
            let leads = to.and_then(|t| crate::store::canonical(&git.with_file_name(t)).ok());
            let whole = to.is_some();
            (DotGit::File(text, leads), whole)
        } else {
            continue;
        };
        found.push((git, dot));
        if last {
            break;
        }
    }
    found
}

/// Whether the `HEAD` file at `path` is one git accepts: of a branch, born or not, or a commit.
fn names_a_commit(path: &Path) -> bool {
    let Ok(text) = crate::store::read_string(path) else {
        // A link to a branch that has no commit yet, as git once wrote it.
        return crate::store::present(path);
    };
    let id = text.trim_end();
    match text.strip_prefix("ref:") {
        Some(branch) => branch.trim_start().starts_with("refs/"),
        None => matches!(id.len(), 40 | 64) && id.chars().all(|c| c.is_ascii_hexdigit()),
    }
}

/// Settings by which git would take a changed file for unchanged: a file monitor's word
/// (which is also a program to start), and a look at less than all it knows of a file. A file
/// whose times are not as git remembers is compared by its content, which costs time only.
/// `autoRefreshIndex` drops such a file from `git diff` when its content is the same. An index
/// of tyr's own is one file: a split one leaves its other part in the user's repository.
const LOOK_AT_ALL: [&str; 10] = [
    "-c",
    "core.splitIndex=false",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "core.trustctime=true",
    "-c",
    "core.checkStat=default",
    "-c",
    "diff.autoRefreshIndex=true",
];

/// How a comparison is asked for: each file with its contents' ids, whatever the
/// configuration and the attributes say.
const DIFF: [&str; 6] = [
    "--raw",
    "--no-abbrev",
    "--no-color",
    "--no-renames",
    "--no-ext-diff",
    "--ignore-submodules=none",
];

/// With the changed lines too, for the files git shows them of.
const LINES: [&str; 6] = [
    "--patch",
    "-U0",
    "--inter-hunk-context=0",
    "--no-textconv",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

/// What git's index says of the files a project reads ([`Git::look`]).
#[derive(Default)]
struct Look {
    /// Files git was told to take as unchanged that are there, and the `.gitattributes`, by
    /// which their line ends are read, as `MODE ID 0\tPATH`.
    entries: Vec<String>,
    /// The former.
    unwatched: HashSet<String>,
    /// Files it was told to take as unchanged that are gone, with their content's id.
    gone: Vec<(String, String)>,
    /// Files it leaves out of the work tree, likewise.
    left_out: Vec<(String, String)>,
    /// Files it does not track, and whether the project reads something in them: a tag,
    /// its model, a rule of what is scanned.
    untracked: Vec<(String, bool)>,
    /// The submodules in the project.
    nested: Vec<String>,
    /// Files it does not track and does not name, since a setting ignores them, that the
    /// project reads.
    ignored: Vec<String>,
}

impl Git {
    /// Git for the project at `root`. Fails with `NotFound` when git cannot be run and with
    /// `NotAllowed` when `root` is not in a git work tree.
    pub fn open(root: &Path) -> Result<Git> {
        Git::find(root)?.ok_or_else(|| {
            err!(
                NotAllowed,
                "the model sets `vcs: git`, but {} is not inside a git work tree",
                root.display()
            )
        })
    }

    /// As [`Git::open`], `None` when `root` is not in a git work tree. Fails with
    /// `NotAllowed` when the repository there is hidden among the files (see
    /// [`Git::command`]).
    pub fn find(root: &Path) -> Result<Option<Git>> {
        let g = Git {
            root: root.to_path_buf(),
            cat: once::cat(root),
            held: None,
        };
        let out = g.run_raw(&["rev-parse", "--is-inside-work-tree"])?;
        if out.status.success() {
            let inside = String::from_utf8_lossy(&out.stdout).trim() == "true";
            return Ok(inside.then_some(g));
        }
        // `fatal: cannot use bare repository 'DIR' (safe.bareRepository is 'explicit')`
        let said = String::from_utf8_lossy(&out.stderr);
        if said.contains("safe.bareRepository") {
            let dir = (said.split_once('\'').and_then(|(_, s)| s.split_once("' (")))
                .map_or_else(|| root.display().to_string(), |(d, _)| d.to_string());
            bail!(
                NotAllowed,
                "no history is read: {dir} is laid out as a git repository without a `.git` folder, \
                 as a project's files can bring one, and git would start the programs its settings \
                 name; if it came with the project's files, delete its `HEAD`, `objects` and \
                 `refs`; if it is your own bare repository, work in a clone or a worktree of it"
            );
        }
        Ok(None)
    }

    /// The history of the folder at `place` (with `/`, empty for the top) of the work tree whose
    /// top is `top`, also when it is not there or something else is by now: only what commits
    /// hold of it can be asked. `None` when `top` is in no work tree.
    pub(super) fn held(top: &Path, place: &str) -> Result<Option<Git>> {
        let Some(own) = Git::find(top)? else {
            return Ok(None);
        };
        let git_dir = own.run(&["rev-parse", "--absolute-git-dir"])?;
        let tree = crate::store::Scratch::new("tyr-place")?;
        let root = (place.split('/')).fold(tree.path().to_path_buf(), |at, name| at.join(name));
        crate::store::Scratch::dir(&root)
            .map_err(|e| err!(Io, "cannot create {}: {e}", root.display()))?;
        Ok(Some(Git {
            root,
            // Its own, not one kept for the next reader: the folder goes with this.
            cat: Cat::default(),
            held: Some(HeldIn {
                top: top.to_path_buf(),
                git_dir: PathBuf::from(git_dir.trim_end_matches(['\r', '\n'])),
                tree,
            }),
        }))
    }

    /// Where a reading starts: the commit `from` started at, else the last commit's id
    /// (so that a later page reads on from the same one); `None` without commits.
    fn start(&self, from: Option<&Position>) -> Result<Option<String>> {
        if let Some(p) = from {
            if p.start.is_empty() {
                return Ok(None);
            }
            if !matches!(p.start.len(), 40 | 64) || !p.start.chars().all(|c| c.is_ascii_hexdigit())
            {
                bail!(InvalidInput, "not a position in this history");
            }
            // Another repository's, or rewritten since: refused, not an empty history.
            let known = self.run_raw(&["cat-file", "-e", &format!("{}^{{commit}}", p.start)])?;
            if !known.status.success() {
                bail!(
                    InvalidInput,
                    "the commit {} where this `next` goes on is not in this repository (another project's, or history rewritten since); run `tyr log` again without `--next`",
                    &p.start[..8]
                );
            }
            return Ok(Some(p.start.clone()));
        }
        let out = self.run_raw(&["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
        let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok((out.status.success() && !id.is_empty()).then_some(id))
    }

    /// The commits that changed files under `paths` (all without any), read as `git log
    /// --raw` with `options` runs, and the commit it starts at.
    fn log(
        &self,
        paths: &[String],
        from: Option<&Position>,
        after: Option<&str>,
        how: Listing,
    ) -> Result<(CommitStream<'static>, String)> {
        let Some(start) = self.start(from)? else {
            return Ok((Box::new(std::iter::empty()), String::new()));
        };
        let skip = format!("--skip={}", from.map_or(0, |p| p.read));
        let after = after.map(|a| format!("^{a}"));
        let mut args = vec!["log", &start];
        args.extend(after.as_deref());
        args.extend([
            &skip,
            // A merge comes once for each commit it joined and differs from.
            "-m",
            "--root",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--format=%x1e%P%x1f%H%x1f%an%x1f%aI%x1f%cI%x1f%s",
        ]);
        args.extend(how.options);
        // The whole repository, its paths from its top.
        args.extend((!how.whole).then_some("--relative"));
        args.push("--");
        let paths: Vec<String> = paths.iter().map(|p| format!("./{p}")).collect();
        if paths.is_empty() {
            args.push(if how.whole { ":/" } else { "." });
        }
        args.extend(paths.iter().map(String::as_str));
        let mut child = self
            .command(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            // Without commits git log fails: no history, not an error.
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| err!(NotFound, "cannot run git ({e}); install it or put it on PATH, or set `vcs: none` in the model"))?;
        let Some(out) = child.stdout.take() else {
            bail!(Internal, "git log has no pipe");
        };
        let child = Arc::new(Mutex::new(child));
        let stream = LogStream {
            _until: (how.limit).map(|(within, stopped)| stop_after(&child, within, stopped)),
            child,
            ahead: None,
            out: BufReader::new(out),
            done: false,
            every_side: how.every_side,
        };
        Ok((Box::new(stream), start))
    }

    /// git in the project. A repository without a `.git` folder or file is not used
    /// (`safe.bareRepository`, git 2.38 and later): unlike a `.git` folder it can be among
    /// the files of a clone, and its settings (`core.fsmonitor`, a filter, hooks) name
    /// programs that git would start.
    fn command(&self, args: &[&str]) -> Command {
        #[cfg(test)]
        super::record(&self.root, args);
        let mut c = Command::new("git");
        c.arg("-C").arg(&self.root);
        if let Some(h) = &self.held {
            c.arg("--git-dir").arg(&h.git_dir);
            c.arg("--work-tree").arg(h.tree.path());
        }
        c.args([
            "--no-pager",
            "-c",
            "core.quotepath=off",
            "-c",
            "color.ui=never",
            "-c",
            "log.showSignature=false",
            "-c",
            "log.follow=false",
            "-c",
            "log.diffMerges=separate",
            "-c",
            "safe.bareRepository=explicit",
        ])
        .args(LOOK_AT_ALL)
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("LC_ALL", "C");
        c
    }

    /// What git answers, asked once for as long as a [`once::Once`] lives.
    fn run_raw(&self, args: &[&str]) -> Result<Rc<Output>> {
        if let Some(out) = once::kept(&self.root, args) {
            return Ok(out);
        }
        let out = self.command(args).output().map_err(|e| {
            err!(
                NotFound,
                "cannot run git ({e}); install it or put it on PATH, or set `vcs: none` in the model"
            )
        })?;
        let out = Rc::new(out);
        once::keep(&self.root, args, &out);
        Ok(out)
    }

    /// The top of the work tree.
    fn top(&self) -> Result<PathBuf> {
        if let Some(h) = &self.held {
            return Ok(h.top.clone());
        }
        let top = self.run(&["rev-parse", "--show-toplevel"])?;
        Ok(PathBuf::from(top.trim_end_matches(['\r', '\n'])))
    }

    /// Run git and return its standard output; a failure is an error with git's message.
    fn run(&self, args: &[&str]) -> Result<String> {
        let out = self.run_raw(args)?;
        if !out.status.success() {
            let msg = String::from_utf8_lossy(&out.stderr);
            bail!(
                InvalidInput,
                "git {} failed: {}",
                args.first().unwrap_or(&""),
                msg.trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The tracked files that differ between `base` and `head`, the working tree when `None`
    /// (then with what the index says of the files of `reads`), and with `lines` which ones.
    fn compared(
        &self,
        base: &str,
        head: Option<&str>,
        reads: &Reads,
        lines: bool,
    ) -> Result<(Vec<FileChange>, Look)> {
        let mut args = vec!["diff", "--relative"];
        args.extend(DIFF);
        args.extend(lines.then_some(LINES).into_iter().flatten());
        args.push(base);
        args.extend(head);
        args.push("--");
        let mut changes = parse_raw_diff(&self.run(&args)?, reads.modes);
        if head.is_some() {
            return Ok((changes, Look::default()));
        }
        let look = self.look(reads)?;
        // What the diff says of a file it was told not to look at is of the index.
        let mut told: HashMap<String, FileChange> = HashMap::new();
        if !(look.unwatched.is_empty() && look.gone.is_empty() && look.left_out.is_empty()) {
            let not_looked_at: HashSet<&str> = (look.unwatched.iter().map(String::as_str))
                .chain(look.gone.iter().chain(&look.left_out).map(|(p, _)| &**p))
                .collect();
            let (of_index, seen) = (changes.into_iter())
                .partition::<Vec<_>, _>(|c| not_looked_at.contains(c.path.as_str()));
            changes = seen;
            told = (of_index.into_iter())
                .map(|c| (c.path.clone(), c))
                .collect();
        }
        for (path, id) in &look.left_out {
            let old = match told.remove(path) {
                Some(c) => c.old,
                None => Some(id.clone()),
            };
            changes.push(FileChange {
                path: path.clone(),
                status: FileStatus::LeftOut,
                hunks: Vec::new(),
                old,
                new: Some(id.clone()),
                mode: Mode::Same,
                beside: false,
            });
        }
        let gone = look.gone.iter().map(|(path, id)| FileChange {
            path: path.clone(),
            status: FileStatus::Deleted,
            hunks: Vec::new(),
            old: Some(id.clone()),
            new: None,
            mode: Mode::Same,
            beside: false,
        });
        for mut c in self.unwatched(&look, lines, reads)?.into_iter().chain(gone) {
            // First from the base to the index, then from there to the file.
            if let Some(before) = told.remove(&c.path) {
                match (before.status, c.status) {
                    (FileStatus::Added, FileStatus::Deleted) => continue,
                    (FileStatus::Added, _) => c.status = FileStatus::Added,
                    _ => {}
                }
                c.old = before.old;
                // Its lines were compared with the index.
                c.hunks.clear();
            }
            changes.push(c);
        }
        // As in the index, which differs from the base.
        changes.extend(told.into_values());
        // Read where it is, whatever git holds of it.
        for c in changes
            .iter_mut()
            .filter(|c| c.status != FileStatus::LeftOut)
        {
            c.new = None;
        }
        Ok((changes, look))
    }

    /// Whether a submodule with files that aren't added, `rest` of its line in `git status`, holds
    /// one that the project reads.
    fn nested_differs(&self, rest: &str, look: &Look, reads: &Reads) -> Result<bool> {
        // Three modes and two commits, then the path from the top of the work tree.
        let path = rest.splitn(6, ' ').nth(5).unwrap_or_default();
        let named = |d: &&String| {
            path.strip_suffix(d.as_str())
                .is_some_and(|p| p.is_empty() || p.ends_with('/'))
        };
        // A name that git quotes: taken as changed rather than looked for.
        let Some(dir) = look.nested.iter().filter(named).max_by_key(|d| d.len()) else {
            return Ok(true);
        };
        let under = format!("{}{dir}/", reads.under);
        let there = Git::open(&self.root.join(dir))?;
        Ok(there.revision(&reads.under(&under))?.dirty)
    }

    /// What the index says of the files of `reads`, and which are there that it does not know:
    /// one `git ls-files`, and a look at the files git was told not to look at and for the
    /// files that say what is scanned, in each directory that has a file to scan.
    fn look(&self, reads: &Reads) -> Result<Look> {
        let all = self.run(&[
            "ls-files",
            "-v",
            "--stage",
            "--cached",
            "--others",
            "--exclude-standard",
            "-z",
        ])?;
        let mut look = Look::default();
        let mut attributes = Vec::new();
        let mut unseen: BTreeSet<String> = reads.found().map(str::to_string).collect();
        let mut rules: HashSet<&str> = HashSet::new();
        let mut dirs: HashSet<&str> = HashSet::from([""]);
        let mut nested: Vec<&str> = Vec::new();
        let mut folders: HashMap<&str, bool> = HashMap::new();
        for entry in all.split('\0') {
            let Some((flag, rest)) = entry.split_once(' ') else {
                continue;
            };
            if flag == "?" {
                let rule = reads.rule(rest);
                if rule {
                    rules.insert(rest);
                }
                let holds = unseen.remove(rest) || rule || reads.is_model(rest);
                look.untracked.push((rest.to_string(), holds));
                continue;
            }
            let Some((meta, path)) = rest.split_once('\t') else {
                continue;
            };
            if meta.starts_with("160000 ") {
                nested.push(path);
                continue;
            }
            unseen.remove(path);
            let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
            if name == ".gitattributes" {
                attributes.push(rest);
            }
            if reads.rule(path) {
                rules.insert(path);
            } else if reads.scans(path) {
                let mut dir = dir;
                while dirs.insert(dir) {
                    dir = dir.rsplit_once('/').map_or("", |(d, _)| d);
                }
            }
            // `H` is a file git compares; `S` (skip-worktree) and a small letter
            // (assume-unchanged) one it takes for unchanged.
            let skipped = flag.eq_ignore_ascii_case("s");
            if !(skipped || flag.starts_with(|c: char| c.is_ascii_lowercase()))
                || !reads.by_name(path)
            {
                continue;
            }
            // A directory left out whole is looked at once.
            let there = *(folders.entry(dir))
                .or_insert_with(|| crate::store::is_dir(&self.root.join(dir)))
                && crate::store::present(&self.root.join(path));
            let id = meta.split(' ').nth(1).unwrap_or_default().to_string();
            match (there, skipped) {
                (true, _) => {
                    look.unwatched.insert(path.to_string());
                    look.entries.push(rest.to_string());
                }
                (false, true) => look.left_out.push((path.to_string(), id)),
                (false, false) => look.gone.push((path.to_string(), id)),
            }
        }
        if !look.entries.is_empty() {
            (look.entries).extend(attributes.into_iter().map(str::to_string));
        }
        // A file in a submodule is that repository's.
        let within = |f: &str, d: &str| f.strip_prefix(d).is_some_and(|r| r.starts_with('/'));
        look.nested = nested.iter().map(|d| d.to_string()).collect();
        look.ignored = (unseen.into_iter())
            .filter(|f| !nested.iter().any(|d| within(f, d)))
            .filter(|f| crate::store::present(&self.root.join(f)))
            .collect();
        for dir in dirs {
            crate::stop::here();
            let names = super::IGNORE_FILES.iter().chain(&crate::model::MODEL_NAMES);
            for name in names {
                let file = match dir {
                    "" => name.to_string(),
                    dir => format!("{dir}/{name}"),
                };
                if reads.rule(&file)
                    && !rules.contains(file.as_str())
                    && crate::store::present(&self.root.join(&file))
                {
                    look.ignored.push(file);
                }
            }
        }
        Ok(look)
    }

    /// Of the files that `look` found and git was told to take as unchanged, those that differ
    /// from the index, as git tells it of any other file, line ends and filters included: it
    /// is asked with an index of its own, which holds them without the mark. The user's index
    /// stays as it is.
    fn unwatched(&self, look: &Look, lines: bool, reads: &Reads) -> Result<Vec<FileChange>> {
        if look.unwatched.is_empty() {
            return Ok(Vec::new());
        }
        // Paths of an index begin at the repository's top.
        let prefix = self.run(&["rev-parse", "--show-prefix"])?;
        let prefix = prefix.trim_end_matches(['\r', '\n']);
        let mut entries = String::new();
        for e in &look.entries {
            if let Some((meta, path)) = e.split_once('\t') {
                entries.push_str(&format!("{meta}\t{prefix}{path}\0"));
            }
        }
        let dir = crate::store::Scratch::new("tyr-index")?;
        let index = dir.path().join("index");
        self.with_index(
            &index,
            &["update-index", "-z", "--index-info"],
            Some(&entries),
        )?;
        let mut args = vec!["diff", "--relative"];
        args.extend(DIFF);
        args.extend(lines.then_some(LINES).into_iter().flatten());
        args.push("--");
        let mut changes = parse_raw_diff(&self.with_index(&index, &args, None)?, reads.modes);
        changes.retain(|c| look.unwatched.contains(&c.path));
        Ok(changes)
    }

    /// Run git with the index file `index` and `input` on its standard input; what it printed.
    fn with_index(&self, index: &Path, args: &[&str], input: Option<&str>) -> Result<String> {
        let mut c = self.command(args);
        c.env("GIT_INDEX_FILE", index)
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = c
            .spawn()
            .map_err(|e| err!(NotFound, "cannot run git ({e})"))?;
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            stdin
                .write_all(text.as_bytes())
                .map_err(|e| err!(Io, "cannot write to git: {e}"))?;
        }
        let out = child
            .wait_with_output()
            .map_err(|e| err!(Io, "cannot run git: {e}"))?;
        if !out.status.success() {
            bail!(
                InvalidInput,
                "git {} failed: {}",
                args[0],
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// The id of the commit that `rev` names. What is asked of it goes by the id: the name may
    /// be another commit's a moment later.
    pub(super) fn commit(&self, rev: &str) -> Result<String> {
        if rev.starts_with('-') {
            bail!(InvalidInput, "invalid revision '{rev}'");
        }
        let ask = |rev: &str| -> Result<Option<String>> {
            let commit = format!("{rev}^{{commit}}");
            let out = self.run_raw(&["rev-parse", "--verify", "--quiet", &commit])?;
            let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(out.status.success().then_some(id))
        };
        // `HEAD~1` is counted from the commit that `HEAD` was first in this command.
        let counted = rev.find(['~', '^']).map(|i| rev.split_at(i));
        let found = match counted {
            Some((name, steps))
                if once::keeping() && !name.is_empty() && !rev.contains([':', '{', ' ']) =>
            {
                match ask(if name == "@" { "HEAD" } else { name })? {
                    Some(id) => ask(&format!("{id}{steps}"))?,
                    None => None,
                }
            }
            _ => ask(if rev == "@" { "HEAD" } else { rev })?,
        };
        found.ok_or_else(|| err!(NotFound, "unknown revision '{rev}'"))
    }

    /// `rev` by its commit's id while answers are kept, so that all parts of a command read one
    /// commit; as given otherwise, or when it names none.
    fn by_id(&self, rev: &str) -> String {
        // An id, or the version before one: the same tomorrow.
        let fixed = |rev: &str| {
            let id = rev.split(['^', '~']).next().unwrap_or_default();
            matches!(id.len(), 40 | 64) && id.chars().all(|c| c.is_ascii_hexdigit())
        };
        if !once::keeping() || fixed(rev) {
            return rev.to_string();
        }
        self.commit(rev).unwrap_or_else(|_| rev.to_string())
    }

    /// The newest commit, from the last one, that changed how often `-S` argument `search`
    /// (a regular expression with `regex`) occurs in file `path`; `None` when there is
    /// none, no commit yet, or the history ends before it (a shallow clone).
    fn pickaxe(&self, path: &str, search: &str, regex: bool) -> Result<Option<String>> {
        let file = format!("./{path}");
        let head = self.by_id("HEAD");
        let mut args = vec![
            "log",
            &head,
            search,
            // A file renamed shows as written where it got its name: the caller checks
            // the commit it gets, and goes on from there.
            "--no-renames",
            "--no-textconv",
            "--no-ext-diff",
            "-n1",
            "--format=%H",
        ];
        if regex {
            args.push("--pickaxe-regex");
        }
        args.extend(["--", &file]);
        let out = self.run_raw(&args)?;
        if !out.status.success() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        // The commit's id, whatever else the user's settings print.
        let id = |l: &&str| matches!(l.len(), 40 | 64) && l.chars().all(|c| c.is_ascii_hexdigit());
        Ok(text.lines().map(str::trim).find(id).map(str::to_string))
    }

    /// [`Vcs::last_written`] for texts that fit one argument: one search for all of
    /// `left`, then again for those the commit found did not write, one run per commit
    /// that wrote some of them.
    fn written_in(
        &self,
        path: &str,
        mut left: Vec<&str>,
        found: &mut std::collections::HashMap<String, String>,
    ) -> Result<()> {
        while let [first, rest @ ..] = left.as_slice() {
            crate::stop::here();
            let commit = if rest.is_empty() {
                self.pickaxe(path, &format!("-S{first}"), false)?
            } else {
                let any: Vec<String> = left.iter().map(|t| escaped(t)).collect();
                self.pickaxe(path, &format!("-S({})", any.join("|")), true)?
            };
            let Some(commit) = commit else {
                break;
            };
            if rest.is_empty() {
                found.insert(first.to_string(), commit);
                break;
            }
            // Which of them it wrote: those it changed the count of, against the commit
            // before it (none before the first commit).
            let now = self.cat(&format!("{commit}:./{path}"))?.unwrap_or_default();
            let before = (self.cat(&format!("{commit}^:./{path}"))?).unwrap_or_default();
            let (wrote, others): (Vec<&str>, Vec<&str>) = left
                .iter()
                .partition(|t| now.matches(**t).count() != before.matches(**t).count());
            if wrote.is_empty() {
                // Cannot tell which: the others are not found.
                break;
            }
            for t in wrote {
                found.insert(t.to_string(), commit.clone());
            }
            left = others;
        }
        Ok(())
    }

    /// A blob through the shared `cat-file` process, started on first use.
    fn cat(&self, spec: &str) -> Result<Option<String>> {
        Ok(self.cat_with_id(spec)?.map(|(_, text)| text))
    }

    /// [`Git::cat`], with the blob's id.
    fn cat_with_id(&self, spec: &str) -> Result<Option<(String, String)>> {
        if spec.contains(['\n', '\r']) {
            bail!(
                InvalidInput,
                "cannot read '{}' from git",
                spec.escape_debug()
            );
        }
        let mut slot = self.cat.borrow_mut();
        if slot.is_none() {
            let mut child = self
                .command(&["cat-file", "--batch"])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| err!(NotFound, "cannot run git ({e}); install it or put it on PATH, or set `vcs: none` in the model"))?;
            let (Some(stdin), Some(out)) = (child.stdin.take(), child.stdout.take()) else {
                bail!(Internal, "git cat-file has no pipes");
            };
            *slot = Some(CatFile {
                child,
                stdin,
                out: BufReader::new(out),
            });
        }
        let cat = slot.as_mut().expect("started above");
        match cat.read(spec) {
            Ok(text) => Ok(text),
            Err(e) => {
                // Start afresh next time.
                *slot = None;
                Err(err!(Io, "cannot read '{spec}' from git: {e}"))
            }
        }
    }
}

impl Vcs for Git {
    fn name(&self) -> &'static str {
        "git"
    }

    fn repository(&self) -> Option<PathBuf> {
        // The work tree's own git directory: one for every directory of a work tree, and
        // another for each further worktree, whose HEAD and branch are its own.
        let dir = self.run(&["rev-parse", "--absolute-git-dir"]).ok()?;
        crate::store::canonical(&PathBuf::from(dir.trim())).ok()
    }

    fn place(&self, dir: &Path) -> Option<(PathBuf, String)> {
        let top = self.top().ok()?;
        let place = super::place_in(&top, dir)?;
        Some((top, place))
    }

    fn place_at(&self, rev: &str, place: &str) -> Result<Option<String>> {
        let id = self.commit(rev)?;
        let parts = |p: &str| p.split('/').rev().map(str::to_string).collect::<Vec<_>>();
        // The names still to look for, the next one last.
        let mut left = parts(place);
        let mut at: Vec<String> = Vec::new();
        let mut links = 0;
        while let Some(name) = left.pop() {
            match name.as_str() {
                "" | "." => continue,
                ".." => match at.pop() {
                    Some(_) => continue,
                    None => return Ok(None),
                },
                _ => {}
            }
            let tree = format!("{id}:{}", at.join("/"));
            let out = self.run_raw(&["ls-tree", "-z", "--full-tree", &tree])?;
            let listed = String::from_utf8_lossy(&out.stdout);
            let entries = || listed.split('\0').filter_map(|l| l.split_once('\t'));
            // As the system's file names are compared.
            let alike = cfg!(any(windows, target_os = "macos"));
            let same = |n: &str| alike && n.to_lowercase() == name.to_lowercase();
            let Some((meta, found)) =
                (entries().find(|(_, n)| *n == name)).or_else(|| entries().find(|(_, n)| same(n)))
            else {
                return Ok(None);
            };
            let found = found.to_string();
            if !meta.starts_with("120000 ") {
                at.push(found);
                continue;
            }
            links += 1;
            let link = [&at[..], &[found]].concat().join("/");
            let Some(to) = self.read_from_top(&id, &link)?.filter(|_| links <= 40) else {
                return Ok(None);
            };
            if Path::new(&to).has_root() || Path::new(&to).is_absolute() {
                let Some((_, place)) = self.place(Path::new(&to)) else {
                    return Ok(None);
                };
                at.clear();
                left.extend(parts(&place));
            } else {
                left.extend(parts(&to));
            }
        }
        Ok(Some(at.join("/")))
    }

    fn ignores(&self, path: &str) -> Result<bool> {
        let Some(whole) = Git::find(&self.top()?)? else {
            return Ok(false);
        };
        let out = whole.run_raw(&["check-ignore", "-q", "--", path])?;
        Ok(out.status.success())
    }

    fn held_in(&self) -> Option<&Path> {
        self.held.as_ref().map(|h| h.top.as_path())
    }

    fn cut_off(&self) -> Result<bool> {
        let said = self.run(&["rev-parse", "--is-shallow-repository"])?;
        Ok(said.trim() == "true")
    }

    fn begins(&self) -> Result<Option<String>> {
        if !self.cut_off()? {
            return Ok(None);
        }
        // The commits whose parents are left out.
        let file = self.run(&["rev-parse", "--git-path", "shallow"])?;
        let file = self.root.join(file.trim_end_matches(['\r', '\n']));
        // Unreadable, the clone is still known as cut off.
        let text = crate::store::read_if_present(&file).ok().flatten();
        Ok(Some(text.unwrap_or_default()))
    }

    fn moved_away(&self, names: &[&str]) -> Result<Vec<(String, String)>> {
        let head = self.by_id("HEAD");
        let specs: Vec<String> = (names.iter())
            .map(|n| format!(":(top,glob)**/{n}"))
            .collect();
        let mut args = vec![
            "log",
            "--full-history",
            "-m",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--no-relative",
            "-z",
            "--format=%H",
            &head,
            "--",
        ];
        args.extend(specs.iter().map(String::as_str));
        let out = self.run(&args)?;
        // `HASH NUL`, then `:MODE MODE OLD NEW STATUS NUL PATH NUL` for each file.
        let (mut commit, mut gone) = (String::new(), std::collections::HashSet::new());
        let mut versions: Vec<(String, String, String)> = Vec::new();
        let mut words = out.split('\0');
        while let Some(w) = words.next() {
            let w = w.trim_start_matches('\n');
            let Some(change) = w.strip_prefix(':') else {
                if !w.is_empty() {
                    commit = w.trim().to_string();
                }
                continue;
            };
            let Some(path) = words.next() else { break };
            let f: Vec<&str> = change.split(' ').collect();
            match f.as_slice() {
                [_, _, _, _, "D"] => {
                    gone.insert(path.to_string());
                }
                [_, _, _, new, _] => {
                    versions.push((path.to_string(), commit.clone(), new.to_string()));
                }
                _ => {}
            }
        }
        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for (path, commit, blob) in versions {
            if gone.contains(&path)
                && seen.insert(blob.clone())
                && let Some(text) = self.read_content(&blob)?
            {
                found.push((commit, text));
            }
        }
        Ok(found)
    }

    fn watch_paths(&self) -> WatchPaths {
        let said = |what: &[&str]| {
            self.run(&[&["rev-parse"], what].concat())
                .unwrap_or_default()
        };
        let (own, shared) = ("--absolute-git-dir", "--git-common-dir");
        let both = said(&[own, shared]);
        let dirs: Vec<PathBuf> = match both.lines().collect::<Vec<_>>()[..] {
            [] => return WatchPaths::default(),
            [own, shared] => vec![own.into(), shared.into()],
            // A line break in a path.
            _ => [own, shared]
                .map(|d| said(&[d]).trim_end_matches(['\r', '\n']).into())
                .to_vec(),
        };
        // The refs are shared by the work trees of a repository; a further one has a HEAD and an
        // index of its own.
        // By one name for all projects of a repository: git's is relative to the project.
        let real = |dir: &PathBuf| {
            let dir = self.root.join(dir);
            crate::store::canonical(&dir).unwrap_or(dir)
        };
        let (own, shared) = (real(&dirs[0]), real(&dirs[1]));
        WatchPaths {
            files: vec![
                own.join("HEAD"),
                own.join("index"),
                // Written on every commit, checkout or reset.
                own.join("logs/HEAD"),
                own.join("reftable"),
                shared.join("reftable"),
                shared.join("packed-refs"),
                // Where a part of the history begins: moved by a fetch of more of it.
                shared.join("shallow"),
            ],
            // A tag or branch set or moved is written in its folder, which may be below these
            // (`release/v1`).
            trees: ["refs/heads", "refs/tags", "refs/remotes"]
                .map(|d| shared.join(d))
                .to_vec(),
        }
    }

    fn files_holding(&self, rev: &str, texts: &[&str]) -> Result<Vec<String>> {
        let mut found = BTreeSet::new();
        for some in texts.chunks(PER_CALL) {
            let mut args = vec![
                "grep",
                "-l",
                "-z",
                "-a",
                "-F",
                "-i",
                "--full-name",
                "--no-color",
            ];
            args.push("--no-recurse-submodules");
            args.extend(some.iter().flat_map(|t| ["-e", *t]));
            args.extend([rev, "--", ":(top)"]);
            let out = self.run_raw(&args)?;
            // 1: found nowhere.
            if !matches!(out.status.code(), Some(0 | 1)) {
                let msg = String::from_utf8_lossy(&out.stderr);
                bail!(InvalidInput, "git grep failed: {}", msg.trim());
            }
            // `<rev>:<path>`
            let text = String::from_utf8_lossy(&out.stdout);
            let paths = (text.split('\0')).filter_map(|l| l.strip_prefix(rev)?.strip_prefix(':'));
            found.extend(paths.map(str::to_string));
        }
        Ok(found.into_iter().collect())
    }

    fn contents_of(&self, commits: &[&str]) -> Result<Vec<(String, String)>> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        for some in commits.chunks(PER_CALL) {
            // Narrowed to paths, git leaves out files of all but the first commits.
            let mut args = vec!["rev-list", "--objects", "--no-walk"];
            args.extend(some);
            // `<id> <path>`; a commit has no path, the top folder an empty one.
            for line in self.run(&args)?.lines() {
                if let Some((id, path)) = line.split_once(' ')
                    && !path.is_empty()
                    && seen.insert(id.to_string())
                {
                    found.push((path.to_string(), id.to_string()));
                }
            }
        }
        Ok(found)
    }

    fn read_from_top(&self, rev: &str, path: &str) -> Result<Option<String>> {
        self.cat(&format!("{rev}:{path}"))
    }

    fn named(&self, name: &str) -> Result<Named> {
        let object = |of: &str| -> Result<Option<String>> {
            let out = self.run_raw(&["rev-parse", "--verify", "--quiet", of])?;
            let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(Some(id).filter(|id| out.status.success() && !id.is_empty()))
        };
        let commit = |of: &str| object(&format!("{of}^{{commit}}"));
        let name = (name.strip_prefix("refs/tags/"))
            .or_else(|| name.strip_prefix("tags/"))
            .unwrap_or(name);
        // A whole id before a tag, and a tag before a branch of its name: as git reads them.
        let is_id = |t: &str| t.len() >= 4 && t.chars().all(|c| c.is_ascii_hexdigit());
        if !(name.len() >= 40 && is_id(name))
            && let Some(id) = commit(&format!("refs/tags/{name}"))?
        {
            return Ok(Named::Commit(id));
        }
        // The id itself, or the one that `git describe` ends in (`v1.0-3-g0427f7fd`).
        let short = name.rsplit_once("-g").map_or(name, |(_, id)| id);
        match commit(name)? {
            // Of the object itself: an annotated tag's own id names a commit too.
            Some(id)
                if is_id(short)
                    && object(name)?
                        .is_some_and(|o| o.starts_with(&short.to_ascii_lowercase())) =>
            {
                Ok(Named::Commit(id))
            }
            Some(_) => Ok(Named::Moves),
            None if object(&format!("refs/tags/{name}"))?.is_some() => Ok(Named::NoCommit),
            None => {
                // A branch that only the repository it was cloned from has.
                let branch = format!("refs/remotes/*/{name}");
                let remote = self.run(&["for-each-ref", "--count=1", &branch])?;
                if !remote.trim().is_empty() {
                    return Ok(Named::Moves);
                }
                let shallow = self.run(&["rev-parse", "--is-shallow-repository"])?;
                Ok(Named::Missing {
                    shallow: shallow.trim() == "true",
                })
            }
        }
    }

    fn differing(&self, base: &str, head: Option<&str>, reads: &Reads) -> Result<Vec<FileChange>> {
        let (base, head) = (self.by_id(base), head.map(|h| self.by_id(h)));
        Ok(self.compared(&base, head.as_deref(), reads, false)?.0)
    }

    fn nested(&self, rev: &str) -> Result<Vec<(String, String)>> {
        let id = self.commit(rev)?;
        let all = self.run(&["ls-tree", "-r", "-z", &id, "--", "."])?;
        // `160000 commit <id>\t<path>`
        Ok((all.split('\0'))
            .filter_map(|l| {
                let (meta, path) = l.split_once('\t')?;
                let id = meta.strip_prefix("160000 commit ")?;
                Some((path.to_string(), id.trim().to_string()))
            })
            .collect())
    }

    fn naming_paths(&self, name: &str) -> Vec<PathBuf> {
        // Shared by the work trees of a repository.
        let Ok(dir) = self.run(&["rev-parse", "--git-common-dir"]) else {
            return Vec::new();
        };
        let dir = self.root.join(dir.trim_end_matches(['\r', '\n']));
        // A further work tree notes its fetches in a directory of its own.
        let fetch = self.run(&["rev-parse", "--git-path", "FETCH_HEAD"]);
        let fetch = fetch.map(|f| self.root.join(f.trim_end_matches(['\r', '\n'])));
        [
            "packed-refs",
            "reftable/tables.list",
            "FETCH_HEAD",
            "objects/pack",
        ]
        .into_iter()
        .map(String::from)
        .chain(["tags", "heads"].map(|k| {
            format!(
                "refs/{k}/{}",
                name.trim_start_matches("refs/").trim_start_matches("tags/")
            )
        }))
        .map(|p| p.split('/').fold(dir.clone(), |d, part| d.join(part)))
        .chain(fetch)
        .collect()
    }

    fn refs(&self) -> Result<Vec<Ref>> {
        // An annotated tag is an object of its own: `*` reads what it names.
        let out = self.run(&[
            "for-each-ref",
            "--sort=-creatordate",
            concat!(
                "--format=%(refname)%00%(refname:short)%00%(objecttype)%00%(objectname)%00",
                "%(*objecttype)%00%(*objectname)%00%(creatordate:iso-strict)"
            ),
            "refs/tags",
            "refs/heads",
            "refs/remotes",
        ])?;
        let mut refs = Vec::new();
        for line in out.lines() {
            let f: Vec<&str> = line.split('\0').collect();
            let [full, short, kind, id, peeled_kind, peeled, date] = f[..] else {
                continue;
            };
            let (kind_of, name) = if let Some(n) = full.strip_prefix("refs/tags/") {
                (RefKind::Tag, n)
            } else if let Some(n) = full.strip_prefix("refs/heads/") {
                (RefKind::Branch, n)
            } else if let Some(n) = full.strip_prefix("refs/remotes/") {
                // `origin/HEAD` only repeats another one.
                if n.ends_with("/HEAD") {
                    continue;
                }
                (RefKind::Branch, n)
            } else {
                continue;
            };
            let commit = match (kind, peeled_kind) {
                ("commit", _) => id.to_string(),
                ("tag", "commit") => peeled.to_string(),
                // A tag of a tag, which git before 2.45 peels once.
                ("tag", "tag") => {
                    let rev = format!("{full}^{{commit}}");
                    match self.run(&["rev-parse", "--verify", "--quiet", &rev]) {
                        Ok(id) => id.trim().to_string(),
                        Err(_) => continue,
                    }
                }
                // A tag of a file or a tree is no version.
                _ => continue,
            };
            refs.push(Ref {
                name: name.to_string(),
                kind: kind_of,
                rev: short.to_string(),
                commit,
                date: date.to_string(),
            });
        }
        Ok(refs)
    }

    fn head(&self) -> &'static str {
        "HEAD"
    }

    fn revision(&self, reads: &Reads) -> Result<Revision> {
        let commit = self.start(None)?;
        // `.` is the project's root (`-C`): another project's changes in the repository
        // do not count. Of the files not added yet, `look` tells those that the project reads.
        // With `--branch` it says which commit it compared with: a commit that landed since
        // `commit` was read (kept for a whole command) would make its changes look like none.
        let status = self.run(&[
            "status",
            "--porcelain=v2",
            "--branch",
            "--untracked-files=normal",
            "--",
            ".",
        ])?;
        let look = self.look(reads)?;
        let with = (status.lines()).find_map(|l| l.strip_prefix("# branch.oid "));
        let changed = match &commit {
            Some(id) if with != Some(id.as_str()) => {
                (self.changed(id, None, reads)?.iter()).any(|c| !c.beside)
            }
            // `1 .M S..U`: a submodule at its commit, with files in it that aren't added.
            _ => {
                let mut changed = false;
                for l in status.lines() {
                    changed |= match l.strip_prefix("1 .M S..U ") {
                        Some(rest) => self.nested_differs(rest, &look, reads)?,
                        None => !l.starts_with(['#', '?']),
                    };
                }
                changed
            }
        };
        Ok(Revision {
            commit,
            dirty: changed
                || look.untracked.iter().any(|(_, holds)| *holds)
                || !look.gone.is_empty()
                || !look.ignored.is_empty()
                || !self.unwatched(&look, false, reads)?.is_empty(),
            left_out: {
                let nested = reads.nested(look.left_out.iter().map(|(p, _)| p.as_str()));
                (look.left_out.iter())
                    .filter(|(p, _)| reads.scans(p) && !nested.holds(p))
                    .count()
            },
        })
    }

    fn last_commit(&self) -> Result<Option<String>> {
        self.start(None)
    }

    fn describe(&self) -> Result<Option<String>> {
        let Some(id) = self.start(None)? else {
            return Ok(None);
        };
        let name = self.run(&["describe", "--tags", "--always", "--abbrev=8", &id])?;
        Ok(Some(name.trim().to_string()).filter(|n| !n.is_empty()))
    }

    fn changed(&self, base: &str, head: Option<&str>, reads: &Reads) -> Result<Vec<FileChange>> {
        let base = self.commit(base)?;
        let to = head.map(|h| self.commit(h)).transpose()?;
        let (mut changes, look) = self.compared(&base, to.as_deref(), reads, head.is_none())?;
        // Files git does not track yet are new in the working tree.
        let ignored = look.ignored.into_iter().map(|p| (p, true));
        for (path, holds) in look.untracked.into_iter().chain(ignored) {
            // Taken out of the index but there still: a change of the file, not a new one.
            if head.is_none()
                && let Some(c) =
                    (changes.iter_mut()).find(|c| c.status == FileStatus::Deleted && c.path == path)
            {
                c.status = FileStatus::Modified;
                c.hunks.clear();
                continue;
            }
            changes.push(FileChange {
                path,
                status: FileStatus::Added,
                hunks: Vec::new(),
                old: None,
                new: None,
                mode: Mode::Same,
                beside: !holds,
            });
        }
        Ok(changes)
    }

    fn read_at(&self, rev: Option<&str>, path: &str) -> Result<Option<String>> {
        let Some(rev) = rev else {
            return crate::store::read_if_present(&self.root.join(path))
                .map_err(|e| err!(Io, "cannot read {path}: {e}"));
        };
        if rev.starts_with('-') {
            bail!(InvalidInput, "invalid revision '{rev}'");
        }
        self.cat(&format!("{}:./{path}", self.by_id(rev)))
    }

    fn read_at_with_handle(
        &self,
        rev: &str,
        path: &str,
    ) -> Result<Option<(Option<String>, String)>> {
        if rev.starts_with('-') {
            bail!(InvalidInput, "invalid revision '{rev}'");
        }
        let blob = self.cat_with_id(&format!("{}:./{path}", self.by_id(rev)))?;
        Ok(blob.map(|(id, text)| (Some(id), text)))
    }

    fn show(&self, rev: &str) -> Result<CommitChanges> {
        let id = self.commit(rev)?;
        let out = self.run(&[
            "log",
            "-1",
            "--root",
            "--relative",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--diff-merges=first-parent",
            "--format=%x1e%H%x1f%an%x1f%aI%x1f%cI%x1f%s",
            &id,
            "--",
        ])?;
        match parse_raw_log(&out).into_iter().next() {
            Some(c) => Ok(c),
            None => bail!(NotFound, "unknown revision '{rev}'"),
        }
    }

    fn made_on(&self, rev: &str) -> Result<(String, Vec<String>)> {
        if rev.starts_with('-') {
            bail!(InvalidInput, "invalid revision '{rev}'");
        }
        // As stored: `%P` leaves out the parents that a shallow clone lacks.
        let out = self.run_raw(&[
            "log",
            "-1",
            "--no-patch",
            "--no-notes",
            "--no-decorate",
            "--pretty=raw",
            rev,
            "--",
        ])?;
        let text = String::from_utf8_lossy(&out.stdout);
        let head = || text.lines().take_while(|l| !l.is_empty());
        let Some(id) = head().find_map(|l| l.strip_prefix("commit ")) else {
            bail!(NotFound, "unknown revision '{rev}'");
        };
        let on = head().filter_map(|l| l.strip_prefix("parent "));
        Ok((
            id.trim().to_string(),
            on.map(|p| p.trim().to_string()).collect(),
        ))
    }

    fn joining(&self) -> Result<Option<Vec<String>>> {
        let Some(file) = merge_head(&self.root) else {
            return Ok(None);
        };
        let Some(ours) = self.start(None)? else {
            return Ok(None);
        };
        let text = crate::store::read_if_present(&file)
            .map_err(|e| err!(Io, "cannot read {}: {e}", file.display()))?;
        let is_id =
            |l: &&str| matches!(l.len(), 40 | 64) && l.bytes().all(|b| b.is_ascii_hexdigit());
        let theirs: Vec<String> = (text.unwrap_or_default().lines())
            .map(str::trim)
            .filter(is_id)
            .map(str::to_string)
            .collect();
        // Committed or given up since the look.
        if theirs.is_empty() {
            return Ok(None);
        }
        Ok(Some(std::iter::once(ours).chain(theirs).collect()))
    }

    fn joined_files(&self, paths: &[String]) -> Result<Vec<(String, Vec<String>)>> {
        // `MODE OID STAGE\tPATH`: 2 is the version of this branch, 3 of the other.
        // What was in conflict and is added since is kept with them until the merge is committed.
        let joining = self.joining()?;
        let undo = joining.as_ref().map(|_| "--resolve-undo");
        let args: Vec<&str> = (["ls-files", "-z", "--unmerged"].into_iter())
            .chain(undo)
            .collect();
        let listed = self.run(&args)?;
        let mut unmerged: HashMap<&str, Vec<&str>> = HashMap::new();
        for entry in listed.split('\0') {
            let Some((meta, path)) = entry.split_once('\t') else {
                continue;
            };
            let of = unmerged.entry(path).or_default();
            let mut meta = meta.split(' ').skip(1);
            if let (Some(id), Some("2" | "3")) = (meta.next(), meta.next()) {
                of.push(id);
            }
        }
        let joining = joining.unwrap_or_default();
        let mut out = Vec::new();
        for path in paths {
            let mut sides = Vec::new();
            match unmerged.get(path.as_str()) {
                Some(ids) => {
                    for id in ids {
                        sides.extend(self.cat(id)?);
                    }
                }
                None => {
                    for side in &joining {
                        sides.extend(self.read_at(Some(side), path)?);
                    }
                    // One branch may have it by another name.
                    if sides.len() < joining.len() {
                        sides.clear();
                    }
                }
            }
            if !sides.is_empty() {
                out.push((path.clone(), sides));
            }
        }
        Ok(out)
    }

    fn common(&self, a: &str, b: &str) -> Result<Option<Vec<String>>> {
        if [a, b].iter().any(|c| c.starts_with('-')) {
            bail!(InvalidInput, "invalid revision");
        }
        let out = self.run_raw(&["merge-base", "--all", a, b])?;
        // 1: they have none in common. Anything else: one of them is not there.
        if !matches!(out.status.code(), Some(0 | 1)) {
            return Ok(None);
        }
        let found: Vec<String> = (String::from_utf8_lossy(&out.stdout).lines())
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        let Some(begins) = self.begins()? else {
            return Ok(Some(found));
        };
        // Cut off: another way back to where they went apart may be missing. None is when the
        // history ends nowhere between.
        let ends: HashSet<&str> = begins.lines().map(str::trim).collect();
        let without: Vec<String> = found.iter().map(|c| format!("^{c}")).collect();
        let mut args = vec!["rev-list", a, b];
        args.extend(without.iter().map(String::as_str));
        args.push("--");
        let between = self.run(&args)?;
        let whole = !found.is_empty()
            && !ends.is_empty()
            && !between.lines().any(|c| ends.contains(c.trim()));
        Ok(whole.then_some(found))
    }

    fn before(&self, commit: &str) -> String {
        // The first parent, for a merge too.
        format!("{commit}^")
    }

    fn joined(&self, commit: &str, side: usize) -> String {
        format!("{commit}^{}", side + 1)
    }

    fn read_content(&self, handle: &str) -> Result<Option<String>> {
        if !handle.chars().all(|c| c.is_ascii_hexdigit()) || handle.is_empty() {
            bail!(InvalidInput, "'{handle}' is not a git object id");
        }
        self.cat(handle)
    }

    fn files_at(&self, rev: &str) -> Result<Option<std::collections::HashSet<String>>> {
        let id = self.commit(rev)?;
        let files = self.run(&["ls-tree", "-r", "--name-only", "-z", &id, "--", "."])?;
        Ok(Some(
            (files.split('\0'))
                .filter(|f| !f.is_empty())
                .map(str::to_string)
                .collect(),
        ))
    }

    fn in_history(&self, commit: &str, of: &str) -> Result<bool> {
        let (commit, of) = (&*self.commit(commit)?, format!("^{}", self.commit(of)?));
        // The first commit of `commit`'s history that `of` does not have: none.
        let missing = self.run(&["rev-list", "--max-count=1", commit, &of, "--"])?;
        Ok(missing.trim().is_empty())
    }

    fn joined_since(&self, from: &str, to: &str) -> Result<Vec<String>> {
        let (from, to) = (self.commit(from)?, self.commit(to)?);
        let listed = self.run(&[
            "rev-list",
            "--topo-order",
            "--reverse",
            "--parents",
            "--timestamp",
            &to,
            &format!("^{from}"),
            "--",
        ])?;
        // Those made on `from`, which come after it, and those that are not.
        let mut after: HashSet<&str> = HashSet::from([from.as_str()]);
        let mut beside: Vec<(i64, &str, Vec<&str>)> = Vec::new();
        for line in listed.lines() {
            let mut words = line.split(' ');
            let (Some(Ok(at)), Some(id)) = (words.next().map(str::parse), words.next()) else {
                bail!(Internal, "git rev-list gave '{line}'");
            };
            let parents: Vec<&str> = words.collect();
            match parents.iter().any(|p| after.contains(p)) {
                true => {
                    after.insert(id);
                }
                false => beside.push((at, id, parents)),
            }
        }
        let apart = match from == to || after.len() > 1 {
            true => Vec::new(),
            false => (self.common(&from, &to)?)
                .ok_or_else(|| err!(NotFound, "where {from} and {to} went apart is not here"))?,
        };
        if beside.is_empty() {
            return Ok(apart);
        }
        let made = self.run(&["log", "-1", "--format=%ct", &from, "--"])?;
        let made: i64 = (made.trim().parse())
            .map_err(|_| err!(Internal, "git log gave the time '{}'", made.trim()))?;
        beside.retain(|(at, _, _)| *at <= made);
        let before: HashSet<&str> = (beside.iter()).flat_map(|b| b.2.iter().copied()).collect();
        Ok((beside.iter())
            .filter(|b| !before.contains(b.1))
            .map(|b| b.1.to_string())
            .chain(apart)
            .collect())
    }

    fn apart(&self, from: &str, to: &str) -> Result<Vec<Apart>> {
        let (from, to) = (&*self.commit(from)?, &*self.commit(to)?);
        let top = self.top()?;
        let mut args = WHOLE.to_vec();
        args.extend(["diff-tree", "-r"]);
        args.extend(RAW);
        args.extend([from, to]);
        let differ = self.run(&args)?;
        (differ.lines())
            .map(|l| match parse_apart(l, &top) {
                Some(a) => Ok(a),
                None => bail!(Io, "git diff-tree gave a line tyr cannot read: {l}"),
            })
            .collect()
    }

    fn changed_outside(&self, but: &Path) -> Result<bool> {
        let status = self.run(&[
            "status",
            "--porcelain",
            "-z",
            "--no-renames",
            "--untracked-files=normal",
            "--ignore-submodules=none",
            "--",
            ":/",
        ])?;
        let top = self.top()?;
        let top = crate::store::canonical(&top).unwrap_or(top);
        let but = crate::store::canonical(but).unwrap_or(but.to_path_buf());
        // Of a repository in there, such as a submodule, every file counts.
        let within = top != but && top.starts_with(&but);
        let left_out = |file: &Path| !within && file.starts_with(&but);
        Ok((status.split('\0'))
            // Not added: what the project reads of these, `revision` counts.
            .filter(|l| !l.starts_with("??"))
            .filter_map(|l| l.get(3..))
            .any(|file| !left_out(&top.join(file))))
    }

    fn only_adds(&self, from: &str, to: &str, allowed: &dyn Fn(&Apart) -> bool) -> Result<bool> {
        let (from, to) = (&*self.commit(from)?, &*self.commit(to)?);
        let top = self.top()?;
        let takes = |line: &str| parse_apart(line, &top).is_some_and(|a| allowed(&a));
        let range = format!("{from}..{to}");
        let mut args = WHOLE.to_vec();
        args.extend(["log", "--topo-order", "--format=%x1e%H %P"]);
        args.extend(RAW);
        args.extend([range.as_str(), "--"]);
        let log = self.run(&args)?;
        let mut next = to.to_string();
        for commit in log.split('\x1e').skip(1) {
            let mut lines = commit.lines();
            let ids: Vec<&str> = lines.next().unwrap_or_default().split(' ').collect();
            let [id, parent] = ids[..] else {
                return Ok(false);
            };
            let mut files = lines.filter(|l| !l.trim().is_empty()).peekable();
            if id != next || files.peek().is_none() || !files.all(takes) {
                return Ok(false);
            }
            next = parent.to_string();
        }
        Ok(next == from)
    }

    fn export(&self, rev: &str, dir: &Path) -> Result<PathBuf> {
        let rev = &*self.commit(rev)?;
        let prefix = self.run(&["rev-parse", "--show-prefix"])?;
        let files = self.run(&["ls-tree", "-r", "--name-only", "-z", rev, "--", "."])?;
        // A temporary index of its own, in `dir` (hidden: no scan reads it): the
        // repository's index and work tree stay as they are.
        let index = dir.join(".tyr-export-index");
        let mut to = dir.to_string_lossy().into_owned();
        if !to.ends_with(['/', '\\']) {
            to.push('/');
        }
        self.with_index(&index, &["read-tree", rev], None)?;
        let prefix_arg = format!("--prefix={to}");
        self.with_index(
            &index,
            &["checkout-index", "-z", "--stdin", "-f", &prefix_arg],
            Some(&files),
        )?;
        Ok(dir.join(prefix.trim()))
    }

    fn nested_commit(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let rev = &*self.commit(rev)?;
        // Beside or above the repository, not in it: git refuses such a path.
        let depth = self.run(&["rev-parse", "--show-prefix"])?;
        let depth = depth.trim().split('/').filter(|p| !p.is_empty()).count();
        if path.split('/').take_while(|p| *p == "..").count() > depth {
            return Ok(None);
        }
        let out = self.run(&["ls-tree", rev, "--", path.trim_end_matches('/')])?;
        Ok(out.lines().find_map(|l| {
            let (meta, _) = l.split_once('\t')?;
            let mut parts = meta.split_whitespace();
            (parts.next()? == "160000" && parts.next()? == "commit")
                .then(|| parts.next().map(str::to_string))
                .flatten()
        }))
    }

    fn last_written(
        &self,
        path: &str,
        texts: &[&str],
    ) -> Result<std::collections::HashMap<String, String>> {
        let mut found = std::collections::HashMap::new();
        // Plain texts only: each goes into one argument, several into one expression.
        let mut all: Vec<&str> = texts.iter().copied().filter(|t| searchable(t)).collect();
        all.sort_unstable();
        all.dedup();
        // In parts of at most `PICKAXE_BYTES`: one argument holds a part (Windows takes
        // 32 K for a whole command line).
        let mut parts: Vec<Vec<&str>> = Vec::new();
        let mut size = 0;
        for t in all {
            match parts.last_mut() {
                Some(part) if size + t.len() < PICKAXE_BYTES => part.push(t),
                _ => {
                    parts.push(vec![t]);
                    size = 0;
                }
            }
            size += t.len() + 3;
        }
        for left in parts {
            self.written_in(path, left, &mut found)?;
        }
        Ok(found)
    }

    fn version_at(&self, when: &When) -> Result<Commit> {
        let told = self.run(&["rev-parse", &format!("--since={}", when.words())])?;
        let at: u64 = (told.trim().strip_prefix("--max-age="))
            .and_then(|n| n.parse().ok())
            .ok_or_else(|| err!(Internal, "git does not read the time '{}'", when.words()))?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(u64::MAX, |d| d.as_secs());
        // Git wraps a time before 1970 around.
        let at = if at > now && when.is_past() { 0 } else { at };
        if at > now {
            bail!(InvalidInput, "it is still to come");
        }
        let Some(head) = self.start(None)? else {
            bail!(NotFound, "there is no commit yet");
        };
        let format = "--format=%H%x1f%an%x1f%aI%x1f%cI%x1f%s";
        // Not `--before`, which reads a small number as something else than seconds.
        let before = format!("--min-age={at}");
        let line = self.run(&["log", "-1", "--first-parent", &before, format, &head])?;
        if let Some(c) = parse_header(line.trim_matches(['\n', '\r'])) {
            return Ok(c);
        }
        let line = self.run(&["log", "--first-parent", "--reverse", format, &head])?;
        let first = (line.lines().next().and_then(parse_header))
            .ok_or_else(|| err!(Internal, "git log gave no first commit"))?;
        let shallow = self.run(&["rev-parse", "--is-shallow-repository"])?;
        let (day, id) = (
            first.committed.get(..10).unwrap_or(&first.committed),
            first.id.get(..8).unwrap_or(&first.id),
        );
        if shallow.trim() == "true" {
            bail!(
                InvalidInput,
                "this clone holds the history only from {day} ({id}) on: `git fetch --unshallow` gets the rest"
            );
        }
        bail!(NotFound, "the history here begins on {day} ({id})");
    }

    fn history_from<'a>(
        &'a self,
        paths: &[String],
        from: Option<&Position>,
        after: Option<&str>,
    ) -> Result<(CommitStream<'a>, String)> {
        // All a commit changed, not only what is under `paths`.
        self.log(paths, from, after, Listing::of(&["--full-diff"]))
    }

    fn wrote(&self, text: &str, within: Duration) -> Result<Search> {
        let stopped = Arc::new(AtomicBool::new(false));
        if text.len() > PICKAXE_BYTES || text.chars().any(char::is_control) {
            bail!(InvalidInput, "git cannot search for it");
        }
        // There git fetches each old version it reads, one by one, whatever time that takes.
        let fetched = self.run_raw(&["config", "--get-regexp", r"^remote\..*\.promisor$"]);
        if fetched.is_ok_and(|o| o.status.success()) {
            bail!(
                InvalidInput,
                "this clone holds the old files only in part (`git clone --filter`)"
            );
        }
        // A value stands in quotes or between tags. The end counts too: a commit that takes
        // S-3 away and adds S-30 would else have as many as before. Of an id only the
        // beginning may be known, and it may be written in capitals.
        let space = "[[:space:]]*";
        let hex = |b: u8| b.is_ascii_hexdigit() || b == b'-';
        let search = match text.len() >= 8 && text.bytes().all(hex) {
            true => {
                let either = |c: char| match c.is_ascii_alphabetic() {
                    true => format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase()),
                    false => c.to_string(),
                };
                let id: String = text.chars().map(either).collect();
                format!("-S[\"'>]{space}{id}")
            }
            false => format!("-S[\"'>]{space}{}{space}[\"'<]", as_written(text)),
        };
        let options = ["--full-history", "--no-merges", "--pickaxe-regex", &search];
        let how = Listing {
            limit: Some((within, &stopped)),
            ..Listing::of(&options)
        };
        let commits = self.log(&[], None, None, how)?.0;
        Ok(Search { commits, stopped })
    }

    fn touching(
        &self,
        paths: &[String],
        from: Option<&Position>,
        after: Option<&str>,
    ) -> Result<(CommitStream<'static>, String)> {
        // Each side of a merge is read, also one whose version of a file it did not keep.
        let how = Listing {
            every_side: true,
            ..Listing::of(&["--full-history"])
        };
        self.log(paths, from, after, how)
    }

    fn every(&self, start: &str) -> Result<CommitStream<'static>> {
        let from = Position {
            start: start.to_string(),
            read: 0,
        };
        // `--sparse`: none is left out for changing nothing here, so each parent is listed.
        let options = ["--full-history", "--sparse"];
        let prefix = self.run(&["rev-parse", "--show-prefix"])?;
        let prefix = prefix.trim_end_matches(['\r', '\n']).to_string();
        let whole = !prefix.is_empty();
        let how = Listing {
            every_side: true,
            whole,
            ..Listing::of(&options)
        };
        let log = self.log(&[], Some(&from), None, how)?.0;
        if !whole {
            return Ok(log);
        }
        let up = "../".repeat(prefix.matches('/').count());
        Ok(Box::new(log.map(move |c| {
            c.map(|mut c| {
                for f in (c.files.iter_mut()).chain(c.other_sides.iter_mut().flatten()) {
                    f.path = match f.path.strip_prefix(&prefix) {
                        Some(p) => p.to_string(),
                        None => format!("{up}{}", f.path),
                    };
                }
                c
            })
        })))
    }
}

/// Whether `last_written` can search for `text`: letters, digits and `:._+/=-`, not
/// starting with `-` (a fingerprint written by another tool may be anything).
fn searchable(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with('-')
        && (text.bytes()).all(|b| b.is_ascii_alphanumeric() || b":._+/=-".contains(&b))
}

/// A [`searchable`] text as a part of an extended regular expression matching it alone.
fn escaped(text: &str) -> String {
    text.replace('.', "\\.").replace('+', "\\+")
}

/// Any text as a part of an extended regular expression that matches it as an attribute or an
/// element may hold it.
fn as_written(text: &str) -> String {
    let one = |c: char| match c {
        '&' => "(&|&amp;)".to_string(),
        '<' => "(<|&lt;)".to_string(),
        '>' => "(>|&gt;)".to_string(),
        '"' => "(\"|&quot;)".to_string(),
        '\'' => "('|&apos;|&#39;)".to_string(),
        c if r"\.[]{}()*+?^$|".contains(c) => format!("\\{c}"),
        c => c.to_string(),
    };
    text.chars().map(one).collect()
}

/// The most bytes of texts `last_written` puts into one search.
const PICKAXE_BYTES: usize = 8 * 1024;

/// `id\x1fauthor\x1fdate\x1fcommitted\x1fsummary` → a commit.
fn parse_header(line: &str) -> Option<Commit> {
    // The summary comes last and keeps any separator it holds.
    let f: Vec<&str> = line.splitn(5, '\x1f').collect();
    (f.len() == 5).then(|| Commit {
        id: f[0].to_string(),
        author: f[1].to_string(),
        date: f[2].to_string(),
        committed: f[3].to_string(),
        summary: f[4].to_string(),
    })
}

/// The output of `git log --raw --no-abbrev --format=%x1e%H%x1f%an%x1f%aI%x1f%cI%x1f%s`: each
/// commit's header line, then its changed files with their blob ids.
pub fn parse_raw_log(text: &str) -> Vec<CommitChanges> {
    text.split('\x1e').filter_map(parse_raw_record).collect()
}

/// One commit of [`parse_raw_log`]'s input, without the leading separator.
fn parse_raw_record(rec: &str) -> Option<CommitChanges> {
    let mut lines = rec.lines().map(|l| l.strip_suffix('\r').unwrap_or(l));
    let commit = parse_header(lines.next()?)?;
    let files = lines.filter_map(parse_raw_line).collect();
    Some(CommitChanges {
        commit,
        parents: Vec::new(),
        files,
        other_sides: Vec::new(),
    })
}

/// `:100644 100644 <old> <new> M\tpath` → a change; an all-zero id means no content.
fn parse_raw_line(line: &str) -> Option<FileChange> {
    let (meta, path) = line.strip_prefix(':')?.split_once('\t')?;
    let f: Vec<&str> = meta.split(' ').collect();
    let [was, is, old, new, status] = f[..] else {
        return None;
    };
    let id = |s: &str| (!s.bytes().all(|b| b == b'0')).then(|| s.to_string());
    let status = match status.chars().next()? {
        'A' => FileStatus::Added,
        'D' => FileStatus::Deleted,
        _ => FileStatus::Modified,
    };
    let path = if path.len() >= 2 && path.starts_with('"') && path.ends_with('"') {
        unquote(&path[1..path.len() - 1])
    } else {
        path.to_string()
    };
    let (old, new) = (id(old), id(new));
    Some(FileChange {
        path,
        status,
        hunks: Vec::new(),
        mode: match status {
            FileStatus::Modified if was == is => Mode::Same,
            FileStatus::Modified if old == new => Mode::Alone,
            FileStatus::Modified => Mode::Differs,
            _ => Mode::Same,
        },
        beside: false,
        old,
        new,
    })
}

/// The options before a command of git that give paths from the top of the repository.
const WHOLE: [&str; 2] = ["-c", "diff.relative=false"];

/// Every file that differs, a line each, whatever the configuration leaves out.
const RAW: [&str; 5] = [
    "--raw",
    "--no-abbrev",
    "--no-renames",
    "--ignore-submodules=none",
    "--no-ext-diff",
];

/// `:100644 100644 <old> <new> M\tpath` of a repository whose work tree is `top`, with what the
/// two versions hold there; `None` for a kind of file that git does not have.
fn parse_apart(line: &str, top: &Path) -> Option<Apart> {
    let c = parse_raw_line(line)?;
    let mut modes = line.strip_prefix(':')?.split(' ');
    let mut held = |handle: Option<String>| -> Option<Option<Held>> {
        let is = match modes.next()? {
            "000000" => return Some(None),
            "100644" | "100755" | "100664" => HeldAs::File,
            "120000" => HeldAs::Link,
            "160000" => HeldAs::Nested,
            _ => return None,
        };
        Some(Some(Held {
            handle: handle?,
            is,
        }))
    };
    let (old, new) = (held(c.old)?, held(c.new)?);
    Some(Apart {
        path: top.join(&c.path),
        old,
        new,
    })
}

/// `git diff --raw`, with `--patch -U0` too the lines after the files: the files that differ,
/// each with its lines where the patch has them. One whose mode alone differs is left out but
/// with `modes`.
fn parse_raw_diff(text: &str, modes: bool) -> Vec<FileChange> {
    let mut files: Vec<FileChange> = (text.lines())
        .take_while(|l| l.starts_with(':'))
        .filter_map(parse_raw_line)
        .filter(|c| c.old != c.new || c.old.is_none() || modes && c.mode == Mode::Alone)
        .collect();
    let mut hunks: HashMap<String, Vec<Hunk>> = (parse_diff(text).into_iter())
        .map(|c| (c.path, c.hunks))
        .collect();
    for f in &mut files {
        f.hunks = hunks.remove(&f.path).unwrap_or_default();
    }
    files
}

/// The files and hunks of `git diff -U0` output.
pub fn parse_diff(text: &str) -> Vec<FileChange> {
    let mut out: Vec<FileChange> = Vec::new();
    let mut old_path: Option<String> = None;
    // The lines of a hunk still to come, which may read as anything.
    let (mut old_left, mut new_left) = (0usize, 0usize);
    for line in text.lines() {
        if (old_left > 0 || new_left > 0) && !line.starts_with('\\') {
            // A line of context, which a setting can ask for, is of both sides.
            if !line.starts_with('+') {
                old_left = old_left.saturating_sub(1);
            }
            if !line.starts_with('-') {
                new_left = new_left.saturating_sub(1);
            }
            continue;
        }
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.starts_with("diff --git ") {
            old_path = None;
        } else if let Some(p) = line.strip_prefix("--- ") {
            old_path = diff_path(p, "a/");
        } else if let Some(p) = line.strip_prefix("+++ ") {
            let (path, status) = match (diff_path(p, "b/"), old_path.take()) {
                (Some(new), None) => (new, FileStatus::Added),
                (Some(new), Some(_)) => (new, FileStatus::Modified),
                (None, Some(old)) => (old, FileStatus::Deleted),
                (None, None) => continue,
            };
            out.push(FileChange {
                path,
                status,
                hunks: Vec::new(),
                old: None,
                new: None,
                mode: Mode::Same,
                beside: false,
            });
        } else if let Some(h) = line.strip_prefix("@@ ")
            && let Some(f) = out.last_mut()
            && let Some(hunk) = parse_hunk(h)
        {
            (old_left, new_left) = (hunk.old_len, hunk.new_len);
            f.hunks.push(hunk);
        }
    }
    out
}

/// `a/path` (or `"a/pa\"th"`, quoted by git) without the prefix; `None` for `/dev/null`.
fn diff_path(p: &str, prefix: &str) -> Option<String> {
    let p = p.split('\t').next().unwrap_or(p);
    if p == "/dev/null" {
        return None;
    }
    let p = if p.starts_with('"') && p.ends_with('"') && p.len() >= 2 {
        unquote(&p[1..p.len() - 1])
    } else {
        p.to_string()
    };
    Some(p.strip_prefix(prefix).map(str::to_string).unwrap_or(p))
}

/// Undo git's C-style quoting of a path.
fn unquote(s: &str) -> String {
    let mut bytes = Vec::new();
    let mut it = s.bytes().peekable();
    while let Some(b) = it.next() {
        if b != b'\\' {
            bytes.push(b);
            continue;
        }
        match it.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(d @ b'0'..=b'7') => {
                let mut v = (d - b'0') as u32;
                for _ in 0..2 {
                    if let Some(&n @ b'0'..=b'7') = it.peek() {
                        v = v * 8 + (n - b'0') as u32;
                        it.next();
                    }
                }
                bytes.push(v as u8);
            }
            Some(o) => bytes.push(o),
            None => bytes.push(b'\\'),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `-a,b +c,d @@ …` → a hunk (a missing length is 1).
fn parse_hunk(h: &str) -> Option<Hunk> {
    let mut parts = h.split_whitespace();
    let old = parts.next()?.strip_prefix('-')?;
    let new = parts.next()?.strip_prefix('+')?;
    let range = |s: &str| -> Option<(usize, usize)> {
        match s.split_once(',') {
            Some((a, b)) => Some((a.parse().ok()?, b.parse().ok()?)),
            None => Some((s.parse().ok()?, 1)),
        }
    };
    let (old_start, old_len) = range(old)?;
    let (new_start, new_len) = range(new)?;
    Some(Hunk {
        old_start,
        old_len,
        new_start,
        new_len,
    })
}

#[cfg(test)]
mod tests;
