//! The cases `tyr self-test` builds at run time, since they cannot be committed: paths
//! the scan cannot read, symbolic links, a tree of a thousand files, a review of a text
//! that changed after it was read, a change that git was told not to look at, and what a merge
//! did not keep. Each is an item `run-time/NAME` of `validation/cases.md`; a case a system cannot build (symbolic links
//! on Windows, permissions that deny nothing to root) is not run there, and says why.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::Env;

/// The start of the error of a case that cannot be built here, before the reason.
pub(super) const NOT_RUN: &str = "not run: ";

/// A case built at run time: how it is made, and what its reports must say.
pub(super) struct Built {
    pub name: &'static str,
    /// Makes the case in a directory: the project's root.
    build: fn(&Env, &Path) -> Result<PathBuf, String>,
    /// What is wrong with the reports (`check`, `coverage`, `info`) and exit statuses.
    check: fn(&Value, &[i32]) -> Vec<String>,
}

/// Every case built at run time.
pub(super) fn all() -> Vec<Built> {
    vec![
        Built {
            name: "scale",
            build: scale,
            check: scale_reports,
        },
        Built {
            name: "symbolic-links",
            build: links,
            check: links_reports,
        },
        Built {
            name: "unreadable",
            build: unreadable,
            check: unreadable_reports,
        },
        Built {
            name: "review-as-read",
            build: review_as_read,
            check: review_as_read_reports,
        },
        Built {
            name: "review-group-changed",
            build: review_group_changed,
            check: review_group_changed_reports,
        },
        Built {
            name: "review-undone",
            build: review_undone,
            check: review_undone_reports,
        },
        Built {
            name: "hidden-changes",
            build: hidden_changes,
            check: hidden_changes_reports,
        },
        Built {
            name: "merge-not-kept",
            build: merge_not_kept,
            check: merge_not_kept_reports,
        },
        Built {
            name: "report-change-later",
            build: report_change_later,
            check: report_change_later_reports,
        },
    ]
}

impl Built {
    /// Build the case in `dir` and run it: what is wrong, and the reports as given; or
    /// why it was not run ([`NOT_RUN`]).
    pub(super) fn run(&self, env: &Env, dir: &Path) -> Result<(Vec<String>, Value), String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let root = (self.build)(env, dir)?;
        let (got, codes) = super::reports(env, &root, &[], super::Review::No, false)
            .map_err(|e| format!("{e:#}"))?;
        let wrong = (self.check)(&got, &codes);
        Ok((wrong, json!({"reports": got, "codes": codes})))
    }
}

const MODEL: &str = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n";

/// A file holding one item of the id ending in `n`.
fn item(n: usize) -> String {
    format!("<tyr-item id=\"aaaaaaaa-0000-4000-8000-{n:012}\" type=\"req\">\nText.\n</tyr-item>\n")
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// What differs from the counts, diagnostics and exit statuses wanted: `items` of check
/// and info, the check's diagnostics as `file:line:col severity code`, the statuses of
/// check, coverage and info.
fn wanted(
    got: &Value,
    codes: &[i32],
    items: u64,
    diagnostics: &[&str],
    want: [i32; 3],
) -> Vec<String> {
    let mut wrong = Vec::new();
    for report in ["check", "info"] {
        if got[report]["items"].as_u64() != Some(items) {
            wrong.push(format!(
                "{report}: {} items, expected {items}",
                got[report]["items"]
            ));
        }
    }
    let given: Vec<String> = (got["check"]["diagnostics"].as_array().into_iter().flatten())
        .map(|d| {
            format!(
                "{}:{}:{} {} {}",
                d["file"].as_str().unwrap_or(""),
                d["line"],
                d["col"],
                d["severity"].as_str().unwrap_or(""),
                d["code"].as_str().unwrap_or("")
            )
        })
        .collect();
    if given != diagnostics {
        wrong.push(format!(
            "check: diagnostics {given:?}, expected {diagnostics:?}"
        ));
    }
    for ((name, have), want) in ["check", "coverage", "info"].iter().zip(codes).zip(want) {
        if *have != want {
            wrong.push(format!("{name}: exit status {have}, expected {want}"));
        }
    }
    wrong
}

/// A thousand files in a tree forty directories deep, one item each, every hundredth
/// with its extension in upper case (`.MD`).
fn scale(_: &Env, dir: &Path) -> Result<PathBuf, String> {
    write(&dir.join("tyr-model.yaml"), MODEL)?;
    // Each level `d`: forty of them stay well within Windows' 260 characters.
    let mut path = dir.to_path_buf();
    for n in 0..1000 {
        if n % 25 == 0 {
            path.push("d");
        }
        let ext = if n % 100 == 50 { "MD" } else { "md" };
        write(&path.join(format!("f{n}.{ext}")), &item(n))?;
    }
    Ok(dir.to_path_buf())
}

fn scale_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 1000, &[], [0, 0, 0])
}

