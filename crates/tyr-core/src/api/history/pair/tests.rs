use std::path::Path;

use super::super::{ImpactArgs, LogArgs, impact, log};
use super::*;
use crate::api::diff::{DiffArgs, diff};
use crate::api::report::{ReportArgs, report};
use crate::api::{Access, Workspace};
use crate::vcs::testing::{git, has_git};

const MODEL: &str = "vcs: git\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n  - {name: test, fields: [{name: key, type: string, unique: true}]}\nlinks:\n  - {name: verifies, from: test, to: req, direction: up}\n";

fn id(c: char) -> String {
    format!("{}-0000-4000-8000-000000000000", c.to_string().repeat(8))
}

/// An item: the letter of its id, its key (`-`: none) and its text.
fn item(c: char, key: &str, text: &str) -> String {
    let key = match key {
        "-" => String::new(),
        key => format!(" key=\"{key}\""),
    };
    let id = id(c);
    format!("<tyr-item id=\"{id}\" type=\"req\"{key}>\n{text}\n</tyr-item>\n\n")
}

/// A test that links to the id of letter `a`.
fn test() -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"test\" key=\"T-1\">\nTests.\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
        id('f'),
        id('a')
    )
}

struct Repo(tempfile::TempDir);

impl Repo {
    fn new() -> Option<Repo> {
        if !has_git() {
            return None;
        }
        let r = Repo(tempfile::tempdir().unwrap());
        git(r.dir(), &["init", "-q"]);
        r.write("tyr-model.yaml", MODEL);
        r.write("t.md", &test());
        Some(r)
    }

    fn dir(&self) -> &Path {
        self.0.path()
    }

    /// Writes `file`, or removes it where `text` is empty.
    fn write(&self, file: &str, text: &str) {
        let path = self.dir().join(file);
        match text.is_empty() {
            true => std::fs::remove_file(path).unwrap(),
            false => std::fs::write(path, text).unwrap(),
        }
    }

    fn commit(&self, summary: &str, files: &[(&str, String)]) {
        for (file, text) in files {
            self.write(file, text);
        }
        git(self.dir(), &["add", "-A"]);
        git(self.dir(), &["commit", "-qm", summary]);
    }

    fn open(&self) -> Workspace {
        Workspace::open(self.dir(), Access::ReadOnly).unwrap()
    }

    /// What `diff` tells between two versions (`None`: the files), and that `impact` tells
    /// the same.
    fn told(&self, base: &str, head: Option<&str>) -> Vec<String> {
        let ws = self.open();
        let (base, head) = (Some(base.to_string()), head.map(str::to_string));
        let args = DiffArgs {
            base: base.clone(),
            head: head.clone(),
            ..Default::default()
        };
        let row = |change: String, it: &crate::api::ItemSummary| {
            let key = it.key.as_deref().unwrap_or("-");
            format!("{} {key} {}", change.to_lowercase(), it.file)
        };
        let mut told: Vec<String> = (diff(&ws, &args).unwrap().items.iter())
            .map(|d| row(format!("{:?}", d.change), &d.item))
            .collect();
        told.sort();
        let args = ImpactArgs {
            base,
            head,
            ..Default::default()
        };
        let i = impact(&ws, &args).unwrap();
        let mut same: Vec<String> = (i.changed.iter())
            .map(|c| row(format!("{:?}", c.change), &c.item))
            .collect();
        same.sort();
        assert_eq!(told, same, "impact tells something else");
        let affected: Vec<_> = i.affected.iter().map(|a| a.item.key.clone()).collect();
        let a = (i.changed.iter()).any(|c| c.affects && c.item.id == id('a'));
        assert_eq!(affected, vec![Some("T-1".to_string()); usize::from(a)]);
        told
    }

    /// What the log of `item` (the project's: `None`) says, page by page of `limit` commits.
    fn log(&self, item: &str, limit: usize) -> (String, Vec<String>) {
        let ws = self.open();
        let (mut words, mut all, mut next) = (String::new(), Vec::new(), None);
        loop {
            let args = LogArgs {
                item: Some(item.to_string()),
                limit: Some(limit),
                patch: true,
                next,
                ..Default::default()
            };
            let r = log(&ws, &args).unwrap();
            words = r.gone.unwrap_or(words);
            for c in &r.commits {
                let of: Vec<&str> = (c.diffs.iter())
                    .map(|d| d.item.key.as_deref().unwrap_or("-"))
                    .collect();
                all.push(format!("{}: {}", c.commit.summary, of.join(" ")));
            }
            next = r.next;
            if next.is_none() {
                return (words, all);
            }
        }
    }
}

