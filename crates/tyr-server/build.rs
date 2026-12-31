//! Embeds the browser app from `assets/` (written by `cargo xtask web`) as a table of
//! files, with a build id. Without the assets a placeholder page says how to build them;
//! with `TYR_REQUIRE_WEB=1` (release builds) their absence fails the build instead
//! (watched only while the placeholder is built).
//! `TYR_NO_WEB=1` builds the placeholder even when the assets exist, as CI builds it (no
//! app; `cargo xtask verify --full` lints that build); asking for both is refused.
//! tyr's icon is embedded either way. Text and wasm are embedded gzipped only
//! (`src/gz.rs`): the server sends them so, or inflates them once for a client that does
//! not take gzip.

use std::fmt::Write;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
#[path = "src/gz.rs"]
mod gz;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
    println!("cargo:rerun-if-env-changed=TYR_NO_WEB");
    println!("cargo:rerun-if-changed=src/gz.rs");
    let set = |name: &str| std::env::var(name).is_ok_and(|v| v == "1");
    let (require, without) = (set("TYR_REQUIRE_WEB"), set("TYR_NO_WEB"));
    // With `TYR_NO_WEB`, the placeholder, as without the assets; assets/ is then not
    // watched.
    let app = !without && dir.join("index.html").is_file();
    // assets/ is in git, with a `.gitignore` alone until `cargo xtask web` fills it: a path
    // that does not exist would rerun this script, and rebuild tyr-server and tyr, on every
    // build, and watching the crate's directory instead on every edit in src/.
    if !without {
        println!("cargo:rerun-if-changed=assets");
    }
    // `TYR_REQUIRE_WEB` changes nothing when the app is embedded: watched only when it is
    // not, else each switch (verify builds tyr with it, tests without) reruns this script
    // and rebuilds tyr-server and tyr.
    if !app {
        println!("cargo:rerun-if-env-changed=TYR_REQUIRE_WEB");
    }
    if require && without {
        panic!("TYR_REQUIRE_WEB=1 and TYR_NO_WEB=1 contradict each other: unset one");
    }
    let mut files = Vec::new();
    if app {
        collect(&dir, &dir, &mut files);
    } else if require {
        panic!("crates/tyr-server/assets has no web UI: run `cargo xtask web` first");
    }
    files.sort();
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // A build id from the contents (FNV-1a), so a page of another build can tell.
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut table = String::from(
        "/// The app's files: path, bytes, and whether the bytes are gzipped.\n\
         pub static ASSETS: &[(&str, &[u8], bool)] = &[\n",
    );
    for (n, (rel, path)) in files.iter().enumerate() {
        let bytes = std::fs::read(path).unwrap_or_default();
        for b in &bytes {
            hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3);
        }
        let mut embedded = path.clone();
        let mut gzipped = false;
        if gz::compressible(rel) {
            let packed = gz::gzip(&bytes);
            if packed.len() < bytes.len() {
                embedded = out_dir.join(format!("asset{n}.gz"));
                std::fs::write(&embedded, packed).unwrap();
                gzipped = true;
            }
        }
        writeln!(
            table,
            "    ({rel:?}, include_bytes!({:?}), {gzipped}),",
            embedded.display().to_string()
        )
        .unwrap();
    }
    table.push_str("];\n");
    // One element per file, written out: a repeat `[x; 0]` without the app fails
    // clippy's `zero_repeat_side_effects`.
    writeln!(
        table,
        "/// A gzipped file inflated, once, for a client that does not take gzip.\n\
         pub static INFLATED: [std::sync::OnceLock<Vec<u8>>; {}] = [{}];",
        files.len(),
        "std::sync::OnceLock::new(), ".repeat(files.len())
    )
    .unwrap();
    writeln!(table, "pub const BUILD: &str = \"{hash:016x}\";").unwrap();
    // tyr's icon, served also without the browser app (the placeholder page shows it): the
    // source's in a checkout of the repository (never a stale copy), else the app's copy in
    // a packaged crate. A path that does not exist would rerun this script on every build.
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tyr-web/static/favicon.svg");
    if source.is_file() {
        println!("cargo:rerun-if-changed={}", source.display());
    }
    let favicon = [source, dir.join("favicon.svg")]
        .into_iter()
        .find(|p| p.is_file());
    match favicon {
        Some(p) => writeln!(
            table,
            "pub static FAVICON: &[u8] = include_bytes!({:?});",
            p.display().to_string()
        ),
        None => writeln!(table, "pub static FAVICON: &[u8] = b\"\";"),
    }
    .unwrap();
    let out = out_dir.join("assets.rs");
    std::fs::write(out, table).unwrap();
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(root, &p, out);
        } else if e.file_name() == ".gitignore" {
            // Keeps assets/ in git; no file of the app.
        } else {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            out.push((format!("/{rel}"), p));
        }
    }
}
