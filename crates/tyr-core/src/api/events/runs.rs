//! The runs a result is expected in (`expect_each` of an event source; ADR 0055): each
//! combination of the values of the fields the model names, also one that no file came from.
//!
//! Within each run one pass is enough and a failure stands; over the runs a target passes only
//! when it passed in each one it is in scope of. A failure counts wherever it happened. A
//! source type without `expect_each` expects nothing by itself: its events are judged as they
//! are without this module.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::outdated::Since;
use super::scope::Scope;
use super::{Ev, Judged, RunRow, SourceRow, Verdict, external};
use crate::graph::ItemRef;
use crate::model::{EventType, Model};

/// The expected runs of one event type, with the sources that are of each.
#[derive(Default)]
pub(super) struct Runs {
    pub(super) rows: Vec<RunRow>,
    /// The run of a source, by its index in `Judged::sources`.
    of: HashMap<usize, usize>,
}

/// What a target's events say in the runs it is expected in.
#[derive(Debug, Clone, Default)]
pub(super) struct InRuns {
    /// The runs that need a result of it, in order.
    pub(super) needed: Vec<usize>,
    /// Those of them without an event of it.
    pub(super) missing: Vec<usize>,
}

/// The verdict of `events`, all of one run or of none: a failure stands, else one pass is
/// enough.
pub(super) fn verdict_of(events: &[&Ev]) -> Verdict {
    let has = |v: Verdict| events.iter().any(|e| e.outcome == Some(v));
    if events.is_empty() {
        Verdict::None
    } else if has(Verdict::Fail) {
        Verdict::Fail
    } else if has(Verdict::Pass) {
        Verdict::Pass
    } else {
        Verdict::NotConcluded
    }
}

/// How messages name the run with `fields`: the values, a bool's with its field.
fn name(by: &[String], fields: &BTreeMap<String, serde_json::Value>) -> String {
    let word = |f: &String| match &fields[f] {
        serde_json::Value::String(s) => s.clone(),
        v => format!("{f}={v}"),
    };
    by.iter().map(word).collect::<Vec<_>>().join(" ")
}

impl Runs {
    /// The runs `def` expects a result in, by the event sources of `model` it accepts;
    /// `sources` are those of the section and `numbers` their places in it.
    pub(super) fn new(
        model: &Model,
        def: &EventType,
        sources: &[SourceRow],
        numbers: &HashMap<usize, usize>,
    ) -> Runs {
        let mut out = Runs::default();
        if def.outcome.is_none() {
            return out;
        }
        let types: Vec<_> = (model.event_sources.iter())
            .filter(|s| !s.expect_each.is_empty() && def.from_source(&s.name))
            .collect();
        for s in &types {
            for fields in s.expected_runs() {
                let run = name(&s.expect_each, &fields);
                out.rows.push(RunRow {
                    name: match types.len() {
                        1 => run,
                        _ => format!("{} {run}", s.name),
                    },
                    source_type: s.name.clone(),
                    by: s.expect_each.clone(),
                    fields,
                    sources: Vec::new(),
                    counts: BTreeMap::new(),
                    out_of_scope: 0,
                });
            }
        }
        for (&s, &n) in numbers {
            let src = &sources[n];
            let run = (out.rows.iter()).position(|r| {
                r.source_type == src.source_type
                    && r.fields.iter().all(|(k, v)| src.fields.get(k) == Some(v))
            });
            if let Some(r) = run {
                out.of.insert(s, r);
                out.rows[r].sources.push(n);
            }
        }
        out.rows.iter_mut().for_each(|r| r.sources.sort_unstable());
        out
    }

