//! `cargo xtask verify`: the checks every change runs, in one command with quiet output.
//!
//! Lanes run in parallel, each with a target directory of its own, so that the build
//! without default features never overwrites `target/debug/tyr`:
//! - `fmt`: `cargo fmt --check`, then the tests of xtask itself;
//! - default: clippy and test with the default features in the usual target directory: the
//!   tests built, then the libraries' and the program's at the same time (`TEST_CALLS`);
//! - slim: clippy and test of `tyr` with `--no-default-features` in `<target>/slim`: its unit
//!   tests, and those of the command line that can end differently there (`verify/slim.rs`);
//!   the rest ran in the default lane. With `--all` all of them, and all crates' (`tyr-core`
//!   and `tyr-server` have no features), with `--full` all crates' clippy;
//! - web (`--web`): the browser app's fmt, test, clippy (native and wasm32) and wasm build:
//!   the quick build (the app's `quick` profile: release without LTO, seconds after a
//!   change), with `--full` the merge build (its `merge` profile: release in 16 units) and
//!   clippy on the Rust CI pins, native and wasm32 (in `crates/tyr-web/target/pinned`),
//!   when rustup has it: the budgets are for the wasm that Rust builds. With `--full --all`
//!   the release build instead, as CI and a release make it.
//!
//! Then, one after another: with `--web` `cargo xtask web` (`--quick`, with `--full`
//! `--merge`), the wasm's size, raw and gzipped, and which build's it is (held to the
//! budgets with `--full`, which needs CI's Rust and wasm-opt: the merge build has been about
//! 1 % larger than the release build, whose size CI checks itself; the quick build's sizes only shown), tyr
//! rebuilt with the app and the browser tests on it (`crates/tyr/tests/browser`: Linux only,
//! and left out, and named, where there is no Chrome); `tyr check --strict --unscanned` and
//! `tyr coverage` (100 %) on the repository; "test events": the outputs of this run's
//! test steps (their logs keep cargo's order: stdout and stderr through one pipe) and
//! the self-test's events (those of the self-test that the tests ran, else of one run for
//! them), the events of the test items written and checked as `cargo
//! xtask test-events --check` does (`events.rs`), then judged by `tyr events`, with
//! `--strict` with `--web` (the default lane runs every test left out without its features); with `--full` the dependency rule of
//! `tyr-core` and `tyr-server` and the workspace's dependencies with the same features
//! with dev-dependencies (else `cargo test` builds a second tyr). `--full` also adds CI's feature matrix (slim lane),
//! tyr-core built for wasm32 and clippy with the Rust CI pins, when rustup has it
//! (default lane, in `<target>/pinned`), as CI's clippy job runs it: without the browser
//! app (`TYR_NO_WEB=1`), and for Windows and macOS too (`--target`, in `<target>/cross`,
//! when rustup has their targets for that Rust).
//!
//! The steps that compile sources the files changed since `main` are not among, and the slim
//! lane, are left out and named (`verify/changed.rs`): documents touch none of them, the
//! browser app's sources only its own, the program's not the app's. `--all` and `--full`
//! run every step; only `--all` also runs the tests a second time that end the same without
//! the front ends. `--web --full --all` is what a release needs.
//!
//! A run keeps to a budget of jobs (`--jobs`, `TYR_VERIFY_JOBS`, else 70 % of the cores),
//! split over the building lanes as cargo's jobs (the web lane, which has the most to
//! build, takes half): several runs at once (agents in their own worktrees) then share the
//! machine instead of each taking all of it. The 70 % costs a run alone no measurable time.
//! The tests take their own count of threads (`TYR_TEST_THREADS`,
//! else [`TEST_THREADS`] or the lane's share if more): most of them wait (sleeps, child
//! processes, watchers) rather than compute.
//!
//! On Linux and macOS the tests of the default and the slim lane keep their temporary files in
//! a folder with a backslash in its name ([`BACKSLASH`]): a test that looks for a path in JSON
//! or in `{:?}` text, where Windows' backslashes stand doubled, fails here already and not only
//! in CI. CI's lanes use the system's own folder.
//!
//! One line per step; a failing step's output is shown trimmed to its end, the whole of
//! it is in `<target>/verify/<step>.log`.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::{WebProfile, binaryen_pin, gzip_size, wasm_opt_hint, wasm_opt_version};

mod changed;
mod growth;
#[path = "../../crates/tyr/tests/browser/program.rs"]
mod program;
mod slim;

use changed::Needs;

/// How the browser app is built: with `--full` the merge build, held to the size budget of
/// the release build, which `--full --all` makes itself; else the quick one.
fn web_profile(opts: &Options) -> WebProfile {
    match (opts.full, opts.all) {
        (true, true) => WebProfile::Release,
        (true, false) => WebProfile::Merge,
        (false, _) => WebProfile::Quick,
    }
}

/// The lines of a failing step's output shown.
const TAIL: usize = 60;
/// CI's budgets for the browser app's wasm, in bytes, after wasm-opt: as built, and
/// gzipped (level 9), as the server sends it. Each about 25 % above the size when set;
/// ci.yml has the same numbers.
const WASM_BUDGET: u64 = 6_000_000;
const WASM_GZIP_BUDGET: u64 = 2_400_000;
/// The browser app's builds on CI's Rust (clippy, and the build measured with `--full`),
/// apart from the builds on the user's Rust.
const WEB_PINNED_DIR: &str = "crates/tyr-web/target/pinned";
/// The default lane's test programs in two calls of `cargo test`, which run at the same time:
/// one alone runs its programs one after the other, and the long ones end with a few long
/// tests on an idle machine. Each call's step, its lane of the test events and its
/// arguments: kinds of target, no names, so that a new program is in one of them. Both select
/// the whole workspace, so the features are the same.
const TEST_CALLS: [(&str, &str, &[&str]); 2] = [
    ("test: libraries", "default-libraries", &["--lib"]),
    (
        "test: program",
        "default-program",
        &["--bins", "--test", "*"],
    ),
];
/// The step of the browser tests, its lane and its arguments: ignored in the other lanes, since
/// they need Chrome and tyr built with the app.
const BROWSER: (&str, &str, &[&str]) = (
    "test: browser",
    "browser",
    &["--test", "browser", "--", "--ignored"],
);
/// The variable that tells the test `self_test_passes_on_this_binary` where to keep the
/// events of its self-test, which "test events" then needs no run of its own for.
const KEEP_SELF_TEST: &str = "TYR_TEST_KEEP_SELF_TEST";
/// Crates `tyr-core` must not depend on (ADR 0003; CI checks the same).
const NOT_IN_CORE: &[&str] = &[
    "clap",
    "clap_complete",
    "ratatui",
    "crossterm",
    "rmcp",
    "tokio",
    "axum",
    "notify",
    "leptos",
    "web-sys",
    "wasm-bindgen",
];
/// Crates `tyr-server` must not depend on.
const NOT_IN_SERVER: &[&str] = &["leptos", "web-sys", "ratatui", "clap"];

pub struct Options {
    pub web: bool,
    pub full: bool,
    /// `--all`: also the steps that the files changed since main cannot touch, the tests that
    /// end the same without the front ends and, with `full`, the app's release build.
    pub all: bool,
    /// `--jobs N`: the run's budget of parallel jobs.
    pub jobs: Option<usize>,
}

/// The share of the machine's cores a run uses unless told otherwise.
const DEFAULT_SHARE_PERCENT: usize = 70;

/// The run's budget of parallel jobs: `--jobs`, else `TYR_VERIFY_JOBS`, else
/// [`DEFAULT_SHARE_PERCENT`] of the cores (at least 2); and where it came from.
fn budget(jobs: Option<usize>) -> Result<(usize, String), String> {
    if let Some(n) = jobs {
        return Ok((n, "--jobs".into()));
    }
    if let Some(v) = std::env::var_os("TYR_VERIFY_JOBS") {
        let v = v.to_string_lossy();
        return match v.trim().parse::<usize>() {
            Ok(n) if n > 0 => Ok((n, "TYR_VERIFY_JOBS".into())),
            _ => Err(format!(
                "TYR_VERIFY_JOBS={v}: expected a number of jobs above 0"
            )),
        };
    }
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let n = (cores * DEFAULT_SHARE_PERCENT / 100).max(2);
    Ok((n, format!("{DEFAULT_SHARE_PERCENT} % of {cores} cores")))
}

/// The test threads a lane gets at least, unless `TYR_TEST_THREADS` says otherwise.
/// Tests mostly wait, so threads beyond the lane's jobs cost little CPU: at 4 jobs, a
/// warm `verify`'s tests took about half the time with 8 threads as with 2. The number
/// is also in `usage`, README.md and the skill `tyr-change` §3.
const TEST_THREADS: usize = 8;

/// `TYR_TEST_THREADS`, the test threads of every lane, if set.
fn test_threads() -> Result<Option<usize>, String> {
    let Some(v) = std::env::var_os("TYR_TEST_THREADS") else {
        return Ok(None);
    };
    let v = v.to_string_lossy();
    match v.trim().parse::<usize>() {
        Ok(n) if n > 0 => Ok(Some(n)),
        _ => Err(format!(
            "TYR_TEST_THREADS={v}: expected a number of threads above 0"
        )),
    }
}

/// The test threads of a lane with `jobs` jobs: `threads` if set, else [`TEST_THREADS`]
/// or `jobs` if more.
fn threads_for(jobs: usize, threads: Option<usize>) -> usize {
    threads.unwrap_or(TEST_THREADS.max(jobs))
}

