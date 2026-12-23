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

/// Which of `subjects` the exceptions of a requirement excuse. A query that cannot run over
/// a project excepts nothing there, and says so in `problems`.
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
        for (&k, items) in &mut left {
            let Some(m) = w.member(k) else { continue };
            if items.is_empty() {
                continue;
            }
            match q.filter_with_values(w, k, m.graph, items) {
                Ok(found) => {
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
                Err(e) => out.problems.push((n, e.to_string())),
            }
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

/// The mistakes in the exceptions of a rule with subjects in other projects, when all of
/// those are loaded.
fn named_wrong(w: &World, model: &Model, rule: &LinkRule, incoming: bool) -> Vec<(usize, String)> {
    let ends = if incoming { &rule.to } else { &rule.from };
    if !ends.iter().any(|t| split_qualified(t).is_some()) {
        return Vec::new();
    }
    let mut types: Vec<&ItemType> = Vec::new();
    let mut docs: Vec<&ItemType> = Vec::new();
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
    }
    // A type that is not there is reported on its own.
    if types.is_empty() {
        return Vec::new();
    }
    (rule.exceptions(incoming).iter().enumerate())
        .filter_map(|(n, x)| Some((n, Query::compile(&x.items).ok()?.mistake(&types, &docs)?)))
        .collect()
}

/// The items a requirement of a rule of project `k` is about, in every loaded project:
/// neither obsolete nor the copy of another.
fn subjects(w: &World, k: usize, rule: &LinkRule, incoming: bool) -> Vec<ItemRef> {
    let mut out = Vec::new();
    for (p, m) in w.members.iter().enumerate() {
        let Some(m) = m else { continue };
        if p != k && !incoming {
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
/// a value for a field an exception reads is kept, as it still needs the link; so are the
/// items of an exception that reads the item's document, which a query cannot tell apart:
/// the query may list more items than coverage counts, for its exceptions never fewer.
pub fn uncovered_query(model: &Model, o: &Obligation) -> Option<String> {
    let mut q = o.uncovered_query()?;
    for x in &o.exceptions {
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
        parts.push(format!("!({})", x.items));
        q.push_str(&format!(" && ({})", parts.join(" || ")));
    }
    Some(q)
}
