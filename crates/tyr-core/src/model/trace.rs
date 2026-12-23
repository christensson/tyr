//! The model's trace schema, said the same way by every front end (ADR 0003): which item
//! types may link to which, in trace order (the most upstream first), and each coverage
//! rule as an obligation in words, with the query that lists the items not meeting it.
//!
//! Pure functions over plain data, without I/O: the web UI feeds them from the `model`
//! operation's JSON, the CLI and the terminal UI from [`Model`].

use super::{Direction, LinkRule, Model, split_qualified};
use crate::diagnostic::Severity;

/// A link rule as the trace reads it: from [`LinkRule`], or from the model's JSON.
#[derive(Debug, Clone, Copy)]
pub struct RuleView<'a> {
    pub name: &'a str,
    /// Source types; empty: any.
    pub from: &'a [String],
    /// Target types; empty: any.
    pub to: &'a [String],
    /// The target is upstream of the source (`direction: up`).
    pub up: bool,
    /// `require_incoming`: each item of the `to` types needs such a link.
    pub incoming: Option<Severity>,
    /// Other link names that meet `require_incoming`.
    pub incoming_any_of: &'a [String],
    /// `require_outgoing`: each item of the `from` types needs such a link.
    pub outgoing: Option<Severity>,
    pub outgoing_any_of: &'a [String],
    pub review: bool,
}

impl<'a> From<&'a LinkRule> for RuleView<'a> {
    fn from(r: &'a LinkRule) -> Self {
        RuleView {
            name: &r.name,
            from: &r.from,
            to: &r.to,
            up: r.direction == Direction::Up,
            incoming: r.require_incoming,
            incoming_any_of: &r.incoming_any_of,
            outgoing: r.require_outgoing,
            outgoing_any_of: &r.outgoing_any_of,
            review: r.review,
        }
    }
}

/// The links one source type may write to one target type.
#[derive(Debug, Clone, PartialEq)]
pub struct TraceEdge {
    pub from: String,
    pub to: String,
    /// One per link name, in the model's order: rules of one name are merged.
    pub links: Vec<EdgeLink>,
}

/// A link name between two types, with what every rule of that name asks of it there.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgeLink {
    pub name: String,
    /// The target is upstream of the source.
    pub up: bool,
    /// Every item of the target type needs such a link (the strictest rule that says so).
    pub incoming: Option<Severity>,
    /// Every item of the source type needs such a link.
    pub outgoing: Option<Severity>,
    /// The link is reviewed: a change to its target makes it suspect.
    pub review: bool,
}

impl EdgeLink {
    /// How strictly a coverage rule asks for this link, either way; `None` when none does.
    pub fn severity(&self) -> Option<Severity> {
        strictest(self.incoming, self.outgoing)
    }
}

/// The stricter of two severities: an error over a warning.
fn strictest(a: Option<Severity>, b: Option<Severity>) -> Option<Severity> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

/// Whether a rule's side (`from` or `to`) names type `t`; an empty side names every type
/// of this project (as [`LinkRule::allows_to`]), none of another.
fn names(side: &[String], t: &str) -> bool {
    (side.is_empty() && split_qualified(t).is_none())
        || side.iter().any(|s| {
            s == t
                || split_qualified(s).is_some_and(|(p, ty)| {
                    ty == "*" && split_qualified(t).is_some_and(|(q, _)| q == p)
                })
        })
}

