//! Text output of command results for the terminal and for MCP's text content.
//!
//! Results are plain data in tyr-core; how they read as text is a frontend concern.

use anstyle::{AnsiColor, Style};
use tyr_core::api::ItemSummary;
use tyr_core::api::check::CheckResult;
use tyr_core::api::coverage::{CoverageResult, RuleCoverage};
use tyr_core::api::create::{CreateManyResult, CreateOutput, CreateResult};
use tyr_core::api::delete::DeleteResult;
use tyr_core::api::document::{DocResult, EditDocResult};
use tyr_core::api::history::{
    Change, ChangedItem, CommitLog, ImpactResult, LogEnd, LogResult, LogStart,
};
use tyr_core::api::info::InfoResult;
use tyr_core::api::init::InitResult;
use tyr_core::api::link::LinkResult;
use tyr_core::api::list::{LinkView, ListResult, RefView, ShowResult, TraceNode, TraceResult};
use tyr_core::api::obsolete::ObsoleteResult;
use tyr_core::api::projects::{ProjectsResult, Role};
use tyr_core::api::reference::RefResult;
use tyr_core::api::review::ReviewResult;
use tyr_core::api::set::SetResult;
use tyr_core::diagnostic::Severity;
use tyr_core::graph::value_text;
use tyr_core::vcs::Commit;

/// A result that can be shown as text.
pub trait Text {
    fn text(&self, s: &Styles) -> String;
}

/// `tyr link` and `tyr unlink` share a result; `removing` selects the wording.
pub trait LinkText {
    fn text(&self, s: &Styles, removing: bool) -> String;
}

/// An item on one line: `REQ-1 1a2b3c4d sw_req  Title`.
pub trait OneLine {
    fn one_line(&self, s: &Styles) -> String;
}

/// `path` with the user's home directory written as `~`, for display.
fn tilde(path: &str) -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

impl Text for ProjectsResult {
    fn text(&self, s: &Styles) -> String {
        // Columns: id, where it is (or that it is missing), how that is known, what is there.
        let rows: Vec<[String; 4]> = self
            .projects
            .iter()
            .map(|p| {
                let id = p.id.clone().unwrap_or_else(|| "(no id)".into());
                let place = match &p.path {
                    Some(path) => tilde(path),
                    None => "not found".into(),
                };
                let source = match p.role {
                    Role::This => "this project".to_string(),
                    _ => p.source.as_deref().map(tilde).unwrap_or_default(),
                };
                let what = match (&p.problem, p.items, &p.id) {
                    (Some(why), _, Some(id)) if why == tyr_core::api::NOT_FOUND => {
                        format!("record it with: tyr projects add {id} PATH")
                    }
                    (Some(why), _, _) => why.clone(),
                    (None, Some(n), _) => format!("{n} item{}", if n == 1 { "" } else { "s" }),
                    (None, None, _) => String::new(),
                };
                [id, place, source, what]
            })
            .collect();
        let width = |c: usize| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0);
        let (w0, w1, w2) = (width(0), width(1), width(2));
        let mut out = String::new();
        for (p, r) in self.projects.iter().zip(&rows) {
            let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(t.chars().count()));
            let place = if p.available {
                r[1].clone()
            } else {
                s.err(&r[1])
            };
            let what = if p.available {
                s.dim(&r[3])
            } else {
                s.warn(&r[3])
            };
            let mut note = match p.role {
                Role::Indirect => s.dim("  (through another external)"),
                Role::Registered => s.dim("  (not used here)"),
                _ => String::new(),
            };
            if p.readonly {
                note.push_str(&s.dim("  (read-only from here)"));
            }
            let line = format!(
                "{}{}  {place}{}  {}{}  {what}{note}",
                s.id(&r[0]),
                pad(&r[0], w0),
                pad(&r[1], w1),
                s.dim(&r[2]),
                pad(&r[2], w2),
            );
            out.push_str(line.trim_end());
            out.push('\n');
        }
        if self.projects.len() == 1 && self.projects[0].id.is_none() {
            out.push_str(
                &s.dim("Add `id: …` to the model so that other projects can refer to this one.\n"),
            );
        }
        out
    }
}

/// The heading of a section of `info`, padded so that the values line up.
fn heading(s: &Styles, h: &str) -> String {
    format!(
        "{}{}",
        s.bold(h),
        " ".repeat(12usize.saturating_sub(h.chars().count()))
    )
}

/// Rows `  name  n`, the numbers right-aligned after the longest name.
fn count_rows(rows: &[(String, usize)], name: impl Fn(&str) -> String) -> String {
    let w = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0);
    rows.iter()
        .map(|(k, n)| {
            format!(
                "  {}{} {n:>5}\n",
                name(k),
                " ".repeat(w - k.chars().count())
            )
        })
        .collect()
}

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

fn coverage_lines(s: &Styles, rules: &[RuleCoverage], missing: bool) -> String {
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

impl Text for CreateResult {
    fn text(&self, s: &Styles) -> String {
        match (&self.text, &self.file) {
            (Some(t), _) => t.clone(),
            (None, Some(f)) => {
                let assigned: String = self
                    .assigned
                    .iter()
                    .map(|(k, v)| format!("  {k}={v}"))
                    .collect();
                let key = self
                    .key
                    .as_deref()
                    .filter(|k| !self.assigned.values().any(|v| v == k))
                    .map(|k| format!("  {k}"))
                    .unwrap_or_default();
                let findings = findings_text(s, &self.findings);
                let above = self
                    .code_below
                    .as_deref()
                    .map(|c| format!(", above `{c}`"))
                    .unwrap_or_default();
                format!(
                    "{}{key}  {}{above}{assigned}\n{findings}",
                    s.id(&self.id),
                    s.dim(&format!("{f}:{}", self.line.unwrap_or(1)))
                )
            }
            (None, None) => format!("{}\n", self.id),
        }
    }
}

impl Text for CreateManyResult {
    fn text(&self, s: &Styles) -> String {
        self.created.iter().map(|c| c.text(s)).collect()
    }
}

impl Text for CreateOutput {
    fn text(&self, s: &Styles) -> String {
        match self {
            CreateOutput::One(r) => r.text(s),
            CreateOutput::Many(r) => r.text(s),
        }
    }
}

impl Text for CheckResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for f in &self.fixed {
            if !f.ids.is_empty() {
                out.push_str(&format!(
                    "{}: assigned {} new id{}\n",
                    f.file,
                    f.ids.len(),
                    plural(f.ids.len())
                ));
            }
            match (f.restyled, f.restyled_doc) {
                (0, false) => {}
                (0, true) => out.push_str(&format!("{}: rewrote the document's tag\n", f.file)),
                (n, doc) => out.push_str(&format!(
                    "{}: rewrote the tags of {n} item{}{}\n",
                    f.file,
                    plural(n),
                    if doc { " and the document's tag" } else { "" }
                )),
            }
            if f.rewrapped > 0 {
                out.push_str(&format!(
                    "{}: wrapped {} long opening tag{}\n",
                    f.file,
                    f.rewrapped,
                    plural(f.rewrapped)
                ));
            }
            if f.targets > 0 {
                out.push_str(&format!(
                    "{}: wrote the target's id in {} link{} written by key\n",
                    f.file,
                    f.targets,
                    plural(f.targets)
                ));
            }
            if f.link_texts > 0 {
                out.push_str(&format!(
                    "{}: wrote the target's key as the text of {} link{}\n",
                    f.file,
                    f.link_texts,
                    plural(f.link_texts)
                ));
            }
            if f.plain_keys > 0 {
                out.push_str(&format!(
                    "{}: turned {} plain key{} into {}\n",
                    f.file,
                    f.plain_keys,
                    plural(f.plain_keys),
                    if f.plain_keys == 1 {
                        "a reference"
                    } else {
                        "references"
                    }
                ));
            }
            if f.reviewed > 0 {
                out.push_str(&format!(
                    "{}: recorded {} reviewed link{} again: the text its target shows is unchanged\n",
                    f.file,
                    f.reviewed,
                    plural(f.reviewed)
                ));
            }
            if f.refs > 0 {
                out.push_str(&format!(
                    "{}: rewrote {} reference{}\n",
                    f.file,
                    f.refs,
                    plural(f.refs)
                ));
            }
            if f.queries > 0 {
                out.push_str(&format!(
                    "{}: rewrote the items of {}\n",
                    f.file,
                    if f.queries == 1 {
                        "1 query".to_string()
                    } else {
                        format!("{} queries", f.queries)
                    }
                ));
            }
            if f.tables > 0 {
                out.push_str(&format!(
                    "{}: rewrote the rows of {} table{}\n",
                    f.file,
                    f.tables,
                    plural(f.tables)
                ));
            }
            if f.derived > 0 {
                out.push_str(&format!(
                    "{}: removed {} value{} written under a derived field's name\n",
                    f.file,
                    f.derived,
                    plural(f.derived)
                ));
            }
            if f.paired > 0 {
                out.push_str(&format!(
                    "{}: paired {} self-closing tag{} in documentation comments\n",
                    f.file,
                    f.paired,
                    plural(f.paired)
                ));
            }
        }
        for d in self.diagnostics.iter().flatten() {
            let sev = match d.severity {
                Severity::Error => s.err(&format!("error[{}]", d.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", d.code)),
            };
            let item = d
                .item
                .as_deref()
                .map(|k| format!("{k}: "))
                .unwrap_or_default();
            out.push_str(&format!(
                "{}:{}:{}: {sev}: {item}{}\n",
                d.file,
                d.line,
                d.col,
                s.cmd(&d.message)
            ));
        }
        for c in self.summary.iter().flatten() {
            let sev = match c.severity {
                Severity::Error => s.err(&format!("error[{}]", c.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", c.code)),
            };
            let rule = c
                .rule
                .as_deref()
                .map(|r| format!(" {r}"))
                .unwrap_or_default();
            out.push_str(&format!("{sev}: {}{rule}\n", c.count));
            for d in &c.examples {
                let item = d
                    .item
                    .as_deref()
                    .map(|k| format!("{k}: "))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "  {}:{}:{}: {item}{}\n",
                    d.file,
                    d.line,
                    d.col,
                    s.cmd(&d.message)
                ));
            }
            if c.count > c.examples.len() {
                // The keys the examples do not show already.
                let rest: Vec<&str> = c
                    .items
                    .iter()
                    .filter(|k| !c.examples.iter().any(|d| d.item.as_ref() == Some(*k)))
                    .map(String::as_str)
                    .collect();
                let more = format!("and {} more", c.count - c.examples.len());
                // Past the keys named: how many more items, and where all are.
                let left = match c.items_more {
                    0 => String::new(),
                    n => format!(
                        ", {}",
                        s.dim(&s.cmd(&format!("and {n} more item{} (`tyr check`)", plural(n))))
                    ),
                };
                if rest.is_empty() {
                    out.push_str(&format!("  {}\n", s.dim(&more)));
                } else {
                    out.push_str(&format!("  {}: {}{left}\n", s.dim(&more), rest.join(", ")));
                }
            }
        }
        if let Some(h) = &self.hint {
            out.push_str(&format!("{}\n", s.dim(&s.cmd(h))));
        }
        for n in &self.notes {
            out.push_str(&format!("{}\n", s.dim(&s.cmd(&format!("note: {n}")))));
        }
        let status = if self.errors == 0 {
            s.ok("ok")
        } else {
            s.err("failed")
        };
        let place = match &self.scope {
            Some(paths) => paths.join(", "),
            None => format!("{} file{}", self.files_scanned, plural(self.files_scanned)),
        };
        let refs = if self.refs > 0 {
            format!(", {} reference{}", self.refs, plural(self.refs))
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{status}: {} item{}, {} link{}{refs} in {place}; {} error{}, {} warning{}\n",
            self.items,
            plural(self.items),
            self.links,
            plural(self.links),
            self.errors,
            plural(self.errors),
            self.warnings,
            plural(self.warnings),
        ));
        out
    }
}

