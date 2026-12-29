//! What is wrong with the selections that the rules of a run read (ADR 0047), since what such a
//! rule leaves out is seen nowhere else. Not known: a query of one has no answer, and the rules
//! excuse nothing. Naming something that is not there: judged by what is found. Out of date:
//! the written rows are not what the queries find now. The rules read a selection live, so a
//! product change moves a requirement into or out of the project's gate at once; the warnings
//! make sure that it does not do so unseen.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::scope::judged_projects;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::{ItemRef, World, key_or_short};
use crate::model::EventType;
use crate::query::{Query, Selecting, Selections};
use crate::refs::{Child, Target, query_lines, rows_of, table_current};

/// The findings about the selection items whose type a rule of `defs` names in
/// `selected("TYPE")`: queries without an answer (errors), names that are not there, and rows
/// that are not written as they are now.
pub(super) fn selections(world: &World, defs: &[&EventType]) -> Vec<Diagnostic> {
    let own = world.own().project;
    // By selection type: the projects whose items a rule asks it about.
    let mut asked: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for d in defs {
        let types: BTreeSet<String> = (d.out_of_scope.iter())
            .filter_map(|r| Query::compile(&r.items).ok())
            .flat_map(|q| q.selected_names().into_iter().flatten())
            .collect();
        if types.is_empty() {
            continue;
        }
        let (members, _) = judged_projects(world, &own.model, d);
        for t in types {
            asked.entry(t).or_default().extend(&members);
        }
    }
    if asked.is_empty() {
        return Vec::new();
    }
    let Ok(sel) = Selections::of(world) else {
        return Vec::new();
    };
    let mut out = unread(world, &sel, &asked);
    for s in &sel.items {
        if let Some(projects) = asked.get(&own.items[s.item].item_type) {
            out.extend(gone(world, s, projects));
            out.extend(stale(world, &sel, s));
        }
    }
    out
}

/// The queries and references without an answer, on which what is selected of a project in
/// `asked` depends.
fn unread(
    world: &World,
    sel: &Selections,
    asked: &BTreeMap<String, BTreeSet<usize>>,
) -> Vec<Diagnostic> {
    let own = world.own().project;
    let concerns = |u: &&crate::query::Unknown| {
        (asked.get(&u.ty)).is_some_and(|ks| ks.iter().any(|&k| u.concerns(k)))
    };
    (sel.unknown.iter().filter(concerns))
        .map(|u| {
            let it = &own.items[u.item];
            let key = key_or_short(own, it);
            // Of a mistake shown over several lines the first says what it is.
            let why = u.why.lines().next().unwrap_or_default();
            let of = (u.project.and_then(|k| world.ids[k]))
                .map(|p| format!(" of {p}"))
                .unwrap_or_default();
            Diagnostic {
                file: it.file.clone(),
                line: u.line,
                col: u.col,
                severity: Severity::Error,
                code: Code::InvalidQuery,
                message: format!(
                    "{why}; what {key} selects{of} is not known, so the rules that read it leave nothing out of this run"
                ),
                item: Some(key),
            }
        })
        .collect()
}

/// What the queries and references of selection item `s` into one of `projects` name that is
/// not there, as `tyr check` says it.
fn gone(world: &World, s: &Selecting, projects: &BTreeSet<usize>) -> Vec<Diagnostic> {
    let own = world.own().project;
    let asked = |project: &Option<String>| match project.as_deref() {
        None => true,
        Some(p) if own.model.id.as_deref() == Some(p) => true,
        Some(p) => world.index_of(p).is_some_and(|k| projects.contains(&k)),
    };
    let mut out = Vec::new();
    let conflicts = crate::check::Conflicts::of(world);
    let mut present = Default::default();
    for q in (own.queries.iter()).filter(|q| q.item == Some(s.item) && asked(&q.spec.project)) {
        if crate::refs::unanswered(world, q).is_none() {
            out.extend(crate::refs::names_gone(world, q, &mut present, &conflicts));
        }
    }
    let lost: HashSet<(usize, usize)> = (own.refs.iter())
        .filter(|r| {
            r.item == Some(s.item)
                && r.list.is_some()
                && asked(&r.project)
                && matches!(crate::refs::target(world, r), Target::Dangling)
        })
        .map(|r| (r.line, r.col))
        .collect();
    let it = &own.items[s.item];
    if !lost.is_empty() {
        let mut all = Vec::new();
        crate::refs::check(world, &mut all, &mut BTreeMap::new());
        out.extend(all.into_iter().filter(|d| {
            d.code == Code::DanglingRef && d.file == it.file && lost.contains(&(d.line, d.col))
        }));
    }
    for d in &mut out {
        d.item = Some(key_or_short(own, it));
    }
    out
}

