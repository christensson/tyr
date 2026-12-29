//! What is wrong with the selections that the rules of a run read (ADR 0047), since what such a
//! rule leaves out is seen nowhere else. Not known: a query of one has no answer, or an item is
//! not read, and the rules excuse nothing. Not there: no item states what the project uses, and
//! the rules excuse everything. Empty: an answer, and a note. Naming something that is not there: judged by what is found. Out of date:
//! the written rows are not what the queries find now. The rules read a selection live, so a
//! product change moves a requirement into or out of the project's gate at once; the warnings
//! make sure that it does not do so unseen.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::scope::judged_projects;
use crate::diagnostic::{Code, Diagnostic, Severity};
use crate::graph::{World, key_or_short};
use crate::model::EventType;
use crate::query::{Changes, Query, Selecting, Selections, Waits};
use crate::refs::Target;

/// What the rules of some event types ask of one selection type.
struct Asked {
    /// The projects whose items they ask it about.
    projects: BTreeSet<usize>,
    /// The event type and letter of the first rule that reads it.
    rule: (String, String),
    /// How many more rules do.
    more: usize,
}

/// By selection type: what the rules of `defs` ask with `selected("TYPE")`.
fn asked(world: &World, defs: &[&EventType]) -> BTreeMap<String, Asked> {
    let own = world.own().project;
    let mut asked: BTreeMap<String, Asked> = BTreeMap::new();
    for d in defs {
        let mut projects = None;
        for (r, rule) in d.out_of_scope.iter().enumerate() {
            let Ok(q) = Query::compile(&rule.items) else {
                continue;
            };
            let types: BTreeSet<String> = q.selected_names().into_iter().flatten().collect();
            for t in types {
                let members =
                    projects.get_or_insert_with(|| judged_projects(world, &own.model, d).0);
                let of = asked.entry(t).and_modify(|a| a.more += 1);
                let of = of.or_insert_with(|| Asked {
                    projects: BTreeSet::new(),
                    rule: (d.name.clone(), super::letter(r)),
                    more: 0,
                });
                of.projects.extend(members.iter());
            }
        }
    }
    asked
}

/// The findings about the selections whose type a rule of `defs` names in `selected("TYPE")`:
/// what is not read or has no answer (errors), a type of which no item is in force, names that
/// are not there, and rows that are not written as they are now.
pub(super) fn selections(world: &World, defs: &[&EventType]) -> Vec<Diagnostic> {
    let own = world.own().project;
    let asked = asked(world, defs);
    if asked.is_empty() {
        return Vec::new();
    }
    let Ok(sel) = Selections::of(world) else {
        return Vec::new();
    };
    let mut out = unread(world, &sel, &asked);
    out.extend(not_there(world, &sel, &asked));
    for s in &sel.items {
        if let Some(a) = asked.get(&own.items[s.item].item_type) {
            out.extend(gone(world, s, &a.projects));
            out.extend(stale(world, s));
        }
    }
    out
}

/// `no-selection` for each selection type that a rule of `defs` reads and no item in force is
/// of, for `tyr check`.
pub(crate) fn without_selection(world: &World, defs: &[&EventType]) -> Vec<Diagnostic> {
    let asked = asked(world, defs);
    match Selections::of(world) {
        Ok(sel) if !asked.is_empty() => not_there(world, &sel, &asked),
        _ => Vec::new(),
    }
}

/// `no-selection` for each type of `asked` that no item in force is of. An obsolete item states
/// nothing, and one that is not read may be there ([`unread`]).
fn not_there(world: &World, sel: &Selections, asked: &BTreeMap<String, Asked>) -> Vec<Diagnostic> {
    let own = world.own().project;
    let mut out = Vec::new();
    for (ty, a) in asked {
        let mut obsolete = Vec::new();
        let in_force = (own.items.iter().filter(|it| it.item_type == *ty)).any(|it| {
            if it.obsolete {
                obsolete.push(key_or_short(own, it));
            }
            !it.obsolete
        });
        if in_force || sel.unread(ty) {
            continue;
        }
        let which = match obsolete.as_slice() {
            [] => String::new(),
            [one] => format!(" ({one} is obsolete)"),
            [one, more @ ..] => format!(" ({one} and {} more are obsolete)", more.len()),
        };
        let more = match a.more {
            0 => String::new(),
            1 => " and 1 more rule".to_string(),
            n => format!(" and {n} more rules"),
        };
        let (event, rule) = &a.rule;
        out.push(crate::check::model_diag(
            &own.model,
            Severity::Warning,
            Code::NoSelection,
            format!(
                "events '{event}': out_of_scope ({rule}){more}: no item of type '{ty}' is in force{which}, so selected(\"{ty}\") is true of nothing: write a selection item; if the project uses nothing, say so in one"
            ),
        ));
    }
    out
}

