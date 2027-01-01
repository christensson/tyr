//! What a run leaves open, and why: what a reader asks first. One flat list for every front
//! end, so that none decides an order or a word of its own: `tyr events --summary`, the first
//! section of a report and both UIs draw its rows line by line.

use std::collections::{BTreeMap, HashMap, HashSet};

use super::words::{first_names, linking_reasons, no_link_words, qualified, target_reasons};
use super::{EventRow, EventsResult, Linking, Status, TargetRow, TypeSection, Verdict, letter};
use crate::api::Workspace;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::value_text;

/// A row of [`open`]. Fields that say nothing for a row are empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenRow {
    /// 0: a group, with its count in `text`; 1: an item (or a file, or a rule); 2: a target;
    /// 3: one of its results.
    pub level: u8,
    /// The group's name, the target's outcome, or the result's with the value that gave it.
    pub word: String,
    /// The item's id.
    pub id: String,
    /// The id of the project the item is of, when it is another one: two projects may hold an
    /// item of one id.
    pub project: Option<String>,
    /// The item's name, or the run of the result or the file.
    pub name: String,
    pub title: String,
    /// Why it is open, or what else there is to say of it.
    pub text: String,
    pub file: String,
    pub line: usize,
}

/// The group of files with an error: none of its counts is to be trusted.
const NOT_RELIED_ON: &str = "cannot be relied on";
/// The targets that do not pass and that no item in the groups before names.
pub(crate) const TARGETS: &str = "targets that do not pass";
pub(crate) const OTHER_TARGETS: &str = "other targets that do not pass";
/// The last group, which is not open: the model's rules that excuse something.
pub const EXCUSED: &str = "excused by the model's rules";

/// Of a target whose results stand at an item before, the last of its reasons.
pub const RESULTS_ABOVE: &str = "results above";

/// What the run of `r` leaves open, the worst first, then what the model excuses: files that
/// cannot be relied on, the items of each status that `--strict` does not accept, with the
/// targets that keep them from passing and the results of those that failed or are not
/// concluded, and the targets that do not pass and link to none of these. Whatever does not
/// pass is in one group; what passes is only counted.
pub fn open(ws: &Workspace, r: &EventsResult) -> Vec<OpenRow> {
    let sections: Vec<Section> = r.types.iter().map(|t| Section::new(ws, t)).collect();
    let mut out = Vec::new();
    files(r, &sections, &mut out);
    // Which of several sections, or links of one, a group is of.
    let several = r.types.len() > 1;
    let of = |t: &TypeSection, link: Option<&str>| match (several, link) {
        (_, Some(l)) if t.through.len() > 1 => format!("{} through {l}", t.label),
        (true, _) => t.label.clone(),
        _ => String::new(),
    };
    // A target's results stand once, at the first item it keeps from passing.
    let mut shown: HashSet<(usize, Key)> = HashSet::new();
    let mut named: HashSet<(usize, Key)> = HashSet::new();
    for status in Status::ALL.into_iter().filter(|s| !s.accepted()) {
        for (k, (s, t)) in sections.iter().zip(&r.types).enumerate() {
            for x in &t.through {
                let items: Vec<_> = x.items.iter().filter(|i| i.status == status).collect();
                if items.is_empty() {
                    continue;
                }
                out.push(OpenRow {
                    word: status.word().to_string(),
                    title: of(t, Some(&x.link)),
                    text: items.len().to_string(),
                    ..OpenRow::default()
                });
                for i in items {
                    let (open, rest): (Vec<&Linking>, Vec<&Linking>) =
                        i.targets.iter().partition(|l| {
                            l.out_of_scope.is_none() && (l.outcome != Verdict::Pass || l.outdated())
                        });
                    out.push(OpenRow {
                        level: 1,
                        id: i.item.id.clone(),
                        project: i.item.project.clone(),
                        name: qualified(&i.item),
                        title: i.item.title.clone(),
                        text: rest_words(&rest, !open.is_empty()),
                        ..OpenRow::default()
                    });
                    for l in open {
                        let target = (k, key(&l.name, &l.id));
                        let title = || {
                            let of = ws.summary_ref(l.at);
                            (of.project, of.title)
                        };
                        if s.target(t, l, title, shown.contains(&target), &mut out) {
                            shown.insert(target.clone());
                        }
                        named.insert(target);
                    }
                }
            }
        }
    }
    let items = out.iter().any(|r| r.level == 1 && !r.id.is_empty());
    for (k, (s, t)) in sections.iter().zip(&r.types).enumerate() {
        let left: Vec<&TargetRow> = (t.targets.iter())
            .filter(|t| t.outcome.is_some_and(|v| v != Verdict::Pass))
            .filter(|t| !named.contains(&(k, key(&qualified(&t.item), &t.item.id))))
            .collect();
        // Where a result is expected in each run, one that links to nothing is missed too; a
        // query looks at part of the run, and the counts of the whole name them.
        let without = (t.without_result.iter())
            .filter(|_| !t.runs.is_empty() && t.matching.is_none())
            .flat_map(|w| &w.unlinked);
        let without: Vec<_> = without.collect();
        if left.is_empty() && without.is_empty() {
            continue;
        }
        out.push(OpenRow {
            word: if items { OTHER_TARGETS } else { TARGETS }.to_string(),
            title: of(t, None),
            text: (left.len() + without.len()).to_string(),
            ..OpenRow::default()
        });
        for row in left {
            s.results(
                t,
                row,
                row.outcome,
                target_reasons(row),
                List::Open,
                &mut out,
            );
        }
        out.extend(without.into_iter().map(|i| OpenRow {
            level: 2,
            word: Verdict::None.word().to_string(),
            id: i.id.clone(),
            project: i.project.clone(),
            name: qualified(i),
            title: i.title.clone(),
            text: no_link_words(t.outcome.iter().flat_map(|o| &o.through)),
            ..OpenRow::default()
        }));
    }
    for t in &r.types {
        excused(t, of(t, None), &mut out);
    }
    out
}

