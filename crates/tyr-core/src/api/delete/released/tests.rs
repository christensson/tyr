//! Tests of what `delete` keeps because a release holds it.

use super::super::*;
use crate::api::Access;
use crate::vcs::testing::{commit_all, file_url, git, has_git};
use crate::vcs::{take_runs, take_runs_in};
use std::path::Path;

fn id(n: usize) -> String {
    format!("{n:08}-0000-4000-8000-000000000000")
}

fn item(n: usize) -> String {
    format!(
        "<tyr-item id=\"{}\" type=\"req\">\nText {n}.\n<tyr-field name=\"key\">R-{n}</tyr-field>\n</tyr-item>\n\n",
        id(n)
    )
}

fn model(vcs: &str) -> String {
    format!(
        "{vcs}items:\n  - name: req\n    files: [markdown, rust]\n    fields:\n      - {{name: key, type: string, unique: true}}\nlinks:\n  - {{name: refines, from: req, to: req}}\n"
    )
}

/// A repository with one commit per entry, each the files it writes.
fn repo(vcs: &str, commits: &[&[(&str, String)]]) -> Option<tempfile::TempDir> {
    if !has_git() {
        return None;
    }
    let d = tempfile::tempdir().unwrap();
    git(d.path(), &["init", "-q"]);
    commit(d.path(), &[("tyr-model.yaml", model(vcs))]);
    for files in commits {
        commit(d.path(), files);
    }
    Some(d)
}

fn commit(dir: &Path, files: &[(&str, String)]) {
    let files = (files.iter())
        .map(|(f, t)| (f.to_string(), t.clone()))
        .collect();
    commit_all(dir, &[("c".into(), files)]);
}

fn open(dir: &Path) -> Workspace {
    Workspace::open(dir, Access::ReadWrite).unwrap()
}

fn args(items: &[&str]) -> DeleteArgs {
    DeleteArgs {
        shown: None,
        items: items.iter().map(|s| s.to_string()).collect(),
        expected: Vec::new(),
        force: false,
        keep_text: false,
    }
}

fn refusal(dir: &Path, items: &[&str]) -> String {
    let before = std::fs::read_to_string(dir.join("a.md")).unwrap_or_default();
    let e = run(&mut open(dir), &args(items)).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::NotAllowed);
    let after = std::fs::read_to_string(dir.join("a.md")).unwrap_or_default();
    assert_eq!(before, after, "nothing is written");
    e.message
}

const VCS: &str = "vcs: git\n";

/// <tyr-item id="c4ffae5c-9900-4331-a608-58555ae295bd" type="unittest">
/// An item that a tag holds is refused, naming the newest tag that does and `obsolete`, also with
/// `keep_text`, and goes with `force`; one made after the last tag, or only on a branch, goes
/// without a word. Nothing is looked at with `force`.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_tag_holds_stays() {
    let one = [("a.md", item(1))];
    let two = [("a.md", item(1) + &item(2))];
    let Some(d) = repo(VCS, &[&one, &one, &two]) else {
        return;
    };
    let dir = d.path();
    git(dir, &["tag", "v1.0", "HEAD~2"]);
    git(dir, &["tag", "-a", "-m", "x", "v2.0", "HEAD~1"]);
    git(dir, &["branch", "release"]);
    assert_eq!(
        refusal(dir, &["R-1"]),
        "R-1 is in v2.0: retire it (`tyr obsolete R-1`), so that its key is not given again, or delete all the same (`tyr delete R-1 --force`)"
    );
    let keep = DeleteArgs {
        keep_text: true,
        ..args(&["R-1"])
    };
    let e = run(&mut open(dir), &keep).unwrap_err();
    assert!(
        e.message.contains("(`tyr delete R-1 --keep-text --force`)"),
        "{e}"
    );
    // One refused: none goes.
    let said = refusal(dir, &["R-2", "R-1"]);
    assert!(said.starts_with("R-1 is in v2.0: retire it"), "{said}");
    let r = run(&mut open(dir), &args(&["R-2"])).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
    let force = DeleteArgs {
        force: true,
        ..args(&["R-1"])
    };
    let mut ws = open(dir);
    take_runs();
    let r = run(&mut ws, &force).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
    let looked = take_runs();
    assert!(looked.iter().all(|a| a[0] != "for-each-ref"), "{looked:?}");
}

