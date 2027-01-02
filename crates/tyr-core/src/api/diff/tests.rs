//! The tests of `api/diff.rs`.

use super::*;
use crate::api::Access;
use std::path::Path;

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// Run git in `dir` without the user's configuration or git's environment.
fn git(dir: &Path, args: &[&str]) {
    let ok = crate::vcs::command_outside_repository("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .is_ok_and(|o| o.status.success());
    assert!(ok, "git {args:?}");
}

fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let p = root.join(file);
    let text = std::fs::read_to_string(&p).unwrap();
    assert!(text.contains(from), "{file} has no '{from}'");
    std::fs::write(p, text.replacen(from, to, 1)).unwrap();
}

fn of<'a>(r: &'a DiffResult, key: &str) -> &'a ItemDiff {
    r.items
        .iter()
        .find(|d| d.item.key.as_deref() == Some(key))
        .unwrap_or_else(|| panic!("no {key} in {:?}", r.items))
}

/// <tyr-item id="b7f3d5a2-1e6c-4c80-95ab-27d4e8f0c913" type="unittest">
/// Of a field with several values, one that the model takes no longer, or never took, is
/// said to be removed or added as written, and those beside it are not; the same values in
/// another order are no change, with such a value among them too.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn a_value_the_model_lacks_is_not_left_out() {
    let model = "items:\n  - name: req\n    fields: [{name: on, type: {type: enum, values: [b, a, c]}, multiple: true}]\n";
    let at = Path::new("/p");
    let m = crate::model::Model::from_str(model, at, &at.join("tyr-model.yaml")).unwrap();
    let sel = Selection {
        only: &[],
        fields: &[],
    };
    let change = |old: Option<&str>, new: Option<&str>| {
        let values = (old.map(str::to_string), new.map(str::to_string));
        let d = field_diff(m.item_type("req"), "on", values, &sel)?;
        assert_eq!((d.old.as_deref(), d.new.as_deref()), (old, new));
        Some((d.added.join(" "), d.removed.join(" ")))
    };
    let said = |a: &str, r: &str| Some((a.to_string(), r.to_string()));
    assert_eq!(change(Some("a, red"), Some("a")), said("", "red"));
    assert_eq!(change(Some("a"), Some("a, red")), said("red", ""));
    assert_eq!(
        change(Some("red, a"), Some("c, a, blue")),
        said("c blue", "red")
    );
    assert_eq!(change(Some("red"), None), said("", "red"));
    assert_eq!(change(Some("red, a, b"), Some("b, a,red")), None);
    assert_eq!(change(Some("a, b"), Some("a, c")), said("c", "b"));
}

