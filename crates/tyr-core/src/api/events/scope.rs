//! What a run is not meant to judge: an event type's `out_of_scope` rules applied to the
//! sources read (ADR 0046).
//!
//! An item is out of scope in a run when at least one source the event type accepts was
//! read and, for every such source, some rule's `items` matches the item and its
//! `sources` holds for the source. A rule only removes an expectation: what it does with
//! an item's status is in `Judged::through`.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value;

use super::{ScopeRule, SourceRow};
use crate::graph::{ItemRef, World};
use crate::model::{EventType, Model, split_qualified};
use crate::query::{Query, ValueExpr};

/// The rules of one event type in one run.
pub(super) struct Scope {
    /// The items out of scope, each with the first rule that excuses it for a source.
    excused: HashMap<ItemRef, usize>,
    /// The rules as the result shows them.
    pub(super) rules: Vec<ScopeRule>,
}

impl Scope {
    /// No rule: nothing is out of scope.
    pub(super) fn none() -> Scope {
        Scope {
            excused: HashMap::new(),
            rules: Vec::new(),
        }
    }

    /// The rules of `def` over the items of `world` that it judges, for `sources`: the
    /// sources read that `def` accepts, by their numbers in the section.
    pub(super) fn new(
        world: &World,
        model: &Model,
        def: &EventType,
        sources: &[(usize, &SourceRow)],
    ) -> Scope {
        if def.out_of_scope.is_empty() {
            return Scope::none();
        }
        let members = judged_projects(world, model, def);
        let mut matched: Vec<HashSet<ItemRef>> = Vec::new();
        let mut holds: Vec<Vec<bool>> = Vec::new();
        for rule in &def.out_of_scope {
            matched.push(matching(world, &members, &rule.items));
            holds.push(match &rule.sources {
                None => vec![true; sources.len()],
                Some(x) => holding(model, x, sources),
            });
        }
        let mut excused: HashMap<ItemRef, usize> = HashMap::new();
        if !sources.is_empty() {
            let candidates: BTreeSet<ItemRef> = matched.iter().flatten().copied().collect();
            for x in candidates {
                let every = (0..sources.len())
                    .all(|s| (0..matched.len()).any(|r| holds[r][s] && matched[r].contains(&x)));
                let first = (0..matched.len())
                    .find(|&r| matched[r].contains(&x) && holds[r].iter().any(|h| *h));
                if every && let Some(r) = first {
                    excused.insert(x, r);
                }
            }
        }
        let rules = (def.out_of_scope.iter().enumerate())
            .map(|(r, rule)| ScopeRule {
                items: rule.items.clone(),
                sources: rule.sources.clone(),
                reason: rule.reason.clone(),
                applies_to: (sources.iter().enumerate())
                    .filter(|(s, _)| holds[r][*s])
                    .map(|(_, (n, _))| *n)
                    .collect(),
                // Counted once the statuses are known: `Scope::count`.
                items_out: 0,
            })
            .collect();
        Scope { excused, rules }
    }

    /// The rule that puts `x` out of scope, if one does.
    pub(super) fn rule(&self, x: ItemRef) -> Option<usize> {
        self.excused.get(&x).copied()
    }

    /// Each rule's `items_out`: the targets it puts out of scope that have no event (in
    /// `judged`, by id, those that do are judged as always), and the items whose status
    /// it made `out of scope` (`statuses`: their ids with their own rule).
    pub(super) fn count(
        &mut self,
        world: &World,
        def: &EventType,
        judged: &HashSet<ItemRef>,
        statuses: &[(String, usize)],
    ) {
        let mut out: Vec<BTreeSet<String>> = vec![BTreeSet::new(); self.rules.len()];
        for (&x, &r) in &self.excused {
            let item = world.item(x);
            let target = def.targets_type(&world.type_name(x, 0));
            if target && !item.obsolete && !judged.contains(&x) {
                out[r].insert(item.id.clone());
            }
        }
        for (id, r) in statuses {
            out[*r].insert(id.clone());
        }
        for (rule, ids) in self.rules.iter_mut().zip(out) {
            rule.items_out = ids.len();
        }
    }
}

