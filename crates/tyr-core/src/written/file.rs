//! A report as a file: the text that each front end that writes one gives it, the seal by which
//! tyr knows its own report again, and the file's name (ADR 0041, ADR 0074). Not in the browser
//! app, which gets the text from the server.

use super::MARKER;
use super::html::START;
use crate::api::report::{Mode, ReportResult};

/// How a report for a reader is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Markdown,
    Html,
}

impl Form {
    /// The ending of a file of this form, by which `--out` knows it.
    pub fn ending(self) -> &'static str {
        match self {
            Form::Markdown => "md",
            Form::Html => "html",
        }
    }
}

impl ReportResult {
    /// The report as the text of a file: every byte of it, whoever writes the file.
    pub fn file(&self, form: Form) -> String {
        sealed(&clean(&match form {
            Form::Markdown => self.markdown(),
            Form::Html => self.html(),
        }))
    }

    /// A name for that file, good on every system: the project, which report it is, the commit, and
    /// whether the files differ from it. At most 80 characters, all of them `[A-Za-z0-9._-]`.
    pub fn file_name(&self, form: Form) -> String {
        // No dot: what stands before the first one could be a device of Windows (`CON.x`), or
        // nothing (a hidden file).
        let project = self.project.as_deref().unwrap_or_default();
        let project = project.trim().rsplit('/').next().unwrap_or_default();
        let project = word(&project.replace('.', "-"), 24);
        let mut name = match project.is_empty() {
            true => "report".to_string(),
            false => project,
        };
        match (self.mode, &self.base) {
            (Mode::Change, Some(base)) => {
                name += "-change-since";
                let base = word(&base.rev, 16);
                if !base.is_empty() {
                    name += &format!("-{base}");
                }
            }
            (Mode::Change, None) => name += "-change",
            (Mode::Baseline, _) => name += "-baseline",
        }
        if let Some(vcs) = &self.manifest.vcs {
            if let Some(commit) = &vcs.commit {
                name += &format!("-{}", word(commit, 8));
            }
            if vcs.dirty {
                name += "-uncommitted";
            }
        }
        format!("{name}.{}", form.ending())
    }
}

/// At most `most` characters of `text` for a file's name, one `-` for all others in a row.
fn word(text: &str, most: usize) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c.is_ascii_alphanumeric() || "._".contains(c) {
            true => out.push(c),
            false if out.is_empty() || out.ends_with('-') => {}
            false => out.push('-'),
        }
        if out.len() == most {
            break;
        }
    }
    out.trim_matches(['-', '.']).to_string()
}

/// `text` as it is both printed and written: without the escape sequences that standard output
/// leaves out.
pub fn clean(text: &str) -> String {
    anstream::adapter::strip_str(text).to_string()
}

/// What the line below a Markdown report's heading, or the marker of a page, says before the
/// digest and after it: a comment, which no reader sees.
const SEAL: (&str, &str) = (
    "<!-- sha256 ",
    ": with this, --out knows its own report -->",
);

/// A Markdown report or a page with the digest of its text below its head: one that somebody
/// wrote in is then none that may be replaced.
pub fn sealed(text: &str) -> String {
    let end = match text.strip_prefix(START) {
        Some(_) => START.len(),
        None => text
            .find("\n# ")
            .filter(|_| text.starts_with(MARKER))
            .map_or(0, |k| k + 1),
    };
    let end = end + text[end..].find('\n').map_or(0, |k| k + 1);
    let digest = crate::model::sha256_hex(text.as_bytes());
    format!(
        "{}{}{digest}{}\n{}",
        &text[..end],
        SEAL.0,
        SEAL.1,
        &text[end..]
    )
}

/// Whether `text` has its seal, and is what was sealed.
pub fn is_sealed(text: &str) -> bool {
    // Without its line, and with it again: the same, or somebody changed it.
    let seal = (text.lines().take(3)).find(|l| l.starts_with(SEAL.0) && l.ends_with(SEAL.1));
    seal.is_some_and(|l| sealed(&text.replacen(&format!("{l}\n"), "", 1)) == text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::report::{ReportArgs, VersionInfo, report};
    use crate::api::{Access, Workspace};
    use crate::vcs::Revision;

    /// <tyr-item id="065139a0-f6f2-49ad-ab22-d0ca14d6a1b0" type="unittest">
    /// The name of a report's file says the project by the last part of its name, which report it is,
    /// the version compared with, the commit and uncommitted changes; whatever a project or
    /// version is called (`../`, a device of Windows, 300 characters, a sign that turns the direction,
    /// none), it is at most 80 plain characters, leaves no folder, hides no ending and starts with no dot.
    /// <tyr-link type="verifies" target="2debd554-a239-40d1-ab60-4db02a674e15"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_file_name_good_on_every_system() {
        let (_top, root) = crate::disk::tests::brake();
        let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
        let mut r = report(&ws, &ReportArgs::default()).unwrap();
        let commit = Some("3f2a91c0aa11".to_string());
        let mut name = |project: Option<&str>, base: Option<&str>, dirty: Option<bool>| {
            r.project = project.map(String::from);
            r.mode = base.map_or(Mode::Baseline, |_| Mode::Change);
            r.base = base.map(|rev| VersionInfo {
                rev: rev.to_string(),
                commit: None,
                model: None,
                externals: Vec::new(),
            });
            r.manifest.vcs = dirty.map(|dirty| Revision {
                commit: commit.clone(),
                dirty,
                left_out: 0,
            });
            r.file_name(Form::Html)
        };
        for (project, base, dirty, is) in [
            (
                Some("x.org/a/brake"),
                None,
                Some(false),
                "brake-baseline-3f2a91c0.html",
            ),
            (
                Some("brake"),
                None,
                Some(true),
                "brake-baseline-3f2a91c0-uncommitted.html",
            ),
            (
                Some("brake"),
                Some("v2.0"),
                Some(false),
                "brake-change-since-v2.0-3f2a91c0.html",
            ),
            (
                Some("My  bräke (2)"),
                Some("HEAD~1"),
                None,
                "My-br-ke-2-change-since-HEAD-1.html",
            ),
            (Some("../.."), None, None, "report-baseline.html"),
            (Some("漢"), Some("漢"), None, "report-change-since.html"),
            (Some("CON.x"), None, None, "CON-x-baseline.html"),
            (Some("a\u{202e}lmth"), None, None, "a-lmth-baseline.html"),
            (None, None, None, "report-baseline.html"),
        ] {
            assert_eq!(name(project, base, dirty), is);
        }
        let long = "a.b-".repeat(75);
        let long = name(Some(&long), Some(&long), Some(true));
        assert!(
            long.len() <= 80 && long.ends_with("-3f2a91c0-uncommitted.html"),
            "{long}"
        );
    }
}