/// <tyr-item id="c0e8a4d7-2b95-4f31-a6c7-8d1f3e5b9a42" type="unittest">
/// Which version of the other projects the last commit names is read once for all 24 of
/// them, and only while the model file has changes not committed; `impact` and `diff` then
/// list what moved in the one that has another version.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn versions_named_are_read_once_for_all_projects() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path().canonicalize().unwrap();
    let write = |rel: &str, text: String| {
        let p = top.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    };
    if (crate::vcs::command_outside_repository("git").arg("--version"))
        .output()
        .is_err()
    {
        eprintln!("git is not installed: skipped");
        return;
    }
    // The others in one repository, this one in another.
    let of = |n: usize, version: &str| {
        let version = if n == 1 { version } else { "v1" };
        format!("  - {{id: x/l{n}, path: ../libs/l{n}, version: {version}}}\n")
    };
    let own = |version: &str| {
        let all: String = (1..=24).map(|n| of(n, version)).collect();
        format!("id: x/app\nvcs: git\nexternals:\n{all}items:\n  - name: test\n")
    };
    let item = |text: &str| {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"need\">\n{text}\n</tyr-item>\n"
        )
    };
    for n in 1..=24 {
        let model = format!("id: x/l{n}\nvcs: git\nitems:\n  - name: need\n");
        write(&format!("libs/l{n}/tyr-model.yaml"), model);
        write(&format!("libs/l{n}/n.md"), item("Stop."));
    }
    let commit = |dir: &str, tag: &str| {
        git(&top.join(dir), &["add", "-A"]);
        git(&top.join(dir), &["commit", "-qm", tag]);
        git(&top.join(dir), &["tag", tag]);
    };
    git(&top.join("libs"), &["init", "-q"]);
    commit("libs", "v1");
    write("libs/l1/n.md", item("Stop at once."));
    commit("libs", "v2");
    write("app/tyr-model.yaml", own("v1"));
    git(&top.join("app"), &["init", "-q"]);
    commit("app", "first");

    // The items `impact` and `diff` list, and how often the last commit's model is read to
    // ask it of each project.
    let looks = || {
        let ws = Workspace::open(&top.join("app"), Access::ReadOnly).unwrap();
        let changed = crate::api::history::impact(&ws, &Default::default()).unwrap();
        let items = diff(&ws, &DiffArgs::default()).unwrap().items;
        let vcs = ws.vcs().unwrap();
        let all = changes(ws.project(), vcs.as_ref(), vcs.head(), None).unwrap();
        let model = &ws.project().model;
        let home = Home::new(vcs.as_ref(), model).with_uncommitted(model, &all.all);
        let moved = (1..=24).filter(|n| home.moved(&format!("x/l{n}")).unwrap());
        let moved = moved.count();
        let read = home.listed.borrow().len();
        (changed.changed.len(), items.len(), moved, read)
    };
    write("app/t.md", "Text.\n".to_string());
    assert_eq!(looks(), (0, 0, 0, 0));
    write("app/tyr-model.yaml", own("v2"));
    assert_eq!(looks(), (1, 1, 1, 1));
}

