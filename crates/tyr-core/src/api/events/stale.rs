//! What is wrong with the selections that the rules of a run read (ADR 0047), since what such a
//! rule leaves out is seen nowhere else. Not known: a query of one has no answer, and the rules
//! excuse nothing. Naming something that is not there: judged by what is found. Out of date:
//! the written rows are not what the queries find now. The rules read a selection live, so a
//! product change moves a requirement into or out of the project's gate at once; the warnings
//! make sure that it does not do so unseen.

use std::collections::{BTreeMap, BTreeSet, HashSet};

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
/// are now, naming the items added (`+`) and removed (`−`) since; nothing of a project of which
/// it is not known what `s` selects.
fn stale(world: &World, sel: &Selections, s: &Selecting) -> Option<Diagnostic> {
    let own = world.own().project;
    let it = &own.items[s.item];
    let known = |k: usize| !(sel.unknown.iter()).any(|u| u.item == s.item && u.concerns(k));
    let lists: Vec<usize> = (own.lists.iter().enumerate())
        .filter(|(_, l)| l.item == Some(s.item))
        .map(|(li, _)| li)
        .collect();
    // What is written: the key (or id) cells of a table's rows; else the text of its
    // rows and of a query's lines, read for keys as words.
    let mut cells: HashSet<String> = HashSet::new();
    let mut written = String::new();
    let mut stale = false;
    let mut projects: HashSet<usize> = s.selected.iter().map(|r| r.project).collect();
    for &li in &lists {
        let l = &own.lists[li];
        if let Some(columns) = l.columns.as_ref().filter(|c| !c.is_empty()) {
            stale |= !table_current(world, li);
            match columns
                .iter()
                .position(|c| c.trim() == "key" || c.trim() == "id")
            {
                Some(ix) => cells.extend(l.content.iter().filter_map(|x| key_cell(x, ix))),
                None => written.extend(l.content.iter().map(|x| format!("{x}\n"))),
            }
        }
        for c in crate::refs::children(own, li) {
            let Child::Query(q) = c else { continue };
            let q = &own.queries[q];
            match q.spec.project.as_deref() {
                None => {
                    projects.insert(0);
                }
                Some(p) => projects.extend(world.index_of(p)),
            }
            let Some(content) = &q.content else {
                if l.columns.as_ref().is_none_or(|c| c.is_empty())
                    && q.valid
                    && let Ok(rows) = rows_of(world, 0, q)
                {
                    stale |= !query_lines(world, q, &rows).is_empty();
                }
                continue;
            };
            written.extend(content.iter().map(|x| format!("{x}\n")));
            if q.valid
                && let Ok(rows) = rows_of(world, 0, q)
                && query_lines(world, q, &rows) != *content
            {
                stale = true;
            }
        }
    }
    if !stale {
        return None;
    }
    // The items whose key the written text names, of the projects concerned.
    let mut named: HashSet<ItemRef> = HashSet::new();
    let mut keys: Vec<(String, ItemRef)> = Vec::new();
    for &k in &projects {
        let Some(m) = world.member(k) else { continue };
        for (i, x) in m.project.items.iter().enumerate() {
            let r = ItemRef {
                project: k,
                item: i,
            };
            let key = key_or_short(m.project, x);
            if cells.contains(&key) || cells.contains(&x.id) || names(&written, &key) {
                named.insert(r);
            }
            keys.push((key, r));
        }
    }
    // A reference is written whatever its rows say: it counts as named.
    for &li in &lists {
        for c in crate::refs::children(own, li) {
            if let Child::Ref(r) = c {
                let x = &own.refs[r];
                if let crate::refs::Target::Found { item, .. } =
                    crate::refs::target_in(world, 0, &x.target, x.project.as_deref())
                {
                    named.insert(item);
                }
            }
        }
    }
    let name = |r: ItemRef| {
        (keys.iter())
            .find(|(_, x)| *x == r)
            .map(|(k, _)| k.clone())
            .unwrap_or_default()
    };
    let mut added: Vec<String> = (s.selected.iter())
        .filter(|r| !named.contains(r))
        .map(|&r| name(r))
        .collect();
    let mut removed: Vec<String> = (named.iter())
        .filter(|r| !s.selected.contains(r) && known(r.project))
        .map(|&r| name(r))
        .collect();
    added.sort_by(|a, b| crate::refs::natural_cmp(a, b));
    removed.sort_by(|a, b| crate::refs::natural_cmp(a, b));
    // Rows rewritten for another reason (a title changed) are `stale-table` in check.
    if added.is_empty() && removed.is_empty() {
        return None;
    }
    let changes: Vec<String> = (added.iter().map(|k| format!("+{k}")))
        .chain(removed.iter().map(|k| format!("−{k}")))
        .collect();
    let what = format!(" ({})", changes.join(", "));
    let key = key_or_short(own, it);
    Some(Diagnostic {
        file: it.file.clone(),
        line: it.line,
        col: 1,
        severity: Severity::Warning,
        code: Code::StaleSelection,
        message: format!(
            "its selection changed since it was written{what}: the rules judge the run by what it selects now; review it, then `tyr check --fix`"
        ),
        item: Some(key),
    })
}

/// The cell `ix` of a table row `line`, without the link around it (`[KEY](…)`).
fn key_cell(line: &str, ix: usize) -> Option<String> {
    let row = line.trim().strip_prefix('|')?;
    let cell = row.split('|').nth(ix)?.trim();
    let cell = match cell.strip_prefix('[').and_then(|c| c.split_once("](")) {
        Some((text, _)) => text,
        None => cell,
    };
    Some(cell.replace('\\', ""))
}

/// Whether `text` names `key` as a word of its own: not as the start of a longer key
/// (`PRD-1` in `PRD-10` or `PRD-1.2`) nor the end of one.
fn names(text: &str, key: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    text.match_indices(key).any(|(i, _)| {
        let before = text[..i].chars().next_back();
        let mut after = text[i + key.len()..].chars();
        let next = after.next();
        let dotted = next == Some('.') && after.next().is_some_and(char::is_alphanumeric);
        !before.is_some_and(part) && !next.is_some_and(part) && !dotted
    })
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
    /// and `--strict` is not ok; after `tyr check --fix` the warning is gone; `names`
    /// finds a key only as a word of its own.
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
        assert!(super::names("| [PRD-1](p.md) |", "PRD-1"));
        assert!(!super::names("| [PRD-10](p.md) |", "PRD-1"));
        assert!(!super::names("XPRD-1", "PRD-1"));
        assert!(!super::names("PRD-1.2", "PRD-1"));
        assert!(super::names("PRD-1.", "PRD-1"));
        assert_eq!(
            super::key_cell("| [PRD-1](p.md#a) | Replaces PRD-3 |", 0).as_deref(),
            Some("PRD-1")
        );
    }
}
