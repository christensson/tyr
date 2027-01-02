//! `tyr self-test`: this binary run on the validation cases it carries, as a team runs it
//! in its own environment to validate the tool (ADR 0040). Not an operation: it asks no
//! project anything and works by starting this binary (ADR 0003).
//!
//! Each case of `validation/cases` (embedded by `build.rs`) is laid out in a directory of
//! its own and given to this binary as separate processes, `check`, `coverage`, `info`
//! and, where the case has them, the links to review, `events` on a run's files and the
//! baseline `report`, with
//! `--format json`, tyr's
//! environment variables cleared; the reports are compared whole with the case's
//! `expected.json`, and the exit status too, twice. A control case whose expected report
//! is wrong on purpose must be found to differ first, or nothing the run says counts.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tyr_core::written::file;

use crate::cli::Format;
use crate::out_file::{self, OutFile};

mod built;
mod change;
mod events;
mod known;
mod report;

/// The files of the cases, embedded by `build.rs`.
mod embedded {
    include!(concat!(env!("OUT_DIR"), "/self_test_files.rs"));
}

/// The target this tyr was built for.
pub(crate) const TARGET: &str = env!("TYR_TARGET");

/// What `tyr self-test` was asked.
pub(crate) struct Options {
    pub out: Option<PathBuf>,
    pub work: Option<PathBuf>,
    /// A team's own cases, run beside tyr's.
    pub cases: Option<PathBuf>,
    /// Write the expected report of a team case that has none.
    pub bless: bool,
    /// Also write the results as events to this file.
    pub events: Option<PathBuf>,
}

/// The report: what was found, its digest, and the run that found it.
#[derive(Serialize)]
pub(crate) struct Report {
    pub results: Results,
    /// SHA-256 of `results` as compact JSON with sorted keys: the same for the same
    /// binary and cases on every run.
    pub results_sha256: String,
    pub run: Run,
}

/// What the run found, and nothing that differs between runs of one binary.
#[derive(Serialize)]
pub(crate) struct Results {
    /// tyr's version, and the commit it was built from (an official build).
    pub tyr: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub build: Option<String>,
    pub target: String,
    pub binary_sha256: String,
    /// SHA-256 over the cases' paths and bytes, sorted by path, and of their index.
    pub cases_sha256: String,
    pub index_sha256: String,
    /// `pass` or `fail`.
    pub verdict: String,
    /// The requirements of which no case ran here, by why: a pass says nothing of them.
    pub not_tested: Vec<NotTested>,
    /// Those of which some cases ran and others did not.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub partly_tested: Vec<NotTested>,
    pub control: Control,
    pub passed: usize,
    pub failed: usize,
    pub not_run: usize,
    pub uses: Vec<UseResult>,
    pub cases: Vec<CaseResult>,
    /// A team's own cases (`--cases DIR`), by their directory's name: `pass`, `fail`, or
    /// `blessed` when this run wrote their expected report.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub team_cases: Vec<CaseResult>,
    /// The known issues that affect this version, as known when it was built.
    pub known_issues: Vec<known::KnownIssue>,
    /// Where the current list of known issues is.
    pub known_issues_list: String,
}

/// The control case: its expected report is wrong on purpose.
#[derive(Serialize)]
pub(crate) struct Control {
    /// Whether the run found that it differs, as it must.
    pub noticed: bool,
    pub differences: Vec<String>,
}

/// Requirements with cases that were not run here, all for the same reason.
#[derive(Debug, PartialEq, Serialize)]
pub(crate) struct NotTested {
    pub reason: String,
    pub requirements: Vec<String>,
}

/// The requirements of verdict `verdict` with cases that were not run, by the reasons why.
fn not_tested<'a>(
    requirements: impl Iterator<Item = &'a RequirementResult>,
    cases: &[CaseResult],
    verdict: &str,
) -> Vec<NotTested> {
    let mut out: Vec<NotTested> = Vec::new();
    for r in requirements.filter(|r| r.verdict == verdict) {
        let mut reasons: Vec<&str> = Vec::new();
        for c in (cases.iter()).filter(|c| c.verdict == "not run" && r.cases.contains(&c.case)) {
            let why = c.reason.as_deref().unwrap_or_default();
            if !reasons.contains(&why) {
                reasons.push(why);
            }
        }
        let reason = match reasons.is_empty() {
            // Its cases are not among those carried: a pass must not hide that.
            true if verdict == "not run" => "none of its cases is carried".to_string(),
            true => continue,
            false => reasons.join("; "),
        };
        match out.iter_mut().find(|n| n.reason == reason) {
            Some(n) => n.requirements.push(r.key.clone()),
            None => out.push(NotTested {
                reason,
                requirements: vec![r.key.clone()],
            }),
        }
    }
    for n in &mut out {
        n.requirements
            .sort_by(|a, b| tyr_core::refs::natural_cmp(a, b));
    }
    out
}

/// A classified use and how its requirements fared.
#[derive(Serialize)]
pub(crate) struct UseResult {
    #[serde(rename = "use")]
    pub use_: String,
    pub name: String,
    pub requirements: Vec<RequirementResult>,
}

#[derive(Serialize)]
pub(crate) struct RequirementResult {
    pub key: String,
    pub title: String,
    pub cases: Vec<String>,
    /// `pass` when a case of it passed and none failed, `fail` when one failed, `not run`
    /// when none ran.
    pub verdict: String,
}

/// One case and its verdict.
#[derive(Serialize)]
pub(crate) struct CaseResult {
    pub case: String,
    pub title: String,
    /// The requirements it verifies, by key.
    pub verifies: Vec<String>,
    /// `pass`, `fail` or `not run`.
    pub verdict: String,
    /// Why it was not run here.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// What differed from the expected report, one entry per report.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub differences: Vec<String>,
    /// A team's case that expects an error of a command, and no report of it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub expects_error: bool,
}

/// Where and when it ran: what differs between runs.
#[derive(Serialize)]
pub(crate) struct Run {
    /// UTC, to the second.
    pub date: String,
    pub seconds: f64,
    pub binary: String,
    pub work: String,
    /// The operating system and processor, and the system's version where tyr can tell.
    pub system: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system_version: Option<String>,
    pub processes: usize,
    /// The directory of the team's cases.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_cases: Option<String>,
}

/// `validation/index.json`: the uses, their requirements and the cases.
#[derive(Deserialize)]
struct Index {
    uses: Vec<IndexUse>,
    requirements: Vec<IndexRequirement>,
    cases: Vec<IndexCase>,
    known_issues: Vec<known::KnownIssue>,
}

#[derive(Deserialize)]
struct IndexUse {
    #[serde(rename = "use")]
    use_: String,
    name: String,
    requirements: Vec<String>,
}

#[derive(Deserialize)]
struct IndexRequirement {
    key: String,
    title: String,
    cases: Vec<String>,
}