/// The loaded projects whose items `def` judges: the opened one, those its targets are
/// in, and those its `through` links reach.
fn judged_projects(world: &World, model: &Model, def: &EventType) -> Vec<usize> {
    let mut ids: BTreeSet<&str> = BTreeSet::new();
    let through = def.outcome.iter().flat_map(|o| o.through.iter());
    let reach = (model.links.iter())
        .filter(|l| {
            def.outcome
                .as_ref()
                .is_some_and(|o| o.through.contains(&l.name))
        })
        .flat_map(|l| l.to.iter());
    for t in def.targets.iter().chain(through).chain(reach) {
        if let Some((p, _)) = split_qualified(t) {
            ids.insert(p);
        }
    }
    (0..world.members.len())
        .filter(|&k| k == 0 || world.ids[k].is_some_and(|id| ids.contains(id)))
        .filter(|&k| world.member(k).is_some())
        .collect()
}

/// The items of `members` that the query `items` matches, obsolete ones and copies
/// aside. A query that fails over a project matches nothing there: the items stay in
/// scope, the safe side.
fn matching(world: &World, members: &[usize], items: &str) -> HashSet<ItemRef> {
    let Ok(q) = Query::compile(items) else {
        return HashSet::new();
    };
    let mut out = HashSet::new();
    for &k in members {
        let Some(m) = world.member(k) else { continue };
        let candidates: Vec<usize> = (0..m.project.items.len())
            .filter(|&i| !m.project.items[i].obsolete && !m.graph.is_copy(i))
            .collect();
        if let Ok(found) = q.filter(world, k, m.graph, &candidates) {
            out.extend(found.into_iter().map(|item| ItemRef { project: k, item }));
        }
    }
    out
}

