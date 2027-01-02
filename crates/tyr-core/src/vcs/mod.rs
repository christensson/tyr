//! Version control, optional and behind a trait.
//!
//! tyr reads and writes plain files and works without any version control. Features that
//! need history (`impact`, `log`) go through [`Vcs`], chosen by the model's `vcs:` setting:
//! nothing outside this module runs a VCS command or knows which one is used. Git is the
//! only backend today; another (Mercurial, Perforce, a server) is one more implementation
//! of the trait and one more name in [`VcsKind`]. See `docs/adr/0007-optional-vcs-layer.md`.

use std::path::Path;
use std::process::Command;

use crate::model::Model;
use crate::{Result, bail};

pub mod across;
mod git;
mod once;
mod watched;

pub use git::{Git, parse_diff, parse_raw_log};
pub use once::{Once, keep_nothing, once};
pub(crate) use once::{forget, forget_work_tree};
pub use watched::{State, Watched};

/// Files that say what a scan leaves out.
pub(crate) const IGNORE_FILES: [&str; 2] = [".gitignore", ".tyrignore"];

/// What a project reads of its work tree. A work tree can hide a difference from version
/// control (a file it was told to take as unchanged, or that a setting of the user's
/// ignores): with this, a comparison looks at such a file itself where the project reads it,
/// and leaves the others alone.
#[derive(Clone, Copy)]
pub struct Reads<'a> {
    model: &'a Model,
    /// The files it found tags in, sorted.
    files: &'a [String],
    /// The directory asked about, with a `/` after it: a repository nested in the project.
    under: &'a str,
    /// Whether files whose mode alone differs are asked for.
    pub(crate) modes: bool,
}

impl<'a> Reads<'a> {
    /// The project of `model`, whose scan found tags in `files` (sorted, as
    /// `Project::known_files` is; none when only what version control tracks matters).
    pub fn new(model: &'a Model, files: &'a [String]) -> Reads<'a> {
        Reads {
            model,
            files,
            under: "",
            modes: false,
        }
    }

    /// With the files whose mode alone differs ([`FileChange::mode`]), which hold what they held.
    pub(crate) fn with_modes(self) -> Reads<'a> {
        Reads {
            modes: true,
            ..self
        }
    }

    /// The same for the repository nested at `under` (with a `/` after it).
    pub(crate) fn under(self, under: &'a str) -> Reads<'a> {
        Reads { under, ..self }
    }

    /// Whether the project reads a file at `path` by its name: a scanned one, its model, its
    /// list of known gaps, or
    /// one that says what is scanned ([`Reads::rule`]).
    pub(crate) fn by_name(&self, path: &str) -> bool {
        self.scans(path)
            || self.rule(path)
            || self.is_model(path)
            || self.under.is_empty() && path == crate::known_gaps::FILE
    }

    /// Whether a file at `path` may hold tags the project reads.
    pub(crate) fn scans(&self, path: &str) -> bool {
        !path.split('/').any(|p| p.starts_with('.'))
            && self.model.file_type_for(Path::new(path)).is_some()
    }

    /// Whether `path` says what is scanned: an ignore file, or the model of a directory that
    /// is a project of its own by it.
    pub(crate) fn rule(&self, path: &str) -> bool {
        let name = path.rsplit('/').next().unwrap_or(path);
        IGNORE_FILES.contains(&name)
            || (crate::model::MODEL_NAMES.contains(&name) && !self.is_model(path))
    }

    /// The directories among `paths` that are projects of their own, by their models.
    pub(crate) fn nested<'p>(&self, paths: impl Iterator<Item = &'p str>) -> Nested<'p> {
        Nested(
            (paths.filter_map(|p| p.rsplit_once('/')))
                .filter(|(dir, name)| {
                    crate::model::MODEL_NAMES.contains(name)
                        && !self.is_model(&format!("{dir}/{name}"))
                })
                .map(|(dir, _)| dir)
                .collect(),
        )
    }

    fn is_model(&self, path: &str) -> bool {
        let model = self.model.rel_path(&self.model.model_path);
        model.strip_prefix(self.under) == Some(path)
    }

    /// The files with tags, by their paths in the directory asked about, and the list of
    /// known gaps the project has read.
    fn found(&self) -> impl Iterator<Item = &'a str> {
        let under = self.under;
        let list = (self.model.known_gaps.is_there() && under.is_empty())
            .then_some(crate::known_gaps::FILE);
        (self.files.iter())
            .filter_map(move |f| f.strip_prefix(under))
            .chain(list)
    }
}

/// Directories that are projects of their own ([`Reads::nested`]).
pub(crate) struct Nested<'p>(std::collections::HashSet<&'p str>);

impl Nested<'_> {
    /// Whether `path` is in one of them.
    pub(crate) fn holds(&self, path: &str) -> bool {
        let mut rest = path;
        while !self.0.is_empty()
            && let Some((dir, _)) = rest.rsplit_once('/')
        {
            if self.0.contains(dir) {
                return true;
            }
            rest = dir;
        }
        false
    }
}

/// The version control systems tyr can use, as named in the model's `vcs:` setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VcsKind {
    Git,
}

impl VcsKind {
    /// Every name `vcs:` accepts; `none` means no version control.
    pub const NAMES: &[&str] = &["git", "none"];

    /// `Ok(None)` for `none`.
    pub fn parse(name: &str) -> std::result::Result<Option<VcsKind>, String> {
        match name {
            "git" => Ok(Some(VcsKind::Git)),
            "none" => Ok(None),
            other => Err(format!(
                "unknown vcs '{other}'; expected one of: {}",
                VcsKind::NAMES.join(", ")
            )),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            VcsKind::Git => "git",
        }
    }
}