/// The links between each pair of types that rules name on both sides, in the order the
/// rules first name them. Rules of one name between one pair are merged: a link is required
/// there when any rule of its name (or one whose `any_of` names it) requires it for the
/// pair's target (incoming) or source (outgoing). Rules without `from` or `to` give no edge.
pub fn trace_edges(rules: &[RuleView]) -> Vec<TraceEdge> {
    let mut out: Vec<TraceEdge> = Vec::new();
    for r in rules {
        for f in r.from {
            for t in r.to {
                let k = match out.iter().position(|e| e.from == *f && e.to == *t) {
                    Some(k) => k,
                    None => {
                        out.push(TraceEdge {
                            from: f.clone(),
                            to: t.clone(),
                            links: Vec::new(),
                        });
                        out.len() - 1
                    }
                };
                let edge = &mut out[k];
                match edge.links.iter_mut().find(|l| l.name == r.name) {
                    Some(l) => l.review |= r.review,
                    None => edge.links.push(EdgeLink {
                        name: r.name.to_string(),
                        up: r.up,
                        incoming: None,
                        outgoing: None,
                        review: r.review,
                    }),
                }
            }
        }
    }
    let counts =
        |name: &str, own: &str, also: &[String]| own == name || also.iter().any(|a| a == name);
    for e in &mut out {
        for l in &mut e.links {
            for r in rules {
                if counts(&l.name, r.name, r.incoming_any_of) && names(r.to, &e.to) {
                    l.incoming = strictest(l.incoming, r.incoming);
                }
                if counts(&l.name, r.name, r.outgoing_any_of) && names(r.from, &e.from) {
                    l.outgoing = strictest(l.outgoing, r.outgoing);
                }
            }
        }
    }
    out
}

/// Item types in layers, the most upstream first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layers {
    /// Indices of the types in some edge, by rank: upstream types above the types that link
    /// to them (a `down` link counted the other way round), a cycle broken where few
    /// links turn, each type as near its neighbours as that allows. In a layer, the types
    /// keep their order.
    pub layers: Vec<Vec<usize>>,
    /// Types in no edge: no rule names them on both sides (not traced).
    pub untraced: Vec<usize>,
    /// The pairs (downstream, upstream) turned to break a cycle: the upstream type is in a
    /// lower layer than the one linking to it.
    pub turned: Vec<(usize, usize)>,
}

impl Layers {
    /// The traced types in trace order: layer after layer.
    pub fn order(&self) -> impl Iterator<Item = usize> + '_ {
        self.layers.iter().flatten().copied()
    }
}

/// The types `live` in an order where few arcs `(upper, lower)` point back: the greedy
/// feedback arc set of Eades, Lin and Smyth (1993). Sinks go to the end, sources to the
/// front, else the type with the most arcs out less in; ties by the lower index.
fn fas_order(n: usize, arcs: &[(usize, usize)], live: &[bool]) -> Vec<usize> {
    let mut alive = live.to_vec();
    let (mut ins, mut outs) = (vec![0i32; n], vec![0i32; n]);
    for &(u, v) in arcs {
        outs[u] += 1;
        ins[v] += 1;
    }
    let take = |v: usize, alive: &mut [bool], ins: &mut [i32], outs: &mut [i32]| {
        alive[v] = false;
        for &(a, b) in arcs {
            if a == v && alive[b] {
                ins[b] -= 1;
            } else if b == v && alive[a] {
                outs[a] -= 1;
            }
        }
    };
    let (mut front, mut back) = (Vec::new(), Vec::new());
    loop {
        let mut moved = true;
        while moved {
            moved = false;
            while let Some(v) = (0..n).find(|&v| alive[v] && outs[v] == 0) {
                take(v, &mut alive, &mut ins, &mut outs);
                back.push(v);
                moved = true;
            }
            while let Some(v) = (0..n).find(|&v| alive[v] && ins[v] == 0) {
                take(v, &mut alive, &mut ins, &mut outs);
                front.push(v);
                moved = true;
            }
        }
        let best = (0..n)
            .filter(|&v| alive[v])
            .max_by_key(|&v| (outs[v] - ins[v], std::cmp::Reverse(v)));
        let Some(v) = best else { break };
        take(v, &mut alive, &mut ins, &mut outs);
        front.push(v);
    }
    front.extend(back.into_iter().rev());
    front
}

