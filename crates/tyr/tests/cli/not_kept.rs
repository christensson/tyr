//! What a merge did not keep: `tyr diff --commit` of it, and what `tyr check` says beside its
//! report.

use std::path::Path;

use super::*;

const MODEL: &str = concat!(
    "vcs: git\n",
    "items:\n  - name: req\n    fields:\n",
    "      - {name: key, type: string, unique: true, required: true}\n",
    "      - {name: limit, type: int}\n",
    "      - {name: owner, type: string, suspect: false}\n",
    "      - {name: status, type: {type: enum, values: [draft, in_review, agreed], done: [agreed]}}\n",
    "links:\n  - {name: refines, from: req, to: req, review: true}\n",
);

fn item(n: usize, title: &str) -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"{n}{n}{n}{n}{n}{n}{n}{n}-0000-4000-8000-000000000000\" type=\"req\">\n```\n\n### {title}\n\nThe text of {title}.\n\n```xml tyr\n<tyr-field name=\"key\">S-{n}</tyr-field>\n<tyr-field name=\"limit\">{n}</tyr-field>\n</tyr-item>\n```\n"
    )
}

fn sure(p: &Path, args: &[&str]) {
    assert!(git(p, args), "git {args:?}");
}

fn commit(p: &Path, message: &str) {
    sure(p, &["add", "-A"]);
    sure(p, &["commit", "-q", "--allow-empty", "-m", message]);
}

fn ok(p: &Path, args: &[&str]) -> String {
    let r = tyr(p, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    r.stdout
}

/// What `check` says beside its report.
fn said(p: &Path) -> String {
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("ok: "), "{}{}", r.stdout, r.stderr);
    r.stderr
}

fn id(p: &Path, rev: &str) -> String {
    git_out(p, &["rev-parse", rev])[..8].to_string()
}

/// `not_kept` of `tyr diff --commit REV`.
fn not_kept(p: &Path, rev: &str) -> Value {
    let out = ok(p, &["diff", "--commit", rev, "--format", "json"]);
    serde_json::from_str::<Value>(&out).unwrap()["not_kept"].take()
}

/// The keys told, by branch in the order of the merge, with what the branch did.
fn told(p: &Path, rev: &str) -> Vec<String> {
    let v = not_kept(p, rev);
    let mut out = Vec::new();
    for s in v["sides"].as_array().into_iter().flatten() {
        for l in s["items"].as_array().unwrap() {
            let parts = l["parts"].as_array().into_iter().flatten();
            let parts: Vec<&str> = parts.map(|p| p.as_str().unwrap()).collect();
            let (what, key) = (l["change"].as_str().unwrap(), l["item"]["key"].as_str());
            out.push(
                format!("{what} {} {}", key.unwrap(), parts.join("+"))
                    .trim()
                    .to_string(),
            );
        }
    }
    for r in v["retired"].as_array().into_iter().flatten() {
        out.push(format!("retired {}", r["item"]["key"].as_str().unwrap()));
    }
    for d in v["dropped"].as_array().into_iter().flatten() {
        out.push(format!("dropped {}", d["item"]["key"].as_str().unwrap()));
    }
    out
}

/// A project of three items with its first commit on `main`, in `dir` of the repository.
fn repository(dir: &str) -> Option<(tempfile::TempDir, std::path::PathBuf)> {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let p = top.join(dir);
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
    let items = [item(1, "Flaps"), item(2, "Fan"), item(3, "Lamp")];
    std::fs::write(p.join("z.md"), format!("# Z\n\n{}", items.join("\n"))).unwrap();
    sure(&top, &["init", "-q", "-b", "main"]);
    commit(&top, "First");
    Some((d, p))
}

type Edit = fn(&Path);

/// `edit` committed on a new branch `name` from `from`.
fn branch(p: &Path, name: &str, from: &str, edit: Edit) {
    sure(p, &["switch", "-q", "-c", name, from]);
    edit(p);
    commit(p, name);
}

fn set(p: &Path, args: &[&str]) {
    ok(p, &[&["set"], args].concat());
}

/// <tyr-item id="0a7c2e95-4b18-4d6f-8f23-c5e9170d6b42" type="integrationtest">
/// A merge made with one side whole: `check` names beside its report what is gone of the other
/// branch, before the commit with the comparison that shows it and after it with
/// `tyr diff --commit`, which lists it by branch with the command that shows each part; so too
/// when the other branch's file is taken at a conflict. One commit later `check` is silent, and
/// the diff still tells. The report, JSON and the exit status are the same with it and
/// without, also with `--strict`.
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_that_a_merge_drops_is_named() {
    let Some((_d, p)) = repository("") else {
        return;
    };
    branch(&p, "side", "main", |p| {
        set(p, &["S-1", "-f", "limit=25", "--text", "Close them."]);
        ok(p, &["link", "S-2", "refines", "S-3"]);
        ok(
            p,
            &[
                "create", "req", "z.md", "-f", "key=S-4", "--title", "Horn", "--text", "Loud.",
            ],
        );
    });
    branch(&p, "work", "main", |p| set(p, &["S-3", "-f", "limit=30"]));

    sure(&p, &["merge", "-q", "--no-commit", "-s", "ours", "side"]);
    let before = tyr(&p, &["check", "--strict"]);
    let what = "does not keep what a branch changed: S-1, S-2, S-4";
    assert_eq!(
        before.stderr,
        format!("warning: this merge {what}; `tyr diff --base MERGE_HEAD` shows it\n")
    );
    assert_eq!(before.code, 0);
    let shown = ok(&p, &["diff", "--base", "MERGE_HEAD"]);
    assert!(shown.contains("limit: 25"), "{shown}");

    commit(&p, "Merge side");
    let (m, side) = (id(&p, "HEAD"), id(&p, "side"));
    let line =
        format!("warning: the last commit, merge {m}, {what}; `tyr diff --commit {m}` shows it\n");
    let (plain, strict) = (tyr(&p, &["check"]), tyr(&p, &["check", "--strict"]));
    assert_eq!([&plain.stderr, &strict.stderr], [&line, &line]);
    assert_eq!([plain.code, strict.code], [0, 0]);
    assert_eq!(strict.stdout, before.stdout);
    let json = tyr(&p, &["check", "--format", "json"]);
    assert_eq!((json.code, json.stderr.as_str()), (0, ""));

    let diff = ok(&p, &["diff", "--commit", &m]);
    let show = |key: &str| format!("`tyr diff --base {side} --head {m} {key}`");
    for says in [
        format!("Not kept by this merge (what {side} brought):\n"),
        format!(
            "  changed  S-1 11111111 req  Flaps (text, limit)  {}\n",
            show("S-1")
        ),
        format!(
            "  changed  S-2 22222222 req  Fan (link refines S-3)  {}\n",
            show("S-2")
        ),
    ] {
        assert!(diff.contains(&says), "{says}\n{diff}");
    }
    assert!(diff.contains("  added    S-4 "), "{diff}");
    let shown = ok(&p, &["diff", "--base", &side, "--head", &m, "S-1"]);
    assert!(shown.contains("limit: 25 → 1"), "{shown}");
    assert_eq!(
        told(&p, "HEAD"),
        [
            "changed S-1 text+limit",
            "changed S-2 link refines S-3",
            "added S-4"
        ]
    );
    // Limited as the rest of it is.
    let of = |args: &[&str]| ok(&p, &[&["diff", "--commit", &m], args].concat());
    assert!(!of(&["S-2"]).contains("S-1 "));
    assert!(of(&["S-4"]).contains("added    S-4"));
    assert!(!of(&["S-3"]).contains("Not kept"));
    assert!(of(&["--field", "limit"]).contains("Flaps (limit)"));
    assert!(tyr(&p, &["diff", "--commit", &m, "--exit-code"]).code == 0);

    // Brought back in the files, it is no longer missed; a commit later nothing is said.
    set(&p, &["S-1", "-f", "limit=25", "--text", "Close them."]);
    ok(&p, &["link", "S-2", "refines", "S-3"]);
    assert!(said(&p).contains("changed: S-4;"), "{}", said(&p));
    commit(&p, "Later");
    assert_eq!(said(&p), "");
    assert_eq!(told(&p, &m).len(), 3);

    // One file taken whole at a conflict: what had none goes with it.
    sure(&p, &["switch", "-q", "work"]);
    sure(&p, &["reset", "-q", "--hard", "work~3"]);
    set(&p, &["S-1", "-f", "limit=9"]);
    set(&p, &["S-3", "-f", "limit=30"]);
    commit(&p, "Work");
    assert!(!git(&p, &["merge", "-q", "side"]));
    sure(&p, &["checkout", "-q", "--theirs", "z.md"]);
    let line = "changed: S-3; `tyr diff --base HEAD` shows it\n";
    assert!(said(&p).ends_with(line), "{}", said(&p));
    commit(&p, "Merge side");
    // Both changed the limit of S-1: somebody chose, and it is not called lost.
    assert_eq!(told(&p, "HEAD"), ["changed S-3 limit"]);
}

