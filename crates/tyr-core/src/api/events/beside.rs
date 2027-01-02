//! What stands beside a pass and changes nothing of it: the expected runs in which a rule
//! excuses every test of an item that the run is meant to judge (ADR 0046, 0055), and a failed
//! test that links to the item with a link that says nothing of its status.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::external::Via;
use super::runs::{Runs, verdict_of};
use super::scope::Scope;
use super::words::qualified;
use super::{Beside, Ev, Judged, RunRow, Status, StatusRow, Through, Untested, Verdict};
use crate::graph::{ItemRef, WorldEdge};

impl Runs {
    /// Name in the rows of `through` that pass the expected runs in which no result was
    /// expected of any target that links to the item, by whichever link, though no rule says
    /// so of the item. A result that came all the same is one.
    pub(super) fn name_untested(
        &self,
        through: &mut [Through],
        events: &BTreeMap<ItemRef, Vec<&Ev>>,
        scope: &Scope,
    ) {
        if self.rows.is_empty() || scope.rules.is_empty() {
            return;
        }
        // The runs each target passed or failed in: one skipped says nothing of the item.
        let has: HashMap<ItemRef, HashSet<usize>> = (events.iter())
            .map(|(&t, ev)| {
                let by_run = self.by_run(ev);
                let some = (0..by_run.len())
                    .filter(|&r| matches!(verdict_of(&by_run[r]), Verdict::Pass | Verdict::Fail));
                (t, some.collect())
            })
            .collect();
        let mut targets: BTreeMap<ItemRef, BTreeSet<ItemRef>> = BTreeMap::new();
        for i in through.iter().flat_map(|x| &x.items) {
            let of = targets.entry(i.at).or_default();
            of.extend(i.targets.iter().map(|l| l.at));
        }
        for i in through.iter_mut().flat_map(|x| &mut x.items) {
            if !matches!(i.status, Status::Pass | Status::OutdatedPass) {
                continue;
            }
            crate::stop::here();
            let all = &targets[&i.at];
            for (r, run) in self.rows.iter().enumerate() {
                let excused: Option<BTreeSet<usize>> = (all.iter())
                    .map(|t| match has.get(t).is_some_and(|runs| runs.contains(&r)) {
                        true => None,
                        false => scope.rule_of_target(*t, i.at, r),
                    })
                    .collect();
                if let Some(rules) = excused {
                    i.untested_in.push(run.name.clone());
                    i.untested_by.push(rules);
                }
            }
        }
    }
}

impl Judged<'_> {
    /// Name in the rows of `through` the targets that failed and link to the item, but with
    /// none of the links of `vias`.
    pub(super) fn name_beside(
        &self,
        through: &mut [Through],
        outcomes: &HashMap<ItemRef, Option<Verdict>>,
        vias: &[Via],
    ) {
        let w = &self.world;
        let mut of: HashMap<ItemRef, Vec<Beside>> = HashMap::new();
        let failed = (outcomes.iter())
            .filter(|(_, v)| **v == Some(Verdict::Fail))
            .map(|(&t, _)| t)
            .filter(|&t| !w.item(t).obsolete);
        for t in failed {
            let edges = w.edges(t);
            let edges = || edges.iter().filter(|e| e.outgoing);
            let counts = |e: &WorldEdge| vias.iter().any(|v| v.meets(t, &w.link(e).link_type));
            let counted: HashSet<ItemRef> =
                edges().filter(|e| counts(e)).map(|e| e.other).collect();
            for e in edges().filter(|e| !counted.contains(&e.other)) {
                let b = Beside {
                    name: self.name(t),
                    id: w.item(t).id.clone(),
                    link: w.link(e).link_type.clone(),
                    outcome: Verdict::Fail,
                };
                of.entry(e.other).or_default().push(b);
            }
        }
        for i in through.iter_mut().flat_map(|x| &mut x.items) {
            if let Some(found) = of.get(&i.at) {
                i.beside.clone_from(found);
                (i.beside)
                    .sort_by(|a, b| (&a.link, &a.name, &a.id).cmp(&(&b.link, &b.name, &b.id)));
            }
        }
    }
}

