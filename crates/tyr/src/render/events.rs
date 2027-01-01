//! The text of `tyr events`: a run's items, their verdicts and what it leaves open.

use std::collections::BTreeMap;

use super::*;
use tyr_core::api::ItemSummary;
use tyr_core::api::events::tables::{GroupTable, run_of, run_tables, target_table, through_table};
use tyr_core::api::events::words::first_names;
use tyr_core::api::events::words::{
    Counts, counts_text, judged_line, verdict_words, without_result,
};
pub use tyr_core::api::events::words::{
    Doubts, beside_words, linked_since_line, linking_words, outdated_lines, section_counts,
    target_words, untested_lines,
};
use tyr_core::api::events::words::{below_words, beside_result, rule_counts, source_counts};
use tyr_core::api::events::{
    EXCUSED, EventsResult, OpenRow, Overall, ScopeRule, SourceRow, Status, StatusRow, TypeSection,
    Verdict, letter,
};

/// The item as one line, its title cut so that the line, after `used` columns and before
/// `tail` more, fits the terminal (at least 20 columns of title are kept).
/// With the line's width in columns.
fn item_line(s: &Styles, item: &ItemSummary, used: usize, tail: usize) -> (String, usize) {
    let plain = item.one_line(&Styles::PLAIN).chars().count();
    let Some(w) = terminal_width() else {
        return (item.one_line(s), plain);
    };
    let title = item.title.chars().count();
    let room = w.saturating_sub(used + plain - title + tail).max(20);
    if title <= room {
        return (item.one_line(s), plain);
    }
    let mut cut = item.clone();
    cut.title = truncate(&item.title, room);
    (cut.one_line(s), plain - title + room)
}

/// Text cut to fit the terminal after `used` columns (at least 20 kept).
fn fit(text: &str, used: usize) -> String {
    match terminal_width() {
        Some(w) => truncate(text, w.saturating_sub(used).max(20)),
        None => text.to_string(),
    }
}

/// A verdict in its colour: pass green, fail red, the others in the warning colour.
fn verdict(s: &Styles, v: Verdict) -> String {
    match v {
        Verdict::Pass => s.ok(v.word()),
        Verdict::Fail => s.err(v.word()),
        _ => s.warn(v.word()),
    }
}

fn status(s: &Styles, v: Status) -> String {
    match v {
        Status::Pass => s.ok(v.word()),
        Status::Fail => s.err(v.word()),
        _ => s.warn(v.word()),
    }
}

/// An item's status, with the letter of the rule that excuses the item itself.
fn status_word(s: &Styles, i: &StatusRow) -> String {
    match i.excused_by() {
        Some(r) => format!("{} ({})", status(s, i.status), letter(r)),
        None => status(s, i.status),
    }
}

/// A rule of `out_of_scope`: lettered, in words, its reason, the sources it holds for and
/// the items it puts out of scope.
fn rule_text(s: &Styles, k: usize, r: &ScopeRule, out: &mut String) {
    let words = tyr_core::api::events::rule_words(&r.items, r.sources.as_deref());
    out.push_str(&format!("    ({}) {words}\n", letter(k)));
    out.push_str(&format!("        {}\n", r.reason));
    out.push_str(&format!("        {}\n", s.dim(&rule_counts(r))));
}

/// A table of counts, its columns aligned: the fields to the left and the numbers to the right.
fn table_text(t: &GroupTable, s: &Styles, indent: &str, out: &mut String) {
    out.push_str(&format!("{indent}{}:\n", t.title));
    let widths: Vec<usize> = (0..t.rows[0].len())
        .map(|c| {
            let cells = t.rows.iter().map(|r| r[c].chars().count());
            cells.max().unwrap_or(0)
        })
        .collect();
    for r in &t.rows {
        let cells: Vec<String> = (r.iter().zip(&widths).enumerate())
            .map(|(c, (cell, &w))| match c < t.fields {
                true => format!("{cell:<w$}"),
                false => format!("{cell:>w$}"),
            })
            .collect();
        out.push_str(&format!("{indent}  {}\n", cells.join("  ")));
    }
    if let Some(n) = &t.note {
        out.push_str(&format!("{indent}  {}\n", s.dim(n)));
    }
}

