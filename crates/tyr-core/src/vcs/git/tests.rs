//! The tests of the reads from git.

use super::*;
use crate::model::Model;
use crate::vcs::testing::has_git;

const MODEL: &str = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n";

/// A repository with a project in its directory `p`: the project's root, its model and
/// its version control. `None` without git.
fn project(files: &[(&str, &str)]) -> Option<(tempfile::TempDir, PathBuf, Model, Git)> {
    if !has_git() {
        return None;
    }
    let d = tempfile::tempdir().unwrap();
    let p = crate::store::canonical(d.path()).unwrap().join("p");
    for (file, text) in [("tyr-model.yaml", MODEL)].iter().chain(files) {
        put(&p, file, text);
    }
    git(&p, &["init", "-q", ".."]);
    git(&p, &["config", "core.autocrlf", "false"]);
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "one"]);
    let model = Model::load(&p.join("tyr-model.yaml")).unwrap();
    let g = Git::open(&p).unwrap();
    Some((d, p, model, g))
}

fn put(p: &Path, file: &str, text: &str) {
    std::fs::create_dir_all(p.join(file).parent().unwrap()).unwrap();
    std::fs::write(p.join(file), text).unwrap();
}

/// What differs from `base` in the working tree: a letter for each file, by path; `L`
/// one left out as it is in the base, `l` one that differs.
fn differs(g: &Git, base: &str, model: &Model, found: &[&str]) -> Vec<String> {
    let found: Vec<String> = found.iter().map(|f| f.to_string()).collect();
    let changes = g.changed(base, None, &Reads::new(model, &found)).unwrap();
    let mut out: Vec<String> = (changes.iter())
        .map(|c| {
            let status = match c.status {
                FileStatus::Added => "A",
                FileStatus::Modified => "M",
                FileStatus::Deleted => "D",
                FileStatus::LeftOut if c.left_out() => "l",
                FileStatus::LeftOut => "L",
            };
            format!("{status} {}", c.path)
        })
        .collect();
    out.sort_by(|a, b| a[2..].cmp(&b[2..]));
    out
}

