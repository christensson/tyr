//! `tyr coverage`: how far each required-link rule is met, and the items that miss it.

use crate::{Result, bail};
use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct CoverageArgs {
    /// Only count items in these files, directories or globs.
    #[serde(default)]
    pub paths: Vec<String>,
    /// Only the rules of these link names (also for external item types).
    #[serde(default)]
    pub rules: Vec<String>,
    /// Only items of these types, and the rules they are subject to.
    #[serde(default)]
    pub types: Vec<String>,
    /// Each rule's numbers without its uncovered items.
    #[serde(default)]
    pub summary: bool,
    /// Add the versions of tyr, model and commit used.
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
    /// Projects not available: their items are not counted, nor links into or from them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
    /// Items here left out of `total`: their link goes into an `unavailable` project, or
    /// they lack the link and that project may hold it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unchecked: usize,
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

/// The projects a rule could not check, `unavailable`: those its links go into or its items
/// are in, and those that use this one and may link to its items here. `types` are the
/// rule's subjects.
pub fn unavailable_ends<'r>(
    unavailable: &'r [String],
    incoming: bool,
    types: &[String],
) -> (Vec<&'r str>, Vec<&'r str>) {
    let named = |p: &str| {
        (types.iter()).any(|t| crate::model::split_qualified(t).is_some_and(|(q, _)| q == p))
    };
    (unavailable.iter().map(String::as_str)).partition(|p| !incoming || named(p))
}

/// What a rule could not check, in words, the same in every front end: `links into P from 2
/// items`, for a link that goes into P or items there, and `links from Q to 3 items`, for
/// items here that lack a link Q may hold.
pub fn not_checked_words(
    unavailable: &[String],
    unchecked: usize,
    incoming: bool,
    types: &[String],
) -> Option<String> {
    let items = |word: &str| match unchecked {
        0 => String::new(),
        1 => format!(" {word} 1 item"),
        n => format!(" {word} {n} items"),
    };
    let (into, from) = unavailable_ends(unavailable, incoming, types);
    let mut out = Vec::new();
    if !into.is_empty() {
        let of = if incoming {
            String::new()
        } else {
            items("from")
        };
        out.push(format!("links into {}{of}", into.join(", ")));
    }
    if !from.is_empty() {
        out.push(format!("links from {}{}", from.join(", "), items("to")));
    }
    (!out.is_empty()).then(|| out.join("; "))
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

impl RuleCoverage {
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

    /// The projects of `unavailable`, as [`unavailable_ends`] tells them apart.
    pub fn unavailable_ends(&self) -> (Vec<&str>, Vec<&str>) {
        let incoming = self.direction == "incoming";
        unavailable_ends(&self.unavailable, incoming, &self.item_types)
    }

    /// What could not be checked, as [`not_checked_words`] says it.
    pub fn not_checked_words(&self) -> Option<String> {
        not_checked_words(
            &self.unavailable,
            self.unchecked,
            self.direction == "incoming",
            &self.item_types,
        )
    }

    /// An item here lacks the link, and a project that may hold it is not available: open,
    /// where an outgoing link into such a project is at least written.
    pub fn open(&self) -> bool {
        self.direction == "incoming" && self.unchecked > 0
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
    /// Present when paths limited the counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<super::info::ScopeInfo>,
    /// True when `rules` or `types` left rules out.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub narrowed: bool,
    /// With `stamp`: which tyr, model and commit made the result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamp: Option<super::stamp::Stamp>,
}

impl CoverageResult {
    /// Whether every rule shown is met in full, as `tyr coverage --strict` judges: at least
    /// one rule, each with items, every item covered (of `warn` rules too) and nothing left
    /// unchecked in a project that is not available.
    pub fn complete(&self) -> bool {
        !self.rules.is_empty()
            && (self.rules.iter())
                .all(|r| r.total > 0 && r.covered == r.total && r.unavailable.is_empty())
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
    let rules = rules(ws, &scope, &args.types, &args.rules, !args.summary);
    let in_scope = |it: &crate::scan::Item| !it.obsolete && scope.contains(&it.file);
    Ok(CoverageResult {
        rules,
        narrowed: !args.rules.is_empty() || !args.types.is_empty(),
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
                percent: (c.total > 0)
                    .then(|| (covered as f64 * 1000.0 / c.total as f64).round() / 10.0),
                uncovered: if !uncovered {
                    Vec::new()
                } else {
                    c.missing
                        .iter()
                        .map(|&i| ws.summary(i))
                        .chain(c.missing_external.iter().map(|&r| ws.summary_ref(r)))
                        .collect()
                },
                unavailable: c.unavailable.clone(),
                unchecked: c.unchecked.len(),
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
    /// items as its uncovered ones (an obsolete item is no subject), except an item linked
    /// only from an obsolete one, which the query takes as linked.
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
            let mut want: Vec<&str> = (c.uncovered.iter())
                .map(|i| i.id.as_str())
                .filter(|id| !id.starts_with("22222222"))
                .collect();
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
}