/// `stale-selection` for selection item `s`, when its lists or tables are not written as they
/// are now, naming the items added (`+`) and removed (`−`) since, also those that are no longer
/// there; nothing of a project of which it is not known what `s` selects.
fn stale(world: &World, sel: &Selections, s: &Selecting) -> Option<Diagnostic> {
    let own = world.own().project;
    let it = &own.items[s.item];
    let unknown: Vec<&crate::query::Unknown> =
        (sel.unknown.iter()).filter(|u| u.item == s.item).collect();
    let known = |k: usize| !unknown.iter().any(|u| u.concerns(k));
    // Rows of what cannot be asked now name nothing that is found, and may be right.
    let mut all_read = unknown.is_empty();
    let mut waits = Waits::default();
    // What is written: the key (or id) cells of a table's rows and the keys of a query's lines.
    let mut cells: BTreeSet<String> = BTreeSet::new();
    // Of tables without such a column: the rows written that are not so now, those now that are
    // not written, and their items, which are told by these numbers alone.
    let (mut fewer, mut further) = (0, 0);
    let mut unnamed: HashSet<ItemRef> = HashSet::new();
    let mut stale = false;
    let mut projects: HashSet<usize> = s.selected.iter().map(|r| r.project).collect();
    let mut references: Vec<ItemRef> = Vec::new();
    for (li, l) in (own.lists.iter().enumerate()).filter(|(_, l)| l.item == Some(s.item)) {
        if let Some(columns) = l.columns.as_ref().filter(|c| !c.is_empty()) {
            let current = table_current(world, li);
            stale |= !current;
            if !current {
                waits.see(
                    own.model.writes_results(&l.file) && crate::refs::table_waits(world, li),
                    crate::refs::table_left_as_written(world, li),
                );
            }
            let headings: Vec<String> = (columns.iter())
                .map(|c| crate::refs::heading_in(&own.model, c))
                .collect();
            let key = columns
                .iter()
                .position(|c| c.trim() == "key" || c.trim() == "id");
            let have = rows_in(&l.content, &headings, key);
            match key {
                Some(ix) => cells.extend(
                    have.into_iter()
                        .filter_map(|mut r| (ix < r.len()).then(|| r.swap_remove(ix))),
                ),
                // Nothing says which item a row is of: the rows are compared whole.
                None if !current => {
                    let rows = crate::refs::table_rows(world, 0, li);
                    let now = crate::refs::compared(&crate::refs::table_lines(world, l, &rows));
                    let mut now = rows_in(&now, &headings, None);
                    for r in have {
                        match now.iter().position(|n| *n == r) {
                            Some(at) => drop(now.swap_remove(at)),
                            None => fewer += 1,
                        }
                    }
                    further += now.len();
                    unnamed.extend(rows.iter().filter_map(|r| match r {
                        crate::refs::Row::Item(t) => Some(*t),
                        _ => None,
                    }));
                }
                None => unnamed.extend(s.selected.iter()),
            }
        }
        for c in crate::refs::children(own, li) {
            let q = match c {
                Child::Query(q) => &own.queries[q],
                // A reference is written whatever its rows say: it counts as named.
                Child::Ref(r) => {
                    let x = &own.refs[r];
                    match crate::refs::target(world, x) {
                        Target::Found { item, .. } => references.push(item),
                        _ => all_read = false,
                    }
                    continue;
                }
            };
            match q.spec.project.as_deref() {
                None => {
                    projects.insert(0);
                }
                Some(p) => projects.extend(world.index_of(p)),
            }
            if crate::refs::unanswered(world, q).is_some() {
                all_read = false;
            }
            // (A query in a table holds no text.)
            let in_table = l.columns.is_some();
            let lines = q.content.as_deref().unwrap_or_default();
            if !in_table {
                cells.extend(lines.iter().map(|x| key_of_line(x)));
            }
            if q.valid
                && let Ok(rows) = rows_of(world, 0, q)
                && query_lines(world, q, &rows) != lines
            {
                stale = true;
                if !in_table && own.model.writes_results(&q.file) {
                    waits.see(
                        crate::refs::query_waits(world, q),
                        crate::refs::left_as_written(world, q),
                    );
                }
            }
        }
    }
    if !stale {
        return None;
    }
    // The items whose key the written text names, of the projects concerned.
    let mut named: HashSet<ItemRef> = references.into_iter().collect();
    let mut keys: HashMap<ItemRef, String> = HashMap::new();
    let mut found: HashSet<&String> = HashSet::new();
    for &k in &projects {
        let Some(m) = world.member(k) else { continue };
        for (i, x) in m.project.items.iter().enumerate() {
            let r = ItemRef {
                project: k,
                item: i,
            };
            let key = key_or_short(m.project, x);
            // (By the short id one was written that had no key yet.)
            let cell =
                (cells.get(&key).or_else(|| cells.get(&x.id))).or_else(|| cells.get(x.short_id()));
            found.extend(cell);
            if cell.is_some() {
                named.insert(r);
            }
            keys.insert(r, key);
        }
    }
    let name = |r: &ItemRef| keys.get(r).cloned().unwrap_or_default();
    let mut added: Vec<String> = (s.selected.iter())
        .filter(|r| !named.contains(r) && !unnamed.contains(r))
        .map(name)
        .collect();
    let mut removed: Vec<String> = (named.iter())
        .filter(|r| !s.selected.contains(r) && known(r.project))
        .map(name)
        .collect();
    if all_read {
        // One of another project is of a query taken out.
        let listed = crate::users::Listed::new(world);
        let elsewhere: HashSet<String> = (0..world.members.len())
            .filter(|k| !projects.contains(k) && listed.sees(*k))
            .filter_map(|k| world.member(k))
            .flat_map(|m| {
                (m.project.items.iter())
                    .flat_map(|x| [key_or_short(m.project, x), x.id.clone()])
                    .collect::<Vec<_>>()
            })
            .collect();
        removed.extend((cells.iter()).filter(|c| !found.contains(c)).map(|c| {
            match elsewhere.contains(c) {
                true => c.clone(),
                false => format!("{c} (no longer there)"),
            }
        }));
    }
    added.sort_by(|a, b| crate::refs::natural_cmp(a, b));
    removed.sort_by(|a, b| crate::refs::natural_cmp(a, b));
    let mut changes: Vec<String> = (added.iter().map(|k| format!("+{k}")))
        .chain(removed.iter().map(|k| format!("−{k}")))
        .collect();
    // (While something is not read, the rows written may be right.)
    for (n, what) in [
        (
            further,
            "found that is not written, found that are not written",
        ),
        (
            if all_read { fewer } else { 0 },
            "written that is not found now, written that are not found now",
        ),
    ] {
        let (one, many) = what.split_once(", ").unwrap_or_default();
        match n {
            0 => {}
            1 => changes.push(format!("1 row {one}")),
            n => changes.push(format!("{n} rows {many}")),
        }
    }
    // Rows rewritten for another reason (a title changed) are `stale-table` in check.
    if changes.is_empty() {
        return None;
    }
    let what = format!(" ({})", changes.join(", "));
    let key = key_or_short(own, it);
    let then = match waits {
        Waits::Version => "first get the version of the project that the model names",
        Waits::Name => {
            "review it, and mend what it names that is not there: `tyr check --fix` writes the rows after that"
        }
        Waits::No => "review it, then `tyr check --fix`",
    };
    Some(Diagnostic {
        file: it.file.clone(),
        line: it.line,
        col: 1,
        severity: Severity::Warning,
        code: Code::StaleSelection,
        message: format!(
            "its selection changed since it was written{what}: the rules judge the run by what it selects now; {then}"
        ),
        item: Some(key),
    })
}