/// <tyr-item id="1ce994cd-fb4c-48ce-98bb-cd74456e06a1" type="unittest">
/// A released item is known by its id: with another key, in another file or folder, also outside
/// the project, only in an older tag or one of another branch. A tag that only links to an id, or
/// names it in a text, holds no item of it.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn a_release_is_known_by_the_id() {
    let link = format!(
        "See {}.\n\n{}",
        id(4),
        item(1).replace(
            "</tyr-item>",
            &format!(
                "<tyr-link type=\"refines\" target=\"{}\"></tyr-link>\n</tyr-item>",
                id(4)
            )
        )
    );
    let Some(d) = repo(
        VCS,
        &[
            &[("old/b.md", item(2).replace("R-2", "OLD-2"))],
            &[("old/b.md", String::new()), ("a.md", link)],
        ],
    ) else {
        return;
    };
    let dir = d.path();
    git(dir, &["tag", "v1", "HEAD~1"]);
    git(dir, &["tag", "v2"]);
    // On a branch of its own, tagged there.
    git(dir, &["checkout", "-q", "-b", "side"]);
    std::fs::write(dir.join("side.md"), item(3)).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "side"]);
    git(dir, &["tag", "v1.1"]);
    git(dir, &["checkout", "-q", "main"]);
    git(dir, &["tag", "of-a-file", "HEAD:a.md"]);
    std::fs::write(dir.join("a.md"), item(2) + &item(3) + &item(4)).unwrap();
    for (key, tag) in [("R-2", "v1"), ("R-3", "v1.1")] {
        let said = refusal(dir, &[key]);
        assert!(said.starts_with(&format!("{key} is in {tag}: ")), "{said}");
    }
    let both = refusal(dir, &["R-2", "R-3", "R-4"]);
    assert!(
        both.starts_with(
            "R-2 is in v1; R-3 is in v1.1: retire each (`tyr obsolete ITEM`), so that their keys"
        ),
        "{both}"
    );
    let r = run(&mut open(dir), &args(&["R-4"])).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
}

/// <tyr-item id="7a037af2-39a6-4c11-ba66-00858f9e28e5" type="unittest">
/// A project in a folder of its repository: a tag from before the project was moved there, its
/// files elsewhere, holds its items.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_moved_in_its_repository() {
    let Some(d) = repo(VCS, &[&[("a.md", item(1))]]) else {
        return;
    };
    let dir = d.path();
    git(dir, &["tag", "v1"]);
    std::fs::create_dir(dir.join("sub")).unwrap();
    git(dir, &["mv", "a.md", "tyr-model.yaml", "sub"]);
    git(dir, &["commit", "-qm", "move"]);
    let said = refusal(&dir.join("sub"), &["R-1"]);
    assert!(said.starts_with("R-1 is in v1: "), "{said}");
    git(dir, &["tag", "v2"]);
    let said = refusal(&dir.join("sub"), &["R-1"]);
    assert!(said.starts_with("R-1 is in v2: "), "{said}");
}

/// <tyr-item id="0a1c62e2-f1c6-4cba-a7e5-3f8fa3e14e0c" type="unittest">
/// A released item that a reference names is refused for both reasons at once, since one `force`
/// overrides both. An obsolete one is told to be left there.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn released_and_named() {
    let named = format!("See <tyr-ref target=\"{}\">R-1</tyr-ref>.\n\n", id(1));
    let Some(d) = repo(VCS, &[&[("a.md", named + &item(1))]]) else {
        return;
    };
    git(d.path(), &["tag", "v1"]);
    let said = refusal(d.path(), &["R-1"]);
    assert!(said.starts_with("R-1 is in v1: retire it"), "{said}");
    assert!(said.contains(". Besides, "), "{said}");
    assert!(said.contains("remove those references first"), "{said}");
    let look = look(&open(d.path()), "R-1").unwrap();
    assert_eq!((look.force, look.released.as_deref()), (true, Some("v1")));
    assert_eq!(look.named.len(), 1);
    let obsolete = item(1).replace("type=\"req\"", "type=\"req\" obsolete=\"true\"");
    std::fs::write(d.path().join("a.md"), obsolete).unwrap();
    let said = refusal(d.path(), &["R-1"]);
    assert!(
        said.starts_with("R-1 is in v1: obsolete already: leave it there, so that its key"),
        "{said}"
    );
}