/// With a query, what of a section it matches and what it does not, a line each; `None`
/// without one.
fn view_counts(t: &TypeSection) -> Option<[String; 2]> {
    fn rest<K: Ord + Copy>(all: &Counts<K>, some: &Counts<K>) -> Counts<K> {
        (all.iter())
            .map(|(k, n)| (*k, n - some.get(k).unwrap_or(&0)))
            .filter(|(_, n)| *n > 0)
            .collect()
    }
    let m = t.matching.as_ref()?;
    let through: Vec<_> = (t.through.iter())
        .filter_map(|x| Some((x, x.matching.as_ref()?)))
        .collect();
    let matching: Vec<_> = (through.iter())
        .map(|(x, m)| (x.link.as_str(), m.count, &m.counts, m.doubts()))
        .collect();
    let others: Vec<_> = (through.iter())
        .map(|(x, m)| {
            let doubts = Doubts {
                unreviewed: x.pass_unreviewed - m.pass_unreviewed,
                younger: x.pass_younger - m.pass_younger,
            };
            let counts = rest(&x.counts, &m.counts);
            (x, x.item_count() - m.count, counts, doubts)
        })
        .collect();
    let others: Vec<_> = (others.iter())
        .map(|(x, n, c, u)| (x.link.as_str(), *n, c, *u))
        .collect();
    let targets = (
        t.target_count() - m.count,
        &rest(&t.counts, &m.counts),
        t.pass_outdated - m.pass_outdated,
    );
    Some([
        format!(
            "matching: {}",
            counts_text((m.count, &m.counts, m.pass_outdated), None, &matching, true)
        ),
        format!("not shown: {}", counts_text(targets, None, &others, false)),
    ])
}

fn section_text(s: &Styles, t: &TypeSection, by: &[String], out: &mut String) {
    out.push_str(&format!(
        "{} ({}, {})\n",
        s.bold(&t.label),
        t.event_type,
        count_of(t.events, "event")
    ));
    if let Some(o) = &t.outcome {
        out.push_str(&format!(
            "  {}\n",
            s.dim(&format!(
                "outcome by {}: pass {}; fail {}; any other value not concluded",
                o.field,
                o.pass.join(", "),
                if o.fail.is_empty() {
                    "none".to_string()
                } else {
                    o.fail.join(", ")
                }
            ))
        ));
    }
    if !t.out_of_scope.is_empty() {
        out.push_str("  out of scope:\n");
        for (k, r) in t.out_of_scope.iter().enumerate() {
            rule_text(s, k, r, out);
        }
    }
    if !t.sources.is_empty() {
        out.push_str("  sources:\n");
        for (k, src) in t.sources.iter().enumerate() {
            let place = format!("{}:{}", src.file, src.line);
            let head = format!("    [{}] {}  ", k + 1, src.source_type);
            let held = match src.other_commit {
                true => format!("{} (another commit)", source_counts(src)),
                false => source_counts(src),
            };
            // How many fields are left out is never cut.
            let more = match (src.said.listed.as_str(), src.said.more_words()) {
                ("", more) => more,
                (_, more) if more.is_empty() => more,
                (_, more) => format!(", {more}"),
            };
            let used = [&head, &more, &place, &held].map(|t| t.chars().count());
            out.push_str(&format!(
                "{head}{}{more}  {}  {held}\n",
                fit(&src.said.listed, used.iter().sum::<usize>() + 4),
                s.dim(&place)
            ));
        }
    }
    for r in run_tables(t) {
        table_text(&r, s, "  ", out);
    }
    if !by.is_empty() && t.through.is_empty() {
        table_text(&target_table(by, t), s, "  ", out);
    }
    if !t.targets.is_empty() {
        out.push_str("  targets:\n");
    }
    for row in &t.targets {
        let mark = row.outcome.map(|v| format!("{}  ", verdict(s, v)));
        let used = 4 + row.outcome.map_or(0, |v| v.word().chars().count() + 2);
        let since = target_words(row).map_or(String::new(), |w| format!("  {w}"));
        out.push_str(&format!(
            "    {}{}{}\n",
            mark.unwrap_or_default(),
            item_line(s, &row.item, used, since.chars().count()).0,
            s.warn(&since)
        ));
        let by = t.outcome.as_ref().map(|o| o.field.as_str());
        for e in &row.events {
            let src = e.source.map_or("[-]".to_string(), |k| match run_of(t, k) {
                Some(run) => format!("[{}] {run} ", k + 1),
                None => format!("[{}]", k + 1),
            });
            // The outcome first, with the value that gave it.
            let v = e.outcome.map(|v| {
                let value = by.and_then(|f| e.fields.get(f)).map(value_text);
                match value {
                    Some(x) => format!("{} ({x})  ", verdict(s, v)),
                    None => format!("{}  ", verdict(s, v)),
                }
            });
            let place = format!("{}:{}", e.file, e.line);
            // The columns before the fields: indent, source, outcome and its value.
            let value = by.and_then(|f| e.fields.get(f)).map(value_text);
            let head = 7
                + src.chars().count()
                + e.outcome.map_or(0, |o| {
                    o.word().chars().count() + 2 + value.map_or(0, |x| x.chars().count() + 3)
                });
            let rest = fit(&beside_result(t, e), head + 2 + place.chars().count());
            out.push_str(&format!(
                "      {src} {}{}{}{}\n",
                v.unwrap_or_default(),
                rest,
                if rest.is_empty() { "" } else { "  " },
                s.dim(&place)
            ));
        }
    }
    for x in &t.through {
        out.push_str(&format!("  through {}:\n", x.link));
        if !x.exceptions.is_empty() {
            out.push_str("    no link needed:\n");
            for (k, e) in x.exceptions.iter().enumerate() {
                out.push_str(&format!(
                    "      ({}) {} `{}`: {}\n",
                    letter(k),
                    count_of(e.count, "item"),
                    tyr_core::model::query_line(&e.items),
                    e.reason
                ));
            }
        }
        if let Some(line) = tyr_core::api::coverage::may_be_in_line(&x.may_be_in) {
            out.push_str(&format!("    {}\n", s.warn(&line)));
        }
        if !by.is_empty() {
            table_text(&through_table(by, x), s, "    ", out);
        }
        for i in &x.items {
            let from: Vec<String> = (i.targets.iter())
                .map(|l| linking_words(l, &l.name))
                .collect();
            let mut said: Vec<String> = Vec::new();
            if !from.is_empty() {
                said.push(format!("← {}", from.join(", ")));
            }
            said.extend(beside_words(i));
            let from = said.join("; ");
            let word = status_word(s, i);
            let used = 4 + status_word(&Styles::PLAIN, i).chars().count() + 2;
            // The title gives way first, down to 20 columns; then the linking targets.
            let tail = if from.is_empty() {
                0
            } else {
                2 + from.chars().count().min(30)
            };
            let (line, width) = item_line(s, &i.item, used, tail);
            let from = if from.is_empty() {
                String::new()
            } else {
                format!("  {}", s.dim(&fit(&from, used + width + 2)))
            };
            out.push_str(&format!("    {word}  {line}{from}\n"));
        }
    }
    totals_text(s, t, out);
}

