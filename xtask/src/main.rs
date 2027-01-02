//! Build tasks.
//!
//! `cargo xtask verify [--web] [--full] [--all] [--jobs N]` runs the checks of every change in one command
//! (see `verify.rs`).
//!
//! `cargo xtask release-check vX.Y.Z | --dry-run` says whether a version may be released
//! (see `release.rs`).
//!
//! `cargo xtask test-events` runs a lane of tyr's tests and keeps its output, and turns
//! the outputs into events per test item, for `tyr events` (see `events.rs`).
//!
//! `cargo xtask bench locks` runs writers of several front ends at once against a generated
//! project and reports their latencies and the lock's waits and holds (see `bench.rs`);
//! `cargo xtask bench linked N` serves a product and N projects that use it (see
//! `bench/linked.rs`).
//!
//! `cargo xtask web` builds the browser app (`crates/tyr-web`) for wasm32, runs
//! `wasm-bindgen` on it and writes the files of the result and the app's static files
//! that changed into `crates/tyr-server/assets`, which `tyr-server` embeds. The release
//! build is the one that ships (fat LTO, about 90 s after a change); `--quick` builds
//! the app's `quick` profile, the release build without LTO and in parallel (seconds
//! after a change, a larger file: what `verify --web` uses), `--merge` its `merge` profile
//! (fat LTO too, in 16 units: a third of the time, about 1 % larger; what `verify --web
//! --full` holds to the size budget), and `--dev` a debug build. CI and releases build
//! with no flag.
//!
//! Needs the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` of the version in
//! `crates/tyr-web/Cargo.lock` (`cargo install wasm-bindgen-cli --version V`). The release
//! and the merge build also run `wasm-opt` (binaryen) of the version CI pins: without it the build
//! still succeeds, says so, and its wasm is 8 % larger than the one CI checks against the
//! size budget, which `verify --web --full` therefore refuses to check.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

mod bench;
mod events;
mod release;
mod verify;

const USAGE: &str = "usage:
  cargo xtask web [--quick|--merge|--dev]
  builds the web UI into crates/tyr-server/assets: the release build, or with
  --quick the same without LTO (seconds after a change, a larger file), with
  --merge the release build in 16 units (a third of its time, about 1 % larger:
  what `verify --web --full` measures; not for a release), or with --dev a
  debug build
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
        Some("release-check") => match release::options(&args[1..]) {
            Some(opts) => release::run(&root(), opts),
            None => Err(usage()),
        },
        Some("test-events") => match events::options(&args[1..]) {
            Some(opts) => events::run(&root(), opts),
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
    format!(
        "{USAGE}  {}  {}  {}  {}",
        verify::usage(),
        events::usage(),
        bench::usage(),
        release::usage()
    )
}

fn verify_options(args: &[String]) -> Option<verify::Options> {
    let mut opts = verify::Options {
        web: false,
        full: false,
        all: false,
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
            ("--all", _) => opts.all = true,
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
    /// The app's `merge` profile: the release build in 16 units, sooner built and about 1 %
    /// larger, which a merge is held to the budget with. Never what ships.
    Merge,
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
            WebProfile::Merge => "merge",
            WebProfile::Quick => "quick",
            WebProfile::Dev => "debug",
        }
    }

    /// `cargo xtask web`'s flag that chooses the profile.
    fn xtask_flag(self) -> Option<&'static str> {
        match self {
            WebProfile::Release => None,
            WebProfile::Merge => Some("--merge"),
            WebProfile::Quick => Some("--quick"),
            WebProfile::Dev => Some("--dev"),
        }
    }

    /// cargo's arguments that choose the profile.
    fn cargo_args(self) -> &'static [&'static str] {
        match self {
            WebProfile::Release => &["--release"],
            WebProfile::Merge => &["--profile", "merge"],
            WebProfile::Quick => &["--profile", "quick"],
            WebProfile::Dev => &[],
        }
    }

    /// What the build is called where its size is told.
    fn name(self) -> &'static str {
        match self {
            WebProfile::Release => "the release build",
            WebProfile::Merge => "the merge build (release in 16 units, not what ships)",
            WebProfile::Quick => "the quick build (without LTO, not what ships)",
            WebProfile::Dev => "a debug build",
        }
    }

    /// Optimised as a whole, so that its size and what it holds tell of the release build:
    /// `wasm-opt` runs on it, and a library that only the program needs is refused.
    fn measured(self) -> bool {
        matches!(self, WebProfile::Release | WebProfile::Merge)
    }
}

