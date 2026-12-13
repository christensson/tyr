//! Embeds the validation cases (`validation/cases`, `validation/control`) and their index
//! (`validation/index.json`) for `tyr self-test`, and names the target it is built for.
//!
//! Writes `$OUT_DIR/self_test_files.rs`: a sorted table of every file's path below
//! `validation/` (with `/`) and its bytes, as `include_bytes!` of the file itself, so that
//! a case changed is rebuilt like a source file and no second copy of the cases is kept.

use std::path::{Path, PathBuf};

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let validation = manifest.join("../../validation");
    // A case added or removed changes the table; a file changed is tracked by include_bytes!.
    println!("cargo:rerun-if-changed={}", validation.display());
    println!("cargo:rerun-if-changed=build.rs");
    println!(
        "cargo:rustc-env=TYR_TARGET={}",
        std::env::var("TARGET").unwrap()
    );
    let mut files = Vec::new();
    for part in ["cases", "control"] {
        walk(&validation, &validation.join(part), &mut files);
    }
    files.sort();
    for part in ["cases/", "control/"] {
        if !files.iter().any(|(rel, _)| rel.starts_with(part)) {
            panic!(
                "no validation {part} in {}: tyr is built from its repository",
                validation.display()
            );
        }
    }
    let mut out = String::from("/// The files of the cases, by their path below `validation/`.\n");
    out += "pub(crate) static FILES: &[(&str, &[u8])] = &[\n";
    for (rel, path) in &files {
        out += &format!(
            "    ({rel:?}, include_bytes!({:?})),\n",
            path.display().to_string()
        );
    }
    out += "];\n";
    let index = validation.join("index.json");
    out += &format!(
        "/// `validation/index.json`.\npub(crate) static INDEX: &str = include_str!({:?});\n",
        index.display().to_string()
    );
    let dest = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("self_test_files.rs");
    // Written only when it changed, so that an unchanged table does not rebuild tyr.
    if std::fs::read_to_string(&dest).ok().as_deref() != Some(out.as_str()) {
        std::fs::write(&dest, out).unwrap();
    }
}

/// Every file below `dir`, as its path below `root` with `/`, and its path.
fn walk(root: &Path, dir: &Path, files: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries {
        let path = e.unwrap().path();
        if path.is_dir() {
            walk(root, &path, files);
        } else {
            // Left by an interrupted bless, or by a file manager: not part of a case.
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if name.ends_with(".new") || name == ".DS_Store" {
                continue;
            }
            let rel = path.strip_prefix(root).unwrap();
            let rel: Vec<String> = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            files.push((rel.join("/"), path));
        }
    }
}