/// `budget` split over the building lanes, at least 1 each: default and slim, and with
/// `web` the web lane. That one has the most to build, one step after the other, so it
/// takes half, rounded up, but leaves the others their 1; the default lane takes the odd
/// job of the rest.
fn split(budget: usize, web: bool) -> Vec<usize> {
    let web_jobs = match web {
        true => budget.div_ceil(2).min(budget.saturating_sub(2)).max(1),
        false => 0,
    };
    let rest = budget.saturating_sub(web_jobs);
    let mut shares = vec![rest.div_ceil(2).max(1), (rest / 2).max(1)];
    if web {
        shares.push(web_jobs);
    }
    shares
}

/// Takes the steps that `keep` refuses out of `steps`, their names to `left_out`.
fn leave_out(steps: &mut Vec<Step>, left_out: &mut Vec<String>, keep: impl Fn(&str) -> bool) {
    let (kept, left): (Vec<Step>, Vec<Step>) = std::mem::take(steps)
        .into_iter()
        .partition(|s| keep(&s.name));
    *steps = kept;
    left_out.extend(left.into_iter().map(|s| s.name));
}

/// Limits every command of `steps` to `jobs` of cargo's build jobs, and sets their test
/// threads (which the conformance tests also follow), [`threads_for`].
fn limited(mut steps: Vec<Step>, jobs: usize, threads: Option<usize>) -> Vec<Step> {
    for step in &mut steps {
        if let Action::Cmd(c) = &mut step.action {
            jobs_env(c, jobs, threads);
        }
    }
    steps
}

fn jobs_env(c: &mut Command, jobs: usize, threads: Option<usize>) {
    c.env("CARGO_BUILD_JOBS", jobs.to_string())
        .env("RUST_TEST_THREADS", threads_for(jobs, threads).to_string());
}

pub fn usage() -> &'static str {
    "cargo xtask verify [--web] [--full] [--all] [--jobs N]\n  \
     fmt, clippy and test with and without default features (in parallel), then\n  \
     `tyr check --strict --unscanned` and `tyr coverage` on the repository, and\n  \
     the test results as events in target/tyr-events (`xtask test-events`), with\n  \
     the self-test's, judged by `tyr events` (--strict with --web); leaves out,\n  \
     and names, the compiling steps and the lane without default features that\n  \
     the files changed since main cannot touch, and there the tests that end the\n  \
     same in both builds\n  \
     --web     also the browser app: fmt, test, clippy native and wasm32, its quick\n            \
     build (`xtask web --quick`; its size shown) and tyr rebuilt with it\n  \
     --full    also CI's feature matrix, tyr-core for wasm32 and its dependency rule,\n            \
     clippy with CI's pinned Rust when installed, as CI runs it: without\n            \
     the web app (TYR_NO_WEB=1), and for Windows and macOS too (in\n            \
     target/cross, when rustup has their targets); with --web the app's\n            \
     clippy on that Rust too, its merge build on it (`xtask web --merge`:\n            \
     the release build in 16 units, about 1 % larger) held to the size\n            \
     budgets, 6 MB and 2.4 MB gzipped (it needs CI's Rust and wasm-opt),\n            \
     instead of the quick build, telling how much it grew since main\n  \
     --all     leave out no step that the change cannot touch, as --full, and no\n            \
     test that ends the same in both builds; with --web --full the app's\n            \
     release build: what a release needs is --web --full --all\n  \
     --jobs N  the run's jobs (cargo's -j), split over the lanes, with --web\n            \
     half of them to the app's; env TYR_VERIFY_JOBS; default 70 % of the\n            \
     cores. Leave it at the default unless several runs share the\n            \
     machine: then cores / runs each. Each lane's tests run on 8 threads,\n            \
     or its jobs if more (most tests wait), with default features twice\n            \
     that: the libraries' beside the program's; env TYR_TEST_THREADS sets them"
}

/// What a step does: a command, or a check in this process.
enum Action {
    Cmd(Command),
    Check(Box<dyn FnOnce() -> Result<String, String> + Send>),
}

struct Step {
    name: String,
    action: Action,
    /// Whether its output is shown on its line when it passes.
    shown: bool,
    /// Whether it runs at the same time as the step before it in its lane.
    beside: bool,
}

impl Step {
    /// The step, run at the same time as the one before it.
    fn beside(self) -> Step {
        Step {
            beside: true,
            ..self
        }
    }

    /// The step with its output shown on its line when it passes.
    fn shown(self) -> Step {
        Step {
            shown: true,
            ..self
        }
    }
}

/// The result of a step that ran.
struct Done {
    name: String,
    ok: bool,
    time: Duration,
    output: String,
    shown: bool,
}

/// Where the steps' results go, in the order they end.
struct Report {
    log_dir: PathBuf,
    done: Mutex<Vec<Done>>,
    skipped: Mutex<usize>,
    width: usize,
}

impl Report {
    fn line(&self, status: &str, name: &str, time: Option<Duration>) {
        println!("{}", self.text(status, name, time));
    }

    fn text(&self, status: &str, name: &str, time: Option<Duration>) -> String {
        match time {
            Some(t) => format!(
                "{status:<8}{name:<w$}{:>7.1}s",
                t.as_secs_f64(),
                w = self.width
            ),
            None => format!("{status:<8}{name}"),
        }
    }

    fn skip(&self, name: &str) {
        self.line("skipped", name, None);
        *self.skipped.lock().unwrap() += 1;
    }

    fn record(&self, d: Done) {
        let line = self.text(if d.ok { "ok" } else { "FAILED" }, &d.name, Some(d.time));
        if d.ok && d.shown {
            println!("{line}  {}", d.output.trim());
        } else {
            println!("{line}");
        }
        let _ = std::fs::write(self.log_dir.join(log_name(&d.name)), &d.output);
        self.done.lock().unwrap().push(d);
    }

    /// Runs `steps` in order, those marked `beside` with the one before them, stopping after
    /// the first failure and what runs beside it. Returns whether all passed.
    fn lane(&self, steps: Vec<Step>) -> bool {
        let run = |step: Step| {
            let d = run_step(step);
            let ok = d.ok;
            self.record(d);
            ok
        };
        let mut steps = steps.into_iter().peekable();
        while let Some(first) = steps.next() {
            let ok = std::thread::scope(|s| {
                let mut others = Vec::new();
                while let Some(step) = steps.next_if(|s| s.beside) {
                    others.push(s.spawn(move || run(step)));
                }
                let ok = run(first);
                // Each is waited for, whatever the others gave.
                (others.into_iter()).fold(ok, |ok, h| h.join().unwrap_or(false) && ok)
            });
            if !ok {
                for rest in steps {
                    self.skip(&rest.name);
                }
                return false;
            }
        }
        true
    }
}

fn log_name(step: &str) -> String {
    let words: Vec<&str> = step
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    format!("{}.log", words.join("-"))
}

fn run_step(step: Step) -> Done {
    let start = Instant::now();
    let (ok, output) = match step.action {
        // Standard output and error through one pipe: the log keeps cargo's order, so
        // that each test's line follows the `Running` line of its binary (test events).
        Action::Cmd(cmd) => {
            let shown = format!("{cmd:?}");
            let mut bytes = Vec::new();
            match crate::run_merged(cmd, |chunk| bytes.extend_from_slice(chunk)) {
                Ok(status) => (
                    status.success(),
                    String::from_utf8_lossy(&bytes).into_owned(),
                ),
                Err(e) => (false, format!("cannot run {shown}: {e}")),
            }
        }
        Action::Check(f) => match f() {
            Ok(text) => (true, text),
            Err(text) => (false, text),
        },
    };
    Done {
        name: step.name,
        ok,
        time: start.elapsed(),
        output,
        shown: step.shown,
    }
}

/// How the name of the folder for the tests' temporary files begins; the process's number
/// follows, for several runs at once. No letter after the backslash: `echo` in a test's script
/// makes a tab of `\t`.
const BACKSLASH: &str = r"tyr\-verify-";

/// The repository's paths and the commands run in them.
struct Env {
    root: PathBuf,
    cargo: OsString,
    target: PathBuf,
    slim: PathBuf,
    runtime: PathBuf,
    /// The folder of the tests' temporary files, where it is not the system's.
    tmp: Option<PathBuf>,
    /// The run's budget, for the commands run one after another.
    jobs: usize,
    /// `TYR_TEST_THREADS`, if set.
    threads: Option<usize>,
}

impl Env {
    fn new(root: PathBuf, jobs: usize, threads: Option<usize>) -> Env {
        let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(|t| root.join(t))
            .unwrap_or_else(|| root.join("target"));
        // `.cargo/config.toml` sets it for every command cargo runs, this one too.
        let runtime = std::env::var_os("TYR_RUNTIME_DIR")
            .map(|t| root.join(t))
            .unwrap_or_else(|| target.join("tyr-runtime"));
        let tmp = (cfg!(unix)).then(|| {
            let name = format!("{BACKSLASH}{}", std::process::id());
            std::env::temp_dir().join(name)
        });
        Env {
            tmp,
            slim: target.join("slim"),
            root,
            cargo,
            target,
            runtime,
            jobs,
            threads,
        }
    }

    /// Where the test that runs `tyr self-test` keeps its events for this run.
    fn kept_self_test(&self) -> PathBuf {
        self.target.join("verify/self-test-events.log")
    }

    /// The tests that the lane without the front ends leaves to the default one, which end
    /// the same there; `None` with `--all`, which runs them twice.
    fn same_tests(&self, opts: &Options) -> Option<Vec<String>> {
        (!opts.all).then(|| slim::same_tests(&self.root))
    }

    /// `cmd`, a run of tests, with its temporary files in [`Env::tmp`].
    fn in_tmp(&self, mut cmd: Command) -> Command {
        if let Some(tmp) = &self.tmp {
            cmd.env("TMPDIR", tmp);
        }
        cmd
    }

