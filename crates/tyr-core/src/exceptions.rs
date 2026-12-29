//! Which items a link requirement's exceptions excuse (ADR 0049). The only place that
//! decides it: `check`, `coverage`, `info`, `report`, both UIs and `tyr events` ask here.
//!
//! An item is excepted by the first exception whose query is true for it. A query that is
//! false, fails or reads a field the item has no value for excepts nothing, so that what
//! nobody named still needs the link.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::graph::{ItemRef, World};
use crate::model::trace::Obligation;
use crate::model::{Exception, ItemType, LinkRule, Model, split_qualified};
use crate::query::Query;

/// The items excepted, each with its exception's place in the requirement's list, and what
/// is wrong with the exceptions, each named by its letter.
#[derive(Debug, Default)]
pub struct Excepted {
    pub by: HashMap<ItemRef, usize>,
    pub problems: Vec<(usize, String)>,
}

/// Which of `subjects` the exceptions of a requirement excuse. A query that fails on an
/// item does not except it, whatever the other subjects are, and says so in `problems`.
pub fn excepted(w: &World, except: &[Exception], subjects: &[ItemRef]) -> Excepted {
    let mut out = Excepted::default();
    if except.is_empty() {
        return out;
    }
    let mut left: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for r in subjects {
        left.entry(r.project).or_default().push(r.item);
    }
    for (n, x) in except.iter().enumerate() {
        let q = match Query::compile(&x.items) {
            Ok(q) => q,
            Err(e) => {
                out.problems.push((n, e.to_string()));
                continue;
            }
        };
        let mut refused = false;
        for (&k, items) in &mut left {
            let Some(m) = w.member(k) else { continue };
            if items.is_empty() {
                continue;
            }
            match q.filter_with_values(w, k, m.graph, items) {
                Ok((found, problem)) => {
                    out.problems.extend(problem.map(|p| (n, p)));
                    for &i in &found {
                        out.by.insert(
                            ItemRef {
                                project: k,
                                item: i,
                            },
                            n,
                        );
                    }
                    let found: BTreeSet<usize> = found.into_iter().collect();
                    items.retain(|i| !found.contains(i));
                }
                Err(e) => {
                    refused |= crate::query::no_answer(&e);
                    out.problems.push((n, e.to_string()));
                }
            }
        }
        // Refused for its steps in one project, it excuses nothing in the others either.
        if refused {
            out.by.retain(|r, by| {
                let kept = *by != n;
                if !kept {
                    left.entry(r.project).or_default().push(r.item);
                }
                kept
            });
        }
    }
    out
}

/// What is wrong with the exceptions of `model`, the opened project's: names and values
/// that the types of other projects lack (the model could not tell when it was read), and
/// queries that fail. Each with the rule and requirement it is about.
pub fn problems(w: &World) -> Vec<String> {
    let model = &w.own().project.model;
    let mut out = Vec::new();
    for rule in &model.links {
        for incoming in [true, false] {
            let except = rule.exceptions(incoming);
            if except.is_empty() {
                continue;
            }
            let mut found = named_wrong(w, model, rule, incoming);
            for (n, p) in excepted(w, except, &subjects(w, 0, rule, incoming)).problems {
                if !found.iter().any(|(k, _)| *k == n) {
                    found.push((n, p));
                }
            }
            found.sort();
            out.extend(found.into_iter().map(|(n, p)| {
                format!(
                    "links '{}': {}: except ({}): items: {p}",
                    rule.name,
                    if incoming {
                        "require_incoming"
                    } else {
                        "require_outgoing"
                    },
                    crate::api::events::letter(n)
                )
            }));
        }
    }
    out
}

