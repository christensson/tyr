//! `tyr events --query`: which rows of a run to show (ADR 0050).
//!
//! It works on the finished result and only takes rows out. No status, count or verdict
//! is computed here, so none can change with the query: a filtered output cannot pass for
//! the whole one.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::{EventsResult, Matching, QueryProblem, scope::judged_projects};
use crate::api::{ItemSummary, Workspace};
use crate::graph::ItemRef;
use crate::model::EventType;
use crate::query::Query;
use crate::{Result, bail};

/// The query `q` over the items the event types `types` (all when empty) judge, refused
/// when none of them can match it. Their projects are asked together: a field only one of
/// them has is known.
pub(super) fn compile(ws: &Workspace, types: &[String], q: &str) -> Result<Query> {
    let query = Query::compile(q)?;
    let world = ws.snapshot().world();
    let model = &ws.project().model;
    let judged: Vec<&EventType> = (model.events.iter())
        .filter(|e| types.is_empty() || types.contains(&e.name))
        .collect();
    let mut projects: BTreeSet<usize> = BTreeSet::new();
    let mut missing: BTreeSet<&str> = BTreeSet::new();
    for def in judged {
        let (loaded, not) = judged_projects(&world, model, def);
        projects.extend(loaded);
        missing.extend(not);
    }
    let projects: Vec<usize> = projects.into_iter().collect();
    if let Some(r) = query.refusal_over(&world, &projects, false) {
        let missing = match missing.is_empty() {
            true => String::new(),
            false => format!(
                "; not available, so not looked in: {}",
                (missing.into_iter().collect::<Vec<_>>()).join(", ")
            ),
        };
        bail!(InvalidInput, "{}{missing}", r.for_events());
    }
    Ok(query)
}