    /// `cargo ARGS` in `dir`.
    fn cargo(&self, dir: &Path, args: &[&str]) -> Command {
        let mut c = Command::new(&self.cargo);
        // Plain text for the logs and the tail shown.
        c.current_dir(dir)
            .args(args)
            .env("CARGO_TERM_COLOR", "never");
        // The whole budget; a lane run beside others sets its share (`limited`).
        jobs_env(&mut c, self.jobs, self.threads);
        c
    }

    fn step(name: &str, cmd: Command) -> Step {
        Step {
            name: name.into(),
            action: Action::Cmd(cmd),
            shown: false,
            beside: false,
        }
    }

    fn check(name: &str, f: impl FnOnce() -> Result<String, String> + Send + 'static) -> Step {
        Step {
            name: name.into(),
            action: Action::Check(Box::new(f)),
            shown: false,
            beside: false,
        }
    }

    /// clippy and test with the default features, in the usual target directory; with
    /// `full` then clippy on CI's Rust `pinned` and the steps `extra`.
    fn default_lane(&self, full: bool, pinned: Option<&str>, extra: Vec<Step>) -> Vec<Step> {
        let r = &self.root;
        let mut steps = vec![
            Env::step(
                "clippy",
                self.cargo(
                    r,
                    &[
                        "clippy",
                        "--all-targets",
                        "--locked",
                        "--",
                        "-D",
                        "warnings",
                    ],
                ),
            ),
            Env::step(
                "tests built",
                self.cargo(r, &["test", "--locked", "--no-run"]),
            ),
        ];
        for (i, (step, _, args)) in TEST_CALLS.into_iter().enumerate() {
            let mut c = self.cargo(r, &["test", "--locked"]);
            c.args(args);
            // Of this lane alone: its tyr is the one the events are of.
            c.env(KEEP_SELF_TEST, self.kept_self_test());
            let step = Env::step(step, self.in_tmp(c));
            steps.push(if i == 0 { step } else { step.beside() });
        }
        // Neither call runs doc tests. There are none; one added would fail here too.
        steps.push(
            Env::step(
                "test: doc tests",
                self.cargo(r, &["test", "--locked", "--doc"]),
            )
            .beside(),
        );
        if full {
            if let Some(v) = pinned {
                steps.push(Env::step(
                    &format!("clippy (Rust {v}, CI's)"),
                    pinned_clippy(r, v, &self.target.join("pinned"), None),
                ));
            }
            steps.extend(extra);
            steps.push(Env::step(
                "tyr-core for wasm32",
                self.cargo(
                    r,
                    &[
                        "build",
                        "-p",
                        "tyr-core",
                        "--target",
                        "wasm32-unknown-unknown",
                        "--locked",
                    ],
                ),
            ));
        }
        steps
    }