/// How a file changed between two versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    /// Tracked, but version control leaves it out of the work tree (a sparse checkout): what
    /// it would be there is not known, and nobody deleted it. `old` and `new` are its contents
    /// in the base and as version control would put it there, the same when it is as in the
    /// base.
    LeftOut,
}

/// Lines that changed, as in a unified diff with no context: `old_len` lines from
/// `old_start` were replaced by `new_len` lines from `new_start` (1-based). A length of 0
/// means the change sits just after that line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunk {
    pub old_start: usize,
    pub old_len: usize,
    pub new_start: usize,
    pub new_len: usize,
}

impl Hunk {
    /// Whether the change touches lines `first..=last` of the new version.
    pub fn touches(&self, first: usize, last: usize) -> bool {
        if self.new_len == 0 {
            // Lines removed after `new_start`: inside the range if it continues past there.
            first <= self.new_start && self.new_start < last
        } else {
            self.new_start <= last && first < self.new_start + self.new_len
        }
    }
}

/// One changed file, project-relative and `/`-separated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    pub path: String,
    pub status: FileStatus,
    /// The changed lines, where the backend gives them: [`Vcs::changed`] against the working
    /// tree, but not for every file (one marked as binary, say).
    pub hunks: Vec<Hunk>,
    /// Opaque handles for the file's content before and after the change, for
    /// [`Vcs::read_content`], when the backend has them. The same handle always names the
    /// same content, so callers may cache by it.
    pub old: Option<String>,
    pub new: Option<String>,
    pub mode: Mode,
    /// Not under version control, and of no use to the project: it has no tag, could be read, and
    /// is no file of the model nor an ignore file. So it is no
    /// difference between the project and its last commit ([`Revision::dirty`]).
    pub beside: bool,
}

/// Whether what kind of file it is differs (git's mode: one that can be run, a link).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Same,
    Differs,
    /// And nothing else does.
    Alone,
}

impl FileChange {
    /// Whether it is left out of the work tree, though it differs from the base.
    pub fn left_out(&self) -> bool {
        self.status == FileStatus::LeftOut && self.old != self.new
    }
}

/// A commit (or the equivalent unit of another VCS).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Commit {
    pub id: String,
    pub author: String,
    /// ISO 8601: when it was written (the author date).
    pub date: String,
    pub summary: String,
    /// ISO 8601: when it was committed, which orders commits as the history lists them;
    /// to interleave the commits of several repositories.
    #[serde(skip)]
    #[schemars(skip)]
    pub committed: String,
}

/// What a [`Ref`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefKind {
    Tag,
    /// A branch, also one of a remote (`origin/main`).
    Branch,
}

impl RefKind {
    pub fn name(self) -> &'static str {
        match self {
            RefKind::Tag => "tag",
            RefKind::Branch => "branch",
        }
    }
}

/// A tag or a branch: a name for a commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ref {
    /// As people write it: `v1.2`, `main`, `origin/main`.
    pub name: String,
    pub kind: RefKind,
    /// The name as a revision, which reads no other one: `name`, or longer where a tag and a
    /// branch share it (`heads/v1.2`).
    pub rev: String,
    /// The id of the commit it names.
    pub commit: String,
    /// ISO 8601: when the tag was made, or the commit of a branch.
    pub date: String,
}

/// The version the files of a project are at: the last commit, and whether the files under
/// the project's root differ from it ([`Vcs::revision`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
pub struct Revision {
    /// The last commit's id; absent before the first commit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Files under the project's root differ from the last commit: changed, staged or
    /// deleted, a nested project's too. A file that isn't added yet, or that is ignored, counts
    /// only when the project reads tags in it, or it is one of the model. Of another project
    /// whose `version` the model names, also a changed file anywhere in its repository.
    pub dirty: bool,
    /// How many files the project would read are left out of the work tree (a sparse
    /// checkout): what they hold is in no report.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub left_out: usize,
}

impl Revision {
    /// The last commit, when the files are as it has them.
    pub fn unchanged(&self) -> Option<&str> {
        self.commit.as_deref().filter(|_| !self.dirty)
    }
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// A file that two commits hold differently, anywhere in their repository ([`Vcs::apart`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Apart {
    /// Where a work tree has it.
    pub path: std::path::PathBuf,
    /// What each of the two holds; `None`: not there.
    pub old: Option<Held>,
    pub new: Option<Held>,
}

/// What a commit holds at a path: its content's handle, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub handle: String,
    pub is: HeldAs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldAs {
    File,
    /// A symbolic link.
    Link,
    /// The commit of a repository nested there.
    Nested,
}

impl Apart {
    /// The same, seen from the other commit.
    pub fn turned(self) -> Apart {
        Apart {
            path: self.path,
            old: self.new,
            new: self.old,
        }
    }
}

/// A commit and the files it changed against its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitChanges {
    pub commit: Commit,
    /// In a history, the ids of the commits it was made on, the line it was merged into first.
    pub parents: Vec<String>,
    pub files: Vec<FileChange>,
    /// Of a merge in a history: the files against each further commit it joined. Empty for
    /// other commits; `files` too for a merge that is the same as one of those it joined
    /// ([`Vcs::touching`] gives such a merge its files against the others).
    pub other_sides: Vec<Vec<FileChange>>,
}