pub fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

impl LinkText for LinkResult {
    /// `removing` selects the wording for `tyr unlink`.
    fn text(&self, s: &Styles, removing: bool) -> String {
        let what = match (removing, self.changed) {
            (false, true) => "linked",
            (false, false) => "already linked",
            (true, _) => "unlinked",
        };
        // The finding `unreviewed-link` below names the `tyr review` that confirms it.
        let reviewed = if self.reviewed {
            format!(" {}", s.dim("(reviewed: records the target as it is now)"))
        } else if self.unreviewed {
            format!(" {}", s.dim("(unreviewed)"))
        } else {
            String::new()
        };
        format!(
            "{what}: {}\n  {} → {}{reviewed}\n{}",
            self.from.one_line(s),
            s.link(&self.link_types.join(",")),
            self.to.one_line(s),
            findings_text(s, &self.findings)
        )
    }
}

/// What `check` now reports about the items a write touched, one indented line each in the
/// warning colour (`code: message`).
fn findings_text(s: &Styles, findings: &[String]) -> String {
    findings
        .iter()
        .map(|m| format!("  {}\n", s.warn(&s.cmd(m))))
        .collect()
}

impl Text for RefResult {
    /// `referred: SW-2 …` (or the document), then `ref → SYS-1 …` per item, and where.
    fn text(&self, s: &Styles) -> String {
        let host = match &self.from {
            Some(it) => it.one_line(s),
            None => self.file.clone(),
        };
        if !self.changed {
            return format!(
                "already listed: {}\n  {}\n",
                self.to
                    .iter()
                    .map(|t| t.one_line(s))
                    .collect::<Vec<_>>()
                    .join("\n  "),
                s.dim(&format!("in {host}"))
            );
        }
        if let Some(r) = &self.removed {
            let mut what = Vec::new();
            match (r.lists, &r.block) {
                (0, _) => {}
                (1, Some(b)) => what.push(format!("the {b}")),
                (1, None) => what.push("a list or table".to_string()),
                (n, _) => what.push(format!("{n} lists or tables")),
            }
            if r.refs > 0 || what.is_empty() {
                what.push(count_of(r.refs, "reference"));
            }
            let mut out = format!("removed: {} from {host}\n", what.join(" with "));
            // Entries taken out of one list: which one.
            if let (0, Some(b)) = (r.lists, &r.block) {
                out.push_str(&format!("  {}\n", s.dim(&format!("in the {b}"))));
            }
            for t in &self.to {
                out.push_str(&format!("  {} → {}\n", s.link("ref"), t.one_line(s)));
            }
            out.push_str(&format!(
                "  {}\n",
                s.dim(&format!("at {}:{}", self.file, self.line))
            ));
            out.push_str(&findings_text(s, &self.findings));
            return out;
        }
        let mut out = format!("referred: {host}\n");
        for t in &self.to {
            out.push_str(&format!("  {} → {}\n", s.link("ref"), t.one_line(s)));
        }
        if let Some(q) = &self.query {
            out.push_str(&format!(
                "  {} {}: {}\n",
                s.link("query"),
                q.q,
                count_of(q.found, "item")
            ));
        }
        out.push_str(&format!(
            "  {}\n",
            s.dim(&format!(
                "{}{}:{}",
                if self.table {
                    "in a table at "
                } else if self.list {
                    "in a list at "
                } else {
                    "at "
                },
                self.file,
                self.line
            ))
        ));
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

/// A document's own id, layout and fields on one line (`id=…  tyr-layout=…  owner=…`),
/// empty when it has none.
pub fn doc_about(d: &tyr_core::scan::Document) -> String {
    let mut about: Vec<String> = Vec::new();
    if d.raw_id.is_some() {
        about.push(format!("id={}", d.id));
    }
    if let Some(l) = d.tag.as_ref().and_then(|t| t.layout.as_ref()) {
        about.push(format!("tyr-layout={l}"));
    }
    about.extend(
        d.fields
            .iter()
            .map(|(k, v)| format!("{k}={}", value_text(v))),
    );
    about.join("  ")
}

impl Text for DocResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if let Some(docs) = &self.documents {
            for d in docs {
                out.push_str(&format!(
                    "{}  {} item{}\n",
                    d.file,
                    d.items,
                    plural(d.items)
                ));
            }
            return out;
        }
        if let Some(f) = &self.file {
            out.push_str(&format!("{}\n", s.bold(f)));
            let mut about: Vec<String> = Vec::new();
            if let Some(id) = &self.id {
                about.push(format!("id={id}"));
            }
            if let Some(l) = &self.layout {
                about.push(format!("tyr-layout={l}"));
            }
            about.extend(
                self.fields
                    .iter()
                    .map(|(k, v)| format!("{k}={}", value_text(v))),
            );
            if !about.is_empty() {
                out.push_str(&s.dim(&about.join("  ")));
                out.push('\n');
            }
            out.push('\n');
        }
        for p in &self.parts {
            if let Some(t) = &p.table {
                // The table as a grid, its rows as they are now.
                let headings: Vec<String> = t
                    .columns
                    .iter()
                    .map(|c| tyr_core::refs::heading(c))
                    .collect();
                let cells: Vec<Vec<String>> = t.rows.iter().map(|r| r.cells.clone()).collect();
                let lines = tyr_core::refs::grid(&headings, &cells, false);
                out.push_str(&format!("{:>4}  {}\n\n", p.line, lines.join("\n      ")));
                continue;
            }
            if let Some(t) = &p.text {
                out.push_str(&format!(
                    "{:>4}  {}\n\n",
                    p.line,
                    t.replace('\n', "\n      ")
                ));
            }
            if let Some(it) = &p.item {
                let mark = if it.obsolete { " (obsolete)" } else { "" };
                match &it.text {
                    Some(t) => out.push_str(&format!(
                        "{:>4}  [{} {}] {}{mark}\n      {}\n\n",
                        p.line,
                        s.id(&it.item),
                        s.dim(&it.item_type),
                        it.title,
                        t.trim_end().replace('\n', "\n      ")
                    )),
                    None => out.push_str(&format!(
                        "{:>4}  [{} {}] {}{mark}\n\n",
                        p.line,
                        s.id(&it.item),
                        s.dim(&it.item_type),
                        it.title
                    )),
                }
            }
        }
        out
    }
}

impl Text for EditDocResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = edit_doc_changed(self);
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

/// The files an `edit_doc` changed, or that it changed none.
fn edit_doc_changed(r: &EditDocResult) -> String {
    if let Some(n) = r.edits {
        if r.files.is_empty() {
            format!("unchanged ({n} edit{})\n", plural(n))
        } else {
            format!("changed: {} ({n} edit{})\n", r.files.join(", "), plural(n))
        }
    } else if r.changed && r.files.len() > 1 {
        format!("changed: {}\n", r.files.join(", "))
    } else if r.changed {
        format!("changed: {}\n", r.file)
    } else {
        format!("unchanged: {}\n", r.file)
    }
}

