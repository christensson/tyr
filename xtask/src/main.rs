//! Build tasks.
//!
//! `cargo xtask verify [--web] [--full] [--jobs N]` runs the checks of every change in one command
//! (see `verify.rs`).
//!
//! `cargo xtask bench locks` runs writers of several front ends at once against a generated
//! project and reports their latencies and the lock's waits and holds (see `bench.rs`).
//!
//! `cargo xtask web` builds the browser app (`crates/tyr-web`) for wasm32,
//! runs `wasm-bindgen` on it and writes the result with the app's static files into
//! `crates/tyr-server/assets`, which `tyr-server` embeds. The release build is the one
//! that ships (fat LTO, about 90 s after a change); `--quick` builds the app's `quick`
//! profile, the release build without LTO and in parallel (seconds after a change, a
//! larger file: what `verify --web` uses), and `--dev` a debug build.
//!
//! Needs the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` of the version in
//! `crates/tyr-web/Cargo.lock` (`cargo install wasm-bindgen-cli --version V`). The release
//! build also runs `wasm-opt` (binaryen) of the version CI pins: without it the build
//! still succeeds, says so, and its wasm is 8 % larger than the one CI checks against the
//! size budget, which `verify --web --full` therefore refuses to check.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

mod bench;
mod verify;

const USAGE: &str = "usage:
  cargo xtask web [--quick|--dev]
  builds the web UI into crates/tyr-server/assets: the release build, or with
  --quick the same without LTO (seconds after a change, a larger file), or with
  --dev a debug build
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("web") => match web_profile(&args[1..]) {
            Some(profile) => web(profile),
            None => Err(usage()),
        },
        Some("bench") => match bench::options(&args[1..]) {
            Some(opts) => bench::run(root(), opts),
            None => Err(usage()),
        },
        Some("verify") => match verify_options(&args[1..]) {
            Some(opts) => verify::verify(root(), opts),
            None => Err(usage()),
        },
        _ => Err(usage()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn usage() -> String {
    format!("{USAGE}  {}  {}", verify::usage(), bench::usage())
}

fn verify_options(args: &[String]) -> Option<verify::Options> {
    let mut opts = verify::Options {
        web: false,
        full: false,
        jobs: None,
    };
    let mut args = args.iter();
    while let Some(a) = args.next() {
        let jobs = match a.strip_prefix("--jobs=") {
            Some(n) => Some(n),
            None if a == "--jobs" => Some(args.next()?.as_str()),
            None => None,
        };
        match (a.as_str(), jobs) {
            (_, Some(n)) => opts.jobs = Some(n.parse().ok().filter(|&n: &usize| n > 0)?),
            ("--web", _) => opts.web = true,
            ("--full", _) => opts.full = true,
            _ => return None,
        }
    }
    Some(opts)
}

/// How `cargo xtask web` builds the app.
#[derive(Clone, Copy, PartialEq)]
enum WebProfile {
    /// `--release`: what ships, and what the size budget is for.
    Release,
    /// The app's `quick` profile: release without LTO, incremental.
    Quick,
    /// A debug build.
    Dev,
}

impl WebProfile {
    /// The directory cargo builds the profile into, under `target/<triple>`.
    fn dir(self) -> &'static str {
        match self {
            WebProfile::Release => "release",
            WebProfile::Quick => "quick",
            WebProfile::Dev => "debug",
        }
    }

    /// `cargo xtask web`'s flag that chooses the profile.
    fn xtask_flag(self) -> Option<&'static str> {
        match self {
            WebProfile::Release => None,
            WebProfile::Quick => Some("--quick"),
            WebProfile::Dev => Some("--dev"),
        }
    }

    /// cargo's arguments that choose the profile.
    fn cargo_args(self) -> &'static [&'static str] {
        match self {
            WebProfile::Release => &["--release"],
            WebProfile::Quick => &["--profile", "quick"],
            WebProfile::Dev => &[],
        }
    }
}

/// `--quick` or `--dev` (not both), else the release build; `None` for anything else.
fn web_profile(args: &[String]) -> Option<WebProfile> {
    let mut profile = WebProfile::Release;
    for a in args {
        let next = match a.as_str() {
            "--quick" => WebProfile::Quick,
            "--dev" => WebProfile::Dev,
            _ => return None,
        };
        if profile != WebProfile::Release && profile != next {
            return None;
        }
        profile = next;
    }
    Some(profile)
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn run(cmd: &mut Command) -> Result<(), String> {
    let status = cmd
        .status()
        .map_err(|e| format!("cannot run {cmd:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?} failed: {status}"))
    }
}

/// The wasm-bindgen version the app's lock file holds.
fn locked_bindgen(web: &Path) -> Result<String, String> {
    let lock = std::fs::read_to_string(web.join("Cargo.lock"))
        .map_err(|e| format!("cannot read crates/tyr-web/Cargo.lock: {e}"))?;
    let mut lines = lock.lines();
    while let Some(l) = lines.next() {
        if l == "name = \"wasm-bindgen\""
            && let Some(v) = lines.next().and_then(|v| v.strip_prefix("version = \""))
        {
            return Ok(v.trim_end_matches('"').to_string());
        }
    }
    Err("no wasm-bindgen in crates/tyr-web/Cargo.lock".into())
}