    /// clippy and test without default features, in a target directory of their own and
    /// with a runtime directory of their own (lock and registry files of the test copies):
    /// those of `tyr` but for the tests `same`, which end the same as in the default lane;
    /// `None`: of every crate, all of them. With `full` clippy of every crate, CI's feature
    /// matrix and then the steps `extra`.
    fn slim_lane(&self, full: bool, same: Option<&[String]>, extra: Vec<Step>) -> Vec<Step> {
        let slim = |args: &[&str]| {
            let mut c = self.cargo(&self.root, args);
            c.arg("--target-dir")
                .arg(&self.slim)
                .env("TYR_RUNTIME_DIR", self.runtime.join("slim"));
            c
        };
        // Only tyr has features (held by a test in `slim.rs`): the other crates are tested
        // again only when nothing is left out, and linted before a merge too (their
        // dependencies' features differ, their code does not).
        let of = |command: &'static str, every: bool| {
            let mut args = vec![command];
            if !every {
                args.extend(["-p", "tyr"]);
            }
            args
        };
        let mut args = of("clippy", full || same.is_none());
        args.extend(["--all-targets", "--no-default-features", "--locked"]);
        let mut clippy = slim(&args);
        clippy.args(["--", "-D", "warnings"]);
        let mut args = of("test", same.is_none());
        args.extend(["--no-default-features", "--locked"]);
        let mut test = self.in_tmp(slim(&args));
        if let Some(same) = same.filter(|s| !s.is_empty()) {
            test.args(["--", "--exact"]);
            test.args(same.iter().flat_map(|t| ["--skip", t]));
        }
        let mut steps = vec![
            Env::step("clippy --no-default-features", clippy),
            Env::step("test --no-default-features", test),
        ];
        if full {
            for f in ["mcp", "mcp-http", "tui", "webui"] {
                let mut c = slim(&[
                    "clippy",
                    "-p",
                    "tyr",
                    "--all-targets",
                    "--no-default-features",
                    "--features",
                    f,
                    "--locked",
                ]);
                c.args(["--", "-D", "warnings"]);
                steps.push(Env::step(&format!("clippy --features {f}"), c));
            }
        }
        steps.extend(extra);
        steps
    }

    /// clippy on CI's Rust `pinned` for CI's other systems, one step per target rustup
    /// has, all in `<target>/cross` (whose host part they share): CI lints on Windows
    /// and macOS too, and their `cfg` code is never compiled on Linux.
    fn cross_steps(&self, pinned: Option<&str>) -> Vec<Step> {
        let Some(v) = pinned else {
            return Vec::new();
        };
        let cross = self.target.join("cross");
        installed_targets(v, CROSS_TARGETS)
            .into_iter()
            .map(|(os, t)| {
                Env::step(
                    &format!("clippy {os} (Rust {v})"),
                    pinned_clippy(&self.root, v, &cross, Some(t)),
                )
            })
            .collect()
    }

    /// `cargo ARGS` in the browser app, in its own target directory (`crates/tyr-web/
    /// target`, where `xtask web` looks), even when `CARGO_TARGET_DIR` is set: it shares
    /// no build lock with the other lanes.
    fn web_cargo(&self, args: &[&str]) -> Command {
        let mut c = self.cargo(&self.root.join("crates/tyr-web"), args);
        c.env_remove("CARGO_TARGET_DIR");
        c
    }

    /// The browser app's own checks and its wasm build (which `xtask web` then finds
    /// done), of [`web_profile`]; with `--full` also its clippy
    /// on CI's Rust `pinned`, native and wasm32 when `ci_wasm` (CI's Rust has wasm32), as
    /// CI's web job runs it. The build measured is on `ci_wasm` too, as CI builds it: the
    /// budget is for that wasm, and another Rust's differs by tens of kB.
    fn web_lane(&self, opts: &Options, pinned: Option<&str>, ci_wasm: Option<&str>) -> Vec<Step> {
        let (full, profile) = (opts.full, web_profile(opts));
        let wasm = "wasm32-unknown-unknown";
        let pinned_dir = self.root.join(WEB_PINNED_DIR);
        let build = match ci_wasm.filter(|_| full) {
            Some(v) => {
                // Through rustup's `cargo` proxy: `+VERSION` picks the toolchain.
                let mut c = Command::new("cargo");
                c.current_dir(self.root.join("crates/tyr-web"))
                    .arg(format!("+{v}"))
                    .args(["build", "--locked", "--target", wasm])
                    .args(profile.cargo_args())
                    .arg("--target-dir")
                    .arg(&pinned_dir)
                    .env("CARGO_TERM_COLOR", "never")
                    .env_remove("CARGO_TARGET_DIR");
                jobs_env(&mut c, self.jobs, self.threads);
                c
            }
            None => {
                let mut args = vec!["build", "--locked", "--target", wasm];
                args.extend(profile.cargo_args());
                self.web_cargo(&args)
            }
        };
        // With `xtask web`'s flags, which then finds the build done.
        let mut build = build;
        build.env(
            "CARGO_ENCODED_RUSTFLAGS",
            crate::wasm_rustflags(&self.root, profile),
        );
        let mut steps = vec![
            Env::step(
                "web: fmt",
                self.web_cargo(&["fmt", "--check", "--", "--color", "never"]),
            ),
            Env::step("web: test", self.web_cargo(&["test", "--locked"])),
            Env::step(
                "web: clippy",
                self.web_cargo(&[
                    "clippy",
                    "--all-targets",
                    "--locked",
                    "--",
                    "-D",
                    "warnings",
                ]),
            ),
            Env::step(
                "web: clippy wasm32",
                self.web_cargo(&[
                    "clippy", "--target", wasm, "--locked", "--", "-D", "warnings",
                ]),
            ),
            Env::step(
                match profile {
                    WebProfile::Release => "web: wasm build (release)",
                    WebProfile::Merge => "web: wasm build (merge)",
                    _ => "web: wasm build (quick)",
                },
                build,
            ),
        ];
        if let Some(v) = pinned.filter(|_| full) {
            let targets = [("web: clippy", None)]
                .into_iter()
                .chain(ci_wasm.map(|_| ("web: clippy wasm32", Some(wasm))));
            for (name, target) in targets {
                // Through rustup's `cargo` proxy: `+VERSION` picks the toolchain.
                let mut c = Command::new("cargo");
                c.current_dir(self.root.join("crates/tyr-web"))
                    .arg(format!("+{v}"))
                    .args(["clippy", "--locked"])
                    .args(match target {
                        Some(t) => vec!["--target", t],
                        None => vec!["--all-targets"],
                    })
                    .arg("--target-dir")
                    .arg(&pinned_dir)
                    .args(["--", "-D", "warnings"])
                    .env("CARGO_TERM_COLOR", "never")
                    .env_remove("CARGO_TARGET_DIR");
                steps.push(Env::step(&format!("{name} (Rust {v})"), c));
            }
        }
        steps
    }

    /// `cargo xtask web`, the wasm's size, and tyr built with the app. With `--full` the
    /// size is held to the budget of the release build, also of the merge build, which has
    /// been about 1 % larger (CI checks the release build itself); the quick build's size is shown, so that a jump
    /// stands out.
    fn web_tail(&self, opts: &Options, ci_wasm: Option<&str>) -> Vec<Step> {
        let (full, profile) = (opts.full, web_profile(opts));
        let mut web = Command::new(std::env::current_exe().unwrap_or_else(|_| "xtask".into()));
        web.current_dir(&self.root)
            .arg("web")
            .env_remove("CARGO_TARGET_DIR");
        web.args(profile.xtask_flag());
        let ci_rust = ci_wasm.filter(|_| full).map(str::to_string);
        if let Some(v) = &ci_rust {
            // The build of the web lane, on CI's Rust: `xtask web` runs `$CARGO`,
            // here rustup's proxy, which takes the toolchain from `RUSTUP_TOOLCHAIN`.
            web.env("CARGO", "cargo")
                .env("RUSTUP_TOOLCHAIN", v)
                .env_remove("RUSTC")
                .env_remove("RUSTDOC")
                .env("CARGO_TARGET_DIR", self.root.join(WEB_PINNED_DIR));
        }
        let bg = self.root.join("crates/tyr-server/assets/tyr-web_bg.wasm");
        let mut build = self.cargo(&self.root, &["build", "--locked"]);
        build.env("TYR_REQUIRE_WEB", "1");
        let root = self.root.clone();
        let mut browser = self.cargo(&self.root, &["test", "--locked"]);
        browser.args(BROWSER.2);
        vec![
            Env::step("xtask web", web),
            Env::check("wasm size", move || {
                let wasm = std::fs::read(&bg).map_err(|e| format!("{}: {e}", bg.display()))?;
                let size = wasm.len() as u64;
                let gzip = gzip_size(&wasm) as u64;
                let sizes = format!(
                    "tyr-web_bg.wasm of {}: {size} bytes, gzip {gzip}",
                    profile.name()
                );
                if !full {
                    return Ok(format!("{sizes} (the budget is checked with --web --full)"));
                }
                // The budget is for CI's build, which only CI's Rust and CI's wasm-opt
                // make: without wasm-opt the file is 8 % larger, and another Rust or
                // wasm-opt gives tens of kB more or less, enough to pass here and fail
                // there.
                let Some(rust) = &ci_rust else {
                    return Err(format!(
                        "{sizes}, not checked: without CI's Rust for wasm32 the wasm is not \
                         CI's (the note above says what to install)"
                    ));
                };
                let Some(have) = wasm_opt_version() else {
                    return Err(format!(
                        "{sizes}, not checked: without wasm-opt the wasm is not CI's; {}",
                        wasm_opt_hint(&root)
                    ));
                };
                if let Some(pin) = binaryen_pin(&root).filter(|pin| *pin != have) {
                    return Err(format!(
                        "{sizes}, not checked: wasm-opt {have} is not CI's {pin}; {}",
                        wasm_opt_hint(&root)
                    ));
                }
                let now = growth::Size { raw: size, gzip };
                let line = format!(
                    "{sizes}, budgets {WASM_BUDGET} and {WASM_GZIP_BUDGET} (Rust {rust}, \
                     wasm-opt {have}); {}",
                    growth::since_main(&root, profile, now, WASM_GZIP_BUDGET)
                );
                if size < WASM_BUDGET && gzip < WASM_GZIP_BUDGET {
                    Ok(line)
                } else if profile == WebProfile::Merge {
                    Err(format!(
                        "{line}\nThe release build, which ships, is a little smaller: \
                         `cargo xtask verify --web --full --all` measures it"
                    ))
                } else {
                    Err(line)
                }
            })
            .shown(),
            Env::step("build with the web UI", build),
            Env::step(BROWSER.0, browser),
        ]
    }

    /// `tyr check --strict --unscanned` and `tyr coverage` on the repository itself. With `--web`,
    /// tyr is the one the web tail built with the app.
    fn repo_steps(&self) -> Vec<Step> {
        let tyr = |args: &[&str]| {
            let mut c = self.cargo(&self.root, &["run", "-q", "--locked", "--bin", "tyr", "--"]);
            c.args(args);
            c
        };
        let coverage = tyr(&["coverage", "--summary", "--format", "json"]);
        vec![
            Env::step(
                "tyr check --strict --unscanned",
                tyr(&["check", "--strict", "--unscanned"]),
            ),
            Env::check("tyr coverage", move || coverage_complete(coverage)),
        ]
    }

    /// The step "test events": the outputs of this run's test steps (`lanes`: each
    /// lane's name, command and output) as `OS-LANE.txt` in `<target>/tyr-events/`
    /// (emptied first), the self-test's events beside them ([`self_test_events`]), the
    /// events of the test items
    /// written and checked (`cargo xtask test-events --check`), then judged by
    /// `tyr events`, with `--strict` for `--web` (`strict`).
    fn test_events(&self, lanes: Vec<(&'static str, String, String)>, strict: bool) -> Step {
        let tyr = || self.cargo(&self.root, &["run", "-q", "--locked", "--bin", "tyr", "--"]);
        let (mut self_test, list, mut judge) = (tyr(), tyr(), tyr());
        let root = self.root.clone();
        let dir = self.target.join("tyr-events");
        let kept = self.kept_self_test();
        Env::check("test events", move || {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir)
                .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
            for (lane, tool, output) in lanes {
                let source = crate::events::source_line(&root, lane, &tool)?;
                let path = crate::events::lane_file(&dir, lane);
                std::fs::write(&path, format!("{source}\n{output}"))
                    .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
            }
            let cases = dir.join(format!("{}-cases.log", std::env::consts::OS));
            self_test.args(["self-test", "--events"]).arg(&cases);
            let from = self_test_events(&kept, &cases, self_test)?;
            let mapped = crate::events::map(&root, &dir, list)?;
            if !mapped.problems.is_empty() {
                return Err(mapped.text());
            }
            judge.arg("events");
            if strict {
                judge.arg("--strict");
            }
            judge.arg(dir.join("*.log"));
            let o = judge
                .output()
                .map_err(|e| format!("cannot run {judge:?}: {e}"))?;
            let text = String::from_utf8_lossy(&o.stdout).into_owned();
            judged(&text, o.status.success(), strict)
                .map(|said| format!("{said}; {from}"))
                .map_err(|e| format!("{e}\n{text}{}", String::from_utf8_lossy(&o.stderr)))
        })
        .shown()
    }

    /// The dependency rule CI checks with `cargo tree`.
    fn dependency_steps(&self) -> Vec<Step> {
        let mut steps = Vec::new();
        for (krate, banned) in [("tyr-core", NOT_IN_CORE), ("tyr-server", NOT_IN_SERVER)] {
            let tree = self.cargo(
                &self.root,
                &["tree", "-p", krate, "-e", "normal", "--prefix", "none"],
            );
            steps.push(Env::check(&format!("{krate} dependencies"), move || {
                no_banned(tree, krate, banned)
            }));
        }
        let features = |edges: &str| {
            self.cargo(
                &self.root,
                &[
                    "tree",
                    "--workspace",
                    "--target",
                    "all",
                    "-e",
                    edges,
                    "--prefix",
                    "none",
                    "-f",
                    "{p} {f}",
                ],
            )
        };
        let (normal, with_dev) = (features("normal,build"), features("normal,build,dev"));
        steps.push(Env::check("cargo test reuses tyr", move || {
            same_features(normal, with_dev)
        }));
        steps
    }
}

/// What a run does: the steps of its lanes, those after them, and what it leaves out.
struct Plan {
    /// fmt, default, slim and web.
    lanes: [Vec<Step>; 4],
    web_tail: Vec<Step>,
    left_out: Vec<String>,
    /// The browser tests, where they can't run, and why.
    without: Option<String>,
}

/// Why the browser tests can't run here, if they can't.
fn no_browser() -> Option<String> {
    match cfg!(target_os = "linux") {
        true => program::program().err(),
        false => Some("they run on Linux only".into()),
    }
}

impl Env {
    /// The run's steps: those of `opts`, without the ones that `needs` says nothing changed
    /// for. `same`: the tests the slim lane leaves to the default one ([`Env::slim_lane`]);
    /// `no_browser`: why the browser tests can't run.
    fn plan(
        &self,
        opts: &Options,
        needs: Needs,
        same: Option<&[String]>,
        pinned: Option<&str>,
        ci_wasm: Option<&str>,
        no_browser: Option<String>,
    ) -> Plan {
        // With `full`, the cross-target lints go one to each building lane, which take
        // about as long without them: after CI's clippy in the default lane, at the end of
        // the slim lane. They share `<target>/cross`: should they meet, cargo's lock runs
        // one after the other.
        let (mut cross_default, mut cross_slim) = (Vec::new(), Vec::new());
        for (i, step) in self.cross_steps(pinned).into_iter().enumerate() {
            if i % 2 == 0 {
                cross_default.push(step);
            } else {
                cross_slim.push(step);
            }
        }
        let fmt = vec![
            Env::step(
                "fmt",
                self.cargo(&self.root, &["fmt", "--check", "--", "--color", "never"]),
            ),
            // The build tasks' own tests (`release-check` among them), as CI runs them.
            Env::step(
                "xtask tests",
                self.cargo(
                    &self.root,
                    &["test", "--manifest-path", "xtask/Cargo.toml", "--locked"],
                ),
            ),
        ];
        let mut default = self.default_lane(opts.full, pinned, cross_default);
        let mut slim = self.slim_lane(opts.full, same, cross_slim);
        let (mut web, mut web_tail) = match opts.web {
            true => (
                self.web_lane(opts, pinned, ci_wasm),
                self.web_tail(opts, ci_wasm),
            ),
            false => (Vec::new(), Vec::new()),
        };
        let mut left_out = Vec::new();
        leave_out(&mut default, &mut left_out, |s| needs.lint || s != "clippy");
        leave_out(&mut slim, &mut left_out, |_| needs.slim);
        // The app's tests read the whole repository.
        let app = |s: &str| needs.web || matches!(s, "web: fmt" | "web: test");
        leave_out(&mut web, &mut left_out, app);
        leave_out(&mut web_tail, &mut left_out, |_| needs.web);
        // Said by itself: `--all` can't run them either.
        let mut without = None;
        if opts.web && needs.web {
            without = no_browser.map(|why| format!("{}: {why}", BROWSER.0));
            web_tail.retain(|s| without.is_none() || s.name != BROWSER.0);
        }
        Plan {
            lanes: [fmt, default, slim, web],
            web_tail,
            left_out,
            without,
        }
    }
}