/// <tyr-item id="b3d8f6a1-92c4-4e07-a5b9-1f60e8c27d54" type="integrationtest">
/// An item that one branch retired and the other changed is named after a merge without a
/// conflict, in both directions of the merge, with the command that brings it back; after that
/// command, and where the other branch changed only what no review looks at, nothing is said.
/// Removed in place of retired, the comparison that shows the change is named.
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_retired_here_and_changed_there_is_named() {
    let Some((_d, p)) = repository("") else {
        return;
    };
    branch(&p, "retire", "main", |p| drop(ok(p, &["obsolete", "S-1"])));
    branch(&p, "change", "main", |p| {
        set(p, &["S-1", "--text", "Close at 24 m/s."])
    });
    branch(&p, "owner", "main", |p| set(p, &["S-1", "-f", "owner=Ann"]));
    branch(&p, "remove", "main", |p| drop(ok(p, &["delete", "S-1"])));
    for (on, other) in [("retire", "change"), ("change", "retire")] {
        sure(&p, &["switch", "-q", "--detach", on]);
        sure(&p, &["merge", "-q", "--no-ff", "-m", "Merge", other]);
        let (m, by) = (id(&p, "HEAD"), id(&p, "change"));
        assert_eq!(
            said(&p),
            format!(
                "warning: S-1 is obsolete by the last commit, merge {m}, and the other branch \
                 changed it; bring it back (`tyr obsolete S-1 --undo`) or leave it so on purpose\n"
            )
        );
        let diff = ok(&p, &["diff", "--commit", &m]);
        let head =
            format!("Now obsolete here, changed by {by}:\n  S-1 11111111 req  Flaps (obsolete)  ");
        assert!(diff.contains(&head), "{diff}");
        let command = diff.rsplit('`').nth(1).unwrap();
        let args: Vec<&str> = command.split(' ').skip(1).collect();
        assert!(ok(&p, &args).contains("+Close at 24 m/s."));
        ok(&p, &["obsolete", "S-1", "--undo"]);
        assert_eq!(said(&p), "");
        sure(&p, &["checkout", "-q", "--", "."]);
    }
    sure(&p, &["switch", "-q", "--detach", "retire"]);
    sure(&p, &["merge", "-q", "-s", "ours", "--no-commit", "owner"]);
    set(&p, &["S-1", "-f", "owner=Ann"]);
    assert!(said(&p).starts_with("hint: "), "{}", said(&p));
    commit(&p, "Merge");
    assert_eq!((said(&p).as_str(), told(&p, "HEAD").len()), ("", 0));

    sure(&p, &["switch", "-q", "--detach", "remove"]);
    sure(
        &p,
        &[
            "merge",
            "-q",
            "--no-ff",
            "--no-commit",
            "-s",
            "ours",
            "change",
        ],
    );
    let line = said(&p);
    let of =
        "warning: S-1 is gone by this merge, and the other branch changed it; `tyr diff --base ";
    assert!(line.starts_with(of), "{line}");
    let args: Vec<&str> = line.split('`').nth(1).unwrap().split(' ').skip(1).collect();
    assert!(ok(&p, &args).contains("+Close at 24 m/s."));
    commit(&p, "Merge");
    assert_eq!(told(&p, "HEAD"), ["retired S-1"]);
}

