//! Which steps of a `verify` the files changed since main can touch.
//!
//! Only steps that compile are ever left out, and the tests in the build without the
//! optional front ends, which the default build runs too: a compiler reads the sources of
//! its crates and what they include, nothing else (the test `every_input_of_a_step_runs_it`
//! holds the rules to that). The format check, every lane's tests, the repository's own
//! `check` and coverage always run: the tests of each crate read documents, examples,
//! models and sources all over the repository.
//!
//! A file that no rule knows, a file removed, work on `main` itself, no `main` to compare
//! with and no change at all mean every step.

use std::path::Path;
use std::process::Command;

/// The steps that may be left out, in groups that read the same files.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs {
    /// clippy with the default features.
    pub lint: bool,
    /// clippy and tests without them.
    pub slim: bool,
    /// The browser app's clippy, its wasm build and tyr built with it.
    pub web: bool,
}

pub const ALL: Needs = Needs {
    lint: true,
    slim: true,
    web: true,
};

/// The steps that the change of `file` (below the root, with `/`) can touch.
pub fn needs(file: &str) -> Needs {
    let below = |dirs: &[&str]| dirs.iter().any(|d| file.starts_with(d));
    // Documents, which no crate includes: not the examples and the validation cases (the
    // cases are built into tyr) nor the guide it serves (`skills/`).
    let document = file.ends_with(".md")
        && (!file.contains('/') || below(&["docs/", "reqs/", ".claude/skills/"]) || notes(file));
    if document {
        return Needs {
            lint: false,
            slim: false,
            web: false,
        };
    }
    // The browser app: no other crate is built from its sources.
    if below(&["crates/tyr-web/src/", "crates/tyr-web/static/"])
        || file == "crates/tyr-web/DESIGN.md"
    {
        return Needs {
            lint: false,
            slim: false,
            web: true,
        };
    }
    // The program and its tests: the browser app is not built from them.
    // The browser tests, and what they share with the others, need the app built in.
    // So do the forms' commands, which the browser app's tests read too.
    let browser = below(&["crates/tyr/tests/browser/", "crates/tyr/tests/common/"])
        || file == "crates/tyr/tests/cli/form_commands.json";
    if below(&["crates/tyr/src/", "crates/tyr/tests/"]) && !browser {
        return Needs {
            lint: true,
            slim: true,
            web: false,
        };
    }
    ALL
}

/// Whether `file` is the notes for agents of a crate (`crates/NAME/AGENTS.md` or
/// `xtask/AGENTS.md`, and the `CLAUDE.md` that names them).
fn notes(file: &str) -> bool {
    let parts: Vec<&str> = file.split('/').collect();
    matches!(
        parts[..],
        ["crates", _, "AGENTS.md" | "CLAUDE.md"] | ["xtask", "AGENTS.md" | "CLAUDE.md"]
    )
}

/// The steps a run needs, and a sentence that says from what.
pub fn since_main(root: &Path) -> (Needs, String) {
    match changes(root) {
        Err(why) => (ALL, format!("every step: {why}")),
        Ok((_, changes)) if changes.is_empty() => {
            (ALL, "every step: nothing changed since main".into())
        }
        Ok((base, changes)) => {
            let (needs, why) = of(&changes);
            let count = match changes.len() {
                1 => "1 file".to_string(),
                n => format!("{n} files"),
            };
            (needs, format!("{count} changed since main ({base}); {why}"))
        }
    }
}

/// The steps that `changes` (each file, and whether it is gone) can touch together, and
/// why all of them if so.
fn of(changes: &[(String, bool)]) -> (Needs, String) {
    let mut all = Needs {
        lint: false,
        slim: false,
        web: false,
    };
    for (file, gone) in changes {
        // An `include_str!` or a `mod` of it may be left.
        let n = if *gone { ALL } else { needs(file) };
        if n == ALL {
            let gone = if *gone { " (removed)" } else { "" };
            return (ALL, format!("every step, for {file}{gone}"));
        }
        all.lint |= n.lint;
        all.slim |= n.slim;
        all.web |= n.web;
    }
    if all == ALL {
        return (ALL, "together they touch every step".into());
    }
    (all, "steps they cannot touch are left out".into())
}

/// The commit of main this work started from (short), and the files that differ from it in
/// the work tree, committed or not, each with whether it is gone.
type Changes = (String, Vec<(String, bool)>);