/// One of `--quick`, `--merge` and `--dev`, else the release build; `None` for anything else.
fn web_profile(args: &[String]) -> Option<WebProfile> {
    let mut profile = WebProfile::Release;
    for a in args {
        let next = match a.as_str() {
            "--quick" => WebProfile::Quick,
            "--merge" => WebProfile::Merge,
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

/// The rustc flags of the app's wasm builds: the paths of the sources a panic message
/// names cut down to the crate's own (`tachys-0.2.19/src/…`, `crates/tyr-core/src/…`).
/// Whole, they are long and the machine's own (the cargo home, the checkout): kilobytes
/// of the wasm, and a different size on CI than here. As `CARGO_ENCODED_RUSTFLAGS`.
///
/// The quick build has no flag for the checkout, whose path then stays in its messages
/// (of `tyr-core` and of generated code): cargo builds every crate again for other flags,
/// so that flag would keep one checkout's built libraries from serving another.
pub(crate) fn wasm_rustflags(root: &Path, profile: WebProfile) -> String {
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| Path::new(&h).join(".cargo"))
        });
    // Each registry's sources, then the checkouts of git dependencies, then the repository
    // (not for the quick build).
    let mut from: Vec<PathBuf> = home
        .iter()
        .flat_map(|h| {
            std::fs::read_dir(h.join("registry/src"))
                .into_iter()
                .flatten()
        })
        .flatten()
        .map(|e| e.path())
        .collect();
    from.sort();
    from.extend(home.iter().map(|h| h.join("git/checkouts")));
    if profile != WebProfile::Quick {
        from.push(root.to_path_buf());
    }
    from.iter()
        .map(|f| {
            let sep = std::path::MAIN_SEPARATOR;
            format!("--remap-path-prefix={}{sep}=", f.display())
        })
        .collect::<Vec<_>>()
        .join("\x1f")
}