/// <tyr-item id="7e5a1c30-d86f-4b2e-93d7-48ab0f61e2c9" type="integrationtest">
/// What each of a dozen changes on one branch makes of the other branch's work (the item or its
/// file moved, its key changed, its document renamed, reformatted, the same change made, the
/// value changed again): with the work in the merge nothing is said, without it the item is
/// named, by its id wherever it stands.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_that_is_there_is_not_called_gone() {
    let Some((_d, p)) = repository("") else {
        return;
    };
    let work: Edit = |p| set(p, &["11111111", "-f", "limit=25"]);
    let link: Edit = |p| drop(ok(p, &["link", "22222222", "refines", "33333333"]));
    let review: Edit = |p| drop(ok(p, &["review", "S-2"]));
    let gone: Edit = |p| drop(ok(p, &["delete", "33333333"]));
    let kept: Edit = |p| std::fs::write(p.join("notes.txt"), "Of this branch.\n").unwrap();
    let key: Edit = |p| set(p, &["11111111", "-f", "key=S-9"]);
    let moved: Edit = |p| drop(ok(p, &["move", "11111111", "--to", "other.md"]));
    let last: Edit = |p| drop(ok(p, &["move", "11111111", "--after", "33333333"]));
    let renamed: Edit = |p| std::fs::rename(p.join("z.md"), p.join("new.md")).unwrap();
    let airy: Edit = |p| {
        let t = std::fs::read_to_string(p.join("z.md")).unwrap();
        let t = t
            .replace("The text of Flaps.", "The text\nof Flaps.")
            .replace('\n', "\r\n");
        std::fs::write(p.join("z.md"), t).unwrap();
    };
    let away: Edit = |p| {
        let t = std::fs::read_to_string(p.join("z.md")).unwrap();
        std::fs::write(p.join("z.md"), t.replace("### Lamp", "### Lamps")).unwrap();
    };
    let shapes: [(&str, Edit, Edit, &str); 13] = [
        ("nothing", kept, work, "changed S-1 limit"),
        ("another item", away, work, "changed S-1 limit"),
        ("the key", key, work, "changed S-9 limit"),
        ("its file", moved, work, "changed S-1 limit"),
        ("its place", last, work, "changed S-1 limit"),
        ("the document", renamed, work, "changed S-1 limit"),
        ("the layout", airy, work, "changed S-1 limit"),
        ("a link", moved, link, "changed S-2 link refines S-3"),
        (
            "a link, renamed",
            renamed,
            link,
            "changed S-2 link refines S-3",
        ),
        ("a removal", moved, gone, "removed S-3"),
        ("a removal, renamed", renamed, gone, "removed S-3"),
        (
            "an obsolete mark",
            moved,
            |p| drop(ok(p, &["obsolete", "S-3"])),
            "changed S-3 obsolete",
        ),
        (
            "a new item",
            renamed,
            |p| {
                drop(ok(
                    p,
                    &[
                        "create", "req", "new-1.md", "-f", "key=S-5", "--title", "Horn", "--text",
                        "Loud.",
                    ],
                ))
            },
            "added S-5",
        ),
    ];
    for (n, (what, here, there, lost)) in shapes.iter().enumerate() {
        let (a, b) = (format!("a{n}"), format!("b{n}"));
        branch(&p, &b, "main", *there);
        branch(&p, &a, "main", *here);
        let first = git_out(&p, &["rev-parse", "HEAD"]);
        sure(&p, &["merge", "-q", "--no-commit", "-s", "ours", &b]);
        assert!(said(&p).starts_with("warning: "), "{what}");
        commit(&p, "Without it");
        assert_eq!(told(&p, "HEAD"), [*lost], "{what}");
        // The same merge with the other branch's work in it.
        sure(&p, &["reset", "-q", "--hard", &first]);
        sure(&p, &["merge", "-q", "--no-commit", "-s", "ours", &b]);
        match lost.starts_with("added") {
            true => sure(&p, &["checkout", "-q", &b, "--", "new-1.md"]),
            false => there(&p),
        }
        assert!(said(&p).starts_with("hint: "), "{what}: {}", said(&p));
        commit(&p, "With it");
        assert_eq!(
            (said(&p).as_str(), told(&p, "HEAD")),
            ("", vec![]),
            "{what}"
        );
        // Seen from the other branch, the first one's work is there too.
        sure(&p, &["switch", "-q", "-C", "back", &b]);
        sure(&p, &["merge", "-q", "--no-commit", "-s", "ours", &first]);
        sure(&p, &["rm", "-rq", "--", "*.md"]);
        sure(&p, &["checkout", "-q", &first, "--", "."]);
        if n > 0 {
            assert!(said(&p).starts_with("warning: "), "{what}");
        }
        commit(&p, "Theirs whole");
        assert_eq!(told(&p, "HEAD"), [*lost], "{what}");
    }

    // The same change on both; the value changed again by one of them, in the merge too.
    branch(&p, "same-a", "main", work);
    branch(&p, "same-b", "main", work);
    sure(&p, &["merge", "-q", "--no-ff", "-m", "Same", "same-a"]);
    assert_eq!((said(&p).as_str(), told(&p, "HEAD")), ("", vec![]));
    branch(&p, "again", "same-a", |p| set(p, &["S-1", "-f", "limit=1"]));
    sure(&p, &["switch", "-q", "same-a"]);
    away(&p);
    commit(&p, "Beside");
    sure(
        &p,
        &[
            "merge",
            "-q",
            "--no-ff",
            "-m",
            "Back to 1 on purpose",
            "again",
        ],
    );
    assert_eq!((said(&p).as_str(), told(&p, "HEAD")), ("", vec![]));

    // A review that a branch recorded; its link stays.
    branch(&p, "linked", "main", |p| {
        ok(p, &["link", "S-2", "refines", "S-3"]);
        // The link waits for a review again.
        set(p, &["S-3", "--text", "Lit."]);
    });
    branch(&p, "reviewed", "linked", review);
    branch(&p, "more", "linked", work);
    sure(
        &p,
        &["merge", "-q", "-s", "ours", "-m", "Merge", "reviewed"],
    );
    assert_eq!(told(&p, "HEAD"), ["changed S-2 review of refines S-3"]);
    sure(&p, &["reset", "-q", "--hard", "HEAD~1"]);
    sure(&p, &["merge", "-q", "--no-ff", "-m", "Merge", "reviewed"]);
    assert_eq!((said(&p).as_str(), told(&p, "HEAD")), ("", vec![]));
}

