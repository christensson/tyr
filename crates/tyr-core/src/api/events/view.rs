//! `tyr events --query` and `--group-by`: which rows of a run to show, and their counts
//! per value of a field (ADR 0050).
//!
//! It works on the finished result: it takes rows out and counts them. No status, count of
//! the run or verdict is computed here, so none can change with the arguments: a filtered
//! output cannot pass for the whole one.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::{CountGroup, EventsResult, Matching, QueryProblem, Status, scope::judged_projects};
use crate::api::list::combinations;
use crate::api::list::sort::{SortValue, compare_keys};
use crate::api::{ItemSummary, Workspace};
use crate::graph::{ItemRef, World};
use crate::model::{EventType, FieldKind};
use crate::query::{Query, field_refusal_over};
use crate::{Result, bail};

/// The loaded projects whose items the event types `types` (all when empty) judge, and in
/// words those not available.
fn projects(ws: &Workspace, types: &[String]) -> (Vec<usize>, String) {
    let world = ws.snapshot().world();
    let model = &ws.project().model;
    let mut projects: BTreeSet<usize> = BTreeSet::new();
    let mut missing: BTreeSet<&str> = BTreeSet::new();
    let judged = |e: &&EventType| types.is_empty() || types.contains(&e.name);
    for def in model.events.iter().filter(judged) {
        let (loaded, not) = judged_projects(&world, model, def);
        projects.extend(loaded);
        missing.extend(not);
    }
    let missing: Vec<&str> = missing.into_iter().collect();
    let missing = match missing.is_empty() {
        true => String::new(),
        false => format!("; not available, so not looked in: {}", missing.join(", ")),
    };
    (projects.into_iter().collect(), missing)
}

/// The query `q` over the items the event types `types` (all when empty) judge, refused
/// when none of them can match it. Their projects are asked together: a field only one of
/// them has is known.
pub(super) fn compile(ws: &Workspace, types: &[String], q: &str) -> Result<Query> {
    let query = Query::compile(q)?;
    let (projects, missing) = projects(ws, types);
    if let Some(r) = query.refusal_over(&ws.snapshot().world(), &projects, false) {
        bail!(InvalidInput, "{}{missing}", r.for_events());
    }
    Ok(query)
}

/// Refuse a `group_by` field that no item type of the projects judged has.
pub(super) fn check_group_by(ws: &Workspace, types: &[String], fields: &[String]) -> Result<()> {
    if fields.is_empty() {
        return Ok(());
    }
    let (projects, missing) = projects(ws, types);
    let world = ws.snapshot().world();
    let model = &ws.project().model;
    // Asked for the results per machine: that is the table of the expected runs.
    let of_a_source = |f: &str| {
        let judged = |e: &&EventType| types.is_empty() || types.contains(&e.name);
        (model.event_sources.iter())
            .filter(|s| {
                model
                    .events
                    .iter()
                    .filter(judged)
                    .any(|e| e.from_source(&s.name))
            })
            .find(|s| s.field(f).is_some())
    };
    for f in fields.iter().filter(|f| *f != "type") {
        if let Some(s) = of_a_source(f)
            && field_refusal_over(&world, &projects, false, f, None).is_some()
        {
            bail!(
                InvalidInput,
                "'{f}' is a field of the event source {}, not of an item{}",
                s.name,
                match s.expect_each.contains(f) {
                    true => ": the table of its runs, always shown, has the results per run",
                    false =>
                        "; to see the results per run, name in the model's `expect_each` of that source what makes its runs different",
                }
            );
        }
        if let Some(r) = field_refusal_over(&world, &projects, false, f, None) {
            bail!(InvalidInput, "{}{missing}", r.for_events());
        }
    }
    Ok(())
}

/// The item `item` of a result names.
pub(super) fn place(world: &World, item: &ItemSummary) -> Option<ItemRef> {
    let project = match &item.project {
        None => 0,
        Some(id) => world.index_of(id)?,
    };
    let item = *world.member(project)?.graph.by_id.get(&item.id)?;
    Some(ItemRef { project, item })
}

