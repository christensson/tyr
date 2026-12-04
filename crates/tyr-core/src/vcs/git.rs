//! Git, by running the `git` program (`git.exe` on Windows, found on `PATH`), from the
//! project root. Paths are given and read relative to that directory (`--relative`, `./`),
//! so a project inside a larger repository works, on every platform, without converting
//! repository paths. Output is read as UTF-8, lossily, and CRLF line ends are accepted.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use super::{Commit, CommitChanges, FileChange, FileStatus, Hunk, Vcs};
use crate::{Result, bail, err};

pub struct Git {
    root: PathBuf,
}

impl Git {
    /// Git for the project at `root`. Fails with `NotFound` when git cannot be run and with
    /// `NotAllowed` when `root` is not in a git work tree.
    pub fn open(root: &Path) -> Result<Git> {
        let g = Git {
            root: root.to_path_buf(),
        };
        let out = g.run_raw(&["rev-parse", "--is-inside-work-tree"])?;
        if !out.status.success() || String::from_utf8_lossy(&out.stdout).trim() != "true" {
            bail!(
                NotAllowed,
                "the model sets `vcs: git`, but {} is not inside a git work tree",
                root.display()
            );
        }
        Ok(g)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new("git");
        c.arg("-C")
            .arg(&self.root)
            .args([
                "--no-pager",
                "-c",
                "core.quotepath=off",
                "-c",
                "color.ui=never",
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
}

impl Vcs for Git {
    fn name(&self) -> &'static str {
        "git"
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
                });
            }
        }
        Ok(changes)
    }

    fn read_at(&self, rev: Option<&str>, path: &str) -> Result<Option<String>> {
        let Some(rev) = rev else {
            return match std::fs::read_to_string(self.root.join(path)) {
                Ok(t) => Ok(Some(t)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(err!(Io, "cannot read {path}: {e}")),
            };
        };
        let out = self.run_raw(&["show", &format!("{rev}:./{path}")])?;
        Ok(out
            .status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).into_owned()))
    }

    fn item_history(&self, path: &str, id: &str, limit: usize) -> Result<Vec<Commit>> {
        // Follow the item by its tags, not by line numbers, so it is found in every version.
        if !id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            bail!(
                InvalidInput,
                "cannot follow an item with id '{id}' in git history"
            );
        }
        let range = format!("-L/tyr-item[^>]*{id}/,/<\\/tyr-item>/:./{path}");
        let n = format!("-n{}", limit.max(1));
        let out = self.run_raw(&[
            "log",
            &range,
            "--no-patch",
            "--format=%H%x1f%an%x1f%aI%x1f%s%x1e",
            &n,
        ])?;
        if !out.status.success() {
            // Not committed yet (no match in HEAD's version of the file): no history.
            return Ok(Vec::new());
        }
        Ok(String::from_utf8_lossy(&out.stdout)
            .split('\x1e')
            .filter_map(|rec| parse_header(rec.trim_matches(['\n', '\r'])))
            .collect())
    }

    fn history(&self, paths: &[String], skip: usize, limit: usize) -> Result<Vec<CommitChanges>> {
        let skip = format!("--skip={skip}");
        let n = format!("-n{}", limit.max(1));
        let mut args: Vec<String> = [
            "log",
            "--no-merges",
            "--relative",
            "--full-diff",
            "-p",
            "-U0",
            "--no-color",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            "--format=%x1e%H%x1f%an%x1f%aI%x1f%s",
            &skip,
            &n,
            "--",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        if paths.is_empty() {
            args.push(".".into());
        }
        args.extend(paths.iter().map(|p| format!("./{p}")));
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self.run_raw(&args)?;
        if !out.status.success() {
            // No commits yet.
            return Ok(Vec::new());
        }
        Ok(parse_log(&String::from_utf8_lossy(&out.stdout)))
    }
}

/// `id\x1fauthor\x1fdate\x1fsummary` → a commit.
fn parse_header(line: &str) -> Option<Commit> {
    // The summary comes last and keeps any separator it holds.
    let f: Vec<&str> = line.splitn(4, '\x1f').collect();
    (f.len() == 4).then(|| Commit {
        id: f[0].to_string(),
        author: f[1].to_string(),
        date: f[2].to_string(),
        summary: f[3].to_string(),
    })
}

/// The output of `git log -p -U0 --format=%x1e%H%x1f%an%x1f%aI%x1f%s`: each commit's
/// header line, then its diff.
pub fn parse_log(text: &str) -> Vec<CommitChanges> {
    text.split('\x1e')
        .filter_map(|rec| {
            let (header, diff) = rec.split_once('\n').unwrap_or((rec, ""));
            let commit = parse_header(header.trim_end_matches('\r'))?;
            Some(CommitChanges {
                commit,
                files: parse_diff(diff),
            })
        })
        .collect()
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
    /// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"/>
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
    /// `git log -p` output gives each commit with its changed files: a root commit's files
    /// are added, a commit without a diff has none, and CRLF line ends are accepted.
    /// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"/>
    /// </tyr-item>
    #[test]
    fn log_parsing() {
        let text = "\x1eaaa\x1fAnn\x1f2026-12-03T10:00:00+01:00\x1fSecond\r\n\r\n\
diff --git a/r.md b/r.md\r\n--- a/r.md\r\n+++ b/r.md\r\n@@ -3 +3 @@\r\n-a\r\n+b\r\n\
diff --git a/old.md b/old.md\r\ndeleted file mode 100644\r\n--- a/old.md\r\n+++ /dev/null\r\n@@ -1 +0,0 @@\r\n-x\r\n\
\x1ebbb\x1fBo\x1f2026-12-02T10:00:00+01:00\x1fEmpty\n\
\x1eccc\x1fAnn\x1f2026-12-01T10:00:00+01:00\x1fFirst \x1f odd\n";
        let c = parse_log(text);
        let summaries: Vec<&str> = c.iter().map(|c| c.commit.summary.as_str()).collect();
        assert_eq!(summaries, ["Second", "Empty", "First \x1f odd"]);
        assert_eq!(c[0].commit.id, "aaa");
        assert_eq!(c[0].commit.author, "Ann");
        let files: Vec<(&str, FileStatus)> = c[0]
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.status))
            .collect();
        assert_eq!(
            files,
            [
                ("r.md", FileStatus::Modified),
                ("old.md", FileStatus::Deleted)
            ]
        );
        assert!(c[1].files.is_empty());

        let root = parse_log(
            "\x1eccc\x1fAnn\x1f2026-12-01T10:00:00+01:00\x1fFirst\n\n\
diff --git a/r.md b/r.md\nnew file mode 100644\n--- /dev/null\n+++ b/r.md\n@@ -0,0 +1,2 @@\n+a\n+c\n",
        );
        assert_eq!(root.len(), 1);
        assert_eq!(root[0].files[0].status, FileStatus::Added);
        assert_eq!(root[0].files[0].hunks[0].new_len, 2);
    }
}
