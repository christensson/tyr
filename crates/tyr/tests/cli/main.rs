#[path = "../common/mod.rs"]
mod common;

use common::*;
use serde_json::{Value, json};

mod check;
mod create;
mod doc;
mod docs;
mod events;
mod externals;
mod fields;
mod help;
mod history;
mod info;
mod link;
mod list;
mod merges;
mod model;
mod pins;
mod project;
mod refs;
mod report;
mod review;
mod selftest;
mod set;
mod show;
mod taken;
mod tui;
mod writes;

/// Run git in `dir` without the user's or system's configuration or git's environment
/// (`GIT_DIR`, …); false when it fails or git is missing.
fn git(dir: &std::path::Path, args: &[&str]) -> bool {
    tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .is_ok_and(|o| o.status.success())
}

/// A project with a multiple enum field `market`, a single field `asil`, and links that
/// record what they reviewed.
fn market_project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    files: [markdown]\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n      - {name: market, type: {type: enum, values: [eu, uk, us]}, multiple: true}\n      - {name: asil, type: {type: enum, values: [A, D]}}\n  - name: test\n    files: [markdown]\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: verifies, from: test, to: req, review: true}\n",
    )
    .unwrap();
    for (key, more) in [
        ("R-1", vec!["-f", "market=uk, eu"]),
        ("R-2", vec!["-f", "asil=D"]),
    ] {
        let mut args = vec![
            "create", "req", "reqs.md", "--title", key, "--text", "Text.", "-f",
        ];
        let k = format!("key={key}");
        args.push(&k);
        args.extend(more);
        let r = tyr(d.path(), &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    d
}

/// Write `text` to the project-relative file `rel` of `dir`, creating its directory.
fn write_file(dir: &std::path::Path, rel: &str, text: &str) {
    let p = path(dir, rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}