/// Why `tyr check --fix` leaves the rows of a selection as they are written.
#[derive(Default, Clone, Copy, PartialEq)]
enum Waits {
    #[default]
    No,
    /// The copy asked is not the version the model names.
    Version,
    /// What a query or reference names is not there, or cannot be read.
    Name,
}

impl Waits {
    /// Takes in a text that waits (`any`), and whether it does so for what it names.
    fn see(&mut self, any: bool, name: bool) {
        match (any, name) {
            (true, true) => *self = Waits::Name,
            (true, false) if *self == Waits::No => *self = Waits::Version,
            _ => {}
        }
    }
}

/// The rows of a table's text `lines`, as [`crate::refs::table_lines`] writes them under
/// `headings`: of a pipe table, a grid with a line of dashes, or records. The cell of column
/// `full` is never empty.
fn rows_in(lines: &[String], headings: &[String], full: Option<usize>) -> Vec<Vec<String>> {
    let lines: Vec<&str> = (lines.iter().map(|l| l.as_str()))
        // (A tag that is not read is taken for text.)
        .filter(|l| !l.starts_with("```") && !l.starts_with("<tyr-"))
        .collect();
    let Some(first) = lines.first() else {
        return Vec::new();
    };
    // Below the headings and their rule.
    let body = lines.get(2..).unwrap_or_default();
    if first.starts_with('|') {
        return (body.iter().filter_map(|l| cells_of(l)))
            .map(|mut r| {
                // (After the last `|` there is nothing.)
                r.truncate(headings.len());
                r
            })
            .collect();
    }
    let starts = |l: &str, h: &String| {
        l.strip_prefix(h.as_str())
            .is_some_and(|r| r.starts_with(':'))
    };
    if headings.first().is_some_and(|h| starts(first, h)) {
        return (lines.split(|l| *l == "---"))
            .map(|record| {
                let mut row: Vec<String> = Vec::new();
                for l in record {
                    match headings.get(row.len()).filter(|h| starts(l, h)) {
                        Some(h) => row.push(l[h.len() + 1..].trim().to_string()),
                        None => {
                            if let Some(v) = row.last_mut() {
                                v.extend([" ", l]);
                            }
                        }
                    }
                }
                row.iter().map(|c| label(c)).collect()
            })
            .collect();
    }
    let widths: Vec<usize> = (lines.get(1).copied().unwrap_or_default())
        .split_whitespace()
        .map(str::len)
        .collect();
    body.iter().map(|l| grid_row(l, &widths, full)).collect()
}

