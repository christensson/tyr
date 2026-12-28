//! Git, by running the `git` program (`git.exe` on Windows, found on `PATH`), from the
//! project root. Paths are given and read relative to that directory (`--relative`, `./`),
//! so a project inside a larger repository works, on every platform, without converting
//! repository paths. Output is read as UTF-8, lossily, and CRLF line ends are accepted.
//!
//! File contents come from one `git cat-file --batch` process, started on first use and
//! kept for the life of the [`Git`] value, rather than one `git show` per file. History is
//! read from a single `git log --raw` as it runs, and the process is stopped when the
//! caller has enough. Content handles are blob ids.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};

use super::{
    Commit, CommitChanges, CommitStream, FileChange, FileStatus, Hunk, Named, Position, Ref,
    RefKind, Revision, Vcs, When,
};
use crate::{Result, bail, err};

pub struct Git {
    root: PathBuf,
    cat: RefCell<Option<CatFile>>,
}

/// A running `git cat-file --batch`.
struct CatFile {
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
    child: Child,
    /// The record read after the last commit given, with how many commits it joined.
    ahead: Option<(usize, CommitChanges)>,
    out: BufReader<ChildStdout>,
    done: bool,
    /// Give a merge that is the same as one of those it joined with its files against the
    /// others, not without any.
    every_side: bool,
}

