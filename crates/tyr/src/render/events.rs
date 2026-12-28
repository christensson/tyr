use std::collections::BTreeMap;

use super::*;
use tyr_core::api::ItemSummary;
use tyr_core::api::events::words::first_names;
pub use tyr_core::api::events::words::{linking_words, qualified, target_words};
use tyr_core::api::events::{
    CountGroup, EXCUSED, EventsResult, OpenRow, Overall, RESULTS_ABOVE, RunRow, ScopeRule,
    SourceRow, Status, StatusRow, Through, TypeSection, Verdict, letter,
};
use tyr_core::api::report::VersionInfo;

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

/// What to do about the outdated passes listed: a line per reason, the first one named.
pub fn outdated_lines(t: &TypeSection) -> Vec<String> {
    let rows = (t.through.iter())
        .flat_map(|x| x.items.iter())
        .filter(|i| i.status == Status::OutdatedPass);
    let (suspect, changed): (Vec<_>, Vec<_>) = rows
        .flat_map(|i| i.targets.iter().map(move |l| (qualified(&i.item), l)))
        .filter(|(_, l)| l.outdated())
        .partition(|(_, l)| l.suspect);
    let more = |n: usize| match n {
        0 | 1 => String::new(),
        n => format!(" (and {} more)", n - 1),
    };
    let mut out = Vec::new();
    if let Some((item, l)) = suspect.first() {
        let test = &l.name;
        let how = match l.is_local() {
            true => format!(" (`tyr review {test} --to {item}`)"),
            false => ", in the test's project".to_string(),
        };
        // Changed since the run too, only another run ends it.
        let then = match l.changed_since.is_empty() {
            true => "then run it again if it changed",
            false => "then run it again",
        };
        out.push(format!(
            "outdated: judge {test} against {item} again{how}, {then}{}",
            more(suspect.len())
        ));
    }
    if let Some((_, l)) = changed.first() {
        out.push(format!(
            "outdated: run {} again: {} changed since it passed{}",
            l.name,
            l.changed.join(" and "),
            more(changed.len())
        ));
    }
    out
}

/// A rule of `out_of_scope`: lettered, in words, its reason, the sources it holds for and
/// the items it puts out of scope.
fn rule_text(s: &Styles, k: usize, r: &ScopeRule, out: &mut String) {
    let words = tyr_core::api::events::rule_words(&r.items, r.sources.as_deref());
    out.push_str(&format!("    ({}) {words}\n", letter(k)));
    out.push_str(&format!("        {}\n", r.reason));
    out.push_str(&format!("        {}\n", s.dim(&rule_counts(r))));
}

/// The sources a rule holds for, and the expected runs without a file, and the items it puts
/// out of scope, in one line.
pub fn rule_counts(r: &ScopeRule) -> String {
    let absent = match r.absent_runs.is_empty() {
        true => String::new(),
        false => format!("{} (no source)", first_names(&r.absent_runs)),
    };
    let sources = match (r.applies_to.is_empty(), absent.is_empty()) {
        (true, true) => "holds for no source read".to_string(),
        (true, false) => format!("holds for {absent}"),
        (false, _) => {
            let n: Vec<String> = r
                .applies_to
                .iter()
                .map(|k| format!("[{}]", k + 1))
                .collect();
            let and = if absent.is_empty() { "" } else { " and " };
            format!("holds for sources {}{and}{absent}", n.join(" "))
        }
    };
    format!("{sources}; {} out of scope", count_of(r.items_out, "item"))
}