/// <tyr-item id="d90b4f27-6ae3-4c51-8b1d-2e7f35c08a96" type="integrationtest">
/// The shapes a history can have: several branches joined at once, two that went apart at two
/// commits, which changed two parts of one item, two that changed other lines of one text,
/// branches without a common commit, a further worktree, a project in a subdirectory and one in
/// a submodule are answered as a merge of two is. In a clone without the commits joined,
/// `diff --commit` says that it is not known and how to fetch them, and `check` is silent,
/// as it is in a rebase, a cherry-pick, a squash, a fast-forward, without `vcs: git`, without a
/// repository and without a commit.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn merges_of_every_shape_are_answered() {
    let Some((d, p)) = repository("docs") else {
        return;
    };
    let top = real_path(d.path());
    let named = |p: &Path, keys: &str| {
        let s = said(p);
        assert!(
            s.contains(&format!("does not keep what a branch changed: {keys}; ")),
            "{s}"
        );
    };
    branch(&p, "one", "main", |p| set(p, &["S-1", "-f", "limit=11"]));
    branch(&p, "two", "main", |p| set(p, &["S-2", "-f", "limit=12"]));
    branch(&p, "three", "main", |p| set(p, &["S-3", "-f", "limit=13"]));

    // Three at once, all kept, then all but the first dropped.
    sure(&p, &["switch", "-q", "-c", "octopus", "one"]);
    let first = std::fs::read_to_string(p.join("z.md")).unwrap();
    sure(
        &p,
        &["merge", "-q", "--no-commit", "-s", "ours", "two", "three"],
    );
    named(&p, "S-2, S-3");
    for (key, limit) in [("S-2", "limit=12"), ("S-3", "limit=13")] {
        set(&p, &[key, "-f", limit]);
    }
    assert!(said(&p).starts_with("hint: "));
    commit(&p, "Three");
    assert_eq!((said(&p).as_str(), told(&p, "HEAD")), ("", vec![]));
    std::fs::write(p.join("z.md"), first).unwrap();
    sure(&p, &["commit", "-q", "-a", "--amend", "-m", "One alone"]);
    named(&p, "S-2, S-3");
    assert_eq!(told(&p, "HEAD"), ["changed S-2 limit", "changed S-3 limit"]);

    // `one` and `title`, which changed two parts of S-1, joined into each other, then each
    // result once more: two starts.
    branch(&p, "title", "two", |p| set(p, &["S-1", "--title", "Slats"]));
    sure(&p, &["switch", "-q", "-c", "x", "one"]);
    sure(&p, &["merge", "-q", "--no-ff", "-m", "x", "title"]);
    sure(&p, &["switch", "-q", "-c", "y", "title"]);
    sure(&p, &["merge", "-q", "--no-ff", "-m", "y", "one"]);
    set(&p, &["S-3", "-f", "limit=33"]);
    set(&p, &["S-1", "--title", "Ailerons", "-f", "limit=31"]);
    commit(&p, "y more");
    sure(&p, &["switch", "-q", "x"]);
    assert_eq!(
        git_out(&p, &["merge-base", "--all", "x", "y"])
            .lines()
            .count(),
        2
    );
    sure(&p, &["merge", "-q", "--no-ff", "-m", "Criss-cross", "y"]);
    assert_eq!((said(&p).as_str(), told(&p, "HEAD")), ("", vec![]));
    sure(&p, &["reset", "-q", "--hard", "HEAD~1"]);
    sure(&p, &["merge", "-q", "-s", "ours", "-m", "Criss-cross", "y"]);
    named(&p, "S-1, S-3");
    let both = ["changed S-1 text+limit", "changed S-3 limit"];
    assert_eq!(told(&p, "HEAD"), both);

    // Both changed the text of S-1, in other lines: nobody had to choose.
    branch(&p, "words", "main", |p| {
        in_place(p, "The text of Flaps.", "The flaps move.")
    });
    sure(&p, &["merge", "-q", "-s", "ours", "-m", "Words", "title"]);
    named(&p, "S-1, S-2");
    assert_eq!(told(&p, "HEAD"), ["changed S-1 text", "changed S-2 limit"]);

    // A further worktree of the repository, while its merge waits and after.
    let away = tempfile::tempdir().unwrap();
    let tree = real_path(away.path()).join("tree");
    sure(
        &p,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "more",
            tree.to_str().unwrap(),
            "one",
        ],
    );
    let t = tree.join("docs");
    sure(&t, &["merge", "-q", "--no-commit", "-s", "ours", "two"]);
    named(&t, "S-2");
    commit(&t, "Merge");
    named(&t, "S-2");
    let merge = git_out(&t, &["rev-parse", "HEAD"]);

    // A clone without the commits joined, then with them.
    let url = file_url(&top);
    let clone = real_path(away.path()).join("clone");
    sure(
        &top,
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--branch",
            "more",
            &url,
            clone.to_str().unwrap(),
        ],
    );
    let c = clone.join("docs");
    assert_eq!(said(&c), "");
    let r = tyr(&c, &["diff", "--commit", "HEAD"]);
    let out = format!("{}{}", r.stdout, r.stderr);
    assert!(out.contains("git fetch --unshallow"), "{} {out}", r.code);
    assert!(!out.contains("Not kept"), "{out}");
    sure(&clone, &["fetch", "-q", "--depth", "2", "origin", "more"]);
    assert_eq!(said(&c), "", "the start is still missing");
    let lines = &not_kept(&c, "HEAD")["unknown"];
    assert!(
        lines.as_str().is_some_and(|l| l.contains("lacks commits")),
        "{lines}"
    );
    sure(&clone, &["fetch", "-q", "--unshallow"]);
    named(&c, "S-2");

    // The same project as a submodule of another repository.
    let outer = real_path(away.path()).join("outer");
    std::fs::create_dir(&outer).unwrap();
    sure(&outer, &["init", "-q", "-b", "main"]);
    let add = [
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        "-b",
        "more",
        &url,
        "sub",
    ];
    sure(&outer, &add);
    assert_eq!(git_out(&outer.join("sub"), &["rev-parse", "HEAD"]), merge);
    named(&outer.join("sub/docs"), "S-2");

    // No branch has the other's items: they began from nothing.
    sure(&p, &["switch", "-q", "--orphan", "apart"]);
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
    std::fs::write(p.join("own.md"), item(7, "Own")).unwrap();
    commit(&p, "Apart");
    sure(
        &p,
        &[
            "merge",
            "-q",
            "-s",
            "ours",
            "--allow-unrelated-histories",
            "-m",
            "Join",
            "one",
        ],
    );
    named(&p, "S-1, S-2, S-3");
    assert_eq!(told(&p, "HEAD"), ["added S-1", "added S-2", "added S-3"]);

    // One parent: nothing in the repository says that something was joined.
    for how in [
        &["rebase", "-q", "-X", "ours", "one", "side"][..],
        &["cherry-pick", "side"],
        &["merge", "-q", "--squash", "side"],
        &["merge", "-q", "--ff-only", "side"],
    ] {
        sure(&p, &["switch", "-q", "-C", "line", "one"]);
        sure(&p, &["branch", "-q", "-f", "side", "three"]);
        if how[1] == "-q" && how[2] == "--ff-only" {
            sure(&p, &["branch", "-q", "-f", "side", "line"]);
        }
        sure(&p, how);
        commit(&p, "After");
        assert_eq!(
            (said(&p).as_str(), told(&p, "HEAD")),
            ("", vec![]),
            "{how:?}"
        );
    }

    // Without `vcs: git`, a repository or a commit.
    sure(&p, &["switch", "-q", "-C", "line", "octopus"]);
    named(&p, "S-2, S-3");
    let model = MODEL.replace("vcs: git", "vcs: none");
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert_eq!(said(&p), "");
    std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
    std::fs::rename(top.join(".git"), top.join("git-away")).unwrap();
    assert_eq!(said(&p), "");
    sure(&top, &["init", "-q", "-b", "main"]);
    assert_eq!(said(&p), "");
}

/// The first line of `tyr log NAME`, and the summaries of the commits it lists.
fn gone(p: &Path, name: &str) -> (String, Vec<String>) {
    let text = ok(p, &["log", name]);
    let v: Value = serde_json::from_str(&ok(p, &["log", name, "--format", "json"])).unwrap();
    let first = text.lines().next().unwrap().to_string();
    assert_eq!(v["gone"].as_str().unwrap_or(&first), first, "{text}");
    let commits = v["commits"].as_array().unwrap().iter();
    let commits = commits.map(|c| c["summary"].as_str().unwrap().to_string());
    (first, commits.collect())
}