/// The files with an error, each with what is wrong there: an event of it may count for
/// nothing, or a failure be missing. The errors themselves are the diagnostics.
fn files(r: &EventsResult, sections: &[Section], out: &mut Vec<OpenRow>) {
    let mut by_file: BTreeMap<&str, Vec<&Diagnostic>> = BTreeMap::new();
    for d in r
        .diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
    {
        by_file.entry(&d.file).or_default().push(d);
    }
    let found: Vec<(&str, Vec<&Diagnostic>)> = (r.files.iter())
        .filter_map(|f| by_file.remove_entry(f.file.as_str()))
        .collect();
    if found.is_empty() {
        return;
    }
    out.push(OpenRow {
        word: NOT_RELIED_ON.to_string(),
        text: found.len().to_string(),
        ..OpenRow::default()
    });
    for (file, errors) in found {
        let has = |c: Code| errors.iter().any(|d| d.code == c);
        let mut why = Vec::new();
        if has(Code::EventSourceUnclosed) {
            why.push("cut short, no closing tag".to_string());
        }
        if has(Code::NotUtf8) {
            why.push("not read".to_string());
        }
        let mut codes: Vec<String> = errors.iter().map(|d| d.code.to_string()).collect();
        codes.sort();
        codes.dedup();
        why.push(format!(
            "{} error{}: {}",
            errors.len(),
            if errors.len() == 1 { "" } else { "s" },
            codes.join(", ")
        ));
        // The runs in it, as far as they can be told.
        let mut runs: Vec<String> = Vec::new();
        for (s, t) in sections.iter().zip(&r.types) {
            for (src, run) in t.sources.iter().zip(&s.runs) {
                if src.file == file && !run.is_empty() && !runs.contains(run) {
                    runs.push(run.clone());
                }
            }
        }
        out.push(OpenRow {
            level: 1,
            name: first_names(&runs),
            text: why.join("; "),
            file: file.to_string(),
            line: errors[0].line,
            ..OpenRow::default()
        });
    }
}

