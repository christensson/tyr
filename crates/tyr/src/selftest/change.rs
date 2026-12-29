//! The change cases of `validation/cases` (`report-change-NAME`): a base version in
//! `base/` and the head beside it. Their history is built when they run: the base is
//! committed in a new git repository, the head laid over it, and this binary gives
//! `report --base HEAD` and `report --since HEAD` there. Of a run made on another commit
//! (`events-change-NAME`) `base/` is the version the run names, tagged `v1.0`: the head is
//! committed too, and this binary gives `events` and `report --events`. Of links reviewed in an earlier version
//! (`review-NAME`) it gives `review --list`. Without git they are not run.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use super::{
    Case, Env, built::NOT_RUN, commands, differences, normalised, pinned, report_command, roots,
};

/// The start of a change case's name.
const PREFIX: &str = "report-change-";

/// The start of the name of a case of a run made on another commit.
const EVENTS_PREFIX: &str = "events-change-";

/// The start of the name of a case of links reviewed in an earlier version.
const REVIEW_PREFIX: &str = "review-";

/// Whether `case` has a history to build: by its name, and for `review-NAME`, which a team
/// may have named a case of its own, by its `base/` too.
pub(super) fn has_history(case: &Case) -> bool {
    let named = |p: &str| case.name.starts_with(p);
    named(PREFIX)
        || named(EVENTS_PREFIX)
        || named(REVIEW_PREFIX) && case.files.iter().any(|(f, _)| f.starts_with("base/"))
}

