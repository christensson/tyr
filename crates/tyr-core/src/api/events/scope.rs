//! What a run is not meant to judge: an event type's `out_of_scope` rules applied to the
//! sources read (ADR 0046).
//!
//! An item is out of scope in a run when at least one source the event type accepts was
//! read and, for every such source, some rule's `items` matches the item and its
//! `sources` holds for the source. A rule only removes an expectation: what it does with
//! an item's status is in `Judged::through`.
//!
//! Where the model names the runs a result is expected in (`expect_each`, ADR 0055), each of
//! them is asked by itself: a run no file came from as a source with the named fields alone.

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::Value;

use super::{RunRow, ScopeRule, SourceRow, Through};
use crate::diagnostic::{Code, Severity};
use crate::graph::{ItemRef, World};
use crate::model::shared::Kind;
use crate::model::{EventSourceType, EventType, ItemType, Model, split_qualified};
use crate::query::{Fields, Never, Query, ValueExpr, no_answer, refused_unknown, refused_value};
use crate::users::Listed;

/// The rules of one event type in one run.
pub(super) struct Scope {
    /// The items out of scope, each with the first rule that excuses it for a source.
    excused: HashMap<ItemRef, usize>,
    /// What each rule's `items` matches.
    matched: Vec<HashSet<ItemRef>>,
    /// Whether each rule's `sources` holds, for each source read and then for each expected
    /// run without one.
    holds: Vec<Vec<bool>>,
    /// The places in `holds` of each expected run: its sources, else itself.
    runs: Vec<Vec<usize>>,
    /// The places in `holds` that say what is out of scope of all that was read: the
    /// expected runs, or each source where none is named.
    all: Vec<usize>,
    /// The rules as the result shows them.
    pub(super) rules: Vec<ScopeRule>,
    /// The rules whose `sources` was refused for its steps, in words.
    pub(super) problems: Vec<String>,
}

impl Scope {
    /// No rule: nothing is out of scope.
    pub(super) fn none() -> Scope {
        Scope {
            excused: HashMap::new(),
            matched: Vec::new(),
            holds: Vec::new(),
            runs: Vec::new(),
            all: Vec::new(),
            rules: Vec::new(),
            problems: Vec::new(),
        }
    }

    /// The rules of `def` over the items of `world` that it judges, for `sources`: the
    /// sources read that `def` accepts, by their numbers in the section; `runs`: the runs a
    /// result is expected in.
    pub(super) fn new(
        world: &World,
        model: &Model,
        def: &EventType,
        sources: &[(usize, &SourceRow)],
        runs: &[RunRow],
    ) -> Scope {
        if def.out_of_scope.is_empty() {
            return Scope::none();
        }
        // An expected run that no source is of stands beside them, with its named fields alone.
        let absent: Vec<SourceRow> = (runs.iter())
            .filter(|r| r.sources.is_empty())
            .map(|r| SourceRow {
                file: String::new(),
                line: 0,
                source_type: r.source_type.clone(),
                fields: r.fields.clone(),
                events: 0,
                targets: 0,
                other_commit: false,
                said: Default::default(),
            })
            .collect();
        let asked: Vec<&SourceRow> = (sources.iter().map(|(_, r)| *r)).chain(&absent).collect();
        let mut next = sources.len();
        let run_places: Vec<Vec<usize>> = (runs.iter())
            .map(|r| match r.sources.is_empty() {
                true => {
                    next += 1;
                    vec![next - 1]
                }
                false => (0..sources.len())
                    .filter(|s| r.sources.contains(&sources[*s].0))
                    .collect(),
            })
            .collect();
        // A source that is of no expected run expects nothing.
        let all: Vec<usize> = match runs.is_empty() {
            true => (0..sources.len()).collect(),
            false => run_places.iter().flatten().copied().collect(),
        };
        let (members, _) = judged_projects(world, model, def);
        let mut matched: Vec<HashSet<ItemRef>> = Vec::new();
        let mut holds: Vec<Vec<bool>> = Vec::new();
        let mut problems = Vec::new();
        let mistakes = mistakes(world, def);
        for (r, rule) in def.out_of_scope.iter().enumerate() {
            // A rule with a typo may match the wrong items, and one whose query is refused for
            // its steps, or asks a selection that is not known, gave no answer: it excuses
            // none, and `problems` or the selection's own query says so.
            matched.push(match mistakes.iter().any(|m| m.rule == r) {
                true => HashSet::new(),
                false => matching(world, &members, &rule.items).unwrap_or_default(),
            });
            let misread = |m: &Mistake| m.rule == r && m.part == "sources";
            holds.push(match &rule.sources {
                _ if mistakes.iter().any(misread) => vec![false; asked.len()],
                None => vec![true; asked.len()],
                Some(x) => holding(model, x, &asked, sources.len()).unwrap_or_else(|e| {
                    problems.push(format!(
                        "events '{}': out_of_scope ({}): sources: {e}; the rule excuses nothing",
                        def.name,
                        super::letter(r)
                    ));
                    vec![false; asked.len()]
                }),
            });
        }
        let mut excused: HashMap<ItemRef, usize> = HashMap::new();
        if !all.is_empty() {
            let candidates: BTreeSet<ItemRef> = matched.iter().flatten().copied().collect();
            for x in candidates {
                let every = (all.iter())
                    .all(|&s| (0..matched.len()).any(|r| holds[r][s] && matched[r].contains(&x)));
                let first = (0..matched.len())
                    .find(|&r| matched[r].contains(&x) && all.iter().any(|&s| holds[r][s]));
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
                absent_runs: (runs.iter().zip(&run_places))
                    .filter(|(run, at)| run.sources.is_empty() && at.iter().all(|&s| holds[r][s]))
                    .map(|(run, _)| run.name.clone())
                    .collect(),
                // Counted once the statuses are known: `Scope::count`.
                items_out: 0,
                judged: 0,
                warned: false,
            })
            .collect();
        Scope {
            excused,
            matched,
            holds,
            runs: run_places,
            all,
            rules,
            problems,
        }
    }

