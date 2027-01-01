//! `tyr coverage`: how far each required-link rule is met, and the items that miss it.

use crate::{Result, bail};
use serde::{Deserialize, Serialize};

mod doubts;
mod to_review;

pub use doubts::{
    Doubts, OtherVersion, copies_line, other_version_line, read_other_version, test_gone_line,
};
pub use to_review::to_review_line;

use super::known_gaps::{self, RuleKnownGaps};
use super::scope::Scope;
use super::{ItemSummary, Workspace};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CoverageArgs {
    /// Only count items in these files, directories or globs.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub paths: Vec<String>,
    /// Only the rules of these link names (also for external item types).
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub rules: Vec<String>,
    /// Only items of these types, and the rules they are subject to.
    #[serde(default, deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub types: Vec<String>,
    /// Each rule's numbers without its uncovered items.
    #[serde(default)]
    pub summary: bool,
    /// Add the versions of tyr, model and commit.
    #[serde(default)]
    pub stamp: bool,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RuleCoverage {
    /// e.g. "sw_req ← verifies from test"
    pub rule: String,
    /// The rule in words: "Every sw_req needs a verifies link from test".
    pub sentence: String,
    pub link: String,
    /// Other link names that meet the rule (its `any_of`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<String>,
    pub direction: &'static str,
    /// `warning` for a rule written `warn`: missing links do not fail the check.
    #[serde(skip_serializing_if = "is_error")]
    pub severity: crate::diagnostic::Severity,
    pub item_types: Vec<String>,
    /// The item types at the link's other end; empty when any type counts.
    pub other_types: Vec<String>,
    pub covered: usize,
    pub total: usize,
    /// Left out when the rule has no items (`total` 0): none written yet, or nothing could
    /// be checked (see `unavailable`). No share of nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<f64>,
    /// The items without the link; left out with `summary`, and when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub uncovered: Vec<ItemSummary>,
    /// Those of them that `tyr-known-gaps.yaml` accepts for now, by reason: in `total`, not in
    /// `covered`, and no finding of `tyr check` (ADR 0065).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_gaps: Vec<RuleKnownGaps>,
    /// Projects not available: their items are not counted, nor links into them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
    /// Items here whose link goes into an `unavailable` project, left out of `total`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unchecked: usize,
    /// Projects not available in which the link of the `uncovered` items here may be
    /// written: those count as without it (ADR 0048).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub may_be_in: Vec<String>,
    /// The projects whose items the rule counts, or by whose links or items it counts one here,
    /// where the copy is not the version the model names, or not known to be (ADR 0058).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub other_version: Vec<OtherVersion>,
    /// How many of the `covered` items are covered only by items whose test function is gone or
    /// switched off (`no-test-function` in `check` names those).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub test_gone: usize,
    /// Those; left out with `summary`, and when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub test_gone_items: Vec<ItemSummary>,
    /// How many items of the rule's types are not counted, since an earlier item has their id
    /// (`duplicate-id` in `check`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub copies: usize,
    /// Those; left out with `summary`, and when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies_items: Vec<ItemSummary>,
    /// Those, for [`Doubts`], which counts one that two rules are about once.
    #[serde(skip)]
    pub(crate) copies_at: Vec<crate::graph::ItemRef>,
    /// The projects using this one whose links cover items here (ADR 0048).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub covered_from: Vec<CoveredFrom>,
    /// With `except` on the rule: the items that do not need the link, by exception, left
    /// out of `total` (ADR 0049). `tyr list --query` lists an exception's items.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub not_needed: Vec<NotNeeded>,
    /// With `except`: the query for the items without the link, the excepted left out (an
    /// item it cannot tell apart is listed); absent without one, or when every type is
    /// another project's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uncovered_query: Option<String>,
}

/// A project that uses this one and holds links that cover its items.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CoveredFrom {
    pub project: String,
    /// The items with such a link there, also where they have one here or in another.
    pub items: usize,
}