/// The targets of an item that are not listed, counted.
fn rest_words(rest: &[&Linking], beside: bool) -> String {
    let excused = rest.iter().filter(|l| l.out_of_scope.is_some()).count();
    let mut words = Vec::new();
    let passed = rest.len() - excused;
    if passed > 0 {
        words.push(match (beside, passed) {
            (true, 1) => "1 other passes".to_string(),
            (true, n) => format!("{n} others pass"),
            (false, n) => format!("{n} pass"),
        });
    }
    if excused > 0 {
        words.push(format!("{excused} out of scope"));
    }
    words.join(", ")
}

/// The rules that put something out of scope or that a warning names, and the exceptions of the
/// links, a row each with its letter, its reason and how many items it excuses.
fn excused(t: &TypeSection, title: String, out: &mut Vec<OpenRow>) {
    let count = |n: usize| format!("{n} item{}", if n == 1 { "" } else { "s" });
    let mut rows: Vec<OpenRow> = (t.out_of_scope.iter().enumerate())
        .filter(|(_, r)| r.items_out > 0 || r.warned)
        .map(|(k, r)| {
            (
                letter(k),
                &r.reason,
                format!("{} out of scope", count(r.items_out)),
            )
        })
        .chain((t.through.iter()).flat_map(|x| {
            (x.exceptions.iter().enumerate())
                .filter(|(_, e)| e.count > 0)
                .map(|(k, e)| {
                    let needs = if e.count == 1 { "needs" } else { "need" };
                    let what = format!("{} {needs} no {} link", count(e.count), x.link);
                    (letter(k), &e.reason, what)
                })
        }))
        .map(|(letter, reason, text)| OpenRow {
            level: 1,
            name: format!("({letter})"),
            title: reason.clone(),
            text,
            ..OpenRow::default()
        })
        .collect();
    if rows.is_empty() {
        return;
    }
    out.push(OpenRow {
        word: EXCUSED.to_string(),
        title,
        text: rows.len().to_string(),
        ..OpenRow::default()
    });
    out.append(&mut rows);
}

/// A target by its name, which has its project's id when it is another's, and its id: two
/// projects may hold an item of one id.
type Key = (String, String);

fn key(name: &str, id: &str) -> Key {
    (name.to_string(), id.to_string())
}

/// An event type's section, with its targets by name, what its sources are called, and which
/// of them are of one run: the expected run and the commit they name.
pub(super) struct Section {
    /// Where each target is in the section's `targets`.
    targets: HashMap<Key, usize>,
    runs: Vec<String>,
    same: Vec<Option<(usize, String)>>,
}

/// Which results of a target are listed below it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum List {
    /// Those that do not pass.
    Open,
    /// Every one, the worst first.
    All,
}

impl Section {
    pub(super) fn new(ws: &Workspace, t: &TypeSection) -> Section {
        Section {
            targets: (t.targets.iter().enumerate())
                .map(|(k, t)| (key(&qualified(&t.item), &t.item.id), k))
                .collect(),
            runs: run_names(ws, t),
            same: {
                let mut same = vec![None; t.sources.len()];
                for (n, r) in t.runs.iter().enumerate() {
                    let def = ws.project().model.event_source(&r.source_type);
                    let commit = def.and_then(|d| d.commit.as_ref());
                    for &k in &r.sources {
                        // Of a run that names no commit it is not known.
                        let c = commit.and_then(|f| t.sources[k].fields.get(f));
                        same[k] = c.map(|c| (n, value_text(c)));
                    }
                }
                same
            },
        }
    }

    /// "on bench-1 pro another one passed": the runs in which a target has a result that failed
    /// and one that passed, on one commit. Which came first tyr does not know. Without expected
    /// runs, what is one run is not known either.
    fn also_passed(&self, t: &TargetRow) -> Option<String> {
        let of = |v: Verdict| {
            (t.events.iter())
                .filter(move |e| e.outcome == Some(v))
                .filter_map(|e| Some((self.same[e.source?].as_ref()?, e.source?)))
        };
        let passed: HashSet<_> = of(Verdict::Pass).map(|(run, _)| run).collect();
        let mut names: Vec<String> = Vec::new();
        for (_, k) in of(Verdict::Fail).filter(|(run, _)| passed.contains(run)) {
            if !names.contains(&self.runs[k]) {
                names.push(self.runs[k].clone());
            }
        }
        (!names.is_empty()).then(|| format!("on {} another one passed", first_names(&names)))
    }