/// <tyr-item id="33db7eba-4b2d-499a-88ff-dff539cdea69" type="unittest">
/// An item in a source file goes though released, and so does one of two with the same id, whose
/// id stays; without `vcs` git is not asked, and without a tag nothing is said.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_not_refused() {
    let code = item(1)
        .lines()
        .map(|l| format!("/// {l}\n"))
        .collect::<String>()
        + "fn a() {}\n";
    let Some(d) = repo(
        VCS,
        &[&[("a.rs", code), ("a.md", item(2)), ("b.md", item(2))]],
    ) else {
        return;
    };
    let dir = d.path();
    git(dir, &["tag", "v1"]);
    let r = run(&mut open(dir), &args(&["R-1"])).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
    let r = run(&mut open(dir), &args(&["b.md:1"])).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
    // The last one with the id is released.
    assert!(refusal(dir, &["R-2"]).starts_with("R-2 is in v1: "));
    std::fs::write(dir.join("tyr-model.yaml"), model("")).unwrap();
    let mut ws = open(dir);
    take_runs();
    let r = run(&mut ws, &args(&["R-2"])).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
    assert_eq!(take_runs(), Vec::<Vec<String>>::new());

    let d = repo(VCS, &[&[("a.md", item(1))]]).unwrap();
    let r = run(&mut open(d.path()), &args(&["R-1"])).unwrap();
    assert_eq!((r.deleted.len(), r.note), (1, None));
}

/// <tyr-item id="8364996d-9b18-4967-a7b3-24d3b38f0bbc" type="unittest">
/// Where it cannot be known, the item goes and the answer says so, as the look before it does: a
/// shallow clone whose tags do not hold it, and a folder that is no repository. A shallow clone
/// whose tag holds it refuses.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn what_cannot_be_known_is_said() {
    let Some(d) = repo(
        VCS,
        &[&[("a.md", item(1))], &[("a.md", item(1) + &item(2))]],
    ) else {
        return;
    };
    git(d.path(), &["tag", "v1", "HEAD~1"]);
    let c = tempfile::tempdir().unwrap();
    let url = file_url(d.path());
    git(c.path(), &["clone", "-q", "--depth", "1", &url, "c"]);
    let clone = c.path().join("c");
    let says =
        "Whether a release holds it is not known: this clone holds only a part of the history";
    let look = look(&open(&clone), "R-1").unwrap();
    assert_eq!((look.force, look.released), (false, None));
    let warned = |s: &Say| s.warns && s.text.starts_with(says);
    assert!(look.says.iter().any(warned), "{:?}", look.says);
    let r = run(&mut open(&clone), &args(&["R-1"])).unwrap();
    let note = r.note.unwrap();
    assert!(note.starts_with(says), "{note}");
    assert!(note.contains("`git fetch --unshallow --tags`"), "{note}");
    git(&clone, &["tag", "v2"]);
    assert!(refusal(&clone, &["R-2"]).starts_with("R-2 is in v2: "));

    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), model(VCS)).unwrap();
    std::fs::write(d.path().join("a.md"), item(1)).unwrap();
    let r = run(&mut open(d.path()), &args(&["R-1"])).unwrap();
    assert_eq!(r.deleted.len(), 1);
    let note = r.note.unwrap();
    assert!(
        note.starts_with("Whether a release holds it is not known: "),
        "{note}"
    );
}

/// <tyr-item id="855f08e2-0694-4756-b676-169ed4aefdfb" type="unittest">
/// Git is asked as often about 100 items as about one, with 1 tag as with 30, and with 25 projects
/// that the model lists, none of which is asked.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn git_is_asked_a_fixed_number_of_times() {
    let all: String = (1..=100).map(item).collect();
    let Some(d) = repo(VCS, &[&[("z.md", "x\n".into())]]) else {
        return;
    };
    let dir = &d.path().join("p");
    git(d.path(), &["init", "-q", "p"]);
    let mut listed = String::from("id: p\nexternals:\n");
    for n in 0..25 {
        let user = format!("user{n}");
        git(d.path(), &["init", "-q", &user]);
        let files = [
            ("tyr-model.yaml", model(VCS) + &format!("id: {user}\n")),
            ("u.md", item(1000 + n)),
        ];
        commit(&d.path().join(&user), &files);
        listed += &format!("  - {{id: {user}, path: ../{user}}}\n");
    }
    commit(dir, &[("tyr-model.yaml", model(VCS) + &listed)]);
    for n in 0..30 {
        commit(dir, &[("z.md", format!("{n}\n"))]);
        git(dir, &["tag", &format!("v{n}")]);
    }
    std::fs::write(dir.join("a.md"), all).unwrap();
    let counted = |items: &[&str]| {
        let ws = open(dir);
        take_runs();
        let a = args(items);
        asked(&ws, &a).unwrap();
        let runs = take_runs_in();
        for (at, _) in &runs {
            assert!(at.ends_with("p"), "{at:?}");
        }
        runs.into_iter()
            .map(|(_, a)| a[0].clone())
            .collect::<Vec<_>>()
    };
    let one = counted(&["R-1"]);
    let keys: Vec<String> = (1..=100).map(|n| format!("R-{n}")).collect();
    let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
    assert_eq!(counted(&keys), one);
    eprintln!("{one:?}");
    assert!(one.len() <= 6, "{one:?}");
    for n in 1..30 {
        git(dir, &["tag", "-d", &format!("v{n}")]);
    }
    assert!(counted(&["R-1"]).len() <= one.len());
}