/// The layers of `n` types joined by `edges` (source, target, the target upstream). A cycle
/// is broken where few links turn (a greedy feedback arc set, not always the fewest); each type then takes
/// the longest chain of links above it as its rank and moves, within the room its
/// neighbours leave, towards the side with more of them, which shortens links. Self links
/// do not count.
pub fn layers(n: usize, edges: &[(usize, usize, bool)]) -> Layers {
    // Arcs (upper, lower): the target of an up link is above its source.
    let mut arcs: Vec<(usize, usize)> = Vec::new();
    let mut traced = vec![false; n];
    for &(a, b, up) in edges.iter().filter(|e| e.0 < n && e.1 < n) {
        traced[a] = true;
        traced[b] = true;
        let arc = if up { (b, a) } else { (a, b) };
        if a != b && !arcs.contains(&arc) {
            arcs.push(arc);
        }
    }
    let seq = fas_order(n, &arcs, &traced);
    let mut at = vec![0; n];
    for (i, &v) in seq.iter().enumerate() {
        at[v] = i;
    }
    // Acyclic: an arc pointing back in the order is turned.
    let mut out = Layers::default();
    let mut dag: Vec<(usize, usize)> = Vec::new();
    for &(u, v) in &arcs {
        let arc = if at[u] < at[v] {
            (u, v)
        } else {
            out.turned.push((v, u));
            (v, u)
        };
        if !dag.contains(&arc) {
            dag.push(arc);
        }
    }
    // Longest path, in the order (every arc points forward in it).
    let mut rank = vec![0usize; n];
    for &v in &seq {
        rank[v] = (dag.iter())
            .filter(|a| a.1 == v)
            .map(|a| rank[a.0] + 1)
            .max()
            .unwrap_or(0);
    }
    // Shorter links: a type with more neighbours below than above moves down as far as
    // they allow, one with more above moves up; repeated until none moves. Each move
    // shortens the links in all, so this ends; the cap only bounds the work.
    for _ in 0..=n {
        let mut moved = false;
        for v in (0..n).filter(|&v| traced[v]) {
            let above = dag.iter().filter(|a| a.1 == v).map(|a| rank[a.0]);
            let below = dag.iter().filter(|a| a.0 == v).map(|a| rank[a.1]);
            let (na, nb) = (above.clone().count(), below.clone().count());
            let r = if nb > na {
                below.min().map_or(rank[v], |b| b - 1)
            } else if na > nb {
                above.max().map_or(rank[v], |a| a + 1)
            } else {
                rank[v]
            };
            if r != rank[v] {
                rank[v] = r;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    // Ranks no type holds any more are closed up.
    let mut used: Vec<usize> = (0..n).filter(|&v| traced[v]).map(|v| rank[v]).collect();
    used.sort_unstable();
    used.dedup();
    out.layers = vec![Vec::new(); used.len()];
    for v in 0..n {
        if traced[v] {
            let l = used.binary_search(&rank[v]).unwrap_or(0);
            out.layers[l].push(v);
        } else {
            out.untraced.push(v);
        }
    }
    out
}

/// The trace schema of a model: its types, the edges between them and their layers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Schema {
    /// The model's item types in its order, then the other projects' types the rules name.
    pub types: Vec<String>,
    pub edges: Vec<TraceEdge>,
    /// Over `types`.
    pub layers: Layers,
}

impl Schema {
    /// The schema of the item types `items` (in the model's order) and the link rules.
    pub fn new(items: &[String], rules: &[RuleView]) -> Schema {
        let edges = trace_edges(rules);
        let mut types: Vec<String> = items.to_vec();
        for e in &edges {
            for t in [&e.from, &e.to] {
                if !types.contains(t) {
                    types.push(t.clone());
                }
            }
        }
        let at = |t: &str| types.iter().position(|x| x == t).unwrap_or(0);
        let pairs: Vec<(usize, usize, bool)> = edges
            .iter()
            .map(|e| (at(&e.from), at(&e.to), e.links.iter().any(|l| l.up)))
            .collect();
        let layers = layers(types.len(), &pairs);
        Schema {
            types,
            edges,
            layers,
        }
    }

    /// The types that write links (the matrix's rows), in trace order.
    pub fn sources(&self) -> Vec<&str> {
        self.in_order(|t| self.edges.iter().any(|e| e.from == t))
    }

    /// The types that links go to (the matrix's columns), in trace order.
    pub fn targets(&self) -> Vec<&str> {
        self.in_order(|t| self.edges.iter().any(|e| e.to == t))
    }

    /// The types in no edge, in the model's order.
    pub fn untraced(&self) -> Vec<&str> {
        (self.layers.untraced.iter())
            .map(|&i| self.types[i].as_str())
            .collect()
    }

    /// The links from `from` to `to`, if a rule allows any.
    pub fn edge(&self, from: &str, to: &str) -> Option<&TraceEdge> {
        self.edges.iter().find(|e| e.from == from && e.to == to)
    }

    fn in_order(&self, keep: impl Fn(&str) -> bool) -> Vec<&str> {
        (self.layers.order())
            .map(|i| self.types[i].as_str())
            .filter(|t| keep(t))
            .collect()
    }
}

/// A coverage rule: the items of some types need a link of some name to or from items of
/// other types.
#[derive(Debug, Clone, PartialEq)]
pub struct Obligation {
    /// The types whose items need the link; empty: every type.
    pub subjects: Vec<String>,
    /// The link that meets it, then the other names that also do (`any_of`).
    pub links: Vec<String>,
    /// The types at the link's other end; empty: any.
    pub others: Vec<String>,
    /// The subjects are the link's targets (`require_incoming`), else its sources.
    pub incoming: bool,
    /// An error (required) or a warning (wanted) for an item without the link.
    pub severity: Severity,
    /// The items that do not need it (`except`; ADR 0049).
    pub exceptions: Vec<super::Exception>,
}

/// A piece of an obligation's sentence, for front ends that style the names.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    /// An item type, as rules write it (`project:type` for another project's).
    Type(String),
    /// A link name.
    Link(String),
}

impl Obligation {
    /// The sentence in pieces: "Every ", Type `sw_req`, " needs a ", Link `refines`, …
    pub fn parts(&self) -> Vec<Part> {
        let text = |s: &str| Part::Text(s.to_string());
        let mut out = vec![text("Every ")];
        if self.subjects.is_empty() {
            out.push(text("item"));
        }
        for (i, t) in self.subjects.iter().enumerate() {
            if i > 0 {
                out.push(text(" and every "));
            }
            out.push(Part::Type(t.clone()));
        }
        // "an implements link", "a refines link".
        let vowel = (self.links.first()).is_some_and(|l| l.starts_with(['a', 'e', 'i', 'o', 'u']));
        out.push(text(if vowel { " needs an " } else { " needs a " }));
        for (i, l) in self.links.iter().enumerate() {
            if i > 0 {
                out.push(text(" or "));
            }
            out.push(Part::Link(l.clone()));
        }
        out.push(text(if self.incoming {
            " link from "
        } else {
            " link to "
        }));
        if self.others.is_empty() {
            out.push(text("any item"));
        }
        let n = self.others.len();
        for (i, t) in self.others.iter().enumerate() {
            if i > 0 {
                out.push(text(if i + 1 == n { " or " } else { ", " }));
            }
            out.push(Part::Type(t.clone()));
        }
        match self.exceptions.len() {
            0 => {}
            1 => out.push(text(", with 1 exception")),
            n => out.push(Part::Text(format!(", with {n} exceptions"))),
        }
        out
    }

    /// The rule in words, without a final period: "Every sw_req and every sys_req needs a
    /// verifies link from test".
    pub fn sentence(&self) -> String {
        self.parts()
            .into_iter()
            .map(|p| match p {
                Part::Text(s) | Part::Type(s) | Part::Link(s) => s,
            })
            .collect()
    }

    /// The rule of a requirement that is off, in words: "sw_req: verifies link from test".
    pub fn not_required(&self) -> String {
        let subjects = match self.subjects.is_empty() {
            true => "any".to_string(),
            false => self.subjects.join(", "),
        };
        let others = match self.others.is_empty() {
            true => "any item".to_string(),
            false => self.others.join(", "),
        };
        format!(
            "{subjects}: {} link {} {others}",
            self.links.join(" or "),
            if self.incoming { "from" } else { "to" }
        )
    }

    /// `required` for an error, `wanted` for a warning.
    pub fn severity_word(&self) -> &'static str {
        match self.severity {
            Severity::Error => "required",
            Severity::Warning => "wanted",
        }
    }

    /// The query (as `tyr list --query` takes it) for this project's items that have no link
    /// of the rule's names: `type == "sw_req" && !linked_from("verifies")`. It is close to
    /// coverage, not the same: a link of those names counts whatever the type at its other
    /// end, also from or to an obsolete or missing item, so it may list fewer items than
    /// coverage counts. Another project's types among the subjects are left out; `None`
    /// when no subject is left. The rule's exceptions are not in it: with them ask
    /// [`crate::exceptions::uncovered_query`].
    pub fn uncovered_query(&self) -> Option<String> {
        let subjects: Vec<&String> = (self.subjects.iter())
            .filter(|t| split_qualified(t).is_none())
            .collect();
        if subjects.is_empty() && !self.subjects.is_empty() {
            return None;
        }
        let q = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let mut parts = Vec::new();
        match subjects.len() {
            0 => {}
            1 => parts.push(format!("type == {}", q(subjects[0]))),
            _ => parts.push(format!(
                "({})",
                (subjects.iter())
                    .map(|t| format!("type == {}", q(t)))
                    .collect::<Vec<_>>()
                    .join(" || ")
            )),
        }
        let f = if self.incoming {
            "linked_from"
        } else {
            "links_to"
        };
        parts.extend(self.links.iter().map(|l| format!("!{f}({})", q(l))));
        Some(parts.join(" && "))
    }
}

