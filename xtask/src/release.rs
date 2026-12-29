//! `cargo xtask release-check vX.Y.Z | --dry-run [--notes FILE]`: whether a version may be
//! released (`.github/workflows/release.yml` runs it before building; anyone may run it by
//! hand).
//!
//! It refuses the release unless the tag names the version of `Cargo.toml` (and of the
//! browser app's, which has its own), `CHANGELOG.md` has a section for that version
//! starting with a "Classified uses" that is not empty, neither the version nor a heading
//! of its section stands twice, and "Classified uses" names, in backticks, every case of
//! `validation/cases` whose `expected.json` changed or went since the previous release tag:
//! a changed decision cannot be released without a word to the teams that rely on it.
//! `--dry-run` checks the version of `Cargo.toml` as it would be
//! tagged, against its section or `[Unreleased]`, and the cases changed since the last
//! release tag before `HEAD`. `--notes FILE` writes the section, the release's notes.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

pub fn usage() -> &'static str {
    "cargo xtask release-check vX.Y.Z | --dry-run [--notes FILE]\n  \
     whether the version may be released: the tag names Cargo.toml's version,\n  \
     CHANGELOG.md has its section ([Unreleased] with --dry-run) once, with no\n  \
     heading twice and no more than a release's text may hold, starting with\n  \
     \"Classified uses\", which names every case whose expected.json changed since\n  \
     the previous release tag; --notes writes the section to FILE\n"
}

/// What `release-check` was asked.
pub struct Options {
    /// The tag to release, `vX.Y.Z`; none for a dry run.
    pub tag: Option<String>,
    pub notes: Option<String>,
}

pub fn options(args: &[String]) -> Option<Options> {
    let mut opts = Options {
        tag: None,
        notes: None,
    };
    let mut dry_run = false;
    let mut args = args.iter();
    while let Some(a) = args.next() {
        match a.as_str() {
            "--dry-run" => dry_run = true,
            "--notes" => opts.notes = Some(args.next()?.clone()),
            t if t.starts_with('v') && opts.tag.is_none() => opts.tag = Some(t.to_string()),
            _ => return None,
        }
    }
    // One of the two, never both.
    (dry_run != opts.tag.is_some()).then_some(opts)
}

pub fn run(root: &Path, opts: Options) -> Result<(), String> {
    let version = package_version(&read(root, "Cargo.toml")?, "[workspace.package]")
        .ok_or("Cargo.toml: no version in [workspace.package]")?;
    let app = package_version(&read(root, "crates/tyr-web/Cargo.toml")?, "[package]")
        .ok_or("crates/tyr-web/Cargo.toml: no version in [package]")?;
    if app != version {
        return Err(format!(
            "the browser app's version is {app}, tyr's {version}: give \
             crates/tyr-web/Cargo.toml the same"
        ));
    }
    let rev = match &opts.tag {
        Some(tag) => {
            if !tag.strip_prefix('v').is_some_and(is_version) {
                return Err(format!(
                    "{tag} is not a release tag: a release is vX.Y.Z, numbers only (no \
                     pre-release)"
                ));
            }
            if tag.strip_prefix('v') != Some(version.as_str()) {
                return Err(format!(
                    "the tag {tag} is not the version of Cargo.toml, {version}: tag v{version}, \
                     or set the version first"
                ));
            }
            tag.clone()
        }
        None => "HEAD".to_string(),
    };
    let log = read(root, "CHANGELOG.md")?;
    let section = section(&log, &version, opts.tag.is_none())?;
    if opts.tag.is_none() && !is_version(&version) {
        return Err(format!(
            "Cargo.toml's version {version} is not X.Y.Z: a release is numbers only"
        ));
    }
    let previous = previous_tag(root, &rev, opts.tag.as_deref())?;
    match &previous {
        Some(prev) => {
            let changed = changed_since(root, prev, &rev)?;
            let missing = missing_cases(&section.uses, &changed);
            if !missing.is_empty() {
                return Err(format!(
                    "CHANGELOG.md, section {}: the expected report of {} changed since {prev}, \
                     and \"Classified uses\" does not name {}: say what changed and why, the \
                     case in backticks",
                    section.heading,
                    missing.join(", "),
                    if missing.len() == 1 { "it" } else { "them" }
                ));
            }
            println!(
                "release-check: {version}, section {}; cases changed since {prev} named",
                section.heading
            );
        }
        None => println!(
            "release-check: {version}, section {}; no earlier release tag: no case to compare",
            section.heading
        ),
    }
    if let Some(file) = &opts.notes {
        std::fs::write(file, format!("{}\n", section.text.trim()))
            .map_err(|e| format!("{file}: {e}"))?;
    }
    Ok(())
}