/// Three files with an item each, and a symbolic link to a file and one to a directory
/// outside the project, each holding an item: neither followed.
fn links(_: &Env, dir: &Path) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        let project = dir.join("project");
        write(&project.join("tyr-model.yaml"), MODEL)?;
        write(&project.join("a.md"), &item(1))?;
        write(&project.join("b.md"), &item(2))?;
        write(&project.join("src/c.md"), &item(3))?;
        write(&dir.join("outside/d.md"), &item(4))?;
        write(&dir.join("outside.md"), &item(5))?;
        let link = |from: &Path, to: &Path| {
            std::os::unix::fs::symlink(from, to)
                .map_err(|e| format!("cannot link {}: {e}", to.display()))
        };
        link(&dir.join("outside.md"), &project.join("link.md"))?;
        link(&dir.join("outside"), &project.join("linked"))?;
        Ok(project)
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Err(format!(
            "{NOT_RUN}symbolic links need a privilege on this system"
        ))
    }
}

fn links_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 3, &[], [0, 0, 0])
}

/// Three files with an item each, one of them unreadable, and a directory the walk
/// cannot enter: each an `unreadable` error at its path's first line.
fn unreadable(_: &Env, dir: &Path) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        write(&dir.join("tyr-model.yaml"), MODEL)?;
        write(&dir.join("a.md"), &item(1))?;
        write(&dir.join("b.md"), &item(2))?;
        write(&dir.join("src/c.md"), &item(3))?;
        let mode = |p: &str, m: u32| {
            std::fs::set_permissions(dir.join(p), std::fs::Permissions::from_mode(m))
                .map_err(|e| format!("cannot change the permissions of {p}: {e}"))
        };
        mode("b.md", 0o000)?;
        mode("src", 0o000)?;
        if std::fs::read(dir.join("b.md")).is_ok() {
            return Err(format!(
                concat!(
                    "{}permissions deny nothing to this user (root?): run the self-test ",
                    "as an ordinary user, as the release's results were made"
                ),
                NOT_RUN
            ));
        }
        Ok(dir.to_path_buf())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Err(format!(
            "{NOT_RUN}files are not made unreadable by their mode on this system"
        ))
    }
}

/// Paths the scan cannot read are errors, so the check fails; coverage and info report
/// as usual.
fn unreadable_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    let mut wrong = wanted(
        got,
        codes,
        1,
        &["b.md:1:1 error unreadable", "src:1:1 error unreadable"],
        [1, 0, 0],
    );
    if got["check"]["ok"] != json!(false) {
        wrong.push("check: ok is not false".into());
    }
    wrong
}

const REVIEWED: &str = concat!(
    "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
    "links:\n  - {name: refines, from: req, to: req, review: true}\n",
);