fn web(profile: WebProfile) -> Result<(), String> {
    let root = root();
    let web = root.join("crates/tyr-web");
    let out = root.join("crates/tyr-server/assets");

    let want = locked_bindgen(&web)?;
    let have = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .map_err(|_| {
            format!("wasm-bindgen not found: `cargo install wasm-bindgen-cli --version {want}`")
        })?;
    let have = String::from_utf8_lossy(&have.stdout);
    if !have.split_whitespace().any(|w| w == want) {
        return Err(format!(
            "wasm-bindgen is {}, the app needs {want}: `cargo install wasm-bindgen-cli --version {want}`",
            have.trim()
        ));
    }

    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let mut build = Command::new(cargo);
    build
        .current_dir(&web)
        .args(["build", "--locked", "--target", "wasm32-unknown-unknown"])
        .args(profile.cargo_args());
    run(&mut build)?;

    if out.exists() {
        std::fs::remove_dir_all(&out)
            .map_err(|e| format!("cannot clear {}: {e}", out.display()))?;
    }
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    // Where cargo built it: `CARGO_TARGET_DIR` (relative to the app, where cargo ran)
    // when set.
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(|t| web.join(t))
        .unwrap_or_else(|| web.join("target"));
    let wasm = target.join(format!(
        "wasm32-unknown-unknown/{}/tyr-web.wasm",
        profile.dir()
    ));
    let mut bindgen = Command::new("wasm-bindgen");
    bindgen.args([
        "--target",
        "web",
        "--no-typescript",
        "--out-name",
        "tyr-web",
    ]);
    if profile != WebProfile::Dev {
        // Function names for stack traces: over two thirds of the file. A panic still
        // logs its message.
        bindgen.arg("--remove-name-section");
    }
    run(bindgen.arg("--out-dir").arg(&out).arg(&wasm))?;

    let bg = out.join("tyr-web_bg.wasm");
    // Not for the quick build: it is for trying the app, and wasm-opt's seconds would
    // be most of its time.
    if profile == WebProfile::Release {
        if wasm_opt_version().is_some() {
            run(Command::new("wasm-opt")
                .args([
                    "-Oz",
                    "--enable-bulk-memory",
                    "--enable-nontrapping-float-to-int",
                    "-o",
                ])
                .arg(&bg)
                .arg(&bg))?;
        } else {
            println!(
                "note: wasm-opt not found, the wasm is not optimised (8 % larger than CI's): {}",
                wasm_opt_hint(&root)
            );
        }
    }
    copy_dir(&web.join("static"), &out)?;
    let wasm = std::fs::read(&bg).unwrap_or_default();
    println!(
        "built {} ({} kB wasm, {} kB gzip)",
        out.display(),
        wasm.len() / 1024,
        gzip_size(&wasm) / 1024
    );
    Ok(())
}

/// The version of the `wasm-opt` on PATH (`123` of `wasm-opt version 123 (version_123)`),
/// `None` when there is none.
pub(crate) fn wasm_opt_version() -> Option<String> {
    let o = Command::new("wasm-opt").arg("--version").output().ok()?;
    if !o.status.success() {
        return None;
    }
    let out = String::from_utf8_lossy(&o.stdout);
    let mut words = out.split_whitespace();
    words.find(|w| *w == "version");
    Some(words.next().unwrap_or("unknown").to_string())
}

/// The binaryen version CI installs: the `v=` of its workflow's binaryen step.
pub(crate) fn binaryen_pin(root: &Path) -> Option<String> {
    let ci = std::fs::read_to_string(root.join(".github/workflows/ci.yml")).ok()?;
    let step = &ci[ci.find("binaryen")?..];
    step.lines()
        .find_map(|l| l.trim().strip_prefix("v="))
        .map(str::to_string)
}

/// How to install the wasm-opt CI uses.
pub(crate) fn wasm_opt_hint(root: &Path) -> String {
    match binaryen_pin(root) {
        Some(v) => format!(
            "install binaryen {v} as CI does: `binaryen-version_{v}-<arch>-<os>.tar.gz` of \
             https://github.com/WebAssembly/binaryen/releases/tag/version_{v}, its `bin/` on PATH"
        ),
        None => "install binaryen (wasm-opt) of the version .github/workflows/ci.yml pins, \
                 its `bin/` on PATH"
            .into(),
    }
}

/// The size of `bytes` gzipped at level 9, as a browser downloads them: the deflate
/// stream and gzip's 18 bytes of header and trailer.
pub(crate) fn gzip_size(bytes: &[u8]) -> usize {
    miniz_oxide::deflate::compress_to_vec(bytes, 9).len() + 18
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());
        if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
            std::fs::create_dir_all(&target).map_err(|e| e.to_string())?;
            copy_dir(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
