//! `cargo xtask test-events`: tyr's own test results as events (ADR 0045), with no change
//! to the tests.
//!
//! `run LANE [--out DIR] -- ARGS` runs `cargo test ARGS --no-fail-fast -- --format
//! pretty`, shows its output as it comes and keeps it, stdout and stderr through one pipe
//! so that cargo's `Running` lines stay before the tests of their binary, in
//! `DIR/OS-LANE.txt` (DIR: `<target>/tyr-events`), after a `test-run` source: the commit,
//! whether the work tree had uncommitted changes, the lane, the system and Rust, the
//! command and the date.
//!
//! `[--check] [--tyr PATH] [DIR]` writes `DIR/X.log` for each `DIR/X.txt`: its source
//! line, then for each test item (`unittest`, `integrationtest`) whose test reported a
//! result there an event (`ok` passed, `FAILED` failed, `ignored` skipped) with the
//! test's name, then plain lines with the counts and what is missing. A test ignored with
//! the reason `lane NAME: …` belongs to that lane alone: elsewhere it has no event, and it
//! is missing where that lane, or a lane of every system, is among the files and it has no
//! result. A test item's test
//! is the first `fn` after it, named by its crate's test binary and its module path: the
//! file's path below the crate's root as the `mod` declarations reach it (`#[path]`
//! followed), then the inline `mod` blocks open at the `fn`. Over all files of DIR
//! together it lists the tests that ran without an item, the items whose binary ran but
//! whose test reported in no lane, the binaries that reported fewer tests than they
//! announced and the items followed by no `fn`; `--check` fails on any of them. An item
//! whose binary ran in no lane of DIR is neither: the lanes are judged where they meet.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::run_merged;

pub fn usage() -> &'static str {
    "cargo xtask test-events run LANE [--out DIR] -- ARGS\n  \
     runs `cargo test ARGS --no-fail-fast -- --format pretty`, shows its output and\n  \
     keeps it in DIR/OS-LANE.txt (DIR: target/tyr-events) after a test-run source\n  \
     (the commit, uncommitted changes, the lane, the system and Rust); exits as cargo\n  \
     does\n\
     cargo xtask test-events [--check] [--tyr PATH] [DIR]\n  \
     writes DIR/X.log from each DIR/X.txt: an event per test item whose test reported\n  \
     there, for `tyr events`; lists the tests without an item, the items whose test\n  \
     reported in no lane, the binaries that stopped early, the items followed by no fn\n  \
     and the tests under several items, and with --check fails on any; the items from\n  \
     `PATH list` (default: `cargo run -q --locked --bin tyr --`)\n"
}

/// What `cargo xtask test-events` was asked.
#[derive(Debug, PartialEq)]
pub enum Options {
    Run {
        lane: String,
        out: Option<PathBuf>,
        args: Vec<String>,
    },
    Map {
        check: bool,
        tyr: Option<PathBuf>,
        dir: Option<PathBuf>,
    },
}

/// The options after `test-events`; `None` for anything else.
pub fn options(args: &[String]) -> Option<Options> {
    let mut it = args.iter();
    if args.first().map(String::as_str) == Some("run") {
        it.next();
        let lane = it.next()?.clone();
        let lane_ok = lane
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        if lane.is_empty() || lane.starts_with('-') || !lane_ok {
            return None;
        }
        let mut out = None;
        loop {
            match it.next()?.as_str() {
                "--out" => out = Some(PathBuf::from(it.next()?)),
                "--" => break,
                _ => return None,
            }
        }
        return Some(Options::Run {
            lane,
            out,
            args: it.cloned().collect(),
        });
    }
    let (mut check, mut tyr, mut dir) = (false, None, None);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--check" => check = true,
            "--tyr" => tyr = Some(PathBuf::from(it.next()?)),
            d if !d.starts_with('-') && dir.is_none() => dir = Some(PathBuf::from(d)),
            _ => return None,
        }
    }
    Some(Options::Map { check, tyr, dir })
}

pub fn run(root: &Path, opts: Options) -> Result<(), String> {
    match opts {
        Options::Run { lane, out, args } => {
            let dir = out.unwrap_or_else(|| default_dir(root));
            run_lane(root, &dir, &lane, &args)
        }
        Options::Map { check, tyr, dir } => {
            let dir = dir.unwrap_or_else(|| default_dir(root));
            let tyr = match tyr {
                Some(p) => Command::new(std::path::absolute(&p).unwrap_or(p)),
                None => tyr_from_source(root),
            };
            let mapped = map(root, &dir, tyr)?;
            print!("{}", mapped.text());
            if check && !mapped.problems.is_empty() {
                return Err(format!(
                    "{} problems in the test results (above)",
                    mapped.problems.len()
                ));
            }
            Ok(())
        }
    }
}

/// `<target>/tyr-events`.
pub fn default_dir(root: &Path) -> PathBuf {
    std::env::var_os("CARGO_TARGET_DIR")
        .map(|t| root.join(t))
        .unwrap_or_else(|| root.join("target"))
        .join("tyr-events")
}

/// tyr from the repository's source: `cargo run -q --locked --bin tyr --`.
pub fn tyr_from_source(root: &Path) -> Command {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut c = Command::new(cargo);
    c.current_dir(root)
        .args(["run", "-q", "--locked", "--bin", "tyr", "--"])
        .env("CARGO_TERM_COLOR", "never");
    c
}

/// The file a lane's output is kept in: `OS-LANE.txt`.
pub fn lane_file(dir: &Path, lane: &str) -> PathBuf {
    dir.join(format!("{}-{lane}.txt", std::env::consts::OS))
}

/// `cargo test ARGS --no-fail-fast -- --format pretty`, shown and kept in the lane's file.
fn run_lane(root: &Path, dir: &Path, lane: &str, args: &[String]) -> Result<(), String> {
    if let Some(q) = (args.iter())
        .find(|a| ["-q", "--quiet", "--format"].contains(&a.as_str()) || a.starts_with("--format="))
    {
        return Err(format!(
            "{q} changes libtest's lines, from which the events are made (the tests' names, \
             `--format pretty`)"
        ));
    }
    let (cargo_args, test_args) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[][..]),
    };
    let tool = std::iter::once("cargo test".to_string())
        .chain(args.iter().cloned())
        .collect::<Vec<_>>()
        .join(" ");
    let source = source_line(root, lane, &tool)?;
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let path = lane_file(dir, lane);
    let mut file = std::fs::File::create(&path)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    writeln!(file, "{source}").map_err(|e| format!("{}: {e}", path.display()))?;
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(cargo);
    // In the repository's root, whatever the current directory: ARGS name its paths.
    cmd.current_dir(root)
        .arg("test")
        .args(cargo_args)
        .arg("--no-fail-fast")
        .args(["--", "--format", "pretty"])
        .args(test_args)
        .env("CARGO_TERM_COLOR", "never");
    let mut written = Ok(());
    let mut stdout = std::io::stdout();
    let status = run_merged(cmd, |chunk| {
        let _ = stdout.write_all(chunk).and_then(|_| stdout.flush());
        if written.is_ok() {
            written = file.write_all(chunk);
        }
    })
    .map_err(|e| format!("cannot run cargo test: {e}"))?;
    written.map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    println!("test events: the output kept in {}", path.display());
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo test failed: {status}"))
    }
}