    /// The rule that puts `x` out of scope, if one does.
    pub(super) fn rule(&self, x: ItemRef) -> Option<usize> {
        self.excused.get(&x).copied()
    }

    /// The first rule that puts `x` out of scope of the source with number `n` (of that run,
    /// not, as [`Scope::rule`], of every one read), one about certain runs before one that
    /// holds for the whole project.
    pub(super) fn rule_of_source(&self, x: ItemRef, n: usize) -> Option<usize> {
        let holds =
            |r: &usize| self.rules[*r].applies_to.contains(&n) && self.matched[*r].contains(&x);
        let of =
            |runs: bool| (0..self.rules.len()).find(|r| self.is_about_runs(*r) == runs && holds(r));
        of(true).or_else(|| of(false))
    }

    /// The first rule that puts `x` out of scope of the place `s` in `holds`.
    fn rule_at(&self, x: ItemRef, s: usize) -> Option<usize> {
        (0..self.rules.len()).find(|&r| self.holds[r][s] && self.matched[r].contains(&x))
    }

    /// The rule by which a result of target `t` for one of `items` is not expected at any of
    /// `places`: at each, a rule excuses `t`, or every one of `items` (none: `t` alone).
    fn excusing(&self, t: ItemRef, items: &[ItemRef], places: &[usize]) -> Option<usize> {
        if self.rules.is_empty() || places.is_empty() {
            return None;
        }
        let mut first = None;
        for &s in places {
            let of_items = || {
                let rules: Option<Vec<usize>> = items.iter().map(|&x| self.rule_at(x, s)).collect();
                rules?.into_iter().next()
            };
            let r = self.rule_at(t, s).or_else(of_items)?;
            first.get_or_insert(r);
        }
        first
    }

    /// The rule by which expected run `run` needs no result of target `t` for any of
    /// `items`, the items it links to.
    pub(super) fn rule_of_run(&self, t: ItemRef, items: &[ItemRef], run: usize) -> Option<usize> {
        self.excusing(t, items, self.runs.get(run)?)
    }

    /// The rule about target `t` by which expected run `run` needs no result of it for `x`, an
    /// item that the run is meant to judge; `None` where a result is expected, or no rule but
    /// one about `x` itself says otherwise.
    pub(super) fn rule_of_target(&self, t: ItemRef, x: ItemRef, run: usize) -> Option<usize> {
        self.rule_of_run(t, &[x], run)?;
        (self.runs[run].iter())
            .filter(|&&s| self.rule_at(x, s).is_none())
            .find_map(|&s| self.rule_at(t, s))
    }

    /// The rule by which no result of target `t` is needed for any of `items`, in any run.
    pub(super) fn rule_of_all(&self, t: ItemRef, items: &[ItemRef]) -> Option<usize> {
        self.excusing(t, items, &self.all)
    }

    /// Whether rule `r` names `sources`: what it says is of certain runs.
    pub(super) fn is_about_runs(&self, r: usize) -> bool {
        self.rules[r].sources.is_some()
    }

    /// Each rule's `items_out`: the targets it puts out of scope that have no event (in
    /// `judged`, by id, those that do are judged as always), and the items whose status
    /// it made `out of scope` (`statuses`: their ids with their own rule); and, where runs are
    /// expected, the targets it excuses from a result in one (`in_runs`, likewise).
    pub(super) fn count(
        &mut self,
        world: &World,
        def: &EventType,
        judged: &HashSet<ItemRef>,
        statuses: &[(String, usize)],
        in_runs: &[(String, usize)],
    ) {
        let mut out: Vec<BTreeSet<String>> = vec![BTreeSet::new(); self.rules.len()];
        for (&x, &r) in &self.excused {
            let item = world.item(x);
            let target = def.targets_type(&world.type_name(x, 0));
            if target && !item.obsolete && !judged.contains(&x) {
                out[r].insert(item.id.clone());
            }
        }
        for (id, r) in statuses.iter().chain(in_runs) {
            out[*r].insert(id.clone());
        }
        for (rule, ids) in self.rules.iter_mut().zip(out) {
            rule.items_out = ids.len();
        }
    }

    /// Each rule's `judged`: the items of `through` that it matches and that have a result.
    pub(super) fn count_judged(&mut self, through: &[Through]) {
        for (r, rule) in self.rules.iter_mut().enumerate() {
            let items: HashSet<ItemRef> = (through.iter().flat_map(|x| &x.items))
                .filter(|i| i.matched_by == Some(r))
                .map(|i| i.at)
                .collect();
            rule.judged = items.len();
        }
    }
}

/// The projects whose items `def` judges: those loaded, the opened one first, and the ids
/// of those that are not.
pub(super) fn judged_projects<'a>(
    world: &World<'a>,
    model: &'a Model,
    def: &'a EventType,
) -> (Vec<usize>, BTreeSet<&'a str>) {
    let mut ids = def.other_projects(&model.links);
    // `PROJECT:LINK` goes on to what that project's own links of the name reach.
    for l in def.outcome.iter().flat_map(|o| o.through.iter()) {
        let Some((p, name)) = split_qualified(l) else {
            continue;
        };
        let Some(m) = world.index_of(p).and_then(|k| world.member(k)) else {
            continue;
        };
        let to = (m.project.model.links.iter())
            .filter(|r| r.name == name)
            .flat_map(|r| r.to.iter());
        ids.extend(to.filter_map(|t| Some(split_qualified(t)?.0)));
    }
    let mut loaded = BTreeSet::from([0]);
    let mut missing = BTreeSet::new();
    for id in ids {
        match world.index_of(id).filter(|&k| world.member(k).is_some()) {
            Some(k) => {
                loaded.insert(k);
            }
            None => {
                missing.insert(id);
            }
        }
    }
    (loaded.into_iter().collect(), missing)
}

/// What makes a rule excuse nothing.
struct Mistake {
    /// Its place among the event type's rules.
    rule: usize,
    /// `items` or `sources`.
    part: &'static str,
    severity: Severity,
    message: String,
}