#[derive(Deserialize)]
struct IndexCase {
    case: String,
    /// The case item's id.
    id: String,
    title: String,
    verifies: Vec<String>,
}

/// The case item that stands for what is checked over every case.
const EVERY_CASE: &str = "*";

/// The name a case built at run time has in the index: `run-time/NAME`.
const RUN_TIME: &str = "run-time/";

/// The embedded cases, by name: their files below the case's directory.
fn embedded_cases(part: &str) -> BTreeMap<String, Vec<(String, Vec<u8>)>> {
    let mut cases: BTreeMap<String, Vec<_>> = BTreeMap::new();
    for (path, bytes) in embedded::FILES {
        let Some(rest) = path.strip_prefix(part).and_then(|r| r.strip_prefix('/')) else {
            continue;
        };
        let (name, file) = match part {
            "control" => ("control", rest),
            _ => rest.split_once('/').unwrap_or(("", rest)),
        };
        cases
            .entry(name.to_string())
            .or_default()
            .push((file.to_string(), bytes.to_vec()));
    }
    cases
}

/// SHA-256 of the embedded files, each as its path and bytes with their lengths.
fn files_sha256() -> String {
    let mut all = Vec::new();
    for (path, bytes) in embedded::FILES {
        for part in [path.as_bytes(), bytes] {
            all.extend((part.len() as u64).to_le_bytes());
            all.extend(part);
        }
    }
    tyr_core::model::sha256_hex(&all)
}

/// A case laid out and run: where its files come from and what it is expected to give.
struct Case {
    name: String,
    /// Its files by their path below its directory, with `/`.
    files: Vec<(String, Vec<u8>)>,
    /// `expected.json`, parsed; an empty object for a team's case that has none.
    expected: Value,
}

/// The keys of `expected.json` that hold reports, not what is written by hand.
const REPORTS: &[&str] = &[
    "check", "coverage", "info", "review", "events", "report", "since", "open",
];

impl Case {
    /// A case of `files`; one of tyr's has an `expected.json`, a team's may not yet.
    fn from_files(name: &str, files: Vec<(String, Vec<u8>)>, team: bool) -> Result<Case> {
        let expected = match files.iter().find(|(f, _)| f == "expected.json") {
            Some((_, bytes)) => serde_json::from_slice(bytes)
                .with_context(|| format!("case {name}: expected.json"))?,
            None if team => json!({}),
            None => bail!("case {name} has no expected.json"),
        };
        Ok(Case {
            name: name.to_string(),
            files,
            expected,
        })
    }

    /// Whether its `expected.json` holds a report: one without (a team's new case) is
    /// what `--bless` writes.
    fn has_report(&self) -> bool {
        REPORTS.iter().any(|k| self.expected.get(k).is_some())
    }

    /// Its files, `expected.json` left out, in `dir`.
    fn lay_out(&self, dir: &Path) -> Result<()> {
        for (file, bytes) in (self.files.iter()).filter(|(f, _)| f != "expected.json") {
            let path = dir.join(file);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("cannot create {}", parent.display()))?;
            }
            std::fs::write(&path, bytes)
                .with_context(|| format!("cannot write {}", path.display()))?;
        }
        Ok(())
    }

    /// Its `args`, as given to each command.
    fn args(&self) -> Vec<String> {
        (self.expected["args"].as_array().into_iter().flatten())
            .filter_map(|a| a.as_str().map(str::to_string))
            .collect()
    }

    /// The reports it expects: `expected.json` without what is written by hand, its commands as
    /// this system quotes them.
    fn wanted(&self) -> Value {
        let mut want = self.expected.clone();
        if let Some(o) = want.as_object_mut() {
            o.remove("args");
            o.remove("codes");
            o.remove("expects");
        }
        commands_here(&mut want);
        want
    }

    /// Whether it says by hand that its commands give an error (`"expects": "error"`).
    fn expects_error(&self) -> bool {
        self.expected["expects"] == "error"
    }
}

/// Every command in `v` as [`tyr_core::shell::commands_here`] writes it.
fn commands_here(v: &mut Value) {
    match v {
        Value::String(s) => *s = tyr_core::shell::commands_here(s),
        Value::Array(a) => a.iter_mut().for_each(commands_here),
        Value::Object(o) => o.values_mut().for_each(commands_here),
        _ => {}
    }
}

/// The commands of `reports` that gave only an error, with it.
fn only_errors(reports: &Value) -> Vec<(&str, &str)> {
    (reports.as_object().into_iter().flatten())
        .filter(|(_, v)| v.as_object().is_some_and(|o| o.len() == 1))
        .filter_map(|(k, v)| Some((k.as_str(), v["error"].as_str()?)))
        .collect()
}

/// Whether a case runs `review --list`: as its `expected.json` says, or, for a team's new
/// case, when its model reviews a link type (else the list holds only a note).
#[derive(Clone, Copy, PartialEq)]
enum Review {
    No,
    Yes,
    IfReviewed,
}

/// The commands a case runs, with the arguments of its `args` each takes; a flag no
/// command of a case takes is refused, as the cases' harness refuses it.
fn commands(args: &[String], review: bool) -> Result<Vec<(&'static str, Vec<String>)>> {
    let mut check = vec!["check".to_string()];
    let mut coverage = vec!["coverage".to_string()];
    let mut info = vec!["info".to_string()];
    let mut review_list = vec!["review".to_string(), "--list".to_string()];
    let mut events = vec!["events".to_string()];
    // `--events` gives a run's files.
    let mut run = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            // The gates: `check`, and `coverage`, `review --list` and `events` by their
            // exit status.
            "--strict" => {
                for c in [&mut check, &mut coverage, &mut review_list, &mut events] {
                    c.push(a.clone());
                }
            }
            "--events" => {
                let value = it
                    .next()
                    .with_context(|| format!("args: {a} needs a value"))?;
                events.push(value.clone());
                info.extend([a.clone(), value.clone()]);
                run = true;
            }
            "--query" | "--group-by" | "--head" => {
                let value = it
                    .next()
                    .with_context(|| format!("args: {a} needs a value"))?;
                events.extend([a.clone(), value.clone()]);
            }
            // Of `report` alone (`report_command`).
            "--field" => {
                it.next()
                    .with_context(|| format!("args: {a} needs a value"))?;
            }
            "--unscanned" | "--require-externals" => check.push(a.clone()),
            "--type" | "--rule" => {
                let value = it
                    .next()
                    .with_context(|| format!("args: {a} needs a value"))?;
                coverage.extend([a.clone(), value.clone()]);
            }
            flag if flag.starts_with('-') => bail!(
                "args: a case's args do not take {flag} (only --strict, --unscanned, \
                 --require-externals, --type T, --rule R, --events PATH, --query Q, --group-by F, --head REV, --field F and paths)"
            ),
            path => {
                for c in [&mut check, &mut coverage, &mut info] {
                    c.push(path.to_string());
                }
            }
        }
    }
    let mut all = vec![("check", check), ("coverage", coverage), ("info", info)];
    if review {
        all.push(("review", review_list));
    }
    if run {
        all.push(("events", events));
    }
    Ok(all)
}