impl Text for DeleteResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for d in &self.deleted {
            out.push_str(&format!("deleted: {}\n", d.one_line(s)));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for tyr_core::api::moving::MoveResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for m in &self.moved {
            out.push_str(&format!(
                "moved: {}  ({}:{})\n",
                m.one_line(s),
                m.file,
                m.line
            ));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for tyr_core::api::edit_model::EditModelResult {
    fn text(&self, s: &Styles) -> String {
        let what = if self.written {
            "changed"
        } else if self.changed {
            "valid, not written"
        } else {
            "unchanged, valid"
        };
        let mut msg = format!(
            "{what}: {} ({} item types, {} link rules)\n",
            self.path, self.item_types, self.link_rules
        );
        for x in &self.externals {
            msg.push_str(&format!("{}\n", s.cmd(x)));
        }
        if let Some(h) = &self.hint {
            msg.push_str(&format!("{}\n", s.cmd(h)));
        }
        msg
    }
}

impl Text for InitResult {
    fn text(&self, _s: &Styles) -> String {
        let mut msg = match (&self.path, &self.index) {
            (Some(m), None) => format!("created {m}\n"),
            (model, Some(i)) => {
                // Named from the index's directory: `software/reqs/tyr-model.yaml`.
                let top = std::path::Path::new(i)
                    .parent()
                    .unwrap_or(std::path::Path::new(""));
                let rel = |p: &str| {
                    let r = std::path::Path::new(p)
                        .strip_prefix(top)
                        .unwrap_or(std::path::Path::new(p));
                    r.components()
                        .map(|c| c.as_os_str().to_string_lossy().into_owned())
                        .collect::<Vec<_>>()
                        .join("/")
                };
                match model {
                    Some(m) => format!("created {} and {} in {}\n", rel(m), rel(i), top.display()),
                    None => format!(
                        "created {} in {}: it opens the project in {}\n",
                        rel(i),
                        top.display(),
                        self.opens.as_deref().unwrap_or_default()
                    ),
                }
            }
            (None, None) => String::new(),
        };
        if self.vcs.is_some() {
            msg.push_str("found a git repository: `vcs: git` is set, for impact, log and diff\n");
        }
        if let Some(p) = &self.split_from {
            msg.push_str(&format!(
                "note: this directory was part of the project at {p}; it is now a separate project\n"
            ));
        }
        if self.path.is_some() {
            msg.push_str(
                "next: edit the model (the model schema describes every key), then create items and check\n",
            );
        } else {
            msg.push_str("next: `tyr check` here checks that project\n");
        }
        msg
    }
}

/// A value of several lines as its first line and how many there are (ADR 0027); a
/// value of one line as it is.
pub fn first_line_of(v: &str) -> String {
    let n = v.lines().count();
    if n <= 1 {
        return v.to_string();
    }
    format!("{} … ({n} lines)", v.lines().next().unwrap_or(""))
}

impl Text for SetResult {
    fn text(&self, s: &Styles) -> String {
        if self.changed.is_empty() && !self.text_changed {
            return format!("unchanged: {}\n", self.item.one_line(s));
        }
        let mut out = format!("changed: {}\n", self.item.one_line(s));
        let short = |v: &String| first_line_of(v);
        for c in &self.changed {
            let (old, new) = (c.old.as_ref().map(short), c.new.as_ref().map(short));
            let line = match (&old, &new) {
                (Some(o), Some(n)) => {
                    // A multiple field also names what it gained and lost, as diff does.
                    let delta: Vec<String> = c
                        .added
                        .iter()
                        .map(|v| s.ok(&format!("+{v}")))
                        .chain(c.removed.iter().map(|v| s.err(&format!("-{v}"))))
                        .collect();
                    let delta = if delta.is_empty() {
                        String::new()
                    } else {
                        format!("  ({})", delta.join(" "))
                    };
                    format!("  {}: {} → {}{delta}", c.name, s.dim(o), s.ok(n))
                }
                (None, Some(n)) => format!("  {}: {}", c.name, s.ok(&format!("+ {n}"))),
                (Some(o), None) => format!("  {}: {}", c.name, s.err(&format!("- {o} (removed)"))),
                (None, None) => continue,
            };
            out.push_str(&line);
            out.push('\n');
        }
        if self.text_changed {
            out.push_str("  text changed\n");
            for l in &self.lines {
                let line = if l.starts_with('-') {
                    s.err(l)
                } else {
                    s.ok(l)
                };
                out.push_str(&format!("    {line}\n"));
            }
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for ObsoleteResult {
    fn text(&self, s: &Styles) -> String {
        let what = match (self.obsolete, self.changed) {
            (true, true) => "obsolete",
            (true, false) => "already obsolete",
            (false, true) => "active again",
            (false, false) => "not obsolete",
        };
        let mut out = format!("{what}: {}\n", self.item.one_line(s));
        if !self.linked_from.is_empty() {
            out.push_str(&format!(
                "{}\n",
                s.warn("still linked from (retarget or remove these links):")
            ));
            for l in &self.linked_from {
                out.push_str(&format!("  {}\n", l.one_line(s)));
            }
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

/// ` (suspect)` or ` (unreviewed)` after a linked item, or nothing.
fn review_suffix(s: &Styles, review: Option<&str>) -> String {
    review.map_or(String::new(), |r| format!(" {}", review_mark(s, r)))
}

/// A link's review state as every view marks it: `(suspect)` in the warning colour,
/// `(unreviewed)` dim.
pub fn review_mark(s: &Styles, state: &str) -> String {
    let mark = format!("({state})");
    if state == "suspect" {
        s.warn(&mark)
    } else {
        s.dim(&mark)
    }
}

impl Text for ReviewResult {
    /// Each item once, with its links below it as `tyr link` shows them, then the links not
    /// reviewed with the reason and the `tyr unlink` that removes one, then a count.
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        let mut last: Option<&str> = None;
        for l in &self.links {
            if last != Some(l.item.id.as_str()) {
                let head = if self.reviewed { "reviewed: " } else { "" };
                out.push_str(&format!("{head}{}\n", l.item.one_line(s)));
                last = Some(&l.item.id);
            }
            let mut mark = if let Some(was) = &l.was {
                s.dim(&format!("(was {was})"))
            } else {
                review_mark(s, &l.state)
            };
            if let Some(c) = &l.reviewed_version {
                let id = &c.id[..c.id.len().min(8)];
                mark.push_str(&s.dim(&format!(" reviewed against {id}")));
            }
            out.push_str(&format!(
                "  {} → {} {mark}\n",
                s.link(&l.link_type),
                l.target.one_line(s)
            ));
        }
        let mut last: Option<&str> = None;
        for l in &self.skipped {
            if last != Some(l.item.id.as_str()) {
                out.push_str(&format!("not reviewed: {}\n", l.item.one_line(s)));
                last = Some(&l.item.id);
            }
            let unlink = s.cmd(&format!(
                "(`tyr unlink {} {} {}`, or link another item)",
                l.item.name(),
                l.link_type,
                l.target.name()
            ));
            out.push_str(&format!(
                "  {} → {}: {} {unlink}\n",
                s.link(&l.link_type),
                l.target.one_line(s),
                s.cmd(&l.reason),
            ));
        }
        let n = self.links.len();
        let skipped = match self.skipped.len() {
            0 => String::new(),
            k => format!("; {k} not reviewed"),
        };
        if n == 0 {
            out.push_str(&format!("nothing to review{skipped}\n"));
        } else if self.reviewed {
            out.push_str(&format!("reviewed {n} link{}{skipped}\n", plural(n)));
        } else {
            let suspect = self.links.iter().filter(|l| l.state == "suspect").count();
            let mut parts = Vec::new();
            if suspect > 0 {
                parts.push(format!("{suspect} suspect"));
            }
            if n > suspect {
                parts.push(format!("{} unreviewed", n - suspect));
            }
            out.push_str(&format!(
                "{n} link{} to review ({}){skipped}\n",
                plural(n),
                parts.join(", ")
            ));
        }
        // Another project's links to items here: counted and pointed at, reviewed there.
        for e in &self.elsewhere {
            out.push_str(&format!(
                "{} {}\n",
                e.waiting(&e.project),
                s.cmd(&format!("(`{}`)", e.command))
            ));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for ListResult {
    fn text(&self, s: &Styles) -> String {
        if let Some(groups) = &self.groups {
            let mut out = String::new();
            for g in groups {
                let values: Vec<String> = g
                    .values
                    .iter()
                    .map(|(k, v)| {
                        let v = if v.is_null() {
                            "-".to_string()
                        } else {
                            value_text(v)
                        };
                        format!("{k}={v}")
                    })
                    .collect();
                out.push_str(&format!("{:>5}  {}\n", g.count, values.join("  ")));
            }
            out.push_str(&format!("{:>5}  in all\n", self.count.unwrap_or(0)));
            if self.groups_overlap {
                out.push_str(
                    &s.dim("items with several values count once in each value's group\n"),
                );
            }
            return out;
        }
        if let Some(rows) = &self.rows {
            let mut out = String::new();
            for r in rows {
                let cells: Vec<String> = r
                    .iter()
                    .map(|v| {
                        if v.is_null() {
                            "-".to_string()
                        } else {
                            value_text(v)
                        }
                    })
                    .collect();
                out.push_str(&cells.join("\t"));
                out.push('\n');
            }
            if let Some(n) = self.count {
                out.push_str(&s.dim(&format!("{} of {n} item{}\n", rows.len(), plural(n))));
            }
            return out;
        }
        if self.items.is_empty()
            && let Some(n) = self.count
        {
            return format!("{n} item{}\n", plural(n));
        }
        if self.items.is_empty()
            && let Some(paths) = &self.scope
        {
            return format!("No items in {}\n", paths.join(", "));
        }
        // `full` leaves the short id out of the JSON; the table shows it all the same. A
        // document's key is its path, which is also its location: shown once.
        let is_doc = |r: &tyr_core::api::ItemSummary| r.item_type == tyr_core::model::DOC_TYPE;
        let rows: Vec<tyr_core::api::ItemSummary> = self
            .items
            .iter()
            .map(|i| {
                let mut s = i.summary.clone();
                if s.short_id.is_empty() && !is_doc(&s) {
                    s.short_id = s.id.chars().take(8).collect();
                }
                s
            })
            .collect();
        let width = |t: &str| t.chars().count();
        let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(width(t)));
        let kw = rows
            .iter()
            .map(|r| r.key.as_deref().map_or(0, width))
            .max()
            .unwrap_or(0);
        let tw = rows.iter().map(|r| width(&r.item_type)).max().unwrap_or(0);
        let iw = rows.iter().map(|r| width(&r.short_id)).max().unwrap_or(0);
        let loc_of = |r: &tyr_core::api::ItemSummary| {
            if is_doc(r) {
                String::new()
            } else {
                format!("{}:{}", r.file, r.line)
            }
        };
        let lw = rows.iter().map(|r| width(&loc_of(r))).max().unwrap_or(0);
        // Columns: id, key, type, title, location. Only the title is cut to fit a terminal.
        let fixed =
            if iw > 0 { iw + 2 } else { 0 } + if kw > 0 { kw + 2 } else { 0 } + tw + 2 + 2 + lw;
        let title_w = terminal_width().map(|w| w.saturating_sub(fixed).max(20));
        let mut out = String::new();
        for r in rows {
            let loc = loc_of(&r);
            let id = if iw > 0 {
                format!("{}{}  ", s.id(&r.short_id), pad(&r.short_id, iw))
            } else {
                String::new()
            };
            let key = if kw > 0 {
                let k = r.key.as_deref().unwrap_or("");
                format!("{}{}  ", s.key(k), pad(k, kw))
            } else {
                String::new()
            };
            let full = if r.obsolete {
                format!("(obsolete) {}", r.title)
            } else {
                r.title.clone()
            };
            let title = match title_w {
                Some(w) => {
                    let t = truncate(&full, w);
                    format!("{t}{}", pad(&t, w))
                }
                None => full,
            };
            let loc = if loc.is_empty() {
                String::new()
            } else {
                format!("  {}", s.dim(&loc))
            };
            let line = format!(
                "{id}{key}{}{}  {title}{loc}",
                s.ty(&r.item_type),
                pad(&r.item_type, tw),
            );
            out.push_str(line.trim_end());
            out.push('\n');
        }
        if let Some(n) = self.count {
            out.push_str(&s.dim(&format!("{} of {n} item{}\n", self.items.len(), plural(n))));
        }
        out
    }
}

impl Text for tyr_core::api::pins::PinsResult {
    /// One row per pin, numbered as `tyr pin --at` counts: name, type, title, place; a
    /// pin no longer in the project says so with the command that unpins it. Then the
    /// count, whose list it is when another project's, and the note when there is one.
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if let Some(n) = &self.note {
            out.push_str(&format!("{}\n", s.warn(n)));
        }
        if self.pins.is_empty() {
            out.push_str("no pinned items: `tyr pin ITEM` pins one\n");
            return out;
        }
        let width = |t: &str| t.chars().count();
        let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(width(t)));
        let names: Vec<String> = self.pins.iter().map(|p| p.name()).collect();
        let nw = names.iter().map(|n| width(n)).max().unwrap_or(0);
        let tw = (self.pins.iter())
            .map(|p| width(&p.item.item_type))
            .max()
            .unwrap_or(0);
        let iw = self.pins.len().to_string().len();
        let title_w = terminal_width().map(|w| w.saturating_sub(iw + nw + tw + 8).max(20));
        for (k, (p, name)) in self.pins.iter().zip(&names).enumerate() {
            let n = format!("{:>iw$}", k + 1);
            let lead = format!("{}  {}{}  ", s.dim(&n), s.key(name), pad(name, nw));
            let line = if p.gone || p.unavailable {
                // Another pin of the same name (the item pinned again under a new id):
                // the hint names this one by its id.
                let twin = names.iter().filter(|n| *n == name).count() > 1;
                let by = match twin && !p.doc {
                    true => &p.item.short_id,
                    false => name,
                };
                let why = match p.gone {
                    true => format!("no longer in the project: `tyr unpin {by}`"),
                    false => "its project is not available (see `tyr projects`)".to_string(),
                };
                format!("{lead}{}  {}  {}", pad("", tw), p.item.title, s.warn(&why))
            } else {
                let full = match p.item.obsolete {
                    true => format!("(obsolete) {}", p.item.title),
                    false => p.item.title.clone(),
                };
                let title = match title_w {
                    Some(w) => truncate(&full, w),
                    None => full,
                };
                let place = match p.doc {
                    true => String::new(),
                    false => format!("  {}", s.dim(&format!("{}:{}", p.item.file, p.item.line))),
                };
                let ty = &p.item.item_type;
                format!("{lead}{}{}  {title}{place}", s.ty(ty), pad(ty, tw))
            };
            out.push_str(line.trim_end());
            out.push('\n');
        }
        let n = self.pins.len();
        // Seen from an external project: whose list it is.
        let whose = match &self.opened {
            Some(o) => format!("{o}'s list, "),
            None => String::new(),
        };
        out.push_str(&s.dim(&format!("{n} pinned (yours, {whose}not in the project)\n")));
        out
    }
}

/// `tyr pin` and `tyr unpin`: what changed, then the list as it is now.
pub fn pin_text(r: &tyr_core::api::pins::PinResult, s: &Styles, unpinning: bool) -> String {
    let mut out = String::new();
    if !r.pinned.is_empty() {
        out.push_str(&format!("pinned: {}\n", r.pinned.join(", ")));
    }
    if !r.unpinned.is_empty() {
        out.push_str(&format!("unpinned: {}\n", r.unpinned.join(", ")));
    }
    if !r.unchanged.is_empty() {
        let what = match unpinning {
            true => "not pinned",
            false => "already pinned",
        };
        out.push_str(&format!("{what}: {}\n", r.unchanged.join(", ")));
    }
    out.push_str(&r.list.text(s));
    out
}

/// How `tyr show` shows an item's text, in the TUI's words: as written, or rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextMode {
    /// Exactly as written.
    Plain,
    /// Rendered as the TUI's Markdown view does, wrapped to this many columns.
    Rendered { width: usize },
}

impl Text for ShowResult {
    fn text(&self, s: &Styles) -> String {
        self.text_as(s, TextMode::Plain)
    }
}

/// A clickable link (OSC 8) around `text`, when styles are on; the terminal opens `url` on
/// a click (often with Ctrl or Cmd held). Terminals that do not know it show the text.
/// An address holding a control character is left out, the text shown alone: an escape
/// in it would end the sequence early and reach the terminal as a command of its own.
pub fn hyperlink(s: &Styles, url: &str, text: &str) -> String {
    if s.color && !url.chars().any(char::is_control) {
        format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
    } else {
        text.to_string()
    }
}

/// Plain text with the autolinks found in it clickable and in the link style.
fn linked_text(text: &str, found: &[tyr_core::autolink::Found], s: &Styles) -> String {
    let mut out = String::new();
    let mut last = 0;
    for f in found {
        if f.range.start < last {
            continue;
        }
        out.push_str(&text[last..f.range.start]);
        out.push_str(&hyperlink(s, &f.url, &s.paint(link_style(), &f.text)));
        last = f.range.end;
    }
    out.push_str(&text[last..]);
    out
}

/// The item's text rendered as the TUI shows it, as lines with terminal styles and
/// clickable links.
#[cfg(feature = "tui")]
pub fn rendered_markdown(text: &str, width: usize, s: &Styles) -> Vec<String> {
    use crate::tui::markdown::{is_link, render_links};
    let (lines, links) = render_links(text, width);
    // Link spans come in the order of `links`; a link wrapped over lines has several.
    let mut at = 0;
    let mut seen = String::new();
    let squash = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    lines
        .iter()
        .map(|line| {
            let mut out = String::new();
            for span in &line.spans {
                let styled = s.paint(ansi_style(span.style), &span.content);
                if is_link(span.style)
                    && let Some((label, url)) = links.get(at)
                {
                    // A reference's `tyr:` address means nothing to a terminal.
                    if url.starts_with("tyr:") {
                        out.push_str(&styled);
                    } else {
                        out.push_str(&hyperlink(s, url, &styled));
                    }
                    seen.push_str(&squash(&span.content));
                    if seen.len() >= squash(label).len() {
                        at += 1;
                        seen.clear();
                    }
                } else {
                    out.push_str(&styled);
                }
            }
            out
        })
        .collect()
}

/// A ratatui style as a terminal style.
#[cfg(feature = "tui")]
fn ansi_style(st: ratatui::style::Style) -> Style {
    use anstyle::{Ansi256Color, Color as A, RgbColor};
    use ratatui::style::{Color as C, Modifier as M};
    let color = |c: C| -> Option<A> {
        Some(match c {
            C::Reset => return None,
            C::Black => AnsiColor::Black.into(),
            C::Red => AnsiColor::Red.into(),
            C::Green => AnsiColor::Green.into(),
            C::Yellow => AnsiColor::Yellow.into(),
            C::Blue => AnsiColor::Blue.into(),
            C::Magenta => AnsiColor::Magenta.into(),
            C::Cyan => AnsiColor::Cyan.into(),
            C::Gray => AnsiColor::White.into(),
            C::DarkGray => AnsiColor::BrightBlack.into(),
            C::LightRed => AnsiColor::BrightRed.into(),
            C::LightGreen => AnsiColor::BrightGreen.into(),
            C::LightYellow => AnsiColor::BrightYellow.into(),
            C::LightBlue => AnsiColor::BrightBlue.into(),
            C::LightMagenta => AnsiColor::BrightMagenta.into(),
            C::LightCyan => AnsiColor::BrightCyan.into(),
            C::White => AnsiColor::BrightWhite.into(),
            C::Indexed(n) => Ansi256Color(n).into(),
            C::Rgb(r, g, b) => RgbColor(r, g, b).into(),
        })
    };
    let mut out = Style::new();
    if let Some(c) = st.fg.and_then(color) {
        out = out.fg_color(Some(c));
    }
    if let Some(c) = st.bg.and_then(color) {
        out = out.bg_color(Some(c));
    }
    let m = st.add_modifier;
    if m.contains(M::BOLD) {
        out = out.bold();
    }
    if m.contains(M::DIM) {
        out = out.dimmed();
    }
    if m.contains(M::ITALIC) {
        out = out.italic();
    }
    if m.contains(M::UNDERLINED) {
        out = out.underline();
    }
    if m.contains(M::CROSSED_OUT) {
        out = out.strikethrough();
    }
    if m.contains(M::REVERSED) {
        out = out.invert();
    }
    out
}

/// `tyr show`'s output with the item's text plain or rendered (see [`TextMode`]).
pub trait ShowText {
    fn text_as(&self, s: &Styles, mode: TextMode) -> String;
}

impl ShowText for ShowResult {
    fn text_as(&self, s: &Styles, mode: TextMode) -> String {
        let rendered = matches!(mode, TextMode::Rendered { .. });
        let m = &self.summary;
        let mut out = String::new();
        if let Some(k) = &m.key {
            out.push_str(&format!("{}  ", s.key(k)));
        }
        out.push_str(&format!(
            "{}  {}{}\n",
            s.id(&m.id),
            s.ty(&m.item_type),
            if m.obsolete {
                format!("  {}", s.warn("(obsolete)"))
            } else {
                String::new()
            }
        ));
        out.push_str(&format!("{}\n", s.dim(&format!("{}:{}", m.file, m.line))));
        // The document's own fields, when it has any: they hold for the item too.
        if let Some(d) = self.doc.as_ref().filter(|d| !d.fields.is_empty()) {
            let fields: Vec<String> = (d.fields.iter())
                .map(|(k, v)| format!("{k}={}", value_text(v)))
                .collect();
            out.push_str(&format!(
                "{}\n",
                s.dim(&format!("document: {}  {}", d.title, fields.join("  ")))
            ));
        }
        if let Some(p) = &m.project {
            out.push_str(&format!(
                "{}\n",
                s.dim(&format!("in project {p} (read-only here)"))
            ));
        }
        if !self.fields.is_empty() {
            // A derived value reads `name =`: computed, not written (ADR 0026).
            let label = |k: &str| {
                if self.derived.iter().any(|d| d == k) {
                    format!("{k} =")
                } else {
                    format!("{k}:")
                }
            };
            let w = (self.fields.keys())
                .map(|k| label(k).len())
                .max()
                .unwrap_or(0);
            for (k, v) in &self.fields {
                let l = label(k);
                // Rendered, a Markdown value is drawn as the text is, autolinks clickable
                // (ADR 0031).
                #[cfg(feature = "tui")]
                if let (TextMode::Rendered { width }, Some(md)) = (mode, self.display_fields.get(k))
                {
                    out.push_str(&format!("  {l}\n"));
                    for line in rendered_markdown(md, width.saturating_sub(6).max(20), s) {
                        out.push_str(format!("      {line}").trim_end());
                        out.push('\n');
                    }
                    continue;
                }
                // Rendered, a link shows its title, clickable, as in the TUI; a plain text
                // value its autolinks.
                let value = match (tyr_core::model::WebLink::from_json(v), v.as_str()) {
                    (Some(l), _) if rendered => {
                        hyperlink(s, &l.url, &s.paint(link_style(), &l.title))
                    }
                    (_, Some(text)) if rendered && self.field_links.contains_key(k) => {
                        linked_text(text, &self.field_links[k], s)
                    }
                    _ => value_text(v),
                };
                if value.contains('\n') {
                    // A value of several lines: a block under its name (ADR 0027).
                    out.push_str(&format!("  {l}\n"));
                    for line in value.lines() {
                        out.push_str(&format!("      {line}\n").replace("      \n", "\n"));
                    }
                    continue;
                }
                out.push_str(&format!("  {l}{} {value}\n", " ".repeat(w - l.len())));
            }
        }
        // As the TUI's text pane says in its title.
        if rendered {
            out.push_str(&format!(
                "{}\n",
                s.dim("rendered markdown (--plain shows the text as written)")
            ));
        }
        out.push('\n');
        match mode {
            TextMode::Plain => {
                for l in self.data.lines() {
                    out.push_str(&format!("    {l}\n"));
                }
            }
            TextMode::Rendered { width } => {
                #[cfg(feature = "tui")]
                for l in rendered_markdown(&self.display, width.saturating_sub(4).max(20), s) {
                    out.push_str(format!("    {l}").trim_end());
                    out.push('\n');
                }
                // No renderer: the text as written.
                #[cfg(not(feature = "tui"))]
                {
                    let _ = width;
                    for l in self.data.lines() {
                        out.push_str(&format!("    {l}\n"));
                    }
                }
            }
        }
        // By direction, as `trace` and the TUI: the arrow says which item the link is
        // written in. Unlike `trace`, each linked item's location is shown, since this is
        // the item's full record and the location is what one opens next.
        let section = |out: &mut String, title: &str, links: &[LinkView]| {
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("{title} ({})", links.len()))
            ));
            if links.is_empty() {
                out.push_str(&format!("  {}\n", s.dim("(none)")));
            }
            for l in links {
                let arrow = arrow(l.outgoing);
                match &l.item {
                    Some(it) => out.push_str(&format!(
                        "  {} {arrow} {}{}  {}\n",
                        s.link(&l.link_type),
                        it.one_line(s),
                        review_suffix(s, l.review.as_deref()),
                        s.dim(&format!("{}:{}", it.file, it.line))
                    )),
                    None => out.push_str(&format!(
                        "  {} {arrow} {}\n",
                        s.link(&l.link_type),
                        broken(&l.target, l.project.as_deref(), s)
                    )),
                }
            }
        };
        section(&mut out, "Upstream", &self.upstream);
        section(&mut out, "Downstream", &self.downstream);
        // References only when there are any: they are not links, and most items have none.
        let refs = |out: &mut String, title: &str, list: &[RefView], outgoing: bool| {
            if list.is_empty() {
                return;
            }
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("{title} ({})", list.len()))
            ));
            for r in list {
                let state = match r.state.as_deref() {
                    Some("stale") => format!(" {}", s.warn("(stale)")),
                    // A reference to no item says so as a broken link does.
                    Some(_) if outgoing && r.item.is_none() => String::new(),
                    Some(other) => format!(" {}", s.err(&format!("({other})"))),
                    None => String::new(),
                };
                let what = match &r.item {
                    Some(it) if outgoing => format!(
                        "{}  {}",
                        it.one_line(s),
                        s.dim(&format!("{}:{}", it.file, it.line))
                    ),
                    Some(it) => format!(
                        "{}  {}",
                        it.one_line(s),
                        s.dim(&format!("{}:{}", r.file, r.line))
                    ),
                    None if outgoing => broken(&r.target, r.project.as_deref(), s),
                    None => format!("{}:{}", r.file, r.line),
                };
                out.push_str(&format!(
                    "  {} {} {what}{state}\n",
                    s.link("ref"),
                    arrow(outgoing)
                ));
            }
        };
        refs(&mut out, "References", &self.refs, true);
        refs(&mut out, "Referenced by", &self.referenced_by, false);
        if !self.listed_by.is_empty() {
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("Listed by ({})", self.listed_by.len()))
            ));
            for q in &self.listed_by {
                let at = s.dim(&format!("{}:{}", q.file, q.line));
                let what = match &q.item {
                    Some(it) => format!("{}  {at}", it.one_line(s)),
                    None => at,
                };
                out.push_str(&format!(
                    "  {} {} {what}  {}\n",
                    s.link("query"),
                    arrow(false),
                    s.dim(&format!("q='{}'", q.q))
                ));
            }
        }
        out
    }
}