/// What a section ends in: its counts, and what to do about its outdated passes.
fn totals_text(s: &Styles, t: &TypeSection, out: &mut String) {
    match view_counts(t) {
        Some(lines) => {
            (lines.iter()).for_each(|l| out.push_str(&format!("  {l}\n")));
            if let Some(w) = without_result(t) {
                out.push_str(&format!("  in the whole run: targets: {w}\n"));
            }
        }
        None => out.push_str(&format!("  {}\n", section_counts(t))),
    }
    for l in outdated_lines(t) {
        out.push_str(&format!("  {}\n", s.warn(&s.cmd(&l))));
    }
    for l in linked_since_line(t).into_iter().chain(untested_lines(t)) {
        out.push_str(&format!("  {l}\n"));
    }
}

/// A line of the open rows: `name  title  tail`, the title cut first to fit the terminal,
/// then the tail.
fn open_line(
    s: &Styles,
    indent: &str,
    (name, plain): (String, usize),
    title: &str,
    tail: &str,
    out: &mut String,
) {
    let used = indent.len() + plain;
    let gap = |t: &str| if t.is_empty() { 0 } else { 2 };
    let width = tail.chars().count().min(30);
    let title = fit(title, used + gap(title) + gap(tail) + width);
    let tail = fit(tail, used + gap(&title) + title.chars().count() + gap(tail));
    out.push_str(&format!("{indent}{name}"));
    if !title.is_empty() {
        out.push_str(&format!("  {title}"));
    }
    if !tail.is_empty() {
        out.push_str(&format!("  {}", s.dim(&tail)));
    }
    out.push('\n');
}