    /// Whether `def` judges and accepts a source whose runs the model names.
    pub(super) fn expected_of(model: &Model, def: &EventType) -> bool {
        def.outcome.is_some()
            && (model.event_sources.iter())
                .any(|s| !s.expect_each.is_empty() && def.from_source(&s.name))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The events of `events` that are of each run, looked at once however many runs there are.
    pub(super) fn by_run<'a>(&self, events: &[&'a Ev]) -> Vec<Vec<&'a Ev>> {
        let mut out = vec![Vec::new(); self.rows.len()];
        for &e in events {
            #[cfg(test)]
            crate::growth::step();
            if let Some(&r) = e.source.and_then(|s| self.of.get(&s)) {
                out[r].push(e);
            }
        }
        out
    }

    /// The names of the runs `which`.
    pub(super) fn names(&self, which: &[usize]) -> Vec<String> {
        which.iter().map(|&r| self.rows[r].name.clone()).collect()
    }

    /// The verdict on target `t`, for `items` it links to (none: for itself), from all its
    /// events of the type.
    pub(super) fn judge(
        &self,
        scope: &Scope,
        t: ItemRef,
        items: &[ItemRef],
        events: &[&Ev],
    ) -> (Verdict, InRuns) {
        let whole = verdict_of(events);
        let needed: Vec<usize> = (0..self.rows.len())
            .filter(|&r| scope.rule_of_run(t, items, r).is_none())
            .collect();
        let by_run = self.by_run(events);
        let each: Vec<Verdict> = needed.iter().map(|&r| verdict_of(&by_run[r])).collect();
        let missing = (needed.iter().zip(&each))
            .filter(|(_, v)| **v == Verdict::None)
            .map(|(r, _)| *r)
            .collect();
        // Nothing is expected of it (out of scope of each run): judged by what there is.
        let verdict = if whole == Verdict::Fail || each.iter().all(|v| *v == Verdict::Pass) {
            whole
        } else if each.contains(&Verdict::NotConcluded) {
            Verdict::NotConcluded
        } else if whole == Verdict::Pass {
            Verdict::Partly
        } else {
            whole
        };
        (verdict, InRuns { needed, missing })
    }
}

