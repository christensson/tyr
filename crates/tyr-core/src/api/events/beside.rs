//! What stands beside a pass and changes nothing of it: the expected runs in which a rule
//! excuses every test of an item that the run is meant to judge (ADR 0046, 0055).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::runs::Runs;
use super::scope::Scope;
use super::words::qualified;
use super::{Ev, RunRow, Status, Through, Untested};
use crate::graph::ItemRef;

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
        // The runs each target has a result in.
        let has: HashMap<ItemRef, HashSet<usize>> = (events.iter())
            .map(|(&t, ev)| {
                let by_run = self.by_run(ev);
                let some = (0..by_run.len()).filter(|&r| !by_run[r].is_empty());
                (t, some.collect())
            })
            .collect();
        let mut targets: BTreeMap<ItemRef, BTreeMap<ItemRef, String>> = BTreeMap::new();
        for i in through.iter().flat_map(|x| &x.items) {
            let of = targets.entry(i.at).or_default();
            of.extend(i.targets.iter().map(|l| (l.at, l.name.clone())));
        }
        for i in through.iter_mut().flat_map(|x| &mut x.items) {
            if !matches!(i.status, Status::Pass | Status::OutdatedPass) {
                continue;
            }
            crate::stop::here();
            let all = &targets[&i.at];
            for (r, run) in self.rows.iter().enumerate() {
                let excused: Option<BTreeSet<usize>> = (all.keys())
                    .map(|t| match has.get(t).is_some_and(|runs| runs.contains(&r)) {
                        true => None,
                        false => scope.rule_of_target(*t, i.at, r),
                    })
                    .collect();
                if let Some(rules) = excused {
                    i.untested_in.push(run.name.clone());
                    i.untested_by.push((all.values().cloned().collect(), rules));
                }
            }
        }
    }
}

/// The rows of `through` that name runs they have no test in, by run: the runs that leave out
/// the same items together, in the order of the runs.
pub(super) fn untested(rows: &[RunRow], through: &[Through]) -> Vec<Untested> {
    const SHOWN: usize = 3;
    type By<'a> = &'a (Vec<String>, BTreeSet<usize>);
    let mut runs: Vec<(&str, BTreeMap<(String, ItemRef), By>)> = (rows.iter())
        .map(|r| (r.name.as_str(), BTreeMap::new()))
        .collect();
    for i in through.iter().flat_map(|x| &x.items) {
        for (run, by) in i.untested_in.iter().zip(&i.untested_by) {
            if let Some((_, items)) = runs.iter_mut().find(|(r, _)| r == run) {
                items.insert((qualified(&i.item), i.at), by);
            }
        }
    }
    runs.retain(|(_, items)| !items.is_empty());
    let mut out: Vec<(Vec<String>, BTreeMap<(String, ItemRef), Vec<By>>)> = Vec::new();
    for (run, items) in runs {
        match (out.iter_mut()).find(|(_, of)| of.keys().eq(items.keys())) {
            Some((names, of)) => {
                names.push(run.to_string());
                (of.values_mut().zip(items.into_values())).for_each(|(all, by)| all.push(by));
            }
            None => out.push((
                vec![run.to_string()],
                items.into_iter().map(|(k, by)| (k, vec![by])).collect(),
            )),
        }
    }
    (out.into_iter())
        .map(|(runs, items)| Untested {
            runs,
            count: items.len(),
            items: items.keys().take(SHOWN).map(|k| k.0.clone()).collect(),
            by: (items.len() == 1).then(|| {
                let by = || items.values().flatten();
                let rules = by().flat_map(|b| b.1.iter().copied()).collect();
                (by().next().map_or(Vec::new(), |b| b.0.clone()), rules)
            }),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::runs::tests::{B1, B2, DESK, RUN, items, judged, model};
    use super::super::words::untested_lines;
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
    /// expected there, where the test has a result all the same, for an item that does not pass,
    /// and without `expect_each`.
    /// <tyr-link type="verifies" target="30416584-546b-4777-94a3-f03c79d294b1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_run_without_a_test_is_named() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path();
        let t1 = rules(&[("\"T1\"", "b2")]);
        let line = "no test in b2: a0000001 (b0000001 is out of scope there by rule (a)); if it holds for b2, it is not verified there";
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
            "by rules (a), (b)); if it holds for one of them, it is not verified there"
        ));
    }
}