    /// The target `l` links from, where the run has a result of it.
    pub(super) fn row<'t>(&self, t: &'t TypeSection, l: &Linking) -> Option<&'t TargetRow> {
        Some(&t.targets[*self.targets.get(&key(&l.name, &l.id))?])
    }

    /// The row of a target that keeps an item from passing, with its results that do not pass
    /// unless they stand `above` already; whether they stand here. `of`: its project and title.
    fn target(
        &self,
        t: &TypeSection,
        l: &Linking,
        of: impl FnOnce() -> (Option<String>, String),
        above: bool,
        out: &mut Vec<OpenRow>,
    ) -> bool {
        // Its own results and not its outcome for this item: one that is only partly may hold
        // a result that is not concluded in a run the item, or the model, does not expect.
        let bad = |e: &EventRow| matches!(e.outcome, Some(Verdict::Fail | Verdict::NotConcluded));
        let row = self.row(t, l).filter(|t| t.events.iter().any(bad));
        let mut why = linking_reasons(l);
        if let Some(row) = row.filter(|_| !above) {
            return self.results(t, row, Some(l.outcome), why, List::Open, out);
        }
        if above {
            why.push(RESULTS_ABOVE.to_string());
        }
        let (project, title) = of();
        out.push(OpenRow {
            level: 2,
            word: l.outcome.word().to_string(),
            id: l.id.clone(),
            project,
            name: l.name.clone(),
            title,
            text: why.join("; "),
            ..OpenRow::default()
        });
        false
    }

    /// A target's row, `outcome` its own or for one item, then the results that `list` says;
    /// whether it has such rows. Of those that are open, counted only: those that pass, and those
    /// with a value that passes in a file with an error, which is named already.
    pub(super) fn results(
        &self,
        section: &TypeSection,
        t: &TargetRow,
        outcome: Option<Verdict>,
        why: Vec<String>,
        list: List,
        out: &mut Vec<OpenRow>,
    ) -> bool {
        let rule = section.outcome.as_ref();
        let value = |e: &EventRow| rule.and_then(|o| e.fields.get(&o.field)).map(value_text);
        let doubted = |e: &EventRow| {
            let passes = |v: String| rule.is_some_and(|o| o.pass.contains(&v));
            e.outcome == Some(Verdict::NotConcluded) && value(e).is_some_and(passes)
        };
        let failed = || (t.events.iter()).filter(|e| e.outcome == Some(Verdict::Fail));
        let not = || {
            (t.events.iter())
                .filter(|e| e.outcome == Some(Verdict::NotConcluded))
                .filter(|e| !doubted(e))
        };
        let in_doubt = t.events.iter().filter(|e| doubted(e)).count();
        let counts = [
            (failed().count(), "failed"),
            (not().count(), "not concluded"),
            (in_doubt, "passed in a file with an error"),
        ];
        // One result says it itself, but for one in doubt, which is not listed.
        let mut text: Vec<String> = Vec::new();
        for (n, said) in counts.into_iter().filter(|(n, _)| *n > 0) {
            match (t.events.len(), text.is_empty()) {
                (1, _) if in_doubt == 1 => text.push(said.to_string()),
                (1, _) => {}
                (all, true) => text.push(format!("{n} of {all} results {said}")),
                (_, false) => text.push(format!("{n} {said}")),
            }
        }
        let mut text: Vec<String> = match text.is_empty() {
            true => Vec::new(),
            false => vec![text.join(", ")],
        };
        text.extend(self.also_passed(t));
        text.extend(why);
        out.push(OpenRow {
            level: 2,
            word: outcome.map_or("", Verdict::word).to_string(),
            id: t.item.id.clone(),
            project: t.item.project.clone(),
            name: qualified(&t.item),
            title: t.item.title.clone(),
            text: text.join("; "),
            ..OpenRow::default()
        });
        let before = out.len();
        let rest = (t.events.iter()).filter(|e| {
            let said = e.outcome.is_some_and(|v| v != Verdict::Pass);
            list == List::All && (doubted(e) || !said)
        });
        for e in failed().chain(not()).chain(rest) {
            let word = e.outcome.map_or("", Verdict::word);
            let fields: Vec<String> = (e.fields.iter())
                .filter(|(f, _)| rule.is_none_or(|o| o.field != **f))
                .map(|(f, v)| format!("{f}={}", one_line(&value_text(v))))
                .collect();
            out.push(OpenRow {
                level: 3,
                word: match value(e) {
                    Some(v) => format!("{word} ({})", one_line(&v)),
                    None => word.to_string(),
                },
                name: match e.source {
                    Some(k) => self.runs[k].clone(),
                    None => "no source".to_string(),
                },
                text: fields.join(" "),
                file: e.file.clone(),
                line: e.line,
                ..OpenRow::default()
            });
        }
        out.len() > before
    }
}

