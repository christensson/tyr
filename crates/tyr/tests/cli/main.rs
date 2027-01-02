//! The tests of the command line, one binary with a module per command or theme, and the
//! helpers they share.

#[path = "../common/mod.rs"]
mod common;

use common::*;
use serde_json::{Value, json};

mod advice;
mod answers;
mod as_of_head;
mod at_version;
mod beside;
mod broken_links;
mod check;
mod create;
mod diff_parts;
mod diff_query;
mod doc;
mod docs;
mod document_fields;
mod events;
mod externals;
mod fields;
mod gone_tests;
mod help;
mod hidden;
mod history;
mod impact;
mod info;
mod instead_of;
mod known_gaps;
mod like;
mod link;
mod list;
mod many;
mod merge_advice;
mod merges;
mod model;
mod moves;
mod names_then;
mod not_kept;
mod outdated;
mod pins;
mod project;
mod projects_then;
mod refs;
mod report;
mod report_out;
mod review;
mod selections;
mod selftest;
mod set;
mod shells;
mod show;
mod source_code;
mod table_columns;
mod taken;
mod titles;
mod tui;
mod unlink;
mod unlisted;
mod versions;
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

/// The `file://` address of the folder `dir` (a [`common::real_path`]), as git takes it on every
/// system: `file:///C:/…` for a Windows path.
fn file_url(dir: &std::path::Path) -> String {
    let path = dir.to_str().unwrap();
    if cfg!(windows) {
        format!("file:///{}", path.replace('\\', "/"))
    } else {
        format!("file://{path}")
    }
}

/// What git prints for `args` in `dir`, trimmed.
fn git_out(dir: &std::path::Path, args: &[&str]) -> String {
    let out = tyr_core::vcs::command_outside_repository("git")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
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

/// The id of item `n` of the project whose ids start with `c`, in [`used_by_two`].
fn used_id(c: char, n: usize) -> String {
    let lead = c.to_string().repeat(8);
    format!("{lead}-0000-4000-8000-{n:012}")
}

/// A product, `pump`, that lists the projects of two customers, `cust-a` and `cust-b`,
/// which list it, each committed in a repository of its own; `None` without git.
///
/// PRD-2 `needs` PRD-1 and T-1 `verifies` it, in the product. A-1 `allocates` PRD-1 (a link
/// down), A-2 `satisfies` PRD-2, A-3 PRD-3, both refining A-1. B-1 `satisfies` PRD-1.
fn used_by_two() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let field = "fields: [{name: key, type: string, unique: true}]";
    let files = "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\n";
    let item = |c: char, n: usize, ty: &str, key: &str, links: &[(&str, char, usize)]| {
        let links: String = (links.iter())
            .map(|(link, to, k)| {
                let project = if *to == 'f' && c != 'f' {
                    " project=\"demo/pump\""
                } else {
                    ""
                };
                let id = used_id(*to, *k);
                format!("<tyr-link type=\"{link}\" target=\"{id}\"{project}/>\n")
            })
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n\n## Text of {key}\n{links}</tyr-item>\n\n",
            used_id(c, n)
        )
    };
    let write = |rel: &str, text: &str| write_file(d.path(), rel, text);
    write(
        "pump/tyr-model.yaml",
        &format!(
            "id: demo/pump\nexternals:\n  - {{id: demo/cust-a, path: ../cust-a}}\n  - {{id: demo/cust-b, path: ../cust-b}}\n{files}items:\n  - {{name: prd, {field}}}\n  - {{name: test, {field}}}\nlinks:\n  - {{name: verifies, from: test, to: prd, direction: up}}\n  - {{name: needs, from: prd, to: prd, direction: up}}\n"
        ),
    );
    write(
        "pump/reqs/prd.md",
        &[
            item('f', 1, "prd", "PRD-1", &[]),
            item('f', 2, "prd", "PRD-2", &[("needs", 'f', 1)]),
            item('f', 3, "prd", "PRD-3", &[]),
        ]
        .concat(),
    );
    write(
        "pump/tests/t.md",
        &item('f', 4, "test", "T-1", &[("verifies", 'f', 1)]),
    );
    for c in ["cust-a", "cust-b"] {
        write(
            &format!("{c}/tyr-model.yaml"),
            &format!(
                "id: demo/{c}\nexternals:\n  - {{id: demo/pump, path: ../pump}}\n{files}items:\n  - {{name: need, {field}}}\n  - {{name: sw, {field}}}\nlinks:\n  - {{name: allocates, from: need, to: 'demo/pump:prd', direction: down}}\n  - {{name: satisfies, from: sw, to: 'demo/pump:prd', direction: up}}\n  - {{name: refines, from: sw, to: need, direction: up}}\n"
            ),
        );
    }
    write(
        "cust-a/a.md",
        &[
            item('a', 1, "need", "A-1", &[("allocates", 'f', 1)]),
            item(
                'a',
                2,
                "sw",
                "A-2",
                &[("satisfies", 'f', 2), ("refines", 'a', 1)],
            ),
            item(
                'a',
                3,
                "sw",
                "A-3",
                &[("satisfies", 'f', 3), ("refines", 'a', 1)],
            ),
        ]
        .concat(),
    );
    write(
        "cust-b/b.md",
        &item('b', 1, "sw", "B-1", &[("satisfies", 'f', 1)]),
    );
    for p in ["pump", "cust-a", "cust-b"] {
        let p = d.path().join(p);
        if !(git(&p, &["init", "-q"])
            && git(&p, &["add", "-A"])
            && git(&p, &["commit", "-qm", "First"]))
        {
            eprintln!("git is not installed: skipped");
            return None;
        }
    }
    Some(d)
}

/// Replace `old` with `new` in the file `rel` of `dir`.
fn change(dir: &std::path::Path, rel: &str, old: &str, new: &str) {
    let text = read(dir, rel);
    assert!(text.contains(old), "{rel} lacks {old}: {text}");
    write_file(dir, rel, &text.replacen(old, new, 1));
}

/// A `git` before the real one on the path that notes each call.
#[cfg(unix)]
struct CountedGit {
    bin: tempfile::TempDir,
    path: String,
}

#[cfg(unix)]
impl CountedGit {
    fn new() -> CountedGit {
        use std::os::unix::fs::PermissionsExt;
        let bin = tempfile::tempdir().unwrap();
        let path = std::env::var("PATH").unwrap_or_default();
        let real = (std::env::split_paths(&path).map(|d| d.join("git")))
            .find(|g| g.is_file())
            .expect("a git on the path");
        let script = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nexec '{}' \"$@\"\n",
            bin.path().join("calls").display(),
            real.display()
        );
        let shim = bin.path().join("git");
        std::fs::write(&shim, script).unwrap();
        std::fs::set_permissions(&shim, std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:{path}", bin.path().display());
        CountedGit { bin, path }
    }

    /// What `tyr args` in `dir` gives, and how often it called git.
    fn run(&self, dir: &std::path::Path, args: &[&str]) -> (Run, usize) {
        let log = self.bin.path().join("calls");
        let _ = std::fs::remove_file(&log);
        let r = tyr_env(dir, args, &[("PATH", &self.path)]);
        let calls = std::fs::read_to_string(&log).unwrap_or_default();
        (r, calls.lines().count())
    }
}