/// Which projects' links cover a rule's items, in words, the same in every front end:
/// `covered by links in acme/controller (2 items), acme/display (1 item)`; `None` without.
pub fn covered_from_line(rows: &[(&str, usize)]) -> Option<String> {
    let rows: Vec<String> = (rows.iter())
        .map(|(p, n)| format!("{p} ({n} item{})", if *n == 1 { "" } else { "s" }))
        .collect();
    (!rows.is_empty()).then(|| format!("covered by links in {}", rows.join(", ")))
}

/// That missing links may be in projects not available, in words, the same in every front
/// end: `missing links may be in acme/away (not available)`; `None` without such
/// projects.
pub fn may_be_in_line(projects: &[String]) -> Option<String> {
    (!projects.is_empty()).then(|| {
        let which = match projects.len() {
            0..=4 => projects.join(", "),
            _ => crate::users::some_of(projects, "and"),
        };
        format!("missing links may be in {which} (not available)")
    })
}

/// An exception of a rule: items that do not need its link.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct NotNeeded {
    /// The query of the items.
    pub items: String,
    pub reason: String,
    /// The items it excepts, each counted at the first exception that does.
    pub count: usize,
    /// How many of them have the link all the same.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub linked: usize,
    /// Those; left out with `summary`, and when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_items: Vec<ItemSummary>,
}

/// `percent` in whole percent, for a rule with `known` known gaps: they never round up to 100.
pub fn whole_percent(percent: f64, known: usize) -> String {
    match known {
        0 => format!("{percent:.0}"),
        _ => format!("{:.0}", percent.min(99.0)),
    }
}

impl RuleCoverage {
    /// The share in whole percent, as text shows it; none where there is no `percent`.
    pub fn whole_percent(&self) -> Option<String> {
        self.percent.map(|p| whole_percent(p, self.known()))
    }

    /// Nothing of the rule could be checked: every item it would count is in, or links
    /// into, a project that is not available.
    pub fn not_checked(&self) -> bool {
        self.total == 0 && !self.unavailable.is_empty()
    }

    /// The rule has no items, and nothing was left unchecked: none written yet (or none
    /// in the paths asked for). Not met, nor failed.
    pub fn no_items(&self) -> bool {
        self.total == 0 && self.unavailable.is_empty() && self.excepted() == 0
    }

    /// Every item of the rule is excepted: not met, nor failed.
    pub fn none_needed(&self) -> bool {
        self.total == 0 && self.unavailable.is_empty() && self.excepted() > 0
    }

    /// The items without the link.
    pub fn missing(&self) -> usize {
        self.total - self.covered
    }

    /// How many of [`RuleCoverage::missing`] the project knows and accepts for now.
    pub fn known(&self) -> usize {
        self.known_gaps.iter().map(|g| g.count).sum()
    }

    /// The items without the link that nobody accepted.
    pub fn unknown(&self) -> impl Iterator<Item = &ItemSummary> {
        let known: std::collections::HashSet<(Option<&str>, &str)> = (self.known_gaps.iter())
            .flat_map(|g| &g.items)
            .map(|i| (i.project.as_deref(), i.id.as_str()))
            .collect();
        (self.uncovered.iter())
            .filter(move |i| !known.contains(&(i.project.as_deref(), i.id.as_str())))
    }

    /// The known gaps, in lines: each reason with its number of items, and under it their
    /// names where they were asked for.
    pub fn known_lines(&self) -> Vec<String> {
        (self.known_gaps.iter())
            .flat_map(|g| {
                let names: Vec<String> = g.items.iter().map(|i| i.name()).collect();
                let names = (!names.is_empty()).then(|| format!("  {}", names.join(", ")));
                std::iter::once(known_gaps::heading(g.count, &g.reason)).chain(names)
            })
            .collect()
    }

    /// Where missing links may be, as [`may_be_in_line`] says it.
    pub fn may_be_in_line(&self) -> Option<String> {
        may_be_in_line(&self.may_be_in)
    }

    /// The lines under a rule: which projects cover its items, where missing links may be,
    /// which gaps are known, and what its exceptions excuse.
    pub fn note_lines(&self) -> Vec<String> {
        let mut out = self.known_lines();
        out.splice(..0, self.where_lines());
        out.extend(self.exception_lines());
        out
    }

