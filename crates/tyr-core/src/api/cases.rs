//! The decision tables of `validation/cases`: a small project per diagnostic code and per
//! coverage rule shape, each with the reports expected of `check`, `coverage`, `info` and
//! `report`.
//!
//! A case is a directory holding its own `tyr-model.yaml` (so tyr's own scan skips it as a
//! nested project) and `expected.json`: `args` (written by hand: `--strict`,
//! `--unscanned`, `--require-externals`, `--type T`, `--rule R`, `--events PATH`,
//! `--query Q`, `--group-by F`, `--head REV`, `--field F` and paths, each operation taking those it
//! knows) and the four reports, compared whole,
//! with `review`, the list of links to review, where the case's model reviews a link
//! type, and `events`, what `events` gives on the files of `--events` (ADR 0044).
//! `TYR_BLESS=1 cargo test -p tyr-core -p tyr --lib cases` rewrites the reports and keeps
//! `args`. Absolute paths are written `<case>`, so the files are the same on every system.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::check::CheckArgs;
use super::coverage::CoverageArgs;
use super::info::InfoArgs;
use super::{Access, Workspace};
use crate::diagnostic::Code;

/// Where the cases are.
pub(crate) fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases")
}

/// The cases, by name.
pub(crate) fn case_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(cases_dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().join("expected.json").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The arguments of the three operations from a case's `args`.
pub(crate) fn parse_args(args: &[String]) -> (CheckArgs, CoverageArgs, InfoArgs) {
    let mut check = CheckArgs::default();
    let mut coverage = CoverageArgs::default();
    let mut paths = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--strict" => check.strict = true,
            "--unscanned" => check.unscanned = true,
            "--require-externals" => check.require_externals = true,
            "--type" => coverage.types.push(it.next().expect("--type T").clone()),
            "--rule" => coverage.rules.push(it.next().expect("--rule R").clone()),
            // The files of a run: `events` and `report` take them (`event_paths`).
            "--events" => {
                it.next().expect("--events PATH");
            }
            // Of `events` alone (`event_query`).
            "--query" => {
                it.next().expect("--query Q");
            }
            // Of `events` and `report` (`fields_of`).
            "--group-by" => {
                it.next().expect("--group-by F");
            }
            // Of `report` alone.
            "--field" => {
                it.next().expect("--field F");
            }
            // Of `events` and `report` (`judged_at`).
            "--head" => {
                it.next().expect("--head REV");
            }
            flag if flag.starts_with('-') => panic!("a case's args do not take {flag}"),
            path => paths.push(path.to_string()),
        }
    }
    check.paths = paths.clone();
    coverage.paths = paths.clone();
    (
        check,
        coverage,
        InfoArgs {
            paths,
            events: event_paths(args),
            ..Default::default()
        },
    )
}

/// The files of a run a case's `args` give (`--events PATH`).
pub(crate) fn event_paths(args: &[String]) -> Vec<String> {
    (args.windows(2))
        .filter(|w| w[0] == "--events")
        .map(|w| w[1].clone())
        .collect()
}

/// The query a case's `args` give `events` (`--query Q`).
fn event_query(args: &[String]) -> Option<String> {
    let k = args.iter().position(|a| a == "--query")?;
    args.get(k + 1).cloned()
}

/// The fields a case's `args` give `flag`: `--group-by F` for `events` and `report`, `--field F`
/// for `report`.
fn fields_of(args: &[String], flag: &str) -> Vec<String> {
    (args.windows(2))
        .filter(|w| w[0] == flag)
        .map(|w| w[1].clone())
        .collect()
}

/// The version a case's `args` have `events` and `report` judge (`--head REV`).
fn judged_at(args: &[String]) -> Option<String> {
    let k = args.iter().position(|a| a == "--head")?;
    args.get(k + 1).cloned()
}