/// How many items the exceptions of `rule`, of the opened project, excuse that `before` in
/// their place would not, and how many `before` would excuse that they do not, over the
/// items as they are; else why they cannot be counted: a query of either names what they do
/// not have or fails, or a project of theirs is not available.
pub fn moved(
    w: &World,
    rule: &LinkRule,
    incoming: bool,
    before: &[Exception],
) -> std::result::Result<(usize, usize), &'static str> {
    let model = &w.own().project.model;
    let ends = if incoming { &rule.to } else { &rule.from };
    let away = |t: &String| {
        split_qualified(t).is_some_and(|(p, _)| w.index_of(p).and_then(|k| w.member(k)).is_none())
    };
    if ends.iter().any(away) {
        return Err("a project of theirs is not available");
    }
    let about = subjects(w, 0, rule, incoming);
    let items = |except: &[Exception]| {
        let found = excepted(w, except, &about);
        (found.problems.is_empty() && mistakes(w, model, rule, incoming, except).is_empty())
            .then(|| found.by.into_keys().collect::<BTreeSet<ItemRef>>())
    };
    let fails = "a query cannot be answered over them";
    let then = items(before).ok_or(fails)?;
    let now = items(rule.exceptions(incoming)).ok_or(fails)?;
    Ok((now.difference(&then).count(), then.difference(&now).count()))
}

/// The mistakes in the exceptions of a rule with subjects in other projects, when all of
/// those are loaded.
fn named_wrong(w: &World, model: &Model, rule: &LinkRule, incoming: bool) -> Vec<(usize, String)> {
    let ends = if incoming { &rule.to } else { &rule.from };
    if !ends.iter().any(|t| split_qualified(t).is_some()) {
        return Vec::new();
    }
    mistakes(w, model, rule, incoming, rule.exceptions(incoming))
}

/// The queries of `except` that name what no item of the types `rule` is about has, when
/// all of these types' projects are loaded.
fn mistakes(
    w: &World,
    model: &Model,
    rule: &LinkRule,
    incoming: bool,
    except: &[Exception],
) -> Vec<(usize, String)> {
    let ends = if incoming { &rule.to } else { &rule.from };
    let mut types: Vec<&ItemType> = Vec::new();
    let mut docs: Vec<&ItemType> = Vec::new();
    let mut known: Vec<&str> = Vec::new();
    // Without types named, the rule is about all of this project's.
    if ends.is_empty() {
        types.extend(&model.items);
        docs.push(&model.documents);
        known.extend(model.items.iter().map(|i| i.name.as_str()));
    }
    for t in ends {
        let (m, ty) = match split_qualified(t) {
            None => (model, t.as_str()),
            Some((p, ty)) => match w.index_of(p).and_then(|k| w.member(k)) {
                Some(m) => (&m.project.model, ty),
                None => return Vec::new(),
            },
        };
        types.extend(m.items.iter().filter(|i| ty == "*" || i.name == ty));
        docs.push(&m.documents);
        for i in &m.items {
            if !known.contains(&i.name.as_str()) {
                known.push(&i.name);
            }
        }
    }
    // A type that is not there is reported on its own.
    if types.is_empty() {
        return Vec::new();
    }
    (except.iter().enumerate())
        .filter_map(|(n, x)| {
            let q = Query::compile(&x.items).ok()?;
            let wrong = (q.mistake(&types, &docs)).or_else(|| q.unknown_type(&known))?;
            Some((n, wrong))
        })
        .collect()
}

/// The items a requirement of a rule of project `k` is about, in it and the projects its
/// model lists: neither obsolete nor the copy of another.
fn subjects(w: &World, k: usize, rule: &LinkRule, incoming: bool) -> Vec<ItemRef> {
    let listed = crate::users::Listed::of(w, k);
    let mut out = Vec::new();
    for (p, m) in w.members.iter().enumerate() {
        let Some(m) = m else { continue };
        if p != k && !(incoming && listed.sees(p)) {
            continue;
        }
        for (i, it) in m.project.items.iter().enumerate() {
            let r = ItemRef {
                project: p,
                item: i,
            };
            if !it.obsolete && !m.graph.is_copy(i) && is_about(w, k, rule, incoming, r) {
                out.push(r);
            }
        }
    }
    out
}

/// Whether the requirement of `rule`, of project `k`, is about item `r`.
fn is_about(w: &World, k: usize, rule: &LinkRule, incoming: bool, r: ItemRef) -> bool {
    let known = |t: &str| {
        w.member(r.project)
            .is_some_and(|m| m.project.model.item_type(t).is_some())
    };
    let ty = w.type_name(r, k);
    known(&w.item(r).item_type)
        && match incoming {
            true => rule.allows_to(&ty),
            false => r.project == k && rule.allows_from(&ty),
        }
}