/// <tyr-item id="c955210e-e689-40ea-b6b8-78a042f5fccc" type="unittest">
/// Two versions of items compared through version control: a changed, a removed and
/// an added field; links added and removed, also into another project; the text with
/// its changed words; an item moved to another file, removed, added, obsolete, and
/// written differently with the same content; one commit, two revisions, the first
/// commit and the working tree; one item, paths and the whole project; only some
/// parts or fields; arguments that exclude each other.
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn versions_of_items() {
    if crate::vcs::command_outside_repository("git")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("git is not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["brake", "brake-customer-reqs"] {
        copy(&examples.join(name), &tmp.path().join(name));
    }
    let root = tmp.path().join("brake");
    let p = root.as_path();
    let sys = "requirements/system/brake.md";
    let sw = "requirements/software/brake-sw.md";
    git(p, &["init", "-q"]);
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "First"]);

    // Second: SYS-BRK-1 changes in every part, SYS-BRK-2 goes, SW-BRK-1 loses a
    // field, SW-BRK-2 moves to another file.
    edit(
        p,
        sys,
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    edit(
        p,
        sys,
        "when the driver presses the brake pedal",
        "within 100 ms of the driver pressing the brake pedal",
    );
    edit(
        p,
        sys,
        "<tyr-link type=\"satisfies\" target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\" reviewed=\"v2:sha256:32a23fb8ddf780a0\"/>\n",
        "",
    );
    let text = std::fs::read_to_string(p.join(sys)).unwrap();
    let cut = text.find("```xml tyr\n<tyr-item id=\"90d90628").unwrap();
    std::fs::write(p.join(sys), &text[..cut]).unwrap();
    edit(p, sw, r#" latency_ms="10""#, "");
    let text = std::fs::read_to_string(p.join(sw)).unwrap();
    let from = text.find("```xml tyr\n<tyr-item id=\"53f01fb8").unwrap();
    let to = text.find("```xml tyr\n<tyr-item id=\"224333b9").unwrap();
    std::fs::write(
        p.join("requirements/software/light.md"),
        format!("# Light\n\n{}", &text[from..to]),
    )
    .unwrap();
    std::fs::write(p.join(sw), format!("{}{}", &text[..from], &text[to..])).unwrap();
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "Second"]);

    // Not committed: SYS-BRK-1 retired and linked again, SW-BRK-1 written differently,
    // a new note.
    edit(
        p,
        sys,
        r#"type="sys_req" asil="D""#,
        r#"type="sys_req" obsolete="true" asil="D""#,
    );
    edit(
        p,
        sys,
        "<tyr-field name=\"key\">SYS-BRK-1</tyr-field>\n",
        "<tyr-field name=\"key\">SYS-BRK-1</tyr-field>\n<tyr-link type=\"satisfies\" target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\" reviewed=\"v2:sha256:32a23fb8ddf780a0\"/>\n",
    );
    edit(
        p,
        sw,
        r#"asil="D" status="approved""#,
        r#"status="approved" asil="D""#,
    );
    std::fs::write(
        p.join("requirements/software/notes.md"),
        "```xml tyr\n<tyr-item id=\"0c0f6a6e-1111-4222-8333-444455556666\" type=\"note\">\n```\n\n### A note\n\nText.\n\n```xml tyr\n</tyr-item>\n```\n",
    )
    .unwrap();
    git(p, &["add", "-N", "requirements/software/notes.md"]);

    let ws = Workspace::open(p, Access::ReadOnly).unwrap();
    let run = |a: DiffArgs| diff(&ws, &a);
    let item = |r: &str| DiffArgs {
        item: Some(r.to_string()),
        ..DiffArgs::default()
    };
    let second = || Some("HEAD".to_string());

    // What the second commit changed in SYS-BRK-1, part by part.
    let r = run(DiffArgs {
        commit: second(),
        ..item("SYS-BRK-1")
    })
    .unwrap();
    assert_eq!(r.vcs, "git");
    assert!(r.base.label.starts_with("before ") && r.base.commit.is_none());
    assert_eq!(r.head.commit.as_ref().unwrap().summary, "Second");
    assert!(r.differs());
    let d = &r.items[0];
    assert_eq!((d.change, d.formatting_only), (ItemChange::Modified, false));
    assert_eq!(
        d.fields,
        [FieldDiff {
            name: "status".into(),
            old: Some("approved".into()),
            new: Some("review".into()),
            ..FieldDiff::default()
        }]
    );
    assert_eq!(d.links.len(), 1);
    let l = &d.links[0];
    assert_eq!(
        (l.change, l.link_type.as_str()),
        (LinkChange::Removed, "satisfies")
    );
    assert_eq!(l.project.as_deref(), Some("tyr/brake-customer-reqs"));
    assert_eq!(l.item.as_ref().unwrap().key.as_deref(), Some("CUS-BRK-2"));
    let t = d.text.as_ref().unwrap();
    assert!(t.old.contains("when the driver presses") && t.new.contains("within 100 ms"));
    let lines = &t.hunks[0].lines;
    let ins = lines
        .iter()
        .find(|l| l.op == crate::diff::Op::Insert)
        .unwrap();
    assert!(
        ins.segments
            .iter()
            .any(|s| s.changed && s.text.contains("100"))
    );
    assert!(lines.iter().any(|l| l.op == crate::diff::Op::Equal));

    // Only some parts, or only some fields.
    let r = run(DiffArgs {
        commit: second(),
        only: vec![Part::Text],
        ..item("SYS-BRK-1")
    })
    .unwrap();
    let d = &r.items[0];
    assert!(d.fields.is_empty() && d.links.is_empty() && d.text.is_some());
    let r = run(DiffArgs {
        commit: second(),
        fields: vec!["status".into()],
        ..item("SYS-BRK-1")
    })
    .unwrap();
    let d = &r.items[0];
    assert!(d.fields.len() == 1 && d.links.is_empty() && d.text.is_none());
    let r = run(DiffArgs {
        commit: second(),
        fields: vec!["asil".into()],
        only: vec![Part::Links],
        ..item("SYS-BRK-1")
    })
    .unwrap();
    let d = &r.items[0];
    assert!(d.fields.is_empty() && d.links.len() == 1 && d.text.is_none());
    let r = run(DiffArgs {
        commit: second(),
        fields: vec!["asil".into()],
        ..item("SYS-BRK-1")
    })
    .unwrap();
    assert_eq!(r.items[0].change, ItemChange::Unchanged);
    assert!(!r.differs());
    let e = run(DiffArgs {
        fields: vec!["nope".into()],
        ..item("SYS-BRK-1")
    })
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert!(e.message.contains("latency_ms"), "{e}");

    // The whole commit: a removed field, a moved item, a removed item.
    let r = run(DiffArgs {
        commit: second(),
        ..DiffArgs::default()
    })
    .unwrap();
    let keys: Vec<&str> = r
        .items
        .iter()
        .filter_map(|d| d.item.key.as_deref())
        .collect();
    assert_eq!(keys, ["SW-BRK-1", "SW-BRK-2", "SYS-BRK-1", "SYS-BRK-2"]);
    assert_eq!(
        of(&r, "SW-BRK-1").fields,
        [FieldDiff {
            name: "latency_ms".into(),
            old: Some("10".into()),
            new: None,
            ..FieldDiff::default()
        }]
    );
    let moved = of(&r, "SW-BRK-2");
    assert_eq!(moved.change, ItemChange::Modified);
    assert_eq!(
        moved.moved,
        Some(Moved {
            from: sw.into(),
            to: "requirements/software/light.md".into(),
        })
    );
    assert!(moved.fields.is_empty() && moved.text.is_none() && !moved.formatting_only);
    let gone = of(&r, "SYS-BRK-2");
    assert_eq!(gone.change, ItemChange::Removed);
    assert!(
        gone.fields
            .iter()
            .any(|f| f.name == "asil" && f.new.is_none())
    );
    assert_eq!(gone.links.len(), 1);
    // Limited to paths.
    let r = run(DiffArgs {
        commit: second(),
        paths: vec!["requirements/system".into()],
        ..DiffArgs::default()
    })
    .unwrap();
    assert_eq!(r.items.len(), 2);
    assert_eq!(r.scope, ["requirements/system/"]);
    // In summary: field names without values, and only whether the text changed.
    let full = run(DiffArgs {
        commit: second(),
        ..DiffArgs::default()
    })
    .unwrap();
    let brief = run(DiffArgs {
        commit: second(),
        summary: true,
        ..DiffArgs::default()
    })
    .unwrap();
    assert_eq!(full.items.len(), brief.items.len());
    for (f, b) in full.items.iter().zip(&brief.items) {
        assert_eq!(
            (f.item.id.as_str(), f.change),
            (b.item.id.as_str(), b.change)
        );
        let names = |d: &ItemDiff| d.fields.iter().map(|x| x.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(f), names(b));
        assert!(b.fields.iter().all(|x| x.old.is_none() && x.new.is_none()));
        assert_eq!(f.links.len(), b.links.len());
        assert_eq!((b.text.is_none(), b.text_changed), (true, f.text.is_some()));
    }
    assert!(
        serde_json::to_string(&brief).unwrap().len() < serde_json::to_string(&full).unwrap().len()
    );

    // An item that is gone is found in the versions, by key, id or id prefix.
    for reference in [
        "SYS-BRK-2",
        "90d90628-8b5a-426d-8caf-9f707e50f4ff",
        "90d90628",
    ] {
        let r = run(DiffArgs {
            base: Some("HEAD~1".into()),
            head: second(),
            ..item(reference)
        })
        .unwrap();
        assert_eq!(r.items[0].change, ItemChange::Removed, "{reference}");
        assert_eq!(r.base.commit.as_ref().unwrap().summary, "First");
    }
    let e = run(item("SYS-BRK-9")).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);

    // The first commit added everything.
    let r = run(DiffArgs {
        commit: Some("HEAD~1".into()),
        ..DiffArgs::default()
    })
    .unwrap();
    assert!(r.items.len() >= 5);
    assert!(r.items.iter().all(|d| d.change == ItemChange::Added));
    let d = of(&r, "SYS-BRK-1");
    assert!(d.fields.iter().all(|f| f.old.is_none() && f.name != "type"));
    assert_eq!(d.links.len(), 2);

    // The working tree against the last commit.
    let r = run(DiffArgs::default()).unwrap();
    assert_eq!(r.head.label, "working tree");
    let d = of(&r, "SYS-BRK-1");
    assert_eq!(
        d.fields,
        [FieldDiff {
            name: "obsolete".into(),
            old: None,
            new: Some("true".into()),
            ..FieldDiff::default()
        }]
    );
    assert_eq!(d.links[0].change, LinkChange::Added);
    assert!(d.item.obsolete && d.text.is_none());
    let d = of(&r, "SW-BRK-1");
    assert_eq!((d.change, d.formatting_only), (ItemChange::Modified, true));
    let added: Vec<&ItemDiff> = r
        .items
        .iter()
        .filter(|d| d.change == ItemChange::Added)
        .collect();
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].item.title, "A note");
    assert_eq!(added[0].text.as_ref().unwrap().old, "");
    // Ignoring whitespace also ignores how an item is written.
    let r = run(DiffArgs {
        ignore_whitespace: true,
        ..DiffArgs::default()
    })
    .unwrap();
    assert!(
        r.items
            .iter()
            .all(|d| d.item.key.as_deref() != Some("SW-BRK-1"))
    );
    // What was asked goes with each item, for a long field shown over MCP too.
    assert!(!r.items.is_empty() && r.items.iter().all(|d| d.options.ignore_whitespace));

    // One unchanged item: reported as such, with the commit that last changed it.
    let r = run(item("SW-BRK-2")).unwrap();
    assert_eq!(r.items.len(), 1);
    assert_eq!(r.items[0].change, ItemChange::Unchanged);
    assert_eq!(r.last_change.as_ref().unwrap().summary, "Second");
    let r = run(DiffArgs {
        base: Some("HEAD".into()),
        ..item("SW-BRK-2")
    })
    .unwrap();
    assert!(r.last_change.is_none());

    // Arguments that exclude each other; an item of another project.
    for a in [
        DiffArgs {
            paths: vec![".".into()],
            ..item("SW-BRK-1")
        },
        DiffArgs {
            commit: second(),
            base: second(),
            ..DiffArgs::default()
        },
    ] {
        assert_eq!(run(a).unwrap_err().kind, ErrorKind::InvalidInput);
    }
    let e = run(item("CUS-BRK-1")).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotAllowed);
    assert!(e.message.contains("tyr/brake-customer-reqs"), "{e}");
    let e = run(DiffArgs {
        commit: Some("nope".into()),
        ..DiffArgs::default()
    })
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
}