/// The Rust of each `dtolnay/rust-toolchain@…` in the text of a workflow.
fn toolchains(workflow: &str) -> impl Iterator<Item = &str> {
    (workflow.split("dtolnay/rust-toolchain@").skip(1))
        .map(|s| s.split_whitespace().next().unwrap_or(""))
}

/// The Rust version CI pins (its workflow's first `dtolnay/rust-toolchain@1.x.y`), if
/// rustup has its clippy; otherwise says why its lints are left out. Its clippy can flag
/// what a newer one no longer does.
fn pinned_rust(root: &Path) -> Option<String> {
    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).ok()?;
    let v = toolchains(&ci)
        .find(|v| v.starts_with(|c: char| c.is_ascii_digit()))?
        .to_string();
    let installed = Command::new("rustup")
        .args(["run", &v, "cargo", "clippy", "--version"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !installed {
        println!(
            "note: no clippy of CI's Rust {v}, its lints are not checked: \
             `rustup toolchain install {v} --profile minimal -c clippy`"
        );
        return None;
    }
    Some(v)
}

/// A system's name in a step's name, and its target triple.
type Target = (&'static str, &'static str);

/// The targets of CI's other systems linted with `--full` (its Windows and macOS jobs run
/// clippy natively; these check the same `cfg` code without their linkers).
const CROSS_TARGETS: &[Target] = &[
    ("windows", "x86_64-pc-windows-gnu"),
    ("macos", "x86_64-apple-darwin"),
];

/// clippy as CI's clippy runs it: Rust `version`, the workspace, and without the browser
/// app (CI has none: `TYR_NO_WEB` makes tyr-server's build script take that path even
/// when `assets/` holds one), in `target_dir`; for `target` when given.
fn pinned_clippy(root: &Path, version: &str, target_dir: &Path, target: Option<&str>) -> Command {
    // Through rustup's `cargo` proxy: `+VERSION` picks the toolchain.
    let mut c = Command::new("cargo");
    c.current_dir(root)
        .arg(format!("+{version}"))
        .args(["clippy", "--workspace", "--all-targets", "--locked"])
        .args(target.map(|t| ["--target", t]).into_iter().flatten())
        .arg("--target-dir")
        .arg(target_dir)
        .args(["--", "-D", "warnings"])
        .env("CARGO_TERM_COLOR", "never")
        .env("TYR_NO_WEB", "1")
        .env_remove("TYR_REQUIRE_WEB");
    c
}

/// Those of `targets` that rustup has for Rust `version`; says how to add the others,
/// whose lints are then left out.
fn installed_targets(version: &str, targets: &[Target]) -> Vec<Target> {
    let list = Command::new("rustup")
        .args(["target", "list", "--installed", "--toolchain", version])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default();
    let (have, missing): (Vec<_>, Vec<_>) = targets
        .iter()
        .copied()
        .partition(|(_, t)| list.lines().any(|l| l.trim() == *t));
    let missing: Vec<&str> = missing.into_iter().map(|(_, t)| t).collect();
    if !missing.is_empty() {
        println!(
            "note: Rust {version} has no target {}: lints for it left out: \
             `rustup target add --toolchain {version} {}`",
            missing.join(" or "),
            missing.join(" ")
        );
    }
    have
}

/// Runs `tyr coverage --format json` and fails unless every rule covers all its items.
fn coverage_complete(mut cmd: Command) -> Result<String, String> {
    let o = cmd
        .output()
        .map_err(|e| format!("cannot run {cmd:?}: {e}"))?;
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    if !o.status.success() {
        return Err(out + &String::from_utf8_lossy(&o.stderr));
    }
    // No JSON parser (std only): every rule has `"covered": N` then `"total": M`.
    let (mut rules, mut gaps) = (0, Vec::new());
    let mut rest = out.as_str();
    while let Some(i) = rest.find("\"covered\":") {
        rest = &rest[i + "\"covered\":".len()..];
        let covered = leading_number(rest).ok_or("cannot read \"covered\"")?;
        let j = rest
            .find("\"total\":")
            .ok_or("no \"total\" after \"covered\"")?;
        let total =
            leading_number(&rest[j + "\"total\":".len()..]).ok_or("cannot read \"total\"")?;
        rules += 1;
        if covered != total {
            gaps.push(format!("a rule covers {covered} of {total}"));
        }
    }
    if rules == 0 {
        return Err(format!("no coverage rules in the output:\n{out}"));
    }
    if gaps.is_empty() {
        Ok(format!("{rules} rules at 100 %"))
    } else {
        Err(format!(
            "{}\nrun `cargo run -q -- coverage` for the gaps",
            gaps.join("\n")
        ))
    }
}

/// Puts the self-test's events into `cases` and says where they are from: those that a test
/// of this run `kept` (removed before the tests, and written by a test that passed), else
/// those of `self_test`, which writes them there.
fn self_test_events(
    kept: &Path,
    cases: &Path,
    mut self_test: Command,
) -> Result<&'static str, String> {
    match std::fs::read_to_string(kept) {
        Ok(text) if text.starts_with("<tyr-event-source type=\"self-test\"") => {
            std::fs::write(cases, text)
                .map_err(|e| format!("cannot write {}: {e}", cases.display()))?;
            return Ok("the self-test's events kept by the tests");
        }
        _ => {}
    }
    let o = self_test
        .output()
        .map_err(|e| format!("cannot run {self_test:?}: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "tyr self-test failed:\n{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ));
    }
    Ok("the self-test run again for its events")
}

/// The line of the step "test events" from `tyr events`' text (`passed`: its exit
/// status): its counts and its last line; without `strict` (the web lane did not run) a failed
/// target still fails it.
fn judged(text: &str, passed: bool, strict: bool) -> Result<String, String> {
    let counts = text
        .lines()
        .find(|l| l.contains(" targets: ") && l.contains(" items through "))
        .map(str::trim);
    let last = text
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(str::trim);
    let (Some(counts), Some(last)) = (counts, last) else {
        return Err("cannot read the counts of `tyr events`".into());
    };
    let failed = counts
        .split([',', ';', ':'])
        .any(|part| part.trim().ends_with(" fail"));
    let line = format!(
        "{}; {counts}{}",
        last.strip_prefix("ok: ").unwrap_or(last),
        if strict {
            ""
        } else {
            " (not strict: the web lane did not run)"
        }
    );
    if passed && !failed {
        Ok(line)
    } else {
        Err(line)
    }
}

fn leading_number(s: &str) -> Option<u64> {
    let s = s.trim_start();
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().ok()
}

fn no_banned(tree: Command, krate: &str, banned: &[&str]) -> Result<String, String> {
    let out = tree_output(tree)?;
    let found: Vec<&str> = out
        .lines()
        .filter(|l| {
            l.split_whitespace()
                .next()
                .is_some_and(|name| banned.contains(&name))
        })
        .collect();
    if found.is_empty() {
        Ok(format!(
            "{} dependencies, none of {banned:?}",
            out.lines().count()
        ))
    } else {
        Err(format!("{krate} must not depend on:\n{}", found.join("\n")))
    }
}

/// The output of `tree`, or why it failed.
fn tree_output(mut tree: Command) -> Result<String, String> {
    let o = tree
        .output()
        .map_err(|e| format!("cannot run {tree:?}: {e}"))?;
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    if o.status.success() {
        Ok(out)
    } else {
        Err(out + &String::from_utf8_lossy(&o.stderr))
    }
}

/// Fails when a package in the workspace's tree has other features once dev-dependencies
/// are in (`normal` and `with_dev`: `cargo tree -e normal,build` and `-e normal,build,dev`,
/// `-f '{p} {f}'`): cargo unifies them into the test build only (`cargo test` builds
/// every member's dev-dependencies), which then compiles that package, all that depends
/// on it and the tyr binary a second time beside `cargo build`'s.
fn same_features(normal: Command, with_dev: Command) -> Result<String, String> {
    let (normal, with_dev) = (tree_output(normal)?, tree_output(with_dev)?);
    let split = feature_splits(&normal, &with_dev);
    let before = features_by_package(&normal);
    if split.is_empty() {
        return Ok(format!(
            "{} packages, the same features in both builds",
            before.len()
        ));
    }
    let only_dev: Vec<&str> = features_by_package(&with_dev)
        .into_keys()
        .filter(|p| !before.contains_key(p))
        .collect();
    Err(format!(
        "with dev-dependencies, these packages have other features, so `cargo test` \
         builds them and tyr a second time:\n{}\npackages only the tests use: {}\n\
         align the features in the workspace Cargo.toml (`cargo tree -e features,normal,dev \
         -i NAME`, NAME without the version, shows who turns them on)",
        split.join("\n"),
        if only_dev.is_empty() {
            "none".to_string()
        } else {
            only_dev.join(", ")
        }
    ))
}