/// <tyr-item id="ca57cd3f-1f65-4b77-a641-e10eed337c1b" type="integrationtest">
/// `tyr log` of an item that is gone says how: removed by a commit, with `tyr delete` or by
/// hand, not committed yet, not kept by a merge, or going on under another key; also after
/// it changed its file, by its id, and where another item's key begins alike. A key that
/// another item has now is that one's; one used by two items in turn is the last one's. A
/// typing error stays one, with a history and without.
/// <tyr-link type="verifies" target="da8e7620-2c92-4dd3-9417-d5da1cf4cded"></tyr-link>
/// </tyr-item>
#[test]
fn the_log_of_an_item_that_is_gone_says_how_it_went() {
    let Some((_d, p)) = repository("docs") else {
        return;
    };
    let write = |f: &str, t: String| std::fs::write(p.join(f), t).unwrap();
    // Moved, then removed by hand, while S-30 comes into the same file.
    write("gone.md", item(4, "Lamp"));
    commit(&p, "Add the lamp");
    std::fs::remove_file(p.join("gone.md")).unwrap();
    write("other.md", item(4, "Lamp"));
    commit(&p, "Move the lamp");
    let like = item(5, "Wire").replace(">S-5<", ">S-40<");
    write("other.md", like.clone());
    let unsaid = "S-4 is not here any more: removed from the files, not committed yet";
    let listed = ["Move the lamp", "Add the lamp"].map(String::from).to_vec();
    assert_eq!(gone(&p, "S-4"), (unsaid.to_string(), listed.clone()));
    commit(&p, "Take the lamp out");
    let by = id(&p, "HEAD");
    let removed = format!("removed by {by} Take the lamp out");
    let all = [vec!["Take the lamp out".to_string()], listed].concat();
    for name in ["S-4", "44444444", "44444444-0000-4000-8000-000000000000"] {
        let want = format!("{name} is not here any more: {removed}");
        assert_eq!(gone(&p, name), (want, all.clone()));
    }
    let r = tyr(&p, &["log", "S-4", "-p"]);
    assert!(
        r.stdout.starts_with("S-4 is not here any more: "),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("removed   S-4"), "{}", r.stdout);

    // With `tyr delete`, after its key changed: under either key it is that item.
    ok(&p, &["set", "S-40", "-f", "key=S-41"]);
    commit(&p, "Rename the wire");
    let (said, commits) = gone(&p, "S-40");
    assert_eq!(said, "no item is called S-40 any more: it is S-41 now");
    assert_eq!(commits, ["Rename the wire", "Take the lamp out"]);
    ok(&p, &["delete", "S-41"]);
    commit(&p, "Delete the wire");
    let by = id(&p, "HEAD");
    for name in ["S-40", "S-41"] {
        let (said, commits) = gone(&p, name);
        let want = format!("{name} is not here any more: removed by {by} Delete the wire");
        assert_eq!((said, commits.len()), (want, 3));
    }

    // The key again: another item's now, then gone with that one.
    write("again.md", item(6, "Horn").replace(">S-6<", ">S-4<"));
    commit(&p, "Add the horn");
    let (said, commits) = gone(&p, "S-4");
    assert!(said.starts_with("S-4 66666666 req  Horn"), "{said}");
    assert_eq!(commits, ["Add the horn"]);
    std::fs::remove_file(p.join("again.md")).unwrap();
    commit(&p, "Take the horn out");
    assert_eq!(gone(&p, "S-4").1, ["Take the horn out", "Add the horn"]);

    // By a merge that took one side whole.
    sure(&p, &["switch", "-q", "-c", "bell"]);
    write("bell.md", item(8, "Bell"));
    commit(&p, "Add the bell");
    sure(&p, &["switch", "-q", "-"]);
    commit(&p, "Meanwhile");
    sure(&p, &["merge", "-q", "-s", "ours", "-m", "Join", "bell"]);
    let by = id(&p, "HEAD");
    commit(&p, "Later");
    let (said, commits) = gone(&p, "S-8");
    assert_eq!(
        said,
        format!("S-8 is not here any more: not kept by merge {by} Join")
    );
    assert_eq!(commits, ["Join", "Add the bell"]);

    // Changed before the merge dropped it: as it was at last. Keys with any signs in them, and
    // an id by a part of it, or in capitals.
    sure(&p, &["switch", "-q", "-c", "horn"]);
    write("horn.md", item(9, "Horn").replace(">S-9<", ">Ä & (9)<"));
    commit(&p, "Add");
    let text = std::fs::read_to_string(p.join("horn.md")).unwrap();
    write("horn.md", text.replace("Horn", "Loud horn"));
    commit(&p, "Louder");
    sure(&p, &["switch", "-q", "-"]);
    commit(&p, "Meanwhile again");
    sure(&p, &["merge", "-q", "-s", "ours", "-m", "Join it", "horn"]);
    for name in ["Ä & (9)", "99999999-0000", "99999999"] {
        assert_eq!(gone(&p, name).1, ["Join it", "Louder", "Add"], "{name}");
        assert!(ok(&p, &["log", name]).contains("Loud horn"), "{name}");
    }
    let capital = item(4, "Tall").replace("44444444-", "ABCDEF01-");
    write("tall.md", capital.replace(">S-4<", ">S-50<"));
    commit(&p, "Add a tall one");
    std::fs::remove_file(p.join("tall.md")).unwrap();
    commit(&p, "Take it out");
    assert_eq!(gone(&p, "abcdef01").1, ["Take it out", "Add a tall one"]);

    // No item had it.
    let error = |name: &str| {
        let r = tyr(&p, &["log", name]);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""));
        r.stderr
    };
    for name in ["S-77", "Meanwhile", "98989898"] {
        let said = error(name);
        assert!(
            said.contains(&format!("no item, file or directory '{name}'")),
            "{said}"
        );
        assert!(!said.contains("searched"), "{said}");
    }
    // Where git would fetch what it searches.
    sure(&p, &["config", "remote.origin.promisor", "true"]);
    let said = error("S-8");
    assert!(
        said.contains("'S-8'; the history was not searched for it: this clone"),
        "{said}"
    );
    let model = MODEL.replace("vcs: git", "vcs: none");
    write("tyr-model.yaml", model);
    assert!(error("S-8").contains("no item, file or directory 'S-8'"));
}

