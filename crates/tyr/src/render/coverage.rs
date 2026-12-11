use super::*;

/// The last line of `tyr coverage` (also the TUI's status line in coverage mode): like
/// check's, how many rules, and how many required links are missing (an item missing two
/// rules' links counts twice), red when a failing rule is an error. `narrowed`: --rule or
/// --type was given.
pub fn coverage_verdict(s: &Styles, rules: &[RuleCoverage], narrowed: bool) -> String {
    if rules.is_empty() {
        return if narrowed {
            "No coverage rule of those link names or item types applies.\n"
        } else {
            "No coverage rule applies (require_incoming / require_outgoing in the model).\n"
        }
        .into();
    }
    let missing: usize = rules.iter().map(|r| r.total - r.covered).sum();
    let met = rules.iter().filter(|r| r.covered == r.total).count();
    let n = count_of(rules.len(), "rule");
    let error = rules
        .iter()
        .any(|r| r.covered < r.total && r.severity == Severity::Error);
    if missing == 0 {
        format!("{}: {n}, every item has its links\n", s.ok("covered"))
    } else {
        format!(
            "{}: {n}, {met} met; {}\n",
            if error { s.err("gaps") } else { s.warn("gaps") },
            count_of(missing, "missing link")
        )
    }
}

/// One line per coverage rule: `rule: covered/total (percent)`, and with `missing` the items
/// without the link under it.
pub(super) fn coverage_lines(s: &Styles, rules: &[RuleCoverage], missing: bool) -> String {
    let mut out = String::new();
    for c in rules {
        let pct = format!("{:.0}%", c.percent);
        let warn = c.severity == Severity::Warning;
        let pct = if c.covered == c.total {
            s.ok(&pct)
        } else if warn {
            s.warn(&pct)
        } else {
            s.err(&pct)
        };
        out.push_str(&format!(
            "  {}: {}/{} ({pct}){}\n",
            c.rule,
            c.covered,
            c.total,
            if warn { " (warn)" } else { "" }
        ));
        if !c.unavailable.is_empty() {
            out.push_str(&format!(
                "    {}\n",
                s.warn(&format!(
                    "not counted: the items of {} (not available)",
                    c.unavailable.join(", ")
                ))
            ));
        }
        if missing {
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

impl Text for CoverageResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if let Some(sc) = &self.scope {
            out.push_str(&format!(
                "{} {} ({} of {} item{})\n",
                s.bold("Scope"),
                sc.paths.join(", "),
                sc.items,
                sc.items_total,
                plural(sc.items_total)
            ));
        }
        if !self.rules.is_empty() {
            out.push_str(&coverage_lines(s, &self.rules, true));
        }
        out.push_str(&coverage_verdict(s, &self.rules, self.narrowed));
        out
    }
}