/// An exception that excuses an item from a link: the rule, whether of its links from other
/// items (`require_incoming`) or to them, and the exception.
pub struct Excuse<'a> {
    pub rule: &'a LinkRule,
    pub incoming: bool,
    pub exception: &'a Exception,
}

/// Every exception that is true for item `r`, each asked on its own, in the models of the
/// projects `sees` names.
pub fn excusing<'a>(w: &World<'a>, r: ItemRef, sees: &dyn Fn(usize) -> bool) -> Vec<Excuse<'a>> {
    let mut out = Vec::new();
    for (k, m) in w.members.iter().enumerate() {
        let Some(m) = m.as_ref().filter(|_| sees(k)) else {
            continue;
        };
        for rule in &m.project.model.links {
            for incoming in [true, false] {
                let except = rule.exceptions(incoming);
                if except.is_empty() || !is_about(w, k, rule, incoming, r) {
                    continue;
                }
                for x in except {
                    if !excepted(w, std::slice::from_ref(x), &[r]).by.is_empty() {
                        out.push(Excuse {
                            rule,
                            incoming,
                            exception: x,
                        });
                    }
                }
            }
        }
    }
    out
}

/// The exceptions that say an item needs no link `name` from another: those of every
/// `require_incoming` of project `k` that the link meets.
#[derive(Default)]
pub struct Incoming<'a> {
    /// The exceptions of all of them, in the model's order.
    pub exceptions: Vec<&'a Exception>,
    by: HashMap<ItemRef, usize>,
}

impl<'a> Incoming<'a> {
    /// Over the items `without` the link. An item is excepted when at least one
    /// requirement is about it and every one that is excepts it.
    pub fn new(w: &World<'a>, k: usize, name: &str, without: &[ItemRef]) -> Incoming<'a> {
        let mut out = Incoming {
            exceptions: Vec::new(),
            by: HashMap::new(),
        };
        let Some(m) = w.member(k) else { return out };
        let mut needed: BTreeSet<ItemRef> = BTreeSet::new();
        for rule in &m.project.model.links {
            let except = &rule.incoming_except;
            let meets = rule.name == name || rule.incoming_any_of.iter().any(|a| a == name);
            // `severity: off` leaves a rule with exceptions only: they count here.
            if !meets || (rule.require_incoming.is_none() && except.is_empty()) {
                continue;
            }
            let about: Vec<ItemRef> = (without.iter().copied())
                .filter(|&r| is_about(w, k, rule, true, r))
                .collect();
            let by = excepted(w, except, &about).by;
            for r in about {
                match by.get(&r) {
                    Some(n) => {
                        out.by.entry(r).or_insert(out.exceptions.len() + n);
                    }
                    None => {
                        needed.insert(r);
                    }
                }
            }
            out.exceptions.extend(except);
        }
        out.by.retain(|r, _| !needed.contains(r));
        out
    }

    /// The exception of item `r` (its place in `exceptions`), when it needs no link.
    pub fn of(&self, r: ItemRef) -> Option<usize> {
        self.by.get(&r).copied()
    }
}

/// [`Obligation::uncovered_query`] without the items the exceptions excuse. An item without
/// a value for a field an exception reads is kept: nearly always it still needs the link,
/// and where the query is true without the value (`a == "x" || b == "y"`) it is listed
/// though excepted. So are the items of an exception that reads the item's document, whose
/// unset lists a query cannot tell, or that fails on some item (`failing`, places in the
/// list): the query may list more items than coverage counts, for its exceptions never fewer.
pub fn uncovered_query(model: &Model, o: &Obligation, failing: &[usize]) -> Option<String> {
    let mut q = o.uncovered_query()?;
    for (n, x) in o.exceptions.iter().enumerate() {
        if failing.contains(&n) {
            continue;
        }
        let Ok(query) = Query::compile(&x.items) else {
            continue;
        };
        let reads = query.reads_of();
        if reads.names.contains("doc") {
            continue;
        }
        let mut parts: Vec<String> = Vec::new();
        for f in reads.fields().collect::<BTreeSet<_>>() {
            let name = serde_json::Value::from(f.as_str());
            parts.push(format!("!({name} in fields)"));
            if (model.items.iter()).any(|t| t.field(f).is_some_and(|f| f.multiple)) {
                parts.push(format!("size(fields[{name}]) == 0"));
            }
        }
        // A comment at the end of the query must not take the parenthesis with it.
        let end = if x.items.contains("//") { "\n" } else { "" };
        parts.push(format!("!({}{end})", x.items.trim()));
        q.push_str(&format!(" && ({})", parts.join(" || ")));
    }
    Some(q)
}

#[cfg(test)]
mod tests {
    use super::uncovered_query;
    use crate::api::coverage::{CoverageArgs, run as coverage};
    use crate::api::list::{ListArgs, list};
    use crate::api::{Access, Workspace};
    use crate::model::Exception;

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// Requirements of every kind of value (their attributes), none linked but the first.
    const REQS: [&str; 9] = [
        "verified_by=\"test\"",
        "verified_by=\"test\"",
        "verified_by=\"review\"",
        "verified_by=\"none\" rationale=\"A heading.\"",
        "verified_by=\"none\"",
        "",
        "kinds=\"review\"",
        "kinds=\"review, test\"",
        "verified_by=\"review\" obsolete=\"true\"",
    ];