impl Text for TraceResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        out.push_str(&format!(
            "{}  {}\n",
            self.item.one_line(s),
            s.dim(&format!("{}:{}", self.item.file, self.item.line))
        ));
        let section = |out: &mut String, name: &str, nodes: &Option<Vec<TraceNode>>| {
            if let Some(nodes) = nodes {
                out.push_str(&format!("{}\n", s.bold(name)));
                if nodes.is_empty() {
                    out.push_str(&format!("  {}\n", s.dim("(none)")));
                }
                tree(out, nodes, "", s);
            }
        };
        section(&mut out, "Upstream", &self.upstream);
        section(&mut out, "Downstream", &self.downstream);
        out
    }
}

impl Text for ImpactResult {
    fn text(&self, s: &Styles) -> String {
        let head = if self.head == "working tree" {
            "the working tree".to_string()
        } else {
            self.head.clone()
        };
        // The default base in the words of the help, not git's.
        let base = if self.base == "HEAD" {
            "the last commit".to_string()
        } else {
            self.base.clone()
        };
        let mut out = String::new();
        if !self.scope.is_empty() {
            out.push_str(&format!("{} {}\n", s.bold("Scope:"), self.scope.join(", ")));
        }
        if self.changed.is_empty() {
            out.push_str(&format!("No item changed from {base} to {head}.\n"));
            for n in &self.notes {
                out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
            }
            return out;
        }
        out.push_str(&format!(
            "{}\n",
            s.bold(&format!("Changed from {base} to {head}"))
        ));
        for c in &self.changed {
            out.push_str(&changed_line(c, s));
        }
        out.push_str(&format!("{}\n", s.bold("Affected downstream (links away)")));
        if self.affected.is_empty() {
            out.push_str(&format!("  {}\n", s.dim("(none)")));
        }
        for a in &self.affected {
            out.push_str(&format!(
                "  {}  {}  {}\n",
                a.distance,
                a.item.one_line(s),
                s.dim(&format!("{} {}", s.link(&a.link), a.via))
            ));
        }
        for n in &self.notes {
            out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
        }
        out
    }
}

