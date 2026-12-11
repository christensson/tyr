use super::*;

/// One line per coverage rule: `rule: covered/total (percent)`, and with `missing` the items
/// without the link under it.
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

impl Text for InfoResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        let p = &self.project;
        let mut about = vec![tilde(&p.root), format!("model {}", p.model)];
        if let Some(v) = &p.vcs {
            about.push(format!("vcs {v}"));
        }
        if let Some(i) = &p.index {
            let i = std::path::Path::new(i);
            let name = i.file_name().unwrap_or_default().to_string_lossy();
            let dir = i
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            about.push(format!("via {name} ({})", tilde(&dir)));
        }
        out.push_str(&format!(
            "{}{}  {}\n",
            heading(s, "Project"),
            s.id(p.id.as_deref().unwrap_or("(no id)")),
            s.dim(&about.join(", "))
        ));
        if let Some(sc) = &self.scope {
            out.push_str(&format!(
                "{}{} ({} of {} item{})\n",
                heading(s, "Scope"),
                sc.paths.join(", "),
                sc.items,
                sc.items_total,
                plural(sc.items_total)
            ));
        }
        let c = &self.check;
        out.push_str(&format!(
            "{}{}: {}, {}  {}\n",
            heading(s, "Check"),
            if c.errors == 0 {
                s.ok("ok")
            } else {
                s.err("failed")
            },
            count_of(c.errors, "error"),
            count_of(c.warnings, "warning"),
            s.dim(&s.cmd("(`tyr check`)"))
        ));

        let d = &self.documents;
        let mut kinds = vec![format!("{} with items", d.with_items)];
        if d.without_items > 0 {
            kinds.push(format!(
                "{} with only references, lists or tables",
                d.without_items
            ));
        }
        out.push_str(&format!(
            "{}{} in {} files scanned: {}\n",
            heading(s, "Documents"),
            d.total,
            self.files_scanned,
            kinds.join(", ")
        ));
        let rows: Vec<(String, usize)> = d
            .by_file_type
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        out.push_str(&count_rows(&rows, |k| k.to_string()));

        out.push_str(&format!("{}{}\n", heading(s, "Items"), self.items));
        if self.obsolete > 0 {
            out.push_str(&format!(
                "  {}\n",
                s.dim(&format!(
                    "and {} obsolete, not counted (see them with tyr list -q obsolete)",
                    self.obsolete
                ))
            ));
        }
        let rows: Vec<(String, usize)> = self
            .items_by_type
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        out.push_str(&count_rows(&rows, |k| s.ty(k)));
        out.push_str(&format!("{}{}\n", heading(s, "Links"), self.links));
        let rows: Vec<(String, usize)> = self
            .links_by_type
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        out.push_str(&count_rows(&rows, |k| s.link(k)));
        if let Some(r) = &self.review {
            let suspect = format!("{} suspect", r.suspect);
            out.push_str(&format!(
                "{}{}, {} unreviewed{}\n",
                heading(s, "Review"),
                if r.suspect > 0 {
                    s.warn(&suspect)
                } else {
                    suspect
                },
                r.unreviewed,
                if r.suspect + r.unreviewed > 0 {
                    format!("  {}", s.dim(&s.cmd("(`tyr review`)")))
                } else {
                    String::new()
                }
            ));
        }

        if let Some(r) = &self.refs {
            let mut problems = Vec::new();
            if r.stale > 0 {
                problems.push(s.warn(&format!("{} stale", r.stale)));
            }
            if r.dangling > 0 {
                problems.push(s.err(&format!("{} dangling", r.dangling)));
            }
            let queries = |n: usize| if n == 1 { "query" } else { "queries" };
            if r.stale_queries > 0 {
                problems.push(s.warn(&format!(
                    "{} stale {}",
                    r.stale_queries,
                    queries(r.stale_queries)
                )));
            }
            if r.stale_tables > 0 {
                problems.push(s.warn(&format!(
                    "{} stale table{}",
                    r.stale_tables,
                    plural(r.stale_tables)
                )));
            }
            if r.invalid_queries > 0 {
                problems.push(s.err(&format!(
                    "{} invalid {}",
                    r.invalid_queries,
                    queries(r.invalid_queries)
                )));
            }
            let problems = if problems.is_empty() {
                String::new()
            } else {
                format!(" ({})", problems.join(", "))
            };
            out.push_str(&format!(
                "{}{}{problems}, to {}\n",
                heading(s, "References"),
                r.total,
                count_of(r.items_referred_to, "item")
            ));
            let rows: Vec<(String, usize)> = [
                ("in items", r.in_items),
                ("outside items", r.outside_items),
                ("lists", r.lists),
                ("tables", r.tables),
                ("queries", r.queries),
            ]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| (k.to_string(), n))
            .collect();
            out.push_str(&count_rows(&rows, |k| k.to_string()));
        }

        if !self.externals.is_empty() {
            out.push_str(&format!(
                "{}{}  {}\n",
                heading(s, "Externals"),
                self.externals.len(),
                s.dim(&s.cmd("(`tyr projects`)"))
            ));
            let w = self
                .externals
                .iter()
                .map(|e| e.id.chars().count())
                .max()
                .unwrap_or(0);
            for e in &self.externals {
                let held = match e.items {
                    Some(n) => count_of(n, "item"),
                    None => s.warn("not available"),
                };
                out.push_str(&format!(
                    "  {}{}  {held}; from here {}, {}{}\n",
                    s.id(&e.id),
                    " ".repeat(w - e.id.chars().count()),
                    count_of(e.links, "link"),
                    count_of(e.refs, "reference"),
                    if e.readonly {
                        s.dim(" (read-only from here)")
                    } else {
                        String::new()
                    },
                ));
            }
        }

        if !self.coverage.is_empty() {
            out.push_str(&format!(
                "{}{}\n",
                heading(s, "Coverage"),
                s.dim(&s.cmd("(`tyr coverage` lists the items without the link)"))
            ));
            out.push_str(&coverage_lines(s, &self.coverage, false));
        }
        let t = &self.timing;
        out.push_str(&format!(
            "{}{} ms: model {} ms, scan {} ms ({} files, {}{}), index {} ms\n",
            heading(s, "Load time"),
            ms(t.total_ms),
            ms(t.model_ms),
            ms(t.scan_ms),
            self.files_scanned,
            bytes(t.bytes_scanned),
            t.derive_ms
                .map(|d| format!(", derived values {} ms", ms(d)))
                .unwrap_or_default(),
            ms(t.index_ms)
        ));
        out
    }
}