/// `report` with the arguments of a case's `args` it takes: `--strict`, `--events`,
/// `--group-by`, `--head`, `--field` and the paths.
fn report_command(args: &[String]) -> Vec<String> {
    let mut report = vec!["report".to_string()];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--strict" => report.push(a.clone()),
            "--type" | "--rule" | "--query" => {
                it.next();
            }
            "--events" | "--group-by" | "--head" | "--field" => {
                report.push(a.clone());
                report.extend(it.next().cloned());
            }
            flag if flag.starts_with('-') => {}
            path => report.push(path.to_string()),
        }
    }
    report
}

/// A `report` as a case pins it: tyr's version and build left out of the manifest.
fn pinned(v: &mut Value) {
    if let Some(m) = v.get_mut("manifest").and_then(Value::as_object_mut) {
        m.remove("tyr");
        m.remove("build");
    }
}

/// The settings of the run that every child process gets.
struct Env {
    exe: PathBuf,
    config: PathBuf,
    runtime: PathBuf,
    state: PathBuf,
    processes: std::sync::atomic::AtomicUsize,
}

/// What one command gave: its exit status, and its JSON or its error.
struct Output {
    code: i32,
    value: Value,
}

impl Env {
    /// This binary in `dir` with `args`, as JSON, without colour; none of tyr's or git's
    /// environment variables but the run's own configuration, runtime and state
    /// directories, so that nothing of the user's settings changes a report.
    fn run(&self, dir: &Path, args: &[String]) -> Result<Output> {
        let mut c = Command::new(&self.exe);
        for (name, _) in std::env::vars_os() {
            let n = name.to_string_lossy();
            if n.starts_with("TYR_") || n.starts_with("GIT_") {
                c.env_remove(&name);
            }
        }
        c.env("TYR_CONFIG", &self.config)
            .env("TYR_RUNTIME_DIR", &self.runtime)
            .env("TYR_STATE_DIR", &self.state)
            .env("NO_COLOR", "1")
            .current_dir(dir)
            .args(args)
            .args(["--format", "json", "--color", "never"])
            .stdin(std::process::Stdio::null());
        self.processes
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let o = c
            .output()
            .with_context(|| format!("cannot run {}", self.exe.display()))?;
        let code = o.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&o.stdout);
        let stderr = String::from_utf8_lossy(&o.stderr);
        let value = match serde_json::from_str::<Value>(&stdout) {
            Ok(v) if !stdout.trim().is_empty() => v,
            _ if code == 2 && stdout.trim().is_empty() => {
                let message = stderr
                    .trim()
                    .strip_prefix("error: ")
                    .unwrap_or(stderr.trim());
                json!({"error": message})
            }
            _ => json!({"output": stdout, "error output": stderr}),
        };
        Ok(Output { code, value })
    }
}