/// The selections that a rule of `defs` reads and that find nothing though they ask, each with
/// its file: an answer that a project may give, so a note. Not while something else says why:
/// it is not known, a project it asks is not there or is another version, or a name is gone.
pub(crate) fn empty(world: &World, defs: &[&EventType]) -> Vec<(String, String)> {
    let own = world.own().project;
    let asked = asked(world, defs);
    if asked.is_empty() {
        return Vec::new();
    }
    let Ok(sel) = Selections::of(world) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in sel.items.iter().filter(|s| s.selected.is_empty()) {
        let it = &own.items[s.item];
        let there = |k: &usize| world.member(*k).is_some() && !world.other_version(*k);
        if !asked.contains_key(&it.item_type)
            || sel.unknown.iter().any(|u| u.item == Some(s.item))
            || !s.looks_in.iter().all(there)
            || !gone(world, s, &s.looks_in).is_empty()
        {
            continue;
        }
        let queries = own
            .queries
            .iter()
            .filter(|q| q.item == Some(s.item))
            .count();
        let (its, find) = match queries {
            // (A list without anything says nothing itself, as an item without a list.)
            0 => continue,
            1 => ("its query".to_string(), "finds"),
            n => (format!("its {n} queries"), "find"),
        };
        let over: Vec<&str> = (s.looks_in.iter())
            .map(|k| world.ids[*k].unwrap_or("this project"))
            .collect();
        let key = key_or_short(own, it);
        out.push((
            it.file.clone(),
            format!(
                "{key} selects nothing: {its} over {} {find} no item. Right only if this project uses nothing of {}",
                over.join(" and "),
                if over.len() == 1 { "it" } else { "them" }
            ),
        ));
    }
    out
}

/// The queries of the selections that a rule of `defs` reads which leave items out for want of a
/// value though they read as if they found them ([`Query::unset`]), each with its file: only the
/// author knows what was meant, so a note. Items that a selection of the type selects otherwise are
/// none, nor is anything said while it is not known what those select there.
pub(crate) fn unset(world: &World, defs: &[&EventType]) -> Vec<(String, String)> {
    let own = world.own().project;
    let asked = asked(world, defs);
    if asked.is_empty() {
        return Vec::new();
    }
    let Ok(sel) = Selections::of(world) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in &sel.items {
        let it = &own.items[s.item];
        if !asked.contains_key(&it.item_type) {
            continue;
        }
        let its = own.queries.iter().filter(|q| q.item == Some(s.item));
        for q in its.filter(|q| crate::refs::unanswered(world, q).is_none()) {
            let k = match q.spec.project {
                None => Some(0),
                Some(_) => crate::refs::asked(world, q),
            };
            let note = k.and_then(|k| unset_in(world, &sel, &it.item_type, k, &q.spec.q));
            let key = key_or_short(own, it);
            out.extend(note.map(|n| (it.file.clone(), format!("{key}, line {}: {n}", q.line))));
        }
    }
    out
}

/// What is noted of query `q` over project `k` in a selection item of type `ty`.
fn unset_in(world: &World, sel: &Selections, ty: &str, k: usize, q: &str) -> Option<String> {
    let known = !sel.unknown.iter().any(|u| u.ty == ty && u.concerns(k));
    if !known || world.other_version(k) {
        return None;
    }
    let selected = |r| sel.contains(ty, r).unwrap_or(true);
    Query::compile(q).ok()?.unset(world, k, &|r| !selected(r))
}

/// The same of a query that is to be written into a selection item of type `ty`; nothing where no
/// rule of the opened project reads such selections.
pub(crate) fn unset_by(world: &World, ty: &str, k: usize, q: &str) -> Option<String> {
    let events: Vec<&EventType> = world.own().project.model.events.iter().collect();
    if !asked(world, &events).contains_key(ty) {
        return None;
    }
    unset_in(world, &*Selections::of(world).ok()?, ty, k, q)
}

