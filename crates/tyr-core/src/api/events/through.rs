//! The status of each item the targets of an event type link to, from their outcomes: the
//! links of `outcome.through`, followed one step (ADR 0044).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::runs::{InRuns, Runs};
use super::scope::Scope;
use super::{
    Ev, Judged, LinkException, Linking, Status, StatusRow, Through, Verdict, WithoutResult,
    external,
};
use crate::api::history::Mark;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::{ItemRef, WorldEdge};
use crate::model::EventType;
use crate::review::{LinkReview, edge_review};

impl Judged<'_> {
    /// The status of each item the targets of `def` link to with `link`, and of each item
    /// of a type such links may reach that none does.
    pub(super) fn through(
        &self,
        def: &EventType,
        link: &str,
        outcomes: &HashMap<ItemRef, Option<Verdict>>,
        events: &BTreeMap<ItemRef, Vec<&Ev>>,
        (scope, runs): (&Scope, &Runs),
    ) -> Through {
        let w = &self.world;
        let ws = self.ws;
        // The link, and the types it may reach from a target, by the rules of the model
        // it is of: this one, or for `PROJECT:LINK` that project's (ADR 0047).
        let via = external::Via::new(w, &ws.project().model, def, link);
        let mut linking: BTreeMap<ItemRef, Vec<ItemRef>> = BTreeMap::new();
        // The suspect links, by their ends, as `check` finds them.
        let mut suspect: HashSet<(ItemRef, ItemRef)> = HashSet::new();
        for (k, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            for (i, it) in m.project.items.iter().enumerate() {
                let r = ItemRef {
                    project: k,
                    item: i,
                };
                if it.obsolete || m.graph.is_copy(i) || !def.targets_type(&w.type_name(r, 0)) {
                    continue;
                }
                for e in w.edges(r).iter().filter(|e| e.outgoing) {
                    if via.meets(r, &w.link(e).link_type) && !w.item(e.other).obsolete {
                        let list = linking.entry(e.other).or_default();
                        if !list.contains(&r) {
                            list.push(r);
                        }
                        if edge_review(w, r, e) == Some(LinkReview::Suspect) {
                            suspect.insert((r, e.other));
                        }
                    }
                }
            }
        }
        // The link from target `t` to item `x` and where its review stands: of several, one that
        // waits.
        let link_of = |t: ItemRef, x: ItemRef| {
            let of = |e: &WorldEdge| {
                let review = edge_review(w, t, e)?;
                let mark = Mark {
                    item: t,
                    link: e.link,
                    target: x,
                };
                Some((mark, review))
            };
            (w.edges(t).iter())
                .filter(|e| e.outgoing && e.other == x && via.meets(t, &w.link(e).link_type))
                .filter_map(of)
                .min_by_key(|(m, r)| (*r == LinkReview::Current, m.link))
        };
        for (k, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            for (i, it) in m.project.items.iter().enumerate() {
                let r = ItemRef {
                    project: k,
                    item: i,
                };
                if via.reaches(&w.type_name(r, 0)) && !it.obsolete && !m.graph.is_copy(i) {
                    linking.entry(r).or_default();
                }
            }
        }
        // Those that need no link by the rules of the model the link is of (ADR 0049).
        let without: Vec<ItemRef> = (linking.iter())
            .filter(|(_, from)| from.is_empty())
            .map(|(&x, _)| x)
            .collect();
        let excepted = match via.project.unwrap_or(Some(0)) {
            Some(k) => crate::exceptions::Incoming::new(w, k, &via.name, &without),
            None => Default::default(),
        };
        // An item here that no target links to, but a test of a project that uses this one
        // does (ADR 0048): linked, as coverage has it, and without a result in this run.
        let users = crate::users::Users::new(w);
        let model = &ws.project().model;
        let counts = |name: &str, from: &str, to: &str| {
            name == via.name
                && def.targets_type(from)
                && (model.links.iter())
                    .any(|l| l.name == name && l.allows_from(from) && l.allows_to(to))
        };
        let elsewhere = |x: ItemRef| match via.project.is_none() && x.is_local() {
            true => users.linking(x.item, &counts),
            false => Vec::new(),
        };
        let mut items: Vec<StatusRow> = (linking.into_iter())
            .map(|(x, from)| {
                let own = scope.rule(x);
                let mut targets: Vec<Linking> = (from.iter())
                    .map(|&t| {
                        // Judged for this item: in the runs that both are in scope of.
                        let of = events.get(&t).filter(|_| outcomes.contains_key(&t));
                        let (outcome, runs_of) = match of {
                            Some(ev) => runs.judge(scope, t, &[x], ev),
                            None => (Verdict::None, InRuns::default()),
                        };
                        let since = match (outcome, of) {
                            (Verdict::Pass, Some(ev)) => {
                                self.since_in(runs, &runs_of.needed, t, Some((x, &via)), ev)
                            }
                            _ => Default::default(),
                        };
                        let younger = since.younger.unwrap_or_default();
                        let mut l = Linking {
                            name: self.name(t),
                            id: w.item(t).id.clone(),
                            at: t,
                            outcome,
                            // Out of scope without an event: left out of the status.
                            out_of_scope: match of.is_some() {
                                true => None,
                                false => scope.rule(t).or_else(|| {
                                    (own.is_none() && !runs.is_empty())
                                        .then(|| scope.rule_of_all(t, &[x]))
                                        .flatten()
                                }),
                            },
                            missing_in: runs.names(&runs_of.missing),
                            suspect: suspect.contains(&(t, x)),
                            changed_since: since.commits,
                            changed: since.changed,
                            linked_since: younger.commits,
                            linked_as: younger.was,
                            unreviewed: false,
                            link: link_of(t, x),
                            review: None,
                            reviewed_in: None,
                        };
                        l.unreviewed = l.passes_unreviewed();
                        l
                    })
                    .collect();
                targets.sort_by(|a, b| (a.outcome, &a.name).cmp(&(b.outcome, &b.name)));
                let judged: Vec<&Linking> = targets
                    .iter()
                    .filter(|t| t.out_of_scope.is_none())
                    .collect();
                let has = |v: Verdict| judged.iter().any(|t| t.outcome == v);
                let status = if judged.is_empty() {
                    Status::NoLink
                } else if has(Verdict::Fail) {
                    Status::Fail
                } else if judged.iter().all(|t| t.outcome == Verdict::Pass) {
                    match judged.iter().any(|t| t.outdated()) {
                        true => Status::OutdatedPass,
                        false => Status::Pass,
                    }
                } else if has(Verdict::NotConcluded) {
                    Status::NotConcluded
                } else if has(Verdict::Pass) || has(Verdict::Partly) {
                    Status::Partly
                } else {
                    Status::None
                };
                // Out of scope only where nothing was judged to pass, as it reads now, or fail
                // (ADR 0046).
                let excused = own.is_some() || (!targets.is_empty() && judged.is_empty());
                // An exception holds in every run, so it is said before the run's rules.
                let exception = excepted.of(x).filter(|_| status == Status::NoLink);
                let status = match status {
                    Status::NoLink if exception.is_some() => Status::NoLinkNeeded,
                    Status::Partly | Status::None | Status::NoLink | Status::OutdatedPass
                        if excused =>
                    {
                        Status::OutOfScope
                    }
                    s => s,
                };
                let status = match status {
                    Status::NoLink => {
                        targets.extend(elsewhere(x).into_iter().map(|t| Linking {
                            name: self.name(t),
                            id: w.item(t).id.clone(),
                            at: t,
                            outcome: Verdict::None,
                            out_of_scope: None,
                            missing_in: Vec::new(),
                            suspect: false,
                            unreviewed: false,
                            changed_since: Vec::new(),
                            changed: Vec::new(),
                            linked_since: Vec::new(),
                            linked_as: None,
                            link: link_of(t, x),
                            review: None,
                            reviewed_in: None,
                        }));
                        match targets.is_empty() {
                            true => Status::NoLink,
                            false => Status::None,
                        }
                    }
                    s => s,
                };
                StatusRow {
                    item: self.ws.summary_ref(x),
                    at: x,
                    untested_in: Vec::new(),
                    untested_by: Vec::new(),
                    status,
                    // Only where the rule changed the status: a fail stays a fail.
                    out_of_scope: own.filter(|_| status == Status::OutOfScope),
                    exception,
                    matched_by: own
                        .filter(|_| !matches!(status, Status::OutOfScope | Status::NoLinkNeeded)),
                    beside: Vec::new(),
                    targets,
                    fields: BTreeMap::new(),
                }
            })
            .collect();
        let without = |r: &StatusRow| r.item.project.is_none() && r.status == Status::NoLink;
        let may_be_in = match via.project.is_none() && items.iter().any(without) {
            true => users.unknown.iter().map(|p| p.to_string()).collect(),
            false => Vec::new(),
        };
        items.sort_by(|a, b| {
            (a.status, a.item.name(), &a.item.id).cmp(&(b.status, b.item.name(), &b.item.id))
        });
        let mut counts = BTreeMap::new();
        for i in &items {
            *counts.entry(i.status).or_insert(0) += 1;
        }
        let exceptions = (excepted.exceptions.iter().enumerate())
            .map(|(k, e)| LinkException {
                items: e.items.clone(),
                reason: e.reason.clone(),
                count: items.iter().filter(|i| i.exception == Some(k)).count(),
            })
            .collect();
        Through {
            link: link.to_string(),
            exceptions,
            may_be_in,
            pass_unreviewed: items.iter().filter(|i| i.passes_unreviewed()).count(),
            pass_younger: items.iter().filter(|i| i.passes_younger()).count(),
            items,
            counts,
            matching: None,
            groups: Vec::new(),
            groups_overlap: false,
            left_out: 0,
        }
    }
    /// The results, passed or failed, that a rule of `scope` naming `sources` puts out of scope
    /// of the very run they are from: of a target it excuses, or whose every item, through the
    /// links of `def`, a rule does and it one of them. A rule without `sources` holds for the
    /// whole project and says nothing of a run: it gives no warning. One warning for each source and rule; the results count all the same
    /// (ADR 0046). `numbers` are the sources by their numbers in the section.
    pub(super) fn out_of_their_scope(
        &self,
        def: &EventType,
        by_target: &BTreeMap<ItemRef, Vec<&Ev>>,
        numbers: &HashMap<usize, usize>,
        scope: &mut Scope,
    ) -> Vec<Diagnostic> {
        // Of each source and rule the targets, and whether the rule matches the target itself.
        let mut found: BTreeMap<(usize, usize), Vec<(String, bool)>> = BTreeMap::new();
        let through = match &def.outcome {
            Some(o) if (0..scope.rules.len()).any(|r| scope.is_about_runs(r)) => &o.through,
            _ => return Vec::new(),
        };
        let w = &self.world;
        let vias: Vec<external::Via> = (through.iter())
            .map(|l| external::Via::new(w, &self.ws.project().model, def, l))
            .collect();
        for (&t, events) in by_target {
            let judged: BTreeSet<usize> = (events.iter())
                .filter(|e| matches!(e.outcome, Some(Verdict::Pass | Verdict::Fail)))
                .filter_map(|e| e.source)
                .collect();
            let items = self.judged_items(t, &vias);
            for s in judged {
                let n = numbers[&s];
                let all = || {
                    let rules: Option<Vec<usize>> = (items.iter())
                        .map(|&x| scope.rule_of_source(x, n))
                        .collect();
                    rules?.into_iter().find(|&r| scope.is_about_runs(r))
                };
                let own = scope
                    .rule_of_source(t, n)
                    .filter(|&r| scope.is_about_runs(r));
                if let Some(r) = own.or_else(all) {
                    let of = found.entry((s, r)).or_default();
                    of.push((self.name(t), own.is_some()));
                }
            }
        }
        found
            .keys()
            .for_each(|(_, r)| scope.rules[*r].warned = true);
        (found.into_iter())
            .map(|((s, r), mut of)| {
                const SHOWN: usize = 5;
                of.sort();
                let one = of.len() == 1;
                let (result, count) = match one {
                    true => ("a result", "it counts"),
                    false => ("results", "they count"),
                };
                let (them, links) = match one {
                    true => ("it", "it links to"),
                    false => ("them", "they link to"),
                };
                let what = match (of.iter().all(|x| x.1), of.iter().any(|x| x.1)) {
                    (true, _) => them.to_string(),
                    (_, false) => format!("what {links}"),
                    _ => format!("{them}, or what {links},"),
                };
                let names: Vec<&str> = of.iter().take(SHOWN).map(|x| x.0.as_str()).collect();
                let more = match of.len().saturating_sub(SHOWN) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                let src = &self.sources[s];
                Diagnostic {
                    file: src.row.file.clone(),
                    line: src.row.line,
                    col: src.col,
                    severity: Severity::Warning,
                    code: Code::EventOutOfScope,
                    message: format!(
                        "this run has {result} of {}{more}, but rule ({}) of '{}' puts {what} out of scope ({}); {count} all the same: check the source's fields, or the rule",
                        names.join(", "),
                        super::letter(r),
                        def.name,
                        scope.rules[r].reason.trim_end_matches('.'),
                    ),
                    item: None,
                }
            })
            .collect()
    }

    /// The targets of `def` without an event that the run is meant to judge, and those of
    /// them that link to nothing with the links of `vias`.
    pub(super) fn without_result(
        &self,
        def: &EventType,
        vias: &[external::Via],
        outcomes: &HashMap<ItemRef, Option<Verdict>>,
        (scope, runs): (&Scope, &Runs),
    ) -> Option<WithoutResult> {
        let mut out = WithoutResult {
            count: 0,
            unlinked: Vec::new(),
        };
        for r in self.targets_of(def) {
            if outcomes.contains_key(&r) || scope.rule(r).is_some() {
                continue;
            }
            let items = self.judged_items(r, vias);
            // Out of scope of every run, by itself or by the items it is for.
            if !runs.is_empty() && scope.rule_of_all(r, &items).is_some() {
                continue;
            }
            out.count += 1;
            if !vias.is_empty() && items.is_empty() {
                out.unlinked.push(self.ws.summary_ref(r));
            }
        }
        (out.unlinked).sort_by(|a, b| (a.name(), &a.id).cmp(&(b.name(), &b.id)));
        (out.count > 0).then_some(out)
    }
}