/// Two items, each with a reviewed link to an item that changed since, reviewed again with
/// the hash of the text read (`review --expected`): the first target changes once more after
/// it was read, the second does not.
fn review_as_read(env: &Env, dir: &Path) -> Result<PathBuf, String> {
    let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        env.run(dir, &args).map_err(|e| format!("{e:#}"))
    };
    let targets = |first: &str, second: &str| {
        let (a, b) = (item(1), item(2));
        let text = a.replace("Text.", first) + &b.replace("Text.", second);
        write(&dir.join("targets.md"), &text)
    };
    write(&dir.join("tyr-model.yaml"), REVIEWED)?;
    targets("Within 5 s.", "Within 5 s.")?;
    for (n, file) in [(1, "a.md"), (2, "b.md")] {
        let link = format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(n));
        let source = item(n + 2).replace("</tyr-item>", &format!("{link}</tyr-item>"));
        write(&dir.join(file), &source)?;
    }
    if run(&["review", "."])?.code != 0 {
        return Err("the links could not be reviewed at first".into());
    }
    targets("Within 6 s.", "Within 6 s.")?;
    let mut read = Vec::new();
    for n in [1, 2] {
        let shown = run(&["show", &id(n)])?.value;
        read.push(shown["hash"].as_str().unwrap_or("").to_string());
    }
    targets("Within 60 s, or never.", "Within 6 s.")?;
    for (n, want) in [(1, 2), (2, 0)] {
        let (from, to) = (id(n + 2), id(n));
        let args = ["review", &from, "--to", &to, "--expected", &read[n - 1]];
        let code = run(&args)?.code;
        if code != want {
            return Err(format!(
                "review --expected of target {n}: exit status {code}, expected {want}"
            ));
        }
    }
    Ok(dir.to_path_buf())
}

/// The link whose target changed after it was read is suspect still, the other reviewed.
fn review_as_read_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 4, &["a.md:3:1 warning suspect-link"], [0, 0, 0])
}

/// Two links reviewed and committed twice, the second time after their targets changed; the
/// second review of the first link is then taken back.
fn review_undone(env: &Env, dir: &Path) -> Result<PathBuf, String> {
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        env.run(dir, &args).map_err(|e| format!("{e:#}"))
    };
    let git = |args: &[&str]| super::change::git(dir, args).map_err(|e| format!("{e:#}"));
    let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    write(
        &dir.join("tyr-model.yaml"),
        &format!("vcs: git\n{REVIEWED}"),
    )?;
    for (n, file) in [(1, "a.md"), (2, "b.md")] {
        let link = format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(n));
        let source = item(n + 2).replace("</tyr-item>", &format!("{link}</tyr-item>"));
        write(&dir.join(file), &source)?;
    }
    git(&["init", "-q"])?;
    for text in ["Within 5 s.", "Within 60 s."] {
        let targets = item(1) + &item(2);
        write(&dir.join("targets.md"), &targets.replace("Text.", text))?;
        if run(&["review", "."])?.code != 0 {
            return Err(format!("the links could not be reviewed for '{text}'"));
        }
        git(&["add", "-A"])?;
        git(&["commit", "-qm", "reviewed"])?;
    }
    let done = run(&["review", &id(3), "--to", &id(1), "--undo"])?;
    match (done.code, done.value["links"][0]["state"].as_str()) {
        (0, Some("suspect")) => Ok(dir.to_path_buf()),
        (code, state) => Err(format!(
            "review --undo: exit status {code} and the link {}, expected 0 and suspect",
            state.unwrap_or("not named")
        )),
    }
}

/// The link whose review was taken back is suspect, the other reviewed.
fn review_undone_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 4, &["a.md:3:1 warning suspect-link"], [0, 0, 0])
}