/// Whether the expression `x` holds for each source: true only when it gives `true`. A
/// field a source does not have is `null` (`[]` for a field its type has several values
/// of); an expression that fails holds for no source, the safe side.
fn holding(model: &Model, x: &str, sources: &[(usize, &SourceRow)]) -> Vec<bool> {
    let Ok(expr) = ValueExpr::compile(x, false) else {
        return vec![false; sources.len()];
    };
    (sources.iter())
        .map(|(_, row)| {
            let def = model.event_source(&row.source_type);
            let get = |name: &str| -> Option<Value> {
                if name == "type" {
                    return Some(Value::String(row.source_type.clone()));
                }
                Some(match row.fields.get(name) {
                    Some(v) => v.clone(),
                    None if def.and_then(|d| d.field(name)).is_some_and(|f| f.multiple) => {
                        Value::Array(Vec::new())
                    }
                    None => Value::Null,
                })
            };
            matches!(expr.eval(&get), Ok(Some(Value::Bool(true))))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{EventsArgs, EventsResult, Status, Verdict, run};
    use crate::api::{Access, Workspace};

    const MODEL: &str = concat!(
        "id: demo/main\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "externals:\n  - {id: demo/ext, path: ../ext}\n",
        "field_types:\n",
        "  - {name: verdict, type: enum, values: [passed, failed]}\n",
        "  - {name: system, type: enum, values: [linux, windows]}\n",
        "items:\n  - name: test\n    fields: [{name: runs_on, type: system, multiple: true}]\n",
        "  - name: req\n",
        "links:\n  - {name: verifies, from: test, to: [req, demo/ext:req]}\n",
        "event_sources:\n",
        "  - {name: run, default_event: result, fields: [{name: system, type: system}]}\n",
        "  - {name: bench, default_event: result, fields: [{name: lane, type: string}]}\n",
        "  - {name: unused}\n",
        "events:\n  - name: result\n    sources: [run, bench]\n",
        "    targets: [test, demo/ext:test]\n",
        "    fields: [{name: status, type: verdict}]\n",
        "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        "    out_of_scope:\n",
        "      - items: 'size(runs_on) > 0 && !(\"windows\" in runs_on)'\n",
        "        sources: 'system == \"windows\" || lane == \"web\"'\n",
        "        reason: The test needs a Unix system.\n",
        "      - items: 'type == \"req\" && title == \"R6\"'\n",
        "        reason: Not for this variant.\n",
    );

    const EXT: &str = concat!(
        "id: demo/ext\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "field_types:\n  - {name: system, type: enum, values: [linux, windows]}\n",
        "items:\n  - name: test\n    fields: [{name: runs_on, type: system, multiple: true}]\n",
        "  - name: req\n",
        "links:\n  - {name: verifies, from: test, to: req}\n",
    );

    fn id(n: u8) -> String {
        format!("{n:08x}-0000-4000-8000-00000000000a")
    }

    /// Items of a project: tests (number, its `runs_on`, the requirements it verifies)
    /// and requirements (number).
    fn items(tests: &[(u8, &str, &[u8])], reqs: &[u8]) -> String {
        let mut text = String::new();
        for r in reqs {
            text += &format!(
                "<tyr-item id=\"{}\" type=\"req\">\nR{r}\n</tyr-item>\n\n",
                id(*r)
            );
        }
        for (t, on, to) in tests {
            let links: String = (to.iter())
                .map(|r| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(*r)))
                .collect();
            let on = match on.is_empty() {
                true => String::new(),
                false => format!(" runs_on=\"{on}\""),
            };
            text += &format!(
                "<tyr-item id=\"{}\" type=\"test\"{on}>\nT{t}\n{links}</tyr-item>\n\n",
                id(*t)
            );
        }
        text
    }

    fn event(t: u8, status: &str) -> String {
        format!("<tyr-event target=\"{}\" status=\"{status}\"/>\n", id(t))
    }

    fn judge(dir: &Path, log: &str, strict: bool, summary: bool) -> EventsResult {
        std::fs::write(dir.join("run.log"), log).unwrap();
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            strict,
            summary,
            ..Default::default()
        };
        run(&ws, &args).unwrap()
    }

    /// Each item through `verifies` with its status, its own rule and the rules of its
    /// targets out of scope, by title.
    fn statuses(r: &EventsResult) -> Vec<(String, Status, Option<usize>, Vec<usize>)> {
        let mut out: Vec<_> = (r.types[0].through[0].items.iter())
            .map(|i| {
                let rules = i.targets.iter().filter_map(|t| t.out_of_scope).collect();
                (i.item.title.clone(), i.status, i.out_of_scope, rules)
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// <tyr-item id="9a4d2b7e-6c1f-4e83-b5a9-0d7e3c8f1b62" type="unittest">
    /// An `out_of_scope` rule puts a test out of scope only when it holds for every source
    /// read of a type the event type accepts: a requirement whose only test is out of
    /// scope without an event is out of scope through it, one whose own rule matches it
    /// too; a test out of scope that failed fails, and its requirement; a passed test
    /// beside one out of scope passes the requirement; a test no rule names stays none; a
    /// field a source lacks is `null`; a second source no rule holds for, or none read,
    /// puts everything back in scope; the rule reaches an external project's items;
    /// `--strict` accepts out of scope, `summary` leaves it out, and each rule says which
    /// sources it held for and how many items it put out of scope.
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// <tyr-link type="verifies" target="a96df003-4b06-4a93-8c92-0d5d607a7f2d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn out_of_scope() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, ext) = (top.join("main"), top.join("ext"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        std::fs::write(ext.join("tyr-model.yaml"), EXT).unwrap();
        std::fs::write(
            ext.join("e.md"),
            items(&[(0x17, "linux", &[0x07])], &[0x07]),
        )
        .unwrap();
        let tests: &[(u8, &str, &[u8])] = &[
            (0x11, "linux", &[0x01]),
            (0x12, "linux", &[0x02]),
            (0x13, "", &[0x03]),
            (0x14, "linux", &[0x03]),
            (0x15, "", &[0x05]),
            (0x16, "", &[0x06]),
        ];
        let reqs = [0x01, 0x02, 0x03, 0x05, 0x06];
        std::fs::write(dir.join("r.md"), items(tests, &reqs)).unwrap();
        let windows = "<tyr-event-source type=\"run\" system=\"windows\"/>\n";
        let log = [windows, &event(0x12, "failed"), &event(0x13, "passed")].concat();
        let r = judge(&dir, &log, false, false);
        let s = |t: &str, st: Status, own: Option<usize>, by: &[usize]| {
            (t.to_string(), st, own, by.to_vec())
        };
        assert_eq!(
            statuses(&r),
            [
                s("R1", Status::OutOfScope, None, &[0]),
                s("R2", Status::Fail, None, &[]),
                s("R3", Status::Pass, None, &[0]),
                s("R5", Status::None, None, &[]),
                s("R6", Status::OutOfScope, Some(1), &[]),
                s("R7", Status::OutOfScope, None, &[0]),
            ]
        );
        let t = &r.types[0];
        let failed = t.targets.iter().find(|x| x.item.title == "T18").unwrap();
        assert_eq!(failed.outcome, Some(Verdict::Fail), "a failure stands");
        let rules: Vec<(Vec<usize>, usize)> = (t.out_of_scope.iter())
            .map(|x| (x.applies_to.clone(), x.items_out))
            .collect();
        // (a): T17, T20 and the external T23 without an event (T18 failed: judged); (b): R6.
        assert_eq!(rules, [(vec![0], 3), (vec![0], 1)]);
        // A field a source lacks is `null`, not an error: `lane != "web"` holds for a run.
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let row = super::SourceRow {
            file: "run.log".into(),
            line: 1,
            source_type: "run".into(),
            fields: Default::default(),
        };
        let model = &ws.project().model;
        assert_eq!(
            super::holding(model, "lane != \"web\"", &[(0, &row)]),
            [true]
        );
        assert_eq!(
            super::holding(model, "lane == \"web\"", &[(0, &row)]),
            [false]
        );
        // With R6's test failed: fail, never out of scope.
        let failed6 = [windows, &event(0x16, "failed")].concat();
        let r6 = judge(&dir, &failed6, false, false);
        let six = statuses(&r6);
        let row = six.iter().find(|x| x.0 == "R6").unwrap();
        assert_eq!(
            (row.1, row.2),
            (Status::Fail, None),
            "no rule beside a failure"
        );
        assert_eq!(r6.types[0].out_of_scope[1].items_out, 0);
        // A source without `system` (the other accepted type): `null`, so the rule holds
        // only through `lane`; a bench in the web lane is excused as Windows is.
        let web = "<tyr-event-source type=\"bench\" lane=\"web\"/>\n";
        let both = [windows, web, &event(0x13, "passed")].concat();
        let r2 = judge(&dir, &both, false, false);
        assert_eq!(r2.types[0].out_of_scope[0].applies_to, [0, 1]);
        assert_eq!(statuses(&r2)[0].1, Status::OutOfScope, "R1");
        // A Linux run beside the Windows one: no rule holds for it, so T17 is back in
        // scope and R1 has no result (the union).
        let linux = "<tyr-event-source type=\"run\" system=\"linux\"/>\n";
        let union = [windows, linux, &event(0x13, "passed")].concat();
        let r3 = judge(&dir, &union, false, false);
        // The Linux source has the event, so it is [1]; the Windows one follows as [2].
        assert_eq!(r3.types[0].out_of_scope[0].applies_to, [1]);
        assert_eq!(r3.types[0].out_of_scope[0].items_out, 0);
        let u = statuses(&r3);
        assert_eq!((u[0].1, u[2].1), (Status::None, Status::Partly), "R1, R3");
        // Only a source the type does not accept: nothing is out of scope.
        let unused = [
            "<tyr-event-source type=\"unused\"/>\n",
            &event(0x13, "passed").replace("<tyr-event ", "<tyr-event type=\"result\" "),
        ]
        .concat();
        let r4 = judge(&dir, &unused, false, false);
        assert!(r4.types[0].out_of_scope.iter().all(|x| x.items_out == 0));
        assert_eq!(statuses(&r4)[0].1, Status::None, "R1");
        // --strict: only pass and out of scope is ok; one none is not.
        let passing = [
            windows,
            &event(0x13, "passed"),
            &event(0x12, "passed"),
            &event(0x15, "passed"),
        ]
        .concat();
        assert!(judge(&dir, &passing, true, false).ok);
        let short = [windows, &event(0x13, "passed"), &event(0x12, "passed")].concat();
        assert!(!judge(&dir, &short, true, false).ok, "R5 none");
        // `summary` leaves out what is out of scope, as what passes.
        let summed = judge(&dir, &passing, true, true);
        let x = &summed.types[0].through[0];
        assert_eq!((x.items.len(), x.left_out), (0, 6));
        assert_eq!(x.counts[&Status::OutOfScope], 3);
    }
}