/// Keep of `result` only the items through a link that `query` matches, and the targets it
/// matches or that link to an item it matches; count what matches, and what is left out.
pub(super) fn filter(ws: &Workspace, query: &Query, result: &mut EventsResult) -> Result<()> {
    let world = ws.snapshot().world();
    let at = |item: &ItemSummary| place(&world, item);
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
            let without =
                |i: &super::StatusRow| i.item.project.is_none() && i.status == Status::NoLink;
            if !x.items.iter().any(without) {
                x.may_be_in.clear();
            }
            x.matching = Some(Matching {
                pass_unreviewed: x.items.iter().filter(|i| i.passes_unreviewed()).count(),
                pass_younger: x.items.iter().filter(|i| i.passes_younger()).count(),
                ..Matching::of(x.items.iter().map(|i| Some(i.status)))
            });
            x.left_out += all - x.items.len();
        }
        t.untested = super::beside::untested(&t.runs, &t.through);
        t.linked_since = super::younger::linked_since(&t.through);
        let all = t.targets.len();
        (t.targets)
            .retain(|r| at(&r.item).is_some_and(|r| found.contains(&r) || evidence.contains(&r)));
        t.matching = Some(Matching {
            pass_outdated: t.targets.iter().filter(|r| r.outdated()).count(),
            ..Matching::of(t.targets.iter().map(|r| r.outcome))
        });
        t.left_out += all - t.targets.len();
    }
    result.query_problems = problems;
    result.query = Some(query.source().to_string());
    Ok(())
}

/// With a query, the items out of scope are counted, not listed: nothing of the run speaks
/// of them.
pub(super) fn leave_out_of_scope(result: &mut EventsResult) {
    for x in result.types.iter_mut().flat_map(|t| &mut t.through) {
        let before = x.items.len();
        x.items.retain(|i| i.status != Status::OutOfScope);
        x.left_out += before - x.items.len();
    }
}

/// Count the rows of `result` per value of `fields`: the items through each link by status,
/// and of an event type that goes through none its targets by outcome.
pub(super) fn group(ws: &Workspace, fields: &[String], result: &mut EventsResult) {
    let world = ws.snapshot().world();
    // A field named twice is one column.
    let mut by: Vec<String> = Vec::new();
    for f in fields {
        if !by.contains(f) {
            by.push(f.clone());
        }
    }
    for t in &mut result.types {
        for x in &mut t.through {
            let rows = x.items.iter().map(|i| (&i.item, Some(i.status)));
            (x.groups, x.groups_overlap) = groups(&world, &by, rows);
        }
        if t.through.is_empty() {
            let rows = t.targets.iter().map(|r| (&r.item, r.outcome));
            (t.groups, t.groups_overlap) = groups(&world, &by, rows);
        }
    }
    result.group_by = by;
}