/// The `test-run` source of a lane run now in `root`.
pub fn source_line(root: &Path, lane: &str, tool: &str) -> Result<String, String> {
    let git = |args: &[&str]| -> Result<String, String> {
        let o = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .map_err(|e| format!("cannot run git: {e}"))?;
        if !o.status.success() {
            return Err(format!(
                "git {} failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&o.stderr).trim()
            ));
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    let commit = git(&["rev-parse", "HEAD"])?;
    let changes = git(&["status", "--porcelain", "--untracked-files=no"])?;
    let rustc = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
    let rust = Command::new(rustc)
        .current_dir(root)
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let environment = format!(
        "{}-{}, {}",
        std::env::consts::OS,
        std::env::consts::ARCH,
        if rust.is_empty() {
            "rustc unknown"
        } else {
            &rust
        }
    );
    let fields = [
        ("commit", commit.as_str()),
        (
            "worktree",
            if changes.is_empty() {
                "clean"
            } else {
                "changed"
            },
        ),
        ("lane", lane),
        ("environment", &environment),
        ("tool", tool),
        ("date", &utc_now()),
    ];
    Ok(format!(
        "<tyr-event-source type=\"test-run\"{}/>",
        attributes(&fields)
    ))
}

/// ` name="value"` for each field, the value escaped as XML wants it in an attribute.
fn attributes(fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (name, value) in fields {
        let value = (value.replace('&', "&amp;"))
            .replace('<', "&lt;")
            .replace('"', "&quot;")
            .replace(['\r', '\n'], " ");
        out += &format!(" {name}=\"{value}\"");
    }
    out
}

/// Now in UTC, as `2026-12-13T09:14:03Z` (the civil calendar from days, as in Howard
/// Hinnant's `civil_from_days`).
fn utc_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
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

// ---- The results in a lane's output ----

/// A test's result as libtest prints it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Status {
    Passed,
    Failed,
    Skipped,
}

impl Status {
    fn word(self) -> &'static str {
        match self {
            Status::Passed => "passed",
            Status::Failed => "failed",
            Status::Skipped => "skipped",
        }
    }
}

/// One test binary's run in a lane's output.
#[derive(Debug, Default, PartialEq)]
struct Ran {
    /// The binary's name: its file name without the hash (`tyr_core`), or the crate's for
    /// doc tests.
    binary: String,
    doc: bool,
    /// `running N tests`.
    announced: usize,
    /// Each test's name (its module path) and result, in order.
    results: Vec<(String, Status)>,
    /// The tests left to another lane: their name and that lane's.
    elsewhere: Vec<(String, String)>,
}

/// `text` without terminal colour codes (`ESC [ … letter`).
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for c in chars.by_ref() {
                if ('@'..='~').contains(&c) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The binary a `Running … (PATH)` line names: PATH's file name without `.exe` and the
/// hash, in any layout (`target/debug/deps/tyr_core-HASH`, the build-dir layout, `\`).
fn binary_of(running: &str) -> Option<String> {
    let path = running.rsplit_once('(')?.1.strip_suffix(')')?;
    let file = path.rsplit(['/', '\\']).next()?;
    let file = file.strip_suffix(".exe").unwrap_or(file);
    let (name, hash) = file.rsplit_once('-')?;
    (!name.is_empty() && !hash.is_empty() && hash.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| name.to_string())
}

/// A libtest result line, `test NAME ... ok|FAILED|ignored[, reason]`.
fn result_of(line: &str) -> Option<(String, Status)> {
    let rest = line.strip_prefix("test ")?;
    let (name, result) = rest.rsplit_once(" ... ")?;
    let word = result.split(',').next().unwrap_or(result);
    let status = match word {
        "ok" => Status::Passed,
        "FAILED" => Status::Failed,
        "ignored" => Status::Skipped,
        _ => return None,
    };
    if result != word && !result[word.len()..].starts_with(", ") {
        return None;
    }
    let name = name.strip_suffix(" - should panic").unwrap_or(name);
    Some((name.to_string(), status))
}

/// The test and the lane it is left to of a line `test NAME ... ignored, lane LANE: …`.
fn left_to(line: &str) -> Option<(String, String)> {
    let (name, reason) = (line.strip_prefix("test ")?).rsplit_once(" ... ignored, lane ")?;
    let (lane, _) = reason.split_once(':')?;
    Some((name.to_string(), lane.to_string()))
}

/// The test binaries a lane's output reports, in order.
fn parse(output: &str) -> Vec<Ran> {
    let mut runs: Vec<Ran> = Vec::new();
    for line in output.lines() {
        let line = plain(line.trim_end_matches('\r'));
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("Running ") {
            // A binary that cannot be read is kept, as `?LINE`: its results must not be
            // counted under the binary before it.
            runs.push(Ran {
                binary: binary_of(rest).unwrap_or_else(|| format!("?{rest}")),
                ..Ran::default()
            });
        } else if let Some(name) = trimmed.strip_prefix("Doc-tests ") {
            runs.push(Ran {
                binary: name.trim().to_string(),
                doc: true,
                ..Ran::default()
            });
        } else if let Some(n) = line.strip_prefix("running ").and_then(|r| {
            let (n, word) = r.split_once(' ')?;
            matches!(word, "tests" | "test").then(|| n.parse::<usize>().ok())?
        }) {
            if let Some(r) = runs.last_mut() {
                r.announced = n;
            }
        } else if let Some(left) = left_to(&line) {
            if let Some(r) = runs.last_mut() {
                r.elsewhere.push(left);
            }
        } else if let Some(result) = result_of(&line)
            && let Some(r) = runs.last_mut()
        {
            r.results.push(result);
        }
    }
    runs
}

// ---- The test of each item ----

/// The crates' roots: the file each test binary starts from, and the binary's name.
/// `crates/*/tests/X.rs` and `crates/*/tests/X/main.rs` add a binary `X` each.
const ROOTS: &[(&str, &str)] = &[
    ("crates/tyr-core/src/lib.rs", "tyr_core"),
    ("crates/tyr-regex/src/lib.rs", "tyr_regex"),
    ("crates/tyr-server/src/lib.rs", "tyr_server"),
    ("crates/tyr/src/main.rs", "tyr"),
    ("crates/tyr-web/src/main.rs", "tyr_web"),
    ("xtask/src/main.rs", "xtask"),
];

/// Every test binary's root file (relative to `root`, with `/`) and name.
pub fn binaries(root: &Path) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ROOTS
        .iter()
        .map(|(f, b)| (f.to_string(), b.to_string()))
        .collect();
    let crates = std::fs::read_dir(root.join("crates")).into_iter().flatten();
    let mut dirs: Vec<PathBuf> = crates.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for krate in dirs {
        let Ok(entries) = std::fs::read_dir(krate.join("tests")) else {
            continue;
        };
        let mut entries: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for e in entries {
            let name = e.file_stem().map(|s| s.to_string_lossy().into_owned());
            let file = if e.is_dir() {
                e.join("main.rs")
            } else {
                e.clone()
            };
            let is_rs = file.extension().is_some_and(|x| x == "rs");
            if let (Some(name), true, true) = (name, is_rs, file.is_file()) {
                out.push((relative(root, &file), name));
            }
        }
    }
    out
}

/// `file` relative to `root`, with `/`, and `..` taken back (`tests/cli/../common`).
fn relative(root: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(root).unwrap_or(file);
    let mut parts: Vec<String> = Vec::new();
    for c in rel.components() {
        match c {
            std::path::Component::ParentDir if !parts.is_empty() => {
                parts.pop();
            }
            std::path::Component::CurDir => {}
            c => parts.push(c.as_os_str().to_string_lossy().into_owned()),
        }
    }
    parts.join("/")
}