/// Every string in `v` with the case's root, in any of the ways it is written, as
/// `<case>`, and then its separators as `/`.
fn normalised(v: &mut Value, roots: &[String]) {
    match v {
        Value::String(s) => {
            // First in a command, where it may be in quotes, with a `\` doubled (`in_own_directory`).
            for root in roots {
                if let Some(word) = crate::api::projects::dir_word(Path::new(root)).text() {
                    *s = s.replace(&format!("-C {word}"), "-C <case>");
                }
            }
            // Each way: a message may write the root in two of them (the model's path as
            // given, a source's path made absolute).
            if roots.iter().any(|r| s.contains(r.as_str())) {
                for root in roots {
                    *s = s.replace(root.as_str(), "<case>");
                }
                *s = s.replace('\\', "/");
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| normalised(v, roots)),
        Value::Object(o) => o.values_mut().for_each(|v| normalised(v, roots)),
        _ => {}
    }
}

/// The ways a message may write the case's directory: as given, and its real path with
/// and without Windows' `\\?\` prefix; the longest first.
fn roots(dir: &Path, root: Option<&Path>) -> Vec<String> {
    let real = crate::store::canonical(dir).unwrap_or_else(|_| dir.to_path_buf());
    let real = real.to_string_lossy().into_owned();
    let mut all = vec![dir.to_string_lossy().into_owned(), real.clone()];
    all.extend(real.strip_prefix(r"\\?\").map(str::to_string));
    all.extend(root.map(|r| r.to_string_lossy().into_owned()));
    all.sort_by_key(|r| std::cmp::Reverse(r.len()));
    all.dedup();
    all
}

/// What `check`, `coverage` and `info` (and `events`, with `--events`) report on the project
/// at `dir` for `args`.
pub(crate) fn report(dir: &Path, args: &[String]) -> Value {
    let (check, coverage, info) = parse_args(args);
    let mut ws = match Workspace::open(dir, Access::ReadOnly) {
        Ok(ws) => ws,
        Err(e) => {
            let mut v = json!({"open": {"error": e.to_string()}});
            normalised(&mut v, &roots(dir, None));
            return v;
        }
    };
    let roots = roots(dir, Some(&ws.project().model.root));
    let as_value = |r: crate::Result<Value>| r.unwrap_or_else(|e| json!({"error": e.to_string()}));
    let checked = as_value(super::check::run(&mut ws, &check).map(|r| json!(r)));
    let covered = as_value(super::coverage::run(&ws, &coverage).map(|r| json!(r)));
    let counted = super::info::run(&ws, &info);
    if let Ok(r) = &counted {
        assert_same_numbers(&mut ws, &check.paths, r);
    }
    let mut info = as_value(counted.map(|r| json!(r)));
    if let Some(o) = info.as_object_mut() {
        // The time it took, the root (above) and the coverage (in full beside it) aside.
        for k in ["timing", "project", "coverage"] {
            o.remove(k);
        }
    }
    let mut v = json!({"check": checked, "coverage": covered, "info": info});
    // A run's files: what `events` says of them (ADR 0044).
    let events = event_paths(args);
    if !events.is_empty() {
        let a = super::events::EventsArgs {
            paths: events,
            strict: check.strict,
            query: event_query(args),
            group_by: fields_of(args, "--group-by"),
            head: judged_at(args),
            ..Default::default()
        };
        v["events"] = as_value(super::events::run(&ws, &a).map(|r| json!(r)));
    }
    // A model that reviews a link type: the links `tyr review --list` gives too.
    if !ws.project().model.reviewed_types().is_empty() {
        let list = super::review::ReviewArgs {
            list: true,
            ..Default::default()
        };
        v["review"] = as_value(super::review::run(&mut ws, &list).map(|r| json!(r)));
    }
    v["report"] = baseline_report(&ws, args);
    assert_same_run(&v, args);
    normalised(&mut v, &roots);
    v
}

/// `info`'s numbers are those of the commands that show each on its own, on the same paths:
/// a number that differed would be a second truth (SW-CHECK-13).
fn assert_same_numbers(ws: &mut Workspace, paths: &[String], r: &super::info::InfoResult) {
    assert_progress(ws, paths, r);
    let info = &json!(r);
    let scope = super::scope::Scope::resolve(ws, paths).unwrap();
    let check = CheckArgs {
        paths: paths.to_vec(),
        ..Default::default()
    };
    let checked = super::check::run(ws, &check).unwrap();
    let mut counts = json!({"errors": checked.errors, "warnings": checked.warnings});
    let known: usize = checked.known_gaps.iter().map(|g| g.count).sum();
    if known > 0 {
        counts["known_gaps"] = json!(known);
    }
    if checked.only_strict > 0 {
        counts["only_strict"] = json!(checked.only_strict);
    }
    assert_eq!(info["check"], counts, "info and check in {paths:?}");
    if ws.project().model.reviewed_types().is_empty() {
        assert!(info.get("review").is_none(), "{info}");
        return;
    }
    let list = super::review::ReviewArgs {
        list: true,
        ..Default::default()
    };
    let listed = super::review::run(ws, &list).unwrap();
    let count = |state: &str| {
        (listed.links.iter())
            .filter(|l| l.state == state && scope.contains(&l.item.file))
            .count()
    };
    assert_eq!(
        info["review"],
        json!({"suspect": count("suspect"), "unreviewed": count("unreviewed")}),
        "info and review --list in {paths:?}"
    );
}

/// A run counts in `info` as it does in `events` and `report` (SW-CHECK-36): `v` are the
/// reports of a case. Not with `--head`, which `info` does not take.
fn assert_same_run(v: &Value, args: &[String]) {
    // Of the same version, the items decided are the same too.
    if let (None, Some(said)) = (judged_at(args), v["report"].get("verdict")) {
        assert_eq!(v["info"].get("progress"), said.get("progress"));
    }
    if event_paths(args).is_empty() || judged_at(args).is_some() {
        return;
    }
    let (tested, said) = (&v["info"]["tested"], &v["report"]["verdict"]["events"]);
    if v["info"].get("error").is_some() {
        assert!(v["report"].get("error").is_some(), "only info refuses");
        return;
    }
    // `events` alone takes a query, which a case may have refused.
    let events = Some(&v["events"]).filter(|e| e.get("error").is_none());
    for name in ["errors", "warnings", "all_pass"] {
        assert_eq!(tested[name], said[name], "{name}");
        assert!(events.is_none_or(|e| e[name] == tested[name]), "{name}");
    }
    let types = tested["types"].clone();
    for (k, t) in types.as_array().unwrap().iter().enumerate() {
        let without = t.get("without_result").cloned();
        let of = |e: &Value| e["types"][k]["without_result"].get("count").cloned();
        assert!(events.is_none_or(|e| of(e) == without), "{t}");
        let outdated = t.get("pass_outdated").cloned();
        let of = |e: &Value| e["types"][k].get("pass_outdated").cloned();
        assert!(events.is_none_or(|e| of(e) == outdated), "{t}");
        // So the passes over a link with no review recorded, or younger than the run, by link.
        for name in ["pass_unreviewed", "pass_younger"] {
            let of = |e: &Value| -> serde_json::Map<String, Value> {
                (e["types"][k]["through"].as_array().into_iter().flatten())
                    .filter_map(|x| Some((x["link"].as_str()?.into(), x.get(name)?.clone())))
                    .collect()
            };
            let counted =
                (t.get(name)).map_or(Default::default(), |u| u.as_object().unwrap().clone());
            assert!(events.is_none_or(|e| of(e) == counted), "{t}");
        }
    }
    assert_eq!(types, said["types"]);
}

/// The items counted as decided are those `tyr list` finds: each number of the `Decided` line
/// is as many as the query it opens Search with lists on the same paths, and an entry's counts
/// add up to its total (SW-CHECK-35). The `Linked` line's are `coverage`'s.
fn assert_progress(ws: &Workspace, paths: &[String], r: &super::info::InfoResult) {
    use super::how_far::{Kind, Open};
    for p in &r.progress {
        let values: usize = p.values.iter().map(|v| v.count).sum();
        assert_eq!(values + p.unset + p.invalid, p.total, "{p:?}");
        let done = p.values.iter().filter(|v| v.done).map(|v| v.count);
        assert_eq!(done.sum::<usize>(), p.done, "{p:?}");
    }
    for line in r.how_far.lines.iter().filter(|l| l.kind == Kind::Decided) {
        for part in line.rows.iter().flat_map(|r| &r.parts) {
            let Some(Open::Search(query)) = &part.open else {
                assert!(part.text.starts_with("0 "), "{part:?}");
                continue;
            };
            let list = super::list::ListArgs {
                query: Some(query.clone()),
                paths: paths.to_vec(),
                count: true,
                ..Default::default()
            };
            let n = super::list::list(ws, &list).unwrap().count.unwrap();
            let said = (part.text.split([' ', ':'])).find_map(|w| w.parse::<usize>().ok());
            assert_eq!(said, Some(n), "{part:?}");
        }
    }
    let coverage = CoverageArgs {
        paths: paths.to_vec(),
        summary: true,
        ..Default::default()
    };
    let coverage = super::coverage::run(ws, &coverage).unwrap();
    assert_eq!(json!(r.coverage), json!(coverage.rules), "in {paths:?}");
}

/// The report's arguments from a case's `args`: `--strict` and the paths; the others are
/// `check`'s and `coverage`'s alone.
pub(crate) fn report_args(args: &[String]) -> super::report::ReportArgs {
    let (check, _, _) = parse_args(args);
    super::report::ReportArgs {
        strict: check.strict,
        paths: check.paths,
        events: event_paths(args),
        group_by: fields_of(args, "--group-by"),
        fields: fields_of(args, "--field"),
        head: judged_at(args),
        ..Default::default()
    }
}

/// `report` as a case pins it: tyr's version and build left out of the manifest, which
/// change with every release. Its page says what its Markdown says.
fn pinned_report(r: crate::Result<super::report::ReportResult>) -> Value {
    if let Ok(r) = &r {
        crate::written::html::tests::assert_same_words(r);
    }
    let mut v = r.map_or_else(|e| json!({"error": e.to_string()}), |r| json!(r));
    if let Some(m) = v.get_mut("manifest").and_then(Value::as_object_mut) {
        m.remove("tyr");
        m.remove("build");
    }
    v
}

fn baseline_report(ws: &Workspace, args: &[String]) -> Value {
    pinned_report(super::report::report(ws, &report_args(args)))
}

/// The cases of a change report: `report-change-NAME`, the base version in `base/` and
/// the head beside it.
pub(crate) const CHANGE_PREFIX: &str = "report-change-";

/// The cases of a run made on another commit: `events-change-NAME`, the version the run was
/// made on in `base/` and the last commit beside it, with the run's files.
pub(crate) const EVENTS_CHANGE_PREFIX: &str = "events-change-";

/// The cases of links reviewed in an earlier version: `review-NAME`, that version in
/// `base/` and the head beside it.
pub(crate) const REVIEW_PREFIX: &str = "review-";

/// Run git in `dir` as the cases build their history: no configuration of the user's,
/// the same author and dates every time.
fn git(dir: &Path, args: &[&str]) -> std::result::Result<String, String> {
    let o = crate::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .env("GIT_AUTHOR_DATE", "2026-01-01T00:00:00Z")
        .env("GIT_COMMITTER_DATE", "2026-01-01T00:00:00Z")
        .output()
        .map_err(|e| format!("git: {e}"))?;
    match o.status.success() {
        true => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
        false => Err(format!(
            "git {args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        )),
    }
}

/// `base/` of the change case at `dir` committed in a new repository at `work`, and the head
/// laid over it, uncommitted; the base's commit.
fn change_history(dir: &Path, work: &Path) -> std::result::Result<String, String> {
    copy_dir(&dir.join("base"), work);
    git(work, &["init", "-q"])?;
    git(work, &["add", "-A"])?;
    git(work, &["commit", "-qm", "base"])?;
    let commit = git(work, &["rev-parse", "HEAD"])?;
    for e in std::fs::read_dir(work).unwrap() {
        let e = e.unwrap();
        if e.file_name() != ".git" {
            let p = e.path();
            if p.is_dir() {
                std::fs::remove_dir_all(p).unwrap();
            } else {
                std::fs::remove_file(p).unwrap();
            }
        }
    }
    copy_head(dir, work);
    Ok(commit)
}

/// The reports of the change case at `dir`, its history built at `work`: with `--base HEAD`
/// (`report`) and `--since HEAD` (`since`); the base's commit written `<base>`.
pub(crate) fn change_report(
    dir: &Path,
    work: &Path,
    args: &[String],
) -> std::result::Result<Value, String> {
    let commit = change_history(dir, work)?;
    // A model that names the base as the version of a project it needs.
    let model = work.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).map_err(|e| e.to_string())?;
    let written = text.replace("<base>", &commit);
    std::fs::write(&model, &written).unwrap();
    let ws = Workspace::open(work, Access::ReadOnly).map_err(|e| e.to_string())?;
    let (mut change, mut since) = (report_args(args), report_args(args));
    change.base = Some("HEAD".into());
    since.since = Some("HEAD".into());
    let mut v = json!({
        "report": pinned_report(super::report::report(&ws, &change)),
        "since": pinned_report(super::report::report(&ws, &since)),
    });
    normalised(&mut v, &roots(work, Some(&ws.project().model.root)));
    with_commit(&mut v, &commit, "<base>");
    // The model's own hash follows the commit, which is git's to make.
    if written != text {
        let hash = |t: &str| crate::model::sha256_hex(t.as_bytes());
        with_commit(&mut v, &hash(&written), &hash(&text));
    }
    Ok(v)
}

/// What `events` and the baseline report give for the case at `dir`, a run made on another
/// commit: its history built at `work`, the base tagged `v1.0`, which a model may name as the
/// version of a project it needs; `<base>` in the `.log` files, the run's and copies of them,
/// replaced by the base's commit, and the head committed; then `<head>` in them by that one's,
/// not committed, as no commit holds its own name. The time of a commit that recorded a review is `<date>`.
pub(crate) fn events_change_report(
    dir: &Path,
    work: &Path,
    args: &[String],
) -> std::result::Result<Value, String> {
    let base = change_history(dir, work)?;
    git(work, &["tag", "v1.0"])?;
    name_in_logs(work, "<base>", &base);
    git(work, &["add", "-A"])?;
    git(work, &["commit", "-qm", "head"])?;
    let head = git(work, &["rev-parse", "HEAD"])?;
    name_in_logs(work, "<head>", &head);
    let args: Vec<String> = args.iter().map(|a| a.replace("<base>", &base)).collect();
    let mut all = report(work, &args);
    let mut v = json!({"events": all["events"].take(), "report": all["report"].take()});
    undated(&mut v);
    with_commit(&mut v, &base, "<base>");
    with_commit(&mut v, &head, "<head>");
    Ok(v)
}

/// Write `commit` for `what` in every `.log` file below `dir`.
fn name_in_logs(dir: &Path, what: &str, commit: &str) {
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        if path.is_dir() {
            if !path.ends_with(".git") {
                name_in_logs(&path, what, commit);
            }
        } else if path.extension().is_some_and(|e| e == "log") {
            let text = std::fs::read_to_string(&path).unwrap();
            if text.contains(what) {
                std::fs::write(&path, text.replace(what, commit)).unwrap();
            }
        }
    }
}

/// What `review --list` gives for the case at `dir`, links reviewed in the version in `base/`:
/// its history built at `work`, the head laid over it, uncommitted; the base's commit
/// written `<base>`, its time `<date>`, which versions of git write differently.
pub(crate) fn review_change_report(
    dir: &Path,
    work: &Path,
    args: &[String],
) -> std::result::Result<Value, String> {
    let base = change_history(dir, work)?;
    let mut v = json!({"review": report(work, args)["review"].take()});
    for l in v["review"]["links"].as_array_mut().into_iter().flatten() {
        if let Some(date) = l.pointer_mut("/reviewed_version/date") {
            *date = json!("<date>");
        }
    }
    with_commit(&mut v, &base, "<base>");
    Ok(v)
}

/// The head of a change case: its files but `base/` and `expected.json`.
fn copy_head(dir: &Path, to: &Path) {
    for e in std::fs::read_dir(dir).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if name == "base" || name == "expected.json" {
            continue;
        }
        if e.path().is_dir() {
            copy_dir(&e.path(), &to.join(&name));
        } else {
            copy_file(&e.path(), &to.join(&name));
        }
    }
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

/// Every string in `v` with `commit`, whole or as its first 12 characters, written `name`.
fn with_commit(v: &mut Value, commit: &str, name: &str) {
    match v {
        Value::String(s) if s.contains(&commit[..12]) => {
            *s = s.replace(commit, name).replace(&commit[..12], name);
        }
        Value::Array(a) => a.iter_mut().for_each(|v| with_commit(v, commit, name)),
        Value::Object(o) => o.values_mut().for_each(|v| with_commit(v, commit, name)),
        _ => {}
    }
}

/// The file `expected.json` for `args` and the report.
pub(crate) fn expected_text(args: &Value, codes: Option<&Value>, report: Value) -> String {
    let mut o = serde_json::Map::new();
    o.insert("args".into(), args.clone());
    if let Some(codes) = codes {
        o.insert("codes".into(), codes.clone());
    }
    if let Value::Object(r) = report {
        o.extend(r);
    }
    serde_json::to_string_pretty(&Value::Object(o)).unwrap() + "\n"
}

/// The hand-written parts of a case's `expected.json`: its `args` (also as a list) and
/// `codes`, the codes it pins besides the one it is named after. A file that is not JSON
/// is refused, so that a bless never drops what was written by hand.
pub(crate) fn case_args(name: &str, expected: &str) -> (Value, Vec<String>, Option<Value>) {
    let v: Value = serde_json::from_str(expected)
        .unwrap_or_else(|e| panic!("validation/cases/{name}/expected.json: {e}"));
    let args = v.get("args").cloned().unwrap_or(json!([]));
    let codes = v.get("codes").cloned();
    let list = (args.as_array().into_iter().flatten())
        .map(|a| a.as_str().unwrap().to_string())
        .collect();
    (args, list, codes)
}

/// The codes `check --fix` takes away.
const FIXED: &[Code] = crate::diagnostic::FIXED_BY_CHECK;

/// Codes only a case built at run time gives (a file the scan cannot read): see
/// `cases_built_at_run_time`; and `events-other-commit` and `external-version-unnamed`, whose
/// cases (`events-change-*`) need git, and are run by `events_change_cases`.
const BUILT_AT_RUN_TIME: &[Code] = &[
    Code::Unreadable,
    Code::EventsOtherCommit,
    Code::ExternalVersionUnnamed,
];

/// Written anew: `std::fs::copy` keeps the file's time on Windows, and git takes a file whose
/// size and time are those it knows for unchanged, so that the head's would not be committed.
fn copy_file(from: &Path, to: &Path) {
    std::fs::write(to, std::fs::read(from).unwrap()).unwrap();
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let path = e.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(e.file_name()));
        } else if e.file_name() != "expected.json" {
            copy_file(&path, &to.join(e.file_name()));
        }
    }
}