/// <tyr-item id="7d0c5a10-3b7e-4f0a-9c55-0d1e8f2a6b01" type="unittest">
/// Files that git was told to take as unchanged are compared all the same, those the
/// project reads: changed, gone, new since the base, or as in the index that differs from
/// it; one that is back as it was, or whose line ends alone git converts, is no change. A
/// file left out of the work tree is given as that, not as deleted. The user's index stays
/// as it is, and without such a file no further git is started.
/// <tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"></tyr-link>
/// </tyr-item>
#[test]
fn files_taken_as_unchanged_are_compared() {
    let files = ["a.md", "b.md", "c.md", "d.md", "e.md", "data.bin"].map(|f| (f, "one\ntwo\n"));
    let Some((_d, p, model, g)) = project(&files) else {
        return;
    };
    let _ = crate::vcs::take_runs();
    put(&p, "a.md", "one\n2\n");
    assert_eq!(differs(&g, "HEAD", &model, &[]), ["M a.md"]);
    // The revision looked up, the diff, the index.
    assert_eq!(crate::vcs::take_runs().len(), 3);
    // Staged since the base: one new, one changed.
    put(&p, "new.md", "one\n");
    put(&p, "e.md", "staged\n");
    git(&p, &["add", "new.md", "e.md"]);
    let all = ["a.md", "b.md", "c.md", "d.md", "e.md", "data.bin", "new.md"];
    for f in all {
        git(&p, &["update-index", "--assume-unchanged", f]);
    }
    put(&p, "data.bin", "not read by the project\n");
    std::fs::remove_file(p.join("d.md")).unwrap();
    let index = std::fs::read(p.join("../.git/index")).unwrap();
    assert_eq!(
        differs(&g, "HEAD", &model, &[]),
        ["M a.md", "D d.md", "M e.md", "A new.md"]
    );
    let reads = Reads::new(&model, &[]);
    let changes = g.changed("HEAD", None, &reads).unwrap();
    let a = changes.iter().find(|c| c.path == "a.md").unwrap();
    let hunk = Hunk {
        old_start: 2,
        old_len: 1,
        new_start: 2,
        new_len: 1,
    };
    assert_eq!(a.hunks, [hunk]);
    let old = g.read_content(a.old.as_deref().unwrap()).unwrap();
    assert_eq!(old.as_deref(), Some("one\ntwo\n"));
    assert!(g.revision(&reads).unwrap().dirty);
    // Back to its text, and gone after it was staged.
    put(&p, "a.md", "one\ntwo\n");
    put(&p, "e.md", "one\ntwo\n");
    std::fs::remove_file(p.join("new.md")).unwrap();
    let now = differs(&g, "HEAD", &model, &[]);
    assert_eq!(now[..1], ["D d.md"], "{now:?}");
    assert!(!now.iter().any(|c| c.ends_with("new.md")), "{now:?}");
    assert_eq!(std::fs::read(p.join("../.git/index")).unwrap(), index);
    // Nor does an index of tyr's own leave a part of itself there.
    git(&p, &["config", "core.splitIndex", "true"]);
    put(&p, "a.md", "one\n2\n");
    assert_eq!(differs(&g, "HEAD", &model, &[])[0], "M a.md");
    let kept = std::fs::read_dir(p.join("../.git")).unwrap().flatten();
    let shared = kept.filter(|e| e.file_name().to_string_lossy().starts_with("sharedindex"));
    assert_eq!(shared.count(), 0);
    git(&p, &["config", "core.splitIndex", "false"]);

    // An index of its own again, without a mark.
    std::fs::remove_file(p.join("../.git/index")).unwrap();
    git(&p, &["reset", "-q", "--hard"]);
    git(
        &p,
        &["update-index", "--skip-worktree", "a.md", "b.md", "c.md"],
    );
    put(&p, "a.md", "one\n2\n");
    std::fs::remove_file(p.join("b.md")).unwrap();
    assert_eq!(differs(&g, "HEAD", &model, &[]), ["M a.md", "L b.md"]);
    assert_eq!(g.revision(&reads).unwrap().left_out, 1);
    std::fs::remove_file(p.join("a.md")).unwrap();
    let r = g.revision(&reads).unwrap();
    assert_eq!((r.dirty, r.left_out), (false, 2));
    // Line ends that git converts.
    git(&p, &["config", "core.autocrlf", "true"]);
    put(&p, "c.md", "one\r\ntwo\r\n");
    assert_eq!(differs(&g, "HEAD", &model, &[]), ["L a.md", "L b.md"]);
    // One left out that is another in the base.
    git(&p, &["update-index", "--no-skip-worktree", "b.md"]);
    put(&p, "b.md", "three\n");
    git(&p, &["commit", "-qm", "two", "b.md"]);
    git(&p, &["update-index", "--skip-worktree", "b.md"]);
    std::fs::remove_file(p.join("b.md")).unwrap();
    assert_eq!(differs(&g, "HEAD~1", &model, &[]), ["L a.md", "l b.md"]);
}