/// What tyr needs from a version control system. Paths are project-relative.
pub trait Vcs {
    /// The backend's name, as in the model.
    fn name(&self) -> &'static str;
    /// The name of the last commit, which the working tree is compared with (`HEAD` for
    /// git).
    fn head(&self) -> &'static str;
    /// The last commit and whether the files under the project's root differ from it,
    /// for a report to name its source (`--stamp`).
    fn revision(&self, reads: &Reads) -> Result<Revision>;
    /// The last commit as people name it (git: its tag, the nearest tag before it with the
    /// distance, else its short id); `None` before the first commit.
    fn describe(&self) -> Result<Option<String>>;

    /// The last commit's id; `None` before the first one.
    fn last_commit(&self) -> Result<Option<String>>;
    /// Files changed between `base` and `head`; `None` for `head` means the working tree,
    /// with files not under version control yet counted as added. Of the working tree, what
    /// `reads` names is looked at whatever version control was told: a file it takes as
    /// unchanged is compared, one it ignores that holds tags is added, and one it leaves out
    /// is given as [`FileStatus::LeftOut`], also when it is as in the base.
    fn changed(&self, base: &str, head: Option<&str>, reads: &Reads) -> Result<Vec<FileChange>>;
    /// A file's text at a revision (`None` for the working tree); `None` when it did not
    /// exist there.
    fn read_at(&self, rev: Option<&str>, path: &str) -> Result<Option<String>>;
    /// A file's text at revision `rev`, with its content handle when the backend has one
    /// (the handle a [`FileChange`] gives for that content); `None` when it did not exist
    /// there.
    fn read_at_with_handle(
        &self,
        rev: &str,
        path: &str,
    ) -> Result<Option<(Option<String>, String)>> {
        Ok(self.read_at(Some(rev), path)?.map(|t| (None, t)))
    }
    /// For each of `texts`, the newest commit, from the last one, that wrote it into file
    /// `path` (changed how often it occurs there), by text. A text no commit wrote, and one
    /// this backend cannot search for, is left out.
    fn last_written(
        &self,
        _path: &str,
        _texts: &[&str],
    ) -> Result<std::collections::HashMap<String, String>> {
        Ok(std::collections::HashMap::new())
    }
    /// The commit `rev` names, with the files it changed against the commit before it:
    /// every file as added for the first commit, and a merge against the line it was
    /// merged into. Fails with `NotFound` for an unknown revision.
    fn show(&self, rev: &str) -> Result<CommitChanges>;
    /// The name of the version before commit `commit` (its full id), which [`Vcs::show`]
    /// compares it with. Before the first commit it names nothing: [`Vcs::read_at`] finds no
    /// file there.
    fn before(&self, commit: &str) -> String;
    /// The name of a version that the merge `commit` joined: 0 for [`Vcs::before`], then
    /// one for each of its [`CommitChanges::other_sides`].
    fn joined(&self, commit: &str, side: usize) -> String {
        let _ = side;
        self.before(commit)
    }
    /// The content a [`FileChange`] handle names; `None` when there is none.
    fn read_content(&self, handle: &str) -> Result<Option<String>>;
    /// Write the files under the project's root as revision `rev` has them into the empty
    /// directory `dir`, and return where the project's root is in it: for a report to scan
    /// a version whose ignore files differ (ADR 0041). Nothing of the work tree changes.
    fn export(&self, rev: &str, dir: &std::path::Path) -> Result<std::path::PathBuf> {
        let _ = (rev, dir);
        crate::bail!(NotAllowed, "{} cannot write out a version", self.name())
    }
    /// The files under the project's root that revision `rev` holds, project-relative with
    /// `/`; `None` where version control cannot list them.
    fn files_at(&self, rev: &str) -> Result<Option<std::collections::HashSet<String>>> {
        let _ = rev;
        Ok(None)
    }
    /// The commit that revision `rev` records for the repository nested at `path` (a git
    /// submodule; project-relative, `../` allowed); `None` when `path` is none there.
    fn nested_commit(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let _ = (rev, path);
        Ok(None)
    }
    /// Every file that commits `from` and `to` hold differently, in the whole repository,
    /// whatever its configuration leaves out; a renamed file is one gone and one new.
    fn apart(&self, from: &str, to: &str) -> Result<Vec<Apart>> {
        let _ = (from, to);
        crate::bail!(NotAllowed, "{} cannot compare two commits", self.name())
    }
    /// Whether any tracked file of the repository differs from the last commit, also outside the
    /// project's folder and in a submodule that git is told to ignore; not counting those of the
    /// project in `but` where it is in the same repository: they are its own change.
    fn changed_outside(&self, but: &std::path::Path) -> Result<bool> {
        let _ = but;
        crate::bail!(
            NotAllowed,
            "{} cannot look at the whole repository",
            self.name()
        )
    }
    /// Whether the commits after `from` up to `to` stand in one line on it, none of them a
    /// merge, and each changed at least one file and only files as `allowed` takes. What
    /// differs in the end ([`Vcs::apart`]) is the caller's to look at first: most runs are of a
    /// commit far back. `false` where it cannot be told.
    fn only_adds(&self, from: &str, to: &str, allowed: &dyn Fn(&Apart) -> bool) -> Result<bool> {
        let _ = (from, to, allowed);
        Ok(false)
    }
    /// Whether `commit` is `of` or one of the commits it was made on, however far back;
    /// `false` where it cannot be told.
    fn in_history(&self, commit: &str, of: &str) -> Result<bool> {
        let _ = (commit, of);
        Ok(false)
    }
    /// Of the commits that `to` has and `from` does not, those that stood beside `from` and are as
    /// old or older: the last one of each branch; and, where `to` was not made on `from`, those
    /// where the two went apart. None on one line of history from `from` on.
    fn joined_since(&self, from: &str, to: &str) -> Result<Vec<String>> {
        let _ = (from, to);
        crate::bail!(NotAllowed, "{} cannot compare two commits", self.name())
    }
    /// The commits, newest first, that changed files under `paths` (files or directories;
    /// empty for the whole project), each with every file it changed, also outside
    /// `paths`. A merge comes with its files against each version it joined
    /// ([`CommitChanges::other_sides`]): what differs from only some of them shows in the
    /// commits that made it. No commits yet gives nothing. Commits are produced as they are read, so a caller that
    /// stops early does not pay for the rest of the history.
    fn history<'a>(&'a self, paths: &[String]) -> Result<CommitStream<'a>> {
        Ok(self.history_from(paths, None, None)?.0)
    }
    /// [`Vcs::history`] from a position an earlier reading reached (else from the last
    /// commit), and where this reading starts: a later one continues from it. With `after`,
    /// a commit's id, only what is not in that commit's own history.
    fn history_from<'a>(
        &'a self,
        paths: &[String],
        from: Option<&Position>,
        after: Option<&str>,
    ) -> Result<(CommitStream<'a>, String)>;
    /// The commits, newest first and merges left out, that changed how often `text` stands
    /// somewhere as a value (between quotes or tags), each with the files in which it did.
    /// Every line of the history is searched, for at most `within`: what runs for it is
    /// stopped then, and when the answer is dropped. An error that says why where it cannot be
    /// searched.
    fn wrote(&self, text: &str, within: std::time::Duration) -> Result<Search>;
    /// The commits, newest first, that changed one of the files `paths` (empty for the whole
    /// project), each with what it changed among them alone: for following something kept
    /// in those files. Every line of the history is read, also a side whose version a
    /// merge did not keep. A merge that differs from any version it joined comes with its
    /// files against each ([`CommitChanges::other_sides`]), none for one it is the same as.
    /// A commit comes after at least one that was made on it. The stream holds what it
    /// needs, so that a caller may keep it beside the version control it came from.
    fn touching(
        &self,
        paths: &[String],
        from: Option<&Position>,
        after: Option<&str>,
    ) -> Result<(CommitStream<'static>, String)>;
    /// The history of commit `start`: every commit, newest first, also those that changed
    /// nothing in the project, as [`Vcs::touching`] gives them. With
    /// Changes outside the project's folder are given too, each with a path that starts with
    /// `../`. With
    /// [`CommitChanges::parents`] each line of it can be followed; of a merge that is the same
    /// as some of those it joined, which these are is not told.
    fn every(&self, start: &str) -> Result<CommitStream<'static>>;
    /// The version the project was at `when`: the last commit made by then on the line the
    /// last commit is on, side branches joined later left out. Fails with `InvalidInput`
    /// for a time to come and one that a history cut off (a shallow clone) does not reach,
    /// and with `NotFound` for one before the history begins.
    fn version_at(&self, when: &When) -> Result<Commit>;
    /// The commit `rev` names and those it was made on, the line it was merged into first, as
    /// the commit itself says: also those that a history cut off lacks. More than one: a merge.
    fn made_on(&self, rev: &str) -> Result<(String, Vec<String>)>;
    /// The commits that a merge joins which waits for its commit in the work tree, the last
    /// commit first; `None` without one ([`merging`]).
    fn joining(&self) -> Result<Option<Vec<String>>>;
    /// For each of `paths` that a merge under way joins (also one of a rebase, a cherry-pick or a
    /// stash, until its result is added): what each branch has there. Not one
    /// that went in without a conflict and that a branch does not have by this name.
    fn joined_files(&self, paths: &[String]) -> Result<Vec<(String, Vec<String>)>>;
    /// The commits that the histories of `a` and `b` have in common, but for those in the
    /// history of another such: where the two went apart, more than one after merges both ways,
    /// none for histories that never met. `None` where it cannot be told: a history cut off (a
    /// shallow clone), or a commit that is not there.
    fn common(&self, a: &str, b: &str) -> Result<Option<Vec<String>>>;
    /// Which history a directory sees: the same for every directory of one work tree, so
    /// that two projects can tell whether they share their commits, their last commit
    /// included (another worktree of the repository has its own); `None` when it cannot be
    /// told.
    fn repository(&self) -> Option<std::path::PathBuf>;
    /// Where the folder `dir` is in this work tree, whether or not it is there now: the top, and
    /// the path from there with `/`, no link below the top followed. `None` outside of it.
    fn place(&self, _dir: &std::path::Path) -> Option<(std::path::PathBuf, String)> {
        None
    }
    /// Where the folder `place` of the work tree ([`Vcs::place`]) is at `rev`: the links that the
    /// revision holds followed, as its checkout would. `None` when it holds none, and for a link
    /// out of the work tree.
    fn place_at(&self, _rev: &str, place: &str) -> Result<Option<String>> {
        Ok(Some(place.to_string()))
    }
    /// Whether the file `path`, from the top of the work tree, is ignored and not held.
    fn ignores(&self, _path: &str) -> Result<bool> {
        Ok(false)
    }
    /// The top of the work tree, when this is the history of a folder that is not looked at
    /// itself ([`crate::model::Model::held_in`]).
    fn held_in(&self) -> Option<&std::path::Path> {
        None
    }
    /// Whether the history was cut off (a shallow clone), so that what it lacks proves
    /// nothing.
    fn cut_off(&self) -> Result<bool> {
        Ok(false)
    }
    /// Where a history that was cut off begins, `None` for a whole one: another answer once
    /// more of it was fetched.
    fn begins(&self) -> Result<Option<String>> {
        Ok(None)
    }
    /// Every version of the files called one of `names`, in any directory of the repository,
    /// that a commit deleted or moved away: the commit that made each, and its text. For what
    /// a file was before its directory was renamed.
    fn moved_away(&self, _names: &[&str]) -> Result<Vec<(String, String)>> {
        Ok(Vec::new())
    }
    /// The tags and branches, newest first, those of remotes too; none where the backend has
    /// no such names.
    fn refs(&self) -> Result<Vec<Ref>> {
        Ok(Vec::new())
    }
    /// The files of the whole repository, by their path from its top, that hold one of `texts`
    /// (each a plain text of one line, upper or lower case) at revision `rev`.
    fn files_holding(&self, rev: &str, texts: &[&str]) -> Result<Vec<String>> {
        let _ = (rev, texts);
        crate::bail!(NotAllowed, "{} cannot search a version", self.name())
    }
    /// The files of the whole repository at any of `commits`, each content once: a path from the
    /// top that has it, and its handle for [`Vcs::read_content`].
    fn contents_of(&self, commits: &[&str]) -> Result<Vec<(String, String)>> {
        let _ = commits;
        crate::bail!(NotAllowed, "{} cannot list its versions", self.name())
    }
    /// [`Vcs::read_at`] of a file by its path from the top of the repository.
    fn read_from_top(&self, rev: &str, path: &str) -> Result<Option<String>> {
        let _ = (rev, path);
        crate::bail!(NotAllowed, "{} cannot read a version", self.name())
    }
    /// What `name`, written in a model as the version of this project, names in its history.
    fn named(&self, name: &str) -> Result<Named>;

    /// The tracked files among those of [`Vcs::changed`], without their lines.
    fn differing(&self, base: &str, head: Option<&str>, reads: &Reads) -> Result<Vec<FileChange>>;

    /// The repositories nested at revision `rev` (git submodules), by path, with the commit
    /// recorded for each.
    fn nested(&self, rev: &str) -> Result<Vec<(String, String)>>;

    /// The files and directories that change when [`Vcs::named`] may give another answer for
    /// `name`: a tag set, moved or fetched, a commit fetched.
    fn naming_paths(&self, name: &str) -> Vec<std::path::PathBuf>;

    /// The files and directories whose change means the history or the last commit
    /// changed (for git: HEAD, the index, the refs), for a long-running front end to watch
    /// ([`Watched`]). Nothing outside this module knows what they are.
    fn watch_paths(&self) -> WatchPaths {
        WatchPaths::default()
    }
}

/// What [`Vcs::watch_paths`] gives; empty when it cannot be told.
#[derive(Debug, Clone, Default)]
pub struct WatchPaths {
    pub files: Vec<std::path::PathBuf>,
    /// Folders that count with every folder below them.
    pub trees: Vec<std::path::PathBuf>,
}

/// A time in words every backend reads the same ([`When::read`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct When(String);

impl When {
    /// `text` as a time: `2026-12-19` (its beginning), with a time (`2026-12-19 14:00`, and
    /// a zone, else the local one), `today`, `yesterday` (their beginning), or `3 days ago`,
    /// in minutes to years. `None` for anything else: a version, or a slip.
    pub fn read(text: &str) -> Option<When> {
        let t = text.trim().to_lowercase();
        let day = |d: &str| {
            let parts: Vec<&str> = d.split('-').collect();
            let [y, m, d] = parts.as_slice() else {
                return false;
            };
            let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
            if !(digits(y, 4) && digits(m, 2) && digits(d, 2)) {
                return false;
            }
            let (y, m, d): (u32, u32, u32) = (
                y.parse().unwrap_or(0),
                m.parse().unwrap_or(0),
                d.parse().unwrap_or(0),
            );
            let days = match m {
                2 if y % 4 == 0 && (y % 100 != 0 || y % 400 == 0) => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                1..=12 => 31,
                _ => 0,
            };
            (1970..2100).contains(&y) && (1..=days).contains(&d)
        };
        // `HH:MM[:SS]`, or a zone's `HH:MM`, `HHMM`.
        let clock = |c: &str, most: usize| {
            let parts: Vec<&str> = c.split(':').collect();
            (2..=most).contains(&parts.len())
                && parts
                    .iter()
                    .zip([24, 60, 60])
                    .all(|(p, below)| p.len() == 2 && p.parse::<u32>().is_ok_and(|n| n < below))
        };
        if day(&t) {
            return Some(When(format!("{t} 00:00:00")));
        }
        if let Some((d, rest)) = t.split_once(['t', ' ']).filter(|(d, _)| day(d)) {
            let rest = rest.trim();
            let (time, zone) = match rest.find(['z', '+', '-']) {
                Some(i) => rest.split_at(i),
                None => (rest, ""),
            };
            let zone_ok = match zone.get(1..) {
                None => true,
                Some(z) if zone.starts_with('z') => z.is_empty(),
                Some(z) if z.len() == 4 && z.is_ascii() => {
                    clock(&format!("{}:{}", &z[..2], &z[2..]), 2)
                }
                Some(z) => clock(z, 2),
            };
            let time = time.trim_end();
            return (clock(time, 3) && zone_ok).then(|| {
                let seconds = if time.len() == 5 { ":00" } else { "" };
                let zone = if zone == "z" { "+00:00" } else { zone };
                When(format!("{d}T{time}{seconds}{zone}"))
            });
        }
        match t.as_str() {
            "today" => return Some(When("today 00:00:00".into())),
            "yesterday" => return Some(When("yesterday 00:00:00".into())),
            _ => {}
        }
        let words: Vec<&str> = t.split_whitespace().collect();
        let [n, unit, "ago"] = words.as_slice() else {
            return None;
        };
        let n = match *n {
            "a" | "an" => 1,
            n => n.parse::<u32>().ok()?,
        };
        let unit = unit.strip_suffix('s').unwrap_or(unit);
        ["minute", "hour", "day", "week", "month", "year"]
            .contains(&unit)
            .then(|| When(format!("{n} {unit}s ago")))
    }

    /// The time a commit was made (ISO 8601), to find another repository's at that time.
    pub fn of(commit: &Commit) -> When {
        When(commit.committed.clone())
    }

    /// Whether it is past whatever the clock says: so long ago, or in 1970.
    pub(crate) fn is_past(&self) -> bool {
        self.0.ends_with(" ago") || self.0.starts_with("1970-")
    }

    /// The words, as git reads them.
    pub(crate) fn words(&self) -> &str {
        &self.0
    }
}

/// How far a reading of the history got: where it started (the backend's own words, read
/// by nothing else) and how many of its commits were read. Reading on from it lists the
/// commits after those, the same ones even when commits were made meanwhile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Position {
    pub start: String,
    pub read: usize,
}