/// The types at the other end of the links that meet rule `rule`'s obligation (`incoming`:
/// the sources), of the rules of its names that can reach its subjects; empty when one of
/// them allows any type there.
pub(crate) fn other_types(model: &Model, rule: &LinkRule, incoming: bool) -> Vec<String> {
    let (subjects, also) = if incoming {
        (&rule.to, &rule.incoming_any_of)
    } else {
        (&rule.from, &rule.outgoing_any_of)
    };
    let counted = |r: &&LinkRule| r.name == rule.name || also.contains(&r.name);
    let fits = |r: &&LinkRule| {
        subjects.is_empty()
            || subjects.iter().any(|t| {
                if incoming {
                    r.allows_to(t)
                } else {
                    r.allows_from(t)
                }
            })
    };
    let mut others: Vec<String> = Vec::new();
    for r in model.links.iter().filter(counted).filter(fits) {
        let side = if incoming { &r.from } else { &r.to };
        if side.is_empty() {
            return Vec::new();
        }
        for t in side {
            if !others.contains(t) {
                others.push(t.clone());
            }
        }
    }
    others
}

impl Model {
    /// The coverage rules in `check`'s order: per link rule, `require_incoming` then
    /// `require_outgoing`. Rules switched off are left out.
    pub fn obligations(&self) -> Vec<Obligation> {
        let mut out = Vec::new();
        for rule in &self.links {
            for incoming in [true, false] {
                let (severity, subjects, also) = if incoming {
                    (rule.require_incoming, &rule.to, &rule.incoming_any_of)
                } else {
                    (rule.require_outgoing, &rule.from, &rule.outgoing_any_of)
                };
                let Some(severity) = severity else { continue };
                out.push(Obligation {
                    subjects: subjects.clone(),
                    links: std::iter::once(&rule.name).chain(also).cloned().collect(),
                    others: other_types(self, rule, incoming),
                    incoming,
                    severity,
                    exceptions: rule.exceptions(incoming).to_vec(),
                });
            }
        }
        out
    }

