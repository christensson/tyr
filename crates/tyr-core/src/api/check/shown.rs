//! What Check shows in the UIs: what `tyr check` finds, apart from it the gaps the project knows
//! and what only `tyr check --strict` finds, and what a write cut off left; with the words for
//! them, the same in each UI.
//!
//! What only the strict check finds is no problem of the project: it is counted nowhere among
//! the errors, gaps and warnings, marks no item and makes nothing red. It is shown so that a
//! gate with `--strict` that fails is no surprise.
//!
//! The gaps the project knows (ADR 0065) are no problems either, and no `tyr check` fails on
//! them. They are still gaps: said wherever a UI says that there is no problem, and never with
//! what reads as done. A UI neither adds one nor takes one away: [`KNOWN_ABOUT`] names the
//! commands. The other words are in [`crate::api::known_gaps`].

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

/// The heading of the gaps the project knows, the group before it.
pub const KNOWN_HEADING: &str = "Known gaps";

/// What that group is, and who changes it.
pub const KNOWN_ABOUT: &str = "Still missing, accepted with a reason: `tyr check` counts \
                               them and doesn't fail. `tyr known-gaps --add` accepts, `tyr check \
                               --fix` takes out closed ones.";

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
    /// What to know before the rest, in words: what the last write left when it was cut off
    /// ([`crate::lock::cut_off`]), and what the last merge did not keep
    /// ([`crate::api::merge`]).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub beside: Vec<String>,
    /// What stands above each table with queries in an item's text, whose rows the browser
    /// shows as they are written.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<crate::refs::Written>,
    /// The project a new query is offered first where every query asks it already, by the
    /// item's id or the document's file ([`crate::refs::likely_projects`]).
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub likely_projects: std::collections::BTreeMap<String, String>,
}

/// [`Shown`] of the whole project, with what the front end knows `beside` it.
pub fn shown(ws: &Workspace, beside: Vec<String>) -> crate::Result<Shown> {
    let scope = Scope::resolve(ws, &[])?;
    Ok(Shown {
        diagnostics: super::diagnostics(ws, &scope, false, false),
        only_strict: only_strict(ws, &scope),
        known_gaps: known_gaps::by_entry(ws, &scope),
        beside,
        tables: crate::refs::written(&ws.snapshot().world()),
        likely_projects: crate::refs::likely_projects(ws.project()),
    })
}

/// What `tyr check --strict` reports in `scope` beyond what `tyr check` does, in its order;
/// not the warnings both give, on which `--strict` fails too. From the snapshot's check,
/// computed once ([`super::Checked`]).
pub fn only_strict(ws: &Workspace, scope: &Scope) -> Vec<Diagnostic> {
    in_scope(ws, scope).cloned().collect()
}

/// How many [`only_strict`] gives: the number each front end says.
pub fn count_only_strict(ws: &Workspace, scope: &Scope) -> usize {
    in_scope(ws, scope).count()
}

fn in_scope<'a>(ws: &'a Workspace, scope: &'a Scope) -> impl Iterator<Item = &'a Diagnostic> {
    let snap = ws.snapshot();
    (snap.checked().only_strict(snap).iter()).filter(|d| scope.contains(&d.file))
}

/// `n` findings of the strict check, said beside the counts of the problems.
pub fn counted(n: usize) -> String {
    format!("{n} only with --strict")
}

/// `, 2 only with --strict`: what `--strict` would add, beside the counts; nothing for none.
pub fn beside_strict(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {}", counted(n)),
    }
}

/// `n` findings of the strict check in a project without a problem.
pub fn no_problems_but(n: usize) -> String {
    match n {
        1 => "1 finding fails only `tyr check --strict`".into(),
        n => format!("{n} findings fail only `tyr check --strict`"),
    }
}