/// The rules of `def`, of the opened project's model, that ask for what cannot be: a name, a
/// value or an item type that the projects it judges do not have, a link type that no project
/// here has, or in `sources` a value or a source type that no source it takes can have. A
/// name, or a value of an enum, of this project alone the model refuses itself (ADR 0046).
/// While a project it judges, or for a link type one that the model lists, is not loaded, it
/// may be one of its own: a warning.
fn mistakes(world: &World, def: &EventType) -> Vec<Mistake> {
    let model = &world.own().project.model;
    if def.out_of_scope.is_empty() {
        return Vec::new();
    }
    let (members, missing) = judged_projects(world, model, def);
    let models: Vec<&Model> = (members.iter())
        .filter_map(|&k| Some(&world.member(k)?.project.model))
        .collect();
    let types: Vec<&ItemType> = models.iter().flat_map(|m| m.items.iter()).collect();
    let mut known: Vec<&str> = Vec::new();
    for t in &types {
        if !known.contains(&t.name.as_str()) {
            known.push(&t.name);
        }
    }
    let docs: Vec<&ItemType> = models.iter().map(|m| &m.documents).collect();
    let missing: Vec<&str> = missing.into_iter().collect();
    let sources: Vec<&EventSourceType> = (model.event_sources.iter())
        .filter(|s| def.from_source(&s.name))
        .collect();
    // One that was not read, of a project that is not available, says nothing of its fields.
    let sources_read = def.sources.iter().all(|s| model.event_source(s).is_some());
    let mut out = Vec::new();
    for (rule, x) in def.out_of_scope.iter().enumerate() {
        if let Ok(q) = Query::compile(&x.items)
            && let Some((severity, message)) = (q.misread(&types, &docs, &known))
                .map(|m| told(m, &missing))
                .or_else(|| never(world, &q, &members, 0, &types, &docs, &missing))
        {
            out.push(Mistake {
                rule,
                part: "items",
                severity,
                message,
            });
        }
        if sources_read
            && let Some(Ok(e)) = (x.sources.as_deref()).map(|s| ValueExpr::compile(s, false))
            && let Some(m) = e.source_mistake(&sources)
        {
            out.push(Mistake {
                rule,
                part: "sources",
                severity: Severity::Error,
                message: m,
            });
        }
    }
    out
}

/// A mistake of a rule's query in words, a warning while the projects `missing`, whose name it
/// may be, are not available.
fn told(wrong: String, missing: &[&str]) -> (Severity, String) {
    if missing.is_empty() {
        return (Severity::Error, wrong);
    }
    let missing: Vec<String> = missing.iter().map(|p| format!("'{p}'")).collect();
    (
        Severity::Warning,
        format!(
            "{wrong} (project {} is not available, so this may be a name of its own; until it is, the rule excuses nothing)",
            missing.join(", ")
        ),
    )
}

/// What the query `q` of a rule of project `home`, over the projects `ks`, asks for that can
/// never be ([`Query::never`]), as [`told`]: a value while a project of the rule's types is
/// `missing`, a link type while any is that `home` or one of `ks` lists.
pub(crate) fn never(
    world: &World,
    q: &Query,
    ks: &[usize],
    home: usize,
    types: &[&ItemType],
    docs: &[&ItemType],
    missing: &[&str],
) -> Option<(Severity, String)> {
    Some(
        match q.never(world, ks, home, types, docs, &|_, _| false)? {
            Never::Value(m) => told(m, missing),
            Never::Link(m) => told(m, &Listed::around(world, home, ks).1),
        },
    )
}

/// The projects in which a key that a rule over `judged` names is looked for: these, and for a
/// definition `taken` from another project all that are loaded, since the key may be of an item
/// there; `None` while one that it may be of is not.
pub(crate) fn asked_for_keys(
    world: &World,
    judged: &[usize],
    missing: bool,
    taken: bool,
) -> Option<Vec<usize>> {
    match taken {
        _ if missing => None,
        false => Some(judged.to_vec()),
        true => (0..world.members.len())
            .map(|k| world.member(k).map(|_| k))
            .collect(),
    }
}

/// The item types of project `k` that the rules of the opened project's model that judge it name
/// where they read a selection of one of `selections`: what such a selection is about.
pub(crate) fn types_out_of_scope(
    world: &World,
    k: usize,
    selections: &BTreeSet<&str>,
) -> BTreeSet<String> {
    let model = &world.own().project.model;
    let mut out = BTreeSet::new();
    for def in &model.events {
        let rules: Vec<Query> = (def.out_of_scope.iter())
            .filter_map(|r| Query::compile(&r.items).ok())
            .filter(|q| {
                let names = q.selected_names().into_iter().flatten();
                names.into_iter().any(|n| selections.contains(n.as_str()))
            })
            .collect();
        if !rules.is_empty() && judged_projects(world, model, def).0.contains(&k) {
            let types = rules.iter().flat_map(|q| q.types_named());
            out.extend(types.map(str::to_string));
        }
    }
    out
}

/// [`mistakes`] of `defs` in words, their rules whose query takes too many steps, and those
/// that name a key no item has, for `tyr check` and `tyr events`. A selection that is not known
/// is told where it is written: by `check` as any query, by `events` in
/// [`super::stale::selections`].
pub(crate) fn problems<'a>(
    world: &World,
    defs: impl IntoIterator<Item = &'a EventType>,
) -> Vec<(Severity, Code, String)> {
    let model = &world.own().project.model;
    let mut out = Vec::new();
    for def in defs {
        let mut wrong: Vec<(usize, &str, Severity, Code, String)> = (mistakes(world, def)
            .into_iter())
        .map(|m| (m.rule, m.part, m.severity, Code::InvalidQuery, m.message))
        .collect();
        let taken = (model.taken.iter()).any(|t| t.kind == Kind::Event && t.name == def.name);
        for (r, rule) in def.out_of_scope.iter().enumerate() {
            if wrong.iter().any(|w| (w.0, w.1) == (r, "items")) {
                continue;
            }
            let Ok(q) = Query::compile(&rule.items) else {
                continue;
            };
            let (members, missing) = judged_projects(world, model, def);
            // Asked again only of a query that can take many steps: the others cost a pass.
            if q.loops()
                && let Err(e) = matching(world, &members, &rule.items)
                && !refused_unknown(&e)
            {
                let m = format!("{}; the rule excuses nothing", e.message);
                wrong.push((r, "items", Severity::Error, Code::InvalidQuery, m));
            }
            if let Some(m) = asked_for_keys(world, &members, !missing.is_empty(), taken)
                .and_then(|ks| q.key_gone(world, &ks))
            {
                wrong.push((r, "items", Severity::Warning, Code::UnknownKey, m));
            }
        }
        wrong.sort_by_key(|w| w.0);
        out.extend(wrong.into_iter().map(|(r, part, severity, code, m)| {
            let (name, rule) = (&def.name, super::letter(r));
            let m = format!("events '{name}': out_of_scope ({rule}): {part}: {m}");
            (severity, code, m)
        }));
    }
    out
}

