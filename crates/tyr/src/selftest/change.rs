//! The change cases of `validation/cases` (`report-change-NAME`): a base version in
//! `base/` and the head beside it. Their history is built when they run: the base is
//! committed in a new git repository, the head laid over it, and this binary gives
//! `report --base HEAD` and `report --since HEAD` there. Of a run made on another commit
//! (`events-change-NAME`) `base/` is the version the run names: the head is committed too, and
//! this binary gives `events` and `report --events`. Without git they are not run.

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

/// Whether the case `name` has a history to build.
pub(super) fn has_history(name: &str) -> bool {
    name.starts_with(PREFIX) || name.starts_with(EVENTS_PREFIX)
}

/// Run git in `dir` without the user's or the system's configuration, with the same author
/// and dates every time.
fn git(dir: &Path, args: &[&str]) -> Result<String> {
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
        .map_err(|e| anyhow!("{NOT_RUN}git cannot be run: {e}"))?;
    if !o.status.success() {
        return Err(anyhow!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&o.stderr).trim()
        ));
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

/// Run the case `case` of a run made on another commit, its history in `dir` up to the
/// head's files: `<base>` in the run's files is replaced by `base`, the commit it names, and
/// the head committed.
fn run_events(env: &Env, case: &Case, dir: &Path, base: &str) -> Result<(Vec<String>, Value)> {
    let args = case.args();
    for w in args.windows(2).filter(|w| w[0] == "--events") {
        let path = dir.join(&w[1]);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        std::fs::write(&path, text.replace("<base>", base))
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    git(dir, &["add", "-A"])?;
    git(dir, &["commit", "-qm", "head"])?;
    let head = git(dir, &["rev-parse", "HEAD"])?;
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
