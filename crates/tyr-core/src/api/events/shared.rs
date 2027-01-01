//! Two items with one id in a run (ADR 0044): an event names its target by the id, and a link
//! its item, so a result may be of either. The first holds what is said of the id, and the
//! others, the copies, are in no list; so no pass counts for the id, and the copies are told.

use super::{Judged, TypeSection, external};
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::ItemRef;
use crate::model::EventType;

impl Judged<'_> {
    /// Whether another item has the id of `r` too, and not both are obsolete: a pass of the id
    /// says nothing of the one or the other.
    pub(super) fn is_shared(&self, r: ItemRef) -> bool {
        let Some(m) = self.world.member(r.project) else {
            return false;
        };
        let obsolete = |i: usize| m.project.items[i].obsolete;
        (m.graph.other_with_id(r.item)).is_some_and(|o| !(obsolete(o) && obsolete(r.item)))
    }

    /// A `duplicate-id` for each copy where it or the first with its id is of a type that the
    /// sections `types` judge, a target or an item reached through a link: an error at the copy
    /// for the opened project, and one warning for each other project, which cannot be mended
    /// here.
    pub(super) fn copies(&self, types: &[TypeSection]) -> Vec<Diagnostic> {
        let model = &self.ws.project().model;
        let defs: Vec<(&EventType, Vec<external::Via>)> = (types.iter())
            .filter_map(|t| model.event_type(&t.event_type))
            .filter_map(|def| {
                let through = def.outcome.as_ref()?.through.iter();
                let via = |l: &String| external::Via::new(&self.world, model, def, l);
                Some((def, through.map(via).collect()))
            })
            .collect();
        let mut out = Vec::new();
        for (k, m) in self.world.members.iter().enumerate() {
            let Some(m) = m else { continue };
            let mut found: Vec<(ItemRef, String)> = Vec::new();
            for &i in &m.graph.copies {
                #[cfg(test)]
                crate::growth::step();
                let copy = ItemRef {
                    project: k,
                    item: i,
                };
                let Some(item) = m.graph.other_with_id(i).filter(|_| self.is_shared(copy)) else {
                    continue;
                };
                let first = ItemRef { project: k, item };
                let of = |r| self.world.type_name(r, 0);
                let (one, other) = (of(copy), of(first));
                let target = (defs.iter())
                    .any(|(def, _)| def.targets_type(&one) || def.targets_type(&other));
                let reached = || {
                    (defs.iter().flat_map(|(_, vias)| vias))
                        .any(|v| v.reaches(&one) || v.reaches(&other))
                };
                if target || reached() {
                    found.push((copy, self.said(copy, first, target)));
                }
            }
            let Some((copy, said)) = found.first() else {
                continue;
            };
            if k == 0 {
                out.extend(found.into_iter().map(|(copy, message)| {
                    let it = self.world.item(copy);
                    Diagnostic {
                        file: it.file.clone(),
                        line: it.line,
                        col: it.col,
                        severity: Severity::Error,
                        code: Code::DuplicateId,
                        message,
                        item: Some(self.name(copy)),
                    }
                }));
                continue;
            }
            let more = match found.len() - 1 {
                0 => String::new(),
                n => format!(" ({n} more there)"),
            };
            let at = self.world.item(*copy).location();
            out.push(crate::check::model_diag(
                model,
                Severity::Warning,
                Code::DuplicateId,
                format!("{} ({at}) {said}{more}", self.name(*copy)),
            ));
        }
        out
    }

    /// What is wrong with `copy`, which has the id of `first`, to follow its name; `target`:
    /// events may name it.
    fn said(&self, copy: ItemRef, first: ItemRef, target: bool) -> String {
        let (name, other) = (self.name(copy), self.name(first));
        let at = self.world.item(first).location();
        let has = match name == other {
            true => format!("has the id of the item at {at}"),
            false => format!("has the id of {other} ({at})"),
        };
        let so = match target {
            true => {
                "a result may be of either, so no pass counts for them, and nothing judges the later one"
            }
            false => "a link to it may mean either, and the later one is in no list, tested or not",
        };
        // (`tyr check` reads the project as it is now, not as it was at a version.)
        let see = match self.at {
            Some(_) => "",
            None if !copy.is_local() => ". `tyr check` in that project says how to part them",
            None => ". `tyr check` says how to part them",
        };
        format!("{has}: {so}{see}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::api::events::tests::{event, id, project};
    use crate::api::events::{EventsArgs, EventsResult, Status, Verdict, run};
    use crate::api::{Access, Workspace};

    fn judge(dir: &Path, log: &[String]) -> EventsResult {
        let log = "<tyr-event-source type=\"run\"/>\n".to_string() + &log.concat();
        std::fs::write(dir.join("run.log"), log).unwrap();
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            ..Default::default()
        };
        run(&ws, &args).unwrap()
    }

    /// The places of the copies told, each with its severity.
    fn told(r: &EventsResult) -> Vec<(String, usize, Severity)> {
        (r.diagnostics.iter())
            .filter(|d| d.code == Code::DuplicateId)
            .map(|d| (d.file.clone(), d.line, d.severity))
            .collect()
    }

    /// <tyr-item id="4268ff45-fb44-495e-bd4a-4daae943a181" type="unittest">
    /// Of two tests with one id no pass counts, and a failure stands: an error at the later one,
    /// also when they verify different requirements or one of the two is obsolete. A requirement
    /// with the id of another is told and leaves the statuses as they are; three of one id are two
    /// errors. Nothing is said of ids a digit apart, of two obsolete ones, nor of a copy of a type
    /// that nothing here judges.
    /// <tyr-link type="verifies" target="250ec4d5-bfdc-42d1-98c5-79ba93164237"></tyr-link>
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn two_items_with_one_id() {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        let passed = [event(0x11, "passed"), event(0x12, "passed")];
        let at = |n: usize| ("r.md".to_string(), n, Severity::Error);
        type Tests<'a> = &'a [(u8, &'a [u8], bool)];
        let tests: [Tests; 3] = [
            &[
                (0x11, &[1], false),
                (0x11, &[1], false),
                (0x12, &[2], false),
            ],
            &[
                (0x11, &[1], false),
                (0x11, &[2], false),
                (0x12, &[2], false),
            ],
            &[(0x11, &[1], false), (0x11, &[2], true), (0x12, &[2], false)],
        ];
        for tests in tests {
            project(&dir, tests, &[1, 2]);
            let r = judge(&dir, &passed);
            assert_eq!(told(&r), [at(14)], "{tests:?}");
            assert_eq!((r.errors, r.ok, r.all_pass), (1, false, false), "{tests:?}");
            let of = |r: &EventsResult| {
                let row = (r.types[0].targets.iter()).find(|t| t.item.id == id(0x11));
                row.unwrap().outcome
            };
            assert_eq!(of(&r), Some(Verdict::NotConcluded));
            let r = judge(&dir, &[event(0x11, "failed"), event(0x12, "passed")]);
            assert_eq!(of(&r), Some(Verdict::Fail), "a failure stands");
            assert_eq!(r.types[0].through[0].items[0].status, Status::Fail);
        }
        // Requirements: the statuses stay, and the run fails by the error.
        let own: Tests = &[(0x11, &[1], false), (0x12, &[2], false)];
        project(&dir, own, &[1, 1, 2, 1]);
        let r = judge(&dir, &passed);
        assert_eq!(told(&r), [at(5), at(13)]);
        assert!(r.all_pass && !r.ok, "{:?}", r.types[0].counts);
        assert_eq!(r.types[0].through[0].items.len(), 2);
        // The near misses.
        project(&dir, own, &[1, 2]);
        assert!(judge(&dir, &passed).ok);
        let obsolete: Tests = &[
            (0x11, &[1], false),
            (0x12, &[2], false),
            (0x13, &[2], true),
            (0x13, &[2], true),
        ];
        project(&dir, obsolete, &[1, 2]);
        assert!(judge(&dir, &passed).ok);
        project(&dir, own, &[1, 2]);
        let model = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
        let model = model.replace("  - name: req\n", "  - name: req\n  - name: note\n");
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let note = format!(
            "<tyr-item id=\"{}\" type=\"note\">\nN\n</tyr-item>\n",
            id(9)
        );
        std::fs::write(dir.join("n.md"), note.repeat(2)).unwrap();
        assert!(judge(&dir, &passed).ok);
    }

    /// <tyr-item id="d311e3ae-49d6-4466-bd82-325dd976b707" type="unittest">
    /// The copies are gone through once, however many there are.
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn copies_are_told_in_linear_time() {
        let work = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            let dir = crate::store::canonical(d.path()).unwrap();
            project(&dir, &[(0x11, &[1], false)], &vec![1; n + 1]);
            let r = judge(&dir, &[event(0x11, "passed")]);
            let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            move || {
                let args = EventsArgs::default();
                let judged = Judged::new(&ws, &args, None, crate::api::events::Whose::Last);
                assert_eq!(judged.copies(&r.types).len(), n);
            }
        };
        let g = crate::growth::growth(100, work(100), work(1600));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }

    /// <tyr-item id="c9e38d11-1ab3-4f80-b65f-089b5a981665" type="unittest">
    /// Where a project whose items a run judges is missing, or two items have one id, `events`,
    /// `check`, `report` and Results of both UIs all fail with `--strict`, by the same code.
    /// <tyr-link type="verifies" target="d1dde0e5-58cd-49f1-ad66-3b4054d0d7d4"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_front_end_agrees() {
        use crate::api::events::results::{ResultsArgs, results};
        for (case, code) in [
            ("events-external-unavailable", Code::ExternalUnavailable),
            ("events-duplicate-id", Code::DuplicateId),
            ("events-duplicate-item", Code::DuplicateId),
        ] {
            let dir = crate::api::cases::cases_dir().join(case);
            let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let paths = vec!["run.log".to_string()];
            let args = EventsArgs {
                paths: paths.clone(),
                strict: true,
                ..Default::default()
            };
            let r = run(&ws, &args).unwrap();
            let codes: Vec<Code> = r.diagnostics.iter().map(|d| d.code).collect();
            assert_eq!((r.ok, codes), (false, vec![code]), "{case}");
            let args = crate::api::report::ReportArgs {
                events: paths.clone(),
                strict: true,
                ..Default::default()
            };
            let report = crate::api::report::report(&ws, &args).unwrap();
            assert!(!report.events.unwrap().ok, "{case}");
            let args = ResultsArgs { paths, head: None };
            let shown = results(&ws, &args, &Default::default());
            assert!(
                shown.failed && shown.verdict.starts_with("failed"),
                "{case}"
            );
            let told = shown.rows.iter().any(|r| r.word.contains(code.as_str()));
            assert!(told, "{case}: {:?}", shown.rows);
            let args = crate::api::check::CheckArgs {
                strict: true,
                ..Default::default()
            };
            assert!(
                !crate::api::check::run(&mut ws, &args).unwrap().ok,
                "{case}"
            );
        }
    }
}