/// <tyr-item id="7d0c5a10-3b7e-4f0a-9c55-0d1e8f2a6b02" type="unittest">
/// What a setting or an attribute hides is seen: a file with tags that the user's own
/// ignore rules leave out, an ignore file or a model that ignores itself, a text marked as
/// binary, a file of the same size and time where git is set to look at no more, and a file
/// monitor that says nothing changed. A submodule's file is not taken for a new one.
/// <tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"></tyr-link>
/// </tyr-item>
#[test]
fn settings_hide_no_change() {
    let files = [("a.md", "one\n"), ("s/t/b.md", "one\n")];
    let Some((_d, p, model, g)) = project(&files) else {
        return;
    };
    put(&p, "../.git/info/exclude", "mine.md\nnotes.md\n");
    put(&p, "mine.md", "with a tag\n");
    put(&p, "notes.md", "without\n");
    let reads_mine = ["a.md", "mine.md"];
    assert_eq!(differs(&g, "HEAD", &model, &reads_mine), ["A mine.md"]);
    let found = ["mine.md".to_string()];
    assert!(g.revision(&Reads::new(&model, &found)).unwrap().dirty);
    assert!(!g.revision(&Reads::new(&model, &[])).unwrap().dirty);
    put(&p, "s/.gitignore", ".gitignore\ntyr-model.yaml\n");
    put(&p, "s/t/tyr-model.yaml", "items: []\n");
    assert_eq!(
        differs(&g, "HEAD", &model, &[]),
        ["A s/.gitignore", "A s/t/tyr-model.yaml"]
    );
    std::fs::remove_file(p.join("s/.gitignore")).unwrap();
    std::fs::remove_file(p.join("s/t/tyr-model.yaml")).unwrap();

    put(&p, ".gitattributes", "*.md -diff\n");
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-qm", "two"]);
    put(&p, "a.md", "two\n");
    assert_eq!(differs(&g, "HEAD", &model, &[]), ["M a.md"]);
    git(&p, &["checkout", "-q", "a.md"]);

    // The time as it was, the file another one.
    let time = std::fs::metadata(p.join("a.md"))
        .unwrap()
        .modified()
        .unwrap();
    let old = time - std::time::Duration::from_secs(3600);
    let at = |old| {
        let f = std::fs::File::options().write(true).open(p.join("a.md"));
        f.unwrap().set_modified(old).unwrap();
    };
    at(old);
    git(&p, &["config", "core.checkStat", "minimal"]);
    git(&p, &["config", "core.trustctime", "false"]);
    git(&p, &["update-index", "--refresh"]);
    // Another file in its place, as an editor or a tool that keeps times writes it.
    put(&p, "other", "two\n");
    std::fs::rename(p.join("other"), p.join("a.md")).unwrap();
    at(old);
    // Windows keeps no time that tells.
    if cfg!(unix) {
        assert_eq!(differs(&g, "HEAD", &model, &[]), ["M a.md"]);
    }
    git(&p, &["checkout", "-q", "-f", "HEAD", "--", "a.md"]);
    git(&p, &["update-index", "--fsmonitor"]);
    git(&p, &["update-index", "--fsmonitor-valid", "a.md"]);
    git(&p, &["config", "core.fsmonitor", "true"]);
    put(&p, "a.md", "three\n");
    assert_eq!(differs(&g, "HEAD", &model, &[]), ["M a.md"]);
    git(&p, &["config", "core.fsmonitor", "false"]);
    git(&p, &["checkout", "-q", "-f", "HEAD", "--", "a.md"]);

    put(&p, "lib/l.md", "one\n");
    git(&p.join("lib"), &["init", "-q"]);
    git(&p.join("lib"), &["add", "-A"]);
    git(&p.join("lib"), &["commit", "-qm", "l"]);
    git(&p, &["add", "lib"]);
    git(&p, &["commit", "-qm", "three"]);
    assert_eq!(differs(&g, "HEAD", &model, &["lib/l.md"]), [""; 0]);
}