/// Commits as a backend reads them, newest first.
pub type CommitStream<'a> = Box<dyn Iterator<Item = Result<CommitChanges>> + 'a>;

/// The model's VCS for the project at `root`. Fails with `NotAllowed` when the model has no
/// `vcs:` setting or the project is not in such a repository.
pub fn open(model: &Model, root: &Path) -> Result<Box<dyn Vcs>> {
    match model.vcs {
        None => bail!(
            NotAllowed,
            "the model has no version control set; add `vcs: git` to {} to use history",
            model.model_path.display()
        ),
        Some(VcsKind::Git) => Ok(Box::new(Git::open(root)?)),
    }
}

/// When each of `paths` last changed (`None`: it does not exist): compared with an earlier
/// reading, a difference means the history changed.
pub fn watch_state(
    paths: &[std::path::PathBuf],
) -> Vec<(std::path::PathBuf, Option<std::time::SystemTime>)> {
    paths
        .iter()
        .map(|p| (p.clone(), crate::store::modified(p)))
        .collect()
}

/// The VCS of an external project: its model's, else (no `vcs:` there) that of the project
/// that opened it, `own`; `None` in that case when the external project is not in such a
/// repository (it has no history). Fails as [`open`] does otherwise.
pub fn open_external(own: &Model, model: &Model) -> Result<Option<Box<dyn Vcs>>> {
    open_in(own.vcs, model)
}