/// <tyr-item id="916f2cc4-c70c-4f97-95c0-ef731f472e8d" type="unittest">
/// Two items with one id are told as themselves by `diff` and `impact`, between commits, in
/// either direction, and the files: one added, removed, moved, changed beside the other one, or
/// given an id of its own; what links to the id is affected. One that has its id alone is one
/// item, whatever changes in it.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn two_items_with_one_id_are_told_apart() {
    let Some(r) = Repo::new() else { return };
    let one = |text: &str| item('a', "R-1", text);
    let two = |text: &str| item('a', "R-2", text);
    // Each with the files it writes, and what it is told to do.
    type Step<'s> = (Vec<(&'s str, String)>, Vec<&'s str>);
    let steps: Vec<Step> = vec![
        (vec![("a.md", one("One."))], vec![]),
        // The copy comes alone, and with a change of the other one.
        (vec![("b.md", two("Two."))], vec!["added R-2 b.md"]),
        (vec![("b.md", String::new())], vec!["removed R-2 b.md"]),
        (
            vec![("a.md", one("One, more.")), ("b.md", two("Two."))],
            vec!["added R-2 b.md", "modified R-1 a.md"],
        ),
        // Both change, one moves, both stand in one file.
        (
            vec![("a.md", one("One.")), ("b.md", two("Two, more."))],
            vec!["modified R-1 a.md", "modified R-2 b.md"],
        ),
        (
            vec![("a.md", String::new()), ("c.md", one("One."))],
            vec!["modified R-1 c.md"],
        ),
        (
            vec![
                ("c.md", String::new()),
                ("b.md", two("Two.") + &one("One.")),
            ],
            vec!["modified R-1 b.md", "modified R-2 b.md"],
        ),
        // One is removed while the other one changes.
        (
            vec![("b.md", one("One, again."))],
            vec!["modified R-1 b.md", "removed R-2 b.md"],
        ),
        // The copy gets an id of its own, in the commit that changes the other one.
        (vec![("d.md", two("Two."))], vec!["added R-2 d.md"]),
        (
            vec![("b.md", one("One.")), ("d.md", item('b', "R-2", "Two."))],
            vec!["added R-2 d.md", "modified R-1 b.md", "removed R-2 d.md"],
        ),
        // Without keys: by the file, and in one file by the text.
        (
            vec![("e.md", item('a', "-", "Three.") + &item('a', "-", "Four."))],
            vec!["added - e.md", "added - e.md"],
        ),
        (
            vec![("e.md", item('a', "-", "Four."))],
            vec!["removed - e.md"],
        ),
        (vec![("e.md", String::new())], vec!["removed - e.md"]),
        // An id that one item has alone: one item, whatever changes.
        (
            vec![("b.md", String::new()), ("g.md", item('a', "R-9", "Nine."))],
            vec!["modified R-9 g.md"],
        ),
    ];
    for (n, (files, want)) in steps.iter().enumerate() {
        for (file, text) in files {
            r.write(file, text);
        }
        if n > 0 {
            assert_eq!(r.told("HEAD", None), *want, "step {n}, not committed");
        }
        r.commit(&format!("step {n}"), &[]);
        if n == 0 {
            continue;
        }
        assert_eq!(r.told("HEAD~1", Some("HEAD")), *want, "step {n}");
        // The other way round: the same items, added and removed swapped.
        let back: Vec<String> = (r.told("HEAD", Some("HEAD~1")).iter())
            .map(|t| t.split(' ').take(2).collect::<Vec<_>>().join(" "))
            .collect();
        let mut swapped: Vec<String> = (want.iter())
            .map(|t| {
                let (change, rest) = t.split_once(' ').unwrap();
                let key = rest.split(' ').next().unwrap();
                match change {
                    "added" => format!("removed {key}"),
                    "removed" => format!("added {key}"),
                    _ => format!("{change} {}", if key == "R-9" { "R-1" } else { key }),
                }
            })
            .collect();
        swapped.sort();
        assert_eq!(back, swapped, "step {n}, the other way round");
    }
}