/// The rows of [`tyr_core::api::events::open`], line by line: a target without results listed
/// below it stands on its item's line.
fn open_text(s: &Styles, rows: &[OpenRow], out: &mut String) {
    let said = |r: &OpenRow| match r.text.is_empty() {
        true => String::new(),
        false => format!("({})", r.text),
    };
    let coloured = |word: &str| match word {
        w if w.starts_with(Verdict::Fail.word()) => s.err(w),
        w => s.warn(w),
    };
    let mut indent = "";
    let mut headed = false;
    let mut item = false;
    for (k, r) in rows.iter().enumerate() {
        match r.level {
            0 => {
                item = false;
                indent = if r.word == EXCUSED { "" } else { "  " };
                if !indent.is_empty() && !headed {
                    headed = true;
                    out.push_str("open, and why:\n");
                }
                let of = match r.title.is_empty() {
                    true => String::new(),
                    false => format!(", {}", r.title),
                };
                let word = match indent.is_empty() {
                    true => r.word.clone(),
                    false => coloured(&r.word),
                };
                out.push_str(&format!("{indent}{word} ({}){of}:\n", r.text));
            }
            1 => {
                item = true;
                let below: Vec<&OpenRow> =
                    rows[k + 1..].iter().take_while(|r| r.level > 1).collect();
                let alone: Vec<&OpenRow> = (below.iter().enumerate())
                    .filter(|(n, r)| r.level == 2 && below.get(n + 1).is_none_or(|x| x.level < 3))
                    .map(|(_, r)| *r)
                    .collect();
                let mut parts = below_words(&alone, str::to_string);
                let tail = match parts.is_empty() {
                    true => said(r),
                    false => {
                        parts.extend((!r.text.is_empty()).then(|| r.text.clone()));
                        format!("← {}", parts.join("; "))
                    }
                };
                let (name, title, tail) = match r.file.is_empty() {
                    true => (r.name.clone(), &r.title, tail),
                    false => (format!("{}:{}", r.file, r.line), &r.name, r.text.clone()),
                };
                let plain = name.chars().count();
                let indent = format!("{indent}  ");
                open_line(s, &indent, (s.key(&name), plain), title, &tail, out);
            }
            2 if item && rows.get(k + 1).is_none_or(|x| x.level < 3) => {}
            2 => {
                let deeper = if item { "    " } else { "  " };
                let plain = r.name.chars().count() + 1 + r.word.chars().count();
                let name = format!("{} {}", r.name, coloured(&r.word));
                let indent = format!("{indent}{deeper}");
                // Enough of a test's sentence to know it by; the id and the place are whole.
                let title = truncate(&r.title, 100);
                open_line(s, &indent, (name, plain), &title, &said(r), out);
            }
            _ => {
                let deeper = if item { "      " } else { "    " };
                let run = match r.name.is_empty() {
                    true => String::new(),
                    false => format!("{}  ", r.name),
                };
                let place = format!("{}:{}", r.file, r.line);
                let used = indent.len() + deeper.len() + 2;
                let used = used + run.chars().count() + r.word.chars().count();
                let text = match r.text.is_empty() {
                    true => String::new(),
                    false => format!("  {}", fit(&r.text, used + 2 + place.chars().count())),
                };
                out.push_str(&format!(
                    "{indent}{deeper}{run}{}{text}  {}\n",
                    coloured(&r.word),
                    s.dim(&place)
                ));
            }
        }
    }
}

