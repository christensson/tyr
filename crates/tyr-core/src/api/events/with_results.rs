//! What texts say of the fields of a run's files (ADR 0073): only those that the model names with
//! `with_results` stand beside a result, so that no tester's name gets there by itself; and what
//! each source is called, which never is the same for two.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde_json::Value;

use super::{RunRow, SourceRow};
use crate::graph::value_text;
use crate::model::{FieldDef, FieldKind, Model};

/// What texts say of a source.
#[derive(Debug, Clone, Default)]
pub struct Said {
    /// What to call it beside a result; empty where there is only one.
    pub name: String,
    /// The same without its file: what the fields say of it, which several may share.
    pub(super) run: String,
    /// Its fields beside a result, with the expected run it is of: "2026-12-20, sheet 27".
    pub beside: String,
    /// The same beside `name`, without what that says.
    pub(super) rest: String,
    /// Its fields in the list of sources: those, and what tells it from the others.
    pub listed: String,
    /// How many more fields its tag has in the file.
    pub more: usize,
}

impl Said {
    /// Of a source's tag, before its type is known: every field it has.
    pub(super) fn of_tag(attrs: &[(String, String)]) -> Said {
        let names: BTreeSet<&str> = (attrs.iter())
            .filter(|(n, v)| n != "type" && !v.trim().is_empty())
            .map(|(n, _)| n.as_str())
            .collect();
        Said {
            more: names.len(),
            ..Said::default()
        }
    }

    /// "3 more fields in the file": so that nobody takes them for lost.
    pub fn more_words(&self) -> String {
        let more = if self.listed.is_empty() { "" } else { "more " };
        match self.more {
            0 => String::new(),
            1 => format!("1 {more}field in the file"),
            n => format!("{n} {more}fields in the file"),
        }
    }
}

/// A value of several lines on one.
pub(super) fn one_line(v: &str) -> String {
    v.replace("\r\n", "⏎").replace(['\n', '\r'], "⏎")
}

/// "2026-12-20", "sheet 27": a day by itself, any other value after its field's label or name.
fn words(f: &FieldDef, value: &str) -> String {
    let b = value.as_bytes();
    let day = b.len() >= 10
        && (b[..10].iter().enumerate()).all(|(k, c)| match k {
            4 | 7 => *c == b'-',
            _ => c.is_ascii_digit(),
        })
        && !b.get(10).is_some_and(u8::is_ascii_digit);
    match day {
        true => value.to_string(),
        false => format!("{} {value}", f.label.as_deref().unwrap_or(&f.name)),
    }
}

/// A value as part of a run's name: one that reads by itself as it is, "bench-1", any other with
/// its field's name, "sheet 27", "full true".
fn name_words(f: &FieldDef, value: &str) -> String {
    let reads = value.chars().any(char::is_alphabetic) && !matches!(f.kind, FieldKind::Bool);
    match reads {
        true => value.to_string(),
        false => words(f, value),
    }
}

/// The values of the fields of `defs` that `which` takes, in the model's order, in words.
fn said(
    defs: &[FieldDef],
    fields: &BTreeMap<String, Value>,
    which: impl Fn(&FieldDef) -> bool,
) -> String {
    let all: Vec<String> = (defs.iter().filter(|f| which(f)))
        .filter_map(|f| Some(words(f, &one_line(&value_text(fields.get(&f.name)?)))))
        .collect();
    all.join(", ")
}

/// What stands of an event beside its outcome, which the field `by` gives.
pub(super) fn event_words(
    defs: &[FieldDef],
    fields: &BTreeMap<String, Value>,
    by: Option<&str>,
) -> String {
    said(defs, fields, |f| f.with_results && Some(&*f.name) != by)
}