/// What `check --fix` got wrong, on a copy: a code it was to fix still reported, a
/// diagnostic of another code added or taken away, or a second `--fix` changing more.
fn left_after_fix(dir: &Path, args: &[String]) -> Vec<String> {
    let t = tempfile::tempdir().unwrap();
    let copy = t.path().join("case");
    copy_dir(dir, &copy);
    let (check, _, _) = parse_args(args);
    let others = |fix: bool| {
        let mut check = check.clone();
        check.fix = fix;
        // With paths it changes the list of known gaps only when that is one of them.
        let list = crate::known_gaps::FILE;
        if fix && !check.paths.is_empty() && copy.join(list).is_file() {
            check.paths.push(list.into());
        }
        let access = if fix {
            Access::ReadWrite
        } else {
            Access::ReadOnly
        };
        let mut ws = Workspace::open(&copy, access).unwrap();
        let r = super::check::run(&mut ws, &check).unwrap();
        let list = (r.diagnostics.unwrap_or_default().into_iter())
            .map(|d| format!("{}:{}: {} {}", d.file, d.line, d.code, d.message));
        (list.collect::<Vec<_>>(), r.fixed.len())
    };
    let before = others(false).0;
    others(true);
    let (after, _) = others(false);
    let fixed = |l: &String| {
        FIXED
            .iter()
            .any(|c| l.contains(&format!(" {} ", c.as_str())))
            && !crate::diagnostic::left_to_the_user(l)
    };
    let mut wrong: Vec<String> = after.iter().filter(|l| fixed(l)).cloned().collect();
    let kept = |v: &[String]| -> Vec<String> {
        // Lines move when a fix rewrites a tag: compare code and message only.
        let mut v: Vec<String> = (v.iter().filter(|l| !fixed(l)))
            .map(|l| {
                l.split_once(": ")
                    .map_or(l.clone(), |(_, rest)| rest.to_string())
            })
            .collect();
        v.sort();
        v
    };
    if kept(&before) != kept(&after) {
        wrong.push(format!(
            "other diagnostics changed: {:?} → {:?}",
            kept(&before),
            kept(&after)
        ));
    }
    let (_, again) = others(true);
    if again > 0 {
        wrong.push(format!("a second --fix changed {again} more files"));
    }
    wrong
}