/// <tyr-item id="2c74ec9b-b595-436b-9923-5cebb9575734" type="integrationtest">
/// The log of an item lists the merge that did not keep a change of it, with the command that
/// shows the change, as text and with diffs; not where other fields or parts are asked for.
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn the_log_of_an_item_lists_the_merge_that_dropped_a_change() {
    let Some((_d, p)) = repository("docs") else {
        return;
    };
    sure(&p, &["switch", "-q", "-c", "side"]);
    ok(&p, &["set", "S-1", "-f", "limit=16"]);
    commit(&p, "Lower");
    let side = id(&p, "HEAD");
    sure(&p, &["switch", "-q", "-"]);
    commit(&p, "Meanwhile");
    sure(&p, &["merge", "-q", "-s", "ours", "-m", "Join", "side"]);
    let merge = id(&p, "HEAD");
    let command = format!("diff --base {side} --head {merge} S-1");
    let line = format!("not kept: what {side} changed (limit; `tyr {command}`)");
    let text = ok(&p, &["log", "S-1"]);
    assert!(text.contains(&line), "{text}");
    let with = ok(&p, &["log", "S-1", "-p"]);
    assert!(
        with.contains(&line) && !with.contains("(nothing in"),
        "{with}"
    );
    // The command shows it.
    let args: Vec<&str> = command.split(' ').collect();
    assert!(ok(&p, &args).contains("limit: 16 → 1"));
    assert!(ok(&p, &["log", "S-1", "--field", "limit"]).contains(&line));
    for other in [&["--field", "owner"][..], &["--only", "text"]] {
        let text = ok(&p, &[&["log", "S-1"], other].concat());
        assert!(
            !text.contains("Join") && !text.contains("not kept"),
            "{text}"
        );
    }
    assert!(!ok(&p, &["log", "S-2"]).contains("Join"));
}

/// <tyr-item id="8ff00d37-8858-47e1-8c40-77f215a5911d" type="integrationtest">
/// Two branches that joined each other and went on: what one changed after that and a merge
/// has not is told, though the other branch's first value differs from the older start; what
/// it has is not. An item whose key another one has now is named by its id in the commands.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn a_loss_after_branches_joined_each_other_is_told() {
    let Some((_d, p)) = repository("docs") else {
        return;
    };
    sure(&p, &["switch", "-q", "-c", "a"]);
    ok(&p, &["set", "S-1", "-f", "limit=12"]);
    commit(&p, "A1");
    sure(&p, &["switch", "-q", "-c", "b", "a~1"]);
    ok(&p, &["set", "S-2", "-f", "limit=22"]);
    commit(&p, "B1");
    sure(&p, &["branch", "-q", "b1"]);
    sure(&p, &["merge", "-q", "-m", "A into B", "a"]);
    sure(&p, &["switch", "-q", "a"]);
    sure(&p, &["merge", "-q", "-m", "B into A", "b1"]);
    sure(&p, &["commit", "-q", "--allow-empty", "-m", "A2"]);
    sure(&p, &["switch", "-q", "b"]);
    sure(&p, &["merge", "-q", "--no-ff", "-m", "All kept", "a"]);
    assert_eq!(told(&p, "HEAD"), Vec::<String>::new());
    sure(&p, &["reset", "-q", "--hard", "HEAD~1"]);
    sure(&p, &["switch", "-q", "a"]);
    ok(&p, &["set", "S-1", "-f", "limit=13"]);
    commit(&p, "A3");
    sure(&p, &["switch", "-q", "b"]);
    assert!(
        git_out(&p, &["merge-base", "--all", "a", "b"])
            .trim()
            .lines()
            .count()
            == 2
    );
    sure(&p, &["merge", "-q", "-s", "ours", "-m", "Join", "a"]);
    assert_eq!(told(&p, "HEAD"), ["changed S-1 limit"]);
    let log = ok(&p, &["log", "S-1"]);
    assert!(log.contains("not kept: what "), "{log}");

    let merge = id(&p, "HEAD");
    ok(&p, &["set", "S-1", "-f", "key=S-9"]);
    ok(&p, &["set", "S-2", "-f", "key=S-1"]);
    commit(&p, "Other keys");
    let shown = ok(&p, &["diff", "--commit", &merge]);
    let command = format!("--head {merge} 11111111`");
    assert!(shown.contains(&command), "{shown}");
}

/// <tyr-item id="432046a4-f344-4cc5-b4f1-ba665aac28dc" type="integrationtest">
/// One branch agrees to an item and the other rewords it: `check` names it beside its report
/// while the merge waits and when it is the last commit, with the command that sets it back,
/// `diff --commit` and the item's log with the comparison that shows the text. Not once the
/// files have another value or another text, nor one commit later; the exit status stays, and a
/// pipeline that asks for what is gone alone finds nothing. The project is in a subfolder.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn an_agreed_item_that_the_other_branch_reworded_is_named() {
    let Some((_d, p)) = repository("docs") else {
        return;
    };
    branch(&p, "agreed", "main", |p| {
        set(p, &["S-1", "-f", "status=agreed"])
    });
    branch(&p, "reworded", "main", |p| {
        set(p, &["S-1", "--text", "Another text."])
    });
    sure(&p, &["merge", "-q", "--no-ff", "--no-commit", "agreed"]);
    let how = "with a text that no branch had agreed: read it, then leave it so or set it back \
               (`tyr set S-1 status=in_review`)";
    let waits = said(&p);
    assert!(waits.starts_with("hint: "), "{waits}");
    assert!(
        waits.ends_with(&format!("\nwarning: S-1 is agreed by this merge, {how}\n")),
        "{waits}"
    );
    commit(&p, "Merge");
    let m = id(&p, "HEAD");
    let line = format!("warning: S-1 is agreed by the last commit, merge {m}, {how}\n");
    assert_eq!(said(&p), line);
    assert_eq!(tyr(&p, &["check", "--strict"]).stderr, line);

    let by = id(&p, "agreed");
    let show = format!("`tyr diff --base {by} --head {m} S-1`");
    let found = not_kept(&p, "HEAD");
    assert_eq!(
        found["lines"],
        serde_json::json!([
            "Decided on a branch, with another content here:",
            format!("  status agreed  S-1 11111111 req  Flaps (text)  {show}"),
        ])
    );
    let j = &found["joined"][0];
    assert_eq!(
        (&j["field"], &j["value"], &j["parts"]),
        (
            &"status".into(),
            &"agreed".into(),
            &serde_json::json!(["text"])
        )
    );
    assert!(j["by"].as_str().unwrap().starts_with(&by));
    assert!(found["sides"].is_null() && found["retired"].is_null() && found["dropped"].is_null());
    let log = ok(&p, &["log", "S-1"]);
    let row = format!("kept of {by}: status agreed, with another content (text) ({show})");
    assert!(log.contains(&row), "{log}");

    // In the files: set back, another text, then only its line breaks.
    set(&p, &["S-1", "-f", "status=in_review"]);
    assert_eq!(said(&p), "");
    sure(&p, &["checkout", "-q", "--", "."]);
    set(&p, &["S-1", "--text", "A third text."]);
    assert_eq!(said(&p), "");
    set(&p, &["S-1", "--text", "Another\ntext."]);
    assert_eq!(said(&p), line);
    sure(&p, &["checkout", "-q", "--", "."]);
    commit(&p, "Next");
    assert_eq!(said(&p), "");
    assert_eq!(not_kept(&p, "HEAD~1")["joined"], found["joined"]);
}