/// The ways a report may write the case's directory: as given, its real path, and that
/// without Windows' `\\?\`; the longest first.
fn roots(dir: &Path) -> Vec<String> {
    let mut all = vec![dir.to_string_lossy().into_owned()];
    if let Ok(real) = tyr_core::store::canonical(dir) {
        let real = real.to_string_lossy().into_owned();
        all.extend(real.strip_prefix(r"\\?\").map(str::to_string));
        all.push(real);
    }
    all.sort_by_key(|r| std::cmp::Reverse(r.len()));
    all.dedup();
    all
}

/// Every string in `v` with the case's directory written `<case>` and its separators as
/// `/`, as the cases are written.
fn normalised(v: &mut Value, roots: &[String]) {
    match v {
        Value::String(s) => {
            // First in a command, where it may be in quotes, with a `\` doubled (`in_own_directory`).
            for root in roots {
                if let Some(word) = tyr_core::api::projects::dir_word(Path::new(root)).text() {
                    *s = s.replace(&format!("-C {word}"), "-C <case>");
                }
            }
            if let Some(root) = roots.iter().find(|r| s.contains(r.as_str())) {
                *s = s.replace(root.as_str(), "<case>").replace('\\', "/");
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| normalised(v, roots)),
        Value::Object(o) => o.values_mut().for_each(|v| normalised(v, roots)),
        _ => {}
    }
}

/// The reports a case's commands gave in `dir`, normalised and shaped as `expected.json`
/// holds them, with each command's exit status; with `report`, the baseline report last.
fn reports(
    env: &Env,
    dir: &Path,
    args: &[String],
    review: Review,
    report: bool,
) -> Result<(Value, Vec<i32>)> {
    let roots = roots(dir);
    let mut got = serde_json::Map::new();
    let mut codes = Vec::new();
    for (name, args) in commands(args, review != Review::No)? {
        let mut out = env.run(dir, &args)?;
        if name == "info"
            && let Some(o) = out.value.as_object_mut()
        {
            // The time it took, the root and the coverage (in full beside it) aside.
            for k in ["timing", "project", "coverage"] {
                o.remove(k);
            }
        }
        normalised(&mut out.value, &roots);
        got.insert(name.to_string(), out.value);
        codes.push(out.code);
    }
    // A model that reviews no link type lists nothing but the note, and the links other
    // projects write here: without those, the case pins no review. An error stays, as of any
    // command: a new case must not be written without the list that failed.
    let unreviewed = |v: &Value| v.get("note").is_some() && v.get("elsewhere").is_none();
    if review == Review::IfReviewed && got.get("review").is_some_and(unreviewed) {
        got.remove("review");
        codes.remove(3);
    }
    if report {
        let mut out = env.run(dir, &report_command(args))?;
        pinned(&mut out.value);
        normalised(&mut out.value, &roots);
        got.insert("report".to_string(), out.value);
        codes.push(out.code);
    }
    // A project that does not open: each command gives the same error, and so does `info`
    // without the case's arguments (an error of a path given is not one of opening).
    let errors: Vec<Value> = (got.values())
        .filter(|v| v.as_object().is_some_and(|o| o.len() == 1))
        .filter_map(|v| v.get("error").cloned())
        .collect();
    if errors.len() == codes.len() && errors.windows(2).all(|w| w[0] == w[1]) {
        let mut bare = env.run(dir, &["info".to_string()])?.value;
        normalised(&mut bare, &roots);
        if bare.get("error") == Some(&errors[0]) {
            return Ok((json!({"open": {"error": errors[0]}}), codes));
        }
    }
    Ok((Value::Object(got), codes))
}

/// The exit status each command must give for the reports `want`: 2 for an error, 1 for
/// a check or `events` that fails and, with `strict`, for a coverage with a rule that misses
/// more than its known gaps (or no rule) and a list of links to review that is not empty, else 0. Read from
/// the JSON, apart from the code that decides it in tyr.
fn wanted_codes(want: &Value, review: bool, strict: bool) -> Vec<i32> {
    let incomplete = |v: &Value| match v["rules"].as_array() {
        Some(rules) => {
            // What is neither covered nor listed as known.
            let known = |r: &Value| -> u64 {
                (r["known_gaps"].as_array().into_iter().flatten())
                    .filter_map(|g| g["count"].as_u64())
                    .sum()
            };
            rules.is_empty()
                // Items that may be missing from the counts, and the like.
                || v.get("doubts").is_some()
                || rules.iter().any(|r| {
                    let total = r["total"].as_u64().unwrap_or(0);
                    total == 0
                        || r["covered"].as_u64().map(|c| c + known(r)) != Some(total)
                        || r["unavailable"].as_array().is_some_and(|u| !u.is_empty())
                })
        }
        None => true,
    };
    let waiting = |v: &Value| {
        ["links", "skipped"]
            .iter()
            .any(|k| v[k].as_array().is_some_and(|l| !l.is_empty()))
    };
    let mut names = vec!["check", "coverage", "info"];
    if review {
        names.push("review");
    }
    if want.get("events").is_some() {
        names.push("events");
    }
    if want.get("report").is_some() {
        names.push("report");
    }
    (names.iter())
        .map(|n| {
            let v = want.get("open").unwrap_or(&want[n]);
            if v.get("error").is_some() {
                2
            } else if (*n == "check" || *n == "events") && v["ok"] == json!(false)
                || strict && *n == "coverage" && incomplete(v)
                || strict && *n == "review" && waiting(v)
            {
                1
            } else {
                0
            }
        })
        .collect()
}

/// What differs between `want` and `got`, one entry per report, as lines of `want`
/// missing (`-`) and lines added (`+`).
fn differences(want: &Value, got: &Value) -> Vec<String> {
    if want == got {
        return Vec::new();
    }
    let keys: std::collections::BTreeSet<&String> = (want.as_object().into_iter())
        .chain(got.as_object())
        .flat_map(|o| o.keys())
        .collect();
    let mut out = Vec::new();
    for k in keys {
        let (w, g) = (want.get(k), got.get(k));
        if w == g {
            continue;
        }
        let text = |v: Option<&Value>| match v {
            Some(v) => serde_json::to_string_pretty(v).unwrap_or_default(),
            None => String::new(),
        };
        out.push(format!("{k}:\n{}", line_diff(&text(w), &text(g))));
    }
    out
}

/// The lines of `got` that `want` lacks (`+`) and the other way round (`-`), in order,
/// with the two lines around each change.
fn line_diff(want: &str, got: &str) -> String {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    let mut lines: Vec<(char, &str)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < w.len() || j < g.len() {
        if i < w.len() && j < g.len() && w[i] == g[j] {
            lines.push((' ', w[i]));
            (i, j) = (i + 1, j + 1);
        } else if j < g.len() && !w[i..].contains(&g[j]) {
            lines.push(('+', g[j]));
            j += 1;
        } else if i < w.len() {
            lines.push(('-', w[i]));
            i += 1;
        } else {
            lines.push(('+', g[j]));
            j += 1;
        }
    }
    let near = |k: usize| {
        let (from, to) = (k.saturating_sub(2), (k + 3).min(lines.len()));
        lines[from..to].iter().any(|(c, _)| *c != ' ')
    };
    let mut out = String::new();
    let mut gap = false;
    for (k, (c, l)) in lines.iter().enumerate() {
        if near(k) {
            out += &format!("{c} {l}\n");
            gap = false;
        } else if !gap {
            out += "  …\n";
            gap = true;
        }
    }
    out
}

/// What is wrong with the exit status `have` of the command `name`, if it is not `want`.
fn wrong_status(name: &str, have: i32, want: i32) -> Option<String> {
    (have != want).then(|| format!("{name}: exit status {have}, expected {want}"))
}

/// One run of a case: its directory, what differs from its expected reports and exit
/// statuses, and the reports as given (compared with those of the other run).
fn run_case(env: &Env, case: &Case, dir: &Path) -> Result<(Vec<String>, Value)> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    if change::has_history(case) {
        return change::run(env, case, dir);
    }
    case.lay_out(dir)?;
    let want = case.wanted();
    if !case.has_report() {
        // A team's new case: its reports as given, for `--bless`, with the links to review
        // where its model reviews a link type (else `review --list` lists only a note).
        let (got, codes) = reports(env, dir, &case.args(), Review::IfReviewed, true)?;
        return Ok((Vec::new(), json!({"reports": got, "codes": codes})));
    }
    let review = want.get("review").is_some();
    let report = want.get("report").is_some();
    let asked = if review { Review::Yes } else { Review::No };
    let (got, codes) = reports(env, dir, &case.args(), asked, report)?;
    let mut wrong = differences(&want, &got);
    let wanted = wanted_codes(&want, review, case.args().iter().any(|a| a == "--strict"));
    let mut names: Vec<&str> = (commands(&case.args(), review)?.iter())
        .map(|c| c.0)
        .collect();
    if report {
        names.push("report");
    }
    for ((name, have), want) in names.iter().zip(&codes).zip(&wanted) {
        wrong.extend(wrong_status(name, *have, *want));
    }
    // The codes its `codes` names must be among those the check gives, or `events`.
    let given: Vec<&str> = (got["check"]["diagnostics"].as_array().into_iter().flatten())
        .chain(
            got["events"]["diagnostics"]
                .as_array()
                .into_iter()
                .flatten(),
        )
        .filter_map(|d| d["code"].as_str())
        .collect();
    for c in (case.expected["codes"].as_array().into_iter().flatten()).filter_map(|c| c.as_str()) {
        if !given.contains(&c) {
            wrong.push(format!("codes: {c} is not reported"));
        }
    }
    if given.iter().any(|c| fixed_by_check(c)) {
        wrong.extend(left_after_fix(env, case, &dir.with_extension("fix"))?);
    }
    Ok((wrong, json!({"reports": got, "codes": codes})))
}

/// Whether `check --fix` takes away the diagnostics of `code`.
fn fixed_by_check(code: &str) -> bool {
    (tyr_core::diagnostic::FIXED_BY_CHECK.iter()).any(|c| c.as_str() == code)
}

/// What `check --fix` got wrong on a copy of the case ([`wrong_fix`]).
fn left_after_fix(env: &Env, case: &Case, dir: &Path) -> Result<Vec<String>> {
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    case.lay_out(dir)?;
    let check = &commands(&case.args(), false)?[0].1;
    let mut fix: Vec<String> = check.iter().cloned().chain(["--fix".into()]).collect();
    // With paths it changes the list of known gaps only when that is one of them.
    let list = tyr_core::known_gaps::FILE;
    if check[1..].iter().any(|a| !a.starts_with('-')) && dir.join(list).is_file() {
        fix.push(list.into());
    }
    let roots = roots(dir);
    let run = |args: &[String]| -> Result<Output> {
        let mut out = env.run(dir, args)?;
        normalised(&mut out.value, &roots);
        Ok(out)
    };
    // In this order: each finds what the one before it left.
    Ok(wrong_fix(&[
        run(check)?,
        run(&fix)?,
        run(check)?,
        run(&fix)?,
    ]))
}

/// What is wrong with `out`, if it is not the result of a check: an error, no result, or an
/// exit status other than its `ok` says. `step` names the command.
fn no_check(step: &str, out: &Output) -> Option<String> {
    let v = &out.value;
    match (v["ok"].as_bool(), v["diagnostics"].is_array()) {
        (Some(ok), true) => wrong_status(step, out.code, i32::from(!ok)),
        _ => Some(match v["error"].as_str() {
            Some(e) => format!("{step}: exit status {}, an error: {e}", out.code),
            None => format!(
                "{step}: exit status {}, no result of a check: {v}",
                out.code
            ),
        }),
    }
}

/// What is wrong with a `check --fix`, from the check before it, what it gave, the check after it
/// and what a second `--fix` gave: one of them no result of a check ([`no_check`]; the case's
/// own check gave one, or it was not fixed), a code it was to fix still reported, a diagnostic
/// of another code added or taken away, or the second `--fix` changing more.
fn wrong_fix(steps: &[Output; 4]) -> Vec<String> {
    let names = [
        "the check before --fix",
        "check --fix",
        "the check after --fix",
        "a second check --fix",
    ];
    let mut wrong: Vec<String> = (names.iter().zip(steps))
        .filter_map(|(name, out)| no_check(name, out))
        .collect();
    let [before, _, after, again] = steps.each_ref().map(|out| &out.value);
    // Code and message, without the place: a fix that rewrites a tag moves lines.
    let others = |v: &Value| {
        let mut list: Vec<String> = (v["diagnostics"].as_array().into_iter().flatten())
            .filter(|d| !d["code"].as_str().is_some_and(fixed_by_check))
            .map(|d| format!("{} {}", d["code"], d["message"]))
            .collect();
        list.sort();
        list
    };
    for d in (after["diagnostics"].as_array().into_iter().flatten())
        .filter(|d| d["code"].as_str().is_some_and(fixed_by_check))
        .filter(|d| !(d["message"].as_str()).is_some_and(tyr_core::diagnostic::left_to_the_user))
    {
        wrong.push(format!(
            "check --fix: {} is still reported: {}",
            d["code"], d["message"]
        ));
    }
    if others(before) != others(after) {
        wrong.push(format!(
            "check --fix: other diagnostics changed: {:?} became {:?}",
            others(before),
            others(after)
        ));
    }
    let more = again["fixed"].as_array().map_or(0, Vec::len);
    if more > 0 {
        wrong.push(format!(
            "check --fix: a second --fix changed {more} more files"
        ));
    }
    wrong
}

/// Whether the run found the control's one wrong line, and nothing else: its
/// `expected.json` (a copy of the case `invalid-field-value`'s) puts the second
/// diagnostic on line 10, where the check reports line 9.
fn noticed(differences: &[String]) -> bool {
    match differences {
        [d] => {
            d.starts_with("check:\n")
                && d.lines()
                    .any(|l| l.starts_with('-') && l.contains("\"line\": 10,"))
                && d.lines()
                    .any(|l| l.starts_with('+') && l.contains("\"line\": 9,"))
        }
        _ => false,
    }
}

/// A job of the run: a case, its run (1 or 2), and where it goes.
enum Job<'a> {
    Case(&'a Case, usize),
    Built(&'a built::Built, usize),
}

/// What one run of a case found: what went wrong and the reports it gave, or why it did
/// not run.
type Ran = Result<(Vec<String>, Value), String>;

/// What a job found: the case's name, the run, and what it found.
type Found = (String, usize, Ran);

/// Run every job on `threads` threads.
fn run_jobs(env: &Env, work: &Path, jobs: &[Job], threads: usize) -> Vec<Found> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let found = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(job) = jobs.get(i) else { break };
                    let dir = work.join(format!("{i}"));
                    let (name, run, r) = match job {
                        Job::Case(case, run) => (
                            case.name.clone(),
                            *run,
                            run_case(env, case, &dir.join("case")).map_err(|e| format!("{e:#}")),
                        ),
                        Job::Built(b, run) => (
                            format!("{RUN_TIME}{}", b.name),
                            *run,
                            b.run(env, &dir.join("case")),
                        ),
                    };
                    // Errors name the case's directory, which differs between runs.
                    let r = r.map_err(|e| {
                        let case = dir.join("case").display().to_string();
                        e.replace(&case, "<case>")
                            .replace(&work.display().to_string(), "<work>")
                    });
                    // A case's files are gone once it has run; a directory left made
                    // unreadable by a built case is made readable first.
                    built::restore(&dir);
                    let _ = std::fs::remove_dir_all(&dir);
                    found
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((name, run, r));
                }
            });
        }
    });
    let mut found = found.into_inner().unwrap_or_else(|e| e.into_inner());
    found.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    found
}

