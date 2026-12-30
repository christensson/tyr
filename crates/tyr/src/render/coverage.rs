//! The text of `tyr coverage`.

use super::*;
use tyr_core::api::coverage::{Doubts, to_review_line};
use tyr_core::api::known_gaps;

/// The last line of `tyr coverage` (also the TUI's status line in coverage mode): like
/// check's, how many rules, and how many required links are missing (an item missing two
/// rules' links counts twice), red when a failing rule is an error. `narrowed`: --rule or
/// --type was given. A rule nothing of which could be checked (an external project not
/// available) is not counted as met: the line ends with what was not checked. Nor is a rule
/// over no items: they are counted apart (`no items yet`), and when every rule has none
/// the line says there is nothing to cover. Missing links that are known gaps are counted
/// among the missing, and the line begins with `known gaps` when no other is left. It ends with
/// each of the `doubts`.
pub fn coverage_verdict(
    s: &Styles,
    rules: &[RuleCoverage],
    doubts: &Doubts,
    narrowed: bool,
) -> String {
    let mut out = counted(s, rules, narrowed);
    let lines = doubts.lines();
    if !lines.is_empty() {
        out.truncate(out.trim_end().trim_end_matches('.').len());
        for line in lines {
            out.push_str(&format!("; {}", s.warn(&line)));
        }
        out.push('\n');
    }
    out
}