impl LogStream {
    /// The next record: a commit, or a merge against one of the commits it joined, and how
    /// many it has before it.
    fn record(&mut self) -> Option<Result<(usize, CommitChanges)>> {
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
                        && let Some(c) = parse_raw_record(rec)
                    {
                        return Some(Ok((parents.split_whitespace().count(), c)));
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
        let (parents, mut commit) = match self.record()? {
            Ok(r) => r,
            Err(e) => return Some(Err(e)),
        };
        if parents < 2 {
            return Some(Ok(commit));
        }
        loop {
            match self.record() {
                Some(Ok((_, c))) if c.commit.id == commit.commit.id => {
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
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Whether a merge in the work tree that `root` is in waits for its commit: `MERGE_HEAD`
/// stands in its git directory, which a `.git` file names in a further worktree or a
/// submodule. A rebase that merges (`--rebase-merges`) has the file too, so one under way
/// counts as no merge.
pub(super) fn merging(root: &Path) -> bool {
    let Ok(root) = std::path::absolute(root) else {
        return false;
    };
    let Some(top) = (root.ancestors()).find(|d| crate::store::exists(&d.join(".git"))) else {
        return false;
    };
    let git = top.join(".git");
    let dir = match crate::store::is_file(&git) {
        true => {
            // `gitdir: PATH`, relative to where the file is.
            let text = crate::store::read_string(&git).unwrap_or_default();
            match text.trim_end().strip_prefix("gitdir: ") {
                Some(path) => top.join(path),
                None => return false,
            }
        }
        false => git,
    };
    let has = |name: &str| crate::store::exists(&dir.join(name));
    has("MERGE_HEAD")
        && ["rebase-merge", "rebase-apply", "CHERRY_PICK_HEAD"]
            .iter()
            .all(|name| !has(name))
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
            cat: RefCell::new(None),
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
        options: &[&str],
        every_side: bool,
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
            "--relative",
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--format=%x1e%P%x1f%H%x1f%an%x1f%aI%x1f%cI%x1f%s",
        ]);
        args.extend(options);
        args.push("--");
        let paths: Vec<String> = paths.iter().map(|p| format!("./{p}")).collect();
        if paths.is_empty() {
            args.push(".");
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
        let stream = LogStream {
            child,
            ahead: None,
            out: BufReader::new(out),
            done: false,
            every_side,
        };
        Ok((Box::new(stream), start))
    }

    /// git in the project. A repository without a `.git` folder or file is not used
    /// (`safe.bareRepository`, git 2.38 and later): unlike a `.git` folder it can be among
    /// the files of a clone, and its settings (`core.fsmonitor`, a filter, hooks) name
    /// programs that git would start.
    fn command(&self, args: &[&str]) -> Command {
        #[cfg(test)]
        super::record(args);
        let mut c = Command::new("git");
        c.arg("-C")
            .arg(&self.root)
            .args([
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
            .args(args)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .env("LC_ALL", "C");
        c
    }

    fn run_raw(&self, args: &[&str]) -> Result<Output> {
        self.command(args).output().map_err(|e| {
            err!(
                NotFound,
                "cannot run git ({e}); install it or put it on PATH, or set `vcs: none` in the model"
            )
        })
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

    fn check_rev(&self, rev: &str) -> Result<()> {
        if rev.starts_with('-') {
            bail!(InvalidInput, "invalid revision '{rev}'");
        }
        let out = self.run_raw(&[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{rev}^{{commit}}"),
        ])?;
        if !out.status.success() {
            bail!(NotFound, "unknown revision '{rev}'");
        }
        Ok(())
    }

    /// The newest commit, from the last one, that changed how often `-S` argument `search`
    /// (a regular expression with `regex`) occurs in file `path`; `None` when there is
    /// none, no commit yet, or the history ends before it (a shallow clone).
    fn pickaxe(&self, path: &str, search: &str, regex: bool) -> Result<Option<String>> {
        let file = format!("./{path}");
        let mut args = vec![
            "log",
            "HEAD",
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
            "HEAD",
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

    fn watch_paths(&self) -> Vec<PathBuf> {
        match self.run(&["rev-parse", "--absolute-git-dir"]) {
            Ok(dir) => {
                let dir = PathBuf::from(dir.trim());
                vec![
                    dir.join("HEAD"),
                    dir.join("index"),
                    dir.join("refs/heads"),
                    dir.join("packed-refs"),
                    // Written on every commit, checkout or reset, also of a branch in a
                    // directory of refs/heads (feature/x), whose time refs/heads keeps.
                    dir.join("logs/HEAD"),
                ]
            }
            Err(_) => Vec::new(),
        }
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

    fn differing(&self, base: &str, head: Option<&str>) -> Result<Vec<FileChange>> {
        let mut args = vec![
            "diff",
            "--relative",
            "--raw",
            "--no-abbrev",
            "--no-color",
            "--no-renames",
            "--no-ext-diff",
            "--ignore-submodules=none",
        ];
        args.push(base);
        args.extend(head);
        args.push("--");
        let mut out: Vec<FileChange> = (self.run(&args)?.lines())
            .filter_map(parse_raw_line)
            .collect();
        if head.is_none() {
            // `H` is a file git compares; `S` (skip-worktree) and a small letter
            // (assume-unchanged) one it takes for unchanged.
            for f in self.run(&["ls-files", "-v", "-z"])?.split('\0') {
                let Some((flag, path)) = f.split_once(' ') else {
                    continue;
                };
                if flag.starts_with(|c: char| c == 'S' || c.is_ascii_lowercase()) {
                    out.push(FileChange {
                        path: path.to_string(),
                        status: FileStatus::Modified,
                        hunks: Vec::new(),
                        old: None,
                        new: None,
                    });
                }
            }
        }
        Ok(out)
    }

    fn nested(&self, rev: &str) -> Result<Vec<(String, String)>> {
        self.check_rev(rev)?;
        let all = self.run(&["ls-tree", "-r", "-z", rev, "--", "."])?;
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

    fn revision(&self) -> Result<Revision> {
        let commit = self.start(None)?;
        // `.` is the project's root (`-C`): another project's changes in the repository
        // do not count. A file not added yet counts: the scan reads it.
        let status = self.run(&[
            "status",
            "--porcelain",
            "--untracked-files=normal",
            "--",
            ".",
        ])?;
        Ok(Revision {
            commit,
            dirty: !status.trim().is_empty(),
        })
    }

    fn last_commit(&self) -> Result<Option<String>> {
        self.start(None)
    }

    fn describe(&self) -> Result<Option<String>> {
        if self.start(None)?.is_none() {
            return Ok(None);
        }
        let name = self.run(&["describe", "--tags", "--always", "--abbrev=8"])?;
        Ok(Some(name.trim().to_string()).filter(|n| !n.is_empty()))
    }

    fn changed(&self, base: &str, head: Option<&str>) -> Result<Vec<FileChange>> {
        self.check_rev(base)?;
        let mut args = vec![
            "diff",
            "--relative",
            "-U0",
            "--no-color",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base,
        ];
        if let Some(h) = head {
            self.check_rev(h)?;
            args.push(h);
        }
        args.push("--");
        let mut changes = parse_diff(&self.run(&args)?);
        if head.is_none() {
            // Files git does not track yet are new in the working tree.
            let out = self.run(&["ls-files", "--others", "--exclude-standard", "-z"])?;
            for p in out.split('\0').filter(|p| !p.is_empty()) {
                changes.push(FileChange {
                    path: p.to_string(),
                    status: FileStatus::Added,
                    hunks: Vec::new(),
                    old: None,
                    new: None,
                });
            }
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
        self.cat(&format!("{rev}:./{path}"))
    }

    fn read_at_with_handle(
        &self,
        rev: &str,
        path: &str,
    ) -> Result<Option<(Option<String>, String)>> {
        if rev.starts_with('-') {
            bail!(InvalidInput, "invalid revision '{rev}'");
        }
        let blob = self.cat_with_id(&format!("{rev}:./{path}"))?;
        Ok(blob.map(|(id, text)| (Some(id), text)))
    }

    fn show(&self, rev: &str) -> Result<CommitChanges> {
        self.check_rev(rev)?;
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
            rev,
            "--",
        ])?;
        match parse_raw_log(&out).into_iter().next() {
            Some(c) => Ok(c),
            None => bail!(NotFound, "unknown revision '{rev}'"),
        }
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
        self.check_rev(rev)?;
        let files = self.run(&["ls-tree", "-r", "--name-only", "-z", rev, "--", "."])?;
        Ok(Some(
            (files.split('\0'))
                .filter(|f| !f.is_empty())
                .map(str::to_string)
                .collect(),
        ))
    }

    fn only_adds(&self, from: &str, to: &str, allowed: &dyn Fn(&Path) -> bool) -> Result<bool> {
        self.check_rev(from)?;
        self.check_rev(to)?;
        let top = self.run(&["rev-parse", "--show-toplevel"])?;
        let top = Path::new(top.trim_end_matches(['\r', '\n']));
        // `:100644 100644 <old> <new> M\tpath`: a plain file added or written.
        let takes = |line: &str| {
            let plain = |mode: Option<&str>| matches!(mode, Some("100644" | "100755"));
            let Some(c) = parse_raw_line(line) else {
                return false;
            };
            plain(line.split(' ').nth(1))
                && c.status != FileStatus::Deleted
                && allowed(&top.join(&c.path))
        };
        // The whole repository, whatever the configuration leaves out.
        const ALL: [&str; 5] = [
            "--raw",
            "--no-abbrev",
            "--no-renames",
            "--ignore-submodules=none",
            "--no-ext-diff",
        ];
        const HERE: [&str; 2] = ["-c", "diff.relative=false"];
        // First the two versions, in one step: most runs are of a commit far back.
        let mut args = HERE.to_vec();
        args.extend(["diff-tree", "-r"]);
        args.extend(ALL);
        args.extend([from, to]);
        let changed = self.run(&args)?;
        if changed.is_empty() || !changed.lines().all(takes) {
            return Ok(false);
        }
        let range = format!("{from}..{to}");
        let mut args = HERE.to_vec();
        args.extend(["log", "--topo-order", "--format=%x1e%H %P"]);
        args.extend(ALL);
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
        self.check_rev(rev)?;
        let prefix = self.run(&["rev-parse", "--show-prefix"])?;
        let files = self.run(&["ls-tree", "-r", "--name-only", "-z", rev, "--", "."])?;
        // A temporary index of its own, in `dir` (hidden: no scan reads it): the
        // repository's index and work tree stay as they are.
        let index = dir.join(".tyr-export-index");
        let with_index = |args: &[&str], input: Option<&str>| -> Result<()> {
            let mut c = self.command(args);
            c.env("GIT_INDEX_FILE", &index)
                .stdin(if input.is_some() {
                    Stdio::piped()
                } else {
                    Stdio::null()
                })
                .stdout(Stdio::null())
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
            Ok(())
        };
        let mut to = dir.to_string_lossy().into_owned();
        if !to.ends_with(['/', '\\']) {
            to.push('/');
        }
        with_index(&["read-tree", rev], None)?;
        let prefix_arg = format!("--prefix={to}");
        with_index(
            &["checkout-index", "-z", "--stdin", "-f", &prefix_arg],
            Some(&files),
        )?;
        Ok(dir.join(prefix.trim()))
    }

    fn nested_commit(&self, rev: &str, path: &str) -> Result<Option<String>> {
        self.check_rev(rev)?;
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
        self.log(paths, from, after, &["--full-diff"], false)
    }

    fn touching(
        &self,
        paths: &[String],
        from: Option<&Position>,
        after: Option<&str>,
    ) -> Result<(CommitStream<'static>, String)> {
        // Each side of a merge is read, also one whose version of a file it did not keep.
        self.log(paths, from, after, &["--full-history"], true)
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
        files,
        other_sides: Vec::new(),
    })
}

/// `:100644 100644 <old> <new> M\tpath` → a change; an all-zero id means no content.
fn parse_raw_line(line: &str) -> Option<FileChange> {
    let (meta, path) = line.strip_prefix(':')?.split_once('\t')?;
    let f: Vec<&str> = meta.split(' ').collect();
    let [_, _, old, new, status] = f[..] else {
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
    Some(FileChange {
        path,
        status,
        hunks: Vec::new(),
        old: id(old),
        new: id(new),
    })
}

/// The files and hunks of `git diff -U0` output.
pub fn parse_diff(text: &str) -> Vec<FileChange> {
    let mut out: Vec<FileChange> = Vec::new();
    let mut old_path: Option<String> = None;
    for line in text.lines() {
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
            });
        } else if let Some(h) = line.strip_prefix("@@ ")
            && let Some(f) = out.last_mut()
            && let Some(hunk) = parse_hunk(h)
        {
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
mod tests {
    use super::*;

    /// <tyr-item id="0224f2a7-0883-415b-861e-1b02f212c252" type="unittest">
    /// `git diff -U0` output gives added, modified and deleted files with their hunks,
    /// including quoted paths and CRLF line ends.
    /// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diff_parsing() {
        let text = "diff --git a/r.md b/r.md\r\nindex 1..2 100644\r\n--- a/r.md\r\n+++ b/r.md\r\n@@ -3 +3 @@ x\r\n-a\r\n+b\r\n@@ -10,2 +9,0 @@\r\n-c\r\n-d\r\n\
diff --git a/n.md b/n.md\nnew file mode 100644\n--- /dev/null\n+++ b/n.md\n@@ -0,0 +1,4 @@\n+x\n\
diff --git a/old.md b/old.md\ndeleted file mode 100644\n--- a/old.md\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-x\n\
diff --git \"a/sp\\303\\244ce \\\"q\\\".md\" \"b/sp\\303\\244ce \\\"q\\\".md\"\n--- \"a/sp\\303\\244ce \\\"q\\\".md\"\n+++ \"b/sp\\303\\244ce \\\"q\\\".md\"\n@@ -1 +1 @@\n";
        let c = parse_diff(text);
        assert_eq!(c.len(), 4);
        assert_eq!(c[0].path, "r.md");
        assert_eq!(c[0].status, FileStatus::Modified);
        assert_eq!(
            c[0].hunks,
            [
                Hunk {
                    old_start: 3,
                    old_len: 1,
                    new_start: 3,
                    new_len: 1
                },
                Hunk {
                    old_start: 10,
                    old_len: 2,
                    new_start: 9,
                    new_len: 0
                },
            ]
        );
        assert_eq!(
            (c[1].path.as_str(), c[1].status),
            ("n.md", FileStatus::Added)
        );
        assert_eq!(
            (c[2].path.as_str(), c[2].status),
            ("old.md", FileStatus::Deleted)
        );
        assert_eq!(c[3].path, "späce \"q\".md");
    }

    /// <tyr-item id="8abdfd02-2dc6-4d2e-849f-26a0c1320c0c" type="unittest">
    /// `git log --raw` output gives each commit with its changed files and their blob ids:
    /// a root commit's files are added, a commit without changes has none, quoted paths
    /// and CRLF line ends are read, and a summary keeps any separator it holds.
    /// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
    /// </tyr-item>
    #[test]
    fn raw_log_parsing() {
        let z = "0".repeat(40);
        let (a, b) = ("a".repeat(40), "b".repeat(40));
        let text = format!(
            "\x1eaaa\x1fAnn\x1f2026-12-03T10:00:00+01:00\x1f2026-12-03T10:00:00+01:00\x1fSecond\r\n\r\n\
:100644 100644 {a} {b} M\tr.md\r\n\
:100644 000000 {a} {z} D\told.md\r\n\
:100644 100644 {a} {b} M\t\"sp\\303\\244ce.md\"\r\n\
\x1ebbb\x1fBo\x1f2026-12-02T10:00:00+01:00\x1f2026-12-02T10:00:00+01:00\x1fEmpty\n\
\x1eccc\x1fAnn\x1f2026-12-01T10:00:00+01:00\x1f2026-12-01T10:00:00+01:00\x1fFirst \x1f odd\n\n\
:000000 100644 {z} {a} A\tr.md\n"
        );
        let c = parse_raw_log(&text);
        let summaries: Vec<&str> = c.iter().map(|c| c.commit.summary.as_str()).collect();
        assert_eq!(summaries, ["Second", "Empty", "First \x1f odd"]);
        assert_eq!(
            (c[0].commit.id.as_str(), c[0].commit.author.as_str()),
            ("aaa", "Ann")
        );
        let files: Vec<(&str, FileStatus, Option<&str>, Option<&str>)> = c[0]
            .files
            .iter()
            .map(|f| {
                (
                    f.path.as_str(),
                    f.status,
                    f.old.as_deref(),
                    f.new.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            files,
            [
                (
                    "r.md",
                    FileStatus::Modified,
                    Some(a.as_str()),
                    Some(b.as_str())
                ),
                ("old.md", FileStatus::Deleted, Some(a.as_str()), None),
                (
                    "späce.md",
                    FileStatus::Modified,
                    Some(a.as_str()),
                    Some(b.as_str())
                ),
            ]
        );
        assert!(c[1].files.is_empty());
        assert_eq!(c[2].files[0].status, FileStatus::Added);
        assert_eq!(c[2].files[0].old, None);
    }

    /// Run git in `dir` without the user's configuration or git's environment.
    fn git(dir: &Path, args: &[&str]) {
        let ok = crate::vcs::command_outside_repository("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "init.defaultBranch=main",
            ])
            .args(args)
            .current_dir(dir)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    }

    /// <tyr-item id="1b311700-5d8d-403c-be60-6aa5a7acac18" type="unittest">
    /// Two directories of one work tree name the same history; another worktree of the
    /// repository (its own HEAD) and another repository name another.
    /// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn repository_tells_shared_history() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let (repo, other) = (d.path().join("repo"), d.path().join("other"));
        for dir in [repo.join("a"), repo.join("b"), other.clone()] {
            std::fs::create_dir_all(&dir).unwrap();
        }
        git(&repo, &["init", "-q"]);
        git(&other, &["init", "-q"]);
        std::fs::write(repo.join("a/x.md"), "x\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "First"]);
        let tree = d.path().join("tree");
        git(&repo, &["worktree", "add", "-q", tree.to_str().unwrap()]);
        let id = |dir: &Path| Git::open(dir).unwrap().repository();
        let a = id(&repo.join("a"));
        assert!(a.is_some());
        assert_eq!(a, id(&repo.join("b")));
        assert_eq!(a, id(&repo));
        assert_ne!(a, id(&tree.join("a")));
        assert_eq!(id(&tree), id(&tree.join("a")));
        assert_ne!(a, id(&other));
    }

    /// <tyr-item id="36ce5fff-1627-4c16-b288-836949b34a18" type="unittest">
    /// A folder among a project's files that is laid out as a repository, with a program
    /// as `core.fsmonitor` and as a hook, starts neither, for a project at it or below it,
    /// and the refusal names it, also for an external project that sets no `vcs:`; git
    /// itself does start them there. A repository, a worktree of a bare one and a submodule
    /// are read as before.
    /// <tyr-link type="verifies" target="741b1eea-a2c6-4901-a8aa-e007f81da190"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_repository_among_the_files_starts_nothing() {
        use crate::vcs::testing::{git, has_git};
        if !has_git() {
            return;
        }
        let version = git(Path::new("."), &["--version"]);
        let mut n = version
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty());
        let n = [n.next(), n.next()].map(|p| p.and_then(|p| p.parse::<u32>().ok()).unwrap_or(0));
        if n < [2, 38] {
            eprintln!("git before 2.38 has no safe.bareRepository: skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let top = d.path().to_path_buf();
        let outer = top.join("outer");
        let hidden = outer.join("proj");
        let below = hidden.join("reqs");
        std::fs::create_dir_all(&below).unwrap();
        git(&outer, &["init", "-q"]);
        git(&outer, &["init", "-q", "--bare", "proj"]);
        std::fs::write(below.join("a.md"), "one\n").unwrap();
        // git runs both through its shell in the work tree, on every system.
        for (k, v) in [
            ("core.bare", "false"),
            ("core.worktree", "."),
            ("core.fsmonitor", "echo ran >> monitor.txt; :"),
        ] {
            git(&hidden, &["config", k, v]);
        }
        let hook = hidden.join("hooks/post-index-change");
        std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
        std::fs::write(&hook, "#!/bin/sh\necho ran >> hook.txt\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let ran = || {
            ["monitor.txt", "hook.txt"].map(|f| {
                let f = hidden.join(f);
                f.exists() && std::fs::remove_file(f).is_ok()
            })
        };
        ran();

        for root in [&hidden, &below] {
            let e = Git::open(root).err().unwrap();
            assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
            assert!(
                e.message.contains("proj is laid out as a git repository"),
                "{e}"
            );
            assert!(Git::find(root).is_err());
        }
        assert_eq!(ran(), [false, false]);
        let all = ["-c", "safe.bareRepository=all"];
        git(&below, &[&all[..], &["add", "a.md"]].concat());
        git(&below, &[&all[..], &["status"]].concat());
        assert_eq!(ran(), [true, true], "the trap works");

        // What git makes itself is read.
        let repo = top.join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q"]);
        std::fs::write(repo.join("x.md"), "x\n").unwrap();
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "First"]);
        let at = |dir: &Path| {
            let g = Git::open(dir).unwrap();
            g.read_at(Some("HEAD"), "x.md").unwrap()
        };
        assert_eq!(at(&repo).as_deref(), Some("x\n"));
        git(&top, &["clone", "-q", "--bare", "repo", "bare.git"]);
        git(
            &top.join("bare.git"),
            &["worktree", "add", "-q", "../tree", "main"],
        );
        assert_eq!(at(&top.join("tree")).as_deref(), Some("x\n"));
        let user = top.join("user");
        std::fs::create_dir_all(&user).unwrap();
        git(&user, &["init", "-q"]);
        let file = ["-c", "protocol.file.allow=always"];
        git(
            &user,
            &[&file[..], &["submodule", "add", "-q", "../repo", "sub"]].concat(),
        );
        assert_eq!(at(&user.join("sub")).as_deref(), Some("x\n"));
        assert!(Git::find(&top).unwrap().is_none(), "in no repository");
    }

    /// <tyr-item id="2f608230-fdd8-41e2-828f-3e9583f95535" type="unittest">
    /// Through one `cat-file` process: a file at a revision, also for a project in a
    /// subdirectory of the repository, nothing for a missing file or revision, and content
    /// by the handles `history` gives; `history` streams commits newest first, limited
    /// to paths, a merge with its files against each commit it joined (none when it is as
    /// one of them), and gives nothing before the first commit.
    /// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
    /// </tyr-item>
    #[test]
    fn contents_and_history_from_git() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let repo = d.path();
        let root = repo.join("proj");
        std::fs::create_dir_all(root.join("docs")).unwrap();
        git(repo, &["init", "-q"]);
        let g = Git::open(&root).unwrap();
        assert!(g.history(&[]).unwrap().next().is_none());

        std::fs::write(root.join("docs/a.md"), "one\n").unwrap();
        std::fs::write(repo.join("outside.md"), "x\n").unwrap();
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "First"]);
        std::fs::write(root.join("docs/a.md"), "two\n").unwrap();
        std::fs::write(root.join("b.md"), "b\n").unwrap();
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "Second"]);

        assert_eq!(
            g.read_at(Some("HEAD~1"), "docs/a.md").unwrap().as_deref(),
            Some("one\n")
        );
        assert_eq!(
            g.read_at(Some("HEAD"), "docs/a.md").unwrap().as_deref(),
            Some("two\n")
        );
        assert_eq!(g.read_at(Some("HEAD~1"), "b.md").unwrap(), None);
        assert_eq!(g.read_at(Some("nope"), "b.md").unwrap(), None);
        assert_eq!(
            g.read_at(Some("HEAD"), "docs").unwrap(),
            None,
            "a tree is no file"
        );
        assert!(g.read_at(Some("-x"), "b.md").is_err());

        let all: Vec<CommitChanges> = g.history(&[]).unwrap().map(|c| c.unwrap()).collect();
        let summaries: Vec<&str> = all.iter().map(|c| c.commit.summary.as_str()).collect();
        assert_eq!(summaries, ["Second", "First"]);
        // Paths are project-relative; the file outside the project is not listed.
        let paths: Vec<&str> = all[1].files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["docs/a.md"]);
        let a = all[0].files.iter().find(|f| f.path == "docs/a.md").unwrap();
        assert_eq!(a.status, FileStatus::Modified);
        let old = g.read_content(a.old.as_deref().unwrap()).unwrap();
        let new = g.read_content(a.new.as_deref().unwrap()).unwrap();
        assert_eq!(
            (old.as_deref(), new.as_deref()),
            (Some("one\n"), Some("two\n"))
        );
        assert!(g.read_content("not hex").is_err());

        let only_b: Vec<String> = g
            .history(&["b.md".into()])
            .unwrap()
            .map(|c| c.unwrap().commit.summary)
            .collect();
        assert_eq!(only_b, ["Second"]);
        // A merge: `docs/a.md` differs from both sides, `b.md` and `c.md` from one each,
        // `new.md` is in neither and `gone.md` in both.
        let write = |f: &str, t: &str| std::fs::write(root.join(f), t).unwrap();
        write("gone.md", "x\n");
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "Base"]);
        git(repo, &["checkout", "-q", "-b", "side"]);
        write("docs/a.md", "side\n");
        write("c.md", "c\n");
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "Side"]);
        git(repo, &["checkout", "-q", "-"]);
        write("docs/a.md", "main\n");
        write("b.md", "b2\n");
        git(repo, &["commit", "-qam", "Main"]);
        git(repo, &["merge", "-q", "--no-commit", "-s", "ours", "side"]);
        write("docs/a.md", "both\n");
        write("c.md", "c\n");
        write("new.md", "n\n");
        std::fs::remove_file(root.join("gone.md")).unwrap();
        std::fs::write(repo.join("outside.md"), "y\n").unwrap();
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-qm", "Merge"]);
        let merge = g.history(&[]).unwrap().next().unwrap().unwrap();
        assert_eq!(merge.commit.summary, "Merge");
        assert_eq!(merge.other_sides.len(), 1);
        // Against each side, also what the other brought.
        let sides = [
            (&merge.files, "main\n", ("c.md", FileStatus::Added)),
            (
                &merge.other_sides[0],
                "side\n",
                ("b.md", FileStatus::Modified),
            ),
        ];
        for (side, old, others) in sides {
            let mut files: Vec<(&str, FileStatus)> =
                side.iter().map(|f| (f.path.as_str(), f.status)).collect();
            files.sort_by_key(|f| f.0);
            assert_eq!(
                files,
                [
                    others,
                    ("docs/a.md", FileStatus::Modified),
                    ("gone.md", FileStatus::Deleted),
                    ("new.md", FileStatus::Added)
                ]
            );
            let a = side.iter().find(|f| f.path == "docs/a.md").unwrap();
            let text = |h: &Option<String>| g.read_content(h.as_deref().unwrap()).unwrap();
            assert_eq!(text(&a.old).as_deref(), Some(old));
            assert_eq!(text(&a.new).as_deref(), Some("both\n"));
        }
        let id = &merge.commit.id;
        let at = |side: usize| g.read_at(Some(&g.joined(id, side)), "docs/a.md").unwrap();
        assert_eq!(
            (at(0).as_deref(), at(1).as_deref()),
            (Some("main\n"), Some("side\n"))
        );
        // Stopping early is fine: the process is stopped with the stream.
        let mut s = g.history(&[]).unwrap();
        assert!(s.next().is_some());
        drop(s);
    }

    /// <tyr-item id="b1ef68de-5f3d-4158-912c-eff795fe5716" type="unittest">
    /// One commit with the files it changed and their contents before and after: the
    /// first commit adds every file, a merge is compared with the line it was merged
    /// into, and an unknown revision is not found; the version before a commit is read by
    /// the name the backend gives it, and before the first commit there is no file.
    /// <tyr-link type="verifies" target="1673d887-70f0-49f1-8d0d-15dcad8e7ba2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn show_one_commit() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        git(root, &["init", "-q"]);
        std::fs::write(root.join("a.md"), "one\n").unwrap();
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "First"]);
        git(root, &["checkout", "-q", "-b", "side"]);
        std::fs::write(root.join("b.md"), "b\n").unwrap();
        git(root, &["add", "-A"]);
        git(root, &["commit", "-qm", "Side"]);
        git(root, &["checkout", "-q", "-"]);
        std::fs::write(root.join("a.md"), "two\n").unwrap();
        git(root, &["commit", "-qam", "Second"]);
        git(root, &["merge", "-q", "--no-ff", "-m", "Merge", "side"]);

        let g = Git::open(root).unwrap();
        let first = g.show("HEAD~1~1").unwrap();
        assert_eq!(first.commit.summary, "First");
        assert_eq!(first.files.len(), 1);
        let f = &first.files[0];
        assert_eq!((f.path.as_str(), f.status), ("a.md", FileStatus::Added));
        assert!(f.old.is_none());
        assert_eq!(
            g.read_content(f.new.as_deref().unwrap())
                .unwrap()
                .as_deref(),
            Some("one\n")
        );

        let second = g.show("HEAD~1").unwrap();
        assert_eq!(second.commit.summary, "Second");
        assert_eq!(second.commit.author, "t");
        let f = &second.files[0];
        assert_eq!(f.status, FileStatus::Modified);
        let old = g.read_content(f.old.as_deref().unwrap()).unwrap();
        assert_eq!(old.as_deref(), Some("one\n"));

        // The merge brought b.md to the main line.
        let merge = g.show("HEAD").unwrap();
        assert_eq!(merge.commit.summary, "Merge");
        let paths: Vec<&str> = merge.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["b.md"]);

        // The version before a commit is the one its changes are against.
        let at = |c: &CommitChanges, f: &str| g.read_at(Some(&g.before(&c.commit.id)), f).unwrap();
        assert_eq!(at(&second, "a.md").as_deref(), Some("one\n"));
        assert_eq!(at(&merge, "a.md").as_deref(), Some("two\n"));
        assert_eq!(at(&merge, "b.md"), None);
        assert_eq!(at(&first, "a.md"), None);

        assert_eq!(g.show("nope").unwrap_err().kind, crate::ErrorKind::NotFound);
        assert!(g.show("-x").is_err());
    }

    /// <tyr-item id="5be97c3f-1bd7-452a-b0ed-56c98e1c3fea" type="unittest">
    /// The commits that touch a file are listed with what they changed in it alone, also
    /// those of a side whose version a merge did not keep; a merge that kept one side's
    /// version comes with its files against the other. Read from a position, the rest
    /// follows, and without paths a commit comes with all it changed.
    /// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn touching_lists_every_side() {
        use crate::vcs::testing::{commit_all, git, has_git};
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        git(root, &["init", "-q"]);
        let commit = |summary: &str, files: &[(&str, &str)]| {
            let files = (files.iter())
                .map(|(p, t)| (p.to_string(), format!("{t}\n")))
                .collect();
            commit_all(root, &[(summary.to_string(), files)]);
        };
        commit("Start", &[("f.md", "one"), ("o.md", "one")]);
        git(root, &["branch", "side"]);
        commit("Main", &[("f.md", "two"), ("o.md", "two")]);
        commit("Other", &[("o.md", "three")]);
        git(root, &["checkout", "-q", "side"]);
        std::fs::write(root.join("f.md"), "side\n").unwrap();
        git(root, &["commit", "-qam", "Side"]);
        git(root, &["checkout", "-q", "main"]);
        git(root, &["merge", "-q", "-s", "ours", "-m", "Merge", "side"]);
        let g = Git::open(root).unwrap();
        let of = |c: &CommitChanges| {
            let paths =
                |f: &Vec<FileChange>| -> Vec<String> { f.iter().map(|c| c.path.clone()).collect() };
            let mut sides = vec![paths(&c.files)];
            sides.extend(c.other_sides.iter().map(paths));
            sides.sort();
            (c.commit.summary.clone(), sides)
        };
        let paths = ["f.md".to_string()];
        let (stream, start) = g.touching(&paths, None, None).unwrap();
        let all: Vec<_> = stream.map(|c| of(&c.unwrap())).collect();
        let f = || vec!["f.md".to_string()];
        let mut sorted = all.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            [
                ("Main".to_string(), vec![f()]),
                ("Merge".to_string(), vec![vec![], f()]),
                ("Side".to_string(), vec![f()]),
                ("Start".to_string(), vec![f()]),
            ]
        );
        assert_eq!((&*all[0].0, &*all[3].0), ("Merge", "Start"));
        // The project's history gives the merge without its files.
        let merge = g.history(&paths).unwrap().next().unwrap().unwrap();
        assert_eq!(of(&merge), ("Merge".to_string(), vec![vec![]]));
        // From a position, also after a commit more.
        commit("Later", &[("f.md", "four")]);
        let at = |read| Position {
            start: start.clone(),
            read,
        };
        let (rest, _) = g.touching(&paths, Some(&at(2)), None).unwrap();
        let rest: Vec<_> = rest.map(|c| of(&c.unwrap())).collect();
        assert_eq!(rest, all[2..]);
        // All that the merge changed, against each side.
        let (mut whole, _) = g.touching(&[], Some(&at(0)), None).unwrap();
        let both = ["f.md".to_string(), "o.md".to_string()].to_vec();
        let merge = of(&whole.next().unwrap().unwrap());
        assert_eq!(merge, ("Merge".to_string(), vec![vec![], both]));
    }

    /// <tyr-item id="32a367f4-1d99-42f0-8ec8-ec77f3278b18" type="unittest">
    /// The commits that last wrote texts into a file are found with one search for all of
    /// them and one more run per other commit; a file renamed since gives the commit that
    /// renamed it, a text no commit wrote is left out, one with a space or a leading `-`
    /// is not searched for, and many are searched for in parts that fit one argument.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// </tyr-item>
    #[test]
    fn last_written_finds_the_commits_that_wrote_texts() {
        use crate::vcs::testing::{commit_all, git, has_git};
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        git(root, &["init", "-q"]);
        let (a, b, c) = ("sha256:00aa11bb", "sha256:22cc33dd", "sha256:44ee55ff");
        let file = |n: usize, texts: &[&str]| {
            let mut t = format!("Line {n}.\n");
            for x in texts {
                t += &format!("<tyr-link reviewed=\"{x}\"/>\n");
            }
            ("s.md".to_string(), t)
        };
        let commits: Vec<(String, Vec<(String, String)>)> = [
            file(1, &[]),
            file(2, &[]),
            file(3, &[a, b]),
            file(4, &[a, b]),
            file(5, &[a, b, c]),
            file(6, &[a, b, c]),
        ]
        .into_iter()
        .enumerate()
        .map(|(n, f)| (format!("C{}", n + 1), vec![f]))
        .collect();
        commit_all(root, &commits);
        let id = |rev: &str| git(root, &["rev-parse", rev]).trim().to_string();
        let g = Git::open(root).unwrap();
        let _ = crate::vcs::take_runs();
        let found = g
            .last_written("s.md", &[a, b, c, a, "sha256:66667777"])
            .unwrap();
        let want: std::collections::HashMap<String, String> = [
            (a.to_string(), id("HEAD~3")),
            (b.to_string(), id("HEAD~3")),
            (c.to_string(), id("HEAD~1")),
        ]
        .into_iter()
        .collect();
        assert_eq!(found, want);
        let searches = |runs: Vec<Vec<String>>| {
            (runs.into_iter())
                .filter(|r| r.iter().any(|a| a.starts_with("-S")))
                .count()
        };
        // C5, which wrote c, then C3 for the others; the absent one ends the search.
        assert_eq!(searches(crate::vcs::take_runs()), 3);

        // Renamed: the commit that gave the file its name.
        git(root, &["mv", "s.md", "t.md"]);
        git(root, &["commit", "-qm", "Rename"]);
        let found = g.last_written("t.md", &[a]).unwrap();
        assert_eq!(found.get(a), Some(&id("HEAD")));
        let _ = crate::vcs::take_runs();
        assert!(
            g.last_written("t.md", &["a b", "-S", ""])
                .unwrap()
                .is_empty()
        );
        assert_eq!(searches(crate::vcs::take_runs()), 0);
        // Many texts: one search per part that fits one argument.
        let many: Vec<String> = (0..600).map(|n| format!("sha256:{n:016x}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(g.last_written("t.md", &many).unwrap().is_empty());
        assert_eq!(searches(crate::vcs::take_runs()), 2);
    }

    /// <tyr-item id="fd548251-af78-4c4e-845b-f405d5b0cbef" type="unittest">
    /// `refs` lists tags, annotated or not, and branches, also of a remote, newest first, each
    /// with the commit it names; a tag and a branch of one name each get a revision that reads
    /// that one; `origin/HEAD` and a tag of a file are left out, and before the first commit
    /// there are none.
    /// <tyr-link type="verifies" target="21a84a45-0952-4a3c-b540-934f9dbf4731"></tyr-link>
    /// </tyr-item>
    #[test]
    fn refs_lists_tags_and_branches() {
        if crate::vcs::command_outside_repository("git")
            .arg("--version")
            .output()
            .is_err()
        {
            eprintln!("git is not installed: skipped");
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        git(root, &["init", "-q"]);
        let g = Git::open(root).unwrap();
        assert_eq!(g.refs().unwrap(), []);
        let commit = |text: &str, day: u32| {
            std::fs::write(root.join("f.md"), text).unwrap();
            git(root, &["add", "-A"]);
            // The committer's date orders branches and plain tags.
            let date = format!("2026-01-{day:02}T12:00:00+00:00");
            let ok = crate::vcs::command_outside_repository("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false", "commit", "-qm", text])
                .current_dir(root)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", root.join(".no-global-gitconfig"))
                .env("GIT_COMMITTER_DATE", &date)
                .env("GIT_AUTHOR_DATE", &date)
                .status()
                .is_ok_and(|s| s.success());
            assert!(ok);
            g.revision().unwrap().commit.unwrap()
        };
        let first = commit("one", 1);
        git(root, &["tag", "v1"]);
        git(root, &["branch", "v1"]);
        git(root, &["tag", "of-a-file", "HEAD:f.md"]);
        let second = commit("two", 2);
        git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        let head = [
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ];
        git(root, &head);
        // Made now, so newer than the commits.
        git(root, &["tag", "-a", "-m", "Two", "v2"]);
        git(root, &["tag", "-a", "-m", "Of the tag", "v2-again", "v2"]);
        commit("three", 3);

        let refs = g.refs().unwrap();
        let find = |name: &str, kind: RefKind| {
            let found = refs.iter().find(|r| r.name == name && r.kind == kind);
            found.unwrap_or_else(|| panic!("no {name}: {refs:?}"))
        };
        assert_eq!(refs.len(), 6, "{refs:?}");
        for (name, kind, id) in [
            ("v1", RefKind::Tag, &first),
            ("v1", RefKind::Branch, &first),
            ("v2", RefKind::Tag, &second),
            ("v2-again", RefKind::Tag, &second),
            ("origin/main", RefKind::Branch, &second),
        ] {
            let r = find(name, kind);
            assert_eq!(&r.commit, id, "{r:?}");
            assert_eq!(&g.show(&r.rev).unwrap().commit.id, id, "{r:?}");
        }
        let (tag, branch) = (find("v1", RefKind::Tag), find("v1", RefKind::Branch));
        assert_ne!(tag.rev, branch.rev);
        assert!(tag.date.starts_with("2026-01-01"), "{tag:?}");
        let at = |name: &str| refs.iter().position(|r| r.name == name).unwrap();
        assert!(at("v2") < at("main") && at("main") < at("origin/main"));
        assert!(at("origin/main") < at("v1"), "{refs:?}");
    }
}