/// Whether the report `have`, written on Linux, is `want` but for how commands are quoted on
/// this system.
fn same_here(have: &str, want: &str) -> bool {
    fn here(v: &mut Value) {
        match v {
            Value::String(s) => *s = crate::shell::commands_here(s),
            Value::Array(a) => a.iter_mut().for_each(here),
            Value::Object(o) => o.values_mut().for_each(here),
            _ => {}
        }
    }
    let parsed = |t: &str| serde_json::from_str::<Value>(t).unwrap();
    let mut have = parsed(have);
    here(&mut have);
    have == parsed(want)
}

/// The result of one case: its name, what went wrong (nothing when it passed) and the
/// codes its expected report gives.
fn run_case(name: &str, bless: bool) -> (String, Vec<String>, Vec<String>) {
    let dir = cases_dir().join(name);
    let path = dir.join("expected.json");
    let have = std::fs::read_to_string(&path).unwrap();
    let (args, list, pins) = case_args(name, &have);
    let events_change = name.starts_with(EVENTS_CHANGE_PREFIX);
    let review = name.starts_with(REVIEW_PREFIX);
    let got = match name.starts_with(CHANGE_PREFIX) || events_change || review {
        true => {
            let t = tempfile::tempdir().unwrap();
            let work = t.path().join("case");
            let built = match events_change {
                true => events_change_report(&dir, &work, &list),
                false if review => review_change_report(&dir, &work, &list),
                false => change_report(&dir, &work, &list),
            };
            match built {
                Ok(r) => r,
                Err(e) if e.starts_with("git: ") => {
                    eprintln!("case {name}: git is not installed: skipped");
                    return (name.to_string(), Vec::new(), Vec::new());
                }
                Err(e) => panic!("case {name}: {e}"),
            }
        }
        false => report(&dir, &list),
    };
    let want = expected_text(&args, pins.as_ref(), got);
    let mut wrong = Vec::new();
    if bless && want != have {
        // Written whole, then renamed: another test may read the case meanwhile.
        let tmp = dir.join("expected.json.new");
        std::fs::write(&tmp, &want).unwrap();
        std::fs::rename(&tmp, &path).unwrap();
    } else if want != have && !same_here(&have, &want) {
        wrong.push(format!(
            "the report differs from expected.json:\n{}",
            diff(&have, &want)
        ));
    }
    let v: Value = serde_json::from_str(&want).unwrap();
    // The codes `check` gives, and `events` on a run's files.
    let reported: Vec<String> = (v["check"]["diagnostics"].as_array().into_iter().flatten())
        .chain(v["events"]["diagnostics"].as_array().into_iter().flatten())
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect();
    // The codes the case pins: the one it is named after (`code` or `code-variant`) and
    // those its `codes` lists, each of which its report has to give.
    let mut codes: Vec<String> = (Code::ALL.iter())
        .map(|c| c.as_str().to_string())
        .filter(|c| name == c || name.starts_with(&format!("{c}-")))
        .collect();
    for c in (pins.iter().filter_map(|p| p.as_array()).flatten()).filter_map(|c| c.as_str()) {
        codes.push(c.to_string());
    }
    for c in &codes {
        if !reported.contains(c) {
            wrong.push(format!("pins {c}, which its report does not give"));
        }
    }
    if reported
        .iter()
        .any(|c| FIXED.iter().any(|f| f.as_str() == c))
    {
        let left = left_after_fix(&dir, &list);
        if !left.is_empty() {
            wrong.push(format!("check --fix leaves {left:?}"));
        }
    }
    (name.to_string(), wrong, codes)
}