    /// The requirements written `severity: off` with exceptions, as obligations: no
    /// coverage rules, but `tyr events` reads their exceptions (ADR 0049).
    pub fn exceptions_only(&self) -> Vec<Obligation> {
        let mut out = Vec::new();
        for rule in &self.links {
            for incoming in [true, false] {
                let (severity, subjects, also) = if incoming {
                    (rule.require_incoming, &rule.to, &rule.incoming_any_of)
                } else {
                    (rule.require_outgoing, &rule.from, &rule.outgoing_any_of)
                };
                let exceptions = rule.exceptions(incoming);
                if severity.is_none() && !exceptions.is_empty() {
                    out.push(Obligation {
                        subjects: subjects.clone(),
                        links: std::iter::once(&rule.name).chain(also).cloned().collect(),
                        others: other_types(self, rule, incoming),
                        incoming,
                        severity: Severity::Warning,
                        exceptions: exceptions.to_vec(),
                    });
                }
            }
        }
        out
    }

    /// The model's trace schema: its item types and link rules in trace order.
    pub fn trace(&self) -> Schema {
        let items: Vec<String> = self.items.iter().map(|i| i.name.clone()).collect();
        let rules: Vec<RuleView> = self.links.iter().map(RuleView::from).collect();
        Schema::new(&items, &rules)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn load(text: &str) -> Model {
        Model::from_str(text, Path::new("/proj"), Path::new("/proj/tyr-model.yaml")).unwrap()
    }

    fn example(name: &str) -> Model {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(name);
        Model::load(&root.join("tyr-model.yaml")).unwrap()
    }

    fn names(s: &Schema, l: &[Vec<usize>]) -> Vec<Vec<String>> {
        l.iter()
            .map(|x| x.iter().map(|&i| s.types[i].clone()).collect())
            .collect()
    }

    /// <tyr-item id="59b20aca-ac0d-45a0-8884-c3820692dd80" type="unittest">
    /// Item types are put in layers upstream first: a `down` link counts the other way
    /// round, a cycle of two puts the first of the model above, a type linked to one below
    /// sits right above it, a type keeps the model's order in its layer, and a type no
    /// rule names on both sides is apart as not traced; brake's matrix goes from the
    /// customer requirements of the other project down to the tests.
    /// <tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn layers_go_upstream_first() {
        // 0 ← 1 ← 2 (up), 3 → 2 down (so 2 is below 3, and 3 right above it), 4 alone, a
        // cycle 5 ↔ 6 (5 first in the model, so above).
        let l = layers(
            7,
            &[
                (1, 0, true),
                (2, 1, true),
                (3, 2, false),
                (5, 6, true),
                (6, 5, true),
                (1, 1, true),
            ],
        );
        assert_eq!(l.layers, [vec![0, 5], vec![1, 3, 6], vec![2]]);
        assert_eq!(l.untraced, [4]);
        assert_eq!(l.order().collect::<Vec<_>>(), [0, 5, 1, 3, 6, 2]);
        assert_eq!(l.turned, [(5, 6)]);

        let brake = example("brake").trace();
        assert_eq!(
            names(&brake, &brake.layers.layers),
            [
                vec!["tyr/brake-customer-reqs:customer_req"],
                vec!["sys_req"],
                vec!["sw_req"],
                vec!["test"],
            ]
        );
        assert_eq!(brake.untraced(), ["note"]);
        assert_eq!(brake.sources(), ["sys_req", "sw_req", "test"]);
        assert_eq!(
            brake.targets(),
            ["tyr/brake-customer-reqs:customer_req", "sys_req", "sw_req"]
        );
        assert!(brake.edge("sw_req", "test").is_none());
    }