fn changes(root: &Path) -> Result<Changes, String> {
    // Commits made on main itself are in no comparison with it.
    if git(root, &["symbolic-ref", "--short", "HEAD"]).is_ok_and(|b| b.trim() == "main") {
        return Err("main itself is checked out".into());
    }
    let base = git(root, &["merge-base", "main", "HEAD"])
        .map_err(|_| "no branch `main` to compare with".to_string())?;
    let base = base.trim().to_string();
    // `S`: skip-worktree, a small letter: assume-unchanged. git shows no change of theirs.
    let marked = git(root, &["ls-files", "-v", "-z"])?;
    let hidden = |f: &&str| f.starts_with(|c: char| c == 'S' || c.is_ascii_lowercase());
    if let Some(f) = marked.split('\0').find(hidden) {
        return Err(format!("git was told not to look at {}", &f[2..]));
    }
    // A renamed file is one gone and one new.
    let args = ["diff", "--name-status", "--no-renames", "-z", &base, "--"];
    let diff = git(root, &args)?;
    let mut out = Vec::new();
    let mut fields = diff.split('\0').filter(|f| !f.is_empty());
    while let (Some(status), Some(file)) = (fields.next(), fields.next()) {
        out.push((file.to_string(), !matches!(status, "A" | "M")));
    }
    // Not those that only the user's own ignore rules hide: they may be sources.
    let ours = "--exclude-per-directory=.gitignore";
    let new = git(root, &["ls-files", "--others", ours, "-z"])?;
    let new = new.split('\0').filter(|f| !f.is_empty());
    out.extend(new.map(|f| (f.to_string(), false)));
    Ok((base.chars().take(8).collect(), out))
}