/// The directory the run works in: a new one in `--work DIR` or the system's temporary
/// directory, refused inside a git work tree or below a `tyr-projects.yml`, which would
/// change what a case reports.
fn work_dir(asked: Option<&Path>) -> Result<PathBuf> {
    let parent = match asked {
        Some(p) => std::env::current_dir()?.join(p),
        None => std::env::temp_dir(),
    };
    std::fs::create_dir_all(&parent)
        .with_context(|| format!("cannot create {}", parent.display()))?;
    // Its real path, with Windows' long names (a temporary directory may be given in
    // short ones) but without `\\?\` before a drive, which not every program takes as a
    // current directory.
    let parent = tyr_core::store::canonical(&parent)
        .with_context(|| format!("cannot read {}", parent.display()))?;
    let parent = match parent.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(p) if !p.starts_with("UNC") => PathBuf::from(p),
        _ => parent,
    };
    for dir in parent.ancestors() {
        for name in [
            ".git",
            "tyr-projects.yml",
            "tyr-model.yaml",
            "tyr-index.yaml",
        ] {
            if dir.join(name).exists() {
                bail!(
                    "{} is below {}, which would change what the cases report: \
                     give a directory outside it with `tyr self-test --work DIR`",
                    parent.display(),
                    dir.join(name).display()
                );
            }
        }
    }
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // Short: the scale case's tree is deep, and Windows' paths are limited.
    let work = parent.join(format!(
        "tyr-st-{}-{}",
        std::process::id(),
        stamp % 1_000_000
    ));
    std::fs::create_dir(&work).with_context(|| format!("cannot create {}", work.display()))?;
    Ok(work)
}