/// Say of each of a section's sources what it is called and what stands beside it: the expected
/// run it is of, then the fields that tell it from the others of its type and run, at most
/// three, but for the commit. Only fields the model means for it (`with_results`, `expect_each`)
/// and numbers and yes or no, which name nobody; where they are not enough, its file, its line.
pub(super) fn name_sources(model: &Model, runs: &[RunRow], sources: &mut [SourceRow]) {
    const FIELDS: usize = 3;
    let mut run_of: Vec<Option<usize>> = vec![None; sources.len()];
    for (n, r) in runs.iter().enumerate() {
        r.sources.iter().for_each(|&k| run_of[k] = Some(n));
    }
    let mut groups: BTreeMap<(&str, Option<usize>), Vec<usize>> = BTreeMap::new();
    for (k, s) in sources.iter().enumerate() {
        let group = (s.source_type.as_str(), run_of[k]);
        groups.entry(group).or_default().push(k);
    }
    let types: HashSet<&str> = groups.keys().map(|g| g.0).collect();
    let mut out: Vec<Said> = vec![Said::default(); sources.len()];
    for ((ty, run), of) in &groups {
        let def = model.event_source(ty);
        let defs: &[FieldDef] = def.map_or(&[], |d| &d.fields);
        let is_commit = |f: &FieldDef| def.is_some_and(|d| d.commit.as_ref() == Some(&f.name));
        let of_run = |f: &FieldDef| def.is_some_and(|d| d.expect_each.contains(&f.name));
        let tells = |f: &&FieldDef| {
            let free = matches!(f.kind, FieldKind::Int { .. } | FieldKind::Bool);
            !is_commit(f) && (f.with_results || of_run(f) || free)
        };
        // A field that parts no two sources that those before it leave together says nothing.
        let mut parts: Vec<Vec<String>> = vec![Vec::new(); of.len()];
        let mut used: Vec<&str> = Vec::new();
        // Of these, those a name holds only the start of.
        let mut cut: HashSet<&str> = HashSet::new();
        let apart = |parts: &[Vec<String>]| parts.iter().collect::<HashSet<_>>().len();
        // Those meant for it first: a number can be a tester's too, so only where it is needed.
        let (meant, free): (Vec<&FieldDef>, Vec<&FieldDef>) =
            (defs.iter().filter(tells)).partition(|f| f.with_results || of_run(f));
        for f in meant.into_iter().chain(free) {
            if used.len() == FIELDS || apart(&parts) == of.len() {
                break;
            }
            let mut with = parts.clone();
            for (p, &k) in with.iter_mut().zip(of) {
                let v = sources[k].fields.get(&f.name).map(value_text);
                p.push(v.map_or(String::new(), |v| name_words(f, &short(&one_line(&v)))));
            }
            if apart(&with) > apart(&parts) {
                parts = with;
                used.push(&f.name);
                let value = |k: usize| sources[k].fields.get(&f.name).map(value_text);
                if of.iter().filter_map(|&k| value(k)).any(|v| is_cut(&v)) {
                    cut.insert(&f.name);
                }
            }
        }
        for (p, &k) in parts.iter().zip(of) {
            let run = run.map(|r| runs[r].name.as_str());
            let mut name: Vec<&str> = (run.into_iter())
                .chain(p.iter().map(String::as_str))
                .filter(|v| !v.is_empty())
                .collect();
            if name.is_empty() && types.len() > 1 {
                name.push(ty);
            }
            let has = &sources[k].fields;
            let in_run = |f: &FieldDef| run.is_some() && of_run(f);
            let named = |f: &FieldDef| used.contains(&f.name.as_str());
            let listed = |f: &FieldDef| f.with_results || of_run(f) || is_commit(f) || named(f);
            let shown = (defs.iter())
                .filter(|f| listed(f) && has.contains_key(&f.name))
                .count();
            let name = name.join(", ");
            out[k] = Said {
                run: name.clone(),
                name,
                beside: said(defs, has, |f| f.with_results && !in_run(f)),
                rest: said(defs, has, |f| {
                    f.with_results && !in_run(f) && (!named(f) || cut.contains(&*f.name))
                }),
                listed: said(defs, has, listed),
                more: sources[k].said.more.saturating_sub(shown),
            };
        }
    }
    told_apart(&mut out, sources);
    for (s, said) in sources.iter_mut().zip(out) {
        s.said = said;
    }
}

/// Add to the names that several sources have, or that say nothing beside others, the source's
/// file, then its line, then its number.
fn told_apart(out: &mut [Said], sources: &[SourceRow]) {
    let taken = |out: &[Said]| -> Vec<bool> {
        let mut n: HashMap<&str, usize> = HashMap::new();
        out.iter().for_each(|s| *n.entry(&s.name).or_default() += 1);
        (out.iter())
            .map(|s| out.len() > 1 && (s.name.is_empty() || n[s.name.as_str()] > 1))
            .collect()
    };
    let add = |said: &mut Said, more: String| {
        if !said.name.is_empty() {
            said.name.push_str(", ");
        }
        said.name.push_str(&more);
    };
    let files: BTreeSet<&str> = sources.iter().map(|s| s.file.as_str()).collect();
    let last = |f: &str| match Path::new(f).file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => f.to_string(),
    };
    let mut lasts: HashMap<String, usize> = HashMap::new();
    for f in files {
        *lasts.entry(last(f)).or_default() += 1;
    }
    let file = |k: usize| {
        let name = last(&sources[k].file);
        match lasts[&name] {
            1 => name,
            // The whole one: cut, two could read the same.
            _ => sources[k].file.clone(),
        }
    };
    let steps: [&dyn Fn(usize) -> String; 3] =
        [&file, &|k| format!("line {}", sources[k].line), &|k| {
            format!("source {}", k + 1)
        }];
    for step in steps {
        for (k, taken) in taken(out).into_iter().enumerate() {
            if taken {
                add(&mut out[k], step(k));
            }
        }
    }
}

const LONGEST: usize = 40;

/// Whether `v` stands in a name only in part.
fn is_cut(v: &str) -> bool {
    one_line(v).chars().count() > LONGEST
}

/// A value cut to a length that still names a run.
fn short(v: &str) -> String {
    match is_cut(v) {
        true => v.chars().take(LONGEST - 1).chain(['…']).collect(),
        false => v.to_string(),
    }
}

#[cfg(test)]
mod tests;