/// The rows of `through` that name runs they have no test in, by run: the runs that leave out
/// the same items together, in the order of the runs.
pub(super) fn untested(rows: &[RunRow], through: &[Through]) -> Vec<Untested> {
    const SHOWN: usize = 3;
    // Each item once, by name, with its rows: one for each link it is reached by.
    let mut items: BTreeMap<(String, ItemRef), Vec<&StatusRow>> = BTreeMap::new();
    for i in through.iter().flat_map(|x| &x.items) {
        if !i.untested_in.is_empty() {
            (items.entry((qualified(&i.item), i.at)).or_default()).push(i);
        }
    }
    let of: HashMap<&str, usize> = (rows.iter().enumerate())
        .map(|(r, run)| (run.name.as_str(), r))
        .collect();
    // Of each run the items by their place in `items`, and the rules that excuse their targets.
    let mut runs: Vec<BTreeMap<usize, &BTreeSet<usize>>> = vec![BTreeMap::new(); rows.len()];
    for (n, i) in (items.values().enumerate()).flat_map(|(n, of)| of.iter().map(move |i| (n, i))) {
        for (run, rules) in i.untested_in.iter().zip(&i.untested_by) {
            if let Some(&r) = of.get(run.as_str()) {
                runs[r].insert(n, rules);
            }
        }
    }
    let mut together: Vec<Vec<usize>> = Vec::new();
    for r in (0..runs.len()).filter(|&r| !runs[r].is_empty()) {
        match (together.iter_mut()).find(|t| runs[t[0]].keys().eq(runs[r].keys())) {
            Some(t) => t.push(r),
            None => together.push(vec![r]),
        }
    }
    let names: Vec<&String> = items.keys().map(|k| &k.0).collect();
    let by = |t: &[usize]| {
        let (n, _) = runs[t[0]].first_key_value()?;
        let (&(_, at), _) = items.iter().nth(*n)?;
        let targets: BTreeSet<&String> = (through.iter().flat_map(|x| &x.items))
            .filter(|i| i.at == at)
            .flat_map(|i| i.targets.iter().map(|l| &l.name))
            .collect();
        let rules =
            (t.iter().filter_map(|&r| runs[r].get(n))).flat_map(|rules| rules.iter().copied());
        Some((targets.into_iter().cloned().collect(), rules.collect()))
    };
    (together.iter())
        .map(|t| Untested {
            runs: t.iter().map(|&r| rows[r].name.clone()).collect(),
            count: runs[t[0]].len(),
            items: (runs[t[0]].keys().take(SHOWN))
                .map(|&n| names[n].clone())
                .collect(),
            by: by(t).filter(|_| runs[t[0]].len() == 1),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::runs::tests::{B1, B2, DESK, RUN, items, judged, model};
    use super::super::words::{beside_words, untested_lines};
    use super::super::{EventsArgs, EventsResult, Status, run};
    use crate::api::{Access, Workspace};

    /// The lines of `r`, whose verdict the gaps leave as it is.
    fn lines(r: &EventsResult) -> Vec<String> {
        assert!(r.ok && r.all_pass);
        untested_lines(&r.types[0])
    }

    /// The model's `out_of_scope` with a rule on each of `rules`: the titles and the machine.
    fn rules(rules: &[(&str, &str)]) -> String {
        let one = |(titles, machine): &(&str, &str)| {
            format!(
                "      - {{items: 'title in [{titles}]', sources: 'machine == \"{machine}\"', reason: No.}}\n"
            )
        };
        format!(
            "    out_of_scope:\n{}",
            rules.iter().map(one).collect::<String>()
        )
    }

    /// <tyr-item id="0d5be7b5-28a9-4bfc-a65d-8f7f26e0c7f1" type="unittest">
    /// An item whose only test a rule excuses on one machine passes, and that machine is named
    /// with the test and the rule, also when no file came from it, and beside a source of a type
    /// without `expect_each`. Nothing is said where a rule excuses the item itself, where another test is
    /// expected there, where the test passed all the same (skipped, it is named), for an item that does not pass,
    /// and without `expect_each`.
    /// <tyr-link type="verifies" target="30416584-546b-4777-94a3-f03c79d294b1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_run_without_a_test_is_named() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let t1 = rules(&[("\"T1\"", "b2")]);
        let line = "no test in b2: a0000001 (b0000001 is out of scope there by rule (a)); if it holds for b2, it is not verified there by these results";
        items(dir, 1, &[&[1]]);
        model(dir, RUN, &t1);
        for log in [&[(B1, "p"), (B2, "")][..], &[(B1, "p")]] {
            let r = judged(dir, log);
            assert_eq!(lines(&r), [line]);
            assert_eq!(r.types[0].through[0].items[0].untested_in, ["b2"]);
        }
        model(dir, &format!("{RUN}{DESK}"), &t1);
        let desk = [(B1, "p"), ("\"desk\"", "p")];
        assert_eq!(lines(&judged(dir, &desk)), [line]);

        model(dir, RUN, &rules(&[("\"T1\"", "b2"), ("\"R1\"", "b2")]));
        assert!(lines(&judged(dir, &[(B1, "p")])).is_empty());
        model(dir, &RUN.replace("    expect_each: machine\n", ""), &t1);
        assert!(lines(&judged(dir, &[(B1, "p")])).is_empty());

        // A result that the rule did not expect, which only the gate's warning is about.
        model(dir, RUN, &t1);
        // One skipped there is none.
        assert_eq!(lines(&judged(dir, &[(B1, "p"), (B2, "s")])), [line]);
        let r = judged(dir, &[(B1, "p"), (B2, "p")]);
        assert!(r.warnings == 1 && r.types[0].untested.is_empty());
        let r = judged(dir, &[(B1, "f")]);
        assert_eq!(r.types[0].through[0].items[0].status, Status::Fail);
        assert!(r.types[0].untested.is_empty());

        items(dir, 1, &[&[1], &[1]]);
        assert!(lines(&judged(dir, &[(B1, "pp"), (B2, "-p")])).is_empty());
        // Both excused there, by two rules.
        model(dir, RUN, &rules(&[("\"T1\"", "b2"), ("\"T2\"", "b2")]));
        assert_eq!(
            lines(&judged(dir, &[(B1, "pp")])),
            [line
                .replace("b0000001 is", "b0000001, b0000002 are")
                .replace("rule (a)", "rules (a), (b)")]
        );
    }

    /// <tyr-item id="83ba8dd6-2dbf-4a90-a8b9-b46d70a7f3d5" type="unittest">
    /// Runs that leave out the same items stand in one line, others in their own, which names
    /// three of the items and counts the rest; a query leaves the line of the items it matches,
    /// and the summary, which lists no pass, has every line.
    /// <tyr-link type="verifies" target="30416584-546b-4777-94a3-f03c79d294b1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_line_does_not_grow_with_the_items() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        items(dir, 5, &[&[1, 2, 3, 4, 5]]);
        let both = rules(&[("\"T1\"", "b2"), ("\"T1\"", "b3"), ("\"R5\"", "b3")]);
        let of = |rules: &str| {
            model(dir, RUN, rules);
            let text = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
            let text = text.replace("[b1, b2]", "[b1, b2, b3]");
            std::fs::write(dir.join("tyr-model.yaml"), text).unwrap();
            judged(dir, &[(B1, "p")])
        };
        let all = of(&both.replace("\"R5\"", "\"none\""));
        let names: Vec<String> = all.types[0].untested[0].items.clone();
        assert_eq!(names.len(), 3);
        let of_five = format!(
            "5 items, {} and 2 more, as their tests are out of scope there",
            names.join(", ")
        );
        assert_eq!(lines(&all), [format!("no test in b2, b3: {of_five}")]);
        let apart = of(&both);
        assert_eq!(lines(&apart).len(), 2);
        assert_eq!(lines(&apart)[0], format!("no test in b2: {of_five}"));
        assert!(lines(&apart)[1].starts_with("no test in b3: 4 items, "));

        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            strict: true,
            summary: true,
            ..Default::default()
        };
        let short = run(&ws, &args).unwrap();
        assert!(short.types[0].through[0].items.is_empty());
        assert_eq!(lines(&short), lines(&apart));
        let query = Some("title == \"R1\"".to_string());
        let one = lines(&run(&ws, &EventsArgs { query, ..args }).unwrap());
        assert_eq!(one.len(), 1);
        assert!(
            one[0].starts_with("no test in b2, b3: a0000001 (b0000001 is out"),
            "{one:?}"
        );
        assert!(one[0].ends_with(
            "by rules (a), (b)); if it holds for one of them, it is not verified there by these results"
        ));
    }

    /// <tyr-item id="c7a7b3b1-6f0e-4b3b-b7a5-5b1b5f5a9d21" type="unittest">
    /// At a requirement that passes stands a failed test that links to it with another link, more
    /// than five of them counted, and at no requirement it links to with both links, nor of a test that
    /// is obsolete, passed or has no result. A rule that matches a requirement with a result is said at
    /// it and counts it once, at a failed one likewise, and one not concluded stays so; beside one
    /// out of scope it is not said twice. No status, count or verdict changes.
    /// <tyr-link type="verifies" target="4300d3e3-59ad-4dc7-8ad8-dee6dc1cf063"></tyr-link>
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_stands_beside_a_pass() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let words = |r: &EventsResult| -> Vec<(Status, String)> {
            let mut all: Vec<_> = (r.types[0].through[0].items.iter())
                .map(|i| (i.item.title.clone(), i.status, beside_words(i).join("; ")))
                .collect();
            all.sort();
            all.into_iter().map(|(_, s, w)| (s, w)).collect()
        };
        items(dir, 2, &[&[1, 2], &[1], &[1], &[1]]);
        let file = dir.join("r.md");
        let text = std::fs::read_to_string(&file).unwrap();
        let (reqs, tests) = text.split_once("<tyr-item id=\"b0000002").unwrap();
        let part = tests.replace("\"verifies\"", "\"verifies_part\"");
        let text = format!("{reqs}<tyr-item id=\"b0000002{part}");
        std::fs::write(&file, &text).unwrap();
        let of = |rules: &str| {
            model(dir, RUN, rules);
            let m = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
            let m = m.replace(
                "to: req}\n",
                "to: req}\n  - {name: verifies_part, from: test, to: req}\n",
            );
            std::fs::write(
                dir.join("tyr-model.yaml"),
                m.replace("    expect_each: machine\n", ""),
            )
            .unwrap();
        };
        of("");
        let none = (Status::Pass, String::new());
        let r = judged(dir, &[(B1, "pfp-")]);
        let failed = (Status::Pass, "b0000002 fail (verifies_part)".to_string());
        assert_eq!(words(&r), [failed, none.clone()]);
        assert_eq!(
            words(&judged(dir, &[(B1, "psp-")])),
            [none.clone(), none.clone()]
        );
        // With both links it is one of those that give the status.
        let both = "\"verifies_part\" target=\"a0000001-0000-4000-8000-00000000000a\"/>\n";
        let verifies = both.replace("_part", "");
        let twice = text.replacen(both, &format!("{both}<tyr-link type={verifies}"), 1);
        assert_ne!(twice, text);
        std::fs::write(&file, twice).unwrap();
        assert_eq!(
            words(&judged(dir, &[(B1, "pf--")]))[0],
            (Status::Fail, String::new())
        );
        let id = "id=\"b0000002-0000-4000-8000-00000000000a\"";
        std::fs::write(&file, text.replace(id, &format!("{id} obsolete=\"true\""))).unwrap();
        assert_eq!(words(&judged(dir, &[(B1, "pf--")]))[0], none);

        std::fs::write(&file, &text).unwrap();
        of("    out_of_scope:\n      - {items: 'title == \"R1\"', reason: Later.}\n");
        let by = |s, w: &str| (s, format!("{w}out of scope (a), judged by its result"));
        let r = judged(dir, &[(B1, "pf--")]);
        assert_eq!(
            words(&r)[0],
            by(Status::Pass, "b0000002 fail (verifies_part); ")
        );
        let rule = &r.types[0].out_of_scope[0];
        assert_eq!((rule.items_out, rule.judged, r.warnings), (0, 1, 0));
        assert_eq!(
            words(&judged(dir, &[(B1, "f---")]))[0],
            by(Status::Fail, "")
        );
        // Skipped, it is not concluded, which no rule excuses.
        assert_eq!(
            words(&judged(dir, &[(B1, "s---")]))[0],
            by(Status::NotConcluded, "")
        );
        let r = judged(dir, &[(B1, "--p-")]);
        assert_eq!(words(&r)[0], (Status::OutOfScope, String::new()));
        assert_eq!(r.types[0].out_of_scope[0].judged, 0);

        let tests: Vec<&[u8]> = vec![&[1]; 9];
        items(dir, 1, &tests);
        let text = std::fs::read_to_string(&file).unwrap();
        let (reqs, rest) = text.split_once("<tyr-item id=\"b0000002").unwrap();
        let rest = rest.replace("\"verifies\"", "\"verifies_part\"");
        std::fs::write(&file, format!("{reqs}<tyr-item id=\"b0000002{rest}")).unwrap();
        of("");
        let said = &words(&judged(dir, &[(B1, "pffffffff")]))[0].1;
        assert!(
            said.ends_with("b0000006 and 3 more fail (verifies_part)"),
            "{said}"
        );
    }
}