/// <tyr-item id="802c7203-a7f0-47a8-ace3-110ffd5412af" type="unittest">
/// A log with diffs: an item's log gives the item's diff for each commit and for the
/// uncommitted changes; the project's log gives a diff for each item a commit
/// changed, the same as `diff` for that commit; limiting the comparison leaves out
/// the commits that changed nothing compared and still finds as many as asked for;
/// without diffs the log carries none.
/// <tyr-link type="verifies" target="5dcfb12d-9802-40e9-833c-8d870dc318b7"></tyr-link>
/// </tyr-item>
#[test]
fn log_with_diffs() {
    use crate::api::history::{LogArgs, log};
    if crate::vcs::command_outside_repository("git")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("git is not installed: skipped");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for name in ["brake", "brake-customer-reqs"] {
        copy(&examples.join(name), &tmp.path().join(name));
    }
    let root = tmp.path().join("brake");
    let p = root.as_path();
    let sys = "requirements/system/brake.md";
    git(p, &["init", "-q"]);
    git(p, &["add", "-A"]);
    git(p, &["commit", "-qm", "First"]);
    // Second: the text. Third: the status. Fourth: the text again. Then uncommitted:
    // the status.
    edit(
        p,
        sys,
        "when the driver presses",
        "as soon as the driver presses",
    );
    git(p, &["commit", "-qam", "Second"]);
    edit(
        p,
        sys,
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    git(p, &["commit", "-qam", "Third"]);
    edit(
        p,
        sys,
        "as soon as the driver presses",
        "once the driver presses",
    );
    git(p, &["commit", "-qam", "Fourth"]);
    edit(
        p,
        sys,
        r#"asil="D" status="review""#,
        r#"asil="D" status="draft""#,
    );

    let ws = Workspace::open(p, Access::ReadOnly).unwrap();
    let item = || LogArgs {
        item: Some("SYS-BRK-1".into()),
        ..LogArgs::default()
    };
    let names = |r: &crate::api::history::LogResult| -> Vec<String> {
        r.commits.iter().map(|c| c.commit.summary.clone()).collect()
    };

    // Without diffs: none are computed.
    let r = log(&ws, &item()).unwrap();
    assert_eq!(names(&r), ["Fourth", "Third", "Second", "First"]);
    assert!(r.working_tree_diffs.is_empty());
    assert!(r.commits.iter().all(|c| c.diffs.is_empty()));
    assert_eq!(r.uncommitted, Some(true));

    // The item's log with diffs.
    let r = log(
        &ws,
        &LogArgs {
            patch: true,
            ..item()
        },
    )
    .unwrap();
    assert_eq!(names(&r), ["Fourth", "Third", "Second", "First"]);
    let wt = &r.working_tree_diffs;
    assert_eq!(wt.len(), 1);
    assert_eq!(wt[0].fields[0].new.as_deref(), Some("draft"));
    assert!(r.commits.iter().all(|c| c.diffs.len() == 1));
    let fourth = &r.commits[0].diffs[0];
    assert!(fourth.fields.is_empty() && fourth.text.is_some());
    let third = &r.commits[1].diffs[0];
    assert!(third.text.is_none());
    assert_eq!(third.fields[0].old.as_deref(), Some("approved"));
    assert_eq!(r.commits[3].diffs[0].change, ItemChange::Added);
    // The same as `diff` for that commit.
    let d = diff(
        &ws,
        &DiffArgs {
            item: Some("SYS-BRK-1".into()),
            commit: Some(r.commits[1].commit.id.clone()),
            ..DiffArgs::default()
        },
    )
    .unwrap();
    assert_eq!(d.items[0].fields, third.fields);

    // Only the status: the commits that changed the text are left out, and the limit
    // counts those shown. A diff option alone implies the diffs.
    let status = || LogArgs {
        fields: vec!["status".into()],
        ..item()
    };
    assert!(status().with_diffs());
    let r = log(&ws, &status()).unwrap();
    assert_eq!(names(&r), ["Third", "First"]);
    assert_eq!(r.uncommitted, Some(true));
    let r = log(
        &ws,
        &LogArgs {
            limit: Some(1),
            only: vec![Part::Text],
            ..item()
        },
    )
    .unwrap();
    assert_eq!(names(&r), ["Fourth"]);
    assert!(r.working_tree_diffs.is_empty());
    assert_eq!(r.uncommitted, Some(false), "no text is uncommitted");
    let e = log(
        &ws,
        &LogArgs {
            fields: vec!["nope".into()],
            ..item()
        },
    )
    .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);

    // The project's log: a diff for each item a commit changed.
    let r = log(
        &ws,
        &LogArgs {
            patch: true,
            ..LogArgs::default()
        },
    )
    .unwrap();
    assert_eq!(names(&r), ["Fourth", "Third", "Second", "First"]);
    assert_eq!(r.working_tree.len(), 1);
    assert_eq!(r.working_tree_diffs.len(), 1);
    for c in &r.commits {
        let changed: Vec<&str> = c.changed.iter().map(|c| c.item.id.as_str()).collect();
        let diffed: Vec<&str> = c.diffs.iter().map(|d| d.item.id.as_str()).collect();
        assert_eq!(changed, diffed, "{}", c.commit.summary);
    }
    assert!(r.commits[3].diffs.len() >= 5);
    let r = log(
        &ws,
        &LogArgs {
            only: vec![Part::Links],
            paths: vec!["requirements/system".into()],
            ..LogArgs::default()
        },
    )
    .unwrap();
    assert_eq!(names(&r), ["First"]);
    assert!(r.working_tree.is_empty());
    assert_eq!(r.commits[0].changed.len(), 2);
    assert!(
        r.commits[0]
            .diffs
            .iter()
            .all(|d| d.text.is_none() && !d.links.is_empty())
    );
}