/// <tyr-item id="2dd944e0-3f6a-4932-adc2-aba67f170e4a" type="unittest">
/// The report of a change tells the removal of one of two items with one id, also when the file
/// of the other one is untouched, and `diff` of that one says that it did not change.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn the_report_of_a_change_tells_the_copy() {
    let Some(r) = Repo::new() else { return };
    r.commit(
        "base",
        &[
            ("a.md", item('a', "R-1", "One.")),
            ("b.md", item('a', "R-2", "Two.")),
        ],
    );
    r.write("b.md", "");
    let args = ReportArgs {
        base: Some("HEAD".into()),
        ..Default::default()
    };
    let said = report(&r.open(), &args).unwrap();
    let rows = said.changed.unwrap().rows;
    let rows: Vec<_> = (rows.iter())
        .map(|c| (c.change, c.item.key.as_deref()))
        .collect();
    assert_eq!(rows, [(crate::api::report::Change::Removed, Some("R-2"))]);
    assert_eq!(said.impact.unwrap().affected.rows.len(), 1);
    // Asked for by name: the one that stayed did not change.
    let of = |item: &str| {
        let args = DiffArgs {
            item: Some(item.into()),
            ..Default::default()
        };
        let d = diff(&r.open(), &args).unwrap().items.remove(0);
        (d.change, d.item.key.unwrap())
    };
    use crate::api::diff::ItemChange;
    assert_eq!(of("R-1"), (ItemChange::Unchanged, "R-1".into()));
    assert_eq!(of("R-2"), (ItemChange::Removed, "R-2".into()));
}

/// <tyr-item id="1de8ebb8-a923-409c-9b76-e1dd386ce00f" type="unittest">
/// Two items with one id in another project that this one uses: `impact` and the change report's
/// list of what this project rests on name the one that was removed, and the other as changed.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn two_items_with_one_id_in_another_project() {
    let Some(r) = Repo::new() else { return };
    std::fs::create_dir(r.dir().join("lib")).unwrap();
    r.write("lib/tyr-model.yaml", &format!("id: acme/lib\n{MODEL}"));
    let uses = "id: acme/app\nexternals:\n  - {id: acme/lib, path: lib}\n";
    r.write("tyr-model.yaml", &format!("{uses}{MODEL}"));
    let files = [
        ("lib/a.md", item('a', "R-1", "One.")),
        ("lib/b.md", item('a', "R-2", "Two.")),
        ("lib/c.md", item('a', "R-3", "Three.")),
    ];
    r.commit("base", &files);
    r.write("lib/a.md", &item('a', "R-1", "One, more."));
    r.write("lib/b.md", "");
    let ws = r.open();
    let changed = impact(&ws, &ImpactArgs::default()).unwrap().changed;
    let mut rows: Vec<_> = (changed.iter())
        .map(|c| (format!("{:?}", c.change), c.item.name()))
        .collect();
    rows.sort();
    let want = [("Modified", "R-1"), ("Removed", "R-2")].map(|(c, k)| (c.into(), k.to_string()));
    assert_eq!(rows, want);
    let args = ReportArgs {
        base: Some("HEAD".into()),
        ..Default::default()
    };
    let inputs = report(&ws, &args).unwrap().inputs.unwrap();
    let rows: Vec<_> = (inputs[0].changed.rows.iter())
        .map(|i| (format!("{:?}", i.change), i.item.name.clone()))
        .collect();
    assert_eq!(rows, want.map(|(c, k)| (c, format!("acme/lib:{k}"))));
}