/// `tyr self-test`: the report, and whether it passed.
pub(crate) fn self_test(options: &Options) -> Result<(Report, bool)> {
    let started = std::time::Instant::now();
    let date = utc_now();
    let exe = std::env::current_exe().context("cannot tell where this tyr is")?;
    let binary = std::fs::read(&exe).with_context(|| format!("cannot read {}", exe.display()))?;
    let index: Index = serde_json::from_str(embedded::INDEX).context("validation/index.json")?;
    let work = work_dir(options.work.as_deref())?;
    let result = (|| {
        let config = work.join("tyr-config.yml");
        std::fs::write(&config, "")?;
        let env = Env {
            exe: exe.clone(),
            config,
            runtime: work.join("runtime"),
            state: work.join("state"),
            processes: Default::default(),
        };
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        // The control first: a run that does not notice it proves nothing.
        let control = embedded_cases("control").into_iter().next();
        let control = control.context("no control case is embedded")?;
        let control = Case::from_files("control", control.1, false)?;
        let differences = run_case(&env, &control, &work.join("control"))?.0;
        let control = Control {
            noticed: noticed(&differences),
            differences,
        };
        let cases: Vec<Case> = (embedded_cases("cases").into_iter())
            .map(|(name, files)| Case::from_files(&name, files, false))
            .collect::<Result<_>>()?;
        let team = match &options.cases {
            Some(dir) => team_cases(dir)?,
            None => Vec::new(),
        };
        let built = built::all();
        let mut jobs = Vec::new();
        for run in [1, 2] {
            jobs.extend(cases.iter().map(|c| Job::Case(c, run)));
            jobs.extend(built.iter().map(|b| Job::Built(b, run)));
        }
        let found = run_jobs(&env, &work.join("runs"), &jobs, threads);
        let jobs: Vec<Job> = (1..=2)
            .flat_map(|run| team.iter().map(move |c| Job::Case(c, run)))
            .collect();
        let team_found = run_jobs(&env, &work.join("team"), &jobs, threads);
        let team = team_results(&team, team_found, options)?;
        let processes = env.processes.load(std::sync::atomic::Ordering::Relaxed);
        Ok::<_, anyhow::Error>((control, found, team, processes))
    })();
    built::restore(&work);
    let _ = std::fs::remove_dir_all(&work);
    let (control, found, team, processes) = result?;
    let results = results(&index, &binary, control, found, team);
    let passed = results.verdict == "pass";
    let digest = digest(&results);
    let (system, system_version) = system();
    let report = Report {
        results,
        results_sha256: digest,
        run: Run {
            date,
            seconds: (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
            binary: exe.display().to_string(),
            work: work.display().to_string(),
            system,
            system_version,
            processes,
            team_cases: (options.cases.as_ref()).map(|d| d.display().to_string()),
        },
    };
    Ok((report, passed))
}

/// SHA-256 of the results as compact JSON, keys sorted.
fn digest(results: &Results) -> String {
    let v = sorted(serde_json::to_value(results).unwrap_or_default());
    tyr_core::model::sha256_hex(v.to_string().as_bytes())
}

/// `v` with the keys of every object in sorted order, whatever order serde_json's map
/// keeps (with its `preserve_order` feature, the order of insertion).
fn sorted(v: Value) -> Value {
    match v {
        Value::Object(o) => {
            let mut entries: Vec<(String, Value)> = o.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Value::Object(entries.into_iter().map(|(k, v)| (k, sorted(v))).collect())
        }
        Value::Array(a) => Value::Array(a.into_iter().map(sorted).collect()),
        v => v,
    }
}

/// The verdict of each case from its two runs, and of each requirement and use.
fn results(
    index: &Index,
    binary: &[u8],
    control: Control,
    found: Vec<Found>,
    team_cases: Vec<CaseResult>,
) -> Results {
    let (tyr, build) = (env!("CARGO_PKG_VERSION"), crate::cli::build_commit());
    let by_name: BTreeMap<&str, &IndexCase> =
        (index.cases.iter()).map(|c| (c.case.as_str(), c)).collect();
    // Each case's two runs.
    let mut runs: BTreeMap<String, Vec<Ran>> = BTreeMap::new();
    for (name, _, r) in found {
        runs.entry(name).or_default().push(r);
    }
    let mut cases = Vec::new();
    let mut every = Vec::new();
    for (name, runs) in runs {
        let (verdict, reason, differences) = verdict_of(&runs);
        if verdict == "fail" && !name.starts_with(RUN_TIME) {
            every.push(name.clone());
        }
        let item = by_name.get(name.as_str());
        cases.push(CaseResult {
            case: name.clone(),
            title: item.map(|c| c.title.clone()).unwrap_or_default(),
            verifies: item.map(|c| c.verifies.clone()).unwrap_or_default(),
            verdict: verdict.to_string(),
            reason,
            differences,
            expects_error: false,
        });
    }
    // What is checked over every case: each passed, twice the same.
    if let Some(item) = by_name.get(EVERY_CASE) {
        cases.insert(
            0,
            CaseResult {
                case: EVERY_CASE.to_string(),
                title: item.title.clone(),
                verifies: item.verifies.clone(),
                verdict: if every.is_empty() { "pass" } else { "fail" }.to_string(),
                reason: None,
                differences: (every.iter()).map(|n| format!("case {n} failed")).collect(),
                expects_error: false,
            },
        );
    }
    let verdict_by_case: BTreeMap<&str, &str> = (cases.iter())
        .map(|c| (c.case.as_str(), c.verdict.as_str()))
        .collect();
    let requirements: BTreeMap<&str, RequirementResult> = (index.requirements.iter())
        .map(|r| {
            let verdicts: Vec<&str> = (r.cases.iter())
                .map(|c| {
                    verdict_by_case
                        .get(c.as_str())
                        .copied()
                        .unwrap_or("not run")
                })
                .collect();
            let verdict = if verdicts.contains(&"fail") {
                "fail"
            } else if verdicts.contains(&"pass") {
                "pass"
            } else {
                "not run"
            };
            let result = RequirementResult {
                key: r.key.clone(),
                title: r.title.clone(),
                cases: r.cases.clone(),
                verdict: verdict.to_string(),
            };
            (r.key.as_str(), result)
        })
        .collect();
    let uses: Vec<UseResult> = (index.uses.iter())
        .map(|u| UseResult {
            use_: u.use_.clone(),
            name: u.name.clone(),
            requirements: (u.requirements.iter())
                .filter_map(|k| requirements.get(k.as_str()))
                .map(|r| RequirementResult {
                    key: r.key.clone(),
                    title: r.title.clone(),
                    cases: r.cases.clone(),
                    verdict: r.verdict.clone(),
                })
                .collect(),
        })
        .collect();
    // `*` is a summary, not a case of its own.
    let counted = || cases.iter().filter(|c| c.case != EVERY_CASE);
    let count = |v: &str| counted().filter(|c| c.verdict == v).count();
    let (passed, failed, not_run) = (count("pass"), count("fail"), count("not run"));
    // A requirement whose cases could not run here (no git, say) is not run, not failed.
    let every_requirement = (requirements.values()).all(|r| r.verdict != "fail");
    // A case blessed was compared with nothing: the run that checks it comes after.
    let team_failed = (team_cases.iter()).any(|c| c.verdict == "fail" || c.verdict == "blessed");
    let verdict = if control.noticed && failed == 0 && !team_failed && every_requirement {
        "pass"
    } else {
        "fail"
    };
    Results {
        tyr: tyr.to_string(),
        build: build.map(str::to_string),
        target: TARGET.to_string(),
        binary_sha256: tyr_core::model::sha256_hex(binary),
        cases_sha256: files_sha256(),
        index_sha256: tyr_core::model::sha256_hex(embedded::INDEX.as_bytes()),
        verdict: verdict.to_string(),
        not_tested: not_tested(requirements.values(), &cases, "not run"),
        partly_tested: not_tested(requirements.values(), &cases, "pass"),
        control,
        passed,
        failed,
        not_run,
        uses,
        cases,
        team_cases,
        known_issues: known::of_version(&index.known_issues, tyr),
        known_issues_list: tyr_core::written::tree::KNOWN_ISSUES.to_string(),
    }
}

/// A team's cases: each directory in `dir` (not hidden), by its name, with every file
/// below it.
fn team_cases(dir: &Path) -> Result<Vec<Case>> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .with_context(|| format!("cannot read the cases in {}", dir.display()))?
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    if names.is_empty() {
        bail!(
            "no cases in {}: each case is a directory holding a project and its \
             expected.json",
            dir.display()
        );
    }
    names
        .iter()
        .map(|n| {
            let mut files = Vec::new();
            read_files(&dir.join(n), "", &mut files)?;
            Case::from_files(n, files, true)
        })
        .collect()
}