/// The groups of `rows` by the values of `fields`, and whether a row counts in several.
fn groups<'a, K: Ord + Copy>(
    world: &World,
    fields: &[String],
    rows: impl Iterator<Item = (&'a ItemSummary, Option<K>)>,
) -> (Vec<CountGroup<K>>, bool) {
    let mut overlap = false;
    let mut out: BTreeMap<Vec<String>, CountGroup<K>> = BTreeMap::new();
    let mut counted: BTreeSet<(usize, &str)> = BTreeSet::new();
    for (item, k) in rows {
        let mut have = BTreeMap::new();
        if let Some((m, r)) = place(world, item).and_then(|r| Some((world.member(r.project)?, r))) {
            have.clone_from(&m.project.items[r.item].fields);
            counted.insert((r.project, &item.item_type));
        }
        have.insert("type".to_string(), item.item_type.clone().into());
        let combos = combinations(fields, &have);
        overlap |= combos.len() > 1;
        for values in combos {
            let key: Vec<String> = fields.iter().map(|f| values[f].to_string()).collect();
            let g = out.entry(key).or_insert_with(|| CountGroup {
                values,
                count: 0,
                counts: BTreeMap::new(),
            });
            g.count += 1;
            if let Some(k) = k {
                *g.counts.entry(k).or_insert(0) += 1;
            }
        }
    }
    let mut out: Vec<CountGroup<K>> = out.into_values().collect();
    // The values in the order of the types counted, an enum's before any other: another
    // type may give a field of the same name another shape.
    let kinds: Vec<Option<&FieldKind>> = (fields.iter())
        .map(|f| {
            let kinds: Vec<&FieldKind> = (world.members.iter().enumerate())
                .filter_map(|(j, m)| Some((j, m.as_ref()?)))
                .flat_map(|(j, m)| m.project.model.items.iter().map(move |t| (j, t)))
                .filter(|(j, t)| counted.contains(&(*j, t.name.as_str())))
                .filter_map(|(_, t)| Some(&t.field(f)?.kind))
                .collect();
            let an_enum = kinds.iter().find(|k| matches!(k, FieldKind::Enum(_)));
            an_enum.or(kinds.first()).copied()
        })
        .collect();
    let ascending = vec![false; fields.len()];
    let key = |g: &CountGroup<K>| -> Vec<Option<SortValue>> {
        (fields.iter().zip(&kinds))
            .map(|(f, kind)| SortValue::of(*kind, &g.values[f]))
            .collect()
    };
    out.sort_by(|a, b| compare_keys(&key(a), &key(b), &ascending));
    (out, overlap)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::super::{CountGroup, EventsArgs, EventsResult, Status, Verdict, run};
    use crate::api::cases::{case_names, cases_dir, event_paths};
    use crate::api::{Access, Workspace};
    use crate::model::FieldKind;
    use std::collections::BTreeMap;

    /// Every row a filtered result lists is one of the whole result, unchanged, and what it
    /// lists and leaves out is the whole; the rest of the result is equal.
    fn view_of(whole: &EventsResult, part: &EventsResult, name: &str) {
        assert_eq!(part.ok, whole.ok, "{name}");
        let rest = |r: &EventsResult| {
            let mut v = json!(r);
            v.as_object_mut().unwrap().remove("query");
            v.as_object_mut().unwrap().remove("query_problems");
            for t in v["types"].as_array_mut().unwrap() {
                for k in [
                    "targets",
                    "left_out",
                    "matching",
                    "untested",
                    "linked_since",
                ] {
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

    /// <tyr-item id="25673bff-e845-4d12-841f-b9168f37b8ce" type="unittest">
    /// Over the run of every validation case, by `type` and a field of its model, with a
    /// query too: the groups' counts add up to their `count`; they add up to the items of
    /// the run, or that match, unless one has several values, and then to more; every
    /// status there is stands in a group; `ok`, `counts` and the problems stay the same.
    /// <tyr-link type="verifies" target="68952604-f2df-4842-bc6f-02a8360f36e3"></tyr-link>
    /// </tyr-item>
    #[test]
    fn groups_hold_every_item() {
        fn add_up<K: Ord + Copy + std::fmt::Debug>(
            groups: &[CountGroup<K>],
            overlap: bool,
            (count, counts): (usize, &BTreeMap<K, usize>),
            name: &str,
        ) {
            let mut sum: BTreeMap<K, usize> = BTreeMap::new();
            for g in groups {
                let judged: usize = g.counts.values().sum();
                assert!(judged == g.count || counts.is_empty(), "{name}");
                for (k, n) in &g.counts {
                    *sum.entry(*k).or_default() += n;
                }
            }
            let all: usize = groups.iter().map(|g| g.count).sum();
            assert_eq!(all > count, overlap, "{name}: {all} of {count}");
            assert!(all >= count, "{name}: {all} of {count}");
            assert!(
                sum.keys().eq(counts.keys()),
                "{name}: {sum:?} of {counts:?}"
            );
            assert!(counts.iter().all(|(k, n)| sum[k] >= *n), "{name}");
        }
        let (mut seen, mut overlaps) = (0, 0);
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
            let mut fields = vec!["type".to_string()];
            let world = ws.snapshot().world();
            fields.extend(
                (world.members.iter().flatten())
                    .flat_map(|m| m.project.model.items.iter())
                    .flat_map(|t| t.fields.iter())
                    .filter(|f| f.multiple || matches!(f.kind, FieldKind::Enum(_)))
                    .map(|f| f.name.clone())
                    .take(2),
            );
            for query in [None, Some("line > 5".to_string())] {
                let with = |group_by: &[String]| {
                    let args = EventsArgs {
                        paths: paths.clone(),
                        query: query.clone(),
                        group_by: group_by.to_vec(),
                        ..Default::default()
                    };
                    run(&ws, &args).unwrap_or_else(|e| panic!("{name}: {group_by:?}: {e}"))
                };
                let plain = with(&[]);
                for f in &fields {
                    let r = with(std::slice::from_ref(f));
                    let name = format!("{name} by {f}, {query:?}");
                    assert_eq!((r.ok, r.errors), (plain.ok, plain.errors), "{name}");
                    for (t, p) in r.types.iter().zip(&plain.types) {
                        assert_eq!(t.counts, p.counts, "{name}");
                        assert_eq!(t.target_count(), p.target_count(), "{name}");
                        assert!(t.targets.is_empty(), "{name}");
                        if t.through.is_empty() {
                            let of = match &t.matching {
                                Some(m) => (m.count, &m.counts),
                                None => (t.target_count(), &t.counts),
                            };
                            add_up(&t.groups, t.groups_overlap, of, &name);
                        }
                        for (x, y) in t.through.iter().zip(&p.through) {
                            assert_eq!(x.counts, y.counts, "{name}");
                            assert_eq!(x.item_count(), y.item_count(), "{name}");
                            assert!(x.items.is_empty(), "{name}");
                            let of = match &x.matching {
                                Some(m) => (m.count, &m.counts),
                                None => (x.item_count(), &x.counts),
                            };
                            add_up(&x.groups, x.groups_overlap, of, &name);
                            overlaps += usize::from(x.groups_overlap);
                        }
                    }
                    seen += 1;
                }
            }
        }
        assert!(seen > 50 && overlaps > 0, "{seen}, {overlaps}");
    }
}
