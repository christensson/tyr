//! The tables of counts in `tyr events` and in a report's run: per value of the `group_by`
//! fields, and per run that a result is expected in.

use super::words::Counts;
use super::{CountGroup, RunRow, Status, Through, TypeSection, Verdict};
use crate::graph::value_text;
use std::collections::HashSet;

/// Counts per value of the `group_by` fields as rows of cells: the names of the columns, a
/// row per group (`-` for none) and one for all, which counts each item once. The columns
/// are the fields, then `words` of the outcomes or statuses there are, then how many.
pub struct GroupTable {
    /// What is counted: "the 4 matching items by safety".
    pub title: String,
    pub rows: Vec<Vec<String>>,
    /// How many columns the fields take.
    pub fields: usize,
    /// Why the rows add up to more than the last.
    pub note: Option<String>,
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
    // Per field, the values that are no text: looked up, not searched in every row.
    let others: Vec<HashSet<String>> = (by.iter())
        .map(|f| {
            (groups.iter().map(|g| &g.values[f]))
                .filter(|o| !o.is_string() && !o.is_null())
                .map(value_text)
                .collect()
        })
        .collect();
    for g in groups {
        #[cfg(test)]
        crate::growth::step();
        let values = by
            .iter()
            .zip(&others)
            .map(|(f, others)| match &g.values[f] {
                serde_json::Value::Null => "no value".to_string(),
                v => {
                    let text = value_text(v).replace(['\r', '\n'], " ");
                    // A text that reads as a row of another kind is quoted.
                    let taken =
                        ["no value", "in all"].contains(&text.as_str()) || others.contains(&text);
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
pub fn through_table(by: &[String], x: &Through) -> GroupTable {
    let of = match &x.matching {
        Some(m) => (m.count, &m.counts, true),
        None => (x.item_count(), &x.counts, false),
    };
    let words = Status::ALL.map(|st| (st, st.word()));
    group_table(by, "item", &x.groups, x.groups_overlap, of, &words)
}

/// The table of the targets of a type that goes through no link.
pub fn target_table(by: &[String], t: &TypeSection) -> GroupTable {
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
pub fn run_tables(t: &TypeSection) -> Vec<GroupTable> {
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

/// The expected run that source `k` of the section is of, by name.
pub fn run_of(t: &TypeSection, k: usize) -> Option<&str> {
    (t.runs.iter())
        .find(|r| r.sources.contains(&k))
        .map(|r| r.name.as_str())
}