/// Run git in `dir` without the user's or the system's configuration, with the same author
/// and dates every time. A git that is not there, or whose `git --version` fails, is no fault
/// of tyr: the case is not run ([`NOT_RUN`]) then, for the reason git gives.
pub(super) fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let o = tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => {
                anyhow!("{NOT_RUN}git is not installed, or not on PATH")
            }
            _ => anyhow!("{NOT_RUN}git cannot be run: {e}"),
        })?;
    if !o.status.success() {
        let said = String::from_utf8_lossy(&o.stderr).trim().to_string();
        if args == ["--version"] {
            let said = match said.is_empty() {
                true => o.status.to_string(),
                false => said,
            };
            return Err(anyhow!("{NOT_RUN}git fails (`git --version`): {said}"));
        }
        git(dir, &["--version"])?;
        return Err(anyhow!("git {}: {said}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

/// Write `files` (path below the case, bytes) into `dir`.
fn write(dir: &Path, files: &[(&str, &[u8])]) -> Result<()> {
    for (file, bytes) in files {
        let path = dir.join(file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        std::fs::write(&path, bytes).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}

/// The time of a commit that recorded a review, wherever `v` names one, written `<date>`:
/// versions of git write it differently.
fn undated(v: &mut Value) {
    if let Some(date) = v.pointer_mut("/reviewed_in/date") {
        *date = json!("<date>");
    }
    match v {
        Value::Array(a) => a.iter_mut().for_each(undated),
        Value::Object(o) => o.values_mut().for_each(undated),
        _ => {}
    }
}

/// Every string in `v` with `commit`, whole or its first 12 characters, written `name`.
fn with_commit(v: &mut Value, commit: &str, name: &str) {
    match v {
        Value::String(s) if commit.len() >= 12 && s.contains(&commit[..12]) => {
            *s = s.replace(commit, name).replace(&commit[..12], name);
        }
        Value::Array(a) => a.iter_mut().for_each(|v| with_commit(v, commit, name)),
        Value::Object(o) => o.values_mut().for_each(|v| with_commit(v, commit, name)),
        _ => {}
    }
}

/// Run the change case `case` in `dir`: what differs from its `expected.json`, and the
/// reports as given.
pub(super) fn run(env: &Env, case: &Case, dir: &Path) -> Result<(Vec<String>, Value)> {
    git(dir, &["--version"])?;
    let (base, head): (Vec<_>, Vec<_>) = (case.files.iter())
        .filter(|(f, _)| f != "expected.json")
        .map(|(f, b)| (f.as_str(), b.as_slice()))
        .partition(|(f, _)| f.starts_with("base/"));
    let base: Vec<(&str, &[u8])> = (base.into_iter())
        .map(|(f, b)| (f.trim_start_matches("base/"), b))
        .collect();
    write(dir, &base)?;
    git(dir, &["init", "-q"])?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-qm", "base"])?;
    let commit = git(dir, &["rev-parse", "HEAD"])?;
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        if e.file_name() == ".git" {
            continue;
        }
        match e.file_type()?.is_dir() {
            true => std::fs::remove_dir_all(e.path())?,
            false => std::fs::remove_file(e.path())?,
        }
    }
    write(dir, &head)?;
    if case.name.starts_with(EVENTS_PREFIX) {
        return run_events(env, case, dir, &commit);
    }
    if case.name.starts_with(REVIEW_PREFIX) {
        return run_review(env, case, dir, &commit);
    }
    // A model that names the base as the version of a project it needs.
    let model = dir.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model)?;
    let written = text.replace("<base>", &commit);
    std::fs::write(&model, &written)?;
    let hash = |t: &str| tyr_core::model::sha256_hex(t.as_bytes());
    let roots = roots(dir);
    let wanted = case.wanted();
    let mut got = serde_json::Map::new();
    let mut wrong = Vec::new();
    let mut codes = Vec::new();
    for (name, flag) in [("report", "--base"), ("since", "--since")] {
        let mut args = report_command(&case.args());
        args.extend([flag.to_string(), "HEAD".to_string()]);
        let mut out = env.run(dir, &args)?;
        pinned(&mut out.value);
        normalised(&mut out.value, &roots);
        with_commit(&mut out.value, &commit, "<base>");
        // The model's own hash follows the commit, which is git's to make.
        if written != text {
            with_commit(&mut out.value, &hash(&written), &hash(&text));
        }
        let want = if wanted[name].get("error").is_some() {
            2
        } else {
            0
        };
        if out.code != want {
            wrong.push(format!("{name}: exit status {}, expected {want}", out.code));
        }
        got.insert(name.to_string(), out.value);
        codes.push(out.code);
    }
    let got = Value::Object(got);
    wrong.splice(0..0, differences(&wanted, &got));
    Ok((wrong, json!({"reports": got, "codes": codes})))
}

/// Run the case `case` of links reviewed in the version committed as `base`, the head's
/// files over it in `dir`; its time is written `<date>`, which versions of git write
/// differently.
fn run_review(env: &Env, case: &Case, dir: &Path, base: &str) -> Result<(Vec<String>, Value)> {
    let wanted = case.wanted();
    let (_, args) = (commands(&case.args(), true)?.into_iter())
        .find(|(name, _)| *name == "review")
        .context("no command that lists the links to review")?;
    let mut out = env.run(dir, &args)?;
    normalised(&mut out.value, &roots(dir));
    with_commit(&mut out.value, base, "<base>");
    for l in out.value["links"].as_array_mut().into_iter().flatten() {
        if let Some(date) = l.pointer_mut("/reviewed_version/date") {
            *date = json!("<date>");
        }
    }
    let waiting = ["links", "skipped"].iter().any(|k| {
        let list = wanted["review"][k].as_array();
        list.is_some_and(|l| !l.is_empty())
    });
    let want = i32::from(waiting && args.iter().any(|a| a == "--strict"));
    let got = json!({"review": out.value});
    let mut wrong = differences(&wanted, &got);
    if out.code != want {
        wrong.push(format!("review: exit status {}, expected {want}", out.code));
    }
    Ok((wrong, json!({"reports": got, "codes": [out.code]})))
}

/// Run the case `case` of a run made on another commit, its history in `dir` up to the
/// head's files: `<base>` in the `.log` files is replaced by `base`, the commit it names, which
/// is tagged `v1.0`, and the head committed; then `<head>` in them by that one, not committed.
fn run_events(env: &Env, case: &Case, dir: &Path, base: &str) -> Result<(Vec<String>, Value)> {
    let args: Vec<String> = (case.args().iter())
        .map(|a| a.replace("<base>", base))
        .collect();
    let name = |what: &str, commit: &str| -> Result<()> {
        let logs = case.files.iter().map(|(f, _)| f);
        for file in logs.filter(|f| f.ends_with(".log") && !f.starts_with("base/")) {
            let path = dir.join(file);
            let text = std::fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?;
            if text.contains(what) {
                std::fs::write(&path, text.replace(what, commit))
                    .with_context(|| format!("cannot write {}", path.display()))?;
            }
        }
        Ok(())
    };
    git(dir, &["tag", "v1.0"])?;
    name("<base>", base)?;
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-qm", "head"])?;
    let head = git(dir, &["rev-parse", "HEAD"])?;
    name("<head>", &head)?;
    let roots = roots(dir);
    let wanted = case.wanted();
    let events = (commands(&args, false)?.into_iter())
        .find(|(name, _)| *name == "events")
        .context("args: a case of a run needs --events")?;
    let mut got = serde_json::Map::new();
    let (mut wrong, mut codes) = (Vec::new(), Vec::new());
    for (name, args) in [events, ("report", report_command(&args))] {
        let mut out = env.run(dir, &args)?;
        pinned(&mut out.value);
        normalised(&mut out.value, &roots);
        undated(&mut out.value);
        with_commit(&mut out.value, base, "<base>");
        with_commit(&mut out.value, &head, "<head>");
        let want = match name {
            "events" if wanted["events"]["ok"] == false => 1,
            _ => 0,
        };
        if out.code != want {
            wrong.push(format!("{name}: exit status {}, expected {want}", out.code));
        }
        got.insert(name.to_string(), out.value);
        codes.push(out.code);
    }
    let got = Value::Object(got);
    wrong.splice(0..0, differences(&wanted, &got));
    Ok((wrong, json!({"reports": got, "codes": codes})))
}