/// <tyr-item id="7d0c5a10-3b7e-4f0a-9c55-0d1e8f2a6b03" type="unittest">
/// A comparison names each file git gives, its lines where the patch has them: also one
/// marked as binary, and beside a text whose lines read like the patch's own. One whose
/// mode alone changed in the index is none.
/// <tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"></tyr-link>
/// </tyr-item>
#[test]
fn raw_diff_with_lines() {
    let (a, b) = ("a".repeat(40), "b".repeat(40));
    let none = "0".repeat(40);
    let text = format!(
        concat!(
            ":100644 100644 {a} {none} M\tx.md\n:100644 100644 {a} {none} M\ty.md\n",
            ":100644 100755 {b} {b} M\tz.md\n\n",
            "diff --git a/x.md b/x.md\n--- a/x.md\n+++ b/x.md\n@@ -1,2 +1 @@\n",
            "--- a/old.md\n-diff --git\n+++ b/new.md\n\\ No newline at end of file\n",
            "@@ -9 +8 @@\n-p\n+q\n",
            "diff --git a/y.md b/y.md\nBinary files a/y.md and b/y.md differ\n",
        ),
        a = a,
        b = b,
        none = none
    );
    let c = parse_raw_diff(&text, false);
    let paths: Vec<&str> = c.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(paths, ["x.md", "y.md"]);
    let starts: Vec<usize> = c[0].hunks.iter().map(|h| h.old_start).collect();
    assert_eq!(starts, [1, 9]);
    assert!(c[1].hunks.is_empty());
    assert_eq!(c[1].old.as_deref(), Some(a.as_str()));
}

/// <tyr-item id="0224f2a7-0883-415b-861e-1b02f212c252" type="unittest">
/// `git diff -U0` output gives added, modified and deleted files with their hunks,
/// including quoted paths and CRLF line ends.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn diff_parsing() {
    let text = "diff --git a/r.md b/r.md\r\nindex 1..2 100644\r\n--- a/r.md\r\n+++ b/r.md\r\n@@ -3 +3 @@ x\r\n-a\r\n+b\r\n@@ -10,2 +9,0 @@\r\n-c\r\n-d\r\n\
diff --git a/n.md b/n.md\nnew file mode 100644\n--- /dev/null\n+++ b/n.md\n@@ -0,0 +1,2 @@\n+x\n+y\n\
diff --git a/old.md b/old.md\ndeleted file mode 100644\n--- a/old.md\n+++ /dev/null\n@@ -1,2 +0,0 @@\n-x\n-y\n\
diff --git \"a/sp\\303\\244ce \\\"q\\\".md\" \"b/sp\\303\\244ce \\\"q\\\".md\"\n--- \"a/sp\\303\\244ce \\\"q\\\".md\"\n+++ \"b/sp\\303\\244ce \\\"q\\\".md\"\n@@ -1 +1 @@\n-x\n+y\n";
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
    // With lines around the change, which are of both sides.
    let context =
        "--- a/r.md\n+++ b/r.md\n@@ -1,4 +1,2 @@\n-a\n b\n-c\n-d\n+e\n@@ -9 +8 @@\n-x\n+y\n";
    assert_eq!(parse_diff(context)[0].hunks.len(), 2);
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
        g.last_commit().unwrap().unwrap()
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

/// <tyr-item id="1cc3853a-2d0c-4215-9ede-29aba02ad36e" type="unittest">
/// A search of the history that time ends leaves no git running, and says that it was
/// stopped; one that is dropped before leaves none either, and one that ended by itself
/// was not stopped.
/// <tyr-link type="verifies" target="da8e7620-2c92-4dd3-9417-d5da1cf4cded"></tyr-link>
/// </tyr-item>
#[test]
fn a_search_leaves_no_git_running() {
    let Some((_d, _p, _, g)) = project(&[]) else {
        return;
    };
    // One that waits for what never comes, as a long search does.
    let waiting = |within: Duration| {
        let stopped = Arc::new(AtomicBool::new(false));
        let mut child = (g.command(&["cat-file", "--batch"]).stdin(Stdio::piped()))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (hold, out) = (child.stdin.take(), child.stdout.take().unwrap());
        let child = Arc::new(Mutex::new(child));
        let stream = LogStream {
            _until: Some(stop_after(&child, within, &stopped)),
            child: child.clone(),
            ahead: None,
            out: BufReader::new(out),
            done: false,
            every_side: false,
        };
        (stream, child, stopped, hold)
    };
    let ended = |child: &Arc<Mutex<Child>>| child.lock().unwrap().try_wait().unwrap().is_some();
    let (mut stream, child, stopped, _hold) = waiting(Duration::from_millis(20));
    assert!(stream.next().is_none());
    assert!(stopped.load(Ordering::SeqCst));
    drop(stream);
    assert!(ended(&child));
    let (stream, child, stopped, _hold) = waiting(Duration::from_secs(600));
    assert!(!ended(&child));
    drop(stream);
    assert!(ended(&child) && !stopped.load(Ordering::SeqCst));

    let mut search = g.wrote("nowhere", Duration::from_secs(600)).unwrap();
    assert!(search.commits.next().is_none() && !search.stopped());
}