/// Three reviewed links whose targets had a value renamed in the model, their group listed; the
/// text of the second target then changes. The group is confirmed as it was listed, which is
/// refused, and as it is listed again.
fn review_group_changed(env: &Env, dir: &Path) -> Result<PathBuf, String> {
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        env.run(dir, &args).map_err(|e| format!("{e:#}"))
    };
    let git = |args: &[&str]| super::change::git(dir, args).map_err(|e| format!("{e:#}"));
    let project = |value: &str, second: &str| {
        let field = format!(
            "    fields:\n      - {{name: priority, type: {{type: enum, values: [{value}, low]}}}}\n"
        );
        let model = REVIEWED.replacen("- name: req\n", &format!("- name: req\n{field}"), 1);
        write(&dir.join("tyr-model.yaml"), &format!("vcs: git\n{model}"))?;
        let targets: String = (1..=3)
            .map(|n| {
                let of = format!("type=\"req\" priority=\"{value}\"");
                let text = if n == 2 { second } else { "Within 5 s." };
                item(n).replace("type=\"req\"", &of).replace("Text.", text)
            })
            .collect();
        write(&dir.join("targets.md"), &targets)
    };
    git(&["init", "-q"])?;
    project("high", "Within 5 s.")?;
    for (n, file) in [(1, "a.md"), (2, "b.md"), (3, "c.md")] {
        let target = format!("aaaaaaaa-0000-4000-8000-{n:012}");
        let link = format!("<tyr-link type=\"refines\" target=\"{target}\"/>\n");
        let source = item(n + 3).replace("</tyr-item>", &format!("{link}</tyr-item>"));
        write(&dir.join(file), &source)?;
    }
    if run(&["review", "."])?.code != 0 {
        return Err("the links could not be reviewed at first".into());
    }
    git(&["add", "-A"])?;
    git(&["commit", "-qm", "reviewed"])?;
    project("essential", "Within 5 s.")?;
    let group = |links: u64| -> Result<String, String> {
        let listed = run(&["review", "--list"])?.value;
        match listed["groups"].as_array().map(Vec::as_slice) {
            Some([g]) if g["links"].as_u64() == Some(links) => {
                Ok(g["group"].as_str().unwrap_or("").to_string())
            }
            _ => Err(format!(
                "review --list: expected one group of {links} links, got {}",
                listed["groups"]
            )),
        }
    };
    let read = group(3)?;
    project("essential", "Within 50 s.")?;
    for (id, want) in [(read, 2), (group(2)?, 0)] {
        let code = run(&["review", "--group", &id])?.code;
        if code != want {
            return Err(format!(
                "review --group: exit status {code}, expected {want}"
            ));
        }
        if want == 2 {
            // Nothing is marked by the one refused.
            group(2)?;
        }
    }
    Ok(dir.to_path_buf())
}

/// The link whose target changed after the group was listed is suspect still.
fn review_group_changed_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 6, &["b.md:3:1 warning suspect-link"], [0, 0, 0])
}

/// What [`hidden_changes`] adds to [`MODEL`].
const RUNS: &str = concat!(
    "  - name: test\nlinks:\n  - {name: verifies, from: test, to: req}\n",
    "event_sources:\n  - name: run\n    default_event: result\n",
    "    fields: [{name: commit, type: string, role: commit}]\n",
    "events:\n  - name: result\n    targets: [test]\n",
    "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
    "    outcome: {field: status, pass: [passed], fail: [failed], through: [verifies]}\n",
);

/// Two requirements with a test of each and a run on the first commit in which both passed;
/// the first one's file marked `assume-unchanged`, a third requirement's left out of the work
/// tree as a sparse checkout does it. Looked at so, and after the first one changed.
fn hidden_changes(env: &Env, dir: &Path) -> Result<PathBuf, String> {
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        env.run(dir, &args).map_err(|e| format!("{e:#}"))
    };
    let git = |args: &[&str]| super::change::git(dir, args).map_err(|e| format!("{e:#}"));
    git(&["init", "-q"])?;
    write(
        &dir.join("tyr-model.yaml"),
        &format!("vcs: git\n{MODEL}{RUNS}"),
    )?;
    write(&dir.join(".gitignore"), "run.log\n")?;
    for (n, file) in [(1, "a.md"), (2, "b.md"), (3, "c.md")] {
        write(&dir.join(file), &item(n))?;
        if n < 3 {
            let link = format!(
                "<tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-{n:012}\"/>\n</tyr-item>"
            );
            let test = item(n + 3).replace("type=\"req\"", "type=\"test\"");
            let test = test.replace("</tyr-item>", &link);
            write(&dir.join(format!("test-{n}.md")), &test)?;
        }
    }
    let commit = |what: &str| git(&["add", "-A"]).and_then(|_| git(&["commit", "-qm", what]));
    commit("tested")?;
    let events: String = [4, 5]
        .map(|n| {
            format!("<tyr-event target=\"aaaaaaaa-0000-4000-8000-{n:012}\" status=\"passed\"/>\n")
        })
        .concat();
    let first = git(&["rev-parse", "HEAD"])?;
    let source = format!(
        "<tyr-event-source type=\"run\" commit=\"{first}\">\n{events}</tyr-event-source>\n"
    );
    write(&dir.join("run.log"), &source)?;
    write(&dir.join("notes.txt"), "No requirement.\n")?;
    commit("later")?;
    git(&["update-index", "--assume-unchanged", "a.md"])?;
    git(&["update-index", "--skip-worktree", "c.md"])?;
    std::fs::remove_file(dir.join("c.md")).map_err(|e| format!("cannot remove c.md: {e}"))?;

    let left_out =
        "1 file of the project is left out of this sparse checkout: items in it are not judged";
    for (status, changed) in [("pass", json!([])), ("outdated_pass", json!(["modified"]))] {
        if status != "pass" {
            write(&dir.join("a.md"), &item(1).replace("Text.", "Another."))?;
        }
        let events = run(&["events", "run.log"])?.value;
        let through = &events["types"][0]["through"][0]["items"];
        let of = [&through[0]["status"], &through[1]["status"]];
        if of != [status, "pass"] {
            return Err(format!("events: {of:?}, expected {status} and pass"));
        }
        let notes = events["notes"].as_array();
        if !notes.is_some_and(|n| n.iter().any(|n| n == left_out)) {
            return Err(format!(
                "events: no note of the file left out: {}",
                events["notes"]
            ));
        }
        let report = run(&["report", "--base", "HEAD"])?.value;
        let rows = report["changed"]["rows"].as_array();
        let got: Vec<&Value> = rows.into_iter().flatten().map(|r| &r["change"]).collect();
        if json!(got) != changed {
            return Err(format!("report --base HEAD: {got:?}, expected {changed}"));
        }
        let vcs = &report["manifest"]["vcs"];
        let dirty = status != "pass";
        if vcs["dirty"].as_bool().unwrap_or(false) != dirty || vcs["left_out"] != 1 {
            return Err(format!("report: the state of the project is {vcs}"));
        }
    }
    Ok(dir.to_path_buf())
}

