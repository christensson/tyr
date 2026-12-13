//! `tyr report` as Markdown, made to be posted on a code host or archived: the first line
//! is the marker `<!-- tyr-report -->` that a pipeline finds its comment by, each section
//! is folded (`<details>`) with its counts in its summary, and nothing is coloured.

use super::*;
use tyr_core::api::report::{
    Change, ChangedItem as ReportChanged, DiffMarks, Mode, Named, OpenLink, ReportResult, Rows,
    TraceRow, VersionInfo, Words,
};
use tyr_core::diagnostic::Diagnostic;
use tyr_core::diff::Op;

/// The first line of every report.
pub const MARKER: &str = "<!-- tyr-report -->";

/// Text for a table cell or a line: no line breaks, `|` escaped, no HTML.
fn cell(t: &str) -> String {
    let one: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
    one.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('|', "\\|")
}

fn code(t: &str) -> String {
    format!("`{}`", t.replace('`', "'"))
}

/// A folded section: its summary, then its body.
fn section(out: &mut String, summary: &str, body: &str) {
    out.push_str(&format!(
        "<details><summary>{summary}</summary>\n\n{body}\n</details>\n\n"
    ));
}

/// `… and N more`, when a list was cut.
fn more<T>(rows: &Rows<T>) -> String {
    match rows.more() {
        0 => String::new(),
        n => format!("\n… and {n} more: the full report has them all.\n"),
    }
}

fn names(list: &[Named]) -> String {
    list.iter()
        .map(|n| cell(&n.name))
        .collect::<Vec<_>>()
        .join(", ")
}

fn named_line(n: &Named) -> String {
    format!("**{}** {}", cell(&n.name), cell(&n.title))
}

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", plural(n))
}

fn short(id: &str) -> &str {
    &id[..id.len().min(12)]
}

fn version_line(label: &str, v: &VersionInfo) -> String {
    let mut parts = vec![cell(&v.rev)];
    if let Some(c) = &v.commit {
        parts.push(format!("commit {}", code(short(c))));
    }
    if let Some(m) = &v.model {
        parts.push(format!(
            "model {} sha256 {}",
            code(&m.file),
            code(short(&m.sha256))
        ));
    }
    for e in &v.externals {
        parts.push(format!(
            "{} at {}",
            code(&e.id),
            e.commit
                .as_deref()
                .map_or("(as it is now)".to_string(), |c| code(short(c)))
        ));
    }
    format!("| {label} | {} |\n", parts.join(", "))
}

fn diagnostics(list: &Rows<Diagnostic>) -> String {
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t = "| Severity | Code | Item | Place | Message |\n|---|---|---|---|---|\n".to_string();
    for d in &list.rows {
        t.push_str(&format!(
            "| {} | {} | {} | {}:{} | {} |\n",
            match d.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            },
            code(d.code.as_str()),
            d.item.as_deref().map(cell).unwrap_or_default(),
            cell(&d.file),
            d.line,
            cell(&d.message)
        ));
    }
    t + &more(list)
}

fn links(list: &Rows<OpenLink>) -> String {
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t = "| Item | Link | Target | State | Why |\n|---|---|---|---|---|\n".to_string();
    for l in &list.rows {
        t.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            cell(&l.item),
            cell(&l.link_type),
            cell(&l.target),
            l.state,
            l.reason
        ));
    }
    t + &more(list)
}