pub(super) fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("git {}: {why}", args.join(" ")));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    const NONE: Needs = Needs {
        lint: false,
        slim: false,
        web: false,
    };
    const PROGRAM: Needs = Needs {
        lint: true,
        slim: true,
        web: false,
    };
    const APP: Needs = Needs {
        lint: false,
        slim: false,
        web: true,
    };

    /// <tyr-item id="c8d77d69-8f73-44de-bd35-2bef9afce8da" type="unittest">
    /// Which steps a changed file runs, by where it is: documents none, the browser app's
    /// sources its own, the program's all but the app's, and everything else, a file no rule
    /// knows among it, every step.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_changed_file_runs_the_steps_that_read_it() {
        for (file, want) in [
            ("README.md", NONE),
            ("CHANGELOG.md", NONE),
            ("docs/guide/commands.md", NONE),
            ("reqs/sw/tui.md", NONE),
            (".claude/skills/tyr-ux/SKILL.md", NONE),
            ("crates/tyr-web/src/views/log.rs", APP),
            ("crates/tyr-web/static/tyr.css", APP),
            ("crates/tyr-web/DESIGN.md", APP),
            ("crates/tyr/src/tui/app.rs", PROGRAM),
            ("crates/tyr/tests/cli/doc.rs", PROGRAM),
            // Every step reads them, or a build made of them, or needs one that is left out.
            ("crates/tyr/tests/browser/main.rs", ALL),
            ("crates/tyr/tests/common/mod.rs", ALL),
            ("crates/tyr-core/src/scan.rs", ALL),
            ("crates/tyr-core/src/formats/title_commonmark.txt", ALL),
            ("crates/tyr-server/src/hub.rs", ALL),
            ("crates/tyr-server/build.rs", ALL),
            ("crates/tyr/build.rs", ALL),
            ("crates/tyr/Cargo.toml", ALL),
            ("crates/tyr-web/Cargo.toml", ALL),
            ("crates/tyr-web/Cargo.lock", ALL),
            ("Cargo.toml", ALL),
            ("Cargo.lock", ALL),
            (".cargo/config.toml", ALL),
            ("xtask/src/verify.rs", ALL),
            (".github/workflows/ci.yml", ALL),
            ("tyr-model.yaml", ALL),
            // Built into tyr, or read by the tests that run without the front ends.
            ("skills/tyr-requirements/SKILL.md", ALL),
            ("validation/cases.md", ALL),
            ("validation/cases/wording/expected.json", ALL),
            ("examples/brake/requirements/overview.md", ALL),
            // Notes for agents, in no build; a file of that name elsewhere is not one of them.
            ("crates/tyr-core/AGENTS.md", NONE),
            ("crates/tyr-web/CLAUDE.md", NONE),
            ("xtask/AGENTS.md", NONE),
            ("xtask/src/AGENTS.md", ALL),
            ("crates/tyr/src/AGENTS.md", PROGRAM),
            // No rule knows them.
            ("docs/tyr-logo.svg", ALL),
            ("crates/tyr/README.md", ALL),
            ("crates/new/src/lib.rs", ALL),
            ("rust-toolchain.toml", ALL),
            ("", ALL),
        ] {
            assert_eq!(needs(file), want, "{file}");
        }
    }

    /// <tyr-item id="2c79d2ad-79f7-474f-855f-e4c17f1d114f" type="unittest">
    /// Several changed files run what any of them needs, and a removed one, whatever it was,
    /// every step.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn changes_together_run_the_steps_of_each() {
        let of = |files: &[(&str, bool)]| {
            let files: Vec<_> = files.iter().map(|(f, g)| (f.to_string(), *g)).collect();
            of(&files)
        };
        let (doc, app, program) = (
            "README.md",
            "crates/tyr-web/src/md.rs",
            "crates/tyr/src/cli.rs",
        );
        assert_eq!(of(&[(doc, false)]).0, NONE);
        assert_eq!(of(&[(doc, false), (app, false)]).0, APP);
        assert_eq!(of(&[(program, false), (doc, false)]).0, PROGRAM);
        assert_eq!(of(&[(program, false), (app, false)]).0, ALL);
        let (needs, why) = of(&[(doc, false), ("Cargo.lock", false)]);
        assert_eq!((needs, &*why), (ALL, "every step, for Cargo.lock"));
        let (needs, why) = of(&[(doc, true)]);
        assert_eq!((needs, &*why), (ALL, "every step, for README.md (removed)"));
    }

    /// The crates a crate is built from: itself and its `path` dependencies, without
    /// optional ones (which only a build with the default features has).
    fn crates_of(root: &Path, krate: &str, out: &mut BTreeSet<String>) {
        if !out.insert(krate.to_string()) {
            return;
        }
        let toml = root.join("crates").join(krate).join("Cargo.toml");
        let toml = std::fs::read_to_string(toml).unwrap();
        for line in toml.lines().filter(|l| !l.contains("optional = true")) {
            let other = match line.split_once("path = \"../") {
                Some((_, p)) => p.split('"').next(),
                None => (line.split(['.', ' ']).next()).filter(|n| n.starts_with("tyr-")),
            };
            if let Some(n) = other.filter(|n| root.join("crates").join(n).is_dir()) {
                crates_of(root, n, out);
            }
        }
    }

    /// <tyr-item id="ab883824-6b54-481d-a639-63d24a221a77" type="unittest">
    /// No step is left out for a change to a file it is built from: every file git has in
    /// the crates of a step, with the crates they depend on, runs that step, and so does
    /// every file outside them that their code includes or reads as a module; a file of
    /// another crate included as text may only leave out a lint, which its content cannot
    /// change.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_input_of_a_step_runs_it() {
        let root = crate::root();
        let files = git(&root, &["ls-files", "-z"]).unwrap();
        let files: Vec<&str> = files.split('\0').filter(|f| !f.is_empty()).collect();
        assert!(files.len() > 500, "{}", files.len());
        type Step = (&'static str, fn(Needs) -> bool, &'static [&'static str]);
        let steps: [Step; 3] = [
            ("lint", |n| n.lint, &["tyr", "tyr-core", "tyr-server"]),
            ("slim", |n| n.slim, &["tyr"]),
            ("web", |n| n.web, &["tyr-web"]),
        ];
        for (step, runs, from) in steps {
            let mut crates = BTreeSet::new();
            for c in from {
                crates_of(&root, c, &mut crates);
            }
            assert!(crates.contains("tyr-core"), "{step}: {crates:?}");
            for c in &crates {
                let dir = format!("crates/{c}/");
                // A crate's notes for agents are built into nothing.
                for file in files.iter().filter(|f| f.starts_with(&dir) && !notes(f)) {
                    assert!(runs(needs(file)), "{file} is built into {step}");
                    if !file.ends_with(".rs") {
                        continue;
                    }
                    let text = std::fs::read_to_string(root.join(file)).unwrap();
                    for (what, other) in included(file, &text) {
                        assert!(!notes(&other), "{file}: {what} {other}");
                        if other.starts_with(&dir) || runs(needs(&other)) {
                            continue;
                        }
                        let text = what == "include_str" || what == "include_bytes";
                        assert!(
                            step == "lint" && text,
                            "{file}: {what} {other}, whose change leaves out {step}"
                        );
                    }
                }
            }
        }
        // Settings of every build, and what the rules themselves are made of.
        for file in &files {
            let name = file.rsplit('/').next().unwrap();
            let build = ["Cargo.toml", "Cargo.lock", "build.rs"].contains(&name)
                || file.starts_with(".cargo/")
                || (file.starts_with("xtask/") && !notes(file));
            // `build.rs` is a module of the browser app too.
            if build && *file != "crates/tyr-web/src/build.rs" {
                assert_eq!(needs(file), ALL, "{file}");
            }
        }
    }

    /// The files that `text`, the source `file`, takes in by a path in quotes: with which
    /// macro or attribute, and the path below the root.
    fn included(file: &str, text: &str) -> Vec<(&'static str, String)> {
        let dir = file.rsplit_once('/').map_or("", |(d, _)| d);
        let marks = [
            ("include_str", "include_str!(\""),
            ("include_bytes", "include_bytes!(\""),
            ("include", "include!(\""),
            ("path", "#[path = \""),
        ];
        // A path put together some other way would go unseen; what a build script writes
        // comes from files that run every step.
        for (i, _) in text.match_indices("include") {
            let rest = text[i..].trim_start_matches(|c: char| c.is_alphabetic() || c == '_');
            let Some(path) = rest.strip_prefix("!(") else {
                continue;
            };
            // Such as in the text of the code that it writes.
            let script = file.ends_with("/build.rs") && needs(file) == ALL;
            assert!(
                script || path.starts_with('"') || path.starts_with("concat!(env!(\"OUT_DIR\")"),
                "{file}: an included path this test cannot read: {:.60}",
                &text[i..]
            );
        }
        let mut out = Vec::new();
        for (what, mark) in marks {
            for rest in text.split(mark).skip(1) {
                let path = rest.split('"').next().unwrap_or("");
                let mut parts: Vec<&str> = dir.split('/').collect();
                for p in path.split('/') {
                    match p {
                        ".." => drop(parts.pop()),
                        "." => {}
                        p => parts.push(p),
                    }
                }
                out.push((what, parts.join("/")));
            }
        }
        out
    }

    /// <tyr-item id="584bd21c-eb44-4954-8e96-22d944a5a1ef" type="unittest">
    /// The files changed since main are those committed on the branch, those changed or
    /// staged in the work tree and new ones the project does not ignore, a renamed one as one gone
    /// and one new; not what main got meanwhile. On `main` itself, without such a branch, or
    /// with a file git was told not to look at, every step runs.
    /// <tyr-link type="verifies" target="dab69713-72b4-4a78-bd39-9f162687e7ac"></tyr-link>
    /// </tyr-item>
    #[test]
    fn changes_are_those_since_main() {
        let dir = std::env::temp_dir().join(format!("xtask-changed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("docs")).unwrap();
        let g = |args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com"];
            all.extend(["-c", "commit.gpgSign=false"]);
            all.extend(args);
            git(&dir, &all).unwrap()
        };
        let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        g(&["init", "-q", "-b", "main"]);
        for f in ["kept.md", "docs/moved.md", "staged.md", "edited.md"] {
            write(f, &format!("The text of {f}\n"));
        }
        write(".gitignore", "ignored\n");
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "one"]);
        // A commit on main would go unseen beside the one file changed since.
        write("edited.md", "Edited on main\n");
        let (needs, why) = since_main(&dir);
        assert_eq!(needs, ALL);
        assert_eq!(why, "every step: main itself is checked out");
        g(&["checkout", "-q", "edited.md"]);
        g(&["switch", "-q", "-c", "work"]);
        assert_eq!(since_main(&dir).1, "every step: nothing changed since main");
        g(&["mv", "docs/moved.md", "docs/new name.md"]);
        g(&["commit", "-q", "-m", "two"]);
        g(&["switch", "-q", "main"]);
        write("later.rs", "");
        g(&["add", "-A"]);
        g(&["commit", "-q", "-m", "three"]);
        g(&["switch", "-q", "work"]);
        write("staged.md", "Staged\n");
        g(&["add", "-A"]);
        write("edited.md", "Edited\n");
        write("untracked.md", "");
        write("ignored", "");
        write(".git/info/exclude", "mine.rs\n");
        write("mine.rs", "");
        let mut found = changes(&dir).unwrap().1;
        found.sort();
        let found: Vec<(&str, bool)> = found.iter().map(|(f, g)| (f.as_str(), *g)).collect();
        assert_eq!(
            found,
            [
                ("docs/moved.md", true),
                ("docs/new name.md", false),
                ("edited.md", false),
                ("mine.rs", false),
                ("staged.md", false),
                ("untracked.md", false),
            ]
        );
        g(&["update-index", "--assume-unchanged", "kept.md"]);
        let (needs, why) = since_main(&dir);
        assert_eq!(needs, ALL);
        assert_eq!(why, "every step: git was told not to look at kept.md");
        g(&["update-index", "--no-assume-unchanged", "kept.md"]);
        g(&["branch", "-q", "-m", "main", "trunk"]);
        let (needs, why) = since_main(&dir);
        assert_eq!(needs, ALL);
        assert_eq!(why, "every step: no branch `main` to compare with");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