/// A value of several lines on one.
fn one_line(v: &str) -> String {
    v.replace("\r\n", "⏎").replace(['\n', '\r'], "⏎")
}

/// What to call each source of `t`: the run it is of, where the model names the runs a result
/// is expected in; else the values of the fields, in the model's order and but for the commit,
/// that tell the sources of its type apart, at most three.
fn run_names(ws: &Workspace, t: &TypeSection) -> Vec<String> {
    const FIELDS: usize = 3;
    let model = &ws.project().model;
    let mut names = vec![String::new(); t.sources.len()];
    for r in &t.runs {
        r.sources.iter().for_each(|&k| names[k] = r.name.clone());
    }
    let mut types: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, s) in t
        .sources
        .iter()
        .enumerate()
        .filter(|(k, _)| names[*k].is_empty())
    {
        types.entry(&s.source_type).or_default().push(k);
    }
    let one_type = types.len() == 1 && t.runs.is_empty();
    for (ty, of) in &types {
        let value = |k: usize, f: &str| {
            let v = t.sources[k].fields.get(f).map(value_text);
            v.map(|v| short(&one_line(&v))).unwrap_or_default()
        };
        // A field that parts no two sources that those before it leave together says nothing.
        let mut parts: Vec<Vec<String>> = vec![Vec::new(); of.len()];
        let apart = |parts: &[Vec<String>]| parts.iter().collect::<HashSet<_>>().len();
        let def = model.event_source(ty);
        for f in def.iter().flat_map(|d| &d.fields) {
            if def.is_some_and(|d| d.commit.as_ref() == Some(&f.name)) {
                continue;
            }
            let mut with = parts.clone();
            for (p, &k) in with.iter_mut().zip(of) {
                p.push(value(k, &f.name));
            }
            if apart(&with) > apart(&parts) {
                parts = with;
            }
            if parts[0].len() == FIELDS || apart(&parts) == of.len() {
                break;
            }
        }
        for (p, &k) in parts.iter().zip(of) {
            let mut words: Vec<&str> = (p.iter().map(String::as_str))
                .filter(|v| !v.is_empty())
                .collect();
            if words.is_empty() && !one_type {
                words.push(ty);
            }
            names[k] = words.join(" ");
        }
    }
    names
}