/// The cells of row `line` of a grid with columns of `widths`, two spaces apart. The scan
/// trims lines, so a row whose first cells are empty starts further left: by the first shift
/// at which the gaps between the columns are blank and cell `full` is not.
fn grid_row(line: &str, widths: &[usize], full: Option<usize>) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let cut = |lead: usize| -> Option<Vec<String>> {
        let mut cells = vec![String::new(); lead];
        let mut at = 0;
        for w in &widths[lead..] {
            let end = (at + w).min(chars.len());
            cells.push(label(&chars[at.min(end)..end].iter().collect::<String>()));
            let gap = &chars[end..(end + 2).min(chars.len())];
            if gap.iter().any(|c| *c != ' ') {
                return None;
            }
            at += w + 2;
        }
        full.and_then(|ix| cells.get(ix))
            .is_none_or(|c| !c.is_empty())
            .then_some(cells)
    };
    (0..widths.len()).find_map(cut).unwrap_or_default()
}

/// The cells of a pipe table's row `line` as text: without the link around one
/// (`[KEY](…)`) and what Markdown escapes.
fn cells_of(line: &str) -> Option<Vec<String>> {
    let row = line.trim().strip_prefix('|')?;
    let mut cells = vec![String::new()];
    let mut escaped = false;
    for c in row.chars() {
        match c {
            '|' if !escaped => cells.push(String::new()),
            _ => cells.last_mut()?.push(c),
        }
        escaped = c == '\\' && !escaped;
    }
    Some(cells.iter().map(|c| label(c)).collect())
}

/// The key a line of a query's text starts with: `- [KEY: Title](…)` or `- KEY`.
fn key_of_line(line: &str) -> String {
    let text = label(line.trim().strip_prefix("- ").unwrap_or(line));
    match text.split_once(": ") {
        Some((key, _)) => key.to_string(),
        None => text,
    }
}

