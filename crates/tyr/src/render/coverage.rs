use super::*;

/// The last line of `tyr coverage` (also the TUI's status line in coverage mode): like
/// check's, how many rules, and how many required links are missing (an item missing two
/// rules' links counts twice), red when a failing rule is an error. `narrowed`: --rule or
/// --type was given. A rule nothing of which could be checked (an external project not
/// available) is not counted as met: the line ends with what was not checked.
pub fn coverage_verdict(s: &Styles, rules: &[RuleCoverage], narrowed: bool) -> String {
    if rules.is_empty() {
        return if narrowed {
            "No coverage rule of those link names or item types applies.\n"
        } else {
            "No coverage rule applies (require_incoming / require_outgoing in the model).\n"
        }
        .into();
    }
    let not_checked = rules.iter().filter(|r| r.not_checked()).count();
    let tail = match not_checked_into(rules) {
        None => String::new(),
        Some(into) => {
            let what = match not_checked {
                0 => into,
                n => format!("{}, {into}", count_of(n, "rule")),
            };
            format!("{}: {what}", s.warn("not checked"))
        }
    };
    let checked: Vec<&RuleCoverage> = rules.iter().filter(|r| !r.not_checked()).collect();
    if checked.is_empty() {
        return format!("{tail}\n");
    }
    let tail = if tail.is_empty() {
        tail
    } else {
        format!("; {tail}")
    };
    let missing: usize = checked.iter().map(|r| r.total - r.covered).sum();
    let met = checked.iter().filter(|r| r.covered == r.total).count();
    let n = count_of(checked.len(), "rule");
    let error = checked
        .iter()
        .any(|r| r.covered < r.total && r.severity == Severity::Error);
    if missing == 0 {
        format!("{}: {n}, every item has its links{tail}\n", s.ok("covered"))
    } else {
        format!(
            "{}: {n}, {met} met; {}{tail}\n",
            if error { s.err("gaps") } else { s.warn("gaps") },
            count_of(missing, "missing link")
        )
    }
}

/// What the rules could not check, when anything: "links into P (not available)", with the
/// projects of every rule.
fn not_checked_into(rules: &[RuleCoverage]) -> Option<String> {
    let mut projects: Vec<&str> = Vec::new();
    for p in rules.iter().flat_map(|r| &r.unavailable) {
        if !projects.contains(&p.as_str()) {
            projects.push(p);
        }
    }
    (!projects.is_empty()).then(|| format!("links into {} (not available)", projects.join(", ")))
}

/// One line per coverage rule, said as a sentence: `sentence: covered/total (percent)`,
/// `none written yet` when it has no items (`none in scope` with paths: `scoped`), or
/// `not checked`, and with `missing` the items without the link under it.
pub(super) fn coverage_lines(
    s: &Styles,
    rules: &[RuleCoverage],
    missing: bool,
    scoped: bool,
) -> String {
    let mut out = String::new();
    for c in rules {
        let warn = c.severity == Severity::Warning;
        let count = match c.percent {
            None => s.warn("not checked"),
            Some(_) if c.total == 0 => s.dim(if scoped {
                "none in scope"
            } else {
                "none written yet"
            }),
            Some(p) => {
                let pct = format!("{p:.0}%");
                let pct = if c.covered == c.total {
                    s.ok(&pct)
                } else if warn {
                    s.warn(&pct)
                } else {
                    s.err(&pct)
                };
                format!("{}/{} ({pct})", c.covered, c.total)
            }
        };
        out.push_str(&format!(
            "  {}: {count}{}\n",
            c.sentence,
            if warn { " (wanted)" } else { "" }
        ));
        if !c.unavailable.is_empty() {
            let from = match c.unchecked {
                0 => String::new(),
                n => format!(" from {}", count_of(n, "item")),
            };
            out.push_str(&format!(
                "    {}\n",
                s.warn(&format!(
                    "not checked: links into {}{from} (not available)",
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
            out.push_str(&coverage_lines(s, &self.rules, true, self.scope.is_some()));
        }
        out.push_str(&coverage_verdict(s, &self.rules, self.narrowed));
        out
    }
}