/// A value cut to a length that still names a run.
fn short(v: &str) -> String {
    const LONGEST: usize = 40;
    match v.chars().count() > LONGEST {
        true => v.chars().take(LONGEST - 1).chain(['…']).collect(),
        false => v.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::api::cases;
    use crate::api::events::{EventsArgs, run};

    /// The rows of `level` in the group named `word`.
    fn in_group<'a>(rows: &'a [OpenRow], word: &str, level: u8) -> Vec<&'a OpenRow> {
        let mut inside = false;
        (rows.iter())
            .filter(|r| {
                if r.level == 0 {
                    inside = r.word == word;
                }
                inside && r.level == level
            })
            .collect()
    }

    /// <tyr-item id="7b0f6f0e-3a52-4a0b-9d0c-0c0f5d6f1e21" type="unittest">
    /// Over every case with a run's results, with `--strict` and without: each item whose status
    /// `--strict` does not accept is in the group of that status and in no other, each target
    /// that does not pass is named, each failed result stands with its place, each file with an
    /// error is in the first group, the groups are in the order of the statuses and count what
    /// they hold, and nothing is open where everything passes.
    /// <tyr-link type="verifies" target="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn whatever_does_not_pass_is_open() {
        let mut seen = HashSet::new();
        for name in cases::case_names() {
            let dir = cases::cases_dir().join(&name);
            let text = std::fs::read_to_string(dir.join("expected.json")).unwrap();
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            let args: Vec<String> = serde_json::from_value(v["args"].clone()).unwrap_or_default();
            let paths = cases::event_paths(&args);
            let Ok(ws) = Workspace::open(&dir, Access::ReadOnly) else {
                continue;
            };
            if paths.is_empty() {
                continue;
            }
            let ask = |summary: bool| {
                let args = EventsArgs {
                    paths: paths.clone(),
                    summary,
                    ..Default::default()
                };
                run(&ws, &args)
            };
            let Ok(r) = ask(false) else { continue };
            let rows = open(&ws, &r);
            assert_eq!(ask(true).unwrap().open, Some(rows.clone()), "{name}");

            let mut expected: Vec<(Status, &str)> = Vec::new();
            for t in &r.types {
                for i in t.through.iter().flat_map(|x| &x.items) {
                    if !i.status.accepted() {
                        expected.push((i.status, &i.item.id));
                    }
                }
                let bad = |v: Option<Verdict>| v.is_some_and(|v| v != Verdict::Pass);
                for t in t.targets.iter().filter(|t| bad(t.outcome)) {
                    seen.insert(t.outcome);
                    let named = |r: &OpenRow| r.level == 2 && r.id == t.item.id;
                    assert!(rows.iter().any(named), "{name}: {}\n{rows:#?}", t.item.id);
                    for e in (t.events.iter()).filter(|e| e.outcome == Some(Verdict::Fail)) {
                        let here = |r: &OpenRow| (&r.file, r.line) == (&e.file, e.line);
                        let found = rows.iter().filter(|r| r.level == 3 && here(r)).count();
                        assert_eq!(found, 1, "{name}: {}:{}\n{rows:#?}", e.file, e.line);
                    }
                }
            }
            for status in Status::ALL {
                let mut ids: Vec<&str> = (in_group(&rows, status.word(), 1).iter())
                    .map(|r| r.id.as_str())
                    .collect();
                let mut want: Vec<&str> = (expected.iter())
                    .filter(|(s, _)| *s == status)
                    .map(|(_, id)| *id)
                    .collect();
                if !want.is_empty() {
                    seen.insert(None);
                }
                ids.sort_unstable();
                want.sort_unstable();
                assert_eq!(ids, want, "{name}: {status:?}");
            }
            for d in r
                .diagnostics
                .iter()
                .filter(|d| d.severity == Severity::Error)
            {
                if r.files.iter().any(|f| f.file == d.file) {
                    let named = in_group(&rows, NOT_RELIED_ON, 1);
                    assert!(named.iter().any(|r| r.file == d.file), "{name}: {d:?}");
                }
            }
            let place = |r: &OpenRow| match r.word.as_str() {
                NOT_RELIED_ON => 0,
                TARGETS | OTHER_TARGETS => 100,
                EXCUSED => 200,
                w => 1 + Status::ALL.iter().position(|s| s.word() == w).unwrap(),
            };
            let groups: Vec<&OpenRow> = rows.iter().filter(|r| r.level == 0).collect();
            assert!(groups.is_sorted_by_key(|r| place(r)), "{name}: {groups:?}");
            let counted: usize = groups
                .iter()
                .map(|r| r.text.parse::<usize>().unwrap())
                .sum();
            let alone = |k: usize| {
                let above = rows[..k].iter().rev().find(|r| r.level < 2);
                rows[k].level == 2 && above.is_some_and(|r| r.level == 0)
            };
            let held = (0..rows.len()).filter(|&k| rows[k].level == 1 || alone(k));
            assert_eq!(counted, held.count(), "{name}\n{rows:#?}");
            if r.all_pass && r.errors == 0 {
                assert!(
                    groups.iter().all(|r| r.word == EXCUSED),
                    "{name}: {rows:#?}"
                );
            }
        }
        // The cases hold what the test is about.
        for v in [Verdict::Fail, Verdict::NotConcluded, Verdict::Partly] {
            assert!(seen.contains(&Some(v)), "{v:?}");
        }
        assert!(seen.contains(&None));
    }

    /// A project of the test `T1` for the requirements `R1` and `R2`, the test `T2` for `R2`
    /// and the test `T3` for none, with the runs of `log`; what they leave open, a line for
    /// each row.
    fn lines(each: &str, log: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let dir = dir.path();
        let model = concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "field_types:\n",
            "  - {name: machine, type: enum, values: [b1, b2]}\n",
            "  - {name: verdict, type: enum, values: [passed, failed, skipped]}\n",
            "items:\n  - name: test\n  - name: req\n",
            "links:\n  - {name: verifies, from: test, to: req}\n",
            "event_sources:\n  - name: run\n    default_event: result\nEACH",
            "    fields:\n      - {name: commit, type: string, role: commit}\n",
            "      - {name: tool, type: string}\n",
            "      - {name: machine, type: machine}\n",
            "      - {name: note, type: string}\n",
            "events:\n  - name: result\n    targets: test\n",
            "    fields: [{name: status, type: verdict}, {name: note, type: string}]\n",
            "    outcome: {field: status, pass: [passed], fail: [failed], through: verifies}\n",
        );
        std::fs::write(dir.join("tyr-model.yaml"), model.replace("EACH", each)).unwrap();
        let id = |kind: char, n: u8| format!("{kind}{n:07x}-0000-4000-8000-00000000000a");
        let mut items = String::new();
        for n in [1, 2] {
            let r = id('a', n);
            items += &format!("<tyr-item id=\"{r}\" type=\"req\">\nR{n}\n</tyr-item>\n\n");
        }
        for (n, to) in [(1, &[1, 2][..]), (2, &[2]), (3, &[])] {
            let links: String = (to.iter())
                .map(|r| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id('a', *r)))
                .collect();
            items += &format!(
                "<tyr-item id=\"{}\" type=\"test\">\nT{n}\n{links}</tyr-item>\n\n",
                id('b', n)
            );
        }
        std::fs::write(dir.join("r.md"), items).unwrap();
        let mut text = String::new();
        for line in log.lines() {
            // `T1 failed note` or the attributes of a run.
            text += &match line.strip_prefix('T') {
                Some(rest) => {
                    let mut words = rest.splitn(3, ' ');
                    let n: u8 = words.next().unwrap().parse().unwrap();
                    let status = words.next().unwrap();
                    let note = words
                        .next()
                        .map_or(String::new(), |n| format!(" note=\"{n}\""));
                    let id = id('b', n);
                    format!("<tyr-event target=\"{id}\" status=\"{status}\"{note}/>\n")
                }
                None => format!("<tyr-event-source type=\"run\" {line}/>\n"),
            };
        }
        std::fs::write(dir.join("run.log"), text).unwrap();
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let args = EventsArgs {
            paths: vec!["run.log".into()],
            ..Default::default()
        };
        let r = run(&ws, &args).unwrap();
        let rows = open(&ws, &r);
        (rows.iter())
            .map(|r| {
                let place = match r.file.is_empty() {
                    true => String::new(),
                    false => format!("{}:{}", r.file, r.line),
                };
                let parts = [&r.name, &r.word, &r.title, &r.text, &place];
                let said: Vec<&str> = (parts.iter().map(|p| p.as_str()))
                    .filter(|p| !p.is_empty())
                    .collect();
                format!("{}{}", "  ".repeat(r.level.into()), said.join(" | "))
            })
            .collect()
    }

    /// <tyr-item id="a4f1c8d3-6b27-4e95-8f3a-2d9e7c5b1a60" type="unittest">
    /// The results of a failed test stand once, the passing ones counted, and at its second item
    /// they are said to stand above; a run is named by the values that tell the runs apart, the
    /// commit and a field that parts no more of them left out; a test that failed and verifies
    /// nothing stands in a group of its own.
    /// <tyr-link type="verifies" target="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_result_stands_once_with_its_run() {
        let log = concat!(
            "commit=\"1111111\" tool=\"t\" machine=\"b1\" note=\"x\"\n",
            "T1 failed disk full\nT1 passed\nT2 passed\n",
            "commit=\"2222222\" tool=\"t\" machine=\"b2\" note=\"y\"\n",
            "T1 skipped no rig\nT3 failed\n",
        );
        assert_eq!(
            lines("", log),
            [
                "fail | 2",
                "  a0000001 | R1",
                "    b0000001 | fail | T1 | 1 of 3 results failed, 1 not concluded",
                "      b1 | fail (failed) | note=disk full | run.log:2",
                "      b2 | not concluded (skipped) | note=no rig | run.log:6",
                "  a0000002 | R2 | 1 other passes",
                "    b0000001 | fail | T1 | results above",
                "other targets that do not pass | 1",
                "    b0000003 | fail | T3",
                "      b2 | fail (failed) | run.log:7",
            ]
        );
    }

    /// <tyr-item id="6e1f9b27-0d5c-4a83-b7e2-94c3a8f60d15" type="unittest">
    /// A result that is not concluded is listed though its test is only partly there: of a run
    /// that is none of the expected; at its next item the reason stands beside "results above".
    /// <tyr-link type="verifies" target="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_result_of_no_expected_run_is_listed() {
        let log = "machine=\"b1\"\nT1 passed\nnote=\"x\"\nT1 skipped lost\n";
        let lines = lines("    expect_each: machine\n", log);
        let at: Vec<usize> = (0..lines.len())
            .filter(|&k| lines[k].contains("b0000001"))
            .collect();
        assert_eq!(at.len(), 2, "{lines:#?}");
        let first = &lines[at[0]];
        assert!(first.contains("| partly |"), "{lines:#?}");
        assert!(first.contains("1 of 2 results not concluded"), "{lines:#?}");
        assert!(first.contains("missing in b2"), "{lines:#?}");
        let result = &lines[at[0] + 1];
        assert!(
            result.contains("(skipped) | note=lost | run.log:4"),
            "{lines:#?}"
        );
        let second = &lines[at[1]];
        assert!(second.contains("missing in b2"), "{lines:#?}");
        assert!(second.ends_with("; results above"), "{lines:#?}");
    }

    /// <tyr-item id="c2d07e5b-91a4-4f6c-b38e-5a1f0d6c7b42" type="unittest">
    /// Where the model names the runs, a failure beside a pass of the same machine on the same
    /// commit says that another one passed there, by the machine's name, and stays a failure; a
    /// pass on another machine or another commit is no such pass, and without `expect_each`
    /// only the count is given.
    /// <tyr-link type="verifies" target="db6e49d4-3cc0-4d5e-a0b1-9f394e143a8f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_failure_that_passed_in_the_same_run() {
        const EACH: &str = "    expect_each: machine\n";
        let test = |each: &str, second: &str| {
            let log = format!(
                "commit=\"1111111\" machine=\"b1\"\nT1 failed\n{second}\nT1 passed\n{}",
                "commit=\"1111111\" machine=\"b2\"\nT1 passed\nT2 passed\n"
            );
            let lines = lines(each, &log);
            assert_eq!(lines[0], "fail | 2");
            lines[2].trim().to_string()
        };
        let failed = "b0000001 | fail | T1 | 1 of 3 results failed";
        let same = "commit=\"1111111\" machine=\"b1\"";
        assert_eq!(
            test(EACH, same),
            format!("{failed}; on b1 another one passed")
        );
        assert_eq!(test("", same), failed);
        let unknown = lines(
            EACH,
            "machine=\"b1\"\nT1 failed\nmachine=\"b1\"\nT1 passed\n",
        );
        assert!(unknown[2].contains("1 of 2 results failed"), "{unknown:#?}");
        assert!(!unknown.join("\n").contains("another one"), "{unknown:#?}");
        for other in [
            "commit=\"1111111\" machine=\"b2\"",
            "commit=\"2222222\" machine=\"b1\"",
        ] {
            assert_eq!(test(EACH, other), failed);
        }
    }
}