/// `  added     ITEM  file:line`, for `impact` and the project log (`reviewed` for an item
/// whose links' review fingerprints alone changed).
fn changed_line(c: &ChangedItem, s: &Styles) -> String {
    let what = match c.change {
        Change::Added => s.ok("added   "),
        Change::Modified => s.warn("modified"),
        Change::Removed => s.err("removed "),
        Change::Reviewed => s.dim("reviewed"),
    };
    // A review never affects anything: its word says so already.
    let quiet = if c.affects || c.change == Change::Reviewed {
        String::new()
    } else {
        format!("  {}", s.dim("(affects nothing downstream)"))
    };
    format!(
        "  {what}  {}  {}{quiet}\n",
        c.item.one_line(s),
        s.dim(&format!("{}:{}", c.item.file, c.item.line))
    )
}

/// What a change did to the model, a line each: `  model     links[satisfies].review: …`.
pub fn model_lines(lines: &[String], s: &Styles) -> String {
    lines
        .iter()
        .map(|l| format!("  {}  {l}\n", s.warn("model   ")))
        .collect()
}

/// `abcdef12  2026-12-03  summary  author`.
fn commit_line(c: &Commit, s: &Styles) -> String {
    format!(
        "{}  {}  {}  {}\n",
        s.id(&c.id[..c.id.len().min(8)]),
        s.dim(&c.date[..c.date.len().min(10)]),
        c.summary,
        s.dim(&c.author)
    )
}