/// The lines of `want` that `have` lacks (`+`) and the other way round (`-`), in order.
fn diff(have: &str, want: &str) -> String {
    let (h, w): (Vec<&str>, Vec<&str>) = (have.lines().collect(), want.lines().collect());
    let mut out = String::new();
    let (mut i, mut j) = (0, 0);
    while i < h.len() || j < w.len() {
        if i < h.len() && j < w.len() && h[i] == w[j] {
            (i, j) = (i + 1, j + 1);
        } else if j < w.len() && !h[i..].contains(&w[j]) {
            out += &format!("+ {}\n", w[j]);
            j += 1;
        } else if i < h.len() {
            out += &format!("- {}\n", h[i]);
            i += 1;
        } else {
            out += &format!("+ {}\n", w[j]);
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cases whose names `keep` accepts, run on eight threads: what went wrong, by case,
    /// and the codes their reports give.
    /// `blessed` says which of them this test rewrites under `TYR_BLESS` (a case that two
    /// tests run is rewritten by one).
    fn run_cases(
        keep: fn(&str) -> bool,
        blessed: fn(&str) -> bool,
    ) -> (String, std::collections::BTreeSet<String>) {
        let bless = std::env::var_os("TYR_BLESS").is_some();
        let names: Vec<String> = case_names().into_iter().filter(|n| keep(n)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let results = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let Some(name) = names.get(i) else { break };
                        let r = run_case(name, bless && blessed(name));
                        results.lock().unwrap().push(r);
                    }
                });
            }
        });
        let mut results = results.into_inner().unwrap();
        results.sort();
        let mut failed = String::new();
        let mut seen = std::collections::BTreeSet::new();
        for (name, wrong, codes) in results {
            seen.extend(codes);
            for w in wrong {
                failed += &format!("case {name}: {w}\n");
            }
        }
        (failed, seen)
    }

    /// tyr's own repository, read as `tyr check` reads it there.
    fn repository() -> Workspace {
        let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        Workspace::open(&top, Access::ReadOnly).unwrap()
    }

    /// The values of a multiple field of an item, none when it is not set.
    fn values<'a>(item: &'a crate::scan::Item, field: &str) -> Vec<&'a str> {
        (item
            .fields
            .get(field)
            .and_then(Value::as_array)
            .into_iter()
            .flatten())
        .filter_map(Value::as_str)
        .collect()
    }

    /// The case items of tyr's own requirements, by the case they describe.
    fn case_items(ws: &Workspace) -> std::collections::BTreeMap<String, &crate::scan::Item> {
        let mut items = std::collections::BTreeMap::new();
        // An obsolete case item describes no case.
        for item in (ws.project().items.iter()).filter(|i| i.item_type == "case" && !i.obsolete) {
            let name = (item.fields.get("case").and_then(Value::as_str))
                .unwrap_or_else(|| panic!("case item {} has no case", item.id))
                .to_string();
            assert!(
                items.insert(name.clone(), item).is_none(),
                "two case items describe {name}"
            );
        }
        items
    }

    /// An item's text as a reader sees it, without its title.
    fn text(item: &crate::scan::Item) -> String {
        crate::template::body_without_title(&crate::refs::as_read(&item.data), &item.title)
    }

    /// <tyr-item id="a97d04a7-ca12-4623-9958-39407c379f1c" type="unittest">
    /// Every case directory of `validation/cases` is described by exactly one `case` item
    /// of tyr's own requirements, named by its `case` field, and every `case` item names a
    /// directory, `*` for what is checked over every case, or `run-time/NAME` for a case
    /// `tyr self-test` builds (its own test holds those to the cases it builds).
    /// <tyr-link type="verifies" target="3aaae988-b5a0-43bb-b779-30f5769cf289"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_case_is_an_item() {
        let ws = repository();
        let items: Vec<String> = case_items(&ws).into_keys().collect();
        let mut dirs = case_names();
        dirs.push("*".to_string());
        dirs.sort();
        let missing: Vec<&String> = dirs.iter().filter(|d| !items.contains(d)).collect();
        let extra: Vec<&String> = (items.iter())
            .filter(|i| !dirs.contains(i) && !i.starts_with("run-time/"))
            .collect();
        assert!(
            missing.is_empty() && extra.is_empty(),
            "cases without a case item (validation/*.md): {missing:?}; \
             items without a case directory: {extra:?}"
        );
    }

    /// The numbers of the known issues taken out, since no release had them (and 25, which was
    /// never one): `docs/known-issues.md` promises that none is used again.
    const TAKEN_OUT: [u32; 18] = [
        4, 8, 12, 15, 16, 17, 18, 19, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31,
    ];

    /// <tyr-item id="f57b1b4f-81c3-4481-8129-05bbc458f795" type="unittest">
    /// Each classified use, U2 to U5 and U7, is named by the field `uses` of some of tyr's own
    /// software requirements and by no item of another type but the known issues; every
    /// requirement so marked is verified by at least one case of a committed directory (or
    /// `*`), and `validation/index.json` lists the uses with their requirements and cases,
    /// each by key, id, title and hash, and the known issues with their texts, uses,
    /// versions and the requirements they affect, as the items say, with no `<` written
    /// as such (`TYR_BLESS=1` rewrites it). No known issue was fixed in the version it was
    /// found in, since no release had it, and none has a number of one taken out so.
    /// <tyr-link type="verifies" target="3aaae988-b5a0-43bb-b779-30f5769cf289"></tyr-link>
    /// <tyr-link type="verifies" target="5a329f26-be7f-4500-bfe6-656ca9917729"></tyr-link>
    /// </tyr-item>
    #[test]
    fn classified_requirements_have_cases() {
        let ws = repository();
        let project = ws.project();
        let cases = case_items(&ws);
        let dirs = case_names();
        let by_id: std::collections::HashMap<&str, &crate::scan::Item> =
            (project.items.iter()).map(|i| (i.id.as_str(), i)).collect();
        let key = |i: &crate::scan::Item| {
            (i.fields.get("key").and_then(Value::as_str))
                .unwrap_or_else(|| panic!("{} {} has no key", i.item_type, i.id))
                .to_string()
        };
        // What each case verifies, by the requirement's id.
        let mut verified_by = std::collections::BTreeMap::<&str, Vec<&str>>::new();
        for (name, item) in &cases {
            for l in (item.links.iter()).filter(|l| l.link_type == "verifies") {
                verified_by.entry(l.target.as_str()).or_default().push(name);
            }
        }
        let field = (project.model.item_type("sw-req"))
            .and_then(|t| t.field("uses"))
            .unwrap();
        let uses: Vec<&String> = match &field.kind {
            crate::model::FieldKind::Enum(values) => values.iter().collect(),
            other => panic!("uses is {other:?}"),
        };
        let mut without = Vec::new();
        let mut requirements = Vec::new();
        let mut by_use = std::collections::BTreeMap::<&str, Vec<String>>::new();
        let mut known_issues = Vec::new();
        for item in &project.items {
            let marked = values(item, "uses");
            // A known issue names the uses it affects: listed apart.
            if item.item_type == "known-issue" && !item.obsolete {
                let field = |name: &str| item.fields.get(name).and_then(Value::as_str);
                assert_ne!(
                    field("found_in"),
                    field("fixed_in"),
                    "{}: no release had it: take it out (docs/known-issues.md) and add \
                     its number to TAKEN_OUT",
                    key(item)
                );
                let number = key(item)
                    .strip_prefix("KI-")
                    .and_then(|n| n.parse::<u32>().ok());
                assert!(
                    !number.is_some_and(|n| TAKEN_OUT.contains(&n)),
                    "{} was another issue, taken out when it was fixed: take a number never \
                     used",
                    key(item)
                );
                let affects: Vec<String> = (item.links.iter())
                    .filter(|l| l.link_type == "affects")
                    .filter_map(|l| by_id.get(l.target.as_str()).map(|t| key(t)))
                    .collect();
                let mut issue = json!({
                    "key": key(item), "id": item.id, "title": item.title, "hash": item.hash(),
                    "text": text(item), "kind": field("kind"), "uses": marked,
                    "found_in": field("found_in"), "affects": affects,
                });
                for name in ["fixed_in", "issue"] {
                    if let Some(v) = field(name) {
                        issue[name] = json!(v);
                    }
                }
                known_issues.push(issue);
                continue;
            }
            if marked.is_empty() {
                continue;
            }
            assert_eq!(item.item_type, "sw-req", "{} marks {marked:?}", item.id);
            let mut names: Vec<&str> = (verified_by.get(item.id.as_str()).into_iter().flatten())
                .copied()
                .collect();
            names.sort();
            if !names
                .iter()
                .any(|n| *n == "*" || dirs.iter().any(|d| d == n))
            {
                without.push(key(item));
            }
            for u in &marked {
                by_use.entry(u).or_default().push(key(item));
            }
            requirements.push(json!({
                "key": key(item), "id": item.id, "title": item.title, "hash": item.hash(),
                "uses": marked, "cases": names,
            }));
        }
        assert!(
            without.is_empty(),
            "classified requirements that no case item (validation/*.md) verifies: {without:?}"
        );
        let uses: Vec<Value> = (uses.iter())
            .map(|u| {
                let reqs = by_use.remove(u.as_str()).unwrap_or_default();
                assert!(!reqs.is_empty(), "no requirement marks {u}");
                let name = field.labels.get(*u).unwrap_or(u);
                json!({"use": u, "name": name, "requirements": reqs})
            })
            .collect();
        assert!(
            by_use.is_empty(),
            "uses the model does not list: {by_use:?}"
        );
        let cases: Vec<Value> = (cases.iter())
            .map(|(name, item)| {
                let verifies: Vec<String> = (item.links.iter())
                    .filter(|l| l.link_type == "verifies")
                    .filter_map(|l| by_id.get(l.target.as_str()).map(|t| key(t)))
                    .collect();
                json!({
                    "case": name, "id": item.id, "title": item.title, "hash": item.hash(),
                    "verifies": verifies,
                })
            })
            .collect();
        let index = json!({
            "about": "The classified uses of tyr, the requirements each relies on and the \
                cases that verify them, by key and hash, from validation/cases.md and reqs/, \
                and the known issues, from docs/known-issues.md; written by \
                `TYR_BLESS=1 cargo test -p tyr-core -p tyr --lib cases`.",
            "uses": uses, "requirements": requirements, "cases": cases,
            "known_issues": known_issues,
        });
        // In JSON `<` occurs only in strings: escaped, no tag is read in the index.
        let want = serde_json::to_string_pretty(&index)
            .unwrap()
            .replace('<', "\\u003c")
            + "\n";
        assert!(!want.contains('<'));
        let path = cases_dir().join("../index.json");
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        if std::env::var_os("TYR_BLESS").is_some() {
            if want != have {
                std::fs::write(&path, &want).unwrap();
            }
        } else {
            assert!(
                want == have,
                "validation/index.json is stale:\n{}(TYR_BLESS=1 cargo test \
                 -p tyr-core -p tyr --lib cases rewrites it)",
                diff(&have, &want)
            );
        }
    }

    fn assert_passed(failed: &str) {
        assert!(
            failed.is_empty(),
            "{failed}(TYR_BLESS=1 cargo test -p tyr-core -p tyr --lib cases rewrites \
             expected.json)"
        );
    }

    /// <tyr-item id="a3a30793-5449-42fb-874e-7d5ae7737a27" type="unittest">
    /// Every diagnostic case in `validation/cases` gives exactly the report its
    /// `expected.json` holds (every diagnostic with its code, severity, place, item and
    /// message; coverage; info; and the links to review where the model reviews a link
    /// type: a reviewed link's target changed in each way that makes it suspect, in each
    /// way that does not, and across projects), so that the near miss beside each fault is
    /// not reported;
    /// the numbers of `info` are those of `check` and `review --list` on the same paths;
    /// `check --fix` takes away what it fixes and nothing else, a second time nothing more;
    /// and every diagnostic code has a case named after it, or listed in its `codes`,
    /// whose report gives it. CI runs it on Linux, macOS and Windows: one report per case.
    /// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
    /// <tyr-link type="verifies" target="28009434-ea4b-4c9c-891f-dc8ee79e9fb0"></tyr-link>
    /// <tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"></tyr-link>
    /// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
    /// <tyr-link type="verifies" target="1d879d63-2d19-4476-a3d6-903c049c509f"></tyr-link>
    /// <tyr-link type="verifies" target="63055caa-f339-48c7-9f5a-6b7646c7cf0b"></tyr-link>
    /// <tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"></tyr-link>
    /// <tyr-link type="verifies" target="0403e48c-a1ae-4bfe-bdfe-5a4568555461"></tyr-link>
    /// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
    /// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// <tyr-link type="verifies" target="6920683f-4a67-45a0-84ab-0a04200c5a83"></tyr-link>
    /// <tyr-link type="verifies" target="eea2e843-2d28-4208-836c-5250d4fcc6df"></tyr-link>
    /// </tyr-item>
    #[test]
    fn diagnostic_cases() {
        let diagnostic = |n: &str| {
            let others = [
                "coverage-",
                CHANGE_PREFIX,
                EVENTS_CHANGE_PREFIX,
                REVIEW_PREFIX,
            ];
            !others.iter().any(|p| n.starts_with(p))
        };
        let (mut failed, mut seen) = run_cases(diagnostic, |_| true);
        seen.extend(BUILT_AT_RUN_TIME.iter().map(|c| c.as_str().to_string()));
        let without: Vec<&str> = (Code::ALL.iter())
            .map(|c| c.as_str())
            .filter(|c| !seen.contains(*c))
            .collect();
        if !without.is_empty() {
            failed += &format!("codes without a case in validation/cases: {without:?}\n");
        }
        assert_passed(&failed);
    }

    /// <tyr-item id="e2b1be81-63b4-4799-a478-a12361fcfa60" type="unittest">
    /// Every coverage case in `validation/cases` gives exactly the uncovered items its
    /// `expected.json` holds, beside `check`'s missing links for the same items: incoming
    /// and outgoing rules, several or any subject types, two rules of one name, `any_of`
    /// (also chosen by `--rule`), `warn`, obsolete sources and targets, a link the rules
    /// do not allow or written by key, a cycle, external subjects and targets present and
    /// absent, a rule over no items, `--type`, a PATH, and a subject in every format.
    /// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
    /// <tyr-link type="verifies" target="a8fc3bda-3070-4e27-aadd-4c12ba1e0073"></tyr-link>
    /// <tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"></tyr-link>
    /// <tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"></tyr-link>
    /// <tyr-link type="verifies" target="ff826de4-29e9-4d40-833f-e30b578626fb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_cases() {
        // Two diagnostic cases are rule shapes too.
        let shape = |n: &str| {
            n.starts_with("coverage-") || ["link-not-allowed", "external-unavailable"].contains(&n)
        };
        assert_passed(&run_cases(shape, |n| n.starts_with("coverage-")).0);
    }

    /// <tyr-item id="6b542cda-5198-4bef-97f1-6e1d6a92716f" type="unittest">
    /// Every change case in `validation/cases` (`report-change-*`: a base version in
    /// `base/`, committed in a new repository at run time, and the head laid over it)
    /// gives the `report --base HEAD` its `expected.json` holds: findings and coverage
    /// gaps introduced and closed, links made suspect, a review done, a rule made weaker, a
    /// base whose model does not load, and an input project's new item; its page says the words
    /// of its Markdown in their order.
    /// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// <tyr-link type="verifies" target="41d164e3-aa3d-4a5c-bd36-920a6cae2de0"></tyr-link>
    /// <tyr-link type="verifies" target="db5fa453-0ba2-42d9-b555-293c1b36104e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn report_change_cases() {
        let change = |n: &str| n.starts_with(CHANGE_PREFIX);
        assert_passed(&run_cases(change, change).0);
    }

    /// <tyr-item id="e2ece4fd-2d3c-4614-9362-03ac3025db86" type="unittest">
    /// Every case of a run made on another commit (`events-change-*`: the version the run
    /// names in `base/`, committed in a new repository at run time, and the head committed
    /// after it) gives the `events` and the baseline report its `expected.json` holds: a
    /// requirement and a test reworded since are outdated passes, and other changes mark
    /// nothing, with one `events-other-commit` warning; the report's page says the words of its
    /// Markdown in their order.
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// <tyr-link type="verifies" target="db5fa453-0ba2-42d9-b555-293c1b36104e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn events_change_cases() {
        let change = |n: &str| n.starts_with(EVENTS_CHANGE_PREFIX);
        assert_passed(&run_cases(change, change).0);
    }

    /// <tyr-item id="35b44cd5-a4ef-46d6-9d8d-165742e43818" type="unittest">
    /// Every case of links reviewed in an earlier version (`review-*`: that version in
    /// `base/`, committed in a new repository at run time, and the head laid over it) gives
    /// the `review --list` its `expected.json` holds: the commit of the version reviewed,
    /// also where the model changed since, and none where no commit had that version.
    /// <tyr-link type="verifies" target="6ba9c033-cbe8-4c91-93de-a2dcff3ed4af"></tyr-link>
    /// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
    /// </tyr-item>
    #[test]
    fn review_change_cases() {
        let review = |n: &str| n.starts_with(REVIEW_PREFIX);
        assert_passed(&run_cases(review, review).0);
    }

    /// <tyr-item id="c4eabd75-bb31-4082-8197-d23f633ee3c2" type="unittest" runs_on="linux, macos">
    /// The cases that cannot be committed, built at run time (Unix): a symbolic link to a
    /// file is not followed; and, not as root, a file the scan cannot read and a directory
    /// it cannot enter are each an `unreadable` error at their path's first line.
    /// <tyr-link type="verifies" target="91e9c913-8c07-44fb-b99d-dbb07c6777b8"></tyr-link>
    /// <tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"></tyr-link>
    /// <tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn cases_built_at_run_time() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let root = &t.path().join("case");
        std::fs::create_dir(root).unwrap();
        std::fs::write(
            root.join("tyr-model.yaml"),
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n",
        )
        .unwrap();
        let item = |id: &str| format!("<tyr-item id=\"{id}\" type=\"req\">\nText.\n</tyr-item>\n");
        std::fs::write(
            root.join("a.md"),
            item("aaaaaaaa-0000-4000-8000-000000000001"),
        )
        .unwrap();
        std::fs::write(
            root.join("b.md"),
            item("aaaaaaaa-0000-4000-8000-000000000002"),
        )
        .unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/c.md"),
            item("aaaaaaaa-0000-4000-8000-000000000003"),
        )
        .unwrap();
        let outside = t.path().join("outside.md");
        std::fs::write(&outside, item("aaaaaaaa-0000-4000-8000-000000000004")).unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link.md")).unwrap();
        let items = |r: &Value| r["check"]["items"].as_u64();
        assert_eq!(
            items(&report(root, &[])),
            Some(3),
            "a.md, b.md, src/c.md; not link.md"
        );
        let mode = |p: &str, m: u32| {
            std::fs::set_permissions(root.join(p), std::fs::Permissions::from_mode(m)).unwrap()
        };
        mode("b.md", 0o000);
        mode("src", 0o000);
        if std::fs::read(root.join("b.md")).is_ok() {
            mode("src", 0o755);
            eprintln!(
                "cases_built_at_run_time: unreadable paths skipped, permissions do not deny (root)"
            );
            return;
        }
        let r = report(root, &[]);
        mode("src", 0o755);
        mode("b.md", 0o644);
        let check = &r["check"];
        assert_eq!(
            (check["ok"].as_bool(), check["items"].as_u64()),
            (Some(false), Some(1))
        );
        let found: Vec<(&str, u64, u64, &str, &str)> = (check["diagnostics"].as_array())
            .into_iter()
            .flatten()
            .map(|d| {
                let s = |k: &str| d[k].as_str().unwrap();
                let n = |k: &str| d[k].as_u64().unwrap();
                (s("file"), n("line"), n("col"), s("severity"), s("code"))
            })
            .collect();
        assert_eq!(
            found,
            [
                ("b.md", 1, 1, "error", "unreadable"),
                ("src", 1, 1, "error", "unreadable")
            ]
        );
        let message = |i: usize| check["diagnostics"][i]["message"].as_str().unwrap();
        assert!(
            message(0).starts_with("cannot read file: "),
            "{}",
            message(0)
        );
        assert!(
            message(1).starts_with("cannot read directory, its files are not scanned: "),
            "{}",
            message(1)
        );
    }
}
