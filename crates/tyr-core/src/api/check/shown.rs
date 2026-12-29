//! What Check shows in the UIs: what `tyr check` finds, apart from it what only `tyr check
//! --strict` finds, and what a write cut off left; with the words for the two, the same in
//! each UI.
//!
//! What only the strict check finds is no problem of the project: it is counted nowhere among
//! the errors, gaps and warnings, marks no item and makes nothing red. It is shown so that a
//! gate with `--strict` that fails is no surprise.
//!
//! The gaps the project knows (ADR 0065) are no problems either, and no `tyr check` fails on
//! them; the words are in [`crate::api::known_gaps`].

use serde::Serialize;

use crate::api::Workspace;
use crate::api::known_gaps::{self, KnownGaps};
use crate::api::scope::Scope;
use crate::diagnostic::Diagnostic;

/// The heading of what only the strict check finds, the last group.
pub const HEADING: &str = "Only with --strict";

/// What the group is.
pub const ABOUT: &str = "`tyr check` doesn't report these. `tyr check --strict` does, as errors, \
                         and also fails on warnings.";

/// What the web UI's Check shows, read at once (`POST …/ops/shown`).
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    /// What `tyr check` reports.
    pub diagnostics: Vec<Diagnostic>,
    /// What `tyr check --strict` reports beyond that.
    pub only_strict: Vec<Diagnostic>,
    /// The gaps that are neither, since the project's list accepts them: by entry, with their
    /// items.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub known_gaps: Vec<KnownGaps>,
    /// What the last write left when it was cut off, in words
    /// ([`crate::lock::cut_off`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut_off: Option<String>,
}

/// [`Shown`] of the whole project, with what the front end knows of a write `cut_off`.
pub fn shown(ws: &Workspace, cut_off: Option<String>) -> crate::Result<Shown> {
    let scope = Scope::resolve(ws, &[])?;
    Ok(Shown {
        diagnostics: super::diagnostics(ws, &scope, false, false),
        only_strict: only_strict(ws, &scope),
        known_gaps: known_gaps::by_entry(ws, &scope),
        cut_off,
    })
}

/// What `tyr check --strict` reports in `scope` beyond what `tyr check` does, in its order;
/// not the warnings both give, on which `--strict` fails too. From the snapshot's check,
/// computed once ([`super::Checked`]).
pub fn only_strict(ws: &Workspace, scope: &Scope) -> Vec<Diagnostic> {
    let snap = ws.snapshot();
    (snap.checked().only_strict(snap).iter())
        .filter(|d| scope.contains(&d.file))
        .cloned()
        .collect()
}

/// `n` findings of the strict check, said beside the counts of the problems.
pub fn counted(n: usize) -> String {
    format!("{n} only with --strict")
}