/// The items of `members` that the query `items` matches, obsolete ones and copies
/// aside. An item without a value for a field the query reads, also one of several values,
/// does not match, and a query that fails over a project matches nothing there: the items
/// stay in scope, the safe side. An error when it has no answer in one of them ([`no_answer`]).
fn matching(world: &World, members: &[usize], items: &str) -> crate::Result<HashSet<ItemRef>> {
    let Ok(q) = Query::compile(items) else {
        return Ok(HashSet::new());
    };
    let mut out = HashSet::new();
    for &k in members {
        let Some(m) = world.member(k) else { continue };
        let candidates: Vec<usize> = (0..m.project.items.len())
            .filter(|&i| !m.project.items[i].obsolete && !m.graph.is_copy(i))
            .collect();
        match q.filter_with_values(world, k, m.graph, &candidates) {
            // An item whose value the query cannot take stays in scope alone.
            Ok((found, failed)) if failed.as_ref().is_none_or(|f| f.of_a_value) => {
                out.extend(found.into_iter().map(|item| ItemRef { project: k, item }));
            }
            Err(e) if no_answer(&e) => return Err(e),
            Ok(_) | Err(_) => {}
        }
    }
    Ok(out)
}

/// Whether the expression `x` holds for each source: true only when it gives `true`. A
/// field a source does not have is `null` (`[]` for a field its type has several values
/// of); an expression that fails holds for no source, the safe side. The first `read` of them
/// are sources read; the others stand for runs without one, of which only the fields given are
/// known: an expression that reads another (`lane != "web"`) does not hold there. An error when
/// it takes too many steps.
fn holding(
    model: &Model,
    x: &str,
    sources: &[&SourceRow],
    read: usize,
) -> std::result::Result<Vec<bool>, String> {
    if ValueExpr::compile(x, false).is_err() {
        return Ok(vec![false; sources.len()]);
    }
    fn fields(s: &EventSourceType) -> Fields<'_> {
        Fields {
            own: &s.fields,
            doc: &[],
        }
    }
    let others: Vec<Fields> = model.event_sources.iter().map(fields).collect();
    // By source type: an enum's values are compared in the order its field has there.
    let mut exprs: HashMap<&str, ValueExpr> = HashMap::new();
    (sources.iter().enumerate())
        .map(|(n, row)| {
            let def = model.event_source(&row.source_type);
            let get = |name: &str| -> Option<Value> {
                if name == "type" {
                    return Some(Value::String(row.source_type.clone()));
                }
                Some(match row.fields.get(name) {
                    Some(v) => v.clone(),
                    None if n >= read => return None,
                    None if def.and_then(|d| d.field(name)).is_some_and(|f| f.multiple) => {
                        Value::Array(Vec::new())
                    }
                    None => Value::Null,
                })
            };
            let expr = match exprs.entry(&row.source_type) {
                Entry::Occupied(e) => e.into_mut(),
                Entry::Vacant(e) => {
                    let of = def.map(fields).unwrap_or_default();
                    e.insert(ValueExpr::compile(x, false)?.over(of, &others))
                }
            };
            match expr.eval(&get) {
                Err(e) if refused_value(&e) => Err(e),
                v => Ok(matches!(v, Ok(Some(Value::Bool(true))))),
            }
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
    /// sources it held for and how many items it put out of scope; a result of a test out of scope
    /// is a warning by a rule that names `sources`, also beside one that does not, whose items
    /// alone give none.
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
            events: 0,
            targets: 0,
            other_commit: false,
            said: Default::default(),
        };
        let model = &ws.project().model;
        assert_eq!(
            super::holding(model, "lane != \"web\"", &[&row], 1),
            Ok(vec![true])
        );
        assert_eq!(
            super::holding(model, "lane == \"web\"", &[&row], 1),
            Ok(vec![false])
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
        let passing = [windows, &event(0x13, "passed"), &event(0x15, "passed")].concat();
        assert!(judge(&dir, &passing, true, false).ok);
        // A result of a target out of scope counts and is warned of, passed as failed: T18.
        let more = [passing.as_str(), &event(0x12, "passed")].concat();
        let r5 = judge(&dir, &more, true, false);
        assert_eq!(
            (r5.ok, r5.all_pass, r5.errors, r5.warnings),
            (false, true, 0, 1)
        );
        assert_eq!(statuses(&r5)[1].1, Status::Pass, "R2");
        let d = &r5.diagnostics[0];
        assert_eq!(
            (d.code, d.line),
            (crate::diagnostic::Code::EventOutOfScope, 1)
        );
        // A rule without `sources` leaves out for the whole project: no warning (T22: R6).
        let whole = [passing.as_str(), &event(0x16, "passed")].concat();
        let r6 = judge(&dir, &whole, true, false);
        assert_eq!((r6.ok, r6.warnings), (true, 0));
        assert_eq!(statuses(&r6)[4].1, Status::Pass, "R6");
        // Matched by both kinds, that one first: the rule about this run warns.
        let both = MODEL.replace(
            "    out_of_scope:\n",
            "    out_of_scope:\n      - {items: 'title == \"T18\"', reason: Not here.}\n",
        );
        std::fs::write(dir.join("tyr-model.yaml"), both).unwrap();
        let r7 = judge(&dir, &more, true, false);
        assert_eq!((r7.ok, r7.warnings), (false, 1));
        assert!(r7.diagnostics[0].message.contains("rule (b) of"));
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        let short = [windows, &event(0x13, "passed")].concat();
        assert!(!judge(&dir, &short, true, false).ok, "R5 none");
        // `summary` leaves out what is out of scope, as what passes.
        let summed = judge(&dir, &passing, true, true);
        let x = &summed.types[0].through[0];
        assert_eq!((x.items.len(), x.left_out), (0, 6));
        assert_eq!(x.counts[&Status::OutOfScope], 4);
    }

    /// Two projects: `ext`, with three tests and an event type of its own if `events` takes
    /// it, and `main`, with the event type `events`.
    fn beside(events: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, ext) = (top.join("main"), top.join("ext"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        let result = concat!(
            "event_sources:\n  - {name: run, default_event: result, fields: [{name: system, type: string}]}\n",
            "events:\n  - name: result\n    sources: [run]\n    targets: test\n",
            "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
            "    out_of_scope:\n      - {items: 'type == \"test\" && !(\"windows\" in runs_on)', reason: Theirs.}\n",
        );
        let theirs = match events.contains("from: demo/ext") {
            true => EXT.to_string() + result,
            false => EXT.to_string(),
        };
        std::fs::write(ext.join("tyr-model.yaml"), theirs).unwrap();
        std::fs::write(
            ext.join("e.md"),
            items(
                &[
                    (0x11, "linux, windows", &[0x01]),
                    (0x12, "linux", &[0x02]),
                    (0x13, "", &[0x03]),
                ],
                &[1, 2, 3],
            ),
        )
        .unwrap();
        let ours = format!(
            "id: demo/main\nfiles:\n  - {{name: markdown, tags: hidden}}\nexternals:\n  - {{id: demo/ext, path: ../ext, uses: {{event_sources: [run]}}}}\nitems:\n  - name: note\n{events}"
        );
        let ours = match events.contains("from: demo/ext") {
            true => ours,
            false => ours.replace(", uses: {event_sources: [run]}", ""),
        };
        std::fs::write(dir.join("tyr-model.yaml"), ours).unwrap();
        (d, dir)
    }

    const TAKEN: &str = "events:\n  - name: result\n    from: demo/ext\n    out_of_scope:\n      - {items: 'RULE', reason: Ours.}\n";

    /// <tyr-item id="3c9da2b4-0dc7-48e3-a65e-bdfd6030e222" type="unittest">
    /// A rule over another project's items that names a value, a field or an item type no type of the
    /// projects judged has is an `invalid-query` error of `tyr check` and of `tyr events`,
    /// at the model file, and puts nothing out of scope, also one added to an event type
    /// taken from that project; the rules spelled right beside it still hold. With the
    /// project not there it is a warning that names the project.
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_mistake_over_another_project_excuses_nothing() {
        let windows = "<tyr-event-source type=\"run\" system=\"windows\"/>\n".to_string()
            + &event(0x13, "passed");
        let told = |ds: &[crate::diagnostic::Diagnostic]| -> Vec<String> {
            (ds.iter())
                .filter(|d| d.code == crate::diagnostic::Code::InvalidQuery)
                .map(|d| format!("{}: {:?}: {}", d.file, d.severity, d.message))
                .collect()
        };
        for (rule, want) in [
            (
                "!(\"winodws\" in runs_on)",
                Some(
                    "items: 'winodws' is no value of runs_on (linux, windows); did you mean 'windows'?",
                ),
            ),
            (
                "size(run_on) == 0 || true",
                Some("items: 'run_on' is no field of note or test or req"),
            ),
            ("runs_on != \"windows\"", Some("\"windows\" in runs_on")),
            (
                "type != \"tets\"",
                Some(
                    "items: unknown item type 'tets' (the model defines: note, test, req); did you mean 'test'?",
                ),
            ),
            ("type == \"req\" && title == \"R1\"", None),
        ] {
            let (_d, dir) = beside(&TAKEN.replace("RULE", rule));
            let r = judge(&dir, &windows, false, false);
            let out: Vec<Status> = statuses(&r).into_iter().map(|s| s.1).collect();
            let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let check = crate::check::check(&ws.snapshot().world());
            match want {
                Some(want) => {
                    assert_eq!(
                        out,
                        [Status::None, Status::OutOfScope, Status::Pass],
                        "{rule}: theirs holds"
                    );
                    assert!(!r.ok);
                    for ds in [&r.diagnostics, &check] {
                        let told = told(ds);
                        assert_eq!(told.len(), 1, "{rule}: {told:?}");
                        assert!(
                            told[0].starts_with(
                                "tyr-model.yaml: Error: events 'result': out_of_scope (a): "
                            ) && told[0].contains(want),
                            "{told:?}"
                        );
                    }
                }
                None => {
                    assert_eq!(
                        out,
                        [Status::OutOfScope, Status::OutOfScope, Status::Pass],
                        "{rule}"
                    );
                    assert!(told(&r.diagnostics).is_empty() && told(&check).is_empty());
                }
            }
        }
        // The other project is not there: what its types have is not known.
        let own = concat!(
            "event_sources:\n  - {name: run, default_event: result}\n",
            "events:\n  - name: result\n    targets: [\"demo/ext:test\"]\n",
            "    fields: [{name: status, type: {type: enum, values: [passed]}}]\n",
            "    outcome: {field: status, pass: [passed], through: \"demo/ext:verifies\"}\n",
            "    out_of_scope: [{items: '\"winodws\" in runs_on', reason: Ours.}]\n",
        );
        let (d, dir) = beside(own);
        let check = |dir: &Path| {
            let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
            told(&crate::check::check(&ws.snapshot().world()))
        };
        assert_eq!(check(&dir).len(), 1);
        std::fs::remove_dir_all(d.path().join("ext")).unwrap();
        let gone = check(&dir);
        assert_eq!(gone.len(), 1);
        assert!(
            gone[0].contains("Warning: ")
                && gone[0].contains("project 'demo/ext' is not available"),
            "{gone:?}"
        );
    }

    /// <tyr-item id="67fc6748-4bf8-4c4a-83fb-3f7122804233" type="unittest">
    /// A rule taken with its event type may ask for a link type of a project that only the
    /// other project lists: it is known here too, and a warning while that project is missing; a
    /// misspelt one is an error in both.
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_type_two_projects_away_is_known() {
        let base = concat!(
            "id: demo/base\nexternals:\n  - {id: demo/far, path: ../far, readonly: true}\n",
            "items:\n  - name: req\n  - name: test\n",
            "links:\n  - {name: verifies, from: test, to: req}\n",
            "event_sources:\n  - {name: run, default_event: result}\n",
            "events:\n  - name: result\n    targets: test\n",
            "    fields: [{name: status, type: {type: enum, values: [passed]}}]\n",
            "    outcome: {field: status, pass: [passed], through: verifies}\n",
            "    out_of_scope: [{items: '!linked_from(\"LINK\")', reason: Theirs.}]\n",
        );
        let far = "id: demo/far\nitems:\n  - name: need\nlinks:\n  - {name: allocates, from: need, to: need}\n";
        let app = concat!(
            "id: demo/app\nexternals:\n  - {id: demo/base, path: ../base, readonly: true}\n",
            "items:\n  - name: note\nevents:\n  - {name: result, from: demo/base}\n",
        );
        for (link, there, want) in [
            ("allocates", true, None),
            ("allocates", false, Some("Warning")),
            ("allocatez", true, Some("Error")),
        ] {
            let d = tempfile::tempdir().unwrap();
            let base = base.replace("LINK", link);
            for (name, model) in [("base", base.as_str()), ("far", far), ("app", app)] {
                if name == "far" && !there {
                    continue;
                }
                std::fs::create_dir(d.path().join(name)).unwrap();
                std::fs::write(d.path().join(name).join("tyr-model.yaml"), model).unwrap();
            }
            for name in ["base", "app"] {
                let ws = Workspace::open(&d.path().join(name), Access::ReadOnly).unwrap();
                let told: Vec<String> = (crate::check::check(&ws.snapshot().world()).iter())
                    .filter(|d| d.code == crate::diagnostic::Code::InvalidQuery)
                    .map(|d| format!("{:?}: {}", d.severity, d.message))
                    .collect();
                assert_eq!(
                    told.len(),
                    usize::from(want.is_some()),
                    "{name} {link}: {told:?}"
                );
                assert!(
                    want.is_none_or(|w| told[0].starts_with(w)),
                    "{name}: {told:?}"
                );
            }
        }
    }

    /// <tyr-item id="c7c1becf-1be8-4dbf-b604-671c4f80bc80" type="unittest">
    /// An item without a value for a field that decides a rule's query stays in scope: a
    /// field of several values that is not set or lists none is no empty list, with `!`,
    /// `size` and in a sum with the document's; the query names such items with
    /// `!has(fields.NAME)`, reads two fields with `||`, and holds where the field does not
    /// decide it. A query that fails on one item of a project matches none there.
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_missing_value_stays_in_scope() {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap();
        let model = concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: test\n    fields: [{name: runs_on, type: {type: enum, values: [linux, windows]}, multiple: true}]\n  - name: req\n",
            "links:\n  - {name: verifies, from: test, to: req}\n",
            "documents: {fields: [{name: runs_on, type: {type: enum, values: [linux, windows]}, multiple: true}]}\n",
        );
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let tests: &[(u8, &str, &[u8])] = &[
            (0x11, "linux", &[]),
            (0x12, "linux, windows", &[]),
            (0x13, "", &[]),
            (0x14, ",", &[]),
        ];
        std::fs::write(dir.join("t.md"), items(tests, &[])).unwrap();
        std::fs::write(
            dir.join("d.md"),
            format!(
                "<tyr-doc runs_on=\"linux\"/>\n\n{}",
                items(&[(0x15, "", &[])], &[])
            ),
        )
        .unwrap();
        let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let world = ws.snapshot().world();
        for (q, want) in [
            ("!(\"windows\" in runs_on)", &["T17"][..]),
            ("size(runs_on) < 2", &["T17"]),
            ("\"linux\" in (runs_on + doc.runs_on)", &[]),
            (
                "\"linux\" in runs_on || \"linux\" in doc.runs_on",
                &["T17", "T18", "T21"],
            ),
            (
                "!has(fields.runs_on) || !(\"windows\" in runs_on)",
                &["T17", "T19", "T20", "T21"],
            ),
            (
                "type == \"test\" || size(runs_on) > 5",
                &["T17", "T18", "T19", "T20", "T21"],
            ),
            ("title == \"T18\" ? impacts(\"nothing\") : true", &[]),
        ] {
            let mut found: Vec<&str> = (super::matching(&world, &[0], q).unwrap().into_iter())
                .map(|x| world.item(x).title.as_str())
                .collect();
            found.sort();
            assert_eq!(found, want, "{q}");
        }
    }

    /// <tyr-item id="20a697dd-66e3-49a0-b7dd-ada97737a2a7" type="unittest">
    /// A rule taken with its event type reads the fields of the items that the source's
    /// links reach in a third project: it is no mistake, and puts them out of scope as it
    /// does in the project it is from; a typo in it is told.
    /// <tyr-link type="verifies" target="f138a668-6288-43aa-b7f0-ec3b6d3060d1"></tyr-link>
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_rule_reaches_through_the_links_of_another_project() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let project = |name: &str, model: &str, text: &str| {
            let dir = top.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let head = format!("id: demo/{name}\nfiles:\n  - {{name: markdown, tags: hidden}}\n");
            std::fs::write(dir.join("tyr-model.yaml"), head + model).unwrap();
            std::fs::write(dir.join("i.md"), text).unwrap();
            dir
        };
        let req = |n: u8, market: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"req\" sold_in=\"{market}\">\nR{n}\n</tyr-item>\n\n",
                id(n)
            )
        };
        project(
            "base",
            "items:\n  - name: req\n    fields: [{name: sold_in, type: {type: enum, values: [eu, us]}}]\n",
            &(req(1, "eu") + &req(2, "us")),
        );
        let plat = |market: &str| {
            format!(
                concat!(
                    "externals: [{{id: demo/base, path: ../base}}]\n",
                    "items: [{{name: test}}]\n",
                    "links: [{{name: verifies, from: test, to: \"demo/base:req\"}}]\n",
                    "event_sources: [{{name: run, default_event: result}}]\n",
                    "events:\n  - name: result\n    targets: test\n",
                    "    fields: [{{name: status, type: {{type: enum, values: [passed]}}}}]\n",
                    "    outcome: {{field: status, pass: [passed], through: verifies}}\n",
                    "    out_of_scope: [{{items: 'type == \"req\" && sold_in == \"{}\"', reason: EU only.}}]\n",
                ),
                market
            )
        };
        let tests = items(&[(0x11, "", &[1]), (0x12, "", &[2])], &[]).replace(
            "type=\"verifies\"",
            "type=\"verifies\" project=\"demo/base\"",
        );
        let log = "<tyr-event-source type=\"run\"/>\n".to_string() + &event(0x11, "passed");
        let own = project("plat", &plat("us"), &tests);
        let taker = project(
            "veh",
            concat!(
                "externals:\n  - {id: demo/plat, path: ../plat, uses: {event_sources: [run]}}\n",
                "  - {id: demo/base, path: ../base}\n",
                "items: [{name: note}]\n",
                "events: [{name: result, from: demo/plat}]\n",
            ),
            "",
        );
        for dir in [&own, &taker] {
            let r = judge(dir, &log, false, false);
            let found: Vec<_> = statuses(&r).into_iter().map(|s| (s.0, s.1)).collect();
            let want = [("R1", Status::Pass), ("R2", Status::OutOfScope)];
            assert_eq!(found, want.map(|(t, s)| (t.to_string(), s)), "{dir:?}");
            assert_eq!(r.errors, 0, "{:?}", r.diagnostics);
        }
        project("plat", &plat("uss"), &tests);
        for dir in [&own, &taker] {
            assert_eq!(judge(dir, &log, false, false).errors, 1, "{dir:?}");
        }
    }

    /// A project of its own whose event type has the one rule `rule` (its `items` and
    /// `sources`), with a run in which `T-1` has no result; `lib` is listed, and there or not.
    fn ruled(items: &str, sources: Option<&str>, lib: bool) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let sources = sources.map_or(String::new(), |s| format!(", sources: '{s}'"));
        let model = concat!(
            "id: x/main\nexternals: [{id: x/lib, path: ../lib}]\n",
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: test\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n      - {name: level, type: int}\n",
            "  - name: req\n    fields: [{name: key, type: string, unique: true}]\n",
            "links:\n  - {name: verifies, from: test, to: req}\n",
            "event_sources:\n",
            "  - name: run\n    default_event: result\n    fields:\n",
            "      - {name: rig, type: {type: enum, values: [hil, sim]}}\n",
            "      - {name: slot, type: int}\n",
            "      - {name: rigs, type: string, multiple: true}\n",
            "      - {name: text, type: string}\n",
            "  - {name: bench, default_event: result, fields: [{name: slot, type: string}]}\n",
            "  - {name: other}\n",
            "events:\n  - name: result\n    sources: [run, bench]\n    targets: test\n",
            "    fields: [{name: status, type: {type: enum, values: [passed, failed]}}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        );
        let rule =
            format!("    out_of_scope:\n      - {{items: '{items}'{sources}, reason: Why.}}\n");
        let text = concat!(
            "<tyr-item id=\"00000001-0000-4000-8000-00000000000a\" type=\"req\" key=\"R-1\">\nR1\n</tyr-item>\n\n",
            "<tyr-item id=\"00000011-0000-4000-8000-00000000000a\" type=\"test\" key=\"T-1\" level=\"2\">\nT1\n",
            "<tyr-link type=\"verifies\" target=\"00000001-0000-4000-8000-00000000000a\"/>\n</tyr-item>\n\n",
            "<tyr-item id=\"00000012-0000-4000-8000-00000000000a\" type=\"test\" key=\"T-2\" obsolete=\"true\">\nT2\n</tyr-item>\n\n",
            "<tyr-item id=\"00000013-0000-4000-8000-00000000000a\" type=\"test\" key=\"T-3\" level=\"2\">\nT3\n</tyr-item>\n",
        );
        let write = |dir: &str, file: &str, text: &str| {
            std::fs::create_dir_all(top.join(dir)).unwrap();
            std::fs::write(top.join(dir).join(file), text).unwrap();
        };
        write("main", "tyr-model.yaml", &format!("{model}{rule}"));
        write("main", "r.md", text);
        let run = "<tyr-event-source type=\"run\" rig=\"hil\" slot=\"5\" rigs=\"hil, sim\" text=\"t\"/>\n";
        write(
            "main",
            "run.log",
            &(run.to_string() + &event(0x13, "passed")),
        );
        if lib {
            let model = "id: x/lib\nitems:\n  - name: need\nlinks:\n  - {name: needs, from: need, to: need}\n";
            write("lib", "tyr-model.yaml", model);
        }
        let ws = Workspace::open(&top.join("main"), Access::ReadOnly).unwrap();
        (d, ws)
    }

    /// What `events`, `check` and the report say of the rule, each the same, and whether `R-1` is
    /// out of scope by it.
    fn judged(ws: &Workspace) -> (Vec<String>, bool) {
        let paths: Vec<String> = vec!["run.log".into()];
        let args = EventsArgs {
            paths: paths.clone(),
            ..Default::default()
        };
        let r = run(ws, &args).unwrap();
        let told = |ds: &[crate::diagnostic::Diagnostic]| -> Vec<String> {
            (ds.iter())
                .filter(|d| d.message.contains("out_of_scope"))
                .map(|d| format!("{:?} {}: {}", d.severity, d.code.as_str(), d.message))
                .collect()
        };
        let by_events = told(&r.diagnostics);
        let by_check = told(&crate::check::check(&ws.snapshot().world()));
        assert_eq!(by_events, by_check);
        assert_eq!(r.ok, by_events.iter().all(|m| !m.starts_with("Error")));
        let args = crate::api::report::ReportArgs {
            events: paths,
            ..Default::default()
        };
        let report = crate::api::report::report(ws, &args).unwrap();
        let json = serde_json::to_value(&report).unwrap();
        let verdict = &json["verdict"]["events"];
        assert_eq!(verdict["ok"], r.ok, "{verdict}");
        let out = statuses(&r)[0].1 == Status::OutOfScope;
        let of_report = &verdict["types"][0]["through"]["verifies"];
        assert_eq!(!of_report["out_of_scope"].is_null(), out, "{of_report}");
        (by_events, out)
    }

    /// <tyr-item id="5c387d7e-4d02-4110-8099-c76fb125a4f3" type="unittest">
    /// An `out_of_scope` rule of a project alone is an `invalid-query` error of `tyr check`,
    /// `tyr events` and the report's verdict, and puts nothing out of scope, when its `items` ask
    /// for a link type no project here has or a value of a kind a field never holds, or its
    /// `sources` for a value or a source type that no source it takes can have, or treat a field
    /// of several values as one; the model still opens. A rule spelled right holds without a word,
    /// also one for one of two source types, one that asks for no value, and one with a link type
    /// of a listed project. While that project is missing a link type not known is a warning.
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_rule_that_can_never_mean_what_it_says_excuses_nothing() {
        let all = "type == \"req\"";
        for (items, sources, want) in [
            (
                "!linked_from(\"verifes\")",
                None,
                "items: unknown link type 'verifes' (there are: verifies, needs); did you mean 'verifies'?",
            ),
            (
                "!reaches(\"R-1\", \"x\")",
                None,
                "items: unknown link type 'x'",
            ),
            ("key != 3", None, "items: key is text, never 3; write \"3\""),
            (
                "level != \"3\" || type == \"req\"",
                None,
                "items: level is a whole number, never \"3\"; write 3",
            ),
            (
                all,
                Some("rig != \"hill\""),
                "sources: 'hill' is no value of rig (hil, sim); did you mean 'hil'?",
            ),
            (
                all,
                Some("rig != 5"),
                "sources: rig is one of the texts hil, sim, never 5",
            ),
            (
                all,
                Some("rigs != \"hil\""),
                "sources: rigs holds several values: use !(\"hil\" in rigs)",
            ),
            (all, Some("!(3 in rigs)"), "sources: rigs is text, never 3"),
            (all, Some("text != 3"), "sources: text is text, never 3"),
            (
                all,
                Some("slot != true"),
                "sources: slot is a whole number, never true",
            ),
            (
                all,
                Some("type != \"runn\""),
                "sources: 'runn' is no event source its events come from (run, bench); did you mean 'run'?",
            ),
            (
                all,
                Some("type != \"other\""),
                "sources: 'other' is no event source",
            ),
        ] {
            let (_d, ws) = ruled(items, sources, true);
            let (told, out) = judged(&ws);
            let want = format!("Error invalid-query: events 'result': out_of_scope (a): {want}");
            assert!(told.len() == 1 && told[0].starts_with(&want), "{told:?}");
            assert!(!out, "{items} {sources:?}");
        }
        for (items, sources) in [
            ("linked_from(\"verifies\")", None),
            ("!linked_from(\"needs\") && !links_to(\"needs\")", None),
            ("key != \"T-3\" && key != \"\" && line != 3", None),
            ("type == \"req\" || level == 2", None),
            (all, Some("rig == \"hil\" && rig != \"\" && rig != null")),
            (all, Some("type == \"bench\" || slot == 5")),
            (
                all,
                Some("slot != \"5\" && \"hil\" in rigs && size(rigs) == 2"),
            ),
            (all, Some("type in [\"run\", \"bench\"] && text != \"3\"")),
        ] {
            let (_d, ws) = ruled(items, sources, true);
            assert_eq!(judged(&ws), (Vec::new(), true), "{items} {sources:?}");
        }
        let (_d, ws) = ruled("!linked_from(\"nedes\")", None, false);
        let (told, out) = judged(&ws);
        assert!(
            told.len() == 1
                && told[0].starts_with("Warning invalid-query: ")
                && told[0].contains("(project 'x/lib' is not available"),
            "{told:?}"
        );
        assert!(!out);
        let (_d, ws) = ruled("linked_from(\"verifies\")", None, false);
        assert_eq!(judged(&ws), (Vec::new(), true));
    }

    /// <tyr-item id="ab352c91-397b-4eac-b92f-8043d4deac44" type="unittest">
    /// An `out_of_scope` rule that names a key no item of the projects judged has, compared with
    /// `==`, `!=` or `in`, is an `unknown-key` warning of `tyr check` and `tyr events`, and still
    /// holds; the key of an obsolete item counts as there, and a part of a key or a macro's own
    /// variable is not looked at.
    /// <tyr-link type="verifies" target="eafed500-f084-47b6-a198-5bc6b2a00b2b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_rule_that_names_a_key_gone_is_told() {
        for (items, key, out) in [
            ("type == \"req\" && key != \"R-5\"", Some("R-5"), true),
            ("key in [\"R-1\", \"R-7\"]", Some("R-7"), true),
            ("fields.key == \"R-8\"", Some("R-8"), false),
            ("key == \"R-1\" && key != \"T-2\"", None, true),
            (
                "key.startsWith(\"R-\") && !key.endsWith(\"-9\")",
                None,
                true,
            ),
            (
                "[\"x\"].exists(key, key == \"x\") && type == \"req\"",
                None,
                true,
            ),
        ] {
            let (_d, ws) = ruled(items, None, true);
            let want: Vec<String> = (key.iter())
                .map(|k| format!("Warning unknown-key: events 'result': out_of_scope (a): items: no item has the key '{k}': write the one it has now, or take it out of the rule"))
                .collect();
            assert_eq!(judged(&ws), (want, out), "{items}");
        }
    }
}
