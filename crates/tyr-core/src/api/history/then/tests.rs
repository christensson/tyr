use std::path::Path;

use crate::api::diff::{DiffArgs, DiffResult, diff};
use crate::api::history::{ImpactArgs, LogArgs, impact, log, take_parsed};
use crate::api::{Access, Workspace};
use crate::vcs::testing::{git, has_git};

const MODEL: &str = concat!(
    "vcs: git\nitems:\n",
    "  - {name: sys, fields: [{name: no, type: string}, ",
    "{name: label, derive: 'S-{no}', unique: true}]}\n",
    "  - {name: sw}\n",
    "links:\n  - {name: refines, from: sw, to: sys, direction: up}\n",
);

fn id(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-000000000000")
}

/// The items 1 to `n`, numbered from `first`.
fn sys(n: usize, first: usize) -> String {
    (1..=n)
        .map(|i| {
            let (id, no) = (id(i), first + i);
            format!("<tyr-item id=\"{id}\" type=\"sys\" no=\"{no}\">\nText.\n</tyr-item>\n\n")
        })
        .collect()
}

/// `n` items, each with a link to one of [`sys`] when `linked`.
fn sw(n: usize, linked: bool, text: &str) -> String {
    (1..=n)
        .map(|i| {
            let link = match linked {
                true => format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(i)),
                false => String::new(),
            };
            let id = id(1000 + i);
            format!("<tyr-item id=\"{id}\" type=\"sw\">\n{text}\n{link}</tyr-item>\n\n")
        })
        .collect()
}

fn commit(dir: &Path, tag: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", tag]);
    git(dir, &["tag", tag]);
}

fn names(r: &DiffResult) -> Vec<String> {
    (r.items.iter().flat_map(|d| &d.links))
        .map(|l| l.item.as_ref().expect("a target").name())
        .collect()
}

/// <tyr-item id="e91b7c35-0d6a-4f82-b714-63c8d5a20fe7" type="unittest">
/// The targets of 30 links that two versions differ in, all in one file changed and then moved
/// since, are named as the version had them, a derived key too, and the file is parsed once for
/// them all; a file that is as it was is not parsed.
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_is_read_once_for_all_its_items() {
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    write("tyr-model.yaml", MODEL);
    write("sys.md", &sys(30, 100));
    write("sw.md", &sw(30, false, "Text."));
    git(dir, &["init", "-q"]);
    commit(dir, "A");
    write("sw.md", &sw(30, true, "Text."));
    commit(dir, "B");
    let expected: Vec<String> = (1..=30).map(|i| format!("S-{}", 100 + i)).collect();
    let parsed = |args: &DiffArgs| {
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        take_parsed();
        assert_eq!(names(&diff(&ws, args).unwrap()), expected);
        let all = take_parsed();
        all.iter().filter(|f| f.ends_with("sys.md")).count()
    };
    let versions = DiffArgs {
        base: Some("A".into()),
        head: Some("B".into()),
        ..DiffArgs::default()
    };
    let of_b = DiffArgs {
        commit: Some("B".into()),
        ..DiffArgs::default()
    };
    assert_eq!((parsed(&versions), parsed(&of_b)), (0, 0));
    write("sys.md", &sys(30, 200));
    assert_eq!((parsed(&versions), parsed(&of_b)), (1, 1));
    std::fs::rename(dir.join("sys.md"), dir.join("moved-sys.md")).unwrap();
    commit(dir, "C");
    assert_eq!((parsed(&versions), parsed(&of_b)), (1, 1));

    // Each commit of a log by what its own version had.
    write("sw.md", &sw(30, false, "Text."));
    commit(dir, "D");
    let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let args = LogArgs {
        patch: true,
        ..LogArgs::default()
    };
    let commits = log(&ws, &args).unwrap().commits;
    let of = |summary: &str| {
        let c = commits.iter().find(|c| c.commit.summary == summary);
        let links = c.unwrap().diffs.iter().flat_map(|d| &d.links);
        links
            .map(|l| l.item.as_ref().unwrap().name())
            .collect::<Vec<_>>()
    };
    let later: Vec<String> = (1..=30).map(|i| format!("S-{}", 200 + i)).collect();
    assert_eq!((of("B"), of("D")), (expected, later));
}

/// <tyr-item id="2f60d8ac-b417-4e93-85d2-9a7c1e3b60f4" type="unittest">
/// The items that a change between two versions reaches, and what they are reached by, are named
/// as the newer version had them; one that neither had is named as it is now.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_names_items_of_the_head() {
    if !has_git() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let dir = d.path();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    let model = MODEL.replace(
        "{name: sw}",
        "{name: sw, fields: [{name: key, type: string, unique: true}]}",
    );
    let of = |n: usize, key: &str| {
        let text = sw(1, true, "Text.").replace(&id(1001), &id(1000 + n));
        text.replace("type=\"sw\"", &format!("type=\"sw\" key=\"{key}\""))
    };
    write("tyr-model.yaml", &model);
    write("sys.md", &sys(1, 100));
    write("sw.md", &of(1, "SW-1"));
    git(dir, &["init", "-q"]);
    commit(dir, "A");
    write("sys.md", &sys(1, 200));
    commit(dir, "B");
    write("sys.md", &sys(1, 300));
    write("sw.md", &(of(1, "SW-9") + &of(2, "SW-1")));
    let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let args = ImpactArgs {
        base: Some("A".into()),
        head: Some("B".into()),
        ..ImpactArgs::default()
    };
    let found = impact(&ws, &args).unwrap().affected;
    let found: Vec<(String, String, String)> = (found.iter())
        .map(|a| (a.item.id.clone(), a.item.name(), a.via.clone()))
        .collect();
    let row = |n: usize| (id(1000 + n), "SW-1".to_string(), "S-201".to_string());
    assert_eq!(found, [row(1), row(2)]);
}