/// <tyr-item id="9c3e7b52-1f0a-4d86-8b7e-2a64d1c05f11" type="unittest">
/// A file that isn't added yet makes the project differ from its last commit when the project
/// reads something in it, and only then: one with a tag, in a folder git doesn't know, renamed,
/// added but not committed, that could not be read, or in a submodule, where one without doesn't count either; the project's model, an
/// ignore file, the model of a folder. One without is given as beside the project, and counts
/// once it is added. Of a whole repository only tracked files count.
/// <tyr-link type="verifies" target="0403e48c-a1ae-4bfe-bdfe-5a4568555461"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_not_added_counts_when_the_project_reads_it() {
    let Some((d, p, model, g)) = project(&[("a.md", "one\n"), ("s/b.c", "int b;\n")]) else {
        return;
    };
    let dirty = |found: &[&str]| {
        let found: Vec<String> = found.iter().map(|f| f.to_string()).collect();
        g.revision(&Reads::new(&model, &found)).unwrap().dirty
    };
    let gone = |f: &str| std::fs::remove_file(p.join(f)).unwrap();
    for f in ["notes.txt", "new.md", "new dir/c.md"] {
        put(&p, f, "text\n");
        assert!(!dirty(&["a.md"]), "{f}");
        assert!(dirty(&["a.md", f]), "{f}");
    }
    let changes = g.changed("HEAD", None, &Reads::new(&model, &["new.md".to_string()]));
    let beside: Vec<(String, bool)> =
        (changes.unwrap().into_iter().map(|c| (c.path, c.beside))).collect();
    let all = [
        ("new dir/c.md", true),
        ("new.md", false),
        ("notes.txt", true),
    ];
    assert_eq!(beside, all.map(|(f, b)| (f.to_string(), b)));
    assert!(!g.changed_outside(&d.path().join("none")).unwrap());
    git(&p, &["add", "notes.txt"]);
    assert!(dirty(&["a.md"]), "added, in no commit");
    assert!(g.changed_outside(&d.path().join("none")).unwrap());
    git(&p, &["rm", "-q", "--cached", "notes.txt"]);
    assert!(!dirty(&[]));
    // Renamed: the old one is gone.
    std::fs::rename(p.join("a.md"), p.join("z.md")).unwrap();
    assert!(dirty(&[]) && dirty(&["z.md"]));
    std::fs::rename(p.join("z.md"), p.join("a.md")).unwrap();
    assert!(!dirty(&["a.md"]));
    for f in ["s/.gitignore", "s/tyr-model.yaml", ".tyrignore"] {
        put(&p, f, "items: []\n");
        assert!(dirty(&["a.md"]), "{f}");
        gone(f);
    }
    // The model itself, taken out of the repository.
    git(&p, &["rm", "-q", "--cached", "tyr-model.yaml"]);
    git(&p, &["commit", "-qm", "no model"]);
    assert!(dirty(&[]), "the model");
    git(&p, &["add", "tyr-model.yaml"]);
    git(&p, &["commit", "-qm", "model"]);
    assert!(!dirty(&["a.md"]));

    // A submodule's files are read as the project's: one in no commit of it counts.
    let sub = d.path().join("sub");
    put(&sub, "x.md", "one\n");
    git(&sub, &["init", "-q"]);
    git(&sub, &["add", "-A"]);
    git(&sub, &["commit", "-qm", "sub"]);
    let from = crate::vcs::testing::file_url(&sub);
    git(
        &p,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &from,
            "sub",
        ],
    );
    git(&p, &["commit", "-qm", "with it"]);
    assert!(!dirty(&["a.md"]));
    put(&p, "sub/y.md", "text\n");
    // The one with a tag that is added there doesn't make the other one count.
    assert!(!dirty(&["a.md", "sub/x.md"]));
    assert!(dirty(&["a.md", "sub/x.md", "sub/y.md"]));
    gone("sub/y.md");
    // These take files of the submodule out of the scan: what it holds is not all read.
    for f in ["sub/.tyrignore", "sub/tyr-model.yaml"] {
        put(&p, f, "x.md\n");
        assert!(dirty(&["a.md"]), "{f}");
        gone(f);
    }
    assert!(!dirty(&["a.md", "sub/x.md"]));
}