/// What is not read or has no answer, on which what is selected of a project in `asked` depends:
/// each place once.
fn unread(world: &World, sel: &Selections, asked: &BTreeMap<String, Asked>) -> Vec<Diagnostic> {
    let own = world.own().project;
    let concerns = |u: &&crate::query::Unknown| {
        (asked.get(&u.ty)).is_some_and(|a| a.projects.iter().any(|&k| u.concerns(k)))
    };
    let mut out: Vec<Diagnostic> = Vec::new();
    let mut known: Vec<&crate::query::Unknown> = Vec::new();
    for u in sel.unknown.iter().filter(concerns) {
        // Of an item whose type is not known: once, for the first type it may be of.
        let at = |x: &&crate::query::Unknown| (&x.file, x.line, x.col) == (&u.file, u.line, u.col);
        if known.iter().any(at) {
            continue;
        }
        known.push(u);
        let it = u.item.map(|i| &own.items[i]);
        let key = it.map(|it| key_or_short(own, it));
        // Of a mistake shown over several lines the first says what it is.
        let why = u.why.lines().next().unwrap_or_default();
        let end = "is not known, so the rules that read it leave nothing out of this run";
        let message = match (&key, it.is_some_and(|it| it.item_type == u.ty)) {
            (Some(key), true) => {
                let of = (u.project.and_then(|k| world.ids[k]))
                    .map(|p| format!(" of {p}"))
                    .unwrap_or_default();
                format!("{why}; what {key} selects{of} {end}")
            }
            _ => {
                let this = match why.ends_with('?') {
                    true => " This",
                    false => "; this",
                };
                format!(
                    "{why}{this} may be an item of type '{}': what the project selects {end}",
                    u.ty
                )
            }
        };
        out.push(Diagnostic {
            file: u.file.clone(),
            line: u.line,
            col: u.col,
            severity: Severity::Error,
            code: Code::InvalidQuery,
            message,
            item: key,
        });
    }
    out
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
/// are now, naming what came and went since ([`Changes`]).
fn stale(world: &World, s: &Selecting) -> Option<Diagnostic> {
    let own = world.own().project;
    let it = &own.items[s.item];
    let changes = Changes::of(world, s.item)?;
    let then = match changes.waits {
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
            "its selection changed since it was written ({}): the rules judge the run by what it selects now; {then}",
            changes.words()
        ),
        item: Some(key_or_short(own, it)),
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
    }

    /// <tyr-item id="d3a95e61-7c08-4b2f-9e14-58f0c7b2d6a3" type="unittest">
    /// What `check` and `events` say of the selections costs a look at the product they are of:
    /// with 16 times as many items there, all of them left out for want of a status, and 16 more
    /// listed projects as large, the work grows as the product does.
    /// <tyr-link type="verifies" target="d757a4fc-09fe-4c73-941a-ce82f29269e6"></tyr-link>
    /// <tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn selections_cost_a_look_at_their_product() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let model = "items:
  - {name: scope, selection: true}
event_sources: [{name: rig, default_event: result}]
events:
  - name: result
    sources: [rig]
    targets: ['demo/p0:req']
    fields: [{name: status, type: string}]
    outcome: {field: status, pass: [passed]}
    out_of_scope: [{items: '!selected(\"scope\")', reason: Not ordered.}]
";
        let text = "<tyr-item id=\"ffff0000-0000-4000-8000-0000000000d1\" type=\"scope\">\nPart\n\n<tyr-table columns=\"key\">\n<tyr-query project=\"demo/p0\" q='status != \"rejected\"'/>\n</tyr-table>\n</tyr-item>\n";
        let make = |n, others| crate::growth::with_projects(&top, (n, others), model, text);
        let (small, large) = (make(20, 1), make(320, 16));
        let look = |ws: &Workspace, n: usize| {
            let snap = ws.snapshot();
            let world = snap.world();
            let defs: Vec<_> = ws.project().model.events.iter().collect();
            assert_eq!(super::selections(&world, &defs), []);
            assert_eq!(super::empty(&world, &defs).len(), 1);
            let notes = super::unset(&world, &defs);
            let want = format!(": {n} items without a status are not found");
            assert!(notes[0].1.contains(&want), "{notes:?}");
        };
        let g = crate::growth::growth(20, || look(&small, 20), || look(&large, 320));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