/// <tyr-item id="a18e6ee3-8869-47b2-8fc7-af034d6ca050" type="unittest">
/// The log of an item that is gone, whose id another item had too, says so and lists its own
/// commits alone, each with its own diff, also page by page, under the key it had before, and
/// once the other one is gone as well; that of the other one lists its own.
/// <tyr-link type="verifies" target="da8e7620-2c92-4dd3-9417-d5da1cf4cded"></tyr-link>
/// </tyr-item>
#[test]
fn the_log_of_an_item_that_shared_its_id() {
    let Some(r) = Repo::new() else { return };
    let one = |text: &str| ("a.md", item('a', "R-1", text));
    let two = |key: &str, text: &str| ("b.md", item('a', key, text));
    r.commit("one", &[one("One.")]);
    r.commit("two and one", &[two("R-3", "Two."), one("One, more.")]);
    r.commit("rename", &[two("R-2", "Two.")]);
    r.commit("both", &[two("R-2", "Two, more."), one("One.")]);
    let all_of_one = ["both: R-1", "two and one: R-1", "one: R-1"];
    let of_two = ["both: R-2", "rename: R-2", "two and one: R-3"];
    let other = "its id is also that of R-1, another item";
    // Taken away, not committed.
    r.write("b.md", "");
    assert_eq!(
        r.log("R-1", 20),
        (String::new(), all_of_one.map(String::from).to_vec())
    );
    let said =
        format!("R-2 is not here any more: removed from the files, not committed yet; {other}");
    assert_eq!(r.log("R-2", 20), (said, of_two.map(String::from).to_vec()));
    r.commit("out", &[one("One, last.")]);
    r.commit("later", &[one("One, at last.")]);
    let mut all = vec!["later: R-1", "out: R-1"];
    all.extend(all_of_one);
    let mut gone = vec!["out: R-2"];
    gone.extend(of_two);
    for limit in [1, 2, 20] {
        let (words, commits) = r.log("R-1", limit);
        assert_eq!(
            (words.as_str(), &commits[..]),
            (
                "",
                &all.clone()
                    .into_iter()
                    .map(String::from)
                    .collect::<Vec<_>>()[..]
            )
        );
        for (name, before) in [("R-2", ""), ("R-3", "R-3 became R-2. ")] {
            let (words, commits) = r.log(name, limit);
            assert!(
                words.starts_with(&format!("{before}R-2 is not here any more: removed by ")),
                "{words}"
            );
            assert!(words.ends_with(&format!(" out; {other}")), "{words}");
            assert_eq!(commits, gone, "{name}, {limit}");
        }
    }
    // Gone as well, later: each is still told as itself.
    r.commit("both out", &[("a.md", String::new())]);
    let (words, commits) = r.log("R-2", 20);
    assert!(words.ends_with(&format!(" out; {other}")), "{words}");
    assert_eq!(commits, gone);
    // A key that one item changed, its id alone: it is that item now.
    r.commit("new", &[("n.md", item('c', "R-7", "Seven."))]);
    r.commit("another key", &[("n.md", item('c', "R-8", "Seven."))]);
    let (words, commits) = r.log("R-7", 20);
    assert_eq!(words, "no item is called R-7 any more: it is R-8 now");
    assert_eq!(commits, ["another key: R-8", "new: R-7"]);
}

/// <tyr-item id="767f00f5-b6d1-4a20-9681-54bb6856e493" type="unittest">
/// Items of one id in two versions are paired by key, else file, else text, and it is said
/// whether their keys tell; the work grows with the items, not with the pairs of them.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn pairs_are_found_step_by_step() {
    let ws = tempfile::tempdir().unwrap();
    std::fs::write(ws.path().join("tyr-model.yaml"), MODEL).unwrap();
    let ws = Workspace::open(ws.path(), Access::ReadOnly).unwrap();
    let model = &ws.project().model;
    let scan = |files: &[(&str, String)]| -> Vec<Item> {
        (files.iter())
            .flat_map(|(f, text)| super::super::scan_version(model, f, text.clone()).items)
            .collect()
    };
    let found = |before: &[(&str, String)], now: &[(&str, String)]| {
        let (b, n) = (scan(before), scan(now));
        pair(&copies(model, &b), &copies(model, &n))
    };
    let of = |key: &str, text: &str| item('a', key, text);
    // By key, wherever it stands; the other one is new.
    let p = found(
        &[("a.md", of("R-1", "One."))],
        &[("a.md", of("R-2", "One.")), ("b.md", of("R-1", "Two."))],
    );
    assert_eq!((p.both, p.now, p.sure), (vec![(0, 1)], vec![0], true));
    // A key changed in its file, beside one that stayed.
    let p = found(
        &[("a.md", of("R-1", "One.")), ("b.md", of("R-2", "Two."))],
        &[("a.md", of("R-1", "One.")), ("b.md", of("R-3", "Two."))],
    );
    assert_eq!((p.both, p.sure), (vec![(0, 0), (1, 1)], false));
    // Another key in another file is another item.
    let p = found(
        &[("a.md", of("R-1", "One.")), ("b.md", of("R-2", "Two."))],
        &[("a.md", of("R-1", "One.")), ("c.md", of("R-3", "Two."))],
    );
    assert_eq!((p.both, p.before, p.now), (vec![(0, 0)], vec![1], vec![1]));
    // Nothing tells: the first.
    let p = found(
        &[("a.md", of("R-1", "One."))],
        &[("b.md", of("R-2", "Two.")), ("c.md", of("R-3", "Three."))],
    );
    assert_eq!((p.both, p.now, p.sure), (vec![(0, 0)], vec![1], false));
    // One key twice tells nothing.
    let twice = of("R-1", "One.") + &of("R-1", "Two.");
    assert!(!found(&[("a.md", twice.clone())], &[("a.md", twice)]).sure);
    // Four times as many of one id: about four times the work.
    let work = |n: usize| {
        let all =
            |more: &str| -> String { (0..n).map(|k| of("-", &format!("{k}{more}"))).collect() };
        let (b, n) = (scan(&[("a.md", all(""))]), scan(&[("b.md", all(", more"))]));
        let (b, n) = (copies(model, &b), copies(model, &n));
        crate::growth::steps(|| pair(&b, &n)).1
    };
    let (small, large) = (work(100), work(400));
    assert!(large < 5 * small, "{small}, {large}");
}