/// What a name written as a project's version names in its history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    /// A tag, or a commit by its id: the commit's full id.
    Commit(String),
    /// Something that names another commit tomorrow, such as a branch.
    Moves,
    /// A tag of something else, such as a file.
    NoCommit,
    /// Nothing there; `shallow`: the copy holds only a part of the history.
    Missing { shallow: bool },
}

/// The VCS of the project of `model`, seen from a project that uses `own`: as
/// [`open_external`].
pub fn open_in(own: Option<VcsKind>, model: &Model) -> Result<Option<Box<dyn Vcs>>> {
    if let Some(top) = &model.held_in {
        // Never what stands at its place now, a repository of its own, say.
        return match place_in(top, &model.root) {
            Some(place) => open_held(top, &place),
            None => Ok(None),
        };
    }
    match (model.vcs, own) {
        (None, Some(VcsKind::Git)) => {
            Ok(Git::find(&model.root)?.map(|g| Box::new(g) as Box<dyn Vcs>))
        }
        _ => open(model, &model.root).map(Some),
    }
}

/// [`Vcs::place`] of `dir`, where the top of the work tree is `top`.
fn place_in(top: &Path, dir: &Path) -> Option<String> {
    let top = crate::store::canonical(top).ok()?;
    // The outermost: where a link further down leads to is not asked.
    let at = (dir.ancestors())
        .filter(|d| crate::store::canonical(d).is_ok_and(|d| d == top))
        .last()?;
    let names: Option<Vec<&str>> = (dir.strip_prefix(at).ok()?.components())
        .map(|c| match c {
            std::path::Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    // Git is asked line by line.
    Some(names?.join("/")).filter(|p| !p.contains('\n'))
}

/// The history of the folder `place` ([`Vcs::place`]) of the work tree with the top `top`, also
/// when the folder is not there, or another is.
pub(crate) fn open_held(top: &Path, place: &str) -> Result<Option<Box<dyn Vcs>>> {
    Ok(Git::held(top, place)?.map(|g| Box::new(g) as Box<dyn Vcs>))
}

/// As [`open_in`], `None` also where the model sets a version control whose repository the
/// project is not in; an error is one of the version control itself (it cannot be run).
pub fn open_if_there(own: Option<VcsKind>, model: &Model) -> Result<Option<Box<dyn Vcs>>> {
    if model.held_in.is_some() {
        return open_in(own, model);
    }
    match model.vcs.or(own) {
        None => Ok(None),
        Some(VcsKind::Git) => Ok(Git::find(&model.root)?.map(|g| Box::new(g) as Box<dyn Vcs>)),
    }
}

/// The git work tree `dir` is in, if any, for reading a project of another model at a
/// revision (ADR 0048); `None` without git or outside a work tree.
pub fn git_at(dir: &Path) -> Option<Box<dyn Vcs>> {
    detect(dir)?;
    Git::open(dir).ok().map(|g| Box::new(g) as Box<dyn Vcs>)
}

/// The VCS whose repository holds `root`, by its metadata directory, without running any
/// program. Used by `tyr init` to fill in `vcs:`.
pub fn detect(root: &Path) -> Option<VcsKind> {
    let root = std::path::absolute(root).ok()?;
    root.ancestors()
        .any(|d| crate::store::exists(&d.join(".git")))
        .then_some(VcsKind::Git)
}

/// The nearest folder at or above `root` that is a repository's, by its metadata directory,
/// without running any program: the ignore files down from there count.
pub(crate) fn top(root: &Path) -> Option<std::path::PathBuf> {
    (root.ancestors())
        .find(|d| crate::store::exists(&d.join(".git")))
        .map(Path::to_path_buf)
}

/// Whether the work tree of the project of `model` is in a merge that is not committed yet,
/// and not in a rebase or cherry-pick, where the names of the two sides mean others. False
/// without version control. Runs no program: `check` asks it.
pub fn merging(model: &Model) -> bool {
    match model.vcs {
        Some(VcsKind::Git) => git::merging(&model.root),
        None => false,
    }
}

/// [`Vcs::made_on`] of the last commit of the project of `model`, in one question to version
/// control: `check` asks it each time. `None` without version control, a repository or a commit.
pub fn last_made_on(model: &Model) -> Option<(String, Vec<String>)> {
    match model.vcs? {
        VcsKind::Git => git::last_made_on(&model.root),
    }
}

/// The answer of [`Vcs::wrote`], while it is searched for.
pub struct Search {
    pub commits: CommitStream<'static>,
    stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl Search {
    /// Whether time ended the search before it was through.
    pub fn stopped(&self) -> bool {
        self.stopped.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// git's environment variables that point it at another repository, work tree, index,
/// object store or configuration: those `git rev-parse --local-env-vars` names, and
/// `GIT_NAMESPACE` and `GIT_CEILING_DIRECTORIES`. tyr's own git calls keep them: a user
/// or a hook (a pre-commit's `GIT_INDEX_FILE`) sets them on purpose, and tyr only reads.
pub const REPOSITORY_ENV: &[&str] = &[
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CEILING_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_NAMESPACE",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

/// A command for `program` without [`REPOSITORY_ENV`], for tests: they run git (directly,
/// or through the `tyr` program) in copies, which must never reach a repository that
/// `GIT_DIR` names when the shell, a hook or a `git --git-dir … rebase --exec` exports it.
pub fn command_outside_repository(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(program);
    for name in REPOSITORY_ENV {
        c.env_remove(name);
    }
    c
}

#[cfg(test)]
thread_local! {
    /// The git runs on this thread, for tests to count.
    static RUNS: std::cell::RefCell<Vec<Run>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Where git ran, and its arguments after git's own.
#[cfg(test)]
pub(crate) type Run = (std::path::PathBuf, Vec<String>);

#[cfg(test)]
fn record(root: &Path, args: &[&str]) {
    let args = args.iter().map(|a| a.to_string()).collect();
    RUNS.with(|r| r.borrow_mut().push((root.to_path_buf(), args)));
}

/// The git runs on this thread since the last call.
#[cfg(test)]
pub(crate) fn take_runs() -> Vec<Vec<String>> {
    take_runs_in().into_iter().map(|(_, args)| args).collect()
}

/// [`take_runs`], each with the folder it ran in.
#[cfg(test)]
pub(crate) fn take_runs_in() -> Vec<Run> {
    RUNS.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

/// Repositories for tests, made without the user's configuration or git's environment.
#[cfg(test)]
pub(crate) mod testing {
    use std::io::Write;
    use std::path::Path;
    use std::process::{Command, Stdio};

    fn command(dir: &Path, args: &[&str]) -> Command {
        let mut c = super::command_outside_repository("git");
        c.args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"));
        c
    }

    /// Run git in `dir`; its standard output.
    pub fn git(dir: &Path, args: &[&str]) -> String {
        let out = command(dir, args).output().expect("git runs");
        assert!(out.status.success(), "git {args:?}: {out:?}");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Run git in `dir` with `input` on its standard input.
    pub fn git_input(dir: &Path, args: &[&str], input: &str) {
        let mut child = command(dir, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("git runs");
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        assert!(child.wait().unwrap().success(), "git {args:?}");
    }

    /// The `file://` address of the folder `dir`, as git takes it on every system:
    /// `file:///C:/…` for a Windows path, also for one that `canonicalize` gave (`\\?\C:\…`),
    /// which git finds nothing at.
    pub fn file_url(dir: &Path) -> String {
        let path = crate::store::shown_dir(dir);
        // Elsewhere a backslash is a character of a name.
        match cfg!(windows) {
            true => format!("file:///{}", path.replace('\\', "/")),
            false => format!("file://{path}"),
        }
    }

    /// Whether git can be run; tests that need it are skipped without it.
    pub fn has_git() -> bool {
        let ok = super::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_ok();
        if !ok {
            eprintln!("git is not installed: skipped");
        }
        ok
    }

    /// Make `commits` on `main` after its last commit (else the first ones) in one
    /// `git fast-import`, each a summary and the files it writes, then check the last one
    /// out: one process however many commits, fast on every platform.
    pub fn commit_all(dir: &Path, commits: &[(String, Vec<(String, String)>)]) {
        let head = command(dir, &["rev-parse", "--verify", "-q", "main"])
            .output()
            .unwrap();
        let head = String::from_utf8_lossy(&head.stdout).trim().to_string();
        let mut s = String::new();
        let time = 1_700_000_000
            + 60 * git(dir, &["rev-list", "--all", "--count"])
                .trim()
                .parse::<usize>()
                .unwrap_or(0);
        for (n, (summary, files)) in commits.iter().enumerate() {
            let when = time + 60 * n;
            s += &format!(
                "commit refs/heads/main\ncommitter t <t@example.com> {when} +0000\ndata {}\n{summary}\n",
                summary.len() + 1
            );
            if n == 0 && !head.is_empty() {
                s += &format!("from {head}\n");
            }
            for (path, text) in files {
                s += &format!("M 100644 inline {path}\ndata {}\n{text}\n", text.len());
            }
        }
        git_input(dir, &["fast-import", "--quiet"], &s);
        git(dir, &["reset", "-q", "--hard", "main"]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="ea7ea1cf-c931-4c12-b4b6-9239f54a7a0a" type="unittest">
    /// A time is a day (its beginning), a day with a time and a zone, `today`, `yesterday`
    /// or so long ago; a day that is none, a version and words git would guess at are not.
    /// <tyr-link type="verifies" target="ec4b6f98-45ac-4ebc-a26c-18cca9b8c6c5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn times_are_read_strictly() {
        for (text, words) in [
            ("2026-12-19", "2026-12-19 00:00:00"),
            (" 2028-02-29 ", "2028-02-29 00:00:00"),
            ("2026-12-19 14:05", "2026-12-19T14:05:00"),
            ("2026-12-19T14:05:09Z", "2026-12-19T14:05:09+00:00"),
            ("2026-12-19 14:05 +0100", "2026-12-19T14:05:00+0100"),
            ("Yesterday", "yesterday 00:00:00"),
            ("1 week ago", "1 weeks ago"),
            ("a month ago", "1 months ago"),
        ] {
            assert_eq!(When::read(text).unwrap().words(), words, "{text}");
        }
        for text in [
            "",
            "2026-02-29",
            "2026-13-01",
            "2150-01-01",
            "2026-12",
            "12/19/2026",
            "main",
            "v1.2.0",
            "last week",
            "2 moons ago",
            "2026-12-19 25:00",
            "2026-12-19 14",
            "2026-12-19 14:05 +1",
            "2026-12-19 14:05 zulu",
            "2026-12-19 14:05 +éé",
        ] {
            assert_eq!(When::read(text), None, "{text}");
        }
    }

    /// <tyr-item id="e9baac7c-0bde-4ac7-aa37-8cf8029b61cc" type="unittest">
    /// The test helper leaves out every variable git itself names as pointing at a
    /// repository, so that a newer git's addition is noticed.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tests_run_git_outside_any_repository() {
        let c = command_outside_repository("git");
        let removed: Vec<_> = c.get_envs().filter(|(_, v)| v.is_none()).collect();
        assert_eq!(removed.len(), REPOSITORY_ENV.len());
        let Ok(out) = command_outside_repository("git")
            .args(["rev-parse", "--local-env-vars"])
            .output()
        else {
            eprintln!("git is not installed: skipped");
            return;
        };
        assert!(
            out.status.success(),
            "git rev-parse --local-env-vars failed"
        );
        for name in String::from_utf8_lossy(&out.stdout).lines() {
            assert!(REPOSITORY_ENV.contains(&name), "{name} is not cleared");
        }
    }

    /// <tyr-item id="2fc72ad7-0105-46ee-9483-b09541bf777f" type="unittest">
    /// A hunk touches an item when its new lines overlap the item's lines, or when lines
    /// removed inside the item leave a gap there.
    /// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hunk_overlap() {
        let h = |new_start, new_len| Hunk {
            old_start: 1,
            old_len: 1,
            new_start,
            new_len,
        };
        assert!(h(5, 1).touches(5, 9));
        assert!(h(9, 3).touches(5, 9));
        assert!(h(3, 3).touches(5, 9));
        assert!(!h(10, 2).touches(5, 9));
        assert!(!h(2, 3).touches(5, 9));
        // Removed after line 6: inside an item on lines 5..=9; after its last line: not.
        assert!(h(6, 0).touches(5, 9));
        assert!(!h(9, 0).touches(5, 9));
        assert!(!h(4, 0).touches(5, 9));
    }

    /// <tyr-item id="53b10069-7bc3-478c-b7b3-2a870d1fa2ce" type="unittest">
    /// `vcs:` accepts git and none; a repository is detected by its metadata directory.
    /// <tyr-link type="verifies" target="b3159d90-1ad6-4bfe-b206-039018dfd8c8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn vcs_names_and_detection() {
        assert_eq!(VcsKind::parse("git"), Ok(Some(VcsKind::Git)));
        assert_eq!(VcsKind::parse("none"), Ok(None));
        assert!(VcsKind::parse("svn").unwrap_err().contains("git, none"));
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("a/b");
        std::fs::create_dir_all(&sub).unwrap();
        assert_eq!(detect(&sub), None);
        std::fs::create_dir(d.path().join(".git")).unwrap();
        assert_eq!(detect(&sub), Some(VcsKind::Git));
    }
}