    /// <tyr-item id="c19b5089-ec96-4cff-bcee-f90145e08807" type="unittest">
    /// A model with a cycle of two and one of three through the type every other links to
    /// turns one link, the fewest here, whatever the order of its types, and keeps that type
    /// on top, under the other project's type it links to.
    /// <tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn cycles_turn_few_links() {
        // (link, from, to), every link up: goal ↔ risk, goal → risk → control → goal.
        let pairs = [
            ("refines", "spec", "goal"),
            ("refines", "design", "goal"),
            ("refines", "design", "spec"),
            ("refines", "design", "design"),
            ("relates", "design", "design"),
            ("refines", "part", "design"),
            ("refines", "part", "goal"),
            ("refines", "control", "goal"),
            ("relates", "risk", "goal"),
            ("relates", "goal", "risk"),
            ("relates", "risk", "control"),
            ("covers", "part", "control"),
            ("covers", "goal", "org/lib:clause"),
            ("covers", "spec", "org/lib:clause"),
        ];
        let sides: Vec<(Vec<String>, Vec<String>)> = (pairs.iter())
            .map(|p| (vec![p.1.to_string()], vec![p.2.to_string()]))
            .collect();
        let rules: Vec<RuleView> = (pairs.iter().zip(&sides))
            .map(|(p, (from, to))| RuleView {
                name: p.0,
                from,
                to,
                up: true,
                incoming: None,
                incoming_any_of: &[],
                outgoing: None,
                outgoing_any_of: &[],
                review: false,
            })
            .collect();
        let types = ["goal", "spec", "design", "part", "risk", "control", "memo"];
        let schema = |order: &[&str]| {
            let items: Vec<String> = order.iter().map(|t| t.to_string()).collect();
            Schema::new(&items, &rules)
        };
        let s = schema(&types);
        let at = |t: &str| s.types.iter().position(|x| x == t).unwrap();
        assert_eq!(
            names(&s, &s.layers.layers),
            [
                vec!["org/lib:clause"],
                vec!["goal"],
                vec!["spec", "control"],
                vec!["design", "risk"],
                vec!["part"],
            ]
        );
        assert_eq!(s.layers.turned, [(at("goal"), at("risk"))]);
        assert_eq!(s.untraced(), ["memo"]);
        // Listed in another order, the types still turn one link, goal still on top.
        let mut back = types;
        back.reverse();
        let s = schema(&back);
        assert_eq!(s.layers.turned.len(), 1);
        assert_eq!(names(&s, &s.layers.layers[1..2]), [vec!["goal"]]);
    }

    /// <tyr-item id="b3489335-e27d-4f72-a7e0-9d85cc9f541b" type="unittest">
    /// Rules of one link name between one pair of types are one edge: a link stated twice,
    /// once for coverage, is required where the second rule asks for it and only there,
    /// and a rule whose `any_of` names the link makes it required too; a rule over any type
    /// asks nothing of another project's types.
    /// <tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rules_of_one_name_merge() {
        let m = load(concat!(
            "id: org/me\nexternals:\n  - {id: org/x, path: ../x}\n",
            "items:\n  - name: stk\n  - name: sw\n  - name: test\n  - name: reg\n",
            "links:\n",
            "  - {name: relates, from: stk, to: org/x:req, direction: down}\n",
            "  - {name: relates, direction: down, require_incoming: true}\n",
            "  - {name: refines, from: sw, to: [stk, sw], direction: up}\n",
            "  - {name: refines, from: sw, to: stk, direction: up, require_incoming: true}\n",
            "  - {name: verifies, from: test, to: sw, direction: up, require_outgoing: warn, review: true}\n",
            "  - {name: complies, from: stk, to: reg, direction: up}\n",
            "  - name: satisfies\n    from: stk\n    to: reg\n    direction: up\n",
            "    require_incoming: {any_of: [satisfies, complies]}\n",
        ));
        let s = m.trace();
        let refines = &s.edge("sw", "stk").unwrap().links;
        assert_eq!(refines.len(), 1);
        assert_eq!(refines[0].incoming, Some(Severity::Error));
        assert_eq!(refines[0].severity(), Some(Severity::Error));
        let own = &s.edge("sw", "sw").unwrap().links[0];
        assert_eq!((own.incoming, own.outgoing), (None, None));
        let v = &s.edge("test", "sw").unwrap().links[0];
        assert_eq!((v.outgoing, v.review), (Some(Severity::Warning), true));
        let reg = &s.edge("stk", "reg").unwrap().links;
        assert_eq!(
            reg.iter()
                .map(|l| (l.name.as_str(), l.incoming))
                .collect::<Vec<_>>(),
            [
                ("complies", Some(Severity::Error)),
                ("satisfies", Some(Severity::Error))
            ]
        );
        let ext = &s.edge("stk", "org/x:req").unwrap().links[0];
        assert_eq!((ext.incoming, ext.outgoing), (None, None));
        assert_eq!(s.edges.len(), 5);
    }

    /// <tyr-item id="b7e14a58-e92c-400a-a240-8e65fc2d95cd" type="unittest">
    /// Each coverage rule reads as a sentence naming the types that need the link, the
    /// link and its alternatives, and the types at the other end, or any; rules switched
    /// off are left out, a warning reads wanted, and the query lists the items without
    /// the link (another project's types left out of it, none when only those).
    /// <tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn obligations_read_as_sentences() {
        let m = load(concat!(
            "id: org/me\nexternals:\n  - {id: org/regs, path: ../regs}\n",
            "items:\n  - name: stk\n  - name: sw\n  - name: unittest\n  - name: integrationtest\n",
            "links:\n",
            "  - {name: verifies, from: [unittest, integrationtest], to: sw, direction: up, require_incoming: true}\n",
            "  - {name: refines, from: sw, to: stk, direction: up, require_outgoing: warn, require_incoming: false}\n",
            "  - name: complies\n    from: stk\n    to: org/regs:reg\n    direction: up\n",
            "    require_incoming: {any_of: [complies, satisfies], severity: warn}\n",
            "  - {name: satisfies, from: sw, to: org/regs:reg, direction: up}\n",
            "  - {name: relates, direction: down, require_outgoing: true}\n",
        ));
        let o = m.obligations();
        let said: Vec<(String, &str, Option<String>)> = o
            .iter()
            .map(|o| (o.sentence(), o.severity_word(), o.uncovered_query()))
            .collect();
        assert_eq!(
            said,
            [
                (
                    "Every sw needs a verifies link from unittest or integrationtest".into(),
                    "required",
                    Some(r#"type == "sw" && !linked_from("verifies")"#.into())
                ),
                (
                    "Every sw needs a refines link to stk".into(),
                    "wanted",
                    Some(r#"type == "sw" && !links_to("refines")"#.into())
                ),
                (
                    "Every org/regs:reg needs a complies or satisfies link from stk or sw".into(),
                    "wanted",
                    None
                ),
                (
                    "Every item needs a relates link to any item".into(),
                    "required",
                    Some(r#"!links_to("relates")"#.into())
                ),
            ]
        );
        assert_eq!(
            o[2].parts()[1..4],
            [
                Part::Type("org/regs:reg".into()),
                Part::Text(" needs a ".into()),
                Part::Link("complies".into())
            ]
        );
        let two = Obligation {
            subjects: vec!["sw".into(), "sys".into()],
            links: vec!["verifies".into()],
            others: vec!["a".into(), "b".into(), "c".into()],
            incoming: true,
            severity: Severity::Error,
            exceptions: Vec::new(),
        };
        assert_eq!(
            two.sentence(),
            "Every sw and every sys needs a verifies link from a, b or c"
        );
        assert_eq!(
            two.uncovered_query().unwrap(),
            r#"(type == "sw" || type == "sys") && !linked_from("verifies")"#
        );
        let mixed = Obligation {
            subjects: vec!["sw".into(), "org/regs:reg".into()],
            ..two
        };
        assert_eq!(
            mixed.uncovered_query().unwrap(),
            r#"type == "sw" && !linked_from("verifies")"#
        );
    }
}
