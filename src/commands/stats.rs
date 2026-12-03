//! `tyr stats`: counts per type and coverage of required links.

use std::collections::BTreeMap;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use super::{ItemSummary, Session, Styles};

#[derive(Debug, Clone, Default, Deserialize, rmcp::schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
pub struct StatsArgs {}

#[derive(Debug, Clone, Serialize)]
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

#[derive(Debug, Clone, Serialize)]
pub struct StatsResult {
    pub files_scanned: usize,
    pub items: usize,
    pub items_by_type: BTreeMap<String, usize>,
    pub links: usize,
    pub links_by_type: BTreeMap<String, usize>,
    pub coverage: Vec<RuleCoverage>,
}

pub fn run(session: &Session, _args: &StatsArgs) -> Result<StatsResult> {
    let p = &session.project;
    let mut items_by_type = BTreeMap::new();
    let mut links_by_type = BTreeMap::new();
    for it in &p.items {
        *items_by_type.entry(it.item_type.clone()).or_insert(0) += 1;
        for l in &it.links {
            *links_by_type.entry(l.link_type.clone()).or_insert(0) += 1;
        }
    }
    let coverage = crate::check::coverage(p, &session.graph)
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
                uncovered: c.missing.iter().map(|&i| session.summary(i)).collect(),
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

impl StatsResult {
    pub fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{} {} in {} files\n",
            s.bold("Items"),
            self.items,
            self.files_scanned
        ));
        let w = self
            .items_by_type
            .keys()
            .map(|k| k.len())
            .max()
            .unwrap_or(0);
        for (t, n) in &self.items_by_type {
            out.push_str(&format!(
                "  {}{} {n:>5}\n",
                s.ty(t),
                " ".repeat(w - t.len())
            ));
        }
        out.push_str(&format!("{} {}\n", s.bold("Links"), self.links));
        let w = self
            .links_by_type
            .keys()
            .map(|k| k.len())
            .max()
            .unwrap_or(0);
        for (t, n) in &self.links_by_type {
            out.push_str(&format!(
                "  {}{} {n:>5}\n",
                s.link(t),
                " ".repeat(w - t.len())
            ));
        }
        if !self.coverage.is_empty() {
            out.push_str(&format!("{}\n", s.bold("Coverage")));
            for c in &self.coverage {
                let pct = format!("{:.0}%", c.percent);
                let pct = if c.covered == c.total {
                    s.ok(&pct)
                } else {
                    s.err(&pct)
                };
                out.push_str(&format!(
                    "  {}: {}/{} ({pct})\n",
                    c.rule, c.covered, c.total
                ));
                for u in &c.uncovered {
                    out.push_str(&format!(
                        "    missing: {}  {}\n",
                        u.one_line(s),
                        s.dim(&format!("{}:{}", u.file, u.line))
                    ));
                }
            }
        }
        out
    }
}