impl Text for LogResult {
    fn text(&self, s: &Styles) -> String {
        let start = LogStart {
            vcs: self.vcs.clone(),
            item: self.item.clone(),
            uncommitted: self.uncommitted,
            scope: self.scope.clone(),
            working_tree: self.working_tree.clone(),
            working_tree_diffs: self.working_tree_diffs.clone(),
            working_tree_model: self.working_tree_model.clone(),
            notes: self.notes.clone(),
        };
        let for_item = self.item.is_some();
        let nothing = self.commits.is_empty()
            && self.working_tree.is_empty()
            && self.working_tree_diffs.is_empty()
            && self.working_tree_model.is_empty()
            && self.uncommitted != Some(true);
        // With diffs: the layout of `tyr log -p`, unified.
        let diffs =
            !self.working_tree_diffs.is_empty() || self.commits.iter().any(|c| !c.diffs.is_empty());
        let text = crate::difftext::DiffText {
            layout: crate::difftext::Layout::Unified,
            width: 120,
            marks: false,
            styles: s,
        };
        let mut out = if diffs {
            text.log_start(&start, None)
        } else {
            log_start_text(&start, s)
        };
        for c in &self.commits {
            out.push_str(&if diffs {
                text.log_commit(c, None)
            } else {
                commit_log_text(c, for_item, s)
            });
        }
        let end = LogEnd {
            looked_at: self.looked_at,
            read_to: self.read_to.clone(),
            next: self.next.clone(),
        };
        if nothing {
            out.push_str(&log_empty_text(for_item, &end, s));
        }
        out.push_str(&log_end_text(&end, s));
        out
    }
}

/// What a log prints when it has no commit and nothing uncommitted; `partly` when it
/// did not read all of the history.
pub fn log_empty_text(for_item: bool, end: &LogEnd, s: &Styles) -> String {
    let partly = end.next.is_some();
    // A depth of 0 read no history: the last line says so.
    if partly && end.looked_at == 0 {
        return String::new();
    }
    match (for_item, partly) {
        (true, false) => format!("  {}\n", s.dim("(no commits)")),
        (true, true) => format!("  {}\n", s.dim("(no commits in the history read)")),
        (false, false) => "No commit changed an item.\n".to_string(),
        (false, true) => "No commit changed an item in the history read.\n".to_string(),
    }
}

/// The end of a log that stopped before the beginning of the history: how far it read
/// and how to go on.
pub fn log_end_text(end: &LogEnd, s: &Styles) -> String {
    let Some(next) = &end.next else {
        return String::new();
    };
    let back = end
        .read_to
        .as_deref()
        .map(|d| format!(" back to {}", &d[..d.len().min(10)]))
        .unwrap_or_default();
    let n = end.looked_at;
    if n == 0 {
        return format!(
            "{}\n",
            s.dim(&s.cmd(&format!(
                "No commit looked at (a depth of 0). The history: the same command with `--next {next}` instead of `--depth 0`."
            )))
        );
    }
    format!(
        "{}\n",
        s.dim(&s.cmd(&format!(
            "History read{back} ({n} commit{} looked at). Older: the same command with `--next {next}`, or all of it with `--depth all`.",
            if n == 1 { "" } else { "s" }
        )))
    )
}

/// The start of a log: the item with whether it has uncommitted changes, or the scope
/// and the items with uncommitted changes.
pub fn log_start_text(start: &LogStart, s: &Styles) -> String {
    let mut out = String::new();
    if let Some(item) = &start.item {
        out.push_str(&format!(
            "{}  {}\n",
            item.one_line(s),
            s.dim(&format!("{}:{}", item.file, item.line))
        ));
        if start.uncommitted == Some(true) {
            out.push_str(&format!("  {}\n", s.warn("uncommitted changes")));
        }
        return out;
    }
    if !start.scope.is_empty() {
        out.push_str(&format!(
            "{} {}\n",
            s.bold("Scope:"),
            start.scope.join(", ")
        ));
    }
    for n in &start.notes {
        out.push_str(&format!("{}\n", s.warn(&s.cmd(n))));
    }
    if !start.working_tree.is_empty() || !start.working_tree_model.is_empty() {
        out.push_str(&format!("{}\n", s.warn("uncommitted changes")));
        out.push_str(&model_lines(&start.working_tree_model, s));
        for c in &start.working_tree {
            out.push_str(&changed_line(c, s));
        }
    }
    out
}

/// One commit of a log: indented under its item, or with the items it changed.
pub fn commit_log_text(c: &CommitLog, for_item: bool, s: &Styles) -> String {
    if for_item {
        return format!("  {}", commit_line(&c.commit, s));
    }
    let mut out = commit_line(&c.commit, s);
    out.push_str(&model_lines(&c.model, s));
    for ch in &c.changed {
        out.push_str(&changed_line(ch, s));
    }
    out
}

/// → for a link written in the item at hand, ← for one written in the other item.
fn arrow(outgoing: bool) -> &'static str {
    if outgoing { "→" } else { "←" }
}

/// A link that leads nowhere, the same in `show` and `trace`: its target as written and
/// why it is not found.
fn broken(target: &str, project: Option<&str>, s: &Styles) -> String {
    format!(
        "{} {}",
        s.id(target),
        match project {
            Some(p) => s.warn(&format!("(not found in project {p})")),
            None => s.err("(missing)"),
        }
    )
}

fn tree(out: &mut String, nodes: &[TraceNode], indent: &str, s: &Styles) {
    for (n, node) in nodes.iter().enumerate() {
        let last = n + 1 == nodes.len();
        let arrow = arrow(node.outgoing);
        out.push_str(&format!(
            "{indent}{} {} {arrow} {}{}\n",
            if last { "└─" } else { "├─" },
            s.link(&node.link),
            match &node.item {
                Some(it) => it.one_line(s),
                None => broken(
                    node.target.as_deref().unwrap_or(""),
                    node.project.as_deref(),
                    s
                ),
            },
            if node.cycle {
                format!(" {}", s.warn("(cycle)"))
            } else {
                String::new()
            } + &review_suffix(s, node.review.as_deref())
        ));
        let child_indent = format!("{indent}{}", if last { "   " } else { "│  " });
        tree(out, &node.children, &child_indent, s);
    }
}

/// Text styling. With `color: false` every helper returns plain text.
#[derive(Clone, Copy)]
pub struct Styles {
    pub color: bool,
    /// Over MCP: a command in tyr's own messages is named as its tool ([`for_tools`]).
    pub tools: bool,
}

/// The prefix of the MCP tools' names.
pub const TOOL_PREFIX: &str = "tyr_";

/// Messages are written for the command line; over MCP, a command in backticks
/// (`` `tyr review SW-1 --to SYS-2` ``) is named as its tool (`` `tyr_review (SW-1, to: SYS-2)` ``).
pub fn for_tools(msg: &str) -> String {
    if !msg.contains("`tyr ") {
        return msg.to_string();
    }
    let mut out = String::new();
    let mut rest = msg;
    while let Some(at) = rest.find("`tyr ") {
        let (before, span) = rest.split_at(at + 1);
        out.push_str(before);
        let Some(end) = span.find('`') else {
            rest = span;
            break;
        };
        let cmd = &span[..end];
        out.push_str(&as_tool(&cmd[4..]).unwrap_or_else(|| cmd.to_string()));
        rest = &span[end..];
    }
    out.push_str(rest);
    out
}

/// `review SW-1 --to SYS-2` as `tyr_review (SW-1, to: SYS-2)`, if it is an operation.
fn as_tool(cmd: &str) -> Option<String> {
    // `-C DIR COMMAND` runs in another directory: over MCP, the tool of a server started
    // there (`tyr_check` on `tyr -C sw/reqs mcp`).
    if let Some(rest) = cmd.strip_prefix("-C ") {
        let rest = rest.trim_start();
        let end = match rest.strip_prefix('"') {
            Some(q) => q.find('"')? + 2,
            None => rest.find(char::is_whitespace).unwrap_or(rest.len()),
        };
        let (dir, rest) = rest.split_at(end);
        let server = format!("tyr -C {dir} mcp");
        return Some(match rest.trim() {
            "" => server,
            rest => format!("{}` on `{server}", as_tool(rest)?),
        });
    }
    let mut words: Vec<&str> = cmd.split_whitespace().collect();
    // The global `--project ID` before the command is the tool's `project` argument.
    let project = match words.as_slice() {
        ["--project", id, ..] => {
            let id = id.to_string();
            words.drain(..2);
            Some(id)
        }
        _ => None,
    };
    let first = *words.first()?;
    let name = match first {
        "check" if words.contains(&"--fix") => "assign_ids",
        "doc"
            if words
                .iter()
                .any(|w| ["--replace", "--add", "--from"].contains(w)) =>
        {
            "edit_doc"
        }
        "model"
            if words
                .iter()
                .any(|w| ["--replace", "--content", "--check", "--from"].contains(w)) =>
        {
            "edit_model"
        }
        n => n,
    };
    if name == "assign_ids" {
        words.retain(|w| *w != "--fix");
    }
    // `point` is a tool of its own, not an operation of the core.
    if name != "point" {
        tyr_core::api::ops::find(name).ok()?;
    }
    let mut args: Vec<String> = Vec::new();
    let mut rest = words[1..].iter().peekable();
    while let Some(w) = rest.next() {
        match w.strip_prefix("--") {
            Some(flag) => {
                let flag = flag.replace('-', "_");
                match rest.next_if(|v| !v.starts_with("--")) {
                    Some(v) => args.push(format!("{flag}: {v}")),
                    None => args.push(format!("{flag}: true")),
                }
            }
            None => args.push(w.to_string()),
        }
    }
    if let Some(id) = project {
        args.push(format!("project: {id}"));
    }
    Some(if args.is_empty() {
        format!("{TOOL_PREFIX}{name}")
    } else {
        format!("{TOOL_PREFIX}{name} ({})", args.join(", "))
    })
}