/// Each package of a `cargo tree -f '{p} {f}' --prefix none` text with its feature lists
/// (more than one when it is built for the host and the target differently).
fn features_by_package(tree: &str) -> BTreeMap<&str, BTreeSet<&str>> {
    let mut map: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for line in tree.lines() {
        // Not trimmed: a package without features ends in the space before them.
        let line = line.strip_suffix('\r').unwrap_or(line);
        let line = line.strip_suffix(" (*)").unwrap_or(line);
        // Features are joined by commas, never spaces; a path in `{p}` may hold spaces.
        if let Some((package, features)) = line.rsplit_once(' ') {
            map.entry(package).or_default().insert(features);
        }
    }
    map
}

/// The packages in both trees whose features differ, each with both lists.
fn feature_splits(normal: &str, with_dev: &str) -> Vec<String> {
    let with_dev = features_by_package(with_dev);
    features_by_package(normal)
        .into_iter()
        .filter_map(|(package, before)| {
            let after = with_dev.get(package)?;
            (before != *after).then(|| {
                let list = |s: &BTreeSet<&str>| s.iter().copied().collect::<Vec<_>>().join(" | ");
                format!("  {package}: [{}] -> [{}]", list(&before), list(after))
            })
        })
        .collect()
}

/// The last `n` lines of `text` without cargo's progress lines, saying how many were left
/// out.
fn tail(text: &str, n: usize) -> String {
    let progress = [
        "Compiling ",
        "Checking ",
        "Blocking waiting",
        "Fresh ",
        "Downloaded ",
    ];
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !progress.iter().any(|p| l.trim_start().starts_with(p)))
        .collect();
    if lines.len() <= n {
        return lines.join("\n");
    }
    format!(
        "[{} lines before]\n{}",
        lines.len() - n,
        lines[lines.len() - n..].join("\n")
    )
}

