//! `tyr stats`: counts per type and coverage of required links.

use std::collections::BTreeMap;

use crate::Result;
use serde::{Deserialize, Serialize};

use super::scope::Scope;
use super::{ItemSummary, Workspace};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
pub struct StatsArgs {
    /// Only count items in these files or directories (or matching these globs), relative to
    /// the current directory (for MCP: the project root). Links to items elsewhere count.
    #[serde(default)]
    pub paths: Vec<String>,
    /// List the uncovered items of each rule (the default); `false` gives the numbers only,
    /// which is far smaller while a level is still being written.
    #[serde(default = "yes")]
    pub uncovered: bool,
}

fn yes() -> bool {
    true
}

impl Default for StatsArgs {
    fn default() -> Self {
        StatsArgs {
            paths: Vec::new(),
            uncovered: true,
        }
    }
}

/// The part of the project a result covers, when it is not all of it.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct ScopeInfo {
    /// Project-relative paths (`reqs/sw/`, `src/a.rs`, `reqs/**/*.md`).
    pub paths: Vec<String>,
    /// Items in scope, and in the whole project.
    pub items: usize,
    pub items_total: usize,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RuleCoverage {
    /// e.g. "sw_req ← verifies from test"
    pub rule: String,
    pub link: String,
    /// Other link names that meet the rule (its `any_of`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub any_of: Vec<String>,
    pub direction: &'static str,
    /// `warning` for a rule written `warn`: missing links do not fail the check.
    #[serde(skip_serializing_if = "is_error")]
    pub severity: crate::diagnostic::Severity,
    pub item_types: Vec<String>,
    pub covered: usize,
    pub total: usize,
    pub percent: f64,
    pub uncovered: Vec<ItemSummary>,
    /// External projects whose items the rule covers but that are not available: their
    /// items are not counted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unavailable: Vec<String>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct StatsResult {
    pub files_scanned: usize,
    /// Items that are not obsolete; the counts and coverage are about these.
    pub items: usize,
    /// Obsolete items, not counted elsewhere.
    pub obsolete: usize,
    pub items_by_type: BTreeMap<String, usize>,
    pub links: usize,
    pub links_by_type: BTreeMap<String, usize>,
    pub coverage: Vec<RuleCoverage>,
    /// References and lists in the files counted; left out when there are none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refs: Option<RefStats>,
    /// How long reading and indexing the project took for this result.
    pub timing: Timing,
    /// Present when paths limited the counts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<ScopeInfo>,
}

/// References (`<tyr-ref>`) and lists (`<tyr-list>`): where they are written and whether
/// `tyr check` finds them current.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RefStats {
    /// Every reference, in items or not.
    pub total: usize,
    /// Written in an item's text.
    pub in_items: usize,
    /// Written in a document's text outside items.
    pub outside_items: usize,
    /// References whose text is empty or out of date, or that name their target by key or
    /// short id (`stale-ref`; `tyr check --fix` rewrites them).
    pub stale: usize,
    /// References to an item that does not exist (`dangling-ref`).
    pub dangling: usize,
    /// The items referred to, each once.
    pub items_referred_to: usize,
    /// Lists (`<tyr-list>`).
    pub lists: usize,
    /// Tables (`<tyr-table>`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tables: usize,
    /// Tables whose text is not their rows as tyr writes them (`stale-table`; `tyr check
    /// --fix` rewrites them).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub stale_tables: usize,
    /// Queries (`<tyr-query>`) in lists and tables.
    pub queries: usize,
    /// Queries whose text is not the items they find (`stale-query`; `tyr check --fix`
    /// rewrites them).
    pub stale_queries: usize,
    /// Queries that fail (`invalid-query`) or name a project the model does not list.
    pub invalid_queries: usize,
    /// Documents with references or lists but no item.
    pub documents_without_items: usize,
}

/// Load time of the project, in milliseconds, by phase.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Timing {
    /// Finding and validating the model file.
    pub model_ms: f64,
    /// Walking the project, reading files and parsing items.
    pub scan_ms: f64,
    /// Building the link graph and lookup indexes.
    pub index_ms: f64,
    pub total_ms: f64,
    /// Bytes read from the scanned files.
    pub bytes_scanned: u64,
}

impl Timing {
    pub fn new(t: &super::LoadTiming, bytes_scanned: u64) -> Timing {
        let ms = |d: std::time::Duration| (d.as_secs_f64() * 100_000.0).round() / 100.0;
        Timing {
            model_ms: ms(t.model),
            scan_ms: ms(t.scan),
            index_ms: ms(t.index),
            total_ms: ms(t.total()),
            bytes_scanned,
        }
    }
}