/// The sources of a section in one line: how many of each type, how many events each holds,
/// which hold the fewest or none, since a run cut short has fewer than the others, and how many
/// are of another commit.
fn sources_line(t: &TypeSection) -> Option<String> {
    let mut types: BTreeMap<&str, usize> = BTreeMap::new();
    for src in &t.sources {
        *types.entry(&src.source_type).or_default() += 1;
    }
    let place = |src: &SourceRow| format!("{}:{}", src.file, src.line);
    let mut parts = match (t.sources.as_slice(), types.len()) {
        ([], _) => return None,
        ([one], _) => {
            let said = format!("1 source: {}, {}", one.source_type, source_counts(one));
            vec![format!("{said}, {}", place(one))]
        }
        (all, 1) => vec![format!("{} sources: {}", all.len(), all[0].source_type)],
        (all, _) => {
            let per: Vec<String> = types.iter().map(|(k, n)| format!("{n} {k}")).collect();
            vec![format!("{} sources: {}", all.len(), per.join(", "))]
        }
    };
    if t.sources.len() > 1 {
        let events = || t.sources.iter().map(|s| s.events);
        let (min, max) = (events().min().unwrap_or(0), events().max().unwrap_or(0));
        let fewest: Vec<String> = (t.sources.iter())
            .filter(|s| s.events == min)
            .map(place)
            .collect();
        parts.push(match (min == max, min) {
            (true, n) => format!("{} each", count_of(n, "event")),
            (_, 0) => format!(
                "up to {} each, {} without any: {}",
                count_of(max, "event"),
                fewest.len(),
                first_names(&fewest)
            ),
            _ => format!(
                "{min} to {max} events each, the fewest: {}",
                first_names(&fewest)
            ),
        });
    }
    let other = t.sources.iter().filter(|s| s.other_commit).count();
    if other > 0 {
        parts.push(format!("{other} of another commit"));
    }
    Some(parts.join("; "))
}

/// A section with `summary`, whose open rows stand above: what counts the rest.
fn section_in_short(s: &Styles, t: &TypeSection, out: &mut String) {
    out.push_str(&format!(
        "{} ({}, {})\n",
        s.bold(&t.label),
        t.event_type,
        count_of(t.events, "event")
    ));
    if let Some(line) = sources_line(t) {
        out.push_str(&format!("  {line}\n"));
    }
    let idle = (t.out_of_scope.iter())
        .filter(|r| r.items_out == 0 && !r.warned)
        .count();
    if idle > 0 {
        let more = if idle < t.out_of_scope.len() {
            " more"
        } else {
            ""
        };
        let (rules, put) = match idle {
            1 => ("rule", "puts"),
            _ => ("rules", "put"),
        };
        let line = format!("{idle}{more} {rules} {put} nothing out of scope");
        out.push_str(&format!("  {}\n", s.dim(&line)));
    }
    for r in run_tables(t) {
        table_text(&r, s, "  ", out);
    }
    for x in &t.through {
        if let Some(line) = tyr_core::api::coverage::may_be_in_line(&x.may_be_in) {
            out.push_str(&format!("  through {}: {}\n", x.link, s.warn(&line)));
        }
    }
    totals_text(s, t, out);
}

impl Text for EventsResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if let Some(h) = &self.head {
            out.push_str(&format!("{}\n", judged_line(h)));
        }
        if let Some(q) = &self.query {
            out.push_str(&format!(
                "{}: only items matching `{}` and the targets linking to them\n",
                s.warn("filtered"),
                tyr_core::model::query_line(q)
            ));
        }
        for p in &self.query_problems {
            out.push_str(&format!(
                "{}: the query fails over {}, on items then counted as not shown: {}\n",
                s.warn("filtered"),
                p.project.as_deref().unwrap_or("this project"),
                p.error
            ));
        }
        if let Some(rows) = &self.open {
            open_text(s, rows, &mut out);
        }
        for t in &self.types {
            match self.open {
                Some(_) => section_in_short(s, t, &mut out),
                None => section_text(s, t, &self.group_by, &mut out),
            }
        }
        if self.types.is_empty() {
            out.push_str(&format!(
                "{}\n",
                s.dim("No event of the types asked for in these files.")
            ));
        }
        for d in &self.diagnostics {
            let sev = match d.severity {
                Severity::Error => s.err(&format!("error[{}]", d.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", d.code)),
            };
            let item = (d.item.as_deref())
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
        if let Some(line) = &self.whose_run {
            out.push_str(&format!("{}\n", s.warn(&s.cmd(line))));
        }
        if let Some(line) = self.without_events() {
            out.push_str(&format!("{}\n", s.warn(&line)));
        }
        for n in &self.notes {
            out.push_str(&format!("{}\n", s.dim(&format!("note: {n}"))));
        }
        // Without `strict` the exit status is that of the files; the last line still says
        // that something in them does not pass, or that they hold nothing, for whoever
        // reads it in a CI log.
        let overall = self.overall();
        let status = match overall {
            Overall::Ok => s.ok(overall.word()),
            Overall::Failed => s.err(overall.word()),
            Overall::NotAllPass | Overall::NoEvents => s.warn(overall.word()),
        };
        out.push_str(&format!("{status}: {}\n", verdict_words(self)));
        out
    }
}