/// `name=value` for each field but `skip`, values as they read.
fn fields_text(
    fields: &std::collections::BTreeMap<String, serde_json::Value>,
    skip: Option<&str>,
) -> String {
    (fields.iter())
        .filter(|(k, _)| Some(k.as_str()) != skip)
        // A value of several lines stays on the row.
        .map(|(k, v)| {
            format!(
                "{k}={}",
                value_text(v)
                    .replace("\r\n", "⏎")
                    .replace(['\n', '\r'], "⏎")
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

type Counts<K> = BTreeMap<K, usize>;

/// Counts per value of the `group_by` fields as rows of cells: the names of the columns, a
/// row per group (`-` for none) and one for all, which counts each item once. The columns
/// are the fields, then `words` of the outcomes or statuses there are, then how many.
struct GroupTable {
    /// What is counted: "the 4 matching items by safety".
    title: String,
    rows: Vec<Vec<String>>,
    /// How many columns the fields take.
    fields: usize,
    /// Why the rows add up to more than the last.
    note: Option<String>,
}

fn group_table<K: Ord + Copy>(
    by: &[String],
    noun: &str,
    groups: &[CountGroup<K>],
    overlap: bool,
    (count, counts, matching): (usize, &Counts<K>, bool),
    words: &[(K, &'static str)],
) -> GroupTable {
    let words: Vec<_> = words
        .iter()
        .filter(|(k, _)| counts.contains_key(k))
        .collect();
    let row = |mut cells: Vec<String>, count: usize, counts: &Counts<K>| {
        cells.extend(words.iter().map(|(k, _)| match counts.get(k) {
            Some(n) => n.to_string(),
            None => "-".to_string(),
        }));
        cells.push(count.to_string());
        cells
    };
    let mut head: Vec<String> = by.to_vec();
    head.extend(words.iter().map(|(_, w)| w.to_string()));
    head.push("in all".to_string());
    let mut rows = vec![head];
    for g in groups {
        let values = by.iter().map(|f| match &g.values[f] {
            serde_json::Value::Null => "no value".to_string(),
            v => {
                let text = value_text(v).replace(['\r', '\n'], " ");
                // A text that reads as a row of another kind is quoted.
                let taken = ["no value", "in all"].contains(&text.as_str())
                    || (groups.iter().map(|g| &g.values[f]))
                        .any(|o| !o.is_string() && !o.is_null() && value_text(o) == text);
                match v.is_string() && taken {
                    true => format!("\"{text}\""),
                    false => text,
                }
            }
        });
        rows.push(row(values.collect(), g.count, &g.counts));
    }
    let mut all = vec![String::new(); by.len()];
    all[0] = "in all".to_string();
    rows.push(row(all, count, counts));
    let which = if matching { "the matching" } else { "all" };
    GroupTable {
        title: format!("{which} {noun}s by {}", by.join(", ")),
        rows,
        fields: by.len(),
        note: overlap.then(|| {
            format!(
                "{noun}s with several values count in the row of each, and once in the last row"
            )
        }),
    }
}

/// The table of the items through `x`; of what a query matches when there is one.
fn through_table(by: &[String], x: &Through) -> GroupTable {
    let of = match &x.matching {
        Some(m) => (m.count, &m.counts, true),
        None => (x.item_count(), &x.counts, false),
    };
    let words = Status::ALL.map(|st| (st, st.word()));
    group_table(by, "item", &x.groups, x.groups_overlap, of, &words)
}

/// The table of the targets of a type that goes through no link.
fn target_table(by: &[String], t: &TypeSection) -> GroupTable {
    let of = match &t.matching {
        Some(m) => (m.count, &m.counts, true),
        None => (t.target_count(), &t.counts, false),
    };
    let words = Verdict::ALL.map(|v| (v, v.word()));
    group_table(by, "target", &t.groups, t.groups_overlap, of, &words)
}

/// The runs a result is expected in, a table for each source type that names them: the
/// targets of each run by what their events there say, those out of its scope, and whether no
/// file of it was given.
fn run_tables(t: &TypeSection) -> Vec<GroupTable> {
    (t.runs.chunk_by(|a, b| a.source_type == b.source_type))
        .map(|runs| {
            let several = runs.len() < t.runs.len();
            let of = if several {
                format!(" of {}", runs[0].source_type)
            } else {
                String::new()
            };
            let absent = runs.iter().any(|r| r.sources.is_empty());
            let words: Vec<Verdict> = (Verdict::ALL.into_iter())
                .filter(|v| runs.iter().any(|r| r.counts.contains_key(v)))
                .collect();
            let excused = runs.iter().any(|r| r.out_of_scope > 0);
            // The words stand in the order of the statuses: out of scope before pass.
            let at = words.iter().position(|v| *v == Verdict::Pass);
            let at = at.unwrap_or(words.len());
            let row = |r: &RunRow| {
                let mut cells: Vec<String> =
                    r.by.iter().map(|f| value_text(&r.fields[f])).collect();
                if absent {
                    cells.push(
                        if r.sources.is_empty() {
                            "no source"
                        } else {
                            ""
                        }
                        .to_string(),
                    );
                }
                let number = |n: usize| match n {
                    0 => "-".to_string(),
                    n => n.to_string(),
                };
                let mut counts: Vec<String> = (words.iter())
                    .map(|v| number(r.counts.get(v).copied().unwrap_or(0)))
                    .collect();
                if excused {
                    counts.insert(at, number(r.out_of_scope));
                }
                cells.extend(counts);
                cells.push((r.counts.values().sum::<usize>() + r.out_of_scope).to_string());
                cells
            };
            let mut head = runs[0].by.clone();
            head.extend(absent.then(String::new));
            let mut counts: Vec<String> = words.iter().map(|v| v.word().to_string()).collect();
            if excused {
                counts.insert(at, Status::OutOfScope.word().to_string());
            }
            head.extend(counts);
            head.push("in all".to_string());
            GroupTable {
                title: format!("runs{of} by {}", runs[0].by.join(", ")),
                fields: runs[0].by.len() + usize::from(absent),
                rows: std::iter::once(head).chain(runs.iter().map(row)).collect(),
                note: None,
            }
        })
        .collect()
}

/// The runs a result of `t` is expected in, for a report.
pub fn run_groups(t: &TypeSection, cell: impl Fn(&str) -> String + Copy) -> String {
    run_tables(t).iter().map(|r| r.markdown(cell)).collect()
}

/// The expected run that source `k` of the section is of, by name.
pub fn run_of(t: &TypeSection, k: usize) -> Option<&str> {
    (t.runs.iter())
        .find(|r| r.sources.contains(&k))
        .map(|r| r.name.as_str())
}

impl GroupTable {
    /// Aligned, the fields to the left and the numbers to the right.
    fn text(&self, s: &Styles, indent: &str, out: &mut String) {
        out.push_str(&format!("{indent}{}:\n", self.title));
        let widths: Vec<usize> = (0..self.rows[0].len())
            .map(|c| {
                let cells = self.rows.iter().map(|r| r[c].chars().count());
                cells.max().unwrap_or(0)
            })
            .collect();
        for r in &self.rows {
            let cells: Vec<String> = (r.iter().zip(&widths).enumerate())
                .map(|(c, (cell, &w))| match c < self.fields {
                    true => format!("{cell:<w$}"),
                    false => format!("{cell:>w$}"),
                })
                .collect();
            out.push_str(&format!("{indent}  {}\n", cells.join("  ")));
        }
        if let Some(n) = &self.note {
            out.push_str(&format!("{indent}  {}\n", s.dim(n)));
        }
    }

    /// As a Markdown table, `cell` escaping what it holds.
    fn markdown(&self, cell: impl Fn(&str) -> String) -> String {
        let line = |r: &[String]| {
            let cells: Vec<String> = r.iter().map(|c| cell(c)).collect();
            format!("| {} |\n", cells.join(" | "))
        };
        let rule: String = (0..self.rows[0].len())
            .map(|c| if c < self.fields { "---|" } else { "---:|" })
            .collect();
        let mut title = self.title.clone();
        title[..1].make_ascii_uppercase();
        let mut out = format!("{}:\n\n{}|{rule}\n", cell(&title), line(&self.rows[0]));
        self.rows[1..].iter().for_each(|r| out.push_str(&line(r)));
        if let Some(n) = &self.note {
            let mut n = n.clone();
            n[..1].make_ascii_uppercase();
            out.push_str(&format!("\n{n}.\n"));
        }
        out + "\n"
    }
}

/// The items through `x` per value of `by`, for a report.
pub fn through_groups(by: &[String], x: &Through, cell: impl Fn(&str) -> String) -> String {
    through_table(by, x).markdown(cell)
}

/// The targets of `t` per value of `by`, for a report.
pub fn target_groups(by: &[String], t: &TypeSection, cell: impl Fn(&str) -> String) -> String {
    target_table(by, t).markdown(cell)
}

/// What a source holds of the section's type: "3 events on 2 targets".
pub fn source_counts(src: &SourceRow) -> String {
    format!(
        "{} on {}",
        count_of(src.events, "event"),
        count_of(src.targets, "target")
    )
}

/// The targets without an event: "4 without a result, 1 of them linked to nothing: T-4".
fn without_result(t: &TypeSection) -> Option<String> {
    let w = t.without_result.as_ref()?;
    let names: Vec<String> = w.unlinked.iter().map(qualified).collect();
    Some(match names.len() {
        0 => format!("{} without a result", w.count),
        n if n == w.count => format!(
            "{n} without a result, linked to nothing: {}",
            first_names(&names)
        ),
        n => format!(
            "{} without a result, {n} of them linked to nothing: {}",
            w.count,
            first_names(&names)
        ),
    })
}

/// The counts of a section in one line: its targets per outcome (or in all) and those
/// without a result, then its items per status through each link.
pub fn section_counts(t: &TypeSection) -> String {
    let items: Vec<_> = (t.through.iter())
        .map(|x| (x.link.as_str(), x.item_count(), &x.counts))
        .collect();
    counts_text(
        (t.target_count(), &t.counts),
        without_result(t),
        &items,
        false,
    )
}

/// Targets, then the items through each link, each with how many per outcome or status;
/// `view`: of a filtered output, where the items out of scope are not listed.
fn counts_text(
    (targets, outcomes): (usize, &Counts<Verdict>),
    without: Option<String>,
    items: &[(&str, usize, &Counts<Status>)],
    view: bool,
) -> String {
    let per: Vec<String> = (outcomes.iter())
        .map(|(v, n)| format!("{n} {}", v.word()))
        .collect();
    let mut parts = vec![match per.is_empty() {
        true => count_of(targets, "target"),
        false => format!("{}: {}", count_of(targets, "target"), per.join(", ")),
    }];
    parts.extend(without);
    for (link, count, counts) in items {
        let per: Vec<String> = (Status::ALL.iter())
            .filter_map(|st| counts.get(st).map(|n| (st, n)))
            .map(|(st, n)| match view && *st == Status::OutOfScope {
                true => format!("{n} {} (not listed)", st.word()),
                false => format!("{n} {}", st.word()),
            })
            .collect();
        parts.push(format!(
            "{} through {link}: {}",
            count_of(*count, "item"),
            if per.is_empty() {
                "none".to_string()
            } else {
                per.join(", ")
            }
        ));
    }
    parts.join("; ")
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
        .map(|(x, m)| (x.link.as_str(), m.count, &m.counts))
        .collect();
    let others: Vec<_> = (through.iter())
        .map(|(x, m)| (x, x.item_count() - m.count, rest(&x.counts, &m.counts)))
        .collect();
    let others: Vec<_> = (others.iter())
        .map(|(x, n, c)| (x.link.as_str(), *n, c))
        .collect();
    let targets = (t.target_count() - m.count, &rest(&t.counts, &m.counts));
    Some([
        format!(
            "matching: {}",
            counts_text((m.count, &m.counts), None, &matching, true)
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
            let used = head.chars().count() + 4 + place.chars().count() + held.chars().count();
            out.push_str(&format!(
                "{head}{}  {}  {held}\n",
                fit(&fields_text(&src.fields, None), used),
                s.dim(&place)
            ));
        }
    }
    for r in run_tables(t) {
        r.text(s, "  ", out);
    }
    if !by.is_empty() && t.through.is_empty() {
        target_table(by, t).text(s, "  ", out);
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
            let rest = fit(
                &fields_text(&e.fields, by),
                head + 2 + place.chars().count(),
            );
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
            through_table(by, x).text(s, "    ", out);
        }
        for i in &x.items {
            let from: Vec<String> = (i.targets.iter())
                .map(|l| linking_words(l, &l.name))
                .collect();
            let from = if from.is_empty() {
                String::new()
            } else {
                format!("← {}", from.join(", "))
            };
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
}

/// What stands below an item in [`tyr_core::api::events::open`]'s rows, as parts of one line:
/// "T-1, T-2 partly (missing in bench-2 pro)", those of one outcome and reason together. A
/// failed one is always named.
pub fn below_words(rows: &[&OpenRow], cell: impl Fn(&str) -> String) -> Vec<String> {
    let mut groups: Vec<(&str, &str, Vec<String>)> = Vec::new();
    for r in rows {
        let at = (groups.iter_mut()).find(|g| g.0 == r.word && g.1 == r.text);
        match at {
            Some(g) => g.2.push(cell(&r.name)),
            None => groups.push((&r.word, &r.text, vec![cell(&r.name)])),
        }
    }
    (groups.into_iter())
        .map(|(word, text, names)| {
            let names = match word == Verdict::Fail.word() {
                true => names.join(", "),
                false => first_names(&names),
            };
            match cell(text).as_str() {
                "" => format!("{names} {word}"),
                text => format!("{names} {word} ({text})"),
            }
        })
        .collect()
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

/// The rows of [`tyr_core::api::events::open`] for a report: a line for each item, file and
/// rule, with the targets that keep an item from passing, the first 50 and how many more, but
/// each group with its count; `below`: whether the report lists every item further down.
pub fn open_markdown(
    rows: &[OpenRow],
    below: bool,
    cell: impl Fn(&str) -> String,
    title: impl Fn(&str) -> String,
) -> String {
    const SHOWN: usize = 50;
    let place = match below {
        true => "below",
        false => "in the section `events`",
    };
    let mut out = String::new();
    let mut shown = 0;
    let mut k = 0;
    while let Some(group) = rows.get(k) {
        let held = &rows[k + 1..];
        let held = &held[..held.iter().take_while(|r| r.level > 0).count()];
        k += 1 + held.len();
        // Its items, or its targets where it has none, each with what stands below it.
        let top = held.first().map_or(1, |r| r.level);
        let lines: Vec<&[OpenRow]> = (held.chunk_by(|_, r| r.level > top)).collect();
        // What the model excuses is a rule each, not an item: never left out.
        let n = match group.word == EXCUSED {
            true => lines.len(),
            false => lines.len().min(SHOWN - shown),
        };
        if group.word != EXCUSED {
            shown += n;
        }
        let of = match group.title.is_empty() {
            true => String::new(),
            false => format!(", {}", cell(&group.title)),
        };
        // A target without a result is in no table of the report: each is named here.
        let nowhere = |l: &&[OpenRow]| l[0].level == 2 && l[0].word == Verdict::None.word();
        let all_left = match (n, lines.len()) {
            (0, 1..) if !lines.iter().any(nowhere) => format!(": {place}"),
            _ => String::new(),
        };
        out.push_str(&format!(
            "- {} ({}){of}{all_left}\n",
            group.word, group.text
        ));
        let (first, later) = lines.split_at(n);
        let later: Vec<&[OpenRow]> = later.iter().copied().filter(nowhere).collect();
        let named = n + later.len();
        for line in first.iter().chain(&later) {
            let (r, held) = (&line[0], &line[1..]);
            let held: Vec<&OpenRow> = held.iter().filter(|r| r.level == 2).collect();
            // Here no result stands above: the section of the event type has them.
            let mut words = below_words(&held, |t| {
                let why = t.strip_suffix(RESULTS_ABOVE).unwrap_or(t);
                cell(why.strip_suffix("; ").unwrap_or(why))
            });
            let from = if words.is_empty() { "" } else { "← " };
            words.extend((!r.text.is_empty()).then(|| cell(&r.text)));
            let words = words.join("; ");
            let words = match (words.is_empty(), r.file.is_empty(), from) {
                (true, ..) => words,
                (_, false, _) => format!(": {words}"),
                (_, true, "") => format!(" ({words})"),
                (_, true, from) => format!(" {from}{words}"),
            };
            let (name, what) = match r.file.is_empty() {
                true => (cell(&r.name), title(&r.title)),
                false => (cell(&format!("{}:{}", r.file, r.line)), cell(&r.name)),
            };
            // A target says its outcome beside its name, as in the text of `events`.
            let outcome = if r.level == 2 { &r.word } else { "" };
            let what: String = [outcome, &what]
                .into_iter()
                .filter(|w| !w.is_empty())
                .map(|w| format!(" {w}"))
                .collect();
            out.push_str(&format!("  - **{name}**{what}{words}\n"));
        }
        if named > 0 && named < lines.len() {
            out.push_str(&format!("  - and {} more, {place}\n", lines.len() - named));
        }
    }
    out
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
        r.text(s, "  ", out);
    }
    for x in &t.through {
        if let Some(line) = tyr_core::api::coverage::may_be_in_line(&x.may_be_in) {
            out.push_str(&format!("  through {}: {}\n", x.link, s.warn(&line)));
        }
    }
    totals_text(s, t, out);
}

/// The version a run is judged at, and the version of each other project then: "judged at v0.9
/// (2ab7576c0d1e): its requirements, tests and model; demo/lib at 0427f7fd3b1c (version v2.0)".
fn judged_line(h: &VersionInfo) -> String {
    let short = |c: &str| c.get(..12).unwrap_or(c).to_string();
    let commit = (h.commit.as_deref()).map_or(String::new(), |c| format!(" ({})", short(c)));
    let others: String = (h.externals.iter())
        .map(|e| match (&e.commit, &e.version) {
            (Some(c), Some(v)) => format!("; {} at {} ({})", e.id, short(c), v.words()),
            (Some(c), None) => format!("; {} at {}", e.id, short(c)),
            (None, _) => format!("; {}: version then not known", e.id),
        })
        .collect();
    let what = "its requirements, tests and model";
    format!("judged at {}{commit}: {what}{others}", h.rev)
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
        let said_first = matches!(overall, Overall::NotAllPass | Overall::NoEvents);
        let status = match overall {
            Overall::Ok => s.ok(overall.word()),
            Overall::Failed => s.err(overall.word()),
            Overall::NotAllPass | Overall::NoEvents => s.warn(overall.word()),
        };
        let not_pass = self.strict && !self.all_pass;
        out.push_str(&format!(
            "{status}: {} in {}; {}, {}{}{}{}\n",
            count_of(self.event_count(), "event"),
            count_of(self.files.len(), "file"),
            count_of(self.errors, "error"),
            count_of(self.warnings, "warning"),
            match (not_pass, self.query.is_some() && self.matching_pass()) {
                (false, true) if said_first => "; all that match pass, --strict fails on the rest",
                (false, _) if said_first => "; --strict fails on it",
                (false, _) => "",
                (true, false) => "; not all pass",
                (true, true) => "; not all pass, though all that match do",
            },
            if self.query.is_some() {
                "; filtered, judged as a whole"
            } else {
                ""
            },
            (self.head.as_ref()).map_or(String::new(), |h| format!("; judged at {}", h.rev)),
        ));
        out
    }
}