pub fn run(ws: &Workspace, args: &StatsArgs) -> Result<StatsResult> {
    let p = &ws.project();
    let scope = Scope::resolve(ws, &args.paths)?;
    let mut items_by_type = BTreeMap::new();
    let mut links_by_type = BTreeMap::new();
    let mut in_scope = 0;
    let mut obsolete = 0;
    for it in p.items.iter().filter(|it| scope.contains(&it.file)) {
        if it.obsolete {
            obsolete += 1;
            continue;
        }
        in_scope += 1;
        *items_by_type.entry(it.item_type.clone()).or_insert(0) += 1;
        for l in &it.links {
            *links_by_type.entry(l.link_type.clone()).or_insert(0) += 1;
        }
    }
    let keep = |i: usize| scope.contains(&p.items[i].file);
    let world = ws.snapshot().world();
    let coverage = crate::check::coverage_where(&world, &keep, scope.is_all())
        .into_iter()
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
                link: c.link.clone(),
                any_of: c.any_of.clone(),
                direction: if c.incoming { "incoming" } else { "outgoing" },
                severity: c.severity,
                item_types: c.item_types.clone(),
                covered,
                total: c.total,
                percent: if c.total == 0 {
                    100.0
                } else {
                    (covered as f64 * 1000.0 / c.total as f64).round() / 10.0
                },
                uncovered: if !args.uncovered {
                    Vec::new()
                } else {
                    c.missing
                        .iter()
                        .map(|&i| ws.summary(i))
                        .chain(c.missing_external.iter().map(|&r| ws.summary_ref(r)))
                        .collect()
                },
                unavailable: c.unavailable.clone(),
            }
        })
        .collect();
    let refs = ref_stats(&world, &scope);
    Ok(StatsResult {
        refs,
        files_scanned: p.files_scanned,
        items: in_scope,
        obsolete,
        items_by_type,
        links: links_by_type.values().sum(),
        links_by_type,
        coverage,
        timing: Timing::new(&ws.snapshot().timing, p.bytes_scanned),
        scope: (!scope.is_all()).then(|| ScopeInfo {
            paths: scope.labels().to_vec(),
            items: in_scope,
            items_total: p.items.iter().filter(|it| !it.obsolete).count(),
        }),
    })
}

/// The references and lists of the files in `scope`; `None` when there are none.
fn ref_stats(w: &crate::graph::World, scope: &Scope) -> Option<RefStats> {
    use crate::refs::{State, Target};
    let p = w.own().project;
    let refs: Vec<_> = p.refs.iter().filter(|r| scope.contains(&r.file)).collect();
    let lists = p.lists.iter().filter(|l| scope.contains(&l.file)).count();
    let tables: Vec<usize> = (0..p.lists.len())
        .filter(|&li| p.lists[li].columns.is_some() && scope.contains(&p.lists[li].file))
        .collect();
    let queries: Vec<_> = p
        .queries
        .iter()
        .filter(|q| scope.contains(&q.file))
        .collect();
    if refs.is_empty() && lists == 0 {
        return None;
    }
    let mut stats = RefStats {
        total: refs.len(),
        in_items: refs.iter().filter(|r| r.item.is_some()).count(),
        outside_items: refs.iter().filter(|r| r.item.is_none()).count(),
        stale: 0,
        dangling: 0,
        items_referred_to: 0,
        lists: lists - tables.len(),
        tables: tables.len(),
        stale_tables: tables
            .iter()
            .filter(|&&li| !crate::refs::table_current(w, li))
            .count(),
        queries: queries.len(),
        stale_queries: 0,
        invalid_queries: 0,
        documents_without_items: p
            .documents
            .iter()
            .filter(|d| scope.contains(d) && !p.items.iter().any(|it| &it.file == *d))
            .filter(|d| {
                p.refs.iter().any(|r| &r.file == *d) || p.lists.iter().any(|l| &l.file == *d)
            })
            .count(),
    };
    let mut targets = std::collections::BTreeSet::new();
    for r in refs {
        match crate::refs::state(w, r) {
            State::Stale => stats.stale += 1,
            State::Dangling => stats.dangling += 1,
            State::Current | State::Unchecked => {}
        }
        if let Target::Found { item, .. } = crate::refs::target(w, r) {
            targets.insert((item.project, item.item));
        }
    }
    stats.items_referred_to = targets.len();
    for q in queries {
        match crate::refs::query_rows(w, 0, &q.spec) {
            _ if !q.valid => stats.invalid_queries += 1,
            Ok(rows) => {
                let lines = crate::refs::query_lines(w, q, &rows);
                if q.content.as_deref().unwrap_or_default() != lines.as_slice() {
                    stats.stale_queries += 1;
                }
            }
            Err(crate::refs::QueryError::Unavailable(_)) => {}
            Err(_) => stats.invalid_queries += 1,
        }
    }
    Some(stats)
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

fn is_error(s: &crate::diagnostic::Severity) -> bool {
    *s == crate::diagnostic::Severity::Error
}