/// The commit id `rev` names in the repository at `dir`.
fn rev_parse(dir: &Path, rev: &str) -> String {
    let o = crate::vcs::command_outside_repository("git")
        .args(["rev-parse", rev])
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(o.status.success(), "git rev-parse {rev}");
    String::from_utf8(o.stdout).unwrap().trim().to_string()
}

/// <tyr-item id="4fa7a3c1-be3c-407a-88cc-8df81403cb3c" type="unittest">
/// An external project's item in a repository of its own, with and without `vcs:` in
/// its model: `review --list` gives the version reviewed from that repository, and
/// `diff` of the item with it as the base compares it there; without a base the
/// versions and the last change are named from that repository; a revision only this project's history
/// has is refused with the reason, an unknown one is not found, and without a
/// repository the item has no history.
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn external_item_in_its_own_repository() {
    if crate::vcs::command_outside_repository("git")
        .arg("--version")
        .output()
        .is_err()
    {
        eprintln!("git is not installed: skipped");
        return;
    }
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    for own_vcs in [false, true] {
        let tmp = tempfile::tempdir().unwrap();
        let top = tmp.path();
        for name in ["brake", "brake-customer-reqs"] {
            copy(&examples.join(name), &top.join(name));
        }
        let p = top.join("brake");
        let cus = top.join("brake-customer-reqs");
        if own_vcs {
            let m = cus.join("tyr-model.yaml");
            let text = std::fs::read_to_string(&m).unwrap();
            std::fs::write(&m, format!("{text}\nvcs: git\n")).unwrap();
        }
        for dir in [&p, &cus] {
            git(dir, &["init", "-q"]);
            git(dir, &["add", "-A"]);
            git(dir, &["commit", "-qm", "First"]);
        }
        edit(
            &cus,
            "requirements/customer.md",
            "no later than 150 ms",
            "no later than 120 ms",
        );
        git(&cus, &["commit", "-qam", "Amend"]);
        let first = rev_parse(&cus, "HEAD~1");
        let amend = rev_parse(&cus, "HEAD");
        let home = rev_parse(&p, "HEAD");

        let mut ws = Workspace::open(&p, Access::ReadOnly).unwrap();
        let list = crate::api::review::ReviewArgs {
            list: true,
            ..Default::default()
        };
        let r = crate::api::review::run(&mut ws, &list).unwrap();
        let l = r
            .links
            .iter()
            .find(|l| l.target.key.as_deref() == Some("CUS-BRK-2"))
            .expect("a link to CUS-BRK-2 to review");
        assert_eq!(l.state, "suspect");
        let v = l.reviewed_version.as_ref().expect("its reviewed version");
        assert_eq!(
            (v.summary.as_str(), v.id.as_str()),
            ("First", first.as_str())
        );

        let item = |base: Option<&str>| DiffArgs {
            item: Some("CUS-BRK-2".into()),
            base: base.map(str::to_string),
            ..DiffArgs::default()
        };
        // Since the version reviewed, in its own repository.
        let r = diff(&ws, &item(Some(&first))).unwrap();
        assert_eq!(r.vcs, "git");
        assert_eq!(r.base.commit.as_ref().unwrap().summary, "First");
        let d = of(&r, "CUS-BRK-2");
        assert_eq!(d.change, ItemChange::Modified);
        let t = d.text.as_ref().unwrap();
        assert!(
            t.old.contains("150 ms") && t.new.contains("120 ms"),
            "{t:?}"
        );

        // Without a base: its own last commit, not this project's.
        let r = diff(&ws, &item(None)).unwrap();
        assert_eq!(of(&r, "CUS-BRK-2").change, ItemChange::Unchanged);
        let c = r.base.commit.as_ref().unwrap();
        assert_eq!(
            (c.summary.as_str(), c.id.as_str()),
            ("Amend", amend.as_str())
        );
        assert_eq!(r.last_change.as_ref().unwrap().summary, "Amend");

        // A version of this project's history only: refused with the reason.
        let e = diff(&ws, &item(Some(&home))).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotAllowed, "{}", e.message);
        assert!(
            e.message.contains("tyr/brake-customer-reqs")
                && e.message.contains("another repository"),
            "{}",
            e.message
        );
        let e = diff(&ws, &item(Some("deadbeef"))).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound, "{}", e.message);

        // No repository: no history.
        std::fs::remove_dir_all(cus.join(".git")).unwrap();
        let mut ws = Workspace::open(&p, Access::ReadOnly).unwrap();
        let r = crate::api::review::run(&mut ws, &list).unwrap();
        let l = r
            .links
            .iter()
            .find(|l| l.target.key.as_deref() == Some("CUS-BRK-2"))
            .unwrap();
        assert!(l.reviewed_version.is_none());
        let e = diff(&ws, &item(None)).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotAllowed, "{}", e.message);
        // Its own `vcs: git` names the directory that is not in a repository.
        let why = if own_vcs {
            "not inside a git work tree"
        } else {
            "has no history"
        };
        assert!(e.message.contains(why), "{}", e.message);
    }
}