/// <tyr-item id="759c7214-c15d-4227-a4d7-7568bf098926" type="unittest">
/// A released item is found however its id was written, in upper case, without hyphens or with
/// spaces, in the newest tag and in an older one, and in a file of another name: one that is
/// no document now, or a copy with the same bytes.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn a_release_however_it_was_written() {
    let long = "abcdefab-0000-4000-8000-000000000001";
    let text = |written: &str| item(1).replace(&id(1), written);
    for written in [
        long.to_uppercase(),
        long.replace('-', ""),
        format!(" {long} "),
    ] {
        let Some(d) = repo(VCS, &[&[("a.md", text(&written))]]) else {
            return;
        };
        let dir = d.path();
        git(dir, &["tag", "v1"]);
        assert!(refusal(dir, &["R-1"]).starts_with("R-1 is in v1: "));
        std::fs::write(dir.join("a.md"), text(long)).unwrap();
        assert!(refusal(dir, &["R-1"]).starts_with("R-1 is in v1: "));
        commit(dir, &[("a.md", "x\n".into())]);
        git(dir, &["tag", "v2"]);
        std::fs::write(dir.join("a.md"), text(long)).unwrap();
        assert!(refusal(dir, &["R-1"]).starts_with("R-1 is in v1: "));
    }
    let gone = [("a.bak", "x\n".into()), ("b.md", "x\n".into())];
    let files = [("a.bak", item(1)), ("b.md", item(1)), ("c.txt", item(2))];
    let d = repo(VCS, &[&files, &gone, &[("c.txt", "y\n".into())]]).unwrap();
    git(d.path(), &["tag", "v1", "HEAD~2"]);
    git(d.path(), &["tag", "v2"]);
    std::fs::write(d.path().join("a.md"), item(1) + &item(2)).unwrap();
    for key in ["R-1", "R-2"] {
        let said = refusal(d.path(), &[key]);
        assert!(said.starts_with(&format!("{key} is in v1: ")), "{said}");
    }
}

/// <tyr-item id="bf1d03b1-0827-431f-a513-dbf13cb9ded7" type="unittest">
/// An item tagged after the question of a UI was shown stays, though `force` was sent since a
/// reference names it; with the tag that was shown it goes.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[test]
fn a_tag_that_was_not_shown() {
    let Some(d) = repo(VCS, &[&[("a.md", item(1))]]) else {
        return;
    };
    git(d.path(), &["tag", "v1"]);
    let confirmed = |shown: &str| DeleteArgs {
        force: true,
        shown: Some(shown.into()),
        ..args(&["R-1"])
    };
    for shown in ["", "v0"] {
        let e = run(&mut open(d.path()), &confirmed(shown)).unwrap_err();
        assert_eq!(e.message, "R-1 is in v1 by now: nothing deleted");
    }
    let r = run(&mut open(d.path()), &confirmed("v1")).unwrap();
    assert_eq!(r.deleted.len(), 1);
}

/// <tyr-item id="ec401e37-2c8a-4db7-a8ee-0e6ab3fe2eb8" type="unittest" runs_on="linux">
/// A document in a tag whose name is no Unicode is not passed over: in the newest tag the
/// answer says that it cannot be read, in an older one the item is refused.
/// <tyr-link type="verifies" target="92a775fb-5874-4bdd-ba60-b3f0dbe4fa0e"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
fn a_file_name_that_is_no_unicode() {
    use std::os::unix::ffi::OsStrExt;
    let Some(d) = repo(VCS, &[]) else {
        return;
    };
    let dir = d.path();
    let odd = dir.join(std::ffi::OsStr::from_bytes(b"sm\xf6r.md"));
    std::fs::write(&odd, item(1) + &item(2)).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "odd"]);
    git(dir, &["tag", "old"]);
    std::fs::remove_file(&odd).unwrap();
    std::fs::write(dir.join("a.md"), item(1) + &item(2)).unwrap();
    let r = run(&mut open(dir), &args(&["R-2"])).unwrap();
    let note = r.note.unwrap();
    assert!(note.contains("in old cannot be read"), "{note}");
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-qm", "gone"]);
    std::fs::write(dir.join("a.md"), "x\n").unwrap();
    git(dir, &["commit", "-qam", "none"]);
    // Both of one second: git gives them by their names.
    git(dir, &["tag", "new"]);
    std::fs::write(dir.join("a.md"), item(1)).unwrap();
    let said = refusal(dir, &["R-1"]);
    assert!(said.starts_with("R-1 is in an older tag: "), "{said}");
}