    fn project(severity: &str) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let model = concat!(
            "files:\n",
            "  - {name: markdown, tags: hidden}\n",
            "items:\n",
            "  - name: req\n",
            "    fields:\n",
            "      - {name: verified_by, type: {type: enum, values: [test, review, none]}}\n",
            "      - {name: rationale, type: string}\n",
            "      - {name: kinds, type: {type: enum, values: [test, review]}, multiple: true}\n",
            "  - name: test\n",
            "links:\n",
            "  - name: verifies\n",
            "    from: test\n",
            "    to: req\n",
            "    require_incoming:\n",
            "      severity: SEVERITY\n",
            "      except:\n",
            "        - {items: 'verified_by == \"review\"', reason: Reviewed.}\n",
            "        - {items: 'verified_by == \"none\" && size(rationale) > 0', reason: Not applicable.}\n",
            "        - {items: '!(\"test\" in kinds)', reason: No test among its kinds.}\n",
            "event_sources:\n",
            "  - {name: run, default_event: result}\n",
            "events:\n",
            "  - name: result\n",
            "    targets: test\n",
            "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        )
        .replace("SEVERITY", severity);
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let mut text = String::new();
        for (n, attributes) in REQS.iter().enumerate() {
            text.push_str(&format!(
                "<tyr-item id=\"{}\" type=\"req\" {attributes}>\nText.\n</tyr-item>\n\n",
                id(n + 1)
            ));
        }
        text.push_str(&format!(
            "<tyr-item id=\"{}\" type=\"test\">\nText.\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
            id(99),
            id(1)
        ));
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let log = format!(
            "<tyr-event-source type=\"run\"/>\n<tyr-event target=\"{}\" status=\"passed\"/>\n",
            id(99)
        );
        std::fs::write(d.path().join("run.log"), log).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        (d, ws)
    }

    /// The items `tyr events` gives `status` through the link.
    fn in_run(ws: &Workspace, status: &str) -> Vec<String> {
        let args = serde_json::json!({"paths": ["run.log"]});
        let r = crate::api::events::run(ws, &serde_json::from_value(args).unwrap()).unwrap();
        let v = serde_json::to_value(r).unwrap();
        let mut out: Vec<String> = (v["types"][0]["through"][0]["items"].as_array().unwrap())
            .iter()
            .filter(|i| i["status"] == status)
            .map(|i| i["item"]["id"].as_str().unwrap().to_string())
            .collect();
        out.sort();
        out
    }