impl Styles {
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub const PLAIN: Styles = Styles {
        color: false,
        tools: false,
    };
    /// Plain, and with commands in tyr's messages named as MCP tools.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub const TOOLS: Styles = Styles {
        color: false,
        tools: true,
    };

    /// A message of tyr's own: over MCP its commands named as tools.
    pub fn cmd(&self, msg: &str) -> String {
        if self.tools {
            for_tools(msg)
        } else {
            msg.to_string()
        }
    }

    pub fn paint(&self, style: Style, t: &str) -> String {
        if self.color {
            format!("{style}{t}{style:#}")
        } else {
            t.to_string()
        }
    }
    pub fn id(&self, t: &str) -> String {
        self.paint(AnsiColor::Yellow.on_default(), t)
    }
    pub fn key(&self, t: &str) -> String {
        self.paint(AnsiColor::Cyan.on_default().bold(), t)
    }
    pub fn ty(&self, t: &str) -> String {
        self.paint(AnsiColor::Magenta.on_default(), t)
    }
    pub fn dim(&self, t: &str) -> String {
        self.paint(Style::new().dimmed(), t)
    }
    pub fn bold(&self, t: &str) -> String {
        self.paint(Style::new().bold(), t)
    }
    pub fn err(&self, t: &str) -> String {
        self.paint(AnsiColor::Red.on_default().bold(), t)
    }
    pub fn warn(&self, t: &str) -> String {
        self.paint(AnsiColor::Yellow.on_default().bold(), t)
    }
    pub fn ok(&self, t: &str) -> String {
        self.paint(AnsiColor::Green.on_default().bold(), t)
    }
    pub fn link(&self, t: &str) -> String {
        self.paint(AnsiColor::Blue.on_default(), t)
    }
}

/// How a link looks: underlined in the link colour, as in the TUI.
pub fn link_style() -> Style {
    AnsiColor::Blue.on_default().underline()
}

/// Width available for output, if stdout is a terminal.
pub fn terminal_width() -> Option<usize> {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        return None;
    }
    #[cfg(feature = "tui")]
    if let Ok((w, _)) = ratatui::crossterm::terminal::size() {
        return Some(w as usize);
    }
    std::env::var("COLUMNS").ok()?.parse().ok()
}

/// Truncate to `max` characters, ending in `…` when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

impl OneLine for ItemSummary {
    /// `REQ-1 1a2b3c4d sw_req  Title`
    fn one_line(&self, s: &Styles) -> String {
        let key = self
            .key
            .as_deref()
            .map(|k| format!("{} ", s.key(k)))
            .unwrap_or_default();
        format!(
            "{key}{} {}  {}{}{}",
            s.id(&self.short_id),
            s.ty(&self.item_type),
            self.title,
            if self.obsolete {
                format!(" {}", s.dim("(obsolete)"))
            } else {
                String::new()
            },
            // An item of another project.
            match &self.project {
                Some(p) => format!("  {}", s.dim(&format!("[{p}]"))),
                None => String::new(),
            }
        )
    }
}

/// Milliseconds with a precision that suits their size.
fn ms(v: f64) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// A byte count in B, kB or MB.
fn bytes(n: u64) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{:.1} kB", n as f64 / 1e3),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

// The renderer comes with the TUI.
#[cfg(all(test, feature = "tui"))]
mod tests {
    use super::*;

    /// <tyr-item id="8a6c97ca-532b-47ef-8369-c55c34ca2b3d" type="unittest">
    /// Rendered text: emphasis becomes terminal styles and a link a clickable OSC 8
    /// hyperlink around its underlined label, also when wrapped over two lines; without
    /// styles the same text and layout remain, with no escape codes.
    /// <tyr-link type="verifies" target="851253dd-d6a6-413a-9a1a-32f72f81719b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rendered_text_and_links() {
        let md = "### Title\n\nSee **bold** and [the long link label](https://a.org/x) or <https://b.org>.";
        let on = Styles {
            color: true,
            tools: false,
        };
        let lines = rendered_markdown(md, 30, &on).join("\n");
        assert!(lines.contains("\x1b[1m"), "{lines:?}");
        assert!(lines.contains("\x1b]8;;https://a.org/x\x1b\\"), "{lines:?}");
        assert!(lines.contains("\x1b]8;;https://b.org\x1b\\"), "{lines:?}");
        // The label wraps over two lines: both parts link to the same address.
        assert_eq!(
            lines.matches("\x1b]8;;https://a.org/x").count(),
            2,
            "{lines:?}"
        );
        let off = rendered_markdown(md, 30, &Styles::PLAIN).join("\n");
        assert!(!off.contains('\x1b'), "{off:?}");
        assert!(
            off.starts_with("Title\n\nSee bold and the long link"),
            "{off:?}"
        );
        assert!(!off.contains("**") && !off.contains("]("), "{off:?}");
        assert_eq!(hyperlink(&Styles::PLAIN, "https://x", "x"), "x");
    }

    /// <tyr-item id="0f040550-4073-4044-a629-21209300d1f5" type="unittest">
    /// A link whose address holds a control character (an escape, a bell, a line break) is
    /// shown as its text alone: nothing of the address reaches the terminal.
    /// <tyr-link type="verifies" target="43eab1f9-4683-46d5-a854-d8a373f59ed0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hyperlinks_hold_no_control_characters() {
        let on = Styles {
            color: true,
            tools: false,
        };
        assert_eq!(
            hyperlink(&on, "https://example.com/a", "a"),
            "\x1b]8;;https://example.com/a\x1b\\a\x1b]8;;\x1b\\"
        );
        for url in [
            "https://example.com/\x1b]2;title\x07",
            "https://example.com/\x07",
            "https://example.com/\n",
            "https://example.com/\u{9b}",
        ] {
            assert_eq!(hyperlink(&on, url, "text"), "text", "{url:?}");
        }
    }
}

/// A value by name, as an item's layout places it before or after its text.
#[derive(Debug, Clone, serde::Serialize)]
pub struct NamedValue {
    pub name: String,
    pub value: serde_json::Value,
}

impl From<(String, serde_json::Value)> for NamedValue {
    fn from((name, value): (String, serde_json::Value)) -> Self {
        NamedValue { name, value }
    }
}

/// An item as `tyr show --use-layout` shows it: the values its file's layout places, and its
/// text (see `tyr_core::api::document::lay_item`).
#[derive(Debug, Clone, serde::Serialize)]
pub struct LayoutItem {
    #[serde(flatten)]
    pub summary: ItemSummary,
    /// The layout and where it comes from: `sw-spec (paths)`.
    pub layout: String,
    /// The left margin of the first line (the short id when the layout puts nothing there
    /// and places the id nowhere).
    pub left: Vec<serde_json::Value>,
    /// The right edge of the first line.
    pub right: Vec<serde_json::Value>,
    pub before: Vec<NamedValue>,
    pub after: Vec<NamedValue>,
    pub text: String,
    /// The text with each reference shown as the item it names now, for rendering (which
    /// needs the TUI's Markdown renderer).
    #[serde(skip)]
    #[cfg_attr(not(feature = "tui"), allow(dead_code))]
    pub display: String,
    /// For an item a `<tyr-list>` shows: the file the list is written in.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listed_in: Option<String>,
}

/// The widest left margin, as in the TUI's document view.
const MAX_MARGIN: usize = 18;