fn trace_rows(head: (&str, &str), rows: &Rows<TraceRow>) -> String {
    if rows.rows.is_empty() {
        return String::new();
    }
    let mut t = format!("| {} | {} |\n|---|---|\n", head.0, head.1);
    for r in &rows.rows {
        t.push_str(&format!(
            "| {} | {} |\n",
            named_line(&r.item),
            r.linked
                .iter()
                .map(|l| cell(l))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    t + &more(rows)
}

fn change_word(c: Change) -> &'static str {
    match c {
        Change::Added => "added",
        Change::Modified => "modified",
        Change::Retired => "retired",
        Change::Removed => "removed",
    }
}

/// A word diff, marked as `marks` says, as a block quote that keeps the text's lines: its
/// Markdown (headings, lists) still renders. A mark never spans a line break.
fn word_diff(words: &[Words], marks: DiffMarks) -> String {
    // Only `<` escaped: the text's Markdown (a nested `>` quote, `&` entities) stays.
    let html = |t: &str| t.replace('<', "&lt;");
    // A text all new (or all gone) reads better unmarked: the item's line says so.
    let whole = words.iter().all(|w| w.op == words[0].op);
    let md = |b: &str| b.replace('~', "\\~").replace('*', "\\*");
    let mut out = String::new();
    for w in words {
        for (k, piece) in w.text.split('\n').enumerate() {
            if k > 0 {
                out.push('\n');
            }
            let body = piece.trim();
            if body.is_empty() || w.op == Op::Equal || whole {
                out.push_str(&html(piece));
                continue;
            }
            let lead = &piece[..piece.len() - piece.trim_start().len()];
            let tail = &piece[piece.trim_end().len()..];
            let body = html(body);
            let marked = match (w.op, marks) {
                (Op::Delete, DiffMarks::Html) => format!("<del>{body}</del>"),
                (Op::Insert, DiffMarks::Html) => format!("<ins>{body}</ins>"),
                (Op::Delete, DiffMarks::Markdown) => format!("~~{}~~", md(&body)),
                (_, _) => format!("**{}**", md(&body)),
            };
            out.push_str(&format!("{lead}{marked}{tail}"));
        }
    }
    (out.trim_end().lines())
        .map(|l| match l.trim_end() {
            "" => ">\n".to_string(),
            l => format!("> {l}\n"),
        })
        .collect()
}

/// An item's name, with its project's id for an external project's item.
fn qualified(it: &tyr_core::api::ItemSummary) -> String {
    match &it.project {
        Some(p) => format!("{p}:{}", it.name()),
        None => it.name(),
    }
}

fn changed_item(c: &ReportChanged, marks: DiffMarks) -> String {
    let it = &c.item;
    let name = qualified(it);
    let mut t = format!(
        "#### {} {} ({}, {}{}:{})\n\n",
        cell(&name),
        cell(&it.title),
        change_word(c.change),
        it.project
            .as_ref()
            .map_or(String::new(), |p| format!("[{}] ", cell(p))),
        cell(&it.file),
        it.line
    );
    if let Some(m) = &c.moved {
        t.push_str(&format!("- moved from {}\n", code(&m.from)));
    }
    if c.formatting_only {
        t.push_str("- only the way it is written changed\n");
    }
    for f in &c.fields {
        let v = |v: &Option<String>| v.as_deref().map_or("(none)".to_string(), code);
        if !f.added.is_empty() || !f.removed.is_empty() {
            let list = |l: &[String]| l.iter().map(|x| code(x)).collect::<Vec<_>>().join(", ");
            let mut parts = Vec::new();
            if !f.added.is_empty() {
                parts.push(format!("+ {}", list(&f.added)));
            }
            if !f.removed.is_empty() {
                parts.push(format!("− {}", list(&f.removed)));
            }
            t.push_str(&format!("- {}: {}\n", code(&f.name), parts.join("; ")));
        } else {
            t.push_str(&format!(
                "- {}: {} → {}\n",
                code(&f.name),
                v(&f.old),
                v(&f.new)
            ));
        }
    }
    for l in &c.links {
        let target = (l.item.as_ref()).map_or_else(
            || tyr_core::scan::short_id(&l.target).to_string(),
            |i| i.name(),
        );
        let sign = match l.change {
            tyr_core::api::diff::LinkChange::Added => "link added",
            tyr_core::api::diff::LinkChange::Removed => "link removed",
            tyr_core::api::diff::LinkChange::Reviewed => "link reviewed",
        };
        t.push_str(&format!(
            "- {sign}: {} → {}\n",
            code(&l.link_type),
            cell(&target)
        ));
    }
    if let Some(tc) = &c.text {
        match &tc.command {
            Some(cmd) => t.push_str(&format!(
                "- text changed: {} removed, {} added; see {}\n",
                count(tc.removed, "word"),
                count(tc.added, "word"),
                code(cmd)
            )),
            None => {
                if t.ends_with(")\n\n") {
                    t.push_str(&word_diff(&tc.words, marks));
                } else {
                    t.push_str(&format!("\n{}", word_diff(&tc.words, marks)));
                }
            }
        }
    }
    t
}

impl Text for ReportResult {
    fn text(&self, _s: &Styles) -> String {
        let mut out = format!("{MARKER}\n");
        out.push_str(match self.mode {
            Mode::Baseline => "# tyr report: baseline\n\n",
            Mode::Change => "# tyr report: change\n\n",
        });
        if let Some(v) = &self.verdict {
            let c = &v.check;
            out.push_str(&format!(
                "**Check{}:** {} ({}, {}) · **Coverage:** {} of {} met, {}",
                if c.strict { " --strict" } else { "" },
                if c.ok { "ok" } else { "failed" },
                count(c.errors, "error"),
                count(c.warnings, "warning"),
                v.coverage.met,
                count(v.coverage.rules, "rule"),
                count(v.coverage.gaps, "missing link")
            ));
            if v.coverage.no_items > 0 {
                out.push_str(&format!(
                    ", {} with no items yet",
                    count(v.coverage.no_items, "rule")
                ));
            }
            if v.coverage.not_checked > 0 {
                out.push_str(&format!(
                    ", {} not checked",
                    count(v.coverage.not_checked, "rule")
                ));
            }
            if let (Some(sus), Some(un)) = (v.suspect, v.unreviewed) {
                out.push_str(&format!(
                    " · **Review:** {} suspect, {} unreviewed",
                    count(sus, "link"),
                    un
                ));
            }
            out.push_str("\n\n");
            if let Some(ch) = &v.change {
                let mut parts = Vec::new();
                if ch.compared {
                    parts.push(format!(
                        "findings {} introduced, {} closed",
                        ch.findings_introduced, ch.findings_closed
                    ));
                    parts.push(format!(
                        "gaps {} introduced, {} closed",
                        ch.gaps_introduced, ch.gaps_closed
                    ));
                } else {
                    parts.push("findings and gaps not compared".to_string());
                }
                parts.push(format!("{} made suspect", count(ch.made_suspect, "link")));
                parts.push(format!("{} done", count(ch.reviews_done, "review")));
                if ch.model_changed {
                    parts.push("**the model changed**".to_string());
                }
                if ch.inputs_changed {
                    parts.push("**inputs changed**".to_string());
                }
                out.push_str(&format!("**The change:** {}\n\n", parts.join(" · ")));
            }
        }
        // The manifest, always.
        let m = &self.manifest;
        let mut t = "| | |\n|---|---|\n".to_string();
        t.push_str(&format!(
            "| tyr | {}{} |\n",
            cell(&m.tyr),
            m.build
                .as_deref()
                .map_or(String::new(), |b| format!(" ({})", code(short(b))))
        ));
        t.push_str(&format!(
            "| model | {} sha256 {} |\n",
            code(&m.model.file),
            code(&m.model.sha256)
        ));
        if let Some(r) = &m.vcs {
            t.push_str(&format!(
                "| commit | {} |\n",
                match &r.commit {
                    Some(c) => format!(
                        "{} ({})",
                        code(c),
                        if r.dirty {
                            "uncommitted changes"
                        } else {
                            "clean"
                        }
                    ),
                    None => "no commit yet".to_string(),
                }
            ));
        }
        if let Some(p) = &m.problem {
            t.push_str(&format!("| version control | {} |\n", cell(p)));
        }
        for e in &m.externals {
            let mut about = Vec::new();
            if let Some(md) = &e.model {
                about.push(format!("model sha256 {}", code(short(&md.sha256))));
            }
            if let Some(r) = &e.vcs {
                about.extend(
                    r.commit
                        .as_deref()
                        .map(|c| format!("commit {}", code(short(c)))),
                );
            }
            about.extend(e.problem.as_deref().map(cell));
            t.push_str(&format!(
                "| external {} | {} |\n",
                code(&e.id),
                about.join(", ")
            ));
        }
        if let Some(b) = &self.base {
            let label = match self.mode {
                Mode::Baseline => "since",
                Mode::Change => "base",
            };
            t.push_str(&version_line(label, b));
        }
        if let Some(h) = &self.head {
            t.push_str(&version_line("head", h));
        }
        if !self.scope.is_empty() {
            t.push_str(&format!(
                "| scope | {} |\n",
                self.scope
                    .iter()
                    .map(|p| code(p))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        section(&mut out, "Manifest", &t);

        if let Some(items) = &self.items {
            let cols: Vec<String> = (items.rows.iter())
                .flat_map(|i| i.fields.keys().cloned())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect();
            let mut t = String::new();
            if !items.rows.is_empty() {
                t.push_str("| Item | Type | Title |");
                for c in &cols {
                    t.push_str(&format!(" {} |", cell(c)));
                }
                t.push_str(" Place | Hash |\n|---|---|---|");
                t.push_str(&"---|".repeat(cols.len()));
                t.push_str("---|---|\n");
                for i in &items.rows {
                    let name = i
                        .key
                        .clone()
                        .unwrap_or_else(|| i.id[..i.id.len().min(8)].to_string());
                    t.push_str(&format!(
                        "| {}{} | {} | {} |",
                        cell(&name),
                        if i.obsolete { " (obsolete)" } else { "" },
                        cell(&i.item_type),
                        cell(&i.title)
                    ));
                    for c in &cols {
                        t.push_str(&format!(
                            " {} |",
                            i.fields.get(c).map(|v| cell(v)).unwrap_or_default()
                        ));
                    }
                    t.push_str(&format!(
                        " {}:{} | {} |\n",
                        cell(&i.file),
                        i.line,
                        code(&i.hash)
                    ));
                }
                t.push_str(&more(items));
            }
            section(&mut out, &format!("Items ({})", items.count), &t);
        }
        if let Some(rules) = &self.trace {
            let gaps: usize = rules.iter().map(|r| r.gaps.count).sum();
            let mut t = String::new();
            for r in rules {
                t.push_str(&format!(
                    "### {}\n\n{} of {} covered{}\n\n",
                    cell(&r.sentence),
                    r.covered,
                    r.total,
                    if r.severity == Severity::Warning {
                        " (a warning rule)"
                    } else {
                        ""
                    }
                ));
                if !r.gaps.rows.is_empty() {
                    t.push_str(&format!(
                        "**Missing ({}):** {}",
                        r.gaps.count,
                        names(&r.gaps.rows)
                    ));
                    t.push_str(&format!("{}\n\n", more(&r.gaps).trim_end()));
                }
                if r.unchecked.count > 0 {
                    t.push_str(&format!(
                        "**Not checked ({}):** {}\n\n",
                        r.unchecked.count,
                        names(&r.unchecked.rows)
                    ));
                }
                // An outgoing rule's subjects link to the items that cover them.
                let outgoing = r.rule.contains('→');
                let (subjects, others) = match outgoing {
                    true => ("Links to", "Linked from"),
                    false => ("Covered by", "Covers"),
                };
                for (head, rows) in [
                    (("Item", subjects), &r.subjects),
                    (("Item", others), &r.others),
                ] {
                    let table = trace_rows(head, rows);
                    if !table.is_empty() {
                        t.push_str(&table);
                        t.push('\n');
                    }
                }
            }
            section(
                &mut out,
                &format!(
                    "Trace ({}, {})",
                    count(rules.len(), "rule"),
                    count(gaps, "gap")
                ),
                &t,
            );
        }
        if let Some(o) = &self.open {
            let mut t = String::new();
            if o.findings.count == 0 && o.links.count == 0 {
                t.push_str("none open\n");
            }
            t.push_str(&diagnostics(&o.findings));
            if !o.links.rows.is_empty() {
                t.push('\n');
                t.push_str(&links(&o.links));
            }
            section(
                &mut out,
                &format!(
                    "Open ({}, {} to review)",
                    count(o.findings.count, "finding"),
                    count(o.links.count, "link")
                ),
                &t,
            );
        }
        if let Some(s) = &self.since {
            let mut t = String::new();
            if !s.changed.rows.is_empty() {
                t.push_str("| Item | Change | What | Place |\n|---|---|---|---|\n");
                for c in &s.changed.rows {
                    t.push_str(&format!(
                        "| {} {} | {} | {} | {}{}:{} |\n",
                        cell(&qualified(&c.item)),
                        cell(&c.item.title),
                        change_word(c.change),
                        c.parts.join(", "),
                        c.item
                            .project
                            .as_ref()
                            .map_or(String::new(), |p| format!("[{}] ", cell(p))),
                        cell(&c.item.file),
                        c.item.line
                    ));
                }
                t.push_str(&more(&s.changed));
            }
            t.push_str(&affected_text(&s.affected));
            t.push_str(&model_text(&s.model));
            section(
                &mut out,
                &format!(
                    "Since {} ({} changed, {} affected{})",
                    self.base.as_ref().map_or("", |b| b.rev.as_str()),
                    count(s.changed.count, "item"),
                    s.affected.count,
                    if s.model.changed {
                        ", the model changed"
                    } else {
                        ""
                    }
                ),
                &t,
            );
        }
        if let Some(c) = &self.changed {
            let mut t = String::new();
            for i in &c.rows {
                t.push_str(&changed_item(i, self.marks));
                t.push('\n');
            }
            t.push_str(&more(c));
            section(&mut out, &format!("Changed items ({})", c.count), &t);
        }
        if let Some(i) = &self.impact {
            let mut t = affected_text(&i.affected);
            if !i.made_suspect.rows.is_empty() {
                t.push_str("\n**Links made suspect:**\n\n");
                t.push_str(&links(&i.made_suspect));
            }
            section(
                &mut out,
                &format!(
                    "Impact ({} affected, {} made suspect)",
                    count(i.affected.count, "item"),
                    count(i.made_suspect.count, "link")
                ),
                &t,
            );
        }
        if let Some(f) = &self.findings {
            let mut t = String::new();
            if !f.introduced.rows.is_empty() {
                t.push_str("**Introduced:**\n\n");
                t.push_str(&diagnostics(&f.introduced));
                t.push('\n');
            }
            if !f.closed.rows.is_empty() {
                t.push_str("**Closed:**\n\n");
                t.push_str(&diagnostics(&f.closed));
                t.push('\n');
            }
            t.push_str(&format!("{} unchanged\n", count(f.unchanged, "finding")));
            section(
                &mut out,
                &format!(
                    "Findings ({} introduced, {} closed)",
                    f.introduced.count, f.closed.count
                ),
                &t,
            );
        }
        if let Some(g) = &self.gaps {
            let mut t = String::new();
            let (mut i, mut c) = (0, 0);
            for r in g {
                i += r.introduced.count;
                c += r.closed.count;
                let n = |v: Option<[usize; 2]>| {
                    v.map_or("(no rule)".to_string(), |[a, b]| format!("{a} of {b}"))
                };
                t.push_str(&format!(
                    "- {}: {} → {}",
                    cell(&r.sentence),
                    n(r.before),
                    n(r.after)
                ));
                // The names, or with `summary` how many.
                let listed = |rows: &Rows<Named>| match rows.rows.is_empty() {
                    true => rows.count.to_string(),
                    false => format!("{}{}", names(&rows.rows), more_inline(rows)),
                };
                if r.introduced.count > 0 {
                    t.push_str(&format!("; missing now: {}", listed(&r.introduced)));
                }
                if r.closed.count > 0 {
                    t.push_str(&format!("; covered now: {}", listed(&r.closed)));
                }
                t.push('\n');
            }
            if g.is_empty() {
                t.push_str("no rule's coverage changed\n");
            }
            section(
                &mut out,
                &format!("Coverage gaps ({i} introduced, {c} closed)"),
                &t,
            );
        }
        if let Some(r) = &self.reviews {
            let mut t = String::new();
            if !r.rows.is_empty() {
                t.push_str("| Item | Link | Target | Was |\n|---|---|---|---|\n");
                for l in &r.rows {
                    t.push_str(&format!(
                        "| {} | {} | {} | {} |\n",
                        cell(&l.item),
                        cell(&l.link_type),
                        cell(&l.target),
                        l.was
                    ));
                }
                t.push_str(&more(r));
            }
            section(&mut out, &format!("Reviews done ({})", r.count), &t);
        }
        if let Some(m) = &self.model {
            let t = model_text(m);
            section(
                &mut out,
                &format!(
                    "Model ({})",
                    if m.changed {
                        "changed: for the tool owner"
                    } else {
                        "unchanged"
                    }
                ),
                &t,
            );
        }
        if let Some(inputs) = &self.inputs {
            let mut t = String::new();
            // The head is the working tree unless `head` named a version.
            let tree = self.head.as_ref().is_none_or(|h| h.rev == "working tree");
            let at = |c: Option<&str>| c.map_or("(as it is now)".to_string(), |c| code(short(c)));
            for i in inputs {
                let head = match (&i.head, tree) {
                    (Some(h), true) if i.base.as_ref() == Some(h) => "its working tree".to_string(),
                    (h, _) => at(h.as_deref()),
                };
                t.push_str(&format!(
                    "**{}**: {} → {head}\n\n",
                    code(&i.id),
                    at(i.base.as_deref())
                ));
                for c in &i.changed.rows {
                    t.push_str(&format!(
                        "- {} ({})",
                        named_line(&c.item),
                        change_word(c.change)
                    ));
                    if !c.answer.is_empty() {
                        t.push_str(&format!(": {}", cell(&c.answer.join("; "))));
                    }
                    t.push('\n');
                }
                t.push_str(&more(&i.changed));
                t.push('\n');
            }
            if inputs.is_empty() {
                t.push_str("no external project's version moved\n");
            }
            section(
                &mut out,
                &format!("Inputs ({})", count(inputs.len(), "project")),
                &t,
            );
        }
        for n in &self.notes {
            out.push_str(&format!("note: {}\n", cell(n)));
        }
        if !self.notes.is_empty() {
            out.push('\n');
        }
        if let Some(v) = &self.verdict {
            let c = &v.check;
            out.push_str(&format!(
                "{}: {}, {}\n",
                if c.ok { "ok" } else { "failed" },
                count(c.errors, "error"),
                count(c.warnings, "warning")
            ));
        }
        // One blank line between blocks: a section's parts each end in one.
        while out.contains("\n\n\n") {
            out = out.replace("\n\n\n", "\n\n");
        }
        out
    }
}

fn more_inline<T>(rows: &Rows<T>) -> String {
    match rows.more() {
        0 => String::new(),
        n => format!(" … and {n} more"),
    }
}

fn affected_text(list: &Rows<tyr_core::api::report::Affected>) -> String {
    if list.rows.is_empty() {
        return String::new();
    }
    let mut t = "\n| Affected | Distance | Via |\n|---|---|---|\n".to_string();
    for a in &list.rows {
        t.push_str(&format!(
            "| {} | {} | {} {} |\n",
            named_line(&a.item),
            a.distance,
            cell(&a.link),
            cell(&a.via)
        ));
    }
    t + &more(list)
}

fn model_text(m: &tyr_core::api::report::ModelChanges) -> String {
    let mut t = String::new();
    if !m.weakened.is_empty() {
        t.push_str("\n**Rules weakened (for the tool owner):**\n\n");
        for w in &m.weakened {
            t.push_str(&format!("- {}\n", cell(w)));
        }
    }
    if !m.lines.is_empty() {
        t.push_str("\n**The model changed:**\n\n");
        for l in &m.lines {
            t.push_str(&format!("- {}\n", code(l)));
        }
    }
    t
}