/// Leading spaces.
fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// `mod NAME` with its visibility left out, and what follows the name.
fn mod_line(trimmed: &str) -> Option<(&str, &str)> {
    let mut rest = trimmed;
    if let Some(r) = rest.strip_prefix("pub") {
        rest = r.trim_start();
        if rest.starts_with('(') {
            rest = rest.split_once(')')?.1.trim_start();
        }
    }
    let rest = rest.strip_prefix("mod ")?;
    let end = rest
        .find(|c: char| !(c.is_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    (end > 0).then(|| (&rest[..end], rest[end..].trim()))
}

/// The inline `mod NAME {` blocks open at each line of `lines` (rustfmt'ed code: a block
/// ends at a `}` as indented as its `mod`).
fn inline_mods(lines: &[&str]) -> Vec<Vec<String>> {
    let mut open: Vec<(usize, String)> = Vec::new();
    let mut at = Vec::with_capacity(lines.len());
    for line in lines {
        let t = line.trim();
        if t == "}" && open.last().is_some_and(|(i, _)| *i == indent(line)) {
            open.pop();
        }
        at.push(open.iter().map(|(_, n)| n.clone()).collect());
        if let Some((name, "{")) = mod_line(t) {
            open.push((indent(line), name.to_string()));
        }
    }
    at
}

/// Each source file a test binary compiles, with the binary and its module path, from the
/// `mod NAME;` declarations reached from the binary's root (`#[path = "…"]` followed).
fn modules(root: &Path) -> BTreeMap<String, Vec<(String, Vec<String>)>> {
    let mut out: BTreeMap<String, Vec<(String, Vec<String>)>> = BTreeMap::new();
    for (file, binary) in binaries(root) {
        let mut todo = vec![(file, Vec::<String>::new(), true)];
        let mut seen = BTreeSet::new();
        while let Some((file, path, mod_rs)) = todo.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(root.join(&file)) else {
                continue;
            };
            out.entry(file.clone())
                .or_default()
                .push((binary.clone(), path.clone()));
            let dir = Path::new(&file)
                .parent()
                .unwrap_or(Path::new(""))
                .to_path_buf();
            let stem = Path::new(&file).file_stem().unwrap_or_default().to_owned();
            let lines: Vec<&str> = text.lines().collect();
            let inline = inline_mods(&lines);
            for (i, line) in lines.iter().enumerate() {
                let Some((name, ";")) = mod_line(line.trim()) else {
                    continue;
                };
                // A `#[path = "…"]` among the attributes just above.
                let attr = lines[..i]
                    .iter()
                    .rev()
                    .take_while(|l| l.trim().starts_with("#[") || l.trim().starts_with("//"))
                    .find_map(|l| {
                        let v = l.trim().strip_prefix("#[path")?.trim_start();
                        let v = v.strip_prefix('=')?.trim().strip_suffix(']')?.trim();
                        Some(v.trim_matches('"').to_string())
                    });
                let mut base = dir.clone();
                if !mod_rs && attr.is_none() {
                    base.push(&stem);
                }
                base.extend(&inline[i]);
                let (child, child_mod_rs) = match attr {
                    Some(p) => (base.join(p), true),
                    None => {
                        let flat = base.join(format!("{name}.rs"));
                        if root.join(&flat).is_file() {
                            (flat, false)
                        } else {
                            (base.join(name).join("mod.rs"), true)
                        }
                    }
                };
                let mut child_path = path.clone();
                child_path.extend(inline[i].iter().cloned());
                child_path.push(name.to_string());
                todo.push((relative(Path::new(""), &child), child_path, child_mod_rs));
            }
        }
    }
    out
}

/// Every system a test may run on, as `runs_on` names them.
const SYSTEMS: [&str; 3] = ["linux", "macos", "windows"];

/// The systems a `#[cfg(…)]` attribute compiles its fn on, when it names systems only
/// (`unix`, `windows`, `target_os = "…"`, and `not(…)` of one of them); `None` for any
/// other condition (a feature, `all(…)`, `any(…)`). Only the attributes above the fn are
/// read: a `#[cfg]` on its module or file is not seen, so put a system test's `#[cfg]`
/// on the fn.
fn cfg_systems(attr: &str) -> Option<BTreeSet<&'static str>> {
    let inner = attr.trim().strip_prefix("#[cfg(")?.strip_suffix(")]")?;
    let inner: String = inner.chars().filter(|c| !c.is_whitespace()).collect();
    let one = |c: &str| -> Option<BTreeSet<&'static str>> {
        Some(match c {
            "unix" => BTreeSet::from(["linux", "macos"]),
            "windows" | "target_os=\"windows\"" => BTreeSet::from(["windows"]),
            "target_os=\"linux\"" => BTreeSet::from(["linux"]),
            "target_os=\"macos\"" => BTreeSet::from(["macos"]),
            _ => return None,
        })
    };
    match inner.strip_prefix("not(").and_then(|r| r.strip_suffix(')')) {
        Some(c) => {
            let not = one(c)?;
            Some(SYSTEMS.into_iter().filter(|s| !not.contains(s)).collect())
        }
        None => one(&inner),
    }
}

/// The `fn` after an item: its line, its name, whether a `#[cfg(…)]` compiles it on some
/// systems only, and the systems those that name systems leave (`None`: every one).
type FnAfter = (usize, String, bool, Option<BTreeSet<&'static str>>);

/// The name of the `fn` that follows line `after` (0-based: the line after the item's
/// last), past blank lines, comments and attributes, its line, whether a `#[cfg(…)]`
/// among them compiles it on some systems only, and on which.
fn fn_after(lines: &[&str], after: usize) -> Option<FnAfter> {
    let mut i = after;
    let mut cfg = false;
    let mut systems: Option<BTreeSet<&'static str>> = None;
    while i < lines.len() {
        let t = lines[i].trim();
        if t.is_empty() || t.starts_with("//") {
            i += 1;
            continue;
        }
        if t.starts_with("#[") || t.starts_with("#![") {
            cfg |= t.starts_with("#[cfg(") && !t.starts_with("#[cfg(test)]");
            if let Some(on) = cfg_systems(t) {
                systems = Some(match systems {
                    Some(before) => before.intersection(&on).copied().collect(),
                    None => on,
                });
            }
            // An attribute may span lines: to its closing bracket.
            let mut depth = 0i32;
            loop {
                for c in lines[i].chars() {
                    match c {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        _ => {}
                    }
                }
                i += 1;
                if depth <= 0 || i >= lines.len() {
                    break;
                }
            }
            continue;
        }
        let mut rest = t;
        for word in ["pub(crate) ", "pub(super) ", "pub ", "async ", "unsafe "] {
            rest = rest.strip_prefix(word).unwrap_or(rest);
        }
        let rest = rest.strip_prefix("fn ")?;
        let end = rest.find(|c: char| !(c.is_alphanumeric() || c == '_'))?;
        return (end > 0).then(|| (i, rest[..end].to_string(), cfg, systems));
    }
    None
}

/// A test item: its id, file and last line, and the systems of its `runs_on` (empty:
/// every one), as `tyr list` gives them.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    id: String,
    file: String,
    end_line: usize,
    runs_on: Vec<String>,
}

/// Where each item's test is.
#[derive(Debug, Default)]
struct Tests {
    /// By binary and libtest name, the items over the test.
    by_name: BTreeMap<(String, String), Vec<usize>>,
    /// Each item's tests (more than one when its file is in several binaries).
    of_item: Vec<Vec<(String, String)>>,
    /// Whether an item's test is compiled on some systems only (`#[cfg(unix)]`).
    on_some_systems: Vec<bool>,
    /// Problems: items followed by no `fn`, or in no test binary.
    problems: Vec<String>,
}