    /// Which projects cover the rule's items, where missing links may be, and why its numbers
    /// may promise too much.
    pub fn where_lines(&self) -> Vec<String> {
        (self.covered_from_line().into_iter())
            .chain(self.may_be_in_line())
            .chain(self.doubt_lines())
            .collect()
    }

    /// Why the rule's numbers may promise too much ([`Doubts`]): it is not met, however full.
    pub fn doubt_lines(&self) -> Vec<String> {
        let names: Vec<String> = self.test_gone_items.iter().map(|i| i.name()).collect();
        let copies: Vec<String> = self.copies_items.iter().map(|i| i.name()).collect();
        (doubts::test_gone_line(self.test_gone, &names).into_iter())
            .chain(doubts::copies_line(self.copies, &copies))
            .chain(doubts::other_version_line(&self.other_version))
            .collect()
    }

    /// Which projects' links cover the rule's items, as [`covered_from_line`] says it.
    pub fn covered_from_line(&self) -> Option<String> {
        let rows: Vec<(&str, usize)> = (self.covered_from.iter())
            .map(|c| (c.project.as_str(), c.items))
            .collect();
        covered_from_line(&rows)
    }

    /// The items the rule's exceptions excuse, as [`exception_lines`] says them.
    pub fn exception_lines(&self) -> Vec<String> {
        let rows: Vec<Excused> = (self.not_needed.iter())
            .map(|n| Excused {
                items: n.items.clone(),
                reason: n.reason.clone(),
                count: n.count,
                linked: n.linked,
                names: n.linked_items.iter().map(|i| i.name()).collect(),
            })
            .collect();
        exception_lines(&rows)
    }

    /// The items the rule's exceptions excuse.
    pub fn excepted(&self) -> usize {
        self.not_needed.iter().map(|n| n.count).sum()
    }

    /// The rule as an obligation: its sentence in pieces, its query for the items without
    /// the link.
    pub fn obligation(&self) -> crate::model::trace::Obligation {
        crate::model::trace::Obligation {
            subjects: if self.item_types == ["any"] {
                Vec::new()
            } else {
                self.item_types.clone()
            },
            links: std::iter::once(&self.link)
                .chain(&self.any_of)
                .cloned()
                .collect(),
            others: self.other_types.clone(),
            incoming: self.direction == "incoming",
            severity: self.severity,
            exceptions: (self.not_needed.iter())
                .map(|n| crate::model::Exception {
                    items: n.items.clone(),
                    reason: n.reason.clone(),
                })
                .collect(),
        }
    }
}

/// An exception of a rule for [`exception_lines`].
#[derive(Debug, Clone, Default)]
pub struct Excused {
    pub items: String,
    pub reason: String,
    pub count: usize,
    pub linked: usize,
    /// The names of the `linked` ones, when they are told.
    pub names: Vec<String>,
}

