use super::*;

/// The last line of `tyr coverage` (also the TUI's status line in coverage mode): like
/// check's, how many rules, and how many required links are missing (an item missing two
/// rules' links counts twice), red when a failing rule is an error. `narrowed`: --rule or
/// --type was given. A rule nothing of which could be checked (an external project not
/// available) is not counted as met: the line ends with what was not checked. Nor is a rule
/// over no items: they are counted apart (`no items yet`), and when every rule has none
/// the line says there is nothing to cover.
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
    let met = (checked.iter())
        .filter(|r| r.covered == r.total && !r.open())
        .count();
    let n = count_of(checked.len(), "rule");
    let error = checked
        .iter()
        .any(|r| r.covered < r.total && r.severity == Severity::Error);
    if missing == 0 {
        if checked.iter().any(|r| r.open()) {
            // Not "every item": some lack a link that a project not available may hold.
            return format!(
                "{}: {n}, no item known to miss a link{tail}\n",
                s.warn("not all checked")
            );
        }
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
        format!(
            "{}: {n}, {met} met; {}{tail}\n",
            if error { s.err("gaps") } else { s.warn("gaps") },
            count_of(missing, "missing link")
        )
    }
}

/// What the rules could not check, when anything: "links into P (not available)", with the
/// projects of every rule; "links from P" for those that may link to items here.
fn not_checked_into(rules: &[RuleCoverage]) -> Option<String> {
    let mut into: Vec<String> = Vec::new();
    let mut from: Vec<String> = Vec::new();
    for r in rules {
        let (i, f) = r.unavailable_ends();
        for (list, more) in [(&mut into, i), (&mut from, f)] {
            for p in more {
                if !list.iter().any(|x| x == p) {
                    list.push(p.to_string());
                }
            }
        }
    }
    let ends = [("into", into), ("from", from)];
    let out: Vec<String> = (ends.iter())
        .filter(|(_, l)| !l.is_empty())
        .map(|(word, l)| format!("links {word} {}", l.join(", ")))
        .collect();
    (!out.is_empty()).then(|| format!("{} (not available)", out.join("; ")))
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
            Some(p) => {
                let pct = format!("{p:.0}%");
                let pct = if c.covered == c.total && !c.open() {
                    s.ok(&pct)
                } else if warn || c.covered == c.total {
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
        if let Some(what) = c.not_checked_words() {
            out.push_str(&format!(
                "    {}\n",
                s.warn(&format!("not checked: {what} (not available)"))
            ));
        }
        if let Some(line) = c.covered_from_line() {
            out.push_str(&format!("    {line}\n"));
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
        out.push_str(&stamp::stamp_line(s, self.stamp.as_ref()));
        out
    }
}