fn locate(root: &Path, items: &[Item]) -> Tests {
    let modules = modules(root);
    let mut tests = Tests {
        of_item: vec![Vec::new(); items.len()],
        on_some_systems: vec![false; items.len()],
        ..Tests::default()
    };
    let mut files: BTreeMap<&str, Option<String>> = BTreeMap::new();
    let mut inline: BTreeMap<&str, Vec<Vec<String>>> = BTreeMap::new();
    for (n, item) in items.iter().enumerate() {
        let text = files
            .entry(&item.file)
            .or_insert_with(|| std::fs::read_to_string(root.join(&item.file)).ok());
        let Some(text) = text else {
            tests
                .problems
                .push(format!("cannot read {} (item {})", item.file, item.id));
            continue;
        };
        let lines: Vec<&str> = text.lines().collect();
        let Some((at, name, cfg, systems)) = fn_after(&lines, item.end_line) else {
            tests.problems.push(format!(
                "no fn: the item {} at {}:{} is followed by no fn",
                item.id, item.file, item.end_line
            ));
            continue;
        };
        let Some(owners) = modules.get(&item.file) else {
            tests.problems.push(format!(
                "no binary: {} is in no test binary (item {}); add its crate to ROOTS in \
                 xtask/src/events.rs",
                item.file, item.id
            ));
            continue;
        };
        tests.on_some_systems[n] = cfg;
        // `runs_on` says what the fn's `#[cfg]` does, both ways.
        let written: BTreeSet<&str> = item.runs_on.iter().map(String::as_str).collect();
        let compiled: BTreeSet<&str> = systems.unwrap_or_else(|| SYSTEMS.into());
        let said: BTreeSet<&str> = match written.is_empty() {
            true => SYSTEMS.into(),
            false => written,
        };
        if said != compiled {
            let all = compiled.len() == SYSTEMS.len();
            let fix = match all {
                true => format!("`tyr set {} runs_on=`", item.id),
                false => format!(
                    "`tyr set {} runs_on={}`",
                    item.id,
                    compiled.iter().copied().collect::<Vec<_>>().join(",")
                ),
            };
            tests.problems.push(format!(
                "runs_on: the item {} at {}:{} says {}, but its fn {name} is compiled on {}: {fix}",
                item.id,
                item.file,
                item.end_line,
                match item.runs_on.is_empty() {
                    true => "every system".to_string(),
                    false => item.runs_on.join(", "),
                },
                match all {
                    true => "every system".to_string(),
                    false => compiled.iter().copied().collect::<Vec<_>>().join(", "),
                },
            ));
        }
        let open = inline
            .entry(&item.file)
            .or_insert_with(|| inline_mods(&lines));
        for (binary, path) in owners {
            let mut parts = path.clone();
            parts.extend(open[at].iter().cloned());
            parts.push(name.clone());
            let key = (binary.clone(), parts.join("::"));
            tests.by_name.entry(key.clone()).or_default().push(n);
            tests.of_item[n].push(key);
        }
    }
    // Items stacked over one test: one of them has most likely lost its own.
    for ((binary, path), over) in &tests.by_name {
        if over.len() > 1 {
            let ids: Vec<&str> = over.iter().map(|&n| items[n].id.as_str()).collect();
            tests.problems.push(format!(
                "several items: {binary}::{path} is the test of {}; each test has one item, \
                 an item over another's test has lost its own",
                ids.join(", ")
            ));
        }
    }
    tests
}

/// The test items, from `tyr list`'s `id`, `file`, `end_line` and `runs_on`
/// (tab-separated; `runs_on`'s values joined with `, `).
fn items_of(list: &str) -> Result<Vec<Item>, String> {
    let mut items = Vec::new();
    for line in list.lines().filter(|l| !l.trim().is_empty()) {
        let cells: Vec<&str> = line.trim_end_matches('\r').split('\t').collect();
        let [id, file, end, runs_on] = cells[..] else {
            return Err(format!("cannot read this line of `tyr list`: {line}"));
        };
        let end_line = end
            .trim()
            .parse()
            .map_err(|_| format!("cannot read this line of `tyr list`: {line}"))?;
        items.push(Item {
            id: id.to_string(),
            file: file.replace('\\', "/"),
            end_line,
            runs_on: (runs_on.split(','))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
        });
    }
    Ok(items)
}

// ---- The events ----

/// A lane's file read and its events made.
#[derive(Debug)]
struct Lane {
    /// The file's name without `.txt`.
    name: String,
    source: String,
    runs: Vec<Ran>,
}

/// What `map` wrote and found.
#[derive(Debug, Default)]
pub struct Mapped {
    /// One line per lane.
    pub lanes: Vec<String>,
    /// What fails `--check`.
    pub problems: Vec<String>,
    /// Doc tests, which cannot carry an item: listed only.
    pub doc_tests: Vec<String>,
    /// Events written, and of them failed or skipped.
    pub events: usize,
    pub not_passed: usize,
}

impl Mapped {
    pub fn text(&self) -> String {
        let mut out = String::new();
        for l in &self.lanes {
            out += &format!("{l}\n");
        }
        for p in &self.problems {
            out += &format!("{p}\n");
        }
        for d in &self.doc_tests {
            out += &format!("doc test (no item possible): {d}\n");
        }
        out += &format!(
            "{} events, {} not passed; {} problems\n",
            self.events,
            self.not_passed,
            self.problems.len()
        );
        out
    }
}

/// Writes `DIR/X.log` for each `DIR/X.txt`, with the items `tyr list` gives through `tyr`.
pub fn map(root: &Path, dir: &Path, mut tyr: Command) -> Result<Mapped, String> {
    let mut txt: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .collect();
    txt.sort();
    if txt.is_empty() {
        return Err(format!(
            "no test results in {}: run `cargo xtask test-events run LANE -- ARGS` first",
            dir.display()
        ));
    }
    tyr.current_dir(root).args([
        "list",
        "-t",
        "unittest",
        "-t",
        "integrationtest",
        "--select",
        "id,file,end_line,runs_on",
    ]);
    let o = tyr
        .output()
        .map_err(|e| format!("cannot run {tyr:?}: {e}"))?;
    if !o.status.success() {
        return Err(format!(
            "{tyr:?} failed: {}",
            String::from_utf8_lossy(&o.stderr)
        ));
    }
    let items = items_of(&String::from_utf8_lossy(&o.stdout))?;
    let tests = locate(root, &items);
    let mut lanes = Vec::new();
    for path in &txt {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let source = text.lines().next().unwrap_or("").trim_end_matches('\r');
        if !source.starts_with("<tyr-event-source ") {
            return Err(format!(
                "{} does not start with its <tyr-event-source>",
                path.display()
            ));
        }
        lanes.push(Lane {
            name: path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            source: source.to_string(),
            runs: parse(&text),
        });
    }
    let (mapped, logs) = events(&items, &tests, &lanes);
    for (lane, log) in lanes.iter().zip(logs) {
        let path = dir.join(format!("{}.log", lane.name));
        std::fs::write(&path, log).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    }
    Ok(mapped)
}