/// <tyr-item id="339610a9-33c5-4e7c-8b28-515fec363650" type="unittest">
/// A long field's change is a text's: a point added to a list of three is one added
/// line, a value added whole is all added, a change in whitespace alone is shown
/// where it is ignored in the text, and a short value and the values a list gained
/// have none.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn a_long_field_is_compared_as_a_text() {
    let field = |old: Option<&str>, new: Option<&str>| FieldDiff {
        name: "acceptance".into(),
        old: old.map(str::to_string),
        new: new.map(str::to_string),
        ..FieldDiff::default()
    };
    let o = Options::default();
    let lines = |t: &TextDiff, op| {
        (t.hunks.iter().flat_map(|h| &h.lines))
            .filter(|l| l.op == op)
            .map(|l| l.text.clone())
            .collect::<Vec<_>>()
    };
    let three = "- one\n- two\n- three";
    let t = field(Some(three), Some("- one\n- two\n- new\n- three"))
        .text(&o)
        .unwrap();
    assert_eq!(lines(&t, crate::diff::Op::Insert), ["- new"]);
    assert!(lines(&t, crate::diff::Op::Delete).is_empty());
    let t = field(None, Some(three)).text(&o).unwrap();
    assert_eq!(lines(&t, crate::diff::Op::Insert).len(), 3);
    let w = Options {
        ignore_whitespace: true,
        ..o
    };
    let t = field(Some("a\nb"), Some("a\n  b")).text(&w).unwrap();
    assert_eq!(lines(&t, crate::diff::Op::Insert), ["  b"]);
    assert!(field(Some("must"), Some("should")).text(&o).is_none());
    // Only the line ends differ: nothing a text's diff could show.
    assert!(field(Some("a\nb"), Some("a\r\nb")).text(&o).is_none());
    let long = "eu, us, uk, jp, cn, in, br, au, nz, za, mx, ca";
    let list = FieldDiff {
        added: vec!["ca".into()],
        ..field(Some(long), Some(long))
    };
    assert!(!list.is_long() && list.text(&o).is_none());
}