/// <tyr-item id="54d25a2c-a5da-48cb-99a5-3a0d536952af" type="unittest">
/// The history of a folder that is gone, or another by now, is read by its place in the work tree: its
/// files, what changed between two commits, its commits and a copy written out, each named from that
/// folder, and nothing of what stands there now. A place is told without following a link below the
/// top; outside of the work tree there is none.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn a_folder_that_is_gone_has_its_history() {
    let Some((_d, p, model, g)) = project(&[("deep/a.md", "one\n")]) else {
        return;
    };
    let top = p.parent().unwrap();
    put(&p, "deep/a.md", "two\n");
    git(&p, &["commit", "-qam", "two"]);
    let (_, place) = g.place(&p.join("deep")).unwrap();
    assert_eq!(place, "p/deep");
    assert_eq!(g.place(top).unwrap().1, "");
    assert_eq!(g.place(&p.join("never")).unwrap().1, "p/never");
    assert_eq!(g.place(top.parent().unwrap()), None);
    let (head, here) = (g.commit("HEAD").unwrap(), g.repository());

    let read = |place: &str, file: &str| {
        let held = Git::held(top, place).unwrap().unwrap();
        assert_eq!(held.repository(), here);
        assert_eq!(held.held_in(), Some(top));
        assert_eq!(
            held.read_at(Some("HEAD~1"), file).unwrap().unwrap(),
            "one\n"
        );
        assert!(held.files_at(&head).unwrap().unwrap().contains(file));
        let changes = (held.changed("HEAD~1", Some("HEAD"), &Reads::new(&model, &[]))).unwrap();
        let paths: Vec<&str> = changes.iter().map(|c| c.path.as_str()).collect();
        assert_eq!(paths, [file]);
        assert_eq!(held.show("HEAD").unwrap().files[0].path, file);
        assert_eq!(held.history(&[file.to_string()]).unwrap().count(), 2);
        let out = crate::store::Scratch::new("tyr-test").unwrap();
        let root = held.export(&head, out.path()).unwrap();
        assert_eq!(std::fs::read_to_string(root.join(file)).unwrap(), "two\n");
    };
    std::fs::remove_dir_all(&p).unwrap();
    read("p", "deep/a.md");
    read("p/deep", "a.md");
    // Another repository there.
    put(&p.join("deep"), "a.md", "other\n");
    git(&p.join("deep"), &["init", "-q"]);
    read("p/deep", "a.md");
    #[cfg(unix)]
    {
        std::fs::remove_dir_all(&p).unwrap();
        std::os::unix::fs::symlink("/", &p).unwrap();
        let (_, place) = Git::open(top).unwrap().place(&p.join("deep")).unwrap();
        assert_eq!(place, "p/deep");
        read("p/deep", "a.md");
    }
}