/// What a project without a problem has all the same, `known` gaps and `strict` findings of the
/// strict check: said wherever a UI says that there is no problem.
pub fn beside_no_problems(known: usize, strict: usize) -> Option<String> {
    let known = (known > 0).then(|| known_gaps::counted(known));
    let strict = (strict > 0).then(|| no_problems_but(strict));
    let said: Vec<String> = known.into_iter().chain(strict).collect();
    (!said.is_empty()).then(|| said.join("; "))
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

    /// <tyr-item id="0d9f6a5e-3c1b-4a86-9a57-6b1de0c4f7a2" type="unittest">
    /// `check`, `info` and `report` give one number of findings that only `--strict` adds, over
    /// the whole project and over one file, in every validation case: that of the group the UIs
    /// list, which is what `check --strict` counts more. With `--strict` none gives it, without
    /// such a finding no result has the field, and neither changes `ok`. The texts are read for
    /// it once, not once for each command.
    /// <tyr-link type="verifies" target="4116197f-04d5-4822-be54-026f28577949"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_strict_is_one_number() {
        use crate::api::{check, info, report};
        let (mut with, mut without) = (0, 0);
        for case in case_names() {
            // Some cases hold a model that cannot be read.
            let Ok(mut ws) = Workspace::open(&cases_dir().join(&case), Access::ReadOnly) else {
                continue;
            };
            let file = ws.project().items.first().map(|it| it.file.clone());
            for paths in [None, file].into_iter().map(Vec::from_iter) {
                let scope = Scope::resolve(&ws, &paths).unwrap();
                let listed = only_strict(&ws, &scope).len();
                let mut run = |strict| {
                    let args = check::CheckArgs {
                        paths: paths.clone(),
                        strict,
                        ..Default::default()
                    };
                    check::run(&mut ws, &args).unwrap()
                };
                let (plain, strict) = (run(false), run(true));
                let sum = |r: &check::CheckResult| r.errors + r.warnings;
                assert_eq!(plain.only_strict, listed, "{case}");
                assert_eq!(sum(&strict) - sum(&plain), listed, "{case}");
                assert_eq!(strict.only_strict, 0, "{case}");
                assert_eq!(plain.ok, plain.errors == 0, "{case}");
                let args = info::InfoArgs {
                    paths: paths.clone(),
                    ..Default::default()
                };
                let info = info::run(&ws, &args).unwrap();
                assert_eq!(info.check.only_strict, listed, "{case}");
                for strict in [false, true] {
                    let args = report::ReportArgs {
                        paths: paths.clone(),
                        summary: true,
                        strict,
                        ..Default::default()
                    };
                    let said = report::report(&ws, &args).unwrap().verdict.unwrap().check;
                    assert_eq!(said.only_strict, if strict { 0 } else { listed }, "{case}");
                }
                for v in [
                    serde_json::to_value(&plain).unwrap(),
                    serde_json::to_value(&info.check).unwrap(),
                ] {
                    assert_eq!(v.get("only_strict").is_some(), listed > 0, "{case}");
                }
                with += usize::from(listed > 0);
                without += usize::from(listed == 0);
            }
        }
        assert!(with > 0 && without > 0);

        let all = |ws: &mut Workspace| {
            let checked = check::run(ws, &Default::default()).unwrap().only_strict;
            let info = info::run(ws, &Default::default()).unwrap();
            let r = report::report(ws, &Default::default()).unwrap();
            assert_eq!((checked, info.check.only_strict), (300, 300));
            assert_eq!(r.verdict.unwrap().check.only_strict, 300);
        };
        let (_d, mut ws) = project(100, true);
        let (_, first) = crate::growth::steps(|| all(&mut ws));
        // The same with the texts read before.
        let (_d, mut ws) = project(100, true);
        let scope = Scope::resolve(&ws, &[]).unwrap();
        let (_, once) = crate::growth::steps(|| only_strict(&ws, &scope));
        let (_, rest) = crate::growth::steps(|| all(&mut ws));
        assert!(once > 0);
        assert_eq!(first - rest, once, "the texts are read once");
    }

    /// <tyr-item id="f38e075a-ba0d-452e-8161-9684602ee799" type="unittest">
    /// The known gaps a UI lists, by entry with their items, are those `tyr check` counts, over
    /// the whole project and over one file: in every validation case, of which some have links,
    /// fields and items of another project on the list. What `coverage` counts of its rules adds
    /// up to those of links, none is among the problems, and `info` counts as many. Without a
    /// list the result has no field about it; a list with a mistake has none to show.
    /// <tyr-link type="verifies" target="66be8fdf-f955-4477-848f-720fe6c37d1d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn known_gaps_are_those_check_counts() {
        use crate::api::{coverage, info};
        let (mut links, mut fields, mut elsewhere, mut refused) = (0, 0, 0, 0);
        for case in case_names() {
            // Some cases hold a model that cannot be read.
            let Ok(mut ws) = Workspace::open(&cases_dir().join(&case), Access::ReadOnly) else {
                continue;
            };
            let file = ws.project().items.first().map(|it| it.file.clone());
            for paths in [None, file].into_iter().map(Vec::from_iter) {
                let args = crate::api::check::CheckArgs {
                    paths: paths.clone(),
                    ..Default::default()
                };
                let counted = crate::api::check::run(&mut ws, &args).unwrap().known_gaps;
                let scope = Scope::resolve(&ws, &paths).unwrap();
                let listed = known_gaps::by_entry(&ws, &scope);
                let lines = |g: &KnownGaps| (g.missing.clone(), g.reason.clone(), g.items.len());
                assert_eq!(
                    listed.iter().map(lines).collect::<Vec<_>>(),
                    (counted.into_iter().map(|g| (g.missing, g.reason, g.count)))
                        .collect::<Vec<_>>(),
                    "{case}"
                );
                let n = |field: bool| {
                    let of = |g: &&KnownGaps| g.missing.starts_with("field ") == field;
                    listed.iter().filter(of).map(|g| g.items.len()).sum()
                };
                let args = coverage::CoverageArgs {
                    paths: paths.clone(),
                    ..Default::default()
                };
                let rules = coverage::run(&ws, &args).unwrap().rules;
                let of_rules: usize = rules.iter().map(|r| r.known()).sum();
                assert_eq!(of_rules, n(false), "{case}");
                assert!(rules.iter().all(|r| r.known() == 0 || r.covered < r.total));
                let args = info::InfoArgs {
                    paths: paths.clone(),
                    ..Default::default()
                };
                let check = info::run(&ws, &args).unwrap().check;
                assert_eq!(
                    (check.known_gaps, check.known_fields),
                    (n(false) + n(true), n(true))
                );
                links += n(false);
                fields += n(true);
                elsewhere += (listed.iter().flat_map(|g| &g.items))
                    .filter(|i| i.project.is_some())
                    .count();
            }
            let shown = shown(&ws, Vec::new()).unwrap();
            let all = known_gaps::by_entry(&ws, &Scope::resolve(&ws, &[]).unwrap());
            assert_eq!(shown.known_gaps.len(), all.len(), "{case}");
            let v = serde_json::to_value(shown).unwrap();
            let list = &ws.project().model.known_gaps;
            if list.entries.is_empty() {
                assert!(v.get("known_gaps").is_none(), "{case}");
                refused += usize::from(!list.problems.is_empty());
            }
        }
        assert!(links > 0 && fields > 0 && elsewhere > 0 && refused > 0);
        assert_eq!(beside_no_problems(0, 0), None);
        assert_eq!(beside_no_problems(1, 0).unwrap(), "1 known gap");
        assert_eq!(
            beside_no_problems(7, 2).unwrap(),
            "7 known gaps; 2 findings fail only `tyr check --strict`"
        );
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
        assert_eq!(shown(&small, Vec::new()).unwrap().only_strict.len(), 300);
        // Shared out over the cores: each item's, in the items' order.
        let (_d, shared) = project(2001, true);
        let found = crate::check::strict(shared.project());
        assert_eq!(found.len(), 3 * 2001);
        assert!(found.is_sorted_by_key(|d| d.line));
        let codes: Vec<_> = found.iter().map(|d| d.code).collect();
        assert!(codes.chunks(3).all(|c| *c == codes[..3]));
    }
}
