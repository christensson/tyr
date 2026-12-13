//! The cases `tyr self-test` builds at run time, since they cannot be committed: paths
//! the scan cannot read, symbolic links, and a tree of a thousand files. Each is an item
//! `run-time/NAME` of `validation/cases.md`; a case a system cannot build (symbolic links
//! on Windows, permissions that deny nothing to root) is not run there, and says why.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::Env;

/// The start of the error of a case that cannot be built here, before the reason.
pub(super) const NOT_RUN: &str = "not run: ";

/// A case built at run time: how it is made, and what its reports must say.
pub(super) struct Built {
    pub name: &'static str,
    /// Makes the case in a directory: the project's root.
    build: fn(&Path) -> Result<PathBuf, String>,
    /// What is wrong with the reports (`check`, `coverage`, `info`) and exit statuses.
    check: fn(&Value, &[i32]) -> Vec<String>,
}

/// Every case built at run time.
pub(super) fn all() -> Vec<Built> {
    vec![
        Built {
            name: "scale",
            build: scale,
            check: scale_reports,
        },
        Built {
            name: "symbolic-links",
            build: links,
            check: links_reports,
        },
        Built {
            name: "unreadable",
            build: unreadable,
            check: unreadable_reports,
        },
    ]
}

impl Built {
    /// Build the case in `dir` and run it: what is wrong, and the reports as given; or
    /// why it was not run ([`NOT_RUN`]).
    pub(super) fn run(&self, env: &Env, dir: &Path) -> Result<(Vec<String>, Value), String> {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let root = (self.build)(dir)?;
        let (got, codes) = super::reports(env, &root, &[], super::Review::No, false)
            .map_err(|e| format!("{e:#}"))?;
        let wrong = (self.check)(&got, &codes);
        Ok((wrong, json!({"reports": got, "codes": codes})))
    }
}

const MODEL: &str = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n";

/// A file holding one item of the id ending in `n`.
fn item(n: usize) -> String {
    format!("<tyr-item id=\"aaaaaaaa-0000-4000-8000-{n:012}\" type=\"req\">\nText.\n</tyr-item>\n")
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// What differs from the counts, diagnostics and exit statuses wanted: `items` of check
/// and info, the check's diagnostics as `file:line:col severity code`, the statuses of
/// check, coverage and info.
fn wanted(
    got: &Value,
    codes: &[i32],
    items: u64,
    diagnostics: &[&str],
    want: [i32; 3],
) -> Vec<String> {
    let mut wrong = Vec::new();
    for report in ["check", "info"] {
        if got[report]["items"].as_u64() != Some(items) {
            wrong.push(format!(
                "{report}: {} items, expected {items}",
                got[report]["items"]
            ));
        }
    }
    let given: Vec<String> = (got["check"]["diagnostics"].as_array().into_iter().flatten())
        .map(|d| {
            format!(
                "{}:{}:{} {} {}",
                d["file"].as_str().unwrap_or(""),
                d["line"],
                d["col"],
                d["severity"].as_str().unwrap_or(""),
                d["code"].as_str().unwrap_or("")
            )
        })
        .collect();
    if given != diagnostics {
        wrong.push(format!(
            "check: diagnostics {given:?}, expected {diagnostics:?}"
        ));
    }
    for ((name, have), want) in ["check", "coverage", "info"].iter().zip(codes).zip(want) {
        if *have != want {
            wrong.push(format!("{name}: exit status {have}, expected {want}"));
        }
    }
    wrong
}

/// A thousand files in a tree forty directories deep, one item each, every hundredth
/// with its extension in upper case (`.MD`).
fn scale(dir: &Path) -> Result<PathBuf, String> {
    write(&dir.join("tyr-model.yaml"), MODEL)?;
    // Each level `d`: forty of them stay well within Windows' 260 characters.
    let mut path = dir.to_path_buf();
    for n in 0..1000 {
        if n % 25 == 0 {
            path.push("d");
        }
        let ext = if n % 100 == 50 { "MD" } else { "md" };
        write(&path.join(format!("f{n}.{ext}")), &item(n))?;
    }
    Ok(dir.to_path_buf())
}

fn scale_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 1000, &[], [0, 0, 0])
}

/// Three files with an item each, and a symbolic link to a file and one to a directory
/// outside the project, each holding an item: neither followed.
fn links(dir: &Path) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        let project = dir.join("project");
        write(&project.join("tyr-model.yaml"), MODEL)?;
        write(&project.join("a.md"), &item(1))?;
        write(&project.join("b.md"), &item(2))?;
        write(&project.join("src/c.md"), &item(3))?;
        write(&dir.join("outside/d.md"), &item(4))?;
        write(&dir.join("outside.md"), &item(5))?;
        let link = |from: &Path, to: &Path| {
            std::os::unix::fs::symlink(from, to)
                .map_err(|e| format!("cannot link {}: {e}", to.display()))
        };
        link(&dir.join("outside.md"), &project.join("link.md"))?;
        link(&dir.join("outside"), &project.join("linked"))?;
        Ok(project)
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Err(format!(
            "{NOT_RUN}symbolic links need a privilege on this system"
        ))
    }
}

fn links_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    wanted(got, codes, 3, &[], [0, 0, 0])
}

/// Three files with an item each, one of them unreadable, and a directory the walk
/// cannot enter: each an `unreadable` error at its path's first line.
fn unreadable(dir: &Path) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        write(&dir.join("tyr-model.yaml"), MODEL)?;
        write(&dir.join("a.md"), &item(1))?;
        write(&dir.join("b.md"), &item(2))?;
        write(&dir.join("src/c.md"), &item(3))?;
        let mode = |p: &str, m: u32| {
            std::fs::set_permissions(dir.join(p), std::fs::Permissions::from_mode(m))
                .map_err(|e| format!("cannot change the permissions of {p}: {e}"))
        };
        mode("b.md", 0o000)?;
        mode("src", 0o000)?;
        if std::fs::read(dir.join("b.md")).is_ok() {
            return Err(format!(
                concat!(
                    "{}permissions deny nothing to this user (root?): run the self-test ",
                    "as an ordinary user, as the release's results were made"
                ),
                NOT_RUN
            ));
        }
        Ok(dir.to_path_buf())
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Err(format!(
            "{NOT_RUN}files are not made unreadable by their mode on this system"
        ))
    }
}

/// Paths the scan cannot read are errors, so the check fails; coverage and info report
/// as usual.
fn unreadable_reports(got: &Value, codes: &[i32]) -> Vec<String> {
    let mut wrong = wanted(
        got,
        codes,
        1,
        &["b.md:1:1 error unreadable", "src:1:1 error unreadable"],
        [1, 0, 0],
    );
    if got["check"]["ok"] != json!(false) {
        wrong.push("check: ok is not false".into());
    }
    wrong
}

/// Make what a case made unreadable readable again, so that it can be removed.
pub(super) fn restore(dir: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = dir.symlink_metadata() else {
            return;
        };
        if !meta.is_dir() {
            if meta.is_file() && meta.permissions().mode() & 0o600 != 0o600 {
                let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o644));
            }
            return;
        }
        if meta.permissions().mode() & 0o700 != 0o700 {
            let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
        }
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            restore(&e.path());
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}
