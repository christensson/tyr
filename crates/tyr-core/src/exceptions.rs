//! Which items a link requirement's exceptions excuse (ADR 0049). The only place that
//! decides it: `check`, `coverage`, `info`, `report`, both UIs and `tyr events` ask here.
//!
//! An item is excepted by the first exception whose query is true for it. A query that is
//! false, fails or reads a field the item has no value for excepts nothing, so that what
//! nobody named still needs the link.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::api::events::scope::{asked_for_keys, never};
use crate::diagnostic::{Code, Severity};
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

/// Which of `subjects` the exceptions `except` of a requirement excuse: that of the rule, of
/// project `k`, for links from other items (`true`) or to them. A query that fails on an
/// item does not except it, whatever the other subjects are, and one that asks for what cannot
/// be excepts none; both are in `problems`.
pub fn excepted(
    w: &World,
    (k, rule, incoming): (usize, &LinkRule, bool),
    except: &[Exception],
    subjects: &[ItemRef],
) -> Excepted {
    let mut out = Excepted::default();
    if except.is_empty() {
        return out;
    }
    let mut left: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for r in subjects {
        left.entry(r.project).or_default().push(r.item);
    }
    let mistakes = mistakes(w, k, rule, incoming, except);
    for (n, x) in except.iter().enumerate() {
        if let Some((_, _, m)) = mistakes.iter().find(|(i, ..)| *i == n) {
            out.problems.push((n, m.clone()));
            continue;
        }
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
                    out.problems.extend(problem.map(|p| (n, p.message)));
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

/// What is wrong with the exceptions of the opened project's model: those that ask for what
/// cannot be, that fail, or that name a key no item has. Each with the rule and requirement it
/// is about.
pub fn problems(w: &World) -> Vec<(Severity, Code, String)> {
    let model = &w.own().project.model;
    let mut out = Vec::new();
    for rule in &model.links {
        for incoming in [true, false] {
            let except = rule.exceptions(incoming);
            if except.is_empty() {
                continue;
            }
            let mut found: Vec<(usize, Severity, Code, String)> =
                (mistakes(w, 0, rule, incoming, except).into_iter())
                    .map(|(n, severity, m)| (n, severity, Code::InvalidQuery, m))
                    .collect();
            let about = subjects(w, 0, rule, incoming);
            for (n, p) in excepted(w, (0, rule, incoming), except, &about).problems {
                if !found.iter().any(|f| f.0 == n) {
                    found.push((n, Severity::Error, Code::InvalidQuery, p));
                }
            }
            let (projects, missing) = projects(w, 0, rule, incoming);
            let asked = asked_for_keys(w, &projects, !missing.is_empty(), rule.taken);
            for (n, x) in except.iter().enumerate() {
                if let Some(ks) = &asked
                    && !found.iter().any(|f| f.0 == n)
                    && let Ok(q) = Query::compile(&x.items)
                    && let Some(m) = q.key_gone(w, ks)
                {
                    found.push((n, Severity::Warning, Code::UnknownKey, m));
                }
            }
            found.sort_by(|a, b| (a.0, &a.3).cmp(&(b.0, &b.3)));
            out.extend(found.into_iter().map(|(n, severity, code, p)| {
                let m = format!(
                    "links '{}': {}: except ({}): items: {p}",
                    rule.name,
                    if incoming {
                        "require_incoming"
                    } else {
                        "require_outgoing"
                    },
                    crate::api::events::letter(n)
                );
                (severity, code, m)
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
    if !projects(w, 0, rule, incoming).1.is_empty() {
        return Err("a project of theirs is not available");
    }
    let about = subjects(w, 0, rule, incoming);
    let items = |except: &[Exception]| {
        let found = excepted(w, (0, rule, incoming), except, &about);
        (found.problems.is_empty()).then(|| found.by.into_keys().collect::<BTreeSet<ItemRef>>())
    };
    let fails = "a query cannot be answered over them";
    let then = items(before).ok_or(fails)?;
    let now = items(rule.exceptions(incoming)).ok_or(fails)?;
    Ok((now.difference(&then).count(), then.difference(&now).count()))
}

/// The projects of the types that the requirement of `rule`, of project `k`, is about: those
/// that are loaded, and the ids of the others.
fn projects<'a>(
    w: &World,
    k: usize,
    rule: &'a LinkRule,
    incoming: bool,
) -> (Vec<usize>, Vec<&'a str>) {
    let ends = if incoming { &rule.to } else { &rule.from };
    let (mut loaded, mut missing) = (Vec::new(), Vec::new());
    if ends.is_empty() || ends.iter().any(|t| split_qualified(t).is_none()) {
        loaded.push(k);
    }
    for (p, _) in ends.iter().filter_map(|t| split_qualified(t)) {
        match w.index_of(p).filter(|&j| w.member(j).is_some()) {
            Some(j) if !loaded.contains(&j) => loaded.push(j),
            None if !missing.contains(&p) => missing.push(p),
            _ => {}
        }
    }
    (loaded, missing)
}

/// The queries of `except` that ask for what no item of the types `rule`, of project `k`, is
/// about can have, with how bad that is; of names and values only when all of these types'
/// projects are loaded.
fn mistakes(
    w: &World,
    k: usize,
    rule: &LinkRule,
    incoming: bool,
    except: &[Exception],
) -> Vec<(usize, Severity, String)> {
    let Some(own) = w.member(k).filter(|_| !except.is_empty()) else {
        return Vec::new();
    };
    let model = &own.project.model;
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
    let (ks, missing) = projects(w, k, rule, incoming);
    for t in ends {
        let (m, ty) = match split_qualified(t) {
            None => (model, t.as_str()),
            Some((p, ty)) => match w.index_of(p).and_then(|k| w.member(k)) {
                Some(m) => (&m.project.model, ty),
                None => continue,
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
    // A type that is not there is reported on its own, and so is a project.
    if !missing.is_empty() {
        types.clear();
        docs.clear();
    }
    (except.iter().enumerate())
        .filter_map(|(n, x)| {
            let q = Query::compile(&x.items).ok()?;
            let misread = || (q.mistake(&types, &docs)).or_else(|| q.unknown_type(&known));
            let named = match types.is_empty() {
                true => None,
                false => misread().map(|m| (Severity::Error, m)),
            };
            let (severity, m) = named.or_else(|| never(w, &q, &ks, k, &types, &docs, &missing))?;
            Some((n, severity, m))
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
                    if !excepted(w, (k, rule, incoming), std::slice::from_ref(x), &[r])
                        .by
                        .is_empty()
                    {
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
            let by = excepted(w, (k, rule, true), except, &about).by;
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
        // An item whose value has no place in its field's list is not excused, and a comparison
        // with it fails here too.
        let Some(places) = query.has_places(model) else {
            continue;
        };
        let mut parts: Vec<String> = places.iter().map(|p| format!("!({p})")).collect();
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

    /// <tyr-item id="8daef824-39b3-420c-8987-6b4203c4dff4" type="unittest">
    /// An exception that fails on one item, whose value is of another kind than its field, is told
    /// with that item though it answers for the others, and the rule's query lists the item as
    /// coverage counts it; with sound values nothing is told.
    /// <tyr-link type="verifies" target="2ac2b45d-aa32-49db-bff9-50c90feca33b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_exception_that_fails_on_one_item_is_told() {
        let model = |query: &str| {
            format!(
                "files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n    fields:\n      \
                 - {{name: ok, type: bool}}\n      - {{name: n, type: int}}\n  - name: test\nlinks:\n  \
                 - name: verifies\n    from: test\n    to: req\n    require_incoming:\n      except:\n        \
                 - {{items: '{query}', reason: Why.}}\n"
            )
        };
        let items = |bad: &str| {
            let req = |n: usize, a: &str| {
                format!(
                    "<tyr-item id=\"{}\" type=\"req\" {a}>\nText.\n</tyr-item>\n\n",
                    id(n)
                )
            };
            req(1, "ok=\"false\" n=\"5\"") + &req(2, bad) + &req(3, "")
        };
        for (query, bad, fails) in [
            ("!ok", "ok=\"maybe\"", true),
            ("n > 3", "n=\"many\"", true),
            ("!ok", "ok=\"true\"", false),
            ("n > 3", "n=\"2\"", false),
            // Compared, a text is another value and no failure.
            ("ok == false", "ok=\"maybe\"", false),
        ] {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join("tyr-model.yaml"), model(query)).unwrap();
            std::fs::write(d.path().join("r.md"), items(bad)).unwrap();
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            let told: Vec<String> = (crate::check::check(&ws.snapshot().world()).into_iter())
                .filter(|d| d.code == crate::diagnostic::Code::InvalidQuery)
                .map(|d| d.message)
                .collect();
            assert_eq!(told.len(), usize::from(fails), "{query} {bad}: {told:?}");
            assert!(
                told.iter()
                    .all(|m| m.contains(&format!("(on {})", &id(2)[..8]))),
                "{told:?}"
            );
            let v =
                serde_json::to_value(crate::api::coverage::run(&ws, &Default::default()).unwrap())
                    .unwrap();
            let rule = &v["rules"][0];
            assert_eq!(
                (&rule["covered"], &rule["total"]),
                (&0.into(), &2.into()),
                "{v}"
            );
            let query = rule["uncovered_query"].as_str().map(str::to_string);
            let args = ListArgs {
                query,
                ..ListArgs::default()
            };
            let ids: Vec<String> = (list(&ws, &args).unwrap().items.iter())
                .map(|i| i.summary.id.clone())
                .collect();
            // A rule with a failing exception lists what it excepts too, never fewer.
            let want: &[usize] = if fails { &[1, 2, 3] } else { &[2, 3] };
            assert_eq!(
                ids,
                want.iter().map(|&n| id(n)).collect::<Vec<_>>(),
                "{bad}"
            );
        }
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

    /// <tyr-item id="2923a0b4-adcf-495c-9c36-d4a006a95982" type="unittest">
    /// An exception that asks for a link type no project here has, or a value of a kind that a
    /// field never holds, is an `invalid-query` error of `tyr check` and excepts nothing, in
    /// `coverage` too, and so is one over another project's items that names an enum value their
    /// field does not have, also with `!`; one that names a key no item has is an `unknown-key`
    /// warning and still holds. One spelled right excepts without a word, and one with a link type
    /// that is not known, while a listed project is not available, is a warning.
    /// <tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_exception_that_can_never_mean_what_it_says_excepts_nothing() {
        let run = |to: &str, items: &str, lib: bool| {
            let d = tempfile::tempdir().unwrap();
            let top = crate::store::canonical(d.path()).unwrap();
            let write = |dir: &str, model: &str, text: &str| {
                std::fs::create_dir_all(top.join(dir)).unwrap();
                std::fs::write(top.join(dir).join("tyr-model.yaml"), model).unwrap();
                std::fs::write(top.join(dir).join("r.md"), text).unwrap();
            };
            let req = concat!(
                "items:\n  - name: req\n    fields:\n",
                "      - {name: key, type: string, unique: true}\n",
                "      - {name: by, type: {type: enum, values: [test, review]}}\n",
                "  - name: test\n",
            );
            let one = |n: usize| {
                format!(
                    "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\" by=\"review\">\nR\n</tyr-item>\n",
                    id(n)
                )
            };
            let main = format!(
                "id: x/main\nexternals: [{{id: x/lib, path: ../lib}}]\nfiles:\n  - {{name: markdown, tags: hidden}}\n{req}links:\n  - name: verifies\n    from: test\n    to: '{to}'\n    require_incoming: {{except: [{{items: '{items}', reason: Why.}}]}}\n"
            );
            write("main", &main, &one(1));
            if lib {
                let model = format!(
                    "id: x/lib\nfiles:\n  - {{name: markdown, tags: hidden}}\n{req}links:\n  - {{name: needs, from: req, to: req}}\n"
                );
                write("lib", &model, &one(2));
            }
            let ws = Workspace::open(&top.join("main"), Access::ReadOnly).unwrap();
            let told: Vec<String> = (crate::check::check(&ws.snapshot().world()).into_iter())
                .filter(|d| d.message.contains("except (a)"))
                .map(|d| format!("{:?} {}: {}", d.severity, d.code.as_str(), d.message))
                .collect();
            let c = coverage(&ws, &CoverageArgs::default()).unwrap();
            (told, c.rules[0].excepted())
        };
        let at = "links 'verifies': require_incoming: except (a): items: ";
        for (to, items, want) in [
            (
                "req",
                "!linked_from(\"verifes\")",
                "Error invalid-query: AT'verifes'",
            ),
            (
                "req",
                "key != 3",
                "Error invalid-query: ATkey is text, never 3",
            ),
            (
                "req",
                "obsolete != \"yes\"",
                "Error invalid-query: ATobsolete is true or false",
            ),
            (
                "x/lib:req",
                "by != \"reveiw\"",
                "Error invalid-query: AT'reveiw' is no value of by",
            ),
            (
                "x/lib:req",
                "!links_to(\"x\")",
                "Error invalid-query: AT'x'",
            ),
        ] {
            let (told, excepted) = run(to, items, true);
            let want = want.replace("AT'verifes'", "ATunknown link type 'verifes'");
            let want = want
                .replace("AT'x'", "ATunknown link type 'x'")
                .replace("AT", at);
            assert!(told.len() == 1 && told[0].starts_with(&want), "{told:?}");
            assert_eq!(excepted, 0, "{items}");
        }
        for (to, items) in [
            ("req", "by == \"review\" && key == \"R-1\""),
            (
                "req",
                "!linked_from(\"verifies\") && !links_to(\"needs\") && line != 9",
            ),
            ("x/lib:req", "by != \"test\" && key != \"\""),
        ] {
            assert_eq!(run(to, items, true), (Vec::new(), 1), "{items}");
        }
        let (told, excepted) = run("req", "key != \"R-9\"", true);
        let want = format!("Warning unknown-key: {at}no item has the key 'R-9'");
        assert!(told.len() == 1 && told[0].starts_with(&want), "{told:?}");
        assert_eq!(excepted, 1);
        // The other project, which may have the link type, or the key, is not there.
        let (told, excepted) = run("req", "!linked_from(\"nedes\")", false);
        assert!(
            told.len() == 1 && told[0].starts_with("Warning invalid-query"),
            "{told:?}"
        );
        assert_eq!(excepted, 0);
        assert!(run("x/lib:req", "key == \"R-2\"", false).0.is_empty());
    }
}