/// Show of `result` only the items through a link that `query` matches, but for those out
/// of scope, and the targets it matches or that link to an item it matches; count what
/// matches, and what is not shown.
pub(super) fn filter(ws: &Workspace, query: &Query, result: &mut EventsResult) -> Result<()> {
    let world = ws.snapshot().world();
    let at = |item: &ItemSummary| -> Option<ItemRef> {
        let project = match &item.project {
            None => 0,
            Some(id) => world.index_of(id)?,
        };
        let item = *world.member(project)?.graph.by_id.get(&item.id)?;
        Some(ItemRef { project, item })
    };
    let mut rows: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for t in &result.types {
        let items = t
            .through
            .iter()
            .flat_map(|x| x.items.iter().map(|i| &i.item));
        for r in t
            .targets
            .iter()
            .map(|t| &t.item)
            .chain(items)
            .filter_map(at)
        {
            rows.entry(r.project).or_default().push(r.item);
        }
    }
    // In a run without items the opened project is asked, so that a query that fails whatever
    // it is run on is reported there too.
    if rows.is_empty() {
        rows.insert(0, Vec::new());
    }
    let mut found: HashSet<ItemRef> = HashSet::new();
    let mut problems: Vec<QueryProblem> = Vec::new();
    for (project, mut items) in rows {
        items.sort_unstable();
        items.dedup();
        let Some(m) = world.member(project) else {
            continue;
        };
        let failed = match query.filter_across(&world, project, m.graph, &items) {
            Ok((hits, failed)) => {
                found.extend(hits.into_iter().map(|item| ItemRef { project, item }));
                failed
            }
            Err(e) => Some(e.to_string()),
        };
        problems.extend(failed.map(|error| QueryProblem {
            project: world.ids[project].map(str::to_string),
            error,
        }));
    }
    // It may fail over one project and match in another; nothing found because it failed is
    // no answer, and an answer it failed for part of says so.
    if found.is_empty()
        && let Some(p) = problems.first()
    {
        bail!(InvalidInput, "{}", p.error);
    }
    let matches = |item: &ItemSummary| at(item).is_some_and(|r| found.contains(&r));
    for t in &mut result.types {
        let mut evidence: HashSet<ItemRef> = HashSet::new();
        for x in &mut t.through {
            let all = x.items.len();
            x.items.retain(|i| matches(&i.item));
            for i in &x.items {
                evidence.extend(i.targets.iter().map(|l| l.at));
            }
            x.matching = Some(Matching::of(x.items.iter().map(|i| Some(i.status))));
            // Counted, not listed: nothing of the run speaks of them.
            x.items.retain(|i| i.status != super::Status::OutOfScope);
            x.left_out += all - x.items.len();
        }
        let all = t.targets.len();
        (t.targets)
            .retain(|r| at(&r.item).is_some_and(|r| found.contains(&r) || evidence.contains(&r)));
        t.matching = Some(Matching::of(t.targets.iter().map(|r| r.outcome)));
        t.left_out += all - t.targets.len();
    }
    result.query_problems = problems;
    result.query = Some(query.source().to_string());
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::{EventsArgs, EventsResult, Status, Verdict, run};
    use crate::api::cases::{case_names, cases_dir, event_paths};
    use crate::api::{Access, Workspace};

    /// Every row a filtered result lists is one of the whole result, unchanged, and what it
    /// lists and leaves out is the whole; the rest of the result is equal.
    fn view_of(whole: &EventsResult, part: &EventsResult, name: &str) {
        assert_eq!(part.ok, whole.ok, "{name}");
        let rest = |r: &EventsResult| {
            let mut v = json!(r);
            v.as_object_mut().unwrap().remove("query");
            v.as_object_mut().unwrap().remove("query_problems");
            for t in v["types"].as_array_mut().unwrap() {
                for k in ["targets", "left_out", "matching"] {
                    t.as_object_mut().unwrap().remove(k);
                }
                for x in t["through"].as_array_mut().into_iter().flatten() {
                    for k in ["items", "left_out", "matching"] {
                        x.as_object_mut().unwrap().remove(k);
                    }
                }
            }
            v
        };
        assert_eq!(rest(part), rest(whole), "{name}");
        for (t, p) in whole.types.iter().zip(&part.types) {
            assert_eq!(p.target_count(), t.targets.len(), "{name}");
            assert_eq!(p.all_pass(), t.all_pass(), "{name}");
            let rows: Vec<Value> = t.targets.iter().map(|r| json!(r)).collect();
            assert!(p.targets.iter().all(|r| rows.contains(&json!(r))), "{name}");
            let m = p.matching.as_ref().unwrap();
            assert_eq!(m.count, p.targets.len(), "{name}");
            for (x, y) in t.through.iter().zip(&p.through) {
                assert_eq!(y.item_count(), x.items.len(), "{name}");
                let rows: Vec<Value> = x.items.iter().map(|r| json!(r)).collect();
                assert!(y.items.iter().all(|r| rows.contains(&json!(r))), "{name}");
                let m = y.matching.as_ref().unwrap();
                let out = m.counts.get(&Status::OutOfScope).unwrap_or(&0);
                assert_eq!(m.count, y.items.len() + out, "{name}");
                assert_eq!(m.count, m.counts.values().sum::<usize>(), "{name}");
            }
        }
    }

    /// <tyr-item id="f74a077b-4820-493a-b95f-71c76288c113" type="unittest">
    /// Over the run of every validation case and with several queries, `--strict` too: each
    /// row listed is the row of the whole result, what is listed and what is not add up to
    /// it, and `ok`, `counts`, the rules and the problems are the same; a query and its
    /// negation part the items between them; the rows cut do not change whether all pass.
    /// <tyr-link type="verifies" target="1d1232a2-a929-46ca-b3a5-106e36ca156e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_view_changes_no_judgement() {
        let mut seen = 0;
        for name in case_names() {
            let dir = cases_dir().join(&name);
            let text = std::fs::read_to_string(dir.join("expected.json")).unwrap();
            let expected: Value = serde_json::from_str(&text).unwrap();
            let args: Vec<String> = serde_json::from_value(expected["args"].clone()).unwrap();
            let paths = event_paths(&args);
            let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
                continue;
            };
            if paths.is_empty() {
                continue;
            }
            for strict in [false, true] {
                let with = |query: Option<&str>, summary: bool| {
                    let args = EventsArgs {
                        paths: paths.clone(),
                        strict,
                        summary,
                        query: query.map(str::to_string),
                        ..Default::default()
                    };
                    run(&ws, &args).unwrap_or_else(|e| panic!("{name}: {query:?}: {e}"))
                };
                let whole = with(None, false);
                let count = |q: &str| -> usize {
                    let part = with(Some(q), false);
                    view_of(&whole, &part, &format!("{name}: {q}"));
                    let short = with(Some(q), true);
                    for (a, b) in part.types.iter().zip(&short.types) {
                        assert_eq!(a.target_count(), b.target_count());
                        assert_eq!(a.all_pass(), b.all_pass());
                        assert_eq!(a.matching, b.matching);
                        assert!(b.targets.iter().all(|t| t.outcome != Some(Verdict::Pass)));
                    }
                    (part.types.iter().flat_map(|t| &t.through))
                        .map(|x| x.matching.as_ref().unwrap().count)
                        .sum()
                };
                let all = count("true");
                assert_eq!(count("false"), 0);
                for q in ["line > 5", "id.endsWith(\"1\")", "size(links) > 0"] {
                    assert_eq!(count(q) + count(&format!("!({q})")), all, "{name}: {q}");
                }
                seen += 1;
            }
        }
        assert!(seen > 20, "{seen}");
    }
}
