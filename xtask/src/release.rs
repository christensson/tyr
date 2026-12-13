//! `cargo xtask release-check vX.Y.Z | --dry-run [--notes FILE]`: whether a version may be
//! released (`.github/workflows/release.yml` runs it before building; anyone may run it by
//! hand).
//!
//! It refuses the release unless the tag names the version of `Cargo.toml` (and of the
//! browser app's, which has its own), `CHANGELOG.md` has a section for that version
//! starting with a "Classified uses" that is not empty, and that section names, in
//! backticks, every case of `validation/cases` whose `expected.json` changed or went since
//! the previous release tag: a changed decision cannot be released without a word to the
//! teams that rely on it. `--dry-run` checks the version of `Cargo.toml` as it would be
//! tagged, against its section or `[Unreleased]`, and the cases changed since the last
//! release tag before `HEAD`. `--notes FILE` writes the section, the release's notes.

use std::path::Path;
use std::process::Command;

pub fn usage() -> &'static str {
    "cargo xtask release-check vX.Y.Z | --dry-run [--notes FILE]\n  \
     whether the version may be released: the tag names Cargo.toml's version,\n  \
     CHANGELOG.md has its section ([Unreleased] with --dry-run) starting with\n  \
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
    let previous = previous_tag(root, &rev, opts.tag.as_deref())?;
    match &previous {
        Some(prev) => {
            let changed = git(
                root,
                &[
                    "diff",
                    "--name-only",
                    "--diff-filter=a",
                    prev,
                    &rev,
                    "--",
                    "validation/cases",
                ],
            )?;
            let missing = missing_cases(&section.text, &changed_cases(&changed));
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
}

/// The section of `version` (`## [X.Y.Z]`, a date after it allowed), or with `unreleased`
/// `## [Unreleased]` when there is none; it must start with a "Classified uses" that says
/// something.
fn section(log: &str, version: &str, unreleased: bool) -> Result<Section, String> {
    let lines: Vec<&str> = log.lines().collect();
    let find = |name: &str| {
        let heading = format!("## [{name}]");
        let at = lines.iter().position(|l| {
            l.strip_prefix(&heading)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '))
        })?;
        let end = (lines[at + 1..].iter())
            .position(|l| l.starts_with("## "))
            .map_or(lines.len(), |n| at + 1 + n);
        Some(Section {
            heading: format!("[{name}]"),
            text: lines[at + 1..end].join("\n"),
        })
    };
    let section = find(version)
        .or_else(|| unreleased.then(|| find("Unreleased")).flatten())
        .ok_or_else(|| {
            format!(
                "CHANGELOG.md has no section [{version}]{}: add `## [{version}] - DATE`, \
                 starting with `### Classified uses`",
                if unreleased { " or [Unreleased]" } else { "" }
            )
        })?;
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
    Ok(section)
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
        assert!(e.contains("start it with `### Classified uses`"), "{e}");
        let empty = LOG.replace(
            "### Classified uses\n\n- U2: `unknown-field` now names the type.\n\n",
            "### Classified uses\n\n",
        );
        let e = section(&empty, "0.3.0", false).unwrap_err();
        assert!(e.contains("is empty"), "{e}");
        // `## [0.3.0-rc]` is not the section of 0.3.0.
        assert!(section("## [0.3.0-rc]\n### Classified uses\n- x\n", "0.3.0", false).is_err());
    }

    /// <tyr-item id="2d5e6116-b3ce-49bb-8e50-c860ae76d2f2" type="unittest">
    /// `release-check` takes the cases whose `expected.json` changed from git's list of
    /// changed paths (a file deeper in a case, or another file, is not one), and refuses
    /// the release while the section leaves one of them unnamed in backticks; a name only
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
}