fn read(root: &Path, file: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(file)).map_err(|e| format!("{file}: {e}"))
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|e| format!("git: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The cases whose `expected.json` changed or went between `prev` and `rev`; a renamed
/// case counts by its old name (the new one is added).
fn changed_since(root: &Path, prev: &str, rev: &str) -> Result<Vec<String>, String> {
    let paths = git(
        root,
        &[
            "diff",
            "--name-only",
            "--no-renames",
            "--diff-filter=a",
            prev,
            rev,
            "--",
            "validation/cases",
        ],
    )?;
    Ok(changed_cases(&paths))
}

/// The release tag before `rev` (not `tag` itself): the highest `vX.Y.Z` its history holds.
fn previous_tag(root: &Path, rev: &str, tag: Option<&str>) -> Result<Option<String>, String> {
    let tags = git(
        root,
        &[
            "tag",
            "--list",
            "v[0-9]*",
            "--merged",
            rev,
            "--sort=-v:refname",
        ],
    )?;
    Ok(tags
        .lines()
        .map(str::trim)
        .find(|t| Some(*t) != tag && is_version(&t[1..]))
        .map(str::to_string))
}

fn is_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && (parts.iter()).all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// The `version = "…"` of a Cargo.toml's table `table`.
fn package_version(toml: &str, table: &str) -> Option<String> {
    let mut inside = false;
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == table;
        } else if inside && let Some(v) = line.strip_prefix("version") {
            let v = v.trim_start().strip_prefix('=')?.trim();
            return Some(v.trim_matches('"').to_string());
        }
    }
    None
}

/// A version's section of the changelog: its heading and its text.
#[derive(Debug)]
struct Section {
    heading: String,
    text: String,
    /// The text of its "Classified uses".
    uses: String,
}

/// The most characters a section may have: it is the text of the release, and GitHub is
/// reported to refuse one of more than 125,000 characters, after everything was built.
const NOTES_AT_MOST: usize = 120_000;

/// The section of `version` (`## [X.Y.Z]`, a date after it allowed), or with `unreleased`
/// `## [Unreleased]` when there is none; it must start with a "Classified uses" that says
/// something, have no heading twice (`CHANGELOG.md` is merged by keeping both sides' lines
/// (`.gitattributes`), which now and then repeats one, with entries under the wrong one) and
/// at most [`NOTES_AT_MOST`] characters.
fn section(log: &str, version: &str, unreleased: bool) -> Result<Section, String> {
    let lines: Vec<&str> = log.lines().collect();
    let mut twice = false;
    let mut find = |name: &str| {
        let heading = format!("## [{name}]");
        let is_it = |l: &&str| {
            l.strip_prefix(&heading)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        };
        let at = lines.iter().position(is_it)?;
        twice |= lines[at + 1..].iter().any(is_it);
        let end = (lines[at + 1..].iter())
            .position(|l| l.starts_with("## "))
            .map_or(lines.len(), |n| at + 1 + n);
        Some(Section {
            heading: format!("[{name}]"),
            text: lines[at + 1..end].join("\n"),
            uses: String::new(),
        })
    };
    let mut section = find(version)
        .or_else(|| unreleased.then(|| find("Unreleased")).flatten())
        .ok_or_else(|| {
            format!(
                "CHANGELOG.md has no section [{version}]{}: add `## [{version}] - DATE`, \
                 starting with `### Classified uses`",
                if unreleased { " or [Unreleased]" } else { "" }
            )
        })?;
    if twice {
        return Err(format!(
            "CHANGELOG.md has the section {} twice: put its entries in one",
            section.heading
        ));
    }
    let body = section.text.trim_start();
    let uses = body.strip_prefix("### Classified uses").ok_or_else(|| {
        format!(
            "CHANGELOG.md, section {}: start it with `### Classified uses`",
            section.heading
        )
    })?;
    let uses = &uses[..uses.find("\n### ").unwrap_or(uses.len())];
    if uses.trim().is_empty() {
        return Err(format!(
            "CHANGELOG.md, section {}: \"Classified uses\" is empty: say what changed in \
             each classified use, or that nothing did",
            section.heading
        ));
    }
    if let Some(twice) = repeated_heading(&section.text) {
        return Err(format!(
            "CHANGELOG.md, section {}: the heading `{twice}` stands twice: a merge that kept \
             both sides' lines may have made it. Put each entry under its own heading, once",
            section.heading
        ));
    }
    let length = section.text.chars().count();
    if length > NOTES_AT_MOST {
        return Err(format!(
            "CHANGELOG.md, section {}: {length} characters, more than the {NOTES_AT_MOST} that \
             the text of a release on GitHub takes: shorten it",
            section.heading
        ));
    }
    section.uses = uses.to_string();
    Ok(section)
}

