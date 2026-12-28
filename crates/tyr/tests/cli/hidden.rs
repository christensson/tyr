//! What a work tree hides from version control (ADR 0061): files git was told to take as
//! unchanged, files left out of a sparse checkout, ignore files and models that git ignores.

use super::outdated::{commit, passed, versioned};
use super::*;

/// The project of `versioned` with a run on an earlier commit, `run.log`, and that commit.
fn project(p: &std::path::Path) -> Option<String> {
    versioned(p, false)("Within 9 s.", "Always.", "Measures the time.");
    write_file(p, ".gitignore", "*.log\n");
    write_file(
        p,
        "sub/s.md",
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000003\" type=\"req\" key=\"R-3\">\nHorn.\n</tyr-item>\n",
    );
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let first = commit(p);
    write_file(p, "code.c", "int x;\n");
    commit(p);
    passed(p, "run.log", &first, "ab");
    Some(first)
}

/// What each command that compares the working tree says of it.
fn said(p: &std::path::Path) -> [String; 4] {
    [
        &["diff"][..],
        &["impact"],
        &["log", "--depth", "0"],
        &["report", "--base", "HEAD"],
    ]
    .map(|args| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}\n{}", r.stderr);
        r.stdout
    })
}

/// <tyr-item id="7d0c5a10-3b7e-4f0a-9c55-0d1e8f2a6b04" type="integrationtest">
/// A requirement reworded in a file that git was told to take as unchanged, by either mark,
/// is changed for `diff`, `impact`, `log` and `report --base`, its pass from before is an
/// `outdated pass`, and the stamp says that there are uncommitted
/// changes; so with a text that an attribute marks as binary. A mark alone changes nothing.
/// <tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"></tyr-link>
/// <tyr-link type="verifies" target="d70f20f2-70b5-4d71-be94-32ede97ae148"></tyr-link>
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_change_git_was_told_not_to_look_at() {
    for hide in ["--assume-unchanged", "--skip-worktree", "-diff"] {
        let d = tempfile::tempdir().unwrap();
        let p = &real_path(d.path());
        if project(p).is_none() {
            return;
        }
        if hide == "-diff" {
            write_file(p, ".gitattributes", "*.md -diff\n");
            commit(p);
        } else {
            assert!(git(p, &["update-index", hide, "r.md"]));
        }
        let events = tyr(p, &["events", "run.log"]).stdout;
        assert!(events.contains("    pass  R-1 "), "{hide}\n{events}");
        let stamp = tyr(p, &["check", "--stamp"]).stdout;
        assert!(stamp.contains(" (clean)"), "{hide}\n{stamp}");
        assert!(said(p)[0].starts_with("No item changed"), "{hide}");

        let text = read(p, "r.md").replace("Within 9 s.", "Within 5 s.");
        write_file(p, "r.md", &text);
        for out in said(p) {
            assert!(out.contains("R-1"), "{hide}\n{out}");
            assert!(!out.contains("R-2 "), "{hide}\n{out}");
        }
        let events = tyr(p, &["events", "run.log"]).stdout;
        let outdated = "    outdated pass  R-1 ";
        assert!(events.contains(outdated), "{hide}\n{events}");
        assert!(events.contains("    pass  R-2 "), "{hide}\n{events}");
        let stamp = tyr(p, &["check", "--stamp"]).stdout;
        assert!(stamp.contains(" (uncommitted changes)"), "{hide}\n{stamp}");
    }
}