/// What a rule's exceptions excuse, in lines, the same in every front end: how many items
/// in all, each exception with its count, query and reason, and those that have the link all
/// the same. None without exceptions.
pub fn exception_lines(rows: &[Excused]) -> Vec<String> {
    if rows.is_empty() {
        return Vec::new();
    }
    let items = |n: usize| format!("{n} item{}", if n == 1 { "" } else { "s" });
    let all = rows.iter().map(|x| x.count).sum();
    let mut out = vec![format!("not needed by {}:", items(all))];
    for (k, x) in rows.iter().enumerate() {
        out.push(format!(
            "  ({}) {} `{}`: {}",
            super::events::letter(k),
            items(x.count),
            crate::model::query_line(&x.items),
            x.reason
        ));
    }
    let n: usize = rows.iter().map(|x| x.linked).sum();
    if n > 0 {
        let names: Vec<&str> = (rows.iter())
            .flat_map(|x| x.names.iter().map(String::as_str))
            .collect();
        out.push(format!(
            "  {n} of them {} the link all the same{}{}",
            if n == 1 { "has" } else { "have" },
            if names.is_empty() { "" } else { ": " },
            names.join(", ")
        ));
    }
    out
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct CoverageResult {
    /// One entry per `require_incoming` / `require_outgoing` rule (of those asked for).
    pub rules: Vec<RuleCoverage>,
    /// Why the numbers may promise too much although no link is missing: `--strict` fails on it.
    #[serde(skip_serializing_if = "Doubts::is_empty")]
    pub doubts: Doubts,
    /// How many of the links counted are suspect or have no review recorded. They count all the
    /// same, and `--strict` accepts them here: `check --strict` does not.
    #[serde(skip_serializing_if = "is_zero")]
    pub to_review: usize,
    /// Present when paths limited the counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<super::info::ScopeInfo>,
    /// True when `rules` or `types` left rules out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub narrowed: bool,
    /// Whether the command line judges it (`--strict`), so that the text output says why it
    /// fails.
    #[serde(skip)]
    pub strict: bool,
    /// With `stamp`: which tyr, model and commit made the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::stamp::Stamp>,
}

impl CoverageResult {
    /// Whether every rule shown is met in full, as `tyr coverage --strict` judges: at least
    /// one rule, each with items, every item covered (of `warn` rules too) or a known gap, and
    /// nothing left unchecked in a project that is not available, and none of the [`Doubts`].
    pub fn complete(&self) -> bool {
        self.doubts.is_empty()
            && !self.rules.is_empty()
            && (self.rules.iter())
                .all(|r| r.total > 0 && r.missing() == r.known() && r.unavailable.is_empty())
    }
}

pub fn run(ws: &Workspace, args: &CoverageArgs) -> Result<CoverageResult> {
    let p = ws.project();
    let model = &p.model;
    for t in &args.types {
        if model.item_type(t).is_none() {
            bail!(
                InvalidInput,
                "unknown item type '{t}' (the model defines: {})",
                model
                    .items
                    .iter()
                    .map(|i| i.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    for r in &args.rules {
        if !model.has_link(r) {
            bail!(
                InvalidInput,
                "unknown link type '{r}' (the model defines: {})",
                model.link_names().join(", ")
            );
        }
    }
    let scope = Scope::resolve(ws, &args.paths)?;
    let found = found(ws, &scope, &args.types, &args.rules);
    let to_review = to_review::count(ws, &scope, &args.types, &found);
    let rules = told(ws, found, !args.summary);
    let in_scope = |it: &crate::scan::Item| !it.obsolete && scope.contains(&it.file);
    Ok(CoverageResult {
        doubts: Doubts::of(ws, &rules),
        rules,
        to_review,
        narrowed: !args.rules.is_empty() || !args.types.is_empty(),
        strict: false,
        scope: (!scope.is_all()).then(|| super::info::ScopeInfo {
            paths: scope.labels().to_vec(),
            items: p.items.iter().filter(|it| in_scope(it)).count(),
            items_total: p.items.iter().filter(|it| !it.obsolete).count(),
        }),
        stamp: super::stamp::if_asked(ws, args.stamp)?,
    })
}

/// The coverage of each rule over the items in `scope` (and of `types`, when given), for the
/// rules of the link names in `names` (all when empty); with `uncovered`, the items without
/// the link. `info` shows the same numbers.
pub(crate) fn rules(
    ws: &Workspace,
    scope: &Scope,
    types: &[String],
    names: &[String],
    uncovered: bool,
) -> Vec<RuleCoverage> {
    told(ws, found(ws, scope, types, names), uncovered)
}

/// What [`rules`] tells, as the check finds it.
fn found(
    ws: &Workspace,
    scope: &Scope,
    types: &[String],
    names: &[String],
) -> Vec<crate::check::Coverage> {
    let p = ws.project();
    let keep = |i: usize| {
        scope.contains(&p.items[i].file)
            && (types.is_empty() || types.contains(&p.items[i].item_type))
    };
    let world = ws.snapshot().world();
    crate::check::coverage_where(&world, &keep, scope.is_all() && types.is_empty())
        .into_iter()
        .filter(|c| {
            names.is_empty()
                || names.contains(&c.link)
                || c.any_of.iter().any(|a| names.contains(a))
        })
        .filter(|c| {
            // A rule without `from`/`to` ("any") applies to every type.
            types.is_empty()
                || c.item_types == ["any"]
                || c.item_types.iter().any(|t| types.contains(t))
        })
        .collect()
}

fn told(ws: &Workspace, found: Vec<crate::check::Coverage>, uncovered: bool) -> Vec<RuleCoverage> {
    let p = ws.project();
    let world = ws.snapshot().world();
    (found.into_iter())
        .map(|c| {
            let covered = c.total - c.missing.len() - c.missing_external.len();
            let others = if c.other_types.is_empty() {
                String::new()
            } else {
                format!(
                    " {} {}",
                    if c.incoming { "from" } else { "to" },
                    c.other_types.join("|")
                )
            };
            RuleCoverage {
                rule: format!(
                    "{} {} {}{}",
                    c.item_types.join("|"),
                    if c.incoming { "←" } else { "→" },
                    c.links_text(),
                    others
                ),
                sentence: c.obligation().sentence(),
                link: c.link.clone(),
                any_of: c.any_of.clone(),
                direction: if c.incoming { "incoming" } else { "outgoing" },
                severity: c.severity,
                item_types: c.item_types.clone(),
                other_types: c.other_types.clone(),
                covered,
                total: c.total,
                percent: (c.total > 0).then(|| {
                    let p = (covered as f64 * 1000.0 / c.total as f64).round() / 10.0;
                    // Known gaps never round up to all of it.
                    match c.known.is_empty() {
                        true => p,
                        false => p.min(99.9),
                    }
                }),
                uncovered: if !uncovered {
                    Vec::new()
                } else {
                    c.missing
                        .iter()
                        .map(|&i| ws.summary(i))
                        .chain(c.missing_external.iter().map(|&r| ws.summary_ref(r)))
                        .collect()
                },
                known_gaps: {
                    let mut out: Vec<RuleKnownGaps> = Vec::new();
                    for of_one in c.known.chunk_by(|a, b| a.0 == b.0) {
                        let e = &p.model.known_gaps.entries[of_one[0].0];
                        out.push(RuleKnownGaps {
                            reason: e.reason.clone(),
                            count: of_one.len(),
                            items: match uncovered {
                                true => of_one.iter().map(|&(_, r)| ws.summary_ref(r)).collect(),
                                false => Vec::new(),
                            },
                        });
                    }
                    out
                },
                unavailable: c.unavailable.clone(),
                unchecked: c.unchecked.len(),
                may_be_in: c.may_be_in.clone(),
                other_version: (c.other_version.iter())
                    .filter_map(|&k| OtherVersion::of(&world, k))
                    .collect(),
                test_gone: c.test_gone.len(),
                test_gone_items: match uncovered {
                    true => c.test_gone.iter().map(|&r| ws.summary_ref(r)).collect(),
                    false => Vec::new(),
                },
                copies: c.copies.len(),
                copies_items: match uncovered {
                    true => c.copies.iter().map(|&r| ws.summary_ref(r)).collect(),
                    false => Vec::new(),
                },
                copies_at: c.copies.clone(),
                covered_from: (c.covered_from.iter())
                    .map(|(project, items)| CoveredFrom {
                        project: project.clone(),
                        items: *items,
                    })
                    .collect(),
                not_needed: (c.not_needed.iter())
                    .map(|n| NotNeeded {
                        items: n.exception.items.clone(),
                        reason: n.exception.reason.clone(),
                        count: n.subjects.len(),
                        linked: n.linked.len(),
                        linked_items: match uncovered {
                            true => n.linked.iter().map(|&r| ws.summary_ref(r)).collect(),
                            false => Vec::new(),
                        },
                    })
                    .collect(),
                uncovered_query: (!c.not_needed.is_empty())
                    .then(|| {
                        let failing: Vec<usize> = (c.not_needed.iter().enumerate())
                            .filter(|(_, n)| n.failing)
                            .map(|(k, _)| k)
                            .collect();
                        crate::exceptions::uncovered_query(&p.model, &c.obligation(), &failing)
                    })
                    .flatten(),
            }
        })
        .collect()
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn is_error(s: &crate::diagnostic::Severity) -> bool {
    *s == crate::diagnostic::Severity::Error
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::api::list::{ListArgs, list};

    /// <tyr-item id="2f956380-7acb-4748-a6d3-7f00ba344dad" type="unittest">
    /// Each rule's coverage carries the rule as a sentence and the types at the other end,
    /// in the order of the model's coverage rules, and the query of a rule lists the same
    /// items as its uncovered ones (an obsolete item is no subject), an item linked only from
    /// an obsolete one among them.
    /// <tyr-link type="verifies" target="8d5a5016-424c-4389-884a-a12fa95eed7e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn coverage_carries_sentence() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            concat!(
                "items:\n  - name: sys\n  - name: sw\n  - name: test\n",
                "links:\n",
                "  - {name: refines, from: sw, to: sys, direction: up, require_outgoing: true}\n",
                "  - {name: verifies, from: test, to: [sw, sys], direction: up, require_incoming: warn}\n",
            ),
        )
        .unwrap();
        let item = |n: u8, ty: &str, more: &str, links: &str| {
            let id =
                format!("{n:x}{n:x}{n:x}{n:x}{n:x}{n:x}{n:x}{n:x}-1111-4111-8111-111111111111");
            format!("<tyr-item id=\"{id}\" type=\"{ty}\"{more}>\nText {n}.\n{links}</tyr-item>\n\n")
        };
        let to = |ty: &str, n: u8| {
            format!(
                "<tyr-link type=\"{ty}\" target=\"{n:x}{n:x}{n:x}{n:x}{n:x}{n:x}{n:x}{n:x}-1111-4111-8111-111111111111\"/>\n"
            )
        };
        let text = [
            item(1, "sys", "", ""),
            item(2, "sys", "", ""),
            item(3, "sw", "", &to("refines", 1)),
            item(4, "sw", "", ""),
            item(5, "sw", " obsolete=\"true\"", ""),
            item(6, "test", "", &(to("verifies", 1) + &to("verifies", 3))),
            item(7, "test", " obsolete=\"true\"", &to("verifies", 2)),
        ]
        .concat();
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let r = run(&ws, &CoverageArgs::default()).unwrap();
        let said: Vec<(&str, &[String])> = (r.rules.iter())
            .map(|c| (c.sentence.as_str(), c.other_types.as_slice()))
            .collect();
        assert_eq!(
            said,
            [
                (
                    "Every sw needs a refines link to sys",
                    &["sys".to_string()][..]
                ),
                (
                    "Every sw and every sys needs a verifies link from test",
                    &["test".to_string()][..]
                ),
            ]
        );
        let obligations = ws.project().model.obligations();
        assert_eq!(
            (r.rules.iter()).map(|c| &c.sentence).collect::<Vec<_>>(),
            (obligations.iter())
                .map(|o| o.sentence())
                .collect::<Vec<_>>()
                .iter()
                .collect::<Vec<_>>()
        );
        for (c, o) in r.rules.iter().zip(&obligations) {
            let q = o.uncovered_query().unwrap();
            let listed = list(
                &ws,
                &ListArgs {
                    query: Some(q.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
            let mut found: Vec<&str> = listed.items.iter().map(|i| i.summary.id.as_str()).collect();
            let mut want: Vec<&str> = c.uncovered.iter().map(|i| i.id.as_str()).collect();
            assert_eq!(
                c.uncovered.iter().any(|i| i.id.starts_with("22222222")),
                c.link == "verifies"
            );
            found.sort();
            want.sort();
            assert_eq!(found, want, "{q}");
            assert!(!want.is_empty(), "{q}");
        }
    }
    /// <tyr-item id="ef40e201-3bf2-475b-a982-0585c4f4d1e0" type="unittest">
    /// An item whose id is that of an earlier one is told by each rule that is about it, here and
    /// in a project that the model lists, and is no missing link; the verdict counts it once
    /// however many rules are about it, also without the items of a rule. One of another type,
    /// an obsolete one and one in a file not asked for are not told, and without two items of
    /// one id there is no doubt.
    /// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_not_counted_for_their_id_are_told() {
        let d = tempfile::tempdir().unwrap();
        let (app, lib) = (d.path().join("app"), d.path().join("lib"));
        std::fs::create_dir(&app).unwrap();
        std::fs::create_dir(&lib).unwrap();
        let items = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n";
        let model = format!(
            "id: app\nexternals: [{{id: lib, path: ../lib}}]\n{items}  - name: test\n  - name: note\n    fields: [{{name: key, type: string, unique: true}}]\nlinks:\n  \
             - {{name: verifies, from: test, to: req, require_incoming: true}}\n  \
             - {{name: checks, from: test, to: req, require_incoming: warn}}\n  \
             - {{name: meets, from: test, to: 'lib:req', require_incoming: true}}\n"
        );
        std::fs::write(app.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(lib.join("tyr-model.yaml"), format!("id: lib\n{items}")).unwrap();
        let id = |n: u32| format!("{n:08}-0000-4000-8000-000000000000");
        let item = |n: u32, ty: &str, key: &str, more: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\"{more}>\nT.\n</tyr-item>\n\n",
                id(n)
            )
        };
        let link = |name: &str, project: &str, n: u32| {
            format!(
                "<tyr-link type=\"{name}\"{project} target=\"{}\"/>\n",
                id(n)
            )
        };
        let test = format!(
            "<tyr-item id=\"{}\" type=\"test\">\nT.\n{}{}{}</tyr-item>\n",
            id(9),
            link("verifies", "", 1),
            link("checks", "", 1),
            link("meets", " project=\"lib\"", 5),
        );
        let write =
            |dir: &std::path::Path, f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        write(&app, "a.md", &(item(1, "req", "R-1", "") + &test));
        write(&lib, "l.md", &item(5, "req", "L-1", ""));
        let run = |args: &CoverageArgs| {
            let ws = Workspace::open(&app, Access::ReadOnly).unwrap();
            run(&ws, args).unwrap()
        };
        let told = |r: &CoverageResult| -> Vec<String> {
            let names = |c: &RuleCoverage| -> Vec<String> {
                assert_eq!(c.copies, c.copies_items.len());
                c.copies_items.iter().map(|i| i.name()).collect()
            };
            r.rules.iter().map(|c| names(c).join(" ")).collect()
        };
        let r = run(&CoverageArgs::default());
        assert_eq!(told(&r), ["", "", ""]);
        assert!(r.doubts.is_empty() && r.rules.iter().all(|c| c.covered == 1 && c.total == 1));

        // Of another type, obsolete.
        let none = item(1, "note", "N-1", "") + &item(1, "req", "R-8", " obsolete=\"true\"");
        write(&app, "b.md", &none);
        let r = run(&CoverageArgs::default());
        assert_eq!(
            (told(&r), r.doubts.is_empty()),
            (vec![String::new(); 3], true)
        );

        write(&app, "b.md", &(none + &item(1, "req", "R-2", "")));
        let r = run(&CoverageArgs::default());
        assert_eq!(told(&r), ["R-2", "R-2", ""]);
        assert_eq!(r.doubts.copies, 1);
        assert_eq!(
            r.doubts.lines(),
            ["1 item is not counted: its id is another item's (`tyr check`)"]
        );
        assert_eq!(
            r.rules[0].doubt_lines(),
            ["not counted: R-2, its id is that of another item"]
        );
        assert!(
            r.rules
                .iter()
                .all(|c| c.uncovered.is_empty() && c.total == 1)
        );
        let short = run(&CoverageArgs {
            summary: true,
            ..Default::default()
        });
        assert_eq!((short.doubts.copies, short.rules[0].copies), (1, 1));
        assert!(short.rules[0].copies_items.is_empty());
        let a = run(&CoverageArgs {
            paths: vec!["a.md".into()],
            ..Default::default()
        });
        assert!(a.doubts.is_empty());

        // And in the project that the model lists.
        write(
            &lib,
            "m.md",
            &(item(5, "req", "L-2", "") + &item(5, "req", "L-3", "")),
        );
        let r = run(&CoverageArgs::default());
        assert_eq!(told(&r)[2].split(' ').count(), 2, "{:?}", told(&r));
        assert_eq!((r.doubts.copies, r.rules[2].total), (3, 1));
        let lines = r.doubts.lines().concat();
        let there =
            "3 items are not counted: their ids are other items' (`tyr check`, also in lib)";
        assert_eq!(lines, there);
        assert!(r.rules[2].doubt_lines()[0].contains("their ids are those of other items"));
        let read = Doubts::read(&serde_json::to_value(&r.doubts).unwrap());
        assert_eq!(read, r.doubts);
    }
}