/// The project itself is sound: what is there is counted.
fn hidden_changes_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 4, &[], [0, 0, 0])
}

/// Three merges of two branches: one that keeps both changes, one with one side whole, and one
/// without a conflict that leaves an item obsolete whose text the other branch had changed.
/// Of each, what `diff --commit` says it did not keep, the branches told by their names.
fn merge_not_kept(env: &Env, dir: &Path) -> Result<PathBuf, String> {
    let git = |args: &[&str]| super::change::git(dir, args).map_err(|e| format!("{e:#}"));
    git(&["init", "-q"])?;
    write(&dir.join("tyr-model.yaml"), &format!("vcs: git\n{MODEL}"))?;
    // The text apart from the tag, or git takes the two changes for a conflict.
    let apart = |n: usize| item(n).replace("Text.", "\n\nText.");
    for (n, file) in [(1, "a.md"), (2, "b.md")] {
        write(&dir.join(file), &apart(n))?;
    }
    let commit = |what: &str| {
        git(&["add", "-A"]).and_then(|_| git(&["commit", "-q", "--allow-empty", "-m", what]))
    };
    commit("first")?;
    git(&["branch", "-M", "first"])?;
    let on = |branch: &str, file: &str, text: &str| {
        git(&["switch", "-q", "-c", branch, "first"])?;
        write(&dir.join(file), text)?;
        commit(branch)
    };
    on("reworded", "a.md", &apart(1).replace("Text.", "Another."))?;
    let retired = apart(1).replace("type=\"req\"", "type=\"req\" obsolete=\"true\"");
    on("retired", "a.md", &retired)?;
    on("kept", "b.md", &apart(2).replace("Text.", "Another."))?;
    let by = git(&["rev-parse", "reworded"])?;
    let first = "aaaaaaaa-0000-4000-8000-000000000001";
    for (branch, how, want) in [
        ("kept", &["--no-ff"][..], Value::Null),
        (
            "kept",
            &["-s", "ours"],
            json!({"lost": [by, "changed", ["text"], first]}),
        ),
        ("retired", &["--no-ff"], json!({"retired": [[by], first]})),
    ] {
        git(&["switch", "-q", "--detach", branch])?;
        let merge = [&["merge", "-q", "-m", "merge"], how, &["reworded"]].concat();
        git(&merge)?;
        let args = ["diff", "--commit", "HEAD"].map(str::to_string);
        let got = env.run(dir, &args).map_err(|e| format!("{e:#}"))?.value;
        let n = &got["not_kept"];
        let (lost, item) = (&n["sides"][0], &n["sides"][0]["items"][0]);
        let retired = &n["retired"][0];
        let told = match (n.is_null(), lost.is_null()) {
            (true, _) => Value::Null,
            (_, false) => {
                json!({"lost": [lost["commit"], item["change"], item["parts"], item["item"]["id"]]})
            }
            _ => json!({"retired": [retired["changed_by"], retired["item"]["id"]]}),
        };
        if told != want {
            return Err(format!(
                "diff --commit of {branch} {how:?}: {n}, expected {want}"
            ));
        }
    }
    // The merge that dropped the change once more: what `check` counts there.
    git(&["switch", "-q", "--detach", "kept"])?;
    git(&["merge", "-q", "-m", "merge", "-s", "ours", "reworded"])?;
    Ok(dir.to_path_buf())
}