/// Every file below `dir` (not following symbolic links), by its path below it with `/`.
fn read_files(dir: &Path, prefix: &str, files: &mut Vec<(String, Vec<u8>)>) -> Result<()> {
    for e in std::fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let e = e?;
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        let kind = e.file_type()?;
        if kind.is_dir() {
            read_files(&e.path(), &format!("{name}/"), files)?;
        } else if kind.is_file() {
            let bytes = std::fs::read(e.path())
                .with_context(|| format!("cannot read {}", e.path().display()))?;
            files.push((name, bytes));
        }
    }
    Ok(())
}

/// The verdict of each team case from its two runs; with `--bless`, the expected report
/// of each new one written, when its two runs agree and it is a report, or the error that
/// the case says it expects: a mistyped path would else be pinned as what tyr must say.
fn team_results(cases: &[Case], found: Vec<Found>, options: &Options) -> Result<Vec<CaseResult>> {
    let mut runs: BTreeMap<String, Vec<Ran>> = BTreeMap::new();
    for (name, _, r) in found {
        runs.entry(name).or_default().push(r);
    }
    let mut results = Vec::new();
    for case in cases {
        let runs = runs.remove(&case.name).unwrap_or_default();
        let (mut verdict, reason, mut differences) = verdict_of(&runs);
        if let Some(other) = case
            .expected
            .get("expects")
            .filter(|_| !case.expects_error())
        {
            verdict = "fail";
            differences.push(format!(
                "expected.json: `expects` takes only \"error\", not {other}"
            ));
        }
        if case.has_report() && case.expects_error() && only_errors(&case.wanted()).is_empty() {
            verdict = "fail";
            differences.push(
                "expected.json says `\"expects\": \"error\"`, but holds no report that is one"
                    .to_string(),
            );
        }
        if !case.has_report() && verdict == "pass" {
            let reports = match runs.first() {
                Some(Ok((_, given))) => &given["reports"],
                _ => &Value::Null,
            };
            let errors = only_errors(reports);
            // What a command gave that is not JSON (`Env::run`) is no report, whatever the case
            // is about.
            let unread = (reports.as_object().into_iter().flatten())
                .find(|(_, v)| v.get("error output").is_some())
                .map(|(command, v)| format!("`tyr {command}` gave no JSON: {v}"));
            // One error among reports is as likely a mistake in the case as all of them.
            let every = Some(errors.len()) == reports.as_object().map(|o| o.len());
            let unexpected = match (errors.first(), case.expects_error()) {
                (Some((command, e)), false) => Some(format!(
                    "{} an error: {e}\nIf the case is about that error, add \
                     `\"expects\": \"error\"` to expected.json",
                    match every {
                        true => "every command gave".to_string(),
                        false => format!("`tyr {command}` gave only"),
                    }
                )),
                (None, true) => Some(
                    "expected.json says `\"expects\": \"error\"`, but no command gave only an error"
                        .to_string(),
                ),
                _ => None,
            };
            let unexpected = unread.or(unexpected);
            match (options.bless, options.cases.as_ref(), runs.first()) {
                (true, _, _) if unexpected.is_some() => {
                    verdict = "fail";
                    differences.extend(unexpected);
                }
                (true, Some(dir), Some(Ok((_, given)))) => {
                    let path = dir.join(&case.name).join("expected.json");
                    let text = expected_text(&case.expected, &given["reports"]);
                    let tmp = path.with_extension("json.new");
                    std::fs::write(&tmp, &text)
                        .and_then(|()| std::fs::rename(&tmp, &path))
                        .with_context(|| format!("cannot write {}", path.display()))?;
                    verdict = "blessed";
                    differences.push(
                        "expected.json written from this run: read it, then run `tyr self-test --cases DIR` \
                         without --bless to check against it"
                            .to_string(),
                    );
                }
                _ => {
                    verdict = "fail";
                    differences.push(
                        "no expected report: `tyr self-test --cases DIR --bless` writes \
                         expected.json"
                            .to_string(),
                    );
                }
            }
        }
        results.push(CaseResult {
            case: case.name.clone(),
            title: String::new(),
            verifies: Vec::new(),
            verdict: verdict.to_string(),
            reason,
            differences,
            expects_error: !only_errors(&case.wanted()).is_empty(),
        });
    }
    Ok(results)
}

/// A case's `expected.json`: what was written by hand (`args`, `codes`, `expects`) and the reports,
/// as tyr's own cases are written.
fn expected_text(hand: &Value, reports: &Value) -> String {
    let mut o = serde_json::Map::new();
    o.insert(
        "args".into(),
        hand.get("args").cloned().unwrap_or(json!([])),
    );
    if let Some(codes) = hand.get("codes") {
        o.insert("codes".into(), codes.clone());
    }
    if let Some(expects) = hand.get("expects") {
        o.insert("expects".into(), expects.clone());
    }
    if let Some(r) = reports.as_object() {
        o.extend(r.clone());
    }
    serde_json::to_string_pretty(&Value::Object(o)).unwrap_or_default() + "\n"
}