/// `n` findings of the strict check in a project without a problem.
pub fn no_problems_but(n: usize) -> String {
    match n {
        1 => "1 finding fails only `tyr check --strict`".into(),
        n => format!("{n} findings fail only `tyr check --strict`"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::api::cases::{case_names, cases_dir};
    use crate::diagnostic::{Code, ONLY_STRICT, Severity};

    fn open(root: &std::path::Path) -> Workspace {
        Workspace::open(root, Access::ReadOnly).unwrap()
    }

    /// A project with `n` items of a type with wording rules (`rules`) or without, whose
    /// texts break them all.
    fn project(n: usize, rules: bool) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let rules = match rules {
            true => concat!(
                "    required_words: [shall]\n",
                "    forbidden_words: [easily]\n",
                "    required_paragraphs: [\"Acceptance:\"]\n",
            ),
            false => "",
        };
        let model = format!("files:\n  - {{name: markdown}}\nitems:\n  - name: req\n{rules}");
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let items: String = (0..n)
            .map(|k| {
                format!(
                    "<tyr-item id=\"{k:08}-51db-4cfa-80bf-0c1ce641942a\" type=\"req\">\n\n\
                     ### Item {k}\n\nIt opens easily.\n\n</tyr-item>\n\n"
                )
            })
            .collect();
        std::fs::write(d.path().join("r.md"), items).unwrap();
        let ws = open(&d.path().canonicalize().unwrap());
        assert_eq!(ws.project().items.len(), n);
        // What `tyr check` finds is counted by its own tests.
        ws.snapshot().checked();
        (d, ws)
    }

    /// <tyr-item id="7d0c6f0e-6f0b-4d52-9b1c-6a2f3a5f9e11" type="unittest">
    /// What the UIs list as found only with `--strict` is what `tyr check --strict` reports
    /// beyond `tyr check`, in its words and order, over the whole project and over one file:
    /// in every validation case and in a project with a finding of each of the five codes,
    /// which are the ones named so. A placeholder, a warning of `tyr check`, is not among them.
    /// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_strict_is_what_strict_adds() {
        let mut seen = std::collections::HashSet::new();
        let mut placeholders = 0;
        let d = tempfile::tempdir().unwrap();
        let (model, text) = (
            concat!(
                "files:\n  - {name: markdown}\nitems:\n  - name: req\n",
                "    required_words: [shall]\n    forbidden_words: [easily]\n",
                "    required_paragraphs: [\"Acceptance:\"]\n    one_requirement: true\n",
            ),
            concat!(
                "<tyr-item id=\"11111111-51db-4cfa-80bf-0c1ce641942a\" type=\"req\">\n",
                "</tyr-item>\n\n",
                "<tyr-item id=\"22222222-51db-4cfa-80bf-0c1ce641942a\" type=\"req\">\n\n",
                "### Door\n\nIt shall open easily. It shall close.\n\n</tyr-item>\n\n",
                "<tyr-item id=\"33333333-51db-4cfa-80bf-0c1ce641942a\" type=\"req\">\n\n",
                "### Lid\n\nTODO: describe the req.\n\n</tyr-item>\n",
            ),
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let mut roots: Vec<_> = case_names()
            .iter()
            .map(|c| cases_dir().join(c))
            .filter(|c| c.join("tyr-model.yaml").exists())
            .collect();
        roots.push(d.path().canonicalize().unwrap());
        for root in roots {
            // Some cases hold a model that cannot be read.
            let Ok(ws) = Workspace::open(&root, Access::ReadOnly) else {
                continue;
            };
            let file = ws.project().items.first().map(|it| it.file.clone());
            for paths in [None, file].into_iter().map(Vec::from_iter) {
                let scope = Scope::resolve(&ws, &paths).unwrap();
                let check = |strict| crate::api::check::diagnostics(&ws, &scope, strict, false);
                let (plain, only) = (check(false), only_strict(&ws, &scope));
                let mut beyond = check(true);
                for p in &plain {
                    let at = beyond.iter().position(|d| {
                        (d.code, &d.file, d.line, d.col, &d.message)
                            == (p.code, &p.file, p.line, p.col, &p.message)
                    });
                    let was = beyond.remove(at.expect("strict reports what check does"));
                    let mended = p.code == Code::Placeholder;
                    assert_eq!(was.severity == p.severity, !mended, "{was:?}");
                    placeholders += usize::from(mended);
                }
                assert_eq!(only, beyond, "{}", root.display());
                assert!(only.iter().all(|d| d.severity == Severity::Error));
                seen.extend(only.iter().map(|d| d.code));
            }
        }
        assert_eq!(seen, ONLY_STRICT.iter().copied().collect());
        assert!(placeholders > 0);
    }

    /// <tyr-item id="b4b1f6c5-0b0e-4a5a-8f0e-5d3f1b7c2a90" type="unittest">
    /// Where no item type has a wording rule, no item's text is read for what only the strict
    /// check finds; with rules, once per item however often it is asked for, and 16 times the
    /// items are no more than their share of work. Those of a large project, read on several
    /// cores, are in the order of the items.
    /// <tyr-link type="verifies" target="3837a6f4-ddca-4f4a-b541-f1c8c771fb90"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_strict_reads_texts_with_rules_once() {
        let of = |ws: &Workspace| only_strict(ws, &Scope::resolve(ws, &[]).unwrap()).len();
        let (_d, plain) = project(100, false);
        assert_eq!(crate::growth::steps(|| of(&plain)), (0, 0));
        let (_d, small) = project(100, true);
        let (_d, large) = project(1600, true);
        let g = crate::growth::growth(
            100,
            || assert_eq!(of(&small), 300),
            || assert_eq!(of(&large), 4800),
        );
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
        assert_eq!(crate::growth::steps(|| of(&small)), (300, 0));
        assert_eq!(shown(&small, None).unwrap().only_strict.len(), 300);
        // Shared out over the cores: each item's, in the items' order.
        let (_d, shared) = project(2001, true);
        let found = crate::check::strict(shared.project());
        assert_eq!(found.len(), 3 * 2001);
        assert!(found.is_sorted_by_key(|d| d.line));
        let codes: Vec<_> = found.iter().map(|d| d.code).collect();
        assert!(codes.chunks(3).all(|c| *c == codes[..3]));
    }
}