/// <tyr-item id="7d0c5a10-3b7e-4f0a-9c55-0d1e8f2a6b05" type="integrationtest">
/// What a sparse checkout leaves out is not called removed: `diff`, `impact` and `report
/// --base` name the files that differ from the base in one line and compare them with
/// `--head`, `events` says that their items are not judged, and the stamp counts them; a
/// comparison in which they are the same says nothing of them. Written there by hand, such a
/// file is compared. The files of a project of its own in a directory left out with its model
/// are none of this one's, also with `--head`.
/// <tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"></tyr-link>
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn a_sparse_checkout_removes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    if project(p).is_none() {
        return;
    }
    // An ignore file too, for which the base is written out whole.
    write_file(p, "sub/s.md", &read(p, "sub/s.md").replace("Horn", "Bell"));
    write_file(p, ".tyrignore", "drafts/\n");
    commit(p);
    write_file(p, "own/tyr-model.yaml", "items:\n  - name: req\n");
    let own = read(p, "r.md").replace("aaaaaaaa", "bbbbbbbb");
    write_file(p, "own/o.md", &own.replace("\"R-", "\"O-"));
    git(p, &["add", "-A"]);
    git(p, &["commit", "-q", "--amend", "-m", "c"]);
    for f in ["own/tyr-model.yaml", "own/o.md"] {
        assert!(git(p, &["update-index", "--skip-worktree", f]));
    }
    std::fs::remove_dir_all(p.join("own")).unwrap();
    // As `git sparse-checkout` does it, whatever its version.
    assert!(git(p, &["update-index", "--skip-worktree", "sub/s.md"]));
    std::fs::remove_dir_all(p.join("sub")).unwrap();
    for out in said(p) {
        assert!(!out.contains("R-3"), "{out}");
        assert!(!out.contains("sub/s.md"), "{out}");
    }
    let one = "1 file left out of this sparse checkout differs from HEAD~1 and is not compared (sub/s.md)";
    let how = "; `--head HEAD` compares the last commit";
    for args in [
        &["diff", "--base", "HEAD~1"][..],
        &["impact", "--base", "HEAD~1"],
        &["report", "--base", "HEAD~1"],
    ] {
        let out = tyr(p, args).stdout;
        assert!(out.contains(&format!("{one}{how}")), "{args:?}\n{out}");
        assert!(!out.contains("R-3"), "{args:?}\n{out}");
        let whole = tyr(p, &[args, &["--head", "HEAD"]].concat()).stdout;
        assert!(whole.contains("R-3"), "{args:?}\n{whole}");
        assert!(!whole.contains("removed "), "{args:?}\n{whole}");
        assert!(!whole.contains("left out of"), "{args:?}\n{whole}");
        assert!(!whole.contains("O-1"), "{args:?}\n{whole}");
    }
    let stamp = tyr(p, &["check", "--stamp"]).stdout;
    assert!(stamp.contains(" (clean, 1 file left out)"), "{stamp}");
    let v = tyr(p, &["check", "--stamp", "--format", "json"]).json();
    assert_eq!(v["stamp"]["vcs"]["left_out"], 1);
    let out = tyr(p, &["events", "run.log"]).stdout;
    let note = "note: 1 file of the project is left out of this sparse checkout: items in it are not judged\n";
    assert!(out.contains(note), "{out}");

    write_file(
        p,
        "sub/s.md",
        "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000003\" type=\"req\" key=\"R-3\">\nWhistle.\n</tyr-item>\n",
    );
    for out in said(p) {
        assert!(out.contains("R-3"), "{out}");
    }
}

/// <tyr-item id="7d0c5a10-3b7e-4f0a-9c55-0d1e8f2a6b06" type="integrationtest">
/// Items that leave the project without a change of their file are removed in `diff`,
/// `impact`, `log` and `report --base`: by a model added in their directory, and by an ignore
/// file there that git does not name, since it ignores itself; and between two commits. An
/// item in a file that only the user's own ignore rules hide is added. So also where the base's
/// model does not load, and an edit of a model in a directory moves nothing. A file taken out of
/// the index and edited is changed in the log of its item.
/// <tyr-link type="verifies" target="a6e30435-a442-4df7-bac1-c90eb1ad3f0b"></tyr-link>
/// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
/// </tyr-item>
#[test]
fn items_that_leave_the_project() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    if project(p).is_none() {
        return;
    }
    let one = |change: &str| {
        for out in said(p) {
            assert!(
                out.contains(change) && out.contains("R-3"),
                "{change}\n{out}"
            );
            assert!(!out.contains("R-1 "), "{out}");
        }
    };
    write_file(p, "sub/tyr-model.yaml", "items:\n  - name: req\n");
    one("removed");
    std::fs::remove_file(p.join("sub/tyr-model.yaml")).unwrap();
    write_file(p, "sub/.gitignore", "*\n");
    one("removed");
    let model = read(p, "tyr-model.yaml");
    write_file(p, "tyr-model.yaml", "vcs: [\n");
    commit(p);
    write_file(p, "tyr-model.yaml", &model);
    let out = tyr(p, &["impact"]).stdout;
    assert!(out.contains("removed") && out.contains("R-3"), "{out}");
    commit(p);
    std::fs::remove_file(p.join("sub/.gitignore")).unwrap();
    write_file(p, ".tyrignore", "sub/\n");
    commit(p);
    let between = ["diff", "--base", "HEAD~1", "--head", "HEAD"];
    let out = tyr(p, &between).stdout;
    assert!(out.contains("removed   R-3 "), "{out}");
    std::fs::remove_file(p.join(".tyrignore")).unwrap();
    one("added");
    commit(p);

    std::fs::rename(p.join("sub/s.md"), p.join("mine.md")).unwrap();
    commit(p);
    write_file(p, ".git/info/exclude", "new.md\n");
    let text = read(p, "mine.md");
    let new = text.replace("000000000003", "000000000004");
    write_file(p, "new.md", &new.replace("R-3", "R-4"));
    for out in said(p) {
        assert!(out.contains("added") && out.contains("R-4"), "{out}");
        assert!(!out.contains("R-3 "), "{out}");
    }
    write_file(p, "own/tyr-model.yaml", "items:\n  - name: req\n");
    commit(p);
    write_file(p, "own/tyr-model.yaml", "items:\n  - name: test\n");
    let report = tyr(p, &["report", "--base", "HEAD"]).stdout;
    assert!(!report.contains("models of its directories"), "{report}");
    assert!(git(p, &["rm", "-q", "--cached", "r.md"]));
    let text = read(p, "r.md").replace("Within 9 s.", "Within 5 s.");
    write_file(p, "r.md", &text);
    let log = tyr(p, &["log", "R-1"]).stdout;
    assert!(log.contains("uncommitted changes"), "{log}");
}