/// A case's verdict from its runs: `not run` with the reason when it could not be built
/// here, `fail` with what either run found wrong (once where both did) or differed between them,
/// else `pass`.
fn verdict_of(runs: &[Ran]) -> (&'static str, Option<String>, Vec<String>) {
    let wrong_too = |r: &Ran| match r {
        Ok((wrong, _)) => !wrong.is_empty(),
        Err(e) => !e.starts_with(built::NOT_RUN),
    };
    if let Some(Err(why)) = runs.first()
        && let Some(reason) = why.strip_prefix(built::NOT_RUN)
        && !runs.iter().any(wrong_too)
    {
        return ("not run", Some(reason.to_string()), Vec::new());
    }
    let mut differences = Vec::new();
    for (k, r) in runs.iter().enumerate() {
        match r {
            Err(e) if runs.len() > 1 && runs.iter().all(|r| r.as_ref().err() == Some(e)) => {
                if k == 0 {
                    differences.push(format!("both runs: {e}"));
                }
            }
            Err(e) => differences.push(format!("run {}: {e}", k + 1)),
            Ok((wrong, _)) if k == 0 => differences.extend(wrong.iter().cloned()),
            Ok((wrong, _)) => {
                let first = runs[0].as_ref().map_or(&[][..], |(wrong, _)| wrong);
                let only = wrong.iter().filter(|w| !first.contains(w));
                differences.extend(only.map(|w| format!("only in the second run: {w}")));
            }
        }
    }
    if let [Ok((_, first)), Ok((_, second))] = runs
        && first != second
    {
        differences.push(format!(
            "the second run gave other reports:\n{}",
            line_diff(
                &serde_json::to_string_pretty(first).unwrap_or_default(),
                &serde_json::to_string_pretty(second).unwrap_or_default()
            )
        ));
    }
    match differences.is_empty() {
        true => ("pass", None, differences),
        false => ("fail", None, differences),
    }
}

/// The operating system and processor, and the system's version where it can be read.
fn system() -> (String, Option<String>) {
    let system = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    let first_line = |program: &str, args: &[&str]| {
        let o = Command::new(program).args(args).output().ok()?;
        let text = String::from_utf8_lossy(&o.stdout).trim().to_string();
        (o.status.success() && !text.is_empty()).then(|| text.lines().next().unwrap().to_string())
    };
    let version = match std::env::consts::OS {
        "linux" => {
            let release = std::fs::read_to_string("/etc/os-release")
                .ok()
                .and_then(|t| {
                    (t.lines())
                        .find_map(|l| l.strip_prefix("PRETTY_NAME="))
                        .map(|v| v.trim_matches('"').to_string())
                });
            let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
                .ok()
                .map(|k| format!("kernel {}", k.trim()));
            let both: Vec<String> = release.into_iter().chain(kernel).collect();
            (!both.is_empty()).then(|| both.join(", "))
        }
        "macos" => first_line("sw_vers", &["-productVersion"]).map(|v| format!("macOS {v}")),
        "windows" => first_line("cmd", &["/C", "ver"]),
        _ => None,
    };
    (system, version)
}

/// Now in UTC, as `2026-12-13T09:14:03Z`.
fn utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    utc(secs)
}

/// The UTC date and time of `secs` after 1970 (the civil calendar from days, as in
/// Howard Hinnant's `civil_from_days`).
fn utc(secs: u64) -> String {
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// `tyr self-test`: run, print the report and with `--out` write it, with `--events` its
/// events; exit 1 unless it passed. `given` is what `--format` says: with a folder no page, as
/// that gets none.
pub(crate) fn run(options: Options, given: Option<Format>) -> Result<std::process::ExitCode> {
    let format = given.unwrap_or(Format::Text);
    // A path that can't be written is refused before the run.
    let file = match options.out.as_deref() {
        Some(out) if out_file::names_a_file(out) => {
            Some(OutFile::new(out, &std::env::current_dir()?, given)?)
        }
        Some(out) if format == Format::Html => {
            return Err(tyr_core::err!(
                InvalidInput,
                "'{}' is a folder to `tyr self-test`, which writes Markdown and JSON there: for \
                 a page name a file that ends in .html",
                out.display()
            )
            .into());
        }
        _ => None,
    };
    let (report, passed) = self_test(&options)?;
    if let Some(file) = &options.events {
        // Whatever the verdict: a failed run's events are the evidence of its failure. Before
        // the report, which then doesn't replace them where both name one file.
        let index: Index =
            serde_json::from_str(embedded::INDEX).context("validation/index.json")?;
        std::fs::write(file, events::text(&report, &index))
            .with_context(|| format!("cannot write {}", file.display()))?;
    }
    crate::out(&written(&report, file, options.out.as_deref(), format)?)?;
    Ok(match passed {
        true => std::process::ExitCode::SUCCESS,
        false => std::process::ExitCode::from(1),
    })
}

/// Write `report` to `file`, or else to the folder `out`, where one is given, and give what is
/// printed in `format`.
fn written(
    report: &Report,
    file: Option<OutFile>,
    out: Option<&Path>,
    format: Format,
) -> Result<String> {
    let markdown = file::clean(&report::markdown(report));
    let json = out_file::json(report)?;
    let page = || file::sealed(&file::clean(&report::page(report)));
    let mut printed = match format {
        Format::Json => json.clone(),
        Format::Text => markdown.clone(),
        Format::Html if file.is_none() => page(),
        // Its head, below.
        Format::Html => String::new(),
    };
    // The whole report is in the files: here its head, and where they are.
    let text = format == Format::Text || file.is_some() && format == Format::Html;
    if let Some(file) = file {
        match file.format {
            Format::Json => file.write(&json)?,
            Format::Text => file.write(&file::sealed(&markdown))?,
            Format::Html => file.write(&page())?,
        }
        if text {
            printed = format!("{}\n{}", report::head(report), file.written());
        }
    } else if let Some(dir) = out {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let base = format!("tyr-self-test-{}-{TARGET}", report.results.tyr);
        let md = dir.join(format!("{base}.md"));
        let js = dir.join(format!("{base}.json"));
        std::fs::write(&md, &markdown).with_context(|| format!("cannot write {}", md.display()))?;
        std::fs::write(&js, &json).with_context(|| format!("cannot write {}", js.display()))?;
        if text {
            printed = report::head(report);
            printed += &format!("\nwritten: {}\n         {}\n", md.display(), js.display());
        }
    }
    if text {
        // Last too, where whoever only looks at the end of the output reads it.
        if let Some(note) = report::not_tested(&report.results) {
            printed += &format!("\n{note}\n");
        }
    }
    Ok(printed)
}

#[cfg(test)]
mod tests;