/// The line of [`coverage_verdict`] without the doubts.
fn counted(s: &Styles, rules: &[RuleCoverage], narrowed: bool) -> String {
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
    // Rules over no items are neither met nor failed: counted apart.
    let empty = rules.iter().filter(|r| r.no_items()).count();
    let empty =
        (empty > 0).then(|| format!("{}: {}", s.warn("no items yet"), count_of(empty, "rule")));
    // Rules whose every item is excepted: neither met nor failed, said apart.
    let unneeded = rules.iter().filter(|r| r.none_needed()).count();
    let unneeded = (unneeded > 0).then(|| {
        format!(
            "{}: {}",
            s.warn("no item needs the link"),
            count_of(unneeded, "rule")
        )
    });
    let empty = match (empty, unneeded) {
        (Some(a), Some(b)) => Some(format!("{a}; {b}")),
        (a, b) => a.or(b),
    };
    let checked: Vec<&RuleCoverage> = rules.iter().filter(|r| r.total > 0).collect();
    if checked.is_empty() {
        return match (empty, tail.is_empty()) {
            (Some(e), true) => format!("{e}, nothing to cover\n"),
            (Some(e), false) => format!("{e}, nothing to cover; {tail}\n"),
            (None, _) => format!("{tail}\n"),
        };
    }
    let tail: String = (empty.into_iter().chain((!tail.is_empty()).then_some(tail)))
        .map(|t| format!("; {t}"))
        .collect();
    // 100 % is of the items that need a link: those that need none are always said.
    let tail = match rules.iter().map(RuleCoverage::excepted).sum::<usize>() {
        0 => tail,
        n => format!(
            "; {} {} none{tail}",
            count_of(n, "item"),
            if n == 1 { "needs" } else { "need" }
        ),
    };
    let missing: usize = checked.iter().map(|r| r.total - r.covered).sum();
    let is_met = |r: &&&RuleCoverage| r.covered == r.total && r.doubt_lines().is_empty();
    let met = checked.iter().filter(is_met).count();
    let n = count_of(checked.len(), "rule");
    let error = checked
        .iter()
        .any(|r| r.known() < r.missing() && r.severity == Severity::Error);
    let known: usize = checked.iter().map(|r| r.known()).sum();
    if missing == 0 {
        let that_needs = match rules.iter().any(|r| r.excepted() > 0) {
            true => "that needs one ",
            false => "",
        };
        format!(
            "{}: {n}, every item {}has its links{tail}\n",
            s.ok("covered"),
            that_needs
        )
    } else {
        let first = match (known == missing, error) {
            (true, _) => s.warn("known gaps"),
            (_, true) => s.err("gaps"),
            _ => s.warn("gaps"),
        };
        format!(
            "{first}: {n}, {met} met; {}{}{tail}\n",
            count_of(missing, "missing link"),
            known_gaps::of_missing(missing, known)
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
            None if c.not_checked() => s.warn("not checked"),
            None if c.none_needed() => {
                s.warn(&format!("no item needs it ({} excepted)", c.excepted()))
            }
            None => s.dim(if scoped {
                "none in scope"
            } else {
                "none written yet"
            }),
            Some(_) => {
                let pct = format!("{}%", c.whole_percent().unwrap_or_default());
                let pct = if c.covered == c.total {
                    s.ok(&pct)
                } else if warn || c.known() == c.missing() {
                    s.warn(&pct)
                } else {
                    s.err(&pct)
                };
                format!("{}/{} ({pct})", c.covered, c.total)
            }
        };
        out.push_str(&format!(
            "  {}: {count}{}{}\n",
            c.sentence,
            match c.known() {
                0 => String::new(),
                n => format!(", {}", known_gaps::counted(n)),
            },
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
        if let Some(line) = c.covered_from_line() {
            out.push_str(&format!("    {line}\n"));
        }
        for line in c.may_be_in_line().into_iter().chain(c.doubt_lines()) {
            out.push_str(&format!("    {}\n", s.warn(&line)));
        }
        // `tyr info` says how many only.
        for line in (c.exception_lines().iter()).take(if missing { usize::MAX } else { 1 }) {
            out.push_str(&format!(
                "    {}\n",
                if missing {
                    line
                } else {
                    line.trim_end_matches(':')
                }
            ));
        }
        if missing {
            for u in c.unknown() {
                out.push_str(&format!(
                    "    missing: {}  {}\n",
                    u.one_line(s),
                    s.dim(&format!("{}:{}", u.file, u.line))
                ));
            }
            for line in c.known_lines() {
                out.push_str(&format!("    {line}\n"));
            }
        }
    }
    out
}

/// With `--strict`, why it fails though no item lacks its link: a verdict that starts with
/// `covered` or `no items yet` would leave the exit status unexplained. `None` when it
/// passes, and when links are missing, which the counts say.
fn strict_failure(s: &Styles, r: &CoverageResult) -> Option<String> {
    if !r.strict || r.complete() || r.rules.iter().any(|r| r.known() < r.missing()) {
        return None;
    }
    let n = |is: fn(&RuleCoverage) -> bool| r.rules.iter().filter(|r| is(r)).count();
    let verb = |n: usize, one: &str, more: &str| if n == 1 { one } else { more }.to_string();
    let mut why = Vec::new();
    match (r.rules.is_empty(), r.narrowed) {
        (true, true) => why.push("no coverage rule of those link names or item types".to_string()),
        (true, false) => why.push(
            "no coverage rule in the model (require_incoming / require_outgoing)".to_string(),
        ),
        _ => {}
    }
    let empty = n(RuleCoverage::no_items);
    if empty > 0 {
        why.push(format!(
            "{} {} for no item {}",
            count_of(empty, "rule"),
            verb(empty, "holds", "hold"),
            if r.scope.is_some() { "in scope" } else { "yet" }
        ));
    }
    let unneeded = n(RuleCoverage::none_needed);
    if unneeded > 0 {
        why.push(format!(
            "no item needs the link of {}",
            count_of(unneeded, "rule")
        ));
    }
    let asks = (!why.is_empty()).then(|| {
        let of = match r.rules.is_empty() {
            true => "a rule that is met",
            false => "at least one",
        };
        format!("{}, and --strict asks for {of}", why.join("; "))
    });
    let not_checked = not_checked_into(&r.rules).map(|into| format!("not checked: {into}"));
    let known: usize = r.rules.iter().map(RuleCoverage::known).sum();
    let known = (known > 0).then(|| known_gaps::counted(known));
    let all: Vec<String> = (asks.into_iter())
        .chain(not_checked)
        .chain(r.doubts.lines())
        .chain(known)
        .collect();
    Some(format!("{}: {}\n", s.err("failed"), all.join("; ")))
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
        if let Some(line) = to_review_line(self.to_review) {
            out.push_str(&format!("  {}\n", s.warn(&s.cmd(&line))));
        }
        match strict_failure(s, self) {
            Some(line) => out.push_str(&line),
            None => out.push_str(&coverage_verdict(
                s,
                &self.rules,
                &self.doubts,
                self.narrowed,
            )),
        }
        out.push_str(&stamp::stamp_line(s, self.stamp.as_ref()));
        out
    }
}