/// The first `### ` heading that `section` has more than once.
fn repeated_heading(section: &str) -> Option<&str> {
    let mut seen = BTreeSet::new();
    (section.lines().map(str::trim_end))
        .filter(|l| l.starts_with("### "))
        .find(|l| !seen.insert(*l))
}

/// The cases whose `expected.json` is among `paths` (as `git diff --name-only` gives them).
fn changed_cases(paths: &str) -> Vec<String> {
    let mut cases: Vec<String> = (paths.lines())
        .filter_map(|p| p.trim().strip_prefix("validation/cases/"))
        .filter_map(|p| p.strip_suffix("/expected.json"))
        .filter(|name| !name.contains('/'))
        .map(str::to_string)
        .collect();
    cases.sort();
    cases.dedup();
    cases
}

/// The cases of `changed` that the section does not name in backticks.
fn missing_cases(section: &str, changed: &[String]) -> Vec<String> {
    (changed.iter())
        .filter(|c| !section.contains(&format!("`{c}`")))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\nIntro.\n\n## [Unreleased]\n\n### Classified uses\n\n\
        - U3: nothing changed.\n\n## [0.3.0] - 2027-01-12\n\n### Classified uses\n\n\
        - U2: `unknown-field` now names the type.\n\n### Added\n\n- More.\n";

    /// <tyr-item id="d4213998-49db-49a0-a465-2c95f6a68a69" type="unittest">
    /// `release-check` finds a version's section of the changelog (a date after its
    /// heading allowed), `[Unreleased]` only for a dry run, and refuses one that does not
    /// start with a "Classified uses" that says something, naming the section.
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_release_needs_its_section_with_classified_uses() {
        let s = section(LOG, "0.3.0", false).unwrap();
        assert_eq!(s.heading, "[0.3.0]");
        assert!(s.text.contains("`unknown-field`") && s.text.contains("### Added"));
        assert!(!s.text.contains("nothing changed"));
        assert_eq!(section(LOG, "0.4.0", true).unwrap().heading, "[Unreleased]");
        let e = section(LOG, "0.4.0", false).unwrap_err();
        assert!(e.contains("no section [0.4.0]"), "{e}");
        let no_uses = LOG.replace("### Classified uses\n\n- U2", "### Changed\n\n- U2");
        let e = section(&no_uses, "0.3.0", false).unwrap_err();
        assert!(
            e.contains("section [0.3.0]: start it with `### Classified uses`"),
            "{e}"
        );
        let empty = LOG.replace(
            "### Classified uses\n\n- U2: `unknown-field` now names the type.\n\n",
            "### Classified uses\n\n",
        );
        let e = section(&empty, "0.3.0", false).unwrap_err();
        assert!(
            e.contains("section [0.3.0]") && e.contains("is empty"),
            "{e}"
        );
        assert_eq!(s.uses.trim(), "- U2: `unknown-field` now names the type.");
        // `## [0.3.0-rc]` is not the section of 0.3.0.
        assert!(section("## [0.3.0-rc]\n### Classified uses\n- x\n", "0.3.0", false).is_err());
    }

    /// <tyr-item id="5fe699dd-5255-448c-ab1c-74e506139b4c" type="unittest">
    /// `release-check` refuses a section in which a `###` heading stands twice, naming the
    /// section and the heading, and a version with two sections; the same heading in two
    /// sections is fine.
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_heading_stands_once_in_a_section() {
        let twice = format!("{LOG}\n### Fixed\n\n- One.\n\n### Added\n\n- Two.\n");
        let e = section(&twice, "0.3.0", false).unwrap_err();
        assert!(
            e.contains("section [0.3.0]: the heading `### Added` stands twice"),
            "{e}"
        );
        assert!(section(&twice, "Unreleased", false).is_ok());
        let e = section(&format!("{LOG}\n## [0.3.0]\n"), "0.3.0", false).unwrap_err();
        assert!(e.contains("has the section [0.3.0] twice"), "{e}");
    }

    /// <tyr-item id="c3ab97e7-fd4d-4a7c-acd8-bdc6e4136df9" type="unittest">
    /// `release-check` refuses a section longer than the text of a release may be, with its
    /// length and the limit; one as long as the limit passes.
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_section_fits_the_text_of_a_release() {
        let of = |length: usize| {
            let start = "\n### Classified uses\n\n- U3: ";
            let text = format!("{start}{}", "ü".repeat(length - start.chars().count()));
            section(&format!("## [0.3.0]\n{text}\n"), "0.3.0", false)
        };
        assert!(of(NOTES_AT_MOST).is_ok());
        let e = of(NOTES_AT_MOST + 1).unwrap_err();
        assert!(
            e.contains("section [0.3.0]: 120001 characters, more than the 120000"),
            "{e}"
        );
    }

    /// <tyr-item id="34d581af-72c3-47aa-b4a0-9e4e66961a21" type="unittest">
    /// Every version stands once in the repository's own changelog, and its section passes
    /// `release-check`'s rules, so that a merge which repeated a heading shows in `verify`,
    /// not at the release.
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn our_changelog_has_each_heading_once() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let log = read(&root, "CHANGELOG.md").unwrap();
        let versions: Vec<&str> = (log.lines())
            .filter_map(|l| l.strip_prefix("## [")?.split(']').next())
            .collect();
        assert!(versions.contains(&"Unreleased"), "{versions:?}");
        for v in versions {
            section(&log, v, false).unwrap();
        }
    }

    /// <tyr-item id="2d5e6116-b3ce-49bb-8e50-c860ae76d2f2" type="unittest">
    /// `release-check` takes the cases whose `expected.json` changed from git's list of
    /// changed paths (a file deeper in a case, or another file, is not one), and refuses
    /// the release while its "Classified uses" leaves one of them unnamed in backticks; a name only
    /// inside a longer one does not count.
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_changed_case_must_be_named() {
        let changed = changed_cases(
            "validation/cases/unknown-field/expected.json\n\
             validation/cases/coverage/expected.json\n\
             validation/cases/coverage/model.md\n\
             validation/cases/report-change-input/base/expected.json\n\
             validation/index.json\n",
        );
        assert_eq!(changed, ["coverage", "unknown-field"]);
        let section = "### Classified uses\n\n- U2: `unknown-field` names the type; \
                       `coverage-any-of` unchanged.\n";
        assert_eq!(missing_cases(section, &changed), ["coverage"]);
        assert!(missing_cases(&format!("{section} `coverage` too."), &changed).is_empty());
    }

    /// <tyr-item id="c9e6f879-771e-4650-91cf-bfb07ff2faeb" type="unittest">
    /// `release-check` reads the version of a Cargo.toml table, takes a tag or `--dry-run`
    /// (never both, never neither), and counts only `X.Y.Z` as a release version.
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn versions_and_arguments() {
        let toml = "[workspace]\nmembers = []\n\n[workspace.package]\nedition = \"2024\"\n\
                    version = \"0.2.0\"\n[workspace.dependencies]\nversion = \"9\"\n";
        assert_eq!(
            package_version(toml, "[workspace.package]").as_deref(),
            Some("0.2.0")
        );
        assert!(is_version("0.10.2") && !is_version("0.3") && !is_version("1.0.0-rc.1"));
        let args = |a: &[&str]| options(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(args(&["v0.3.0"]).is_some_and(|o| o.tag.as_deref() == Some("v0.3.0")));
        assert!(args(&["--dry-run", "--notes", "n.md"]).is_some_and(|o| o.tag.is_none()));
        assert!(args(&[]).is_none() && args(&["--dry-run", "v0.3.0"]).is_none());
    }

    /// <tyr-item id="70734a3d-8aeb-4fb0-a08f-957722d3d220" type="unittest">
    /// On a git history with release tags v0.1.0 and v0.2.0, the previous release of
    /// v0.3.0 (and of a dry run after it) is v0.2.0, never the tag itself; the cases
    /// changed since are those whose `expected.json` was modified, deleted or renamed
    /// (by the old name), not added; `release-check` refuses a tag that is no
    /// `vX.Y.Z` or not the version of Cargo.toml, and a changed case the section's
    /// "Classified uses" does not name (named only under "Added" does not count).
    /// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn previous_release_and_changed_cases_from_git() {
        let dir = std::env::temp_dir().join(format!("xtask-release-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let g = |args: &[&str]| {
            let out = Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "tag.gpgSign=false", "-c", "commit.gpgSign=false"])
                .args(args)
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .output()
                .unwrap();
            assert!(out.status.success(), "git {args:?}: {out:?}");
        };
        let write = |path: &str, text: &str| {
            let p = dir.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let commit = |msg: &str| {
            g(&["add", "-A"]);
            g(&["commit", "-q", "-m", msg]);
        };
        g(&["init", "-q"]);
        for case in ["kept", "edited", "gone", "moved"] {
            write(&format!("validation/cases/{case}/expected.json"), "{}");
        }
        commit("one");
        g(&["tag", "-a", "v0.1.0", "-m", "v0.1.0"]);
        write("validation/cases/edited/expected.json", "{\"a\": 1}");
        commit("two");
        g(&["tag", "-a", "v0.2.0", "-m", "v0.2.0"]);
        write("validation/cases/edited/expected.json", "{\"a\": 2}");
        std::fs::remove_dir_all(dir.join("validation/cases/gone")).unwrap();
        std::fs::rename(
            dir.join("validation/cases/moved"),
            dir.join("validation/cases/renamed"),
        )
        .unwrap();
        write("validation/cases/added/expected.json", "{}");
        write("validation/cases/kept/model.md", "text");
        write("Cargo.toml", "[workspace.package]\nversion = \"0.3.0\"\n");
        write(
            "crates/tyr-web/Cargo.toml",
            "[package]\nversion = \"0.3.0\"\n",
        );
        let log = |uses: &str| {
            format!(
                "# Changelog\n\n## [0.3.0]\n\n### Classified uses\n\n{uses}\n\n### Added\n\n- `added`, `gone`.\n"
            )
        };
        write("CHANGELOG.md", &log("- U2: `edited`."));
        commit("three");
        g(&["tag", "-a", "v0.3.0", "-m", "v0.3.0"]);
        assert_eq!(
            previous_tag(&dir, "v0.3.0", Some("v0.3.0"))
                .unwrap()
                .as_deref(),
            Some("v0.2.0")
        );
        assert_eq!(
            previous_tag(&dir, "HEAD", None).unwrap().as_deref(),
            Some("v0.3.0")
        );
        assert_eq!(
            changed_since(&dir, "v0.2.0", "v0.3.0").unwrap(),
            ["edited", "gone", "moved"]
        );
        let run_tag = |tag: &str| {
            run(
                &dir,
                Options {
                    tag: Some(tag.to_string()),
                    notes: None,
                },
            )
        };
        let e = run_tag("v0.3.0").unwrap_err();
        assert!(
            e.contains("gone, moved changed") && e.contains("does not name them"),
            "{e}"
        );
        assert!(
            run_tag("v0.3.0-rc.1")
                .unwrap_err()
                .contains("not a release tag")
        );
        assert!(
            run_tag("v0.4.0")
                .unwrap_err()
                .contains("not the version of Cargo.toml")
        );
        write(
            "CHANGELOG.md",
            &log("- U2: `edited`, `gone`, `moved` (now `renamed`)."),
        );
        commit("four");
        g(&["tag", "-f", "-a", "v0.3.0", "-m", "v0.3.0"]);
        run_tag("v0.3.0").unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