/// <tyr-item id="26a7dc5a-d8a7-41a0-a57e-eabc7a9dccaa" type="unittest">
/// The log of an item goes on where it moved into the file of another one with its id, also where
/// that one went in the same commit; the log of one that a merge took away tells its own commits;
/// and an item that got another key and another file in one commit, its id alone, is that item
/// still.
/// <tyr-link type="verifies" target="da8e7620-2c92-4dd3-9417-d5da1cf4cded"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn logs_over_moves_and_merges_of_a_shared_id() {
    let one = |text: &str| item('a', "R-1", text);
    let two = |text: &str| item('a', "R-2", text);
    let Some(r) = Repo::new() else { return };
    r.commit("base", &[("a.md", one("One.")), ("b.md", two("Two."))]);
    r.commit("edit", &[("a.md", one("One, more."))]);
    r.commit(
        "into",
        &[
            ("a.md", String::new()),
            ("b.md", two("Two.") + &one("One, more.")),
        ],
    );
    r.commit("drop", &[("b.md", one("One, more."))]);
    assert_eq!(r.log("R-1", 20).1, ["into: R-1", "edit: R-1", "base: R-1"]);
    assert_eq!(r.log("R-2", 20).1, ["drop: R-2", "base: R-2"]);

    // The other one goes in the commit that brings this one into its file.
    let Some(r) = Repo::new() else { return };
    r.commit("base", &[("a.md", one("One.")), ("b.md", two("Two."))]);
    r.commit("swap", &[("a.md", String::new()), ("b.md", one("One."))]);
    assert_eq!(r.log("R-1", 20).1, ["swap: R-1", "base: R-1"]);
    let (words, commits) = r.log("R-2", 20);
    assert!(words.ends_with("another item"), "{words}");
    assert_eq!(commits, ["swap: R-2", "base: R-2"]);

    // A merge that both branches had the item before takes it away.
    let Some(r) = Repo::new() else { return };
    r.commit("base", &[("a.md", one("One.")), ("b.md", two("Two."))]);
    git(r.dir(), &["switch", "-qc", "side"]);
    r.commit("side", &[("s.md", item('b', "R-5", "Side."))]);
    git(r.dir(), &["switch", "-q", "-"]);
    r.commit("main", &[("m.md", item('c', "R-6", "Main."))]);
    git(r.dir(), &["merge", "-q", "--no-commit", "side"]);
    r.commit("merge", &[("b.md", String::new())]);
    let (words, commits) = r.log("R-2", 20);
    assert!(words.starts_with("R-2 is not here any more: "), "{words}");
    assert!(
        words.ends_with("merge; its id is also that of R-1, another item"),
        "{words}"
    );
    assert_eq!(commits, ["merge: R-2", "base: R-2"]);
    assert_eq!(r.log("R-1", 20).1, ["base: R-1"]);

    // No id is shared: moved and called otherwise in one commit, also into a file that was there.
    for there in [false, true] {
        let Some(r) = Repo::new() else { return };
        let (b, c) = (item('b', "R-5", "Five."), item('a', "R-9", "One."));
        r.commit(
            "base",
            &[
                ("a.md", one("One.")),
                (if there { "c.md" } else { "d.md" }, b.clone()),
            ],
        );
        r.commit(
            "move",
            &[
                ("a.md", String::new()),
                ("c.md", if there { b + &c } else { c }),
            ],
        );
        let (words, commits) = r.log("R-1", 20);
        assert_eq!(words, "no item is called R-1 any more: it is R-9 now");
        assert_eq!(commits, ["move: R-9", "base: R-1"]);
    }
}