/// Runs `cmd` with its standard output and error through one pipe, so that what it
/// writes to each keeps its order (cargo's `Running` lines to stderr, the tests' lines to
/// stdout), giving `each` every piece as it comes. Returns its exit status.
pub(crate) fn run_merged(
    cmd: Command,
    mut each: impl FnMut(&[u8]),
) -> std::io::Result<std::process::ExitStatus> {
    use std::io::Read;
    let (mut reader, writer) = std::io::pipe()?;
    // The command holds the pipe's write ends: dropped at the block's end, or the read
    // would never end.
    let mut child = {
        let mut cmd = cmd;
        cmd.stdout(writer.try_clone()?).stderr(writer);
        cmd.spawn()?
    };
    let mut buf = [0u8; 8192];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => each(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        }
    }
    child.wait()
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
        .args(profile.cargo_args())
        .env("CARGO_ENCODED_RUSTFLAGS", wasm_rustflags(&root, profile));
    run(&mut build)?;

    // Where cargo built it: `CARGO_TARGET_DIR` (relative to the app, where cargo ran)
    // when set.
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(|t| web.join(t))
        .unwrap_or_else(|| web.join("target"));
    // Built beside the app first, then only the files that changed are written into
    // assets/: rewriting all of them would rerun tyr-server's build script, and rebuild
    // tyr-server and tyr, in every target directory.
    let stage = target.join("web-assets");
    if stage.exists() {
        std::fs::remove_dir_all(&stage)
            .map_err(|e| format!("cannot clear {}: {e}", stage.display()))?;
    }
    std::fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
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
    let optimise = profile.measured() && wasm_opt_version().is_some();
    if profile != WebProfile::Dev && !optimise {
        // Function names for stack traces: over two thirds of the file. A panic still
        // logs its message. wasm-opt orders the functions by them first, then drops them.
        bindgen.arg("--remove-name-section");
    }
    run(bindgen.arg("--out-dir").arg(&stage).arg(&wasm))?;

    let bg = stage.join("tyr-web_bg.wasm");
    // Not for the quick build: it is for trying the app, and wasm-opt's seconds would
    // be most of its time.
    if profile.measured() {
        if optimise {
            // While the functions still have their names.
            let named = std::fs::read(&bg).map_err(|e| format!("{}: {e}", bg.display()))?;
            no_banned_library(&named)?;
            run(Command::new("wasm-opt")
                .args([
                    "-Oz",
                    // Like functions side by side: gzip finds a copy only 32 kB back.
                    "--reorder-functions-by-name",
                    "--strip-debug",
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
    copy_dir(&web.join("static"), &stage)?;
    sync_dir(&stage, &out)?;
    let wasm = std::fs::read(&bg).unwrap_or_default();
    println!(
        "built {}: {}, {} kB wasm, {} kB gzip",
        out.display(),
        profile.name(),
        wasm.len() / 1024,
        gzip_size(&wasm) / 1024
    );
    Ok(())
}

/// Libraries that only the program needs, by the start of their functions' names: the other
/// engines of `regex` (the browser has one, `tyr-regex`), the interpreter of queries, their
/// other parser and the template engine. Each is up to hundreds of kB of the wasm, and came
/// in unseen, with one call of the core from the app.
const NOT_IN_THE_APP: [&str; 5] = [
    "regex_automata::meta",
    "aho_corasick",
    "antlr4rust",
    "minijinja",
    "cel::objects",
];

/// Refuses the wasm `named`, whose functions have their names, if it holds a library of
/// [`NOT_IN_THE_APP`]. A search for the names in its bytes, no reading of the format.
fn no_banned_library(named: &[u8]) -> Result<(), String> {
    for library in NOT_IN_THE_APP {
        let mut places = named.windows(library.len());
        if let Some(at) = places.position(|w| w == library.as_bytes()) {
            let name = named[at..].iter().take(120);
            let name: String = (name.take_while(|b| b.is_ascii_graphic() || **b == b' '))
                .map(|b| char::from(*b))
                .collect();
            return Err(format!(
                "the browser app must not hold `{library}`, which only the program needs: \
                 `{name}` is in it. Something the app calls now uses it: give the app a way \
                 without it (ADR 0020, \"One regex engine\")"
            ));
        }
    }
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

/// Makes `to` hold what `from` holds: writes the files whose bytes differ or that are
/// missing (through a temporary file, so that an interrupted run leaves no half file),
/// leaves the others (and their times) alone, and removes what `from` has not. An
/// entry of another kind (a file where a directory belongs, a link) is replaced. A
/// `.gitignore` stays: it keeps the assets' folder in git.
fn sync_dir(from: &Path, to: &Path) -> Result<(), String> {
    let at = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let remove = |p: &Path| -> Result<(), String> {
        match std::fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() => std::fs::remove_dir_all(p).map_err(|e| at(p, e)),
            Ok(_) => std::fs::remove_file(p).map_err(|e| at(p, e)),
            Err(_) => Ok(()),
        }
    };
    if !std::fs::symlink_metadata(to).is_ok_and(|m| m.is_dir()) {
        remove(to)?;
    }
    std::fs::create_dir_all(to).map_err(|e| at(to, e))?;
    let mut keep = std::collections::HashSet::new();
    for entry in std::fs::read_dir(from).map_err(|e| at(from, e))? {
        let entry = entry.map_err(|e| at(from, e))?;
        let target = to.join(entry.file_name());
        keep.insert(entry.file_name());
        let path = entry.path();
        if entry.file_type().map_err(|e| at(&path, e))?.is_dir() {
            sync_dir(&path, &target)?;
            continue;
        }
        let bytes = std::fs::read(&path).map_err(|e| at(&path, e))?;
        let file = std::fs::symlink_metadata(&target).is_ok_and(|m| m.is_file());
        if file && std::fs::read(&target).is_ok_and(|old| old == bytes) {
            continue;
        }
        remove(&target)?;
        let mut name = entry.file_name();
        name.push(".tmp");
        let tmp = to.join(name);
        std::fs::write(&tmp, &bytes).map_err(|e| at(&tmp, e))?;
        std::fs::rename(&tmp, &target).map_err(|e| at(&target, e))?;
    }
    for entry in std::fs::read_dir(to).map_err(|e| at(to, e))? {
        let entry = entry.map_err(|e| at(to, e))?;
        let name = entry.file_name();
        if !keep.contains(&name) && name != ".gitignore" {
            remove(&entry.path())?;
        }
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    /// <tyr-item id="33a0e87a-7d5e-4d71-ac13-31fd0111b094" type="unittest">
    /// The release build of the browser app is refused, naming the function, when it holds a
    /// library that only the program needs; the engine it has and a file's path in a message
    /// are none.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_app_holds_no_second_engine() {
        // As in a name section: a function's number, its name's length, its name.
        let wasm = |names: &[&str]| {
            let mut out = b"\0asm\x01\0\0\0regex-automata-0.4.19/src/meta/regex.rs".to_vec();
            for (i, name) in names.iter().enumerate() {
                out.extend([i as u8, name.len() as u8]);
                out.extend(name.bytes());
            }
            out.push(0);
            out
        };
        let fine = [
            "regex_automata::nfa::thompson::pikevm::PikeVM::search::h01",
            "cel::parser::Parser::parse::h02",
        ];
        assert_eq!(no_banned_library(&wasm(&fine)), Ok(()));
        for library in NOT_IN_THE_APP {
            let name = format!("{library}::Some<T>::search::h03");
            let said = no_banned_library(&wasm(&[fine[0], &name, fine[1]])).unwrap_err();
            assert!(said.contains(&format!("`{library}`")), "{said}");
            assert!(said.contains(&format!("`{name}`")), "{said}");
        }

        // A name that no crate has any more would refuse nothing.
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let out = Command::new(cargo)
            .args(["metadata", "--format-version", "1", "--locked"])
            .current_dir(root())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let metadata = String::from_utf8(out.stdout).unwrap();
        for library in NOT_IN_THE_APP {
            let (krate, module) = library.split_once("::").unwrap_or((library, "lib"));
            let mut manifests = (metadata.split("\"manifest_path\":\"").skip(1))
                .filter_map(|m| m.split('"').next())
                .map(|m| PathBuf::from(m.replace("\\\\", "\\")));
            let has = manifests.any(|m| {
                let dir = m.parent().unwrap();
                let name = dir.file_name().unwrap().to_string_lossy().replace('-', "_");
                let src = dir.join("src");
                name.strip_prefix(krate).is_some_and(|v| v.starts_with('_'))
                    && (src.join(format!("{module}.rs")).is_file()
                        || src.join(module).join("mod.rs").is_file())
            });
            assert!(
                has,
                "no crate in Cargo.lock has `{library}`: name what replaced it"
            );
        }
    }

    /// <tyr-item id="abf467ea-2d0b-4d4f-8dfd-1b1976b970b0" type="unittest">
    /// tyr-server's build script watches the assets' folder and never the whole crate, so
    /// that a change to a test there builds no library again; git keeps the folder, whose
    /// `.gitignore` is not embedded.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_servers_build_script_watches_the_assets_alone() {
        let script = include_str!("../../crates/tyr-server/build.rs");
        let watched: Vec<&str> = (script.split("cargo:rerun-if-changed=").skip(1))
            .map(|s| s.split('"').next().unwrap())
            .collect();
        // The last is the favicon's path.
        assert_eq!(watched, ["src/gz.rs", "assets", "{}"]);
        assert!(script.contains("e.file_name() == \".gitignore\""));
        // Compiling this needs the file, which git keeps for the folder's sake.
        let kept = include_str!("../../crates/tyr-server/assets/.gitignore");
        assert!(kept.ends_with("\n*\n!.gitignore\n"), "{kept}");
        let root = include_str!("../../.gitignore");
        assert!(
            root.lines()
                .any(|l| l == "!crates/tyr-server/assets/.gitignore")
        );
    }

    /// <tyr-item id="e5c920a7-067b-43ae-ba5e-7b321eaacc6b" type="unittest">
    /// `xtask web` writes only the assets that changed, so that tyr-server is not rebuilt
    /// for the same bytes, and removes those the app no longer has, but not the
    /// `.gitignore` that keeps their folder in git.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sync_dir_writes_only_what_changed() {
        let base = std::env::temp_dir().join(format!("xtask-sync-{}", std::process::id()));
        let (stage, out) = (base.join("stage"), base.join("out"));
        let _ = std::fs::remove_dir_all(&base);
        let write = |p: PathBuf, bytes: &str| {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, bytes).unwrap();
        };
        write(stage.join("a"), "same");
        write(stage.join("d/b"), "new");
        write(out.join("a"), "same");
        write(out.join("d/b"), "old");
        write(out.join("stale"), "x");
        write(out.join(".gitignore"), "*");
        write(out.join("old/x"), "x");
        // A directory where the stage has a file, a file where it has a directory.
        write(stage.join("f"), "file");
        write(stage.join("e/c"), "c");
        write(out.join("f/y"), "y");
        write(out.join("e"), "file");
        let then = SystemTime::now() - Duration::from_secs(3600);
        std::fs::File::options()
            .write(true)
            .open(out.join("a"))
            .unwrap()
            .set_modified(then)
            .unwrap();
        // As the file system keeps it (some round to seconds).
        let then = std::fs::metadata(out.join("a"))
            .unwrap()
            .modified()
            .unwrap();

        sync_dir(&stage, &out).unwrap();

        let mut names: Vec<_> = std::fs::read_dir(&out)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, [".gitignore", "a", "d", "e", "f"]);
        assert_eq!(std::fs::read_to_string(out.join("f")).unwrap(), "file");
        assert_eq!(std::fs::read_to_string(out.join("e/c")).unwrap(), "c");
        let modified = std::fs::metadata(out.join("a"))
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(modified, then);
        assert_eq!(std::fs::read_to_string(out.join("d/b")).unwrap(), "new");
        assert_eq!(std::fs::read_dir(out.join("d")).unwrap().count(), 1);
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// <tyr-item id="de58f0e0-d9d3-4a03-9cb5-b8708aba9bbb" type="unittest">
    /// What ships is the release build of the browser app: every workflow builds it, and the
    /// merge build, which differs from it in the number of units alone, is chosen only by its
    /// flag and never built into the release build's place.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_ships_is_the_release_build() {
        let profile = |args: &[&str]| {
            let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
            web_profile(&args).map(|p| (p.dir(), p.cargo_args()))
        };
        assert_eq!(profile(&[]), Some(("release", &["--release"][..])));
        assert_eq!(
            profile(&["--merge"]),
            Some(("merge", &["--profile", "merge"][..]))
        );
        assert_eq!(profile(&["--merge", "--quick"]), None);

        let mut builds = Vec::new();
        for file in std::fs::read_dir(root().join(".github/workflows")).unwrap() {
            let file = file.unwrap();
            let text = std::fs::read_to_string(file.path()).unwrap();
            // Comments may name the other builds.
            for line in text.lines().filter(|l| !l.trim().starts_with('#')) {
                assert!(!line.contains("--profile"), "{line}");
                if line.contains("xtask web") {
                    assert_eq!(line.trim(), "run: cargo xtask web");
                    builds.push(file.file_name().into_string().unwrap());
                }
            }
        }
        builds.sort();
        assert_eq!(builds, ["build.yml", "ci.yml"]);

        let app = include_str!("../../crates/tyr-web/Cargo.toml");
        let settings = |name: &str| -> Vec<&str> {
            let table = format!("\n[profile.{name}]\n");
            let from = &app[app.find(&table).unwrap() + table.len()..];
            let lines = from.lines().take_while(|l| !l.starts_with('['));
            lines
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .collect()
        };
        let release = [
            "opt-level = \"z\"",
            "lto = true",
            "codegen-units = 1",
            "panic = \"abort\"",
        ];
        assert_eq!(settings("release"), release);
        let merge = ["inherits = \"release\"", "codegen-units = 16"];
        assert_eq!(settings("merge"), merge);
    }

    /// <tyr-item id="6253ba91-cb8c-4669-8b16-42d01e01dbe9" type="unittest">
    /// The flags of the browser app's quick build are the same in every checkout, so that
    /// libraries built in one serve another; the release build's hide the checkout's path.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn quick_flags_do_not_name_the_checkout() {
        let (one, two) = (Path::new("checkout-one"), Path::new("checkout-two"));
        let quick = wasm_rustflags(one, WebProfile::Quick);
        assert_eq!(quick, wasm_rustflags(two, WebProfile::Quick));
        // The release build's: the same, and the checkout's path after them.
        let hidden = format!(
            "{quick}\x1f--remap-path-prefix=checkout-one{}=",
            std::path::MAIN_SEPARATOR
        );
        assert_eq!(wasm_rustflags(one, WebProfile::Release), hidden);
    }
}