pub fn verify(root: PathBuf, opts: Options) -> Result<(), String> {
    let start = Instant::now();
    let (jobs, from) = budget(opts.jobs)?;
    let threads = test_threads()?;
    let env = Env::new(root, jobs, threads);
    if let Some(tmp) = &env.tmp {
        std::fs::create_dir_all(tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    let log_dir = env.target.join("verify");
    std::fs::create_dir_all(&log_dir)
        .map_err(|e| format!("cannot create {}: {e}", log_dir.display()))?;
    // An older run's would be taken for this one's.
    match std::fs::remove_file(env.kept_self_test()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("{}: {e}", env.kept_self_test().display()));
        }
        _ => {}
    }
    let report = Report {
        log_dir,
        done: Mutex::new(Vec::new()),
        skipped: Mutex::new(0),
        width: 32,
    };

    // The budget goes to the lanes that build (fmt's lane is light), and whole to the
    // steps after them.
    let (needs, why) = match (opts.full, opts.all) {
        (true, true) => (
            changed::ALL,
            "every step and every test (--full --all)".into(),
        ),
        (true, _) => (changed::ALL, "every step (--full)".into()),
        (_, true) => (changed::ALL, "every step (--all)".into()),
        _ => changed::since_main(&env.root),
    };
    let mut shares = split(jobs, opts.web);
    if !needs.slim {
        shares[0] += std::mem::take(&mut shares[1]);
    }
    let names = ["default", "slim", "web"];
    let each: Vec<String> = names
        .iter()
        .zip(&shares)
        .filter(|(_, j)| **j > 0)
        .map(|(n, j)| format!("{n} {j} ({} test threads)", threads_for(*j, threads)))
        .collect();
    println!("verify: {jobs} jobs ({from}): {}", each.join(", "));
    println!("verify: {why}");
    let pinned = if opts.full {
        pinned_rust(&env.root)
    } else {
        None
    };
    // CI's Rust for the build of the web app that is measured and wasm32 clippy, when it has wasm32.
    let ci_wasm = pinned
        .as_deref()
        .filter(|_| opts.web)
        .filter(|v| !installed_targets(v, &[("wasm32", "wasm32-unknown-unknown")]).is_empty());
    // The tests of the command line that need no second run without the front ends.
    let same = env.same_tests(&opts);
    let plan = env.plan(
        &opts,
        needs,
        same.as_deref(),
        pinned.as_deref(),
        ci_wasm,
        no_browser(),
    );
    if !plan.left_out.is_empty() {
        println!("left out: {} (--all runs them)", plan.left_out.join(", "));
    }
    if let Some(without) = &plan.without {
        println!("left out: {without}");
    }
    if let Some(same) = same.as_ref().filter(|_| needs.slim) {
        println!(
            "test --no-default-features: without {} tests of the command line that end the \
             same as with them (--all and CI run them), and the libraries', which have no \
             features (--all runs them)",
            same.len()
        );
    }
    if opts.web && web_profile(&opts) == WebProfile::Merge {
        println!(
            "web: the merge build is measured, not the release build (--all and CI build that)"
        );
    }
    let [fmt, default, slim, web] = plan.lanes;
    let lanes = [
        fmt,
        limited(default, shares[0], threads),
        limited(slim, shares[1], threads),
        limited(web, shares.get(2).copied().unwrap_or(0), threads),
    ];
    let passed: Vec<bool> = std::thread::scope(|s| {
        let handles: Vec<_> = lanes
            .into_iter()
            .map(|steps| s.spawn(|| report.lane(steps)))
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().unwrap_or(false))
            .collect()
    });

    if let Some(tmp) = &env.tmp {
        // Made above for this run alone; a test that was ended may have left files there.
        let _ = std::fs::remove_dir_all(tmp);
    }

    // The web lane's wasm build is what `xtask web` needs; without it, its tail is skipped.
    if passed[3] {
        report.lane(plan.web_tail);
    } else {
        for s in plan.web_tail {
            report.skip(&s.name);
        }
    }
    // A default build that does not compile would only repeat its errors here.
    let compiles = !report
        .done
        .lock()
        .unwrap()
        .iter()
        .any(|d| d.name == "clippy" && !d.ok);
    for step in env.repo_steps() {
        if compiles {
            report.record(run_step(step));
        } else {
            report.skip(&step.name);
        }
    }
    // This run's test results as events, from the outputs of its test steps, which the
    // default lane's test steps must have passed.
    let (lanes, tested) = {
        let done = report.done.lock().unwrap();
        let slim_tool = match same {
            None => "cargo test --no-default-features --locked",
            Some(_) => "cargo test -p tyr --no-default-features --locked -- --exact --skip …",
        };
        let [libraries, program] = TEST_CALLS;
        let calls = [libraries, program, BROWSER].map(|(step, lane, args)| {
            (
                step,
                lane,
                format!("cargo test --locked {}", args.join(" ")),
            )
        });
        let others = [
            (
                "test --no-default-features",
                "no-default-features",
                slim_tool,
            ),
            (
                "xtask tests",
                "xtask",
                "cargo test --manifest-path xtask/Cargo.toml --locked",
            ),
            (
                "web: test",
                "web",
                "cargo test --manifest-path crates/tyr-web/Cargo.toml --locked",
            ),
        ]
        .map(|(step, lane, tool)| (step, lane, tool.to_string()));
        let lanes: Vec<(&'static str, String, String)> = (calls.into_iter().chain(others))
            .filter_map(|(step, lane, tool)| {
                let d = done.iter().find(|d| d.name == step)?;
                Some((lane, tool, d.output.clone()))
            })
            .collect();
        let tested =
            (TEST_CALLS.iter()).all(|(step, ..)| done.iter().any(|d| d.name == *step && d.ok));
        (lanes, tested)
    };
    let events = env.test_events(lanes, opts.web);
    if tested && compiles {
        report.record(run_step(events));
    } else {
        report.skip(&events.name);
    }
    if opts.full {
        for step in env.dependency_steps() {
            report.record(run_step(step));
        }
    }

    let done = report.done.into_inner().unwrap();
    let skipped = report.skipped.into_inner().unwrap();
    let failed: Vec<&Done> = done.iter().filter(|d| !d.ok).collect();
    for d in &failed {
        println!("\n---- {} ----", d.name);
        println!("{}", tail(&d.output, TAIL));
        println!(
            "(all of it: {})",
            report.log_dir.join(log_name(&d.name)).display()
        );
    }
    let total = start.elapsed().as_secs_f64();
    if failed.is_empty() {
        println!("verify: all {} steps ok in {total:.0}s", done.len());
        Ok(())
    } else {
        let names: Vec<&str> = failed.iter().map(|d| d.name.as_str()).collect();
        let skipped = match skipped {
            0 => String::new(),
            n => format!(" ({n} skipped)"),
        };
        Err(format!(
            "verify: {} of {} steps failed{skipped} in {total:.0}s: {}",
            failed.len(),
            done.len(),
            names.join(", ")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="8cc2beaf-1f4f-4069-8736-d913fb6ec5a3" type="unittest">
    /// A lane's tests take 8 threads or the lane's jobs if more, unless `TYR_TEST_THREADS`
    /// says.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tests_take_8_threads_or_the_lanes_jobs_unless_told() {
        assert_eq!(threads_for(2, None), 8);
        assert_eq!(threads_for(12, None), 12);
        assert_eq!(threads_for(12, Some(3)), 3);
    }

    /// <tyr-item id="4d6e6cb8-eb66-49ff-8539-d0d8aa436ab3" type="unittest">
    /// From 4 jobs on, the web lane gets half of a run's jobs, rounded up, and the other two
    /// share the rest; each lane gets at least 1, and from 3 on they take together exactly
    /// the run's jobs.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_web_lane_gets_half_of_the_jobs() {
        let shares: Vec<Vec<usize>> = (1..=16).map(|jobs| split(jobs, true)).collect();
        assert_eq!(
            shares,
            [
                [1, 1, 1],
                [1, 1, 1],
                [1, 1, 1],
                [1, 1, 2],
                [1, 1, 3],
                [2, 1, 3],
                [2, 1, 4],
                [2, 2, 4],
                [2, 2, 5],
                [3, 2, 5],
                [3, 2, 6],
                [3, 3, 6],
                [3, 3, 7],
                [4, 3, 7],
                [4, 3, 8],
                [4, 4, 8],
            ]
        );
        for (jobs, shares) in (3..=16).zip(&shares[2..]) {
            assert_eq!(shares.iter().sum::<usize>(), jobs);
        }
        assert_eq!(split(1, false), [1, 1]);
        assert_eq!(split(11, false), [6, 5]);
    }

    /// <tyr-item id="7375686f-9b25-4ffa-b66a-a0406f436e6a" type="unittest">
    /// CI's workflow and `verify --web --full` hold the browser app's wasm to the same two
    /// size limits, raw and gzipped.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ci_has_the_same_wasm_budgets() {
        let ci = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows/ci.yml");
        let ci = std::fs::read_to_string(ci).unwrap();
        for (what, budget) in [("size", WASM_BUDGET), ("gz", WASM_GZIP_BUDGET)] {
            let limit = format!("test \"${what}\" -lt ");
            let limits: Vec<u64> = ci
                .lines()
                .filter_map(|l| l.trim().strip_prefix(&limit)?.parse().ok())
                .collect();
            assert_eq!(limits, [budget], "{limit}");
        }
    }

    /// <tyr-item id="5edc8b70-4094-48f2-a831-13a1a2f606f9" type="unittest">
    /// Every workflow uses the Rust CI pins (except CI's one `canary` job, on `stable`),
    /// which is of the `rust-version` of the three workspaces, and those that take
    /// wasm-opt take the same version with the same checksum.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_workflows_pin_the_same_versions() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap();
        let mut workflows: Vec<(String, String)> =
            std::fs::read_dir(root.join(".github/workflows"))
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .filter(|name| name.ends_with(".yml") || name.ends_with(".yaml"))
                .map(|name| (name.clone(), read(&format!(".github/workflows/{name}"))))
                .collect();
        workflows.sort();

        let mut rust: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (name, text) in &workflows {
            for version in toolchains(text) {
                rust.entry(version).or_default().push(name);
            }
        }
        assert_eq!(
            rust.remove("stable"),
            Some(vec!["ci.yml"]),
            "the canary job"
        );
        assert_eq!(rust.len(), 1, "one Rust in every workflow: {rust:?}");
        let (pin, files) = rust.pop_first().unwrap();
        for name in ["build.yml", "ci.yml", "release.yml"] {
            assert!(files.contains(&name), "{name} pins no Rust: {files:?}");
        }
        for toml in [
            "Cargo.toml",
            "crates/tyr-web/Cargo.toml",
            "xtask/Cargo.toml",
        ] {
            let text = read(toml);
            let oldest = (text.lines())
                .find_map(|l| l.strip_prefix("rust-version = \""))
                .and_then(|v| v.strip_suffix('"'))
                .unwrap_or_else(|| panic!("{toml} has no rust-version"));
            assert!(
                pin == oldest || pin.starts_with(&format!("{oldest}.")),
                "{toml}: rust-version {oldest}, the workflows' Rust {pin}"
            );
        }

        // The step's `v=123`, and the checksum its `echo "… | sha256sum -c -` compares.
        let wasm_opt: Vec<(&str, &str, &str)> = (workflows.iter())
            .filter_map(|(name, text)| {
                let step = &text[text.find("- name: binaryen")?..];
                let line = |start: &str| {
                    let rest = step.lines().find_map(|l| l.trim().strip_prefix(start));
                    rest.and_then(|l| l.split_whitespace().next())
                        .unwrap_or_else(|| panic!("{name}: no {start} in the binaryen step"))
                };
                Some((name.as_str(), line("v="), line("echo \"")))
            })
            .collect();
        for name in ["build.yml", "ci.yml"] {
            assert!(
                wasm_opt.iter().any(|(n, ..)| *n == name),
                "{name} pins no wasm-opt: {wasm_opt:?}"
            );
        }
        let (_, version, sum) = wasm_opt[0];
        assert!(
            wasm_opt.iter().all(|w| (w.1, w.2) == (version, sum)),
            "one wasm-opt in every workflow: {wasm_opt:?}"
        );
        assert_eq!(sum.len(), 64, "a sha256: {sum}");
    }

    /// <tyr-item id="23fee2eb-7097-4ecc-b4ac-3f1b11295487" type="unittest">
    /// The step "test events" shows the counts of `tyr events`, says when it was not
    /// strict, and fails on its exit status, on a counts line it cannot find, and when not
    /// strict on a failed target.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn test_events_are_judged_by_tyr_events() {
        let text = |targets: &str| {
            format!(
                "Test results (test-result, 9 events)\n  {targets}; 3 items through verifies: \
                 1 none, 2 pass\nok: 9 events in 2 files; 0 errors, 0 warnings\n"
            )
        };
        assert_eq!(
            judged(&text("9 targets: 9 pass"), true, true).unwrap(),
            "9 events in 2 files; 0 errors, 0 warnings; 9 targets: 9 pass; 3 items through \
             verifies: 1 none, 2 pass"
        );
        assert!(
            judged(&text("9 targets: 9 pass"), true, false)
                .unwrap()
                .ends_with("(not strict: the web lane did not run)")
        );
        assert!(judged(&text("9 targets: 1 fail, 8 pass"), true, false).is_err());
        assert!(judged(&text("9 targets: 9 pass"), false, true).is_err());
        assert!(judged("error: no such file\n", false, false).is_err());
    }

    /// <tyr-item id="cd183bde-8201-4fcb-b4b0-2a133bf5b302" type="unittest">
    /// `verify --full` names a package whose features differ when the dev-dependencies are
    /// built too.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_package_with_other_features_under_dev_dependencies_is_named() {
        let normal = concat!(
            "tyr v0.1.0 (/my dir/tyr) default,tui\n",
            "rustix v1.1.6 alloc,event,std\n",
            "libc v0.2.0 \n",
            "heck v0.5.0 \n",
            "serde_derive v1.0.0 (proc-macro) default\n",
            "rustix v1.1.6 alloc,event,std (*)\n",
            "tyr-core v0.1.0 (/my dir/core)  (*)\n",
        );
        let with_dev = concat!(
            "tyr v0.1.0 (/my dir/tyr) default,tui\n",
            "rustix v1.1.6 alloc,event,fs,std\n",
            "libc v0.2.0 std\n",
            "heck v0.5.0 \n",
            "serde_derive v1.0.0 (proc-macro) default\n",
            "tyr-core v0.1.0 (/my dir/core) \n",
            "tempfile v3.27.0 default\n",
        );
        assert_eq!(
            feature_splits(normal, with_dev),
            [
                "  libc v0.2.0: [] -> [std]",
                "  rustix v1.1.6: [alloc,event,std] -> [alloc,event,fs,std]",
            ]
        );
        let aligned = with_dev.replace("tempfile v3.27.0 default\n", "");
        assert!(features_by_package(&aligned).contains_key("tyr-core v0.1.0 (/my dir/core)"));
        assert!(feature_splits(&aligned, with_dev).is_empty());
    }

    /// <tyr-item id="13178f75-5837-4668-bdec-c50bfb45d5b4" type="unittest">
    /// A run leaves out, and names, the steps that nothing changed for: after a change to
    /// documents only the format check and the tests are left, after one to the program the
    /// browser app's lints and build are left out, and the tests without the front ends are
    /// those that can differ there, with `--full` too. A run that needs every step has them
    /// all, and with `--all` every test.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_run_names_the_steps_it_leaves_out() {
        let env = Env::new(crate::root(), 2, None);
        let opts = |full| options(full, false);
        let same = ["list::one".to_string()];
        let steps = |plan: &Plan| -> Vec<String> {
            let steps = plan.lanes.iter().flatten().chain(&plan.web_tail);
            steps.map(|s| s.name.clone()).collect()
        };
        let every = env.plan(&opts(false), changed::ALL, Some(&same), None, None, None);
        assert!(every.left_out.is_empty(), "{:?}", every.left_out);
        let app = [
            "web: clippy",
            "web: clippy wasm32",
            "web: wasm build (quick)",
            "xtask web",
            "wasm size",
            "build with the web UI",
            "test: browser",
        ];
        let without = ["clippy --no-default-features", "test --no-default-features"];
        for (file, left_out) in [
            ("README.md", [&["clippy"][..], &without, &app].concat()),
            (
                "crates/tyr-web/src/main.rs",
                [&["clippy"][..], &without].concat(),
            ),
            ("crates/tyr/src/main.rs", app.to_vec()),
            ("Cargo.lock", Vec::new()),
        ] {
            let plan = env.plan(
                &opts(false),
                changed::needs(file),
                Some(&same),
                None,
                None,
                None,
            );
            assert_eq!(plan.left_out, left_out, "{file}");
            let mut both = steps(&plan);
            for always in [
                "fmt",
                "xtask tests",
                "tests built",
                "test: libraries",
                "test: program",
                "test: doc tests",
                "web: fmt",
                "web: test",
            ] {
                assert!(both.iter().any(|s| s == always), "{file}: {always}");
            }
            both.extend(plan.left_out);
            both.sort();
            let mut all = steps(&every);
            all.sort();
            assert_eq!(both, all, "{file}");
        }

        let test = |plan: &Plan| {
            let step = (plan.lanes[2].iter()).find(|s| s.name == "test --no-default-features");
            match &step.unwrap().action {
                Action::Cmd(c) => format!("{c:?}").replace('"', ""),
                Action::Check(_) => unreachable!(),
            }
        };
        let some = test(&every);
        assert!(some.contains(" -p tyr "), "{some}");
        assert!(some.ends_with(" -- --exact --skip list::one"), "{some}");
        // Without Chrome only the browser tests are missing, and the run says why.
        let why = Some("no Chrome".to_string());
        let plan = env.plan(&opts(false), changed::ALL, Some(&same), None, None, why);
        assert_eq!(plan.without.as_deref(), Some("test: browser: no Chrome"));
        let mut fewer = steps(&every);
        fewer.retain(|s| *s != "test: browser");
        assert_eq!(steps(&plan), fewer);
        // Before a merge the same tests are left out, and no step.
        let full = env.plan(&opts(true), changed::ALL, Some(&same), None, None, None);
        assert_eq!(test(&full), some);
        assert!(full.left_out.is_empty(), "{:?}", full.left_out);
        assert!(env.same_tests(&opts(true)).is_some_and(|s| !s.is_empty()));
        // Everything, twice.
        for full in [false, true] {
            let all = options(full, true);
            assert_eq!(env.same_tests(&all), None);
            let all = test(&env.plan(&all, changed::ALL, None, None, None, None));
            assert!(!all.contains("--skip") && !all.contains("-p tyr"), "{all}");
        }
    }

    fn options(full: bool, all: bool) -> Options {
        Options {
            web: true,
            full,
            all,
            jobs: None,
        }
    }

    /// <tyr-item id="508f891b-5a59-4344-9b7d-cde5683e7405" type="unittest">
    /// `verify --web --full` builds, installs and measures the merge build of the browser app,
    /// with `--all` the release build, and without `--full` the quick one: each time the same
    /// one in the build, in `xtask web` and in the step's name.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_merge_measures_the_merge_build_and_a_release_its_own() {
        let env = Env::new(crate::root(), 2, None);
        for (full, all, name, build, web) in [
            (false, false, "quick", "--profile quick", "web --quick"),
            (false, true, "quick", "--profile quick", "web --quick"),
            (true, false, "merge", "--profile merge", "web --merge"),
            (true, true, "release", "--release", "web"),
        ] {
            for ci_wasm in [None, Some("1.2.3")] {
                let opts = options(full, all);
                let plan = env.plan(&opts, changed::ALL, None, ci_wasm, ci_wasm, None);
                let command = |steps: &[Step], name: &str| {
                    let step = steps.iter().find(|s| s.name == name);
                    match &step.unwrap_or_else(|| panic!("no step {name}")).action {
                        Action::Cmd(c) => {
                            let args = c.get_args().map(|a| a.to_string_lossy());
                            args.collect::<Vec<_>>().join(" ")
                        }
                        Action::Check(_) => unreachable!(),
                    }
                };
                let built = command(&plan.lanes[3], &format!("web: wasm build ({name})"));
                let target = format!("--target wasm32-unknown-unknown {build}");
                assert!(built.contains(&target), "{built}");
                assert_eq!(command(&plan.web_tail, "xtask web"), web);
            }
        }
    }

    /// <tyr-item id="9fb70fbe-89bf-4ddf-bb26-96106b3d725f" type="unittest">
    /// The self-test's events are those the tests of the run with the default features kept,
    /// which alone are told where, and those of a run for them when the tests kept none or
    /// what they kept is no self-test's; that run's failure fails the step.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_tests_self_test_gives_its_events() {
        let env = Env::new(crate::root(), 2, None);
        let plan = env.plan(&options(true, true), changed::ALL, None, None, None, None);
        let told: Vec<&str> = (plan.lanes.iter().flatten().chain(&plan.web_tail))
            .filter(|s| match &s.action {
                Action::Cmd(c) => c.get_envs().any(|(k, _)| k == KEEP_SELF_TEST),
                Action::Check(_) => false,
            })
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(told, ["test: libraries", "test: program"]);
        // The variable that the test reads.
        let test = include_str!("../../crates/tyr/tests/cli/selftest.rs");
        assert!(test.contains(&format!("var_os(\"{KEEP_SELF_TEST}\")")));

        let dir = std::env::temp_dir().join(format!("xtask-kept-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (kept, cases) = (dir.join("kept.log"), dir.join("cases.log"));
        // Stands in for tyr: one command that passes and one that fails.
        let cargo = |arg: &str| {
            let mut c = Command::new(&env.cargo);
            c.arg(arg);
            c
        };
        let (runs, fails) = (|| cargo("--version"), || cargo("--no-such-flag"));
        let again = "the self-test run again for its events";
        assert_eq!(self_test_events(&kept, &cases, runs()), Ok(again));
        assert!(self_test_events(&kept, &cases, fails()).is_err());
        std::fs::write(&kept, "").unwrap();
        assert_eq!(self_test_events(&kept, &cases, runs()), Ok(again));
        assert!(!cases.exists());
        let events = "<tyr-event-source type=\"self-test\" tyr=\"1\"/>\n";
        std::fs::write(&kept, events).unwrap();
        let said = self_test_events(&kept, &cases, fails()).unwrap();
        assert_eq!(said, "the self-test's events kept by the tests");
        assert_eq!(std::fs::read_to_string(&cases).unwrap(), events);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// <tyr-item id="e6cbbad8-25ab-4db9-ab8b-14b288dc7f46" type="unittest" runs_on="linux, macos">
    /// The tests of the default lane and of the one without the front ends keep their temporary
    /// files in a folder with a backslash in its name, of this run alone; no other step does.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[cfg(unix)]
    #[test]
    fn tests_run_in_a_folder_with_a_backslash() {
        let env = Env::new(crate::root(), 2, None);
        let opts = Options {
            web: true,
            full: true,
            all: false,
            jobs: None,
        };
        let plan = env.plan(&opts, changed::ALL, None, None, None, None);
        let mut there = Vec::new();
        for s in plan.lanes.iter().flatten().chain(&plan.web_tail) {
            let Action::Cmd(c) = &s.action else { continue };
            let Some((_, Some(tmp))) = c.get_envs().find(|(k, _)| *k == "TMPDIR") else {
                continue;
            };
            let name = Path::new(tmp).file_name().unwrap().to_str().unwrap();
            assert!(name.contains('\\'), "{name}");
            assert!(name.ends_with(&std::process::id().to_string()), "{name}");
            there.push(s.name.as_str());
        }
        assert_eq!(
            there,
            [
                "test: libraries",
                "test: program",
                "test --no-default-features"
            ]
        );
    }

    /// <tyr-item id="f2fc9039-498f-4ca0-8899-7120033b0f7e" type="unittest">
    /// Each test program of the workspace is in exactly one of the two calls that run the
    /// default lane's tests, which name kinds of program and none by its name, so that a new
    /// one is run too.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_test_program_is_in_one_of_the_two_calls() {
        let programs = crate::events::binaries(&crate::root());
        for (file, _) in &programs {
            // Workspaces of their own, with a lane or step of their own.
            if file.starts_with("crates/tyr-web/") || file.starts_with("xtask/") {
                continue;
            }
            let within = |args: &[&str]| match file {
                f if f.ends_with("src/lib.rs") => args.contains(&"--lib"),
                f if f.contains("/tests/") => args.windows(2).any(|w| w == ["--test", "*"]),
                _ => args.contains(&"--bins"),
            };
            let calls = TEST_CALLS.iter().filter(|(.., a)| within(a)).count();
            assert_eq!(calls, 1, "{file} is in {calls} of TEST_CALLS");
        }
    }

    /// <tyr-item id="17c1e79b-8588-4f05-9f31-cfe312ac3e15" type="unittest">
    /// A step beside another runs at the same time; when either fails, both are finished and
    /// recorded, the lane fails and the steps after them are skipped.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_failure_in_either_of_two_steps_at_once_fails_the_lane() {
        let dir = std::env::temp_dir().join(format!("xtask-lane-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (first, second) in [(true, true), (true, false), (false, true)] {
            let report = Report {
                log_dir: dir.clone(),
                done: Mutex::default(),
                skipped: Mutex::default(),
                width: 10,
            };
            // Each waits for the other, so one after the other would never end well.
            let (here, there) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
            let step = |name, ok: bool, tell: std::sync::mpsc::Sender<()>, hear| {
                let hear: std::sync::mpsc::Receiver<()> = hear;
                Env::check(name, move || {
                    let _ = tell.send(());
                    let met = hear.recv_timeout(Duration::from_secs(60)).is_ok();
                    if ok && met {
                        Ok("".into())
                    } else {
                        Err("".into())
                    }
                })
            };
            let steps = vec![
                step("one", first, here.0, there.1),
                step("two", second, there.0, here.1).beside(),
                Env::check("after", || Ok("".into())),
            ];
            let ok = first && second;
            assert_eq!(report.lane(steps), ok);
            let done = report.done.into_inner().unwrap();
            for (name, want) in [("one", first), ("two", second)] {
                let d = done.iter().find(|d| d.name == name).unwrap();
                assert_eq!(d.ok, want, "{name}");
            }
            assert_eq!(done.iter().any(|d| d.name == "after"), ok);
            assert_eq!(report.skipped.into_inner().unwrap(), usize::from(!ok));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