/// <tyr-item id="d6ea304b-9a60-45cf-a664-c222e6cc5532" type="integrationtest">
/// Which merges join an agreement with a text that no branch had agreed: also a conflict
/// resolved with a third text, both branches' rewordings of an agreed item in one, an item that
/// one of them moved to another file, one of three branches, and a field that counts in place
/// of the text. Not the branch's own pair, the same on both, a conflict resolved to one side, a
/// field that does not count, a link, an item agreed in the merge itself, an obsolete
/// one, nor a model that says of no value that it is decided.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// </tyr-item>
#[test]
fn only_an_agreement_to_another_content_is_named() {
    let Some((_d, p)) = repository("") else {
        return;
    };
    const AGREE: Edit = |p| set(p, &["11111111", "-f", "status=agreed"]);
    const REWORD: Edit = |p| set(p, &["11111111", "--text", "Another text."]);
    const BOTH: Edit = |p| {
        REWORD(p);
        AGREE(p);
    };
    const OTHER: Edit = |p| set(p, &["11111111", "--text", "A third text."]);
    const NOTHING: Edit = |p| std::fs::write(p.join("notes.txt"), "Of this branch.\n").unwrap();
    const LIMIT: Edit = |p| set(p, &["11111111", "-f", "limit=25"]);
    const AWAY: Edit = |p| {
        REWORD(p);
        ok(p, &["move", "11111111", "--to", "other.md"]);
    };
    const LONG: Edit = |p| {
        set(
            p,
            &["11111111", "--text", "One.\n\nTwo.\n\nThree.\n\nFour."],
        );
        AGREE(p);
    };
    const TEXT: &str = "status agreed: text";
    // The name, at the start, on both branches, in the merge before its commit, what is told.
    type Shape = (&'static str, Edit, Edit, Edit, Option<Edit>, &'static str);
    let shapes: [Shape; 16] = [
        ("agreed, reworded", NOTHING, AGREE, REWORD, None, TEXT),
        ("reworded, agreed", NOTHING, REWORD, AGREE, None, TEXT),
        ("its own pair", NOTHING, BOTH, NOTHING, None, ""),
        ("the same on both", NOTHING, BOTH, BOTH, None, ""),
        ("one side chosen", NOTHING, BOTH, OTHER, Some(BOTH), ""),
        (
            "a third text",
            NOTHING,
            BOTH,
            OTHER,
            Some(|p| {
                set(p, &["11111111", "--text", "Of both."]);
                AGREE(p);
            }),
            TEXT,
        ),
        (
            "two rewordings",
            LONG,
            |p| in_place(p, "One.", "First."),
            |p| in_place(p, "Four.", "Last."),
            None,
            TEXT,
        ),
        (
            "one rewording",
            LONG,
            |p| in_place(p, "One.", "First."),
            NOTHING,
            None,
            "",
        ),
        (
            "moved",
            NOTHING,
            AWAY,
            AGREE,
            Some(|p| {
                sure(p, &["checkout", "-q", "one", "--", "."]);
                AGREE(p);
            }),
            TEXT,
        ),
        (
            "a field",
            NOTHING,
            AGREE,
            LIMIT,
            Some(|p| {
                AGREE(p);
                LIMIT(p);
            }),
            "status agreed: limit",
        ),
        (
            "no content",
            NOTHING,
            AGREE,
            |p| set(p, &["11111111", "-f", "owner=Ann"]),
            Some(|p| {
                AGREE(p);
                set(p, &["11111111", "-f", "owner=Ann"]);
            }),
            "",
        ),
        (
            "a link",
            NOTHING,
            AGREE,
            |p| drop(ok(p, &["link", "S-1", "refines", "S-3"])),
            Some(|p| {
                AGREE(p);
                ok(p, &["link", "S-1", "refines", "S-3"]);
            }),
            "",
        ),
        (
            "agreed in the merge",
            NOTHING,
            REWORD,
            NOTHING,
            Some(AGREE),
            "",
        ),
        (
            "obsolete",
            NOTHING,
            AGREE,
            REWORD,
            Some(|p| {
                ok(p, &["obsolete", "S-1"]);
            }),
            "",
        ),
        (
            "set back",
            NOTHING,
            AGREE,
            REWORD,
            Some(|p| set(p, &["S-1", "-f", "status=draft"])),
            "",
        ),
        (
            "no done",
            |p| {
                let m = MODEL.replace(", done: [agreed]", "");
                assert_ne!(m, MODEL);
                std::fs::write(p.join("tyr-model.yaml"), m).unwrap();
            },
            AGREE,
            REWORD,
            None,
            "",
        ),
    ];
    for (name, start, one, two, resolved, want) in shapes {
        branch(&p, "start", "main", start);
        branch(&p, "one", "start", one);
        branch(&p, "two", "start", two);
        let clean = git(&p, &["merge", "-q", "--no-ff", "--no-commit", "one"]);
        assert!(clean || resolved.is_some(), "{name}");
        if let Some(resolve) = resolved {
            if !clean {
                sure(&p, &["checkout", "-q", "two", "--", "."]);
            }
            resolve(&p);
            sure(&p, &["add", "-A"]);
        }
        let waiting = said(&p);
        commit(&p, "Merge");
        assert_eq!(joined(&p, "HEAD"), want, "{name}");
        for s in [waiting, said(&p)] {
            assert_eq!(
                s.contains("no branch had agreed"),
                !want.is_empty(),
                "{name}: {s}"
            );
        }
        sure(&p, &["switch", "-q", "-f", "main"]);
        sure(&p, &["branch", "-q", "-D", "start", "one", "two"]);
    }

    // Three at once: agreed, reworded, and something else.
    branch(&p, "one", "main", AGREE);
    branch(&p, "two", "main", |p| set(p, &["S-3", "-f", "limit=9"]));
    branch(&p, "three", "main", REWORD);
    sure(&p, &["switch", "-q", "-c", "octopus", "main"]);
    sure(
        &p,
        &[
            "merge", "-q", "--no-ff", "-m", "Three", "one", "two", "three",
        ],
    );
    assert_eq!(git_out(&p, &["rev-parse", "HEAD^@"]).lines().count(), 4);
    assert_eq!(joined(&p, "HEAD"), TEXT);
    assert!(said(&p).contains("warning: S-1 is agreed by the last commit, merge "));
    // Two agreed items, and nothing but the first when it alone is asked for.
    sure(&p, &["switch", "-q", "-C", "one", "main"]);
    AGREE(&p);
    set(&p, &["S-2", "-f", "status=agreed"]);
    commit(&p, "Two agreed");
    sure(&p, &["switch", "-q", "three"]);
    set(&p, &["S-2", "--text", "Another text."]);
    commit(&p, "Two reworded");
    sure(&p, &["merge", "-q", "--no-ff", "-m", "Merge", "one"]);
    let s = said(&p);
    assert!(
        s.contains("warning: S-1, S-2 are agreed by the last commit, merge "),
        "{s}"
    );
    assert!(s.ends_with("with texts that no branch had agreed: read them, then leave them so or set one back (`tyr set S-1 status=in_review`)\n"), "{s}");
    let of_one = ok(&p, &["diff", "--commit", "HEAD", "S-2"]);
    assert!(
        of_one.contains("status agreed  S-2 ") && !of_one.contains("S-1"),
        "{of_one}"
    );
}