/// The events of each lane (its `.log`) and what was found over all of them.
fn events(items: &[Item], tests: &Tests, lanes: &[Lane]) -> (Mapped, Vec<String>) {
    let mut mapped = Mapped {
        problems: tests.problems.clone(),
        ..Mapped::default()
    };
    let mut reported: BTreeSet<(String, String)> = BTreeSet::new();
    let mut ran: BTreeSet<String> = BTreeSet::new();
    // The tests of a lane that is not among these.
    let mut elsewhere: BTreeSet<(String, String)> = BTreeSet::new();
    let given = |lane: &str| {
        let of = |l: &Lane| l.name.split_once('-').is_some_and(|(_, n)| n == lane);
        lanes.iter().any(of)
    };
    let mut logs = Vec::new();
    for lane in lanes {
        let mut log = format!("{}\n", lane.source);
        let mut trailer = String::new();
        let (mut tests_run, mut events, mut binaries) = (0, 0, 0);
        for run in &lane.runs {
            if run.doc {
                for (name, _) in &run.results {
                    mapped
                        .doc_tests
                        .push(format!("{} {}: {name}", lane.name, run.binary));
                }
                continue;
            }
            if let Some(line) = run.binary.strip_prefix('?') {
                mapped.problems.push(format!(
                    "no binary: cannot read the test binary of `Running {line}` in {}: its \
                     {} results are not counted",
                    lane.name,
                    run.results.len()
                ));
                continue;
            }
            binaries += 1;
            ran.insert(run.binary.clone());
            let told = run.results.len() + run.elsewhere.len();
            trailer += &format!(
                "binary {}: {} announced, {told} reported\n",
                run.binary, run.announced,
            );
            for (name, other) in &run.elsewhere {
                trailer += &format!("left to the lane {other}: {}::{name}\n", run.binary);
                if !given(other) {
                    elsewhere.insert((run.binary.clone(), name.clone()));
                }
            }
            if told < run.announced {
                mapped.problems.push(format!(
                    "stopped early: {} in {} announced {} tests and reported {} (it crashed, or \
                     other output broke a result's line)",
                    run.binary, lane.name, run.announced, told
                ));
            }
            for (name, status) in &run.results {
                tests_run += 1;
                let key = (run.binary.clone(), name.clone());
                let Some(over) = tests.by_name.get(&key) else {
                    trailer += &format!("no item: {}::{name}\n", run.binary);
                    mapped.problems.push(format!(
                        "no item: {}::{name} ran in {} without an item",
                        run.binary, lane.name
                    ));
                    continue;
                };
                reported.insert(key);
                for &n in over {
                    log += &format!(
                        "<tyr-event target=\"{}\" status=\"{}\" test=\"{}::{name}\"/>\n",
                        items[n].id,
                        status.word(),
                        run.binary
                    );
                    events += 1;
                    if *status != Status::Passed {
                        mapped.not_passed += 1;
                    }
                }
            }
        }
        mapped.events += events;
        mapped.lanes.push(format!(
            "{}: {binaries} binaries, {tests_run} tests, {events} events",
            lane.name
        ));
        logs.push(log + &trailer);
    }
    // A test compiled on some systems only is missing only where every system ran: a
    // run on one system (`verify`) does not build those of the others.
    let systems: BTreeSet<&str> = (lanes.iter())
        .map(|l| l.name.split_once('-').map_or(l.name.as_str(), |(os, _)| os))
        .collect();
    let every_system = ["linux", "macos", "windows"]
        .iter()
        .all(|os| systems.contains(os));
    for (n, item) in items.iter().enumerate() {
        let keys = &tests.of_item[n];
        let ran_here = keys.iter().any(|(b, _)| ran.contains(b))
            && (every_system || !tests.on_some_systems[n]);
        // Where every system's lanes are given, so are those a test is left to.
        let known = |k| reported.contains(k) || (!every_system && elsewhere.contains(k));
        if ran_here && !keys.iter().any(known) {
            let names: Vec<String> = keys.iter().map(|(b, p)| format!("{b}::{p}")).collect();
            mapped.problems.push(format!(
                "not found: the test of item {} at {}:{} ({}) reported in no lane",
                item.id,
                item.file,
                item.end_line,
                names.join(", ")
            ));
        }
    }
    (mapped, logs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory of the test, empty.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// <tyr-item id="3c0d3e92-c2f0-42c9-8ca8-901271aa6044" type="unittest">
    /// A lane's output gives each binary's results: the binary from `Running` lines in the
    /// deps layout, the build-dir layout and Windows' (`\`, `.exe`), coloured or not, and
    /// from `Doc-tests`; `ok`, `FAILED`, `ignored` (with a reason) and `- should panic`;
    /// a test named `results_…` and not `test result:`; CRLF and a child's output between
    /// the lines; how many tests a binary announced. `run`'s and the mapping's arguments
    /// are read, `--` before the test's.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn libtest_lines_become_results_by_binary() {
        let output = concat!(
            "   Compiling tyr-core v0.2.0\n",
            "     Running unittests src/lib.rs (target/debug/deps/tyr_core-0a1b2c3d4e5f6789)\r\n",
            "\r\n",
            "running 4 tests\r\n",
            "test api::tests::results_kept_to_a_readable_size ... ok\r\n",
            "a child's line, then\n",
            "test api::tests::fails ... FAILED\n",
            "test api::tests::later ... ignored\n",
            "test api::tests::why ... ignored, needs a terminal\n",
            "\n",
            "test result: FAILED. 1 passed; 1 failed; 2 ignored\n",
            "\u{1b}[1m\u{1b}[92m     Running\u{1b}[0m tests/cli/main.rs ",
            "(target/debug/build/tyr/0123abcd/out/cli-0123abcd)\n",
            "running 3 tests\n",
            "test check::panics - should panic ... ok\n",
            "test check::one ... ok\n",
            "     Running unittests src\\main.rs (target\\debug\\deps\\tyr-89abcdef.exe)\n",
            "running 1 test\n",
            "test tests::on_windows ... ok\n",
            "   Doc-tests tyr_core\n",
            "running 1 test\n",
            "test crates/tyr-core/src/lib.rs - parse (line 5) ... ok\n",
            "     Running a layout not known (target/debug/odd)\n",
            "running 1 test\n",
            "test tests::x ... ok\n",
        );
        let runs = parse(output);
        let names: Vec<(&str, bool, usize, usize)> = (runs.iter())
            .map(|r| (r.binary.as_str(), r.doc, r.announced, r.results.len()))
            .collect();
        assert_eq!(
            names,
            [
                ("tyr_core", false, 4, 4),
                ("cli", false, 3, 2),
                ("tyr", false, 1, 1),
                ("tyr_core", true, 1, 1),
                ("?a layout not known (target/debug/odd)", false, 1, 1),
            ]
        );
        assert_eq!(
            runs[0].results,
            [
                (
                    "api::tests::results_kept_to_a_readable_size".into(),
                    Status::Passed
                ),
                ("api::tests::fails".into(), Status::Failed),
                ("api::tests::later".into(), Status::Skipped),
                ("api::tests::why".into(), Status::Skipped),
            ]
        );
        assert_eq!(runs[1].results[0].0, "check::panics");
        assert_eq!(
            runs[3].results[0].0,
            "crates/tyr-core/src/lib.rs - parse (line 5)"
        );
        assert_eq!(result_of("test result: ok. 3 passed"), None);
        assert_eq!(result_of("test x ... okay"), None);
        assert_eq!(binary_of("tests/a.rs (target/debug/deps/a)"), None);
        let args = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        assert_eq!(
            options(&args(
                "run web --out ev -- --manifest-path m --locked -- --exact"
            )),
            Some(Options::Run {
                lane: "web".into(),
                out: Some("ev".into()),
                args: args("--manifest-path m --locked -- --exact"),
            })
        );
        assert_eq!(options(&args("run web --locked")), None);
        assert_eq!(options(&args("run Web --")), None);
        assert_eq!(
            options(&args("--check --tyr t/tyr ev")),
            Some(Options::Map {
                check: true,
                tyr: Some("t/tyr".into()),
                dir: Some("ev".into()),
            })
        );
        assert_eq!(options(&args("--strict")), None);
        let root = scratch("quiet");
        let err = run_lane(&root, &root, "x", &args("--locked -- -q")).unwrap_err();
        assert!(err.starts_with("-q changes libtest's lines"), "{err}");
        let err = run_lane(&root, &root, "x", &args("--locked -- --format terse")).unwrap_err();
        assert!(err.starts_with("--format changes"), "{err}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The tree of `items_find_their_test_by_the_fn_below`: a crate with every kind of
    /// module, and its items.
    fn tree(root: &Path) -> Vec<Item> {
        let src = root.join("crates/tyr/src");
        write(
            src.join("main.rs"),
            concat!(
                "mod a;\n",
                "pub(crate) mod b;\n",
                "#[cfg(test)]\n",
                "mod tests {\n",
                "    /// <tyr-item id=\"1\" type=\"unittest\">\n",
                "    /// </tyr-item>\n",
                "    #[test]\n",
                "    fn in_main() {}\n",
                "\n",
                "    mod deeper {\n",
                "        /// <tyr-item id=\"2\" type=\"unittest\">\n",
                "        /// </tyr-item>\n",
                "        // a comment\n",
                "\n",
                "        #[tokio::test(\n",
                "            flavor = \"multi_thread\"\n",
                "        )]\n",
                "        #[cfg(unix)]\n",
                "        async fn nested() {}\n",
                "    }\n",
                "\n",
                "    /// <tyr-item id=\"3\" type=\"unittest\">\n",
                "    /// </tyr-item>\n",
                "    /// <tyr-item id=\"4\" type=\"unittest\">\n",
                "    /// </tyr-item>\n",
                "    #[test]\n",
                "    fn two_items() {}\n",
                "\n",
                "    /// <tyr-item id=\"5\" type=\"unittest\">\n",
                "    /// </tyr-item>\n",
                "    const NOT_A_FN: u8 = 1;\n",
                "}\n",
            ),
        );
        write(
            src.join("a.rs"),
            "mod part;\n#[path = \"a/other_name.rs\"]\nmod renamed;\n",
        );
        write(src.join("a/part.rs"), "#[test]\nfn in_part() {}\n");
        write(src.join("a/other_name.rs"), "#[test]\nfn in_renamed() {}\n");
        write(src.join("b/mod.rs"), "mod c;\n");
        write(src.join("b/c.rs"), "#[test]\nfn in_c() {}\n");
        write(
            root.join("crates/tyr/tests/mcp.rs"),
            "mod common;\n#[test]\nfn in_mcp() {}\n",
        );
        write(
            root.join("crates/tyr/tests/cli/main.rs"),
            "#[path = \"../common/mod.rs\"]\nmod common;\nmod check;\n",
        );
        write(
            root.join("crates/tyr/tests/cli/check.rs"),
            "#[test]\nfn in_check() {}\n",
        );
        write(
            root.join("crates/tyr/tests/common/mod.rs"),
            "#[test]\nfn shared() {}\n",
        );
        let item = |id: &str, file: &str, end_line| Item {
            id: id.into(),
            file: file.into(),
            end_line,
            runs_on: Vec::new(),
        };
        let unix = Item {
            runs_on: vec!["linux".into(), "macos".into()],
            ..item("2", "crates/tyr/src/main.rs", 12)
        };
        vec![
            item("1", "crates/tyr/src/main.rs", 6),
            unix,
            item("3", "crates/tyr/src/main.rs", 23),
            item("4", "crates/tyr/src/main.rs", 25),
            item("5", "crates/tyr/src/main.rs", 30),
            item("6", "crates/tyr/src/a/part.rs", 0),
            item("7", "crates/tyr/src/a/other_name.rs", 0),
            item("8", "crates/tyr/src/b/c.rs", 0),
            item("9", "crates/tyr/tests/mcp.rs", 1),
            item("10", "crates/tyr/tests/cli/check.rs", 0),
            item("11", "crates/tyr/tests/common/mod.rs", 0),
        ]
    }

    /// <tyr-item id="de9b25d8-62e6-42ca-a6b8-da10488ef613" type="unittest">
    /// An item's test is the first fn after it, past comments and attributes over several
    /// lines (`#[tokio::test(…)]`, `#[cfg(unix)]`), named by its binary and its module path:
    /// `main.rs`, `mod.rs` and a crate's test root add nothing, `x.rs` and `x/part.rs` add
    /// theirs, `#[path]` the declared name, inline `mod` blocks theirs, and a test root's
    /// file its binary; a file in two binaries gives a test in each, two items over one fn
    /// both get it, and an item followed by no fn is a problem.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_find_their_test_by_the_fn_below() {
        let root = scratch("locate");
        let items = tree(&root);
        let tests = locate(&root, &items);
        let names: Vec<Vec<String>> = (tests.of_item.iter())
            .map(|keys| keys.iter().map(|(b, p)| format!("{b}::{p}")).collect())
            .collect();
        let one = |s: &str| vec![s.to_string()];
        assert_eq!(
            names,
            [
                one("tyr::tests::in_main"),
                one("tyr::tests::deeper::nested"),
                one("tyr::tests::two_items"),
                one("tyr::tests::two_items"),
                vec![],
                one("tyr::a::part::in_part"),
                one("tyr::a::renamed::in_renamed"),
                one("tyr::b::c::in_c"),
                one("mcp::in_mcp"),
                one("cli::check::in_check"),
                vec!["cli::common::shared".into(), "mcp::common::shared".into()],
            ]
        );
        assert_eq!(
            tests.by_name[&("tyr".into(), "tests::two_items".into())],
            [2, 3]
        );
        assert_eq!(tests.problems.len(), 2, "{:?}", tests.problems);
        assert!(tests.problems[0].starts_with("no fn: the item 5 at crates/tyr/src/main.rs:30"));
        assert!(
            tests.problems[1]
                .starts_with("several items: tyr::tests::two_items is the test of 3, 4;"),
            "{:?}",
            tests.problems
        );
        assert_eq!(
            tests.on_some_systems.iter().filter(|c| **c).count(),
            1,
            "only the #[cfg(unix)] test"
        );
        assert!(tests.on_some_systems[1]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// <tyr-item id="0e8b4c2d-9a7f-4d16-b3e5-6f1a2c9d7e48" type="unittest">
    /// A test item's `runs_on` says what its fn's `#[cfg(…)]` does, both ways: `unix`,
    /// `windows`, `target_os = "…"` and `not(…)` of one name systems (two attributes, the
    /// systems both leave), a feature names none; an item whose `runs_on` is unset over a
    /// `#[cfg(unix)]` fn, or set over a fn on every system, is a problem naming the
    /// `tyr set` that fixes it; `tyr list`'s fourth column gives `runs_on`.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn runs_on_follows_cfg() {
        let set = |s: &[&'static str]| Some(s.iter().copied().collect::<BTreeSet<_>>());
        assert_eq!(cfg_systems("#[cfg(unix)]"), set(&["linux", "macos"]));
        assert_eq!(cfg_systems("#[cfg(windows)]"), set(&["windows"]));
        assert_eq!(cfg_systems("#[cfg(not(unix))]"), set(&["windows"]));
        assert_eq!(
            cfg_systems("#[cfg(not(windows))]"),
            set(&["linux", "macos"])
        );
        assert_eq!(
            cfg_systems("#[cfg(target_os = \"linux\")]"),
            set(&["linux"])
        );
        assert_eq!(cfg_systems("#[cfg(feature = \"tui\")]"), None);
        assert_eq!(cfg_systems("#[cfg(any(unix, windows))]"), None);
        let lines = [
            "#[cfg(unix)]",
            "#[cfg(not(target_os = \"macos\"))]",
            "#[test]",
            "fn only_linux() {}",
        ];
        let (_, name, cfg, systems) = fn_after(&lines, 0).unwrap();
        assert_eq!((name.as_str(), cfg), ("only_linux", true));
        assert_eq!(systems, set(&["linux"]));
        assert_eq!(fn_after(&["#[test]", "fn x() {}"], 0).unwrap().3, None);

        let root = scratch("runs-on");
        let file = "crates/tyr/src/main.rs";
        std::fs::create_dir_all(root.join("crates/tyr/src")).unwrap();
        std::fs::write(
            root.join(file),
            concat!(
                "#[cfg(test)]\nmod tests {\n",
                "    // 1\n    #[cfg(unix)]\n    #[test]\n    fn a() {}\n",
                "    // 2\n    #[test]\n    fn b() {}\n",
                "    // 3\n    #[cfg(windows)]\n    #[test]\n    fn c() {}\n}\n",
            ),
        )
        .unwrap();
        let list = "1\tcrates/tyr/src/main.rs\t3\t\n2\tcrates/tyr/src/main.rs\t7\tlinux\n3\tcrates/tyr/src/main.rs\t10\twindows\n";
        let items = items_of(list).unwrap();
        assert_eq!(items[1].runs_on, ["linux"]);
        let tests = locate(&root, &items);
        assert_eq!(
            tests.problems,
            [
                "runs_on: the item 1 at crates/tyr/src/main.rs:3 says every system, but its fn a is compiled on linux, macos: `tyr set 1 runs_on=linux,macos`",
                "runs_on: the item 2 at crates/tyr/src/main.rs:7 says linux, but its fn b is compiled on every system: `tyr set 2 runs_on=`",
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// <tyr-item id="ad6fc8da-b6a8-4722-b7eb-1c3db233d5f2" type="unittest">
    /// Each lane's `.txt` becomes a `.log`: its source line kept, an event per item whose
    /// test reported (two items over one fn, two events), and the counts; over all lanes a
    /// test without an item, an item whose binary ran but whose test reported nowhere, a
    /// binary that stopped early and an item with no fn are each a problem, while an item
    /// reported in one lane only, or whose binary ran in no lane, is none. A test ignored as
    /// another lane's (`lane NAME: …`) has no event, and is missing where that lane is given
    /// without its result, or every system's lanes are. Doc tests are listed, not problems.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn events_are_written_per_lane_and_checked_over_all() {
        let root = scratch("events");
        let items = tree(&root);
        let tests = locate(&root, &items);
        let lane = |name: &str, output: &str| Lane {
            name: name.into(),
            source: format!("<tyr-event-source type=\"test-run\" lane=\"{name}\"/>"),
            runs: parse(output),
        };
        let default = lane(
            "linux-default",
            concat!(
                "Running unittests src/main.rs (target/debug/deps/tyr-0123)\n",
                "running 7 tests\n",
                "test tests::in_main ... ok\n",
                "test tests::deeper::nested ... FAILED\n",
                "test tests::two_items ... ok\n",
                "test a::part::in_part ... ignored\n",
                "test a::renamed::in_renamed ... ok\n",
                "test b::c::in_c ... ok\n",
                "test tests::without_item ... ok\n",
                "Running tests/mcp.rs (target/debug/deps/mcp-0123)\n",
                "running 3 tests\n",
                "test in_mcp ... ok\n",
                "test common::shared ... ok\n",
                "Doc-tests tyr\n",
                "running 1 test\n",
                "test src/main.rs - x (line 1) ... ok\n",
            ),
        );
        let slim = lane(
            "linux-slim",
            concat!(
                "Running unittests src/main.rs (target/debug/deps/tyr-4567)\n",
                "running 1 test\n",
                "test tests::in_main ... ok\n",
            ),
        );
        let (mapped, logs) = events(&items, &tests, &[default, slim]);
        assert_eq!(
            logs[0],
            concat!(
                "<tyr-event-source type=\"test-run\" lane=\"linux-default\"/>\n",
                "<tyr-event target=\"1\" status=\"passed\" test=\"tyr::tests::in_main\"/>\n",
                "<tyr-event target=\"2\" status=\"failed\" test=\"tyr::tests::deeper::nested\"/>\n",
                "<tyr-event target=\"3\" status=\"passed\" test=\"tyr::tests::two_items\"/>\n",
                "<tyr-event target=\"4\" status=\"passed\" test=\"tyr::tests::two_items\"/>\n",
                "<tyr-event target=\"6\" status=\"skipped\" test=\"tyr::a::part::in_part\"/>\n",
                "<tyr-event target=\"7\" status=\"passed\" test=\"tyr::a::renamed::in_renamed\"/>\n",
                "<tyr-event target=\"8\" status=\"passed\" test=\"tyr::b::c::in_c\"/>\n",
                "<tyr-event target=\"9\" status=\"passed\" test=\"mcp::in_mcp\"/>\n",
                "<tyr-event target=\"11\" status=\"passed\" test=\"mcp::common::shared\"/>\n",
                "binary tyr: 7 announced, 7 reported\n",
                "no item: tyr::tests::without_item\n",
                "binary mcp: 3 announced, 2 reported\n",
            )
        );
        assert!(logs[1].ends_with("binary tyr: 1 announced, 1 reported\n"));
        assert_eq!(
            mapped.lanes,
            [
                "linux-default: 2 binaries, 9 tests, 9 events",
                "linux-slim: 1 binaries, 1 tests, 1 events"
            ]
        );
        assert_eq!((mapped.events, mapped.not_passed), (10, 2));
        assert_eq!(
            mapped.doc_tests,
            ["linux-default tyr: src/main.rs - x (line 1)"]
        );
        // Item 10's binary (cli) ran nowhere; item 11 reported in mcp only: neither counts.
        let problems: Vec<&str> = (mapped.problems.iter())
            .map(|p| p.split(':').next().unwrap())
            .collect();
        assert_eq!(
            problems,
            ["no fn", "several items", "no item", "stopped early"],
            "{mapped:?}"
        );
        // The test of an item that ran nowhere though its binary did.
        let only_slim = lane(
            "linux-slim",
            concat!(
                "Running unittests src/main.rs (target/debug/deps/tyr-4567)\n",
                "running 1 test\n",
                "test tests::in_main ... ok\n",
            ),
        );
        let missing = |lanes: &[Lane]| {
            let (mapped, _) = events(&items, &tests, lanes);
            let found: Vec<String> = (mapped.problems.iter())
                .filter(|p| p.starts_with("not found"))
                .cloned()
                .collect();
            (found, mapped.text())
        };
        // The `#[cfg(unix)]` test is not missing where not every system ran.
        let (found, text) = missing(&[only_slim]);
        assert_eq!(found.len(), 5, "{found:?}");
        assert!(found[0].contains("(tyr::tests::two_items)"), "{found:?}");
        assert!(
            text.ends_with("1 events, 0 not passed; 7 problems\n"),
            "{text}"
        );
        let every: Vec<Lane> = ["linux-slim", "macos-slim", "windows-slim"]
            .iter()
            .map(|n| {
                lane(
                    n,
                    "Running unittests src/main.rs (target/debug/deps/tyr-4567)\nrunning 0 tests\n",
                )
            })
            .collect();
        let (found, _) = missing(&every);
        assert!(
            found
                .iter()
                .any(|f| f.contains("(tyr::tests::deeper::nested)")),
            "{found:?}"
        );
        // A test left to a lane has no event outside it, and is missing only where that lane
        // is given and has no result.
        let left = || {
            lane(
                "linux-default",
                "Running tests/mcp.rs (target/debug/deps/mcp-0123)\nrunning 2 tests\n\
                 test in_mcp ... ignored, lane browser: needs Chrome\n\
                 test common::shared ... ok\n",
            )
        };
        let browser = |ran: &str| {
            let running = "Running tests/mcp.rs (target/debug/deps/mcp-0123)\n";
            lane("linux-browser", &format!("{running}{ran}"))
        };
        let (mapped, logs) = events(&items, &tests, &[left()]);
        assert!(
            !logs[0].contains("target=\"9\"")
                && logs[0].ends_with("left to the lane browser: mcp::in_mcp\n"),
            "{}",
            logs[0]
        );
        let not_found = |m: &Mapped| m.problems.iter().any(|p| p.contains("(mcp::in_mcp)"));
        assert!(!not_found(&mapped) && !mapped.text().contains("stopped early"));
        let ran = browser("running 1 test\ntest in_mcp ... ok\n");
        let (mapped, logs) = events(&items, &tests, &[left(), ran]);
        assert!(!not_found(&mapped) && logs[1].contains("target=\"9\" status=\"passed\""));
        let (mapped, _) = events(&items, &tests, &[left(), browser("running 0 tests\n")]);
        assert!(not_found(&mapped), "{mapped:?}");
        // CI's gate, where that lane's file is missing.
        let mut every = vec![left(), left(), left()];
        every[1].name = "macos-default".into();
        every[2].name = "windows-default".into();
        assert!(not_found(&events(&items, &tests, &every).0));
        // A `Running` line whose binary cannot be read: a problem, its results not counted.
        let odd = lane(
            "linux-odd",
            "Running somewhere (x)\nrunning 1 test\ntest in_mcp ... ok\n",
        );
        let (mapped, logs) = events(&items, &tests, &[odd]);
        assert!(
            mapped
                .problems
                .iter()
                .any(|p| p.starts_with("no binary: cannot read"))
        );
        assert_eq!(logs[0].lines().count(), 1, "{}", logs[0]);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// <tyr-item id="09decc72-7133-4669-9fd1-ecd3273ccded" type="unittest">
    /// Every crate of the repository and xtask has its test binary's root in the table, and
    /// the repository's own files are reached from them: each binary's root exists, and
    /// `tests/` adds a binary per file and per directory with a `main.rs`.
    /// <tyr-link type="verifies" target="bbccba95-b8e4-4993-a192-ccdcb36d7c40"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_crate_has_its_test_binary() {
        let root = crate::root();
        let mut crates: Vec<String> = std::fs::read_dir(root.join("crates"))
            .unwrap()
            .flatten()
            .filter(|e| e.path().join("Cargo.toml").is_file())
            .map(|e| format!("crates/{}/", e.file_name().to_string_lossy()))
            .collect();
        crates.push("xtask/".into());
        for c in &crates {
            assert!(
                ROOTS.iter().any(|(f, _)| f.starts_with(c.as_str())),
                "{c} has no entry in ROOTS"
            );
        }
        for (file, _) in ROOTS {
            assert!(root.join(file).is_file(), "{file}");
        }
        let names: Vec<String> = binaries(&root).into_iter().map(|(_, b)| b).collect();
        for b in ["tyr_core", "tyr", "cli", "mcp", "webui", "tyr_web", "xtask"] {
            assert!(names.iter().any(|n| n == b), "{b} in {names:?}");
        }
        let modules = modules(&root);
        assert_eq!(
            modules["crates/tyr/src/tui/app/log.rs"],
            [(
                "tyr".to_string(),
                vec!["tui".into(), "app".into(), "app_log".into()]
            )]
        );
        assert_eq!(
            modules["crates/tyr-core/src/vcs/mod.rs"],
            [("tyr_core".to_string(), vec!["vcs".to_string()])]
        );
    }

    /// A job of a workflow: its lines, from `  NAME:` under `jobs:` to the next job.
    fn job<'a>(workflow: &'a str, name: &str) -> &'a str {
        let jobs = &workflow[workflow.find("\njobs:\n").expect("jobs:")..];
        let head = format!("\n  {name}:\n");
        let start = jobs.find(&head).unwrap_or_else(|| panic!("no job {name}")) + 1;
        let rest = &jobs[start + head.len() - 1..];
        let end = (rest.match_indices("\n  "))
            .find(|(i, _)| {
                let after = &rest[i + 3..];
                !after.starts_with(' ') && !after.starts_with('#')
            })
            .map_or(rest.len(), |(i, _)| i);
        &jobs[start..start + head.len() - 1 + end]
    }

    /// <tyr-item id="7b20d2db-a77b-4726-8947-9e0f745dc5fe" type="unittest">
    /// CI runs every test lane through `cargo xtask test-events run` (no bare `cargo test`
    /// in the test and web jobs) and keeps its output; its evidence job, after both,
    /// writes the self-test's events, runs `--check` and `tyr events --strict` over every
    /// file and per system over its own, and keeps the files 90 days. A release writes the self-test's events on each target, judges
    /// them with CI's in a job that `publish` needs, and reports them; `publish` also needs
    /// every crate's tests without the front ends, which neither a merge nor CI runs.
    /// <tyr-link type="verifies" target="94e04b87-a1c9-4ce0-be19-f87dd7197ab8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ci_and_release_run_the_lanes_and_the_gate() {
        let read = |f: &str| std::fs::read_to_string(crate::root().join(f)).unwrap();
        let ci = read(".github/workflows/ci.yml");
        let (test, web, evidence) = (job(&ci, "test"), job(&ci, "web"), job(&ci, "evidence"));
        for j in [test, web] {
            assert!(
                !j.lines().any(|l| l.trim().starts_with("run: cargo test")),
                "a bare cargo test in\n{j}"
            );
            assert!(j.contains("path: target/tyr-events/*.txt"), "{j}");
        }
        for lane in [
            "run default -- --workspace --locked",
            "run xtask -- --manifest-path xtask/Cargo.toml --locked",
            "run no-default-features -- -p tyr --no-default-features --locked",
        ] {
            assert!(
                test.contains(&format!("cargo xtask test-events {lane}")),
                "{lane}"
            );
        }
        assert!(test.contains("os: [ubuntu-latest, macos-26-intel, windows-latest]"));
        assert!(web.contains(
            "cargo xtask test-events run web -- --manifest-path crates/tyr-web/Cargo.toml"
        ));
        assert!(web.contains(
            "cargo xtask test-events run browser -- -p tyr --test browser --locked -- --ignored"
        ));
        for want in [
            "needs: [test, web]",
            "if: ${{ !cancelled() }}",
            "self-test --events target/tyr-events/",
            "cargo xtask test-events --check --tyr target/debug/tyr",
            "tyr events --strict --summary 'target/tyr-events/*.log'",
            "for os in linux macos windows; do",
            "tyr events --strict --summary \"target/tyr-events/$os-*.log\" || status=1",
            "name: tyr-events\n",
            "retention-days: 90",
        ] {
            assert!(evidence.contains(want), "{want} in\n{evidence}");
        }
        let release = read(".github/workflows/release.yml");
        assert!(
            job(&release, "self-test").contains(
                "self-test --out \"$GITHUB_WORKSPACE/reports\" \\\n            --events "
            )
        );
        let evidence = job(&release, "evidence");
        for want in [
            "needs: [meta, build, self-test]",
            "--name tyr-events",
            "events --strict --summary",
            "report --events",
            "name: release-evidence",
        ] {
            assert!(evidence.contains(want), "{want} in\n{evidence}");
        }
        assert!(
            job(&release, "every-test")
                .contains("run: cargo test --workspace --no-default-features --locked")
        );
        let publish = job(&release, "publish");
        assert!(publish.contains("needs: [meta, every-test, build, self-test, evidence]"));
        assert!(publish.contains("name: release-evidence"));
    }
}