/// `cell` without the link around it and the escapes of Markdown.
fn label(cell: &str) -> String {
    let cell = cell.trim();
    let text = match cell.strip_prefix('[').and_then(|c| c.split_once("](")) {
        Some((text, _)) => text,
        None => cell,
    };
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.extend(match c {
            '\\' => chars.next(),
            c => Some(c),
        });
    }
    (out.replace("&lt;", "<").replace("&gt;", ">")).replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::{EventsArgs, Status, run};
    use crate::api::{Access, Workspace};
    use crate::diagnostic::Code;

    fn copy(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            match e.path().is_dir() {
                true => copy(&e.path(), &to.join(e.file_name())),
                false => {
                    std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
                }
            }
        }
    }

    /// <tyr-item id="4b9e2d7a-6c1f-4a38-8e5d-3f0b7c9a2e64" type="unittest">
    /// A selection whose product gained a requirement and lost one since its rows were
    /// written is a `stale-selection` warning naming both (+ and −), the run is judged by
    /// what it selects now (the new requirement `none`, the one left out `out of scope`)
    /// and `--strict` is not ok; after `tyr check --fix` the warning is gone.
    /// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_selection_out_of_date() {
        let d = tempfile::tempdir().unwrap();
        let dir = crate::store::canonical(d.path()).unwrap().join("case");
        let case = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../validation/cases/events-selection-stale");
        copy(&case, &dir);
        let judge = || {
            let ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
            let args = EventsArgs {
                paths: vec!["run.log".into()],
                strict: true,
                ..Default::default()
            };
            run(&ws, &args).unwrap()
        };
        let r = judge();
        let stale: Vec<(&str, Option<&str>)> = (r.diagnostics.iter())
            .filter(|d| d.code == Code::StaleSelection)
            .map(|d| (d.message.as_str(), d.item.as_deref()))
            .collect();
        assert_eq!(stale.len(), 1, "{:?}", r.diagnostics);
        assert!(stale[0].0.contains("(+PRD-7, −PRD-6)"), "{}", stale[0].0);
        assert_eq!(stale[0].1, Some("SCOPE-1"));
        assert!(!r.ok);
        let status = |r: &super::super::EventsResult, key: &str| {
            (r.types[0].through[0].items.iter())
                .find(|i| i.item.key.as_deref() == Some(key))
                .map(|i| i.status)
        };
        assert_eq!(status(&r, "PRD-7"), Some(Status::None));
        assert_eq!(status(&r, "PRD-6"), Some(Status::OutOfScope));
        let mut ws = Workspace::open(&dir, Access::ReadWrite).unwrap();
        let fix = crate::api::check::CheckArgs {
            fix: true,
            ..Default::default()
        };
        crate::api::check::run(&mut ws, &fix).unwrap();
        let r = judge();
        assert!(
            !(r.diagnostics.iter()).any(|d| d.code == Code::StaleSelection),
            "{:?}",
            r.diagnostics
        );
        assert_eq!(
            super::cells_of("| [PRD-1](p.md#a) | Replaces \\| PRD-3 |").unwrap()[..2],
            ["PRD-1", "Replaces | PRD-3"]
        );
        assert_eq!(
            super::key_of_line("- [PRD-1: Replaces PRD-3](p.md)"),
            "PRD-1"
        );
        assert_eq!(super::key_of_line("- PRD-1"), "PRD-1");
    }

    /// <tyr-item id="5a1c7e30-2b94-4d6f-8e07-c3f9a1d2b684" type="unittest">
    /// The rows of a table's text are read as they were written, as a pipe table, a grid and
    /// records: a `|` and a tag in a value, an empty cell first in a row, a wrapped value,
    /// one column alone, a text fence.
    /// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_as_they_were_written() {
        let s = |x: &[&str]| -> Vec<String> { x.iter().map(|x| x.to_string()).collect() };
        let headings = s(&["Status", "Key", "Title"]);
        let rows = vec![s(&["open", "A-1", "One thing"]), s(&["", "A-20", ""])];
        let lines = crate::refs::compared(&crate::refs::grid(&headings, &rows, false));
        assert_eq!(super::rows_in(&lines, &headings, Some(1)), rows);
        let lines = crate::refs::grid(&headings, &rows, true);
        assert_eq!(super::rows_in(&lines, &headings, Some(1)), rows);
        let records = s(&[
            "```text",
            "Status: open",
            "Key:    A-1",
            "Title:  One",
            "thing",
            "---",
            "Status:",
            "Key:    A-20",
            "Title:",
            "```",
        ]);
        assert_eq!(super::rows_in(&records, &headings, Some(1)), rows);
        let one = s(&["Key"]);
        let rows = vec![s(&["A-1"]), s(&["B|<tyr-ref>"])];
        assert_eq!(
            super::rows_in(
                &s(&["Key: A-1", "---", "Key: B|&lt;tyr-ref>"]),
                &one,
                Some(0)
            ),
            rows
        );
        assert_eq!(
            super::rows_in(
                &s(&["Key", "--------------", "A-1", "B|&lt;tyr-ref>"]),
                &one,
                Some(0)
            ),
            rows
        );
        assert_eq!(
            super::rows_in(
                &s(&[
                    "| Key |",
                    "| --- |",
                    "| [A-1](a.md) |",
                    "| B\\|&lt;tyr-ref> |"
                ]),
                &one,
                Some(0)
            ),
            rows
        );
    }
}