/// <tyr-item id="56a02f25-616b-4a1e-9fae-5e19b99fe06b" type="integrationtest">
/// One branch reviews a link and another changes the item it is written in: `check` names the
/// link while the merge waits and when it is the last commit, `diff --commit` and the item's
/// log too. Not a review from before the branches, though both reworded its item, nor one of a
/// branch that has the item as the merge, nor one whose item only got another status; `check`
/// not one that is suspect, since its target changed too.
/// <tyr-link type="verifies" target="99896054-d3ec-449c-b061-a1dc2807879f"></tyr-link>
/// <tyr-link type="verifies" target="5d9c607c-a278-4bb2-99f4-08429cc1f6ac"></tyr-link>
/// </tyr-item>
#[test]
fn a_review_of_an_item_that_another_branch_changed_is_named() {
    let Some((_d, p)) = repository("docs") else {
        return;
    };
    const LONG: Edit = |p| {
        set(p, &["S-1", "--text", "One.\n\nTwo.\n\nThree."]);
        for to in ["S-2", "S-3"] {
            ok(p, &["link", "S-1", "refines", to, "--unreviewed"]);
        }
    };
    const REVIEWED: Edit = |p| {
        LONG(p);
        REVIEW(p);
    };
    const REVIEW: Edit = |p| drop(ok(p, &["review", "S-1"]));
    const FIRST: Edit = |p| in_place(p, "One.", "First.");
    const LAST: Edit = |p| in_place(p, "Three.", "Last.");
    const BOTH: Edit = |p| {
        FIRST(p);
        REVIEW(p);
    };
    const TARGET: Edit = |p| {
        FIRST(p);
        set(p, &["S-2", "--text", "Another text."]);
        set(p, &["S-3", "--text", "Another text."]);
    };
    const TOLD: &str = "review of refines S-2: text, review of refines S-3: text";
    // The start, both branches, what `diff --commit` tells, and whether `check` does.
    let shapes: [(&str, Edit, Edit, Edit, &str, bool); 8] = [
        ("reviewed, reworded", LONG, REVIEW, FIRST, TOLD, true),
        ("reworded, reviewed", LONG, FIRST, REVIEW, TOLD, true),
        (
            "its own pair",
            LONG,
            BOTH,
            |p| set(p, &["S-3", "-f", "owner=Ann"]),
            "",
            false,
        ),
        ("both reviewed", LONG, BOTH, REVIEW, "", false),
        ("an old review", REVIEWED, FIRST, LAST, "", false),
        (
            "an old one again",
            REVIEWED,
            |p| {
                LAST(p);
                REVIEW(p);
            },
            FIRST,
            "",
            false,
        ),
        (
            "a status",
            LONG,
            REVIEW,
            |p| set(p, &["S-1", "-f", "status=draft"]),
            "",
            false,
        ),
        ("the target too", LONG, REVIEW, TARGET, TOLD, false),
    ];
    for (name, start, one, two, want, said_too) in shapes {
        branch(&p, "start", "main", start);
        branch(&p, "one", "start", one);
        branch(&p, "two", "start", two);
        if !git(&p, &["merge", "-q", "--no-ff", "--no-commit", "one"]) {
            // The review beside the status, in neighbouring lines.
            assert_eq!(name, "a status");
            sure(&p, &["checkout", "-q", "one", "--", "."]);
            two(&p);
            sure(&p, &["add", "-A"]);
        }
        let waits = said(&p);
        let line = "warning: this merge keeps reviews of items that another branch changed: \
                    S-1 → S-2, S-1 → S-3; read them again (`tyr diff --base ";
        assert_eq!(waits.contains(line), said_too, "{name}: {waits}");
        commit(&p, "Merge");
        assert_eq!(joined(&p, "HEAD"), want, "{name}");
        let m = id(&p, "HEAD");
        let line = format!(
            "warning: the last commit, merge {m}, keeps reviews of items that another branch \
             changed: S-1 → S-2, S-1 → S-3; read them again (`tyr diff --commit {m}` shows it)\n"
        );
        let has = said(&p);
        assert_eq!(has, if said_too { line } else { String::new() }, "{name}");
        if name == "reviewed, reworded" {
            let by = id(&p, "one");
            let show = format!("`tyr diff --base {by} --head {m} S-1`");
            assert_eq!(
                not_kept(&p, "HEAD")["lines"],
                serde_json::json!([
                    "Reviewed on a branch, with another content here:",
                    format!("  review of refines S-2  S-1 11111111 req  Flaps (text)  {show}"),
                    format!("  review of refines S-3  S-1 11111111 req  Flaps (text)  {show}"),
                ])
            );
            let log = ok(&p, &["log", "S-1"]);
            let row = format!("kept of {by}: review of refines S-2, with another content (text)");
            assert!(log.contains(&row), "{log}");
            // One of the two links waits for a review again in the files: it alone goes.
            let t = std::fs::read_to_string(p.join("z.md")).unwrap();
            let at = t.find(" reviewed=").unwrap();
            let end = at + 11 + t[at + 11..].find('"').unwrap() + 1;
            std::fs::write(p.join("z.md"), format!("{}{}", &t[..at], &t[end..])).unwrap();
            let s = tyr(&p, &["check"]).stderr;
            assert!(
                s.contains("keeps a review of an item that another branch changed: S-1 → S-"),
                "{s}"
            );
            sure(&p, &["checkout", "-q", "--", "."]);
            commit(&p, "Next");
            assert_eq!(said(&p), "");
        }
        sure(&p, &["switch", "-q", "-f", "main"]);
        sure(&p, &["branch", "-q", "-D", "start", "one", "two"]);
    }
}

/// What merge `rev` joined: each yes, with what is other than on its branch.
fn joined(p: &Path, rev: &str) -> String {
    let v = not_kept(p, rev);
    let all = v["joined"].as_array().into_iter().flatten().map(|j| {
        let parts: Vec<&str> = (j["parts"].as_array().unwrap().iter())
            .map(|p| p.as_str().unwrap())
            .collect();
        let what = match j["link"].as_str() {
            Some(link) => format!("review of {link}"),
            None => format!(
                "{} {}",
                j["field"].as_str().unwrap(),
                j["value"].as_str().unwrap()
            ),
        };
        format!("{what}: {}", parts.join("+"))
    });
    all.collect::<Vec<_>>().join(", ")
}

/// Write `to` for `from` in the project's document.
fn in_place(p: &Path, from: &str, to: &str) {
    let t = std::fs::read_to_string(p.join("z.md")).unwrap();
    assert!(t.contains(from), "{t}");
    std::fs::write(p.join("z.md"), t.replace(from, to)).unwrap();
}