impl Judged<'_> {
    /// The items target `t` links to with the links of `vias`, obsolete ones aside.
    pub(super) fn judged_items(&self, t: ItemRef, vias: &[external::Via]) -> Vec<ItemRef> {
        let w = &self.world;
        let mut out: Vec<ItemRef> = Vec::new();
        for e in w.edges(t).iter().filter(|e| e.outgoing) {
            if !w.item(e.other).obsolete
                && vias.iter().any(|v| v.meets(t, &w.link(e).link_type))
                && !out.contains(&e.other)
            {
                out.push(e.other);
            }
        }
        out
    }

    /// [`Judged::since`] in the expected runs `needed`: a pass in one of them that is of
    /// another wording is not made good by one in another run. With `x` the link to it, which the
    /// runs may not have had ([`Judged::younger`]).
    pub(super) fn since_in(
        &self,
        runs: &Runs,
        needed: &[usize],
        t: ItemRef,
        x: Option<(ItemRef, &external::Via)>,
        events: &[&Ev],
    ) -> Since {
        let of = |events: &[&Ev]| {
            let mut s = self.since(t, x.map(|x| x.0), events).unwrap_or_default();
            if let Some((x, via)) = x.filter(|_| s.commits.is_empty()) {
                s.younger = self.younger(t, x, via, events);
            }
            s
        };
        if needed.is_empty() {
            return of(events);
        }
        let mut out = Since::default();
        let by_run = runs.by_run(events);
        for &r in needed {
            let since = of(&by_run[r]);
            out.younger = match (out.younger.take(), since.younger) {
                (Some(mut all), Some(y)) => {
                    all.was = all.was.filter(|w| y.was.as_ref() == Some(w));
                    for c in y.commits {
                        if !all.commits.contains(&c) {
                            all.commits.push(c);
                        }
                    }
                    Some(all)
                }
                (a, b) => a.or(b),
            };
            for (list, more) in [
                (&mut out.changed, since.changed),
                (&mut out.commits, since.commits),
            ] {
                for m in more {
                    if !list.contains(&m) {
                        list.push(m);
                    }
                }
            }
        }
        // One doubt is enough: run again, it is of the link too.
        out.younger = out.younger.filter(|_| out.commits.is_empty());
        out
    }

    /// Count in each expected run the targets of `def` by what their events there say, those
    /// without one that a rule excuses apart, and give for [`Scope::count`] the ids of the
    /// latter with the rule.
    pub(super) fn count_runs(
        &self,
        def: &EventType,
        runs: &mut Runs,
        by_target: &BTreeMap<ItemRef, Vec<&Ev>>,
        vias: &[external::Via],
        scope: &Scope,
    ) -> Vec<(String, usize)> {
        let mut excused = BTreeSet::new();
        if runs.is_empty() {
            return Vec::new();
        }
        for t in self.targets_of(def) {
            crate::stop::here();
            let items = self.judged_items(t, vias);
            let events = by_target.get(&t).map_or(&[][..], |e| e);
            for (r, of_run) in runs.by_run(events).iter().enumerate() {
                let v = verdict_of(of_run);
                match scope
                    .rule_of_run(t, &items, r)
                    .filter(|_| v == Verdict::None)
                {
                    Some(rule) => {
                        runs.rows[r].out_of_scope += 1;
                        excused.insert((self.world.item(t).id.clone(), rule));
                    }
                    None => *runs.rows[r].counts.entry(v).or_insert(0) += 1,
                }
            }
        }
        excused.into_iter().collect()
    }

    /// The items `def` may judge as targets, of every project loaded: not obsolete, and no
    /// copy of another.
    pub(super) fn targets_of(&self, def: &EventType) -> Vec<ItemRef> {
        let w = &self.world;
        let mut out = Vec::new();
        for (project, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            for (item, it) in m.project.items.iter().enumerate() {
                let r = ItemRef { project, item };
                if !it.obsolete && !m.graph.is_copy(item) && def.targets_type(&w.type_name(r, 0)) {
                    out.push(r);
                }
            }
        }
        out
    }

    /// The sources read that are of no expected run, since a field that names it has no
    /// value, in words.
    pub(super) fn of_no_run(&self) -> Vec<String> {
        let model = &self.ws.project().model;
        let mut out = Vec::new();
        for def in model.event_sources.iter() {
            for f in def.expect_each.iter().filter_map(|n| def.field(n)) {
                // A required one without a value is an error of its own.
                let n = (self.sources.iter())
                    .filter(|s| s.row.source_type == def.name)
                    .filter(|s| !f.required && !s.row.fields.contains_key(&f.name))
                    .count();
                let (which, them) = match n {
                    0 => continue,
                    1 => ("1 source".to_string(), "its passes count"),
                    n => (format!("{n} sources"), "their passes count"),
                };
                out.push(format!(
                    "{which} of type {} without '{}', which its `expect_each` names: {them} for no expected run",
                    def.name, f.name
                ));
            }
        }
        out
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::path::Path;

    use super::super::{EventsArgs, EventsResult, Status, Verdict, run};
    use crate::api::{Access, Workspace};
    use crate::vcs::testing::{git, has_git};

    /// A model with the event sources `sources` and the rules `rules`.
    pub(in crate::api::events) fn model(dir: &Path, sources: &str, rules: &str) {
        let text = format!(
            concat!(
                "files:\n  - {{name: markdown, tags: hidden}}\n",
                "field_types:\n  - {{name: machine, type: enum, values: [b1, b2]}}\n",
                "items:\n  - name: test\n  - name: req\n",
                "links:\n  - {{name: verifies, from: test, to: req}}\n",
                "event_sources:\n{}",
                "events:\n  - name: result\n    targets: test\n",
                "    fields: [{{name: status, type: {{type: enum, values: [passed, failed, skipped]}}}}]\n",
                "    outcome: {{field: status, pass: [passed], fail: [failed], through: verifies}}\n{}",
            ),
            sources, rules
        );
        std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
    }

    pub(in crate::api::events) const RUN: &str = concat!(
        "  - name: run\n    default_event: result\n    expect_each: machine\n",
        "    fields: [{name: machine, type: machine}, {name: lane, type: string}]\n",
    );
    pub(in crate::api::events) const DESK: &str = "  - {name: desk, default_event: result}\n";

    fn id(kind: char, n: u8) -> String {
        format!("{kind}{n:07x}-0000-4000-8000-00000000000a")
    }

    /// `reqs` requirements `R1`, …, and tests `T1`, … that verify the requirements listed.
    pub(in crate::api::events) fn items(dir: &Path, reqs: u8, tests: &[&[u8]]) {
        let mut text = String::new();
        for r in 1..=reqs {
            text += &format!(
                "<tyr-item id=\"{}\" type=\"req\">\nR{r}\n</tyr-item>\n\n",
                id('a', r)
            );
        }
        for (t, to) in (1..).zip(tests) {
            let links: String = (to.iter())
                .map(|r| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id('a', *r)))
                .collect();
            text += &format!(
                "<tyr-item id=\"{}\" type=\"test\">\nT{t}\n{links}</tyr-item>\n\n",
                id('b', t)
            );
        }
        std::fs::write(dir.join("r.md"), text).unwrap();
    }

    /// The events under each source: its attributes, then a letter for each test, in order
    /// (`p` passed, `f` failed, `s` skipped, `-` none).
    fn log(sources: &[(&str, &str)]) -> String {
        let mut out = String::new();
        for (attrs, tests) in sources {
            out += &format!("<tyr-event-source type={attrs}/>\n");
            for (n, c) in (1..).zip(tests.chars()) {
                let status = match c {
                    'p' => "passed",
                    'f' => "failed",
                    's' => "skipped",
                    _ => continue,
                };
                out += &format!(
                    "<tyr-event target=\"{}\" status=\"{status}\"/>\n",
                    id('b', n)
                );
            }
        }
        out
    }

    pub(in crate::api::events) fn judged(dir: &Path, sources: &[(&str, &str)]) -> EventsResult {
        std::fs::write(dir.join("run.log"), log(sources)).unwrap();
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            strict: true,
            ..Default::default()
        };
        run(&ws, &args).unwrap()
    }

    /// The outcome of the target or the status of the item titled `title`.
    fn outcome(r: &EventsResult, title: &str) -> (Verdict, Vec<String>) {
        let t = (r.types[0].targets.iter()).find(|t| t.item.title == title);
        let t = t.unwrap_or_else(|| panic!("{title}"));
        (t.outcome.unwrap(), t.missing_in.clone())
    }

    fn status(r: &EventsResult, title: &str) -> Status {
        let items = &r.types[0].through[0].items;
        items.iter().find(|i| i.item.title == title).unwrap().status
    }

    pub(in crate::api::events) const B1: &str = "\"run\" machine=\"b1\"";
    pub(in crate::api::events) const B2: &str = "\"run\" machine=\"b2\"";

    /// <tyr-item id="378f3e8c-5b1a-422c-9f12-1be10e4d17ca" type="unittest">
    /// A test passes only when it passed on each machine: with a pass on one it is partly and
    /// names the other; a skip there makes it not concluded, a failure on any fails it, also
    /// beside a pass in the same run, and a pass after a skip in the same run is a pass. A run
    /// whose source holds no event is there with every test missing. The same files in a
    /// model without `expect_each` pass, with no runs and nothing missing.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_result_in_each_run() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        items(dir, 6, &[&[1], &[2], &[3], &[4], &[5], &[6]]);
        let files = [
            (B1, "ppppps"),
            (B2, "p-sffs"),
            (B2, "--p-pp"),
            (B1, "-----p"),
        ];
        model(dir, RUN, "");
        let r = judged(dir, &files);
        let b2 = vec!["b2".to_string()];
        for (n, want, st) in [
            (1, (Verdict::Pass, vec![]), Status::Pass),
            (2, (Verdict::Partly, b2), Status::Partly),
            (3, (Verdict::Pass, vec![]), Status::Pass),
            (4, (Verdict::Fail, vec![]), Status::Fail),
            (5, (Verdict::Fail, vec![]), Status::Fail),
            (6, (Verdict::Pass, vec![]), Status::Pass),
        ] {
            assert_eq!(outcome(&r, &format!("T{n}")), want, "T{n}");
            assert_eq!(status(&r, &format!("R{n}")), st, "R{n}");
        }
        assert!(!r.all_pass && !r.ok);
        let r = judged(dir, &[(B1, "pppppp"), (B2, "s-----")]);
        assert_eq!(outcome(&r, "T1"), (Verdict::NotConcluded, vec![]));
        assert_eq!(outcome(&r, "T2").0, Verdict::Partly);
        let r = judged(dir, &[(B1, "pppppp"), (B2, "")]);
        assert_eq!(r.types[0].runs[1].sources, [1]);
        assert_eq!(r.types[0].runs[1].counts[&Verdict::None], 6);
        assert_eq!(r.types[0].counts[&Verdict::Partly], 6);
        model(dir, &RUN.replace("    expect_each: machine\n", ""), "");
        let r = judged(dir, &[(B1, "pppppp"), (B2, "")]);
        assert!(r.ok && r.types[0].runs.is_empty());
        assert!(!serde_json::json!(r).to_string().contains("missing_in"));
    }

    /// <tyr-item id="ae7501f4-356a-4cbd-9bb0-b983b6d323f6" type="unittest">
    /// Without any event of a type that expects results, its section is there and every test
    /// is missing, so that the files of another type do not pass by themselves; asked for the
    /// other type alone, they do. A failure in a run that a rule excuses, and under a source
    /// type without `expect_each`, fails; a pass under the latter is a result of no run. An
    /// obsolete test is judged by the results it has.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn results_outside_the_runs() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        items(dir, 2, &[&[1], &[2]]);
        let rule = "    out_of_scope:\n      - {items: 'type == \"test\"', sources: 'machine == \"b2\"', reason: No.}\n";
        model(dir, &format!("{RUN}{DESK}"), rule);
        let r = judged(dir, &[(B1, "pp"), (B2, "-f")]);
        assert_eq!(outcome(&r, "T1").0, Verdict::Pass);
        assert_eq!(outcome(&r, "T2").0, Verdict::Fail);
        let r = judged(dir, &[(B1, "pp"), ("\"desk\"", "-f")]);
        assert_eq!(outcome(&r, "T2").0, Verdict::Fail);
        let r = judged(dir, &[(B1, "p-"), ("\"desk\"", "sp")]);
        assert_eq!(outcome(&r, "T1").0, Verdict::Pass);
        assert_eq!(outcome(&r, "T2"), (Verdict::Partly, vec!["b1".to_string()]));

        let other = concat!(
            "  - name: audit\n    sources: desk\n    targets: test\n",
            "    fields: [{name: status, type: string}]\n",
            "    outcome: {field: status, pass: [passed], through: verifies}\n",
        );
        model(
            dir,
            &format!("{RUN}{DESK}")
                .replace("desk, default_event: result", "desk, default_event: audit"),
            other,
        );
        let r = judged(dir, &[("\"desk\"", "pp")]);
        assert_eq!(r.types.len(), 2);
        assert_eq!(r.types[0].without_result.as_ref().unwrap().count, 2);
        assert!(r.types[1].all_pass() && !r.all_pass && !r.ok);
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let audits = EventsArgs {
            paths: vec!["run.log".into()],
            types: vec!["audit".into()],
            strict: true,
            ..Default::default()
        };
        assert!(run(&ws, &audits).unwrap().ok);

        model(dir, RUN, "");
        let text = std::fs::read_to_string(dir.join("r.md")).unwrap();
        let t2 = format!("id=\"{}\"", id('b', 2));
        let text = text.replace(&t2, &format!("{t2} obsolete=\"true\""));
        std::fs::write(dir.join("r.md"), text).unwrap();
        let r = judged(dir, &[(B1, "pp"), (B2, "p-")]);
        assert_eq!(outcome(&r, "T2"), (Verdict::Pass, vec![]));
        assert_eq!(r.types[0].runs[0].counts[&Verdict::Pass], 1, "not counted");
    }

    /// <tyr-item id="fdc28ce7-e92b-4277-8921-55280bb72968" type="unittest">
    /// A rule excuses each run by itself: a requirement out of scope on one machine needs its
    /// test's result on the other alone, while another requirement of that test needs both; a
    /// test excused on one machine and its requirement on the other need none, and are out of
    /// scope, also beside a source of a type without `expect_each`. In a run of several sources
    /// a rule must hold for each of them. A run without a source is asked with its machine alone: a
    /// rule that reads another field does not hold there, whatever it asks of it.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rules_excuse_each_run_by_itself() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        items(dir, 3, &[&[1, 2], &[3], &[2]]);
        let rules = concat!(
            "    out_of_scope:\n",
            "      - {items: 'title in [\"R1\", \"R3\"]', sources: 'machine == \"b2\"', reason: Not there.}\n",
            "      - {items: 'title == \"T2\"', sources: 'machine == \"b1\"', reason: Not here.}\n",
        );
        model(dir, RUN, rules);
        let r = judged(dir, &[(B1, "p-p"), (B2, "--p")]);
        assert_eq!(status(&r, "R1"), Status::Pass);
        assert_eq!(status(&r, "R2"), Status::Partly);
        assert_eq!(status(&r, "R3"), Status::OutOfScope);
        assert_eq!(outcome(&r, "T1"), (Verdict::Partly, vec!["b2".to_string()]));
        assert!(r.types[0].without_result.is_none());
        let runs = &r.types[0].runs;
        assert_eq!((runs[0].out_of_scope, runs[1].out_of_scope), (1, 1));
        let out: Vec<usize> = r.types[0]
            .out_of_scope
            .iter()
            .map(|r| r.items_out)
            .collect();
        assert_eq!(out, [1, 1]);

        // A result of a source that names no machine asks for none of the others.
        model(dir, &format!("{RUN}{DESK}"), rules);
        let r = judged(dir, &[(B1, "p-p"), (B2, "--p"), ("\"desk\"", "p")]);
        assert_eq!(status(&r, "R3"), Status::OutOfScope);
        assert!(r.types[0].without_result.is_none());

        let lanes = "    out_of_scope:\n      - {items: 'type == \"test\"', sources: 'machine == \"b2\" && lane == \"web\"', reason: Web.}\n";
        model(dir, RUN, lanes);
        let web = "\"run\" machine=\"b2\" lane=\"web\"";
        let r = judged(dir, &[(B1, "ppp"), (web, "")]);
        assert!(r.ok, "{:?}", r.types[0].counts);
        let r = judged(dir, &[(B1, "ppp"), (web, ""), (B2, "")]);
        assert_eq!(r.types[0].counts[&Verdict::Partly], 3);
        let r = judged(dir, &[(B1, "ppp")]);
        assert_eq!(r.types[0].counts[&Verdict::Partly], 3, "no lane is known");
        assert!(r.types[0].out_of_scope[0].absent_runs.is_empty());
        // Nor does a rule hold there that a missing value would make true.
        model(dir, RUN, &lanes.replace("lane == ", "lane != "));
        let r = judged(dir, &[(B1, "ppp")]);
        assert_eq!(r.types[0].counts[&Verdict::Partly], 3, "no lane is known");
        assert!(r.types[0].out_of_scope[0].absent_runs.is_empty());
        let r = judged(dir, &[(B1, "ppp"), (B2, "")]);
        assert!(r.ok, "a source read without a lane has none");
        model(dir, RUN, &lanes.replace(" && lane == \"web\"", ""));
        let r = judged(dir, &[(B1, "ppp")]);
        assert!(r.ok);
        assert_eq!(r.types[0].out_of_scope[0].absent_runs, ["b2"]);
    }

    /// <tyr-item id="cf5e8dbf-114d-42f6-89ff-1d0da22b67ea" type="unittest">
    /// Runs of two source types are named with their type, and a bool with its field; a
    /// result is expected in each of them. A source without a value for the field that names
    /// its run is of none, which a note says: its passes count for no run, and its failure
    /// fails.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn runs_of_two_source_types() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        items(dir, 2, &[&[1], &[2]]);
        let rig = "  - {name: rig, default_event: result, expect_each: [winter], fields: [{name: winter, type: bool}]}\n";
        model(dir, &format!("{RUN}{rig}"), "");
        let r = judged(
            dir,
            &[
                (B1, "pp"),
                (B2, "pp"),
                ("\"rig\" winter=\"true\"", "pp"),
                ("\"rig\"", "pf"),
            ],
        );
        let names: Vec<&str> = r.types[0].runs.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            ["run b1", "run b2", "rig winter=false", "rig winter=true"]
        );
        assert_eq!(
            outcome(&r, "T1"),
            (Verdict::Partly, vec!["rig winter=false".to_string()])
        );
        assert_eq!(outcome(&r, "T2").0, Verdict::Fail);
        assert_eq!(
            r.notes[0],
            "1 source of type rig without 'winter', which its `expect_each` names: its passes count for no expected run"
        );
    }

    /// <tyr-item id="36255659-226c-4899-9aed-a06c3289117c" type="unittest">
    /// A pass from before a change is outdated in its own run: made again on one machine only,
    /// the requirement is an outdated pass, and it passes once both ran again.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_outdated_pass_of_one_run() {
        if !has_git() {
            return;
        }
        let d = tempfile::tempdir().unwrap();
        let dir = &crate::store::canonical(d.path()).unwrap();
        items(dir, 1, &[&[1]]);
        let source = RUN.replace(
            "{name: lane, type: string}",
            "{name: commit, type: string, role: commit}",
        );
        model(dir, &source, "");
        let text = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), format!("vcs: git\n{text}")).unwrap();
        std::fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
        let commit = || {
            git(dir, &["add", "-A"]);
            git(dir, &["commit", "-qm", "c"]);
            git(dir, &["rev-parse", "HEAD"]).trim().to_string()
        };
        git(dir, &["init", "-q"]);
        let first = commit();
        let text = std::fs::read_to_string(dir.join("r.md")).unwrap();
        std::fs::write(dir.join("r.md"), text.replace("R1", "R1 in time")).unwrap();
        let last = commit();
        let at = |m: &str, c: &str| format!("{m} commit=\"{c}\"");
        let (a1, a2, b1) = (at(B1, &first), at(B2, &first), at(B1, &last));
        let r = judged(dir, &[(&a1, "p"), (&a2, "p"), (&b1, "p")]);
        assert_eq!(status(&r, "R1 in time"), Status::OutdatedPass);
        let b2 = at(B2, &last);
        let r = judged(dir, &[(&a1, "p"), (&a2, "p"), (&b1, "p"), (&b2, "p")]);
        assert_eq!(status(&r, "R1 in time"), Status::Pass);
    }

    /// <tyr-item id="98fbe54f-db2b-4cc9-aaf6-e65c2d432adc" type="unittest">
    /// Each event is looked at as often for many runs as for few: with one event of a test in
    /// each run, 16 times as many runs take about 16 times the steps, not 256.
    /// <tyr-link type="verifies" target="95ddfce5-9791-4c49-be43-52c034ebf68e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn work_grows_with_the_runs() {
        let steps = |n: usize| {
            let d = tempfile::tempdir().unwrap();
            let dir = d.path();
            items(dir, 3, &[&[1, 2, 3]]);
            model(dir, RUN, "");
            let names: Vec<String> = (1..=n).map(|k| format!("b{k}")).collect();
            let text = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
            let text = text.replace("[b1, b2]", &format!("[{}]", names.join(", ")));
            std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
            let sources: Vec<String> = (names.iter())
                .map(|m| format!("\"run\" machine=\"{m}\""))
                .collect();
            let files: Vec<(&str, &str)> = sources.iter().map(|s| (s.as_str(), "p")).collect();
            let (r, steps) = crate::growth::steps(|| judged(dir, &files));
            assert!(r.ok);
            steps
        };
        let (few, many) = (steps(6), steps(96));
        let ratio = many as f64 / few.max(1) as f64;
        assert!(
            few > 0 && ratio < crate::growth::LIMIT,
            "{few} and {many} steps"
        );
    }
}