/// Items as the TUI's document view shows them, without the text around them: under a line
/// naming each file and its layout, each item with its bar, its values where its layout
/// puts them (the right edge at column `width`), and its text plain or rendered.
pub fn layout_text(items: &[LayoutItem], s: &Styles, mode: TextMode, width: usize) -> String {
    let rendered = matches!(mode, TextMode::Rendered { .. });
    let value = |v: &serde_json::Value| -> (String, usize) {
        match tyr_core::model::WebLink::from_json(v) {
            Some(l) if rendered => {
                let n = l.title.chars().count();
                (hyperlink(s, &l.url, &s.paint(link_style(), &l.title)), n)
            }
            _ => {
                let t = value_text(v);
                let n = t.chars().count();
                (t, n)
            }
        }
    };
    // Plain text: what it shows, and its width.
    let join = |vs: &[(String, usize)]| -> (String, usize) {
        let text = vs
            .iter()
            .map(|(t, _)| t.as_str())
            .collect::<Vec<_>>()
            .join(" · ");
        let n = vs.iter().map(|(_, n)| n).sum::<usize>() + 3 * vs.len().saturating_sub(1);
        (text, n)
    };
    let named = |vs: &[NamedValue]| -> String {
        vs.iter()
            .map(|nv| format!("{} {}", nv.name, value(&nv.value).0))
            .collect::<Vec<_>>()
            .join(" · ")
    };
    let mut out = String::new();
    let mut k = 0;
    while k < items.len() {
        // An item a list shows belongs to the list's document.
        let group_of = |it: &LayoutItem| match &it.listed_in {
            Some(f) => (None, f.clone()),
            None => (it.summary.project.clone(), it.summary.file.clone()),
        };
        let end = items[k..]
            .iter()
            .position(|it| group_of(it) != group_of(&items[k]))
            .map_or(items.len(), |n| k + n);
        let group = &items[k..end];
        if k > 0 {
            out.push('\n');
        }
        let head = &group[0];
        let (_, head_file) = group_of(head);
        out.push_str(&s.bold(&head_file));
        out.push_str(&format!("  {}", s.dim(&head.layout)));
        if let (Some(p), None) = (&head.summary.project, &head.listed_in) {
            out.push_str(&format!("  {}", s.dim(&format!("in project {p}"))));
        }
        out.push_str("\n\n");
        let lefts: Vec<String> = group
            .iter()
            .map(|it| {
                let l = it
                    .left
                    .iter()
                    .map(value_text)
                    .collect::<Vec<_>>()
                    .join(" · ");
                l.chars().take(MAX_MARGIN).collect()
            })
            .collect();
        let margin = lefts.iter().map(|l| l.chars().count()).max().unwrap_or(0);
        let gutter = margin + 3;
        for (n, (it, left)) in group.iter().zip(&lefts).enumerate() {
            if n > 0 {
                out.push('\n');
            }
            // An item a list shows: a dashed bar, under where it is written.
            let mark = if it.listed_in.is_some() { "╎" } else { "▌" };
            let bar = if it.summary.obsolete {
                s.dim(mark)
            } else {
                s.paint(AnsiColor::Cyan.on_default(), mark)
            };
            let pad = " ".repeat(margin + 1);
            if it.listed_in.is_some() {
                let place = match &it.summary.project {
                    Some(p) => format!("from {p}: {}:{}", it.summary.file, it.summary.line),
                    None => format!("from {}:{}", it.summary.file, it.summary.line),
                };
                out.push_str(&format!("{pad}{bar} {}\n", s.dim(&place)));
            }
            // One-line values on one line; a value of several lines as a block under its
            // name (ADR 0027).
            let placed = |vals: &[NamedValue], out: &mut String| {
                let (long, short): (Vec<&NamedValue>, Vec<&NamedValue>) = vals
                    .iter()
                    .partition(|v| v.value.as_str().is_some_and(|t| t.contains('\n')));
                if !short.is_empty() {
                    let short: Vec<NamedValue> = short.into_iter().cloned().collect();
                    out.push_str(&format!("{pad}{bar} {}\n", s.dim(&named(&short))));
                }
                for v in long {
                    out.push_str(&format!("{pad}{bar} {}\n", s.dim(&v.name)));
                    for line in v.value.as_str().unwrap_or("").lines() {
                        out.push_str(format!("{pad}{bar}   {line}").trim_end());
                        out.push('\n');
                    }
                }
            };
            placed(&it.before, &mut out);
            let mut right: Vec<(String, usize)> = it.right.iter().map(value).collect();
            if it.summary.obsolete {
                right.push(("obsolete".into(), 8));
            }
            let (right, right_w) = join(&right);
            let body_width = width.saturating_sub(gutter).max(20);
            let text_width = if right_w > 0 {
                body_width.saturating_sub(right_w + 1).max(20)
            } else {
                body_width
            };
            // Each line as shown, and its width.
            let lines: Vec<(String, usize)> = match mode {
                #[cfg(feature = "tui")]
                TextMode::Rendered { .. } => rendered_markdown(&it.display, text_width, s)
                    .into_iter()
                    .zip(rendered_markdown(&it.display, text_width, &Styles::PLAIN))
                    .map(|(l, p)| (l, p.trim_end().chars().count()))
                    .collect(),
                _ => {
                    let _ = text_width;
                    it.text
                        .lines()
                        .map(|l| (l.to_string(), l.chars().count()))
                        .collect()
                }
            };
            let lines = if lines.is_empty() {
                vec![(s.dim("(no text)"), 9)]
            } else {
                lines
            };
            for (i, (line, used)) in lines.iter().enumerate() {
                if i == 0 {
                    let label = format!("{left:<margin$}");
                    out.push_str(&format!("{} {bar} ", s.key(&label)));
                } else {
                    out.push_str(&format!("{pad}{bar} "));
                }
                let mut row = line.clone();
                if i == 0 && right_w > 0 {
                    let gap = body_width.saturating_sub(used + right_w).max(2);
                    row = format!("{}{}{}", row.trim_end(), " ".repeat(gap), s.bold(&right));
                }
                out.push_str(row.trim_end());
                out.push('\n');
            }
            placed(&it.after, &mut out);
        }
        k = end;
    }
    out
}

/// `tyr doc` for a directory: the documents it covers, with their counts.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DocList {
    /// What was listed: `./`, `requirements/` or a pattern.
    pub scope: String,
    pub documents: Vec<tyr_core::api::document::DocCount>,
    /// All their items.
    pub items: usize,
    /// With `--containing`: the other documents that refer to the items.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub referring: Vec<tyr_core::api::document::DocCount>,
    /// With `--containing`: the items, by key, for the heading of `referring`.
    #[serde(skip)]
    pub named: String,
}

/// `3 items`, `1 item (1 obsolete)`, `0 items, 2 references, 1 list`,
/// `2 items  in project ID`.
fn doc_count(d: &tyr_core::api::document::DocCount) -> String {
    let mut t = count_of(d.items, "item");
    if d.obsolete > 0 {
        t.push_str(&format!(" ({} obsolete)", d.obsolete));
    }
    if d.refs > 0 {
        t.push_str(&format!(", {}", count_of(d.refs, "reference")));
    }
    if d.lists > 0 {
        t.push_str(&format!(", {}", count_of(d.lists, "list")));
    }
    if d.tables > 0 {
        t.push_str(&format!(", {}", count_of(d.tables, "table")));
    }
    if let Some(p) = &d.project {
        t.push_str(&format!("  in project {p}"));
    }
    for (k, v) in &d.fields {
        t.push_str(&format!("  {k}={}", value_text(v)));
    }
    t
}

/// `1 item`, `2 items`.
fn count_of(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl DocList {
    /// The line after the documents, or what says there are none.
    fn summary(&self, s: &Styles) -> String {
        let mut out = format!(
            "\n{}\n",
            s.dim(&format!(
                "{} in {}",
                count_of(self.items, "item"),
                count_of(self.documents.len(), "document")
            ))
        );
        if !self.referring.is_empty() {
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("Documents that refer to {}", self.named))
            ));
            let w = self
                .referring
                .iter()
                .map(|d| d.file.chars().count())
                .max()
                .unwrap_or(0);
            for d in &self.referring {
                out.push_str(&format!(
                    "{}{}  {}\n",
                    d.file,
                    " ".repeat(w - d.file.chars().count()),
                    s.dim(&doc_count(d))
                ));
            }
        }
        out
    }

    fn empty(&self) -> Option<String> {
        self.documents
            .is_empty()
            .then(|| format!("No documents in {}\n", self.scope))
    }

    /// The documents as a tree of their directories, below a row naming the scope; the
    /// counts in one column.
    pub fn tree_text(&self, s: &Styles) -> String {
        if let Some(e) = self.empty() {
            return e;
        }
        // Below the scope's directory; a pattern shows whole paths below the root.
        let root = if self.scope.ends_with('/') && self.scope != "./" {
            self.scope.clone()
        } else {
            String::new()
        };
        #[derive(Default)]
        struct Dir<'a> {
            dirs: Vec<(String, Dir<'a>)>,
            docs: Vec<(String, &'a tyr_core::api::document::DocCount)>,
        }
        let mut top = Dir::default();
        for d in &self.documents {
            let rel = d.file.strip_prefix(&root).unwrap_or(&d.file);
            let mut parts: Vec<&str> = rel.split('/').collect();
            let name = parts.pop().unwrap_or_default().to_string();
            let mut at = &mut top;
            for p in parts {
                let k = match at.dirs.iter().position(|(n, _)| n == p) {
                    Some(k) => k,
                    None => {
                        at.dirs.push((p.to_string(), Dir::default()));
                        at.dirs.len() - 1
                    }
                };
                at = &mut at.dirs[k].1;
            }
            at.docs.push((name, d));
        }
        // The widest document row, for the column of counts.
        fn width(d: &Dir, depth: usize) -> usize {
            let docs = d.docs.iter().map(|(n, _)| 3 * depth + n.chars().count());
            let dirs = d.dirs.iter().map(|(_, sub)| width(sub, depth + 1));
            docs.chain(dirs).max().unwrap_or(0)
        }
        let col = width(&top, 1);
        fn draw(d: &Dir, indent: &str, depth: usize, col: usize, s: &Styles, out: &mut String) {
            let n = d.dirs.len() + d.docs.len();
            let mut k = 0;
            for (name, sub) in &d.dirs {
                k += 1;
                let last = k == n;
                out.push_str(&format!(
                    "{indent}{} {}\n",
                    if last { "└─" } else { "├─" },
                    s.bold(&format!("{name}/"))
                ));
                let deeper = format!("{indent}{}", if last { "   " } else { "│  " });
                draw(sub, &deeper, depth + 1, col, s, out);
            }
            for (name, doc) in &d.docs {
                k += 1;
                let pad = col.saturating_sub(3 * depth + name.chars().count());
                out.push_str(&format!(
                    "{indent}{} {name}{}  {}\n",
                    if k == n { "└─" } else { "├─" },
                    " ".repeat(pad),
                    s.dim(&doc_count(doc))
                ));
            }
        }
        let mut out = format!(
            "{}\n",
            s.bold(if root.is_empty() { &self.scope } else { &root })
        );
        draw(&top, "", 1, col, s, &mut out);
        out.push_str(&self.summary(s));
        out
    }
}

impl Text for DocList {
    /// One row per document: its path, the counts in one column, then the totals.
    fn text(&self, s: &Styles) -> String {
        if let Some(e) = self.empty() {
            return e;
        }
        let w = self
            .documents
            .iter()
            .map(|d| d.file.chars().count())
            .max()
            .unwrap_or(0);
        let mut out = String::new();
        for d in &self.documents {
            out.push_str(&format!(
                "{}{}  {}\n",
                d.file,
                " ".repeat(w - d.file.chars().count()),
                s.dim(&doc_count(d))
            ));
        }
        out.push_str(&self.summary(s));
        out
    }
}
