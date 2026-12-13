//! The change cases of `validation/cases` (`report-change-NAME`): a base version in
//! `base/` and the head beside it. Their history is built when they run: the base is
//! committed in a new git repository, the head laid over it, and this binary gives
//! `report --base HEAD` and `report --since HEAD` there. Without git they are not run.

use std::path::Path;

use anyhow::{Context, Result, anyhow};
use serde_json::{Value, json};

use super::{Case, Env, built::NOT_RUN, differences, normalised, pinned, report_command, roots};

/// The start of a change case's name.
pub(super) const PREFIX: &str = "report-change-";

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

/// Every string in `v` with `commit`, whole or its first 12 characters, written `<base>`.
fn with_commit(v: &mut Value, commit: &str) {
    match v {
        Value::String(s) if commit.len() >= 12 && s.contains(&commit[..12]) => {
            *s = s.replace(commit, "<base>").replace(&commit[..12], "<base>");
        }
        Value::Array(a) => a.iter_mut().for_each(|v| with_commit(v, commit)),
        Value::Object(o) => o.values_mut().for_each(|v| with_commit(v, commit)),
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
        with_commit(&mut out.value, &commit);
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