/// The merge that dropped a change is a sound project: that is why the loss is told apart.
fn merge_not_kept_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 2, &[], [0, 0, 0])
}

/// Two items refer to a requirement that changes between the versions A and B. Afterwards one of
/// them is deleted and the link of the other reviewed: the report between A and B says what it
/// said, and the one up to the working tree doesn't.
fn report_change_later(env: &Env, dir: &Path) -> Result<PathBuf, String> {
    let run = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        env.run(dir, &args).map_err(|e| format!("{e:#}"))
    };
    let git = |args: &[&str]| super::change::git(dir, args).map_err(|e| format!("{e:#}"));
    let commit = |tag: &str| {
        git(&["add", "-A"])?;
        git(&["commit", "-qm", tag])?;
        git(&["tag", tag])
    };
    let id = |n: usize| format!("aaaaaaaa-0000-4000-8000-{n:012}");
    let report = |args: &[&str]| -> Result<Value, String> {
        let mut value = run(&[&["report", "--base", "A"], args].concat())?.value;
        // It names the commit of the working tree.
        value["manifest"] = Value::Null;
        Ok(value)
    };
    // Each item affected, and how it is marked.
    let affected = |report: &Value| -> Value {
        (report["impact"]["affected"]["rows"].as_array().into_iter())
            .flatten()
            .map(|a| json!([a["item"]["id"], a["review"], a["reviewed"]]))
            .collect()
    };
    let model = format!("vcs: git\n{REVIEWED}");
    write(&dir.join("tyr-model.yaml"), &model)?;
    write(&dir.join("target.md"), &item(1))?;
    for (n, file) in [(2, "a.md"), (3, "b.md")] {
        let link = format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(1));
        let source = item(n).replace("</tyr-item>", &format!("{link}</tyr-item>"));
        write(&dir.join(file), &source)?;
    }
    git(&["init", "-q"])?;
    run(&["review", "."])?;
    commit("A")?;
    write(&dir.join("target.md"), &item(1).replace("Text.", "Other."))?;
    commit("B")?;
    let to_b = ["--head", "B"];
    let (then, before) = (report(&to_b)?, report(&[])?);
    let want = json!([[id(2), "suspect", null], [id(3), "suspect", null]]);
    if affected(&then) != want || affected(&before) != want {
        let (b, now) = (affected(&then), affected(&before));
        return Err(format!(
            "report at B: affected {b} and {now}, expected {want}"
        ));
    }

    std::fs::remove_file(dir.join("a.md")).map_err(|e| format!("cannot remove a.md: {e}"))?;
    run(&["review", "."])?;
    commit("C")?;
    let later = report(&to_b)?;
    if later != then {
        return Err(format!(
            "report from A to B, made again after B: affected {}, expected {want}, and every other \
             part as before",
            affected(&later)
        ));
    }
    let now = affected(&report(&[])?);
    let want = json!([[id(3), null, true]]);
    if now != want {
        return Err(format!("report from A: affected {now}, expected {want}"));
    }
    Ok(dir.to_path_buf())
}

/// What is left is sound: one item and the one that refers to it.
fn report_change_later_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 2, &[], [0, 0, 0])
}

/// Make what a case made unreadable readable again, so that it can be removed.
pub(super) fn restore(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = dir.symlink_metadata() else {
            return;
        };
        if !meta.is_dir() {
            if meta.is_file() && meta.permissions().mode() & 0o600 != 0o600 {
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o644));
            }
            return;
        }
        if meta.permissions().mode() & 0o700 != 0o700 {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
        }
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            restore(&e.path());
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}
