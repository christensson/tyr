//! `tyr stats`: counts per type and coverage of required links.

use std::collections::BTreeMap;

use crate::Result;
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};

#[derive(Debug, Clone, Default, Deserialize, schemars::JsonSchema)]
pub struct StatsArgs {}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct RuleCoverage {
    /// e.g. "sw_req ← verifies from test"
    pub rule: String,
    pub link: String,
    pub direction: &'static str,
    pub item_types: Vec<String>,
    pub covered: usize,
    pub total: usize,
    pub percent: f64,
    pub uncovered: Vec<ItemSummary>,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct StatsResult {
    pub files_scanned: usize,
    pub items: usize,
    pub items_by_type: BTreeMap<String, usize>,
    pub links: usize,
    pub links_by_type: BTreeMap<String, usize>,
    pub coverage: Vec<RuleCoverage>,
}

pub fn run(ws: &Workspace, _args: &StatsArgs) -> Result<StatsResult> {
    let p = &ws.project();
    let mut items_by_type = BTreeMap::new();
    let mut links_by_type = BTreeMap::new();
    for it in &p.items {
        *items_by_type.entry(it.item_type.clone()).or_insert(0) += 1;
        for l in &it.links {
            *links_by_type.entry(l.link_type.clone()).or_insert(0) += 1;
        }
    }
    let coverage = crate::check::coverage(p, ws.graph())
        .into_iter()
        .map(|c| {
            let covered = c.total - c.missing.len();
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
                    c.link,
                    others
                ),
                link: c.link.clone(),
                direction: if c.incoming { "incoming" } else { "outgoing" },
                item_types: c.item_types.clone(),
                covered,
                total: c.total,
                percent: if c.total == 0 {
                    100.0
                } else {
                    (covered as f64 * 1000.0 / c.total as f64).round() / 10.0
                },
                uncovered: c.missing.iter().map(|&i| ws.summary(i)).collect(),
            }
        })
        .collect();
    Ok(StatsResult {
        files_scanned: p.files_scanned,
        items: p.items.len(),
        items_by_type,
        links: links_by_type.values().sum(),
        links_by_type,
        coverage,
    })
}