    /// <tyr-item id="8bacae06-a205-4885-a1a2-4c7d2549990d" type="unittest">
    /// Over requirements with every kind of value, those `check` reports, the gaps of
    /// `coverage` and of `report`, `no link` in `events` and what the rule's query lists
    /// are the same items; an item without a value, or with a list that is not set, is one
    /// of them.
    /// <tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"></tyr-link>
    /// <tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_reader_agrees() {
        let (_d, mut ws) = project("warn");
        // To be tested, not applicable without a rationale, nothing said, both kinds.
        let want = [2, 5, 6, 8].map(id);
        let check = crate::api::check::run(&mut ws, &Default::default()).unwrap();
        let mut found: Vec<String> = (check.diagnostics.iter().flatten())
            .filter(|d| d.code.as_str() == "missing-incoming-link")
            .filter_map(|d| d.item.clone())
            .collect();
        found.sort();
        let full = |short: &String| want.iter().any(|w| w.starts_with(short.as_str()));
        assert!(
            found.len() == want.len() && found.iter().all(full),
            "{found:?}"
        );
        let cov = coverage(&ws, &CoverageArgs::default()).unwrap();
        let rule = &cov.rules[0];
        let mut gaps: Vec<String> = rule.uncovered.iter().map(|i| i.id.clone()).collect();
        gaps.sort();
        assert_eq!(gaps, want);
        assert_eq!((rule.covered, rule.total, rule.excepted()), (1, 5, 3));
        assert_eq!(in_run(&ws, "no_link"), want);
        assert_eq!(in_run(&ws, "no_link_needed"), [3, 4, 7].map(id));
        let report = crate::api::report::report(&ws, &Default::default()).unwrap();
        let v = serde_json::to_value(report).unwrap();
        assert_eq!(v["verdict"]["coverage"]["gaps"], 4);
        assert_eq!(v["verdict"]["coverage"]["excepted"], 3);

        // The rule's query finds the same, also the items without a value.
        let found = list(
            &ws,
            &ListArgs {
                query: rule.uncovered_query.clone(),
                ..ListArgs::default()
            },
        )
        .unwrap();
        let mut ids: Vec<String> = (found.items.iter()).map(|i| i.summary.id.clone()).collect();
        ids.sort();
        assert_eq!(ids, want);
    }

    /// <tyr-item id="2ce47902-e402-43eb-8487-511f187cec62" type="unittest">
    /// The query for a rule's items without the link leaves out an exception that cannot
    /// run and copes with a comment at a query's end: it may list an excepted item, never
    /// hide a gap.
    /// <tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_rules_query_never_hides_a_gap() {
        let (_d, ws) = project("warn");
        let model = &ws.project().model;
        let mut o = model.obligations().remove(0);
        let exception = |items: &str| Exception {
            items: items.into(),
            reason: "Why.".into(),
        };
        o.exceptions = vec![
            exception("verified_by == \"review\" // read, not run"),
            exception("verified_by"),
        ];
        let query = uncovered_query(model, &o, &[1]);
        let args = ListArgs {
            query,
            ..ListArgs::default()
        };
        let found = list(&ws, &args).unwrap();
        let ids: Vec<String> = (found.items.iter()).map(|i| i.summary.id.clone()).collect();
        assert_eq!(ids, [2, 4, 5, 6, 7, 8].map(id));
    }

    /// <tyr-item id="2546cf75-4cbd-4083-a01c-a632e78c6054" type="unittest">
    /// With `severity: off` no link is missing and no rule is measured, and `events` gives
    /// the same items `no link` and `no link needed`.
    /// <tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"></tyr-link>
    /// <tyr-link type="verifies" target="5d967953-a031-400b-a490-1960e7a52997"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_not_required_keeps_its_exceptions() {
        let (_d, mut ws) = project("off");
        let check = crate::api::check::run(&mut ws, &Default::default()).unwrap();
        let none = check.diagnostics.iter().flatten().next().is_none();
        assert!(none, "{:?}", check.diagnostics);
        assert!((coverage(&ws, &CoverageArgs::default()).unwrap().rules).is_empty());
        assert_eq!(in_run(&ws, "no_link"), [2, 5, 6, 8].map(id));
        assert_eq!(in_run(&ws, "no_link_needed"), [3, 4, 7].map(id));
    }
}
