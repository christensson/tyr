//! `tyr doc`: documents read, and their text changed.

use super::*;

/// <tyr-item id="1adb2a19-df46-4c68-a10e-b39c8f50320a" type="integrationtest">
/// A document built with tyr alone: `doc --add` starts a new file with its title and
/// introduction, items are created in it, headings go in before items, `create --before`
/// places an item, `doc --replace` changes prose but not item text, `doc --outline` shows
/// prose and items in order (`--item-text` with each item's id and text), and `delete` removes an item but not one that is linked to.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// <tyr-link type="verifies" target="5a9f887f-320a-47e1-ab19-8af46625a5ef"></tyr-link>
/// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
/// </tyr-item>
#[test]
fn documents_with_tyr_alone() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    assert_eq!(tyr(p, &["init"]).code, 0);
    let f = "reqs/system.md";
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    ok(&[
        "doc",
        f,
        "--add",
        "# System requirements\n\nWhat the system shall do.",
    ]);
    let id = |out: String| out.split_whitespace().nth(1).unwrap().to_string();
    let start = id(ok(&[
        "create",
        "sys_req",
        f,
        "-f",
        "key=REQ-SYS-#",
        "--title",
        "Start",
        "--text",
        "It shall start.",
    ]));
    let stop = id(ok(&[
        "create",
        "sys_req",
        f,
        "-f",
        "key=REQ-SYS-#",
        "--title",
        "Stop",
        "--text",
        "It shall stop.",
    ]));
    ok(&["doc", "--add", "## Stopping", "--before", &stop]);
    ok(&["doc", "--add", "## Starting", "--before", &start]);
    let power = id(ok(&[
        "create",
        "sys_req",
        "--before",
        &start,
        "--title",
        "Power on",
        "-f",
        "key=REQ-SYS-#",
    ]));
    ok(&[
        "doc",
        f,
        "--replace",
        "shall do.",
        "--with",
        "shall do, from power on to stop.",
    ]);
    let r = tyr(
        p,
        &["doc", f, "--replace", "It shall start.", "--with", "x"],
    );
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("not in the prose"), "{}", r.stderr);

    let j = tyr(p, &["doc", f, "--outline", "--format", "json"]).json();
    let parts: Vec<String> = j["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p["text"].as_str() {
            Some(t) => t.lines().last().unwrap().to_string(),
            None => p["item"]["title"].as_str().unwrap().to_string(),
        })
        .collect();
    assert_eq!(
        parts,
        ["## Starting", "Power on", "Start", "## Stopping", "Stop"]
    );
    assert!(
        j["parts"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("# System requirements\n\nWhat the system shall do, from power on")
    );
    assert!(j["parts"][1]["item"].get("text").is_none());
    assert!(j["parts"][1]["item"].get("id").is_none(), "{j}");
    let j = tyr(p, &["doc", f, "--outline"]);
    assert!(
        j.stdout.contains("[") && j.stdout.contains("Power on"),
        "{}",
        j.stdout
    );
    // With --item-text: the items' ids and text too, in order with the prose.
    let j = tyr(p, &["doc", f, "--item-text", "--format", "json"]).json();
    let text = j["parts"][1]["item"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("Power on"), "{j}");
    for part in j["parts"].as_array().unwrap() {
        if let Some(id) = part["item"].get("id") {
            let shown = tyr(p, &["show", id.as_str().unwrap(), "--format", "json"]).json();
            assert_eq!(shown["id"], *id, "{shown}");
        } else {
            assert!(part.get("item").is_none(), "{part}");
        }
    }
    assert!(
        tyr(p, &["doc", f, "--item-text"])
            .stdout
            .contains("Power on"),
        "text form"
    );

    // Delete: not while something links to it.
    let sw = id(ok(&[
        "create",
        "sw_req",
        "reqs/sw.md",
        "-f",
        "key=REQ-SW-#",
        "--title",
        "S",
        "-l",
        &power,
    ]));
    let r = tyr(p, &["delete", &power]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is linked from"), "{}", r.stderr);
    // Several at once, in any order: a link between them does not count. The last item of
    // a file takes the file with it.
    let out = ok(&["delete", &power, &sw]);
    assert!(out.contains("removed reqs/sw.md"), "{out}");
    assert_eq!(out.matches("deleted: ").count(), 2, "{out}");
    let text = read(p, f);
    assert!(!text.contains("Power on"), "{text}");
    assert!(text.contains("## Starting\n\n```xml tyr\n"), "{text}");
    assert!(!p.join("reqs/sw.md").exists());
    assert!(tyr(p, &["check"]).stdout.contains("ok: 2 items"));
}

/// <tyr-item id="1c8e5a3f-7b2d-4f9c-b4a6-3e0d9c2b8f75" type="integrationtest">
/// On the command line a document starts with `create --doc-title --intro --heading`, and
/// `tyr doc FILE --from` applies several prose edits at once.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn a_document_on_the_command_line() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    let r = tyr(
        p,
        &[
            "create",
            "note",
            f,
            "--title",
            "First",
            "--doc-title",
            "Notes",
            "--intro",
            "Loose ends.",
            "--heading",
            "Open",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, f);
    assert!(
        text.starts_with("# Notes\n\nLoose ends.\n\n## Open\n"),
        "{text}"
    );
    std::fs::write(p.join("edits.json"), json!([{"replace": "Loose ends.", "with": "Loose ends, kept."}, {"replace": "## Open", "with": "## Still open"}]).to_string()).unwrap();
    let r = tyr(p, &["doc", f, "--from", "edits.json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("2 edits"), "{}", r.stdout);
    let text = read(p, f);
    assert!(
        text.contains("Loose ends, kept.") && text.contains("## Still open"),
        "{text}"
    );
    assert_eq!(tyr(p, &["check"]).code, 0);
}

/// <tyr-item id="81f704ad-36fb-4a9d-a4fa-79fce8c9a138" type="integrationtest">
/// A list of edits that names a file that is there but cannot be read as text (Latin-1, a
/// picture, a folder, on Unix also one without the right to read it and a link that leads
/// nowhere), as `file` or as `to`, is refused with the file and the reason; every file keeps
/// its bytes, also those good edits before it change or make. When another edit of a list
/// fails, a file and folder an edit before it made are gone again.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn refused_edits_leave_unreadable_files() {
    let d = example();
    let p = d.path();
    let good = "# Good\n\nOld text.\n\n## Two\n\nEnd.\n";
    std::fs::write(p.join("good.md"), good).unwrap();
    let latin: &[u8] = b"# Gr\xfcn\n\nOld text.\n";
    let picture: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\xff\xfe";
    std::fs::write(p.join("latin.md"), latin).unwrap();
    std::fs::write(p.join("logo.png"), picture).unwrap();
    std::fs::create_dir(p.join("folder.md")).unwrap();
    std::fs::write(p.join("folder.md/in.md"), "In.\n").unwrap();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut cases = vec![
        ("latin.md", "'latin.md' is not valid UTF-8"),
        ("logo.png", "'logo.png' is not valid UTF-8"),
        ("folder.md", "'folder.md' is a folder, not a file"),
    ];
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::os::unix::fs::symlink("nowhere.md", p.join("link.md")).unwrap();
        cases.push(("link.md", "'link.md' is a link that leads nowhere"));
        let shut = p.join("shut.md");
        std::fs::write(&shut, "Old text.\n").unwrap();
        std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(0o000)).unwrap();
        // Root reads it all the same.
        if std::fs::read(&shut).is_err() {
            cases.push(("shut.md", "cannot read 'shut.md': "));
        }
    }
    let refused = |last: serde_json::Value, why: &str| {
        let edits = json!([
            {"file": "good.md", "replace": "Old", "with": "New"},
            {"file": "new/deep/made.md", "add": "# Made"},
            last
        ]);
        let r = tyr_stdin(p, &["doc", "--from", "-"], &edits.to_string());
        assert_eq!(r.code, 2, "{edits}: {}", r.stdout);
        assert!(
            r.stderr.contains(&format!("edit 3 of 3: {why}"))
                && r.stderr.contains("; nothing was changed"),
            "{edits}: {}",
            r.stderr
        );
        assert_eq!(read(p, "good.md"), good, "{edits}");
        assert!(!p.join("new").exists(), "{edits}");
        assert_eq!(std::fs::read(p.join("latin.md")).unwrap(), latin);
        assert_eq!(std::fs::read(p.join("logo.png")).unwrap(), picture);
        assert_eq!(read(p, "folder.md/in.md"), "In.\n");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let to = std::fs::read_link(p.join("link.md")).unwrap();
            assert_eq!(to.to_str(), Some("nowhere.md"), "{edits}");
            assert!(!p.join("nowhere.md").exists(), "{edits}");
            let shut = p.join("shut.md");
            let mode = |m| std::fs::set_permissions(&shut, std::fs::Permissions::from_mode(m));
            mode(0o600).unwrap();
            assert_eq!(read(p, "shut.md"), "Old text.\n", "{edits}");
            mode(0o000).unwrap();
        }
    };
    for (file, why) in cases {
        refused(json!({"file": file, "replace": "Old", "with": "New"}), why);
        refused(json!({"file": "good.md", "move": "Two", "to": file}), why);
    }
    refused(
        json!({"file": "good.md", "replace": "not there", "with": "x"}),
        "",
    );
}

/// <tyr-item id="7d824a9f-5b0b-4350-9088-a3fc3a83a599" type="integrationtest">
/// A new document comes with its item or not at all: when the item cannot be written below
/// the introduction (its code block is not closed), or its type or fields are refused, no
/// file and no folder made for it is left.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn no_document_without_its_item() {
    let d = example();
    let p = d.path();
    // The first fails after the document is written, the second before it.
    for more in [&["--intro", "```\nnot closed"][..], &["-f", "nothing=1"]] {
        let mut args = vec![
            "create",
            "note",
            "requirements/a/b/new.md",
            "--title",
            "First",
        ];
        args.extend(["--doc-title", "Notes"]);
        args.extend(more);
        let r = tyr(p, &args);
        assert_ne!(r.code, 0, "{}", r.stdout);
        assert!(!p.join("requirements/a").exists(), "{}", r.stderr);
    }
}

/// <tyr-item id="a598c522-2afb-483d-9672-b7e2204259fc" type="integrationtest" runs_on="linux, macos">
/// `create` writes no new file outside the project: not above it, nor through a folder that
/// is a link to one outside, which the project's files are not read from.
/// <tyr-link type="verifies" target="af3051e2-63e0-491a-9aac-09e01caaa7e9"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn no_document_outside_the_project() {
    let d = example();
    let p = d.path();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), p.join("requirements/out")).unwrap();
    for f in [
        "requirements/out/new.md",
        "requirements/out/a/new.md",
        "../../new.md",
    ] {
        let r = tyr(
            p,
            &["create", "note", f, "--title", "N", "--doc-title", "D"],
        );
        assert_ne!(r.code, 0, "{f}: {}", r.stdout);
        assert!(r.stderr.contains("outside the project"), "{}", r.stderr);
    }
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}

/// <tyr-item id="2f0b7c4e-9a1d-4c6b-8e3f-5d7a1b9c0e42" type="integrationtest">
/// `tyr doc FILE --item-text` gives each item the values its layout places, by place and
/// name: the paths' layout in a specification, a list's own layout for the items it
/// shows, the document's for a query's, and nothing with `--outline` alone.
/// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
/// </tyr-item>
#[test]
fn doc_gives_layout_values() {
    let d = example();
    let p = d.path();
    let doc = |f: &str, more: &[&str]| -> serde_json::Value {
        let mut args = vec!["doc", f, "--format", "json"];
        args.extend(more);
        tyr(p, &args).json()
    };
    let items = |j: &serde_json::Value| -> Vec<serde_json::Value> {
        j["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.get("item").cloned())
            .collect()
    };
    let sw = doc("requirements/software/brake-sw.md", &["--item-text"]);
    assert_eq!(
        items(&sw)[0]["placed"],
        serde_json::json!({
            "left": [{"name": "key", "value": "SW-BRK-1"}],
            "right": [{"name": "status", "value": "approved"}],
            "after": [{"name": "asil", "value": "D"}, {"name": "latency_ms", "value": 10.0}],
        })
    );
    let sys = doc("requirements/system/brake.md", &["--item-text"]);
    assert_eq!(
        items(&sys)[0]["placed"]["before"][0],
        serde_json::json!({"name": "asil", "value": "D"})
    );
    assert!(
        items(&doc("requirements/system/brake.md", &["--outline"]))[0]
            .get("placed")
            .is_none()
    );
    // The first list names sw-spec; the query's list names none: overview.md's layout,
    // the built-in one.
    let f = p.join("requirements/overview.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(
        &f,
        text.replacen("<tyr-list>", "<tyr-list layout=\"sw-spec\">", 1),
    )
    .unwrap();
    let o = items(&doc("requirements/overview.md", &["--item-text"]));
    assert_eq!(o[0]["item"], "SW-BRK-1");
    assert_eq!(o[0]["placed"]["after"][0]["name"], "asil");
    let found = o.iter().find(|i| i["item"] == "SYS-BRK-2").unwrap();
    assert_eq!(
        found["placed"],
        serde_json::json!({
            "left": [{"name": "key", "value": "SYS-BRK-2"}],
            "right": [{"name": "status", "value": "review"}],
        })
    );
}

/// <tyr-item id="3c5abdf1-c44b-46da-91d4-9f913d1e8234" type="integrationtest">
/// `tyr doc` lists the files with items, in path order with their counts in one column
/// and the totals; `--tree` shows them as a tree of their directories below the scope;
/// a directory narrows both; a file shows its items as `show --use-layout` does, then
/// names `--outline` for the headings and prose, and refuses `--tree`; the JSON gives the
/// scope, the files with their counts and the total; obsolete items are counted and
/// named; a missing path and a file without items are errors. `--containing` lists the documents holding items, each once, in path
/// order, an external one marked; `--tui` is refused where it cannot open one document.
/// <tyr-link type="verifies" target="c90344fb-5997-41fd-ba31-ede180a5dc95"></tyr-link>
/// <tyr-link type="verifies" target="b3c6a763-2f37-44e9-bd63-4ae73231c97f"></tyr-link>
/// </tyr-item>
#[test]
fn doc_command() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    assert_eq!(
        ok(&["doc"]),
        "requirements/overview.md           0 items, 6 references, 2 lists, 1 table\n\
         requirements/software/brake-sw.md  3 items, 1 reference\n\
         requirements/system/brake.md       2 items  owner=Brake team  status=approved\n\
         src/lib.rs                         1 item, 1 reference\n\
         tests/test_latency.cpp             1 item\n\
         tests/test_light.py                1 item\n\
         \n\
         8 items in 6 documents\n"
    );
    assert_eq!(
        ok(&["doc", "--tree"]),
        "./\n\
         ├─ requirements/\n\
         │  ├─ software/\n\
         │  │  └─ brake-sw.md    3 items, 1 reference\n\
         │  ├─ system/\n\
         │  │  └─ brake.md       2 items  owner=Brake team  status=approved\n\
         │  └─ overview.md       0 items, 6 references, 2 lists, 1 table\n\
         ├─ src/\n\
         │  └─ lib.rs            1 item, 1 reference\n\
         └─ tests/\n   \
         ├─ test_latency.cpp  1 item\n   \
         └─ test_light.py     1 item\n\
         \n\
         8 items in 6 documents\n"
    );
    assert_eq!(
        ok(&["doc", "requirements", "--tree"]),
        "requirements/\n\
         ├─ software/\n\
         │  └─ brake-sw.md  3 items, 1 reference\n\
         ├─ system/\n\
         │  └─ brake.md     2 items  owner=Brake team  status=approved\n\
         └─ overview.md     0 items, 6 references, 2 lists, 1 table\n\
         \n\
         5 items in 3 documents\n"
    );
    let list = ok(&["doc", "requirements"]);
    assert!(
        list.ends_with("5 items in 3 documents\n") && !list.contains("src/"),
        "{list}"
    );

    // A file: its items by its layout, as show --use-layout gives them.
    let f = "requirements/software/brake-sw.md";
    assert_eq!(
        ok(&["doc", f, "--plain"]),
        format!(
            "{}\n`tyr doc {f} --outline` shows the headings and prose too\n",
            ok(&["show", f, "--use-layout", "--plain"])
        )
    );
    assert_eq!(
        ok(&["doc", f, "--format", "json"]),
        ok(&["show", f, "--use-layout", "--format", "json"])
    );
    let r = tyr(p, &["doc", f, "--tree"]);
    assert!(
        r.code != 0 && r.stderr.contains("is a file"),
        "{}",
        r.stderr
    );

    let j = tyr(p, &["doc", "requirements", "--format", "json"]).json();
    assert_eq!(
        j,
        serde_json::json!({
            "scope": "requirements/",
            "documents": [
                {"file": "requirements/overview.md", "items": 0, "obsolete": 0, "refs": 6, "lists": 2, "tables": 1},
                {"file": "requirements/software/brake-sw.md", "items": 3, "obsolete": 0, "refs": 1},
                {"file": "requirements/system/brake.md", "items": 2, "obsolete": 0,
                 "fields": {"owner": "Brake team", "status": "approved"}}
            ],
            "items": 5
        })
    );

    let r = tyr(p, &["doc", "nope"]);
    assert!(
        r.code != 0 && r.stderr.contains("no file or directory 'nope'"),
        "{}",
        r.stderr
    );
    // A Markdown file without items yet shows its prose; another file says so.
    let r = tyr(p, &["doc", "README.md"]);
    assert!(
        r.code == 0
            && r.stdout.trim_end().ends_with(
                "no items yet: make one of its text with `tyr create TYPE README.md --prose TEXT`"
            ),
        "{}{}",
        r.stdout,
        r.stderr
    );
    std::fs::write(p.join("src/empty.cpp"), "int x;\n").unwrap();
    let r = tyr(p, &["doc", "src/empty.cpp"]);
    assert!(
        r.code != 0 && r.stderr.contains("no items in 'src/empty.cpp'"),
        "{}",
        r.stderr
    );
    std::fs::remove_file(p.join("src/empty.cpp")).unwrap();

    // The documents holding items: each once, in path order; an external one marked. Then
    // those that only refer to them.
    assert_eq!(
        ok(&["doc", "--containing", "SW-BRK-1"]),
        "requirements/software/brake-sw.md  3 items, 1 reference\n\n3 items in 1 document\n\n\
         Documents that refer to SW-BRK-1\n\
         requirements/overview.md  0 items, 6 references, 2 lists, 1 table\n"
    );
    let many = ok(&[
        "doc",
        "--containing",
        "SYS-BRK-2",
        "--containing",
        "SW-BRK-1",
        "--containing",
        "SW-BRK-2",
        "--containing",
        "CUS-BRK-1",
    ]);
    assert_eq!(
        many,
        "requirements/software/brake-sw.md  3 items, 1 reference\n\
         requirements/system/brake.md       2 items  owner=Brake team  status=approved\n\
         requirements/customer.md           3 items  in project tyr/brake-customer-reqs\n\
         \n\
         8 items in 3 documents\n\
         \n\
         Documents that refer to SYS-BRK-2, SW-BRK-1, SW-BRK-2, CUS-BRK-1\n\
         requirements/overview.md  0 items, 6 references, 2 lists, 1 table\n\
         src/lib.rs                1 item, 1 reference\n"
    );
    let j = tyr(p, &["doc", "--containing", "CUS-BRK-1", "--format", "json"]).json();
    assert_eq!(
        j["documents"][0]["project"], "tyr/brake-customer-reqs",
        "{j}"
    );
    let r = tyr(p, &["doc", "--containing", "NOPE"]);
    assert!(
        r.code != 0 && r.stderr.contains("no item matches 'NOPE'"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["doc", "--containing", "SW-BRK-1", "requirements"]);
    assert_eq!(r.code, 2, "{}", r.stderr);

    // --tui: refused where it cannot open one document (checked before the terminal).
    for (args, msg) in [
        (
            &["doc", "--tui", "--format", "json"][..],
            "cannot be combined with --format",
        ),
        (
            &[
                "doc",
                "--tui",
                "--containing",
                "SW-BRK-1",
                "--containing",
                "SW-BRK-2",
            ][..],
            "opens one document",
        ),
        // A Markdown file without items opens (here, without a terminal, it cannot).
        (&["doc", "--tui", "README.md"][..], "needs a terminal"),
        (&["doc", "--tui", "--tree"][..], "cannot be used with"),
        (&["doc", "--readonly"][..], "--tui"),
    ] {
        let r = tyr(p, args);
        assert_ne!(r.code, 0, "{args:?}");
        let msg = if cfg!(feature = "tui") || msg.contains("cannot be used") || msg == "--tui" {
            msg
        } else {
            "built without the terminal UI"
        };
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }

    // Obsolete items are counted, and named.
    let r = tyr(p, &["obsolete", "SW-BRK-2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        ok(&["doc"])
            .contains("requirements/software/brake-sw.md  3 items (1 obsolete), 1 reference\n"),
        "{}",
        ok(&["doc"])
    );
}

/// <tyr-item id="373e9f09-285e-4bcf-ad92-d73d9a5d63cb" type="integrationtest">
/// Layouts of the document view: `tyr model` lists them, `tyr check` reports a
/// `<tyr-doc>` naming an unknown layout, written in the wrong place or naming its layout
/// with `layout` instead of `tyr-layout`, and `check --fix`
/// keeps the attributes of a `<tyr-doc>` as written while it rewrites tags in the other style.
/// <tyr-link type="verifies" target="5a3e391c-1d42-4539-882e-a48699479e60"></tyr-link>
/// <tyr-link type="verifies" target="0ce1465f-f8ce-4256-afb6-9d33d78c0715"></tyr-link>
/// </tyr-item>
#[test]
fn layouts_and_doc_tag() {
    let d = example();
    let p = d.path();
    let model = path(p, "tyr-model.yaml");
    let m = read(p, "tyr-model.yaml");
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout.contains(
            "layouts (document view):\n  sw-spec  default under requirements/software/**\n"
        ),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    assert_eq!(j["layouts"][0]["items"]["sw_req"]["left"][0], "key", "{j}");

    // A document naming a layout, one naming none the model has, a misplaced tag.
    let doc = "# Notes\n\n```xml tyr\n<tyr-doc tyr-layout=\"sw-spec\"/>\n```\n\nText.\n";
    std::fs::write(path(p, "requirements/notes.md"), doc).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("0 warnings"),
        "a tag in its block is no stray text: {}",
        r.stdout
    );
    std::fs::write(
        path(p, "requirements/notes.md"),
        doc.replace("sw-spec", "nope"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("notes.md:4:1: error[unknown-layout]: layout 'nope' is not defined (the model has: sw-spec, sys-spec)"),
        "{}",
        r.stdout
    );
    std::fs::write(
        path(p, "requirements/notes.md"),
        format!(
            "{doc}\n<tyr-doc tyr-layout=\"sw-spec\"/>\n<tyr-doc tyr-layout=\"sw-spec\" x=\"1\"/>\n"
        ),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(
        r.stdout.matches("error[misplaced-doc-tag]").count(),
        2,
        "{}",
        r.stdout
    );
    // The layout is named by `tyr-layout`; a plain `layout` is no attribute of the tag.
    std::fs::write(
        path(p, "requirements/notes.md"),
        doc.replace("tyr-layout", "layout"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains("error[unknown-field]: unknown field 'layout' for tyr-doc (known: owner, status); the layout is named by tyr-layout=\"…\""),
        "{}",
        r.stdout
    );

    // Rewriting item tags rewrites the document's tag too, its layout as written.
    std::fs::write(path(p, "requirements/notes.md"), doc).unwrap();
    let f = "requirements/system/brake.md";
    let fenced = read(p, f).replace("<tyr-doc ", "<tyr-doc tyr-layout=\"sys-spec\" ");
    let plain: String = fenced
        .lines()
        .filter(|l| !matches!(*l, "```xml tyr" | "```"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(path(p, f), plain).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("rewrote the tags of 2 items and the document's tag"),
        "{}",
        r.stdout
    );
    assert_eq!(read(p, f), fenced);

    // The model refuses a layout field an item type does not have.
    assert!(m.contains("left: [key]"), "{m}");
    std::fs::write(&model, m.replace("left: [key]", "left: [id, nope]")).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("layouts 'sw-spec': sw_req: left: 'nope' is not a field of 'sw_req' (nor one of key, id, type, file, line)"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="b2c94e1d-6a7f-4d38-9e05-3f8a1c6d7b24" type="integrationtest">
/// Prose added between two items and removed again with an empty `--with` leaves the file
/// as it was: one blank line between the items, not the blank lines of both sides.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// </tyr-item>
#[test]
fn removed_prose_leaves_one_blank_line() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let before = read(p, f);
    let add = [
        "doc",
        f,
        "--add",
        "A paragraph between.",
        "--after",
        "SW-BRK-1",
    ];
    assert_eq!(tyr(p, &add).code, 0);
    assert!(read(p, f).contains("```\n\nA paragraph between.\n\n```xml tyr"));
    let remove = ["doc", f, "--replace", "A paragraph between.", "--with", ""];
    assert_eq!(tyr(p, &remove).code, 0);
    assert_eq!(read(p, f), before);
}

/// <tyr-item id="5b598317-abea-4481-a26a-7e817689cb46" type="integrationtest">
/// Prose that stands twice is refused without `--line`, naming it in the hint; with
/// `--line` the first place on or after that line is replaced, and the other kept.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// </tyr-item>
#[test]
fn repeated_prose_chosen_by_line() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    std::fs::write(
        p.join(f),
        "# Notes\n\n## Rationale\n\nOne.\n\n## Rationale\n\nTwo.\n",
    )
    .unwrap();
    let edit = |line: Option<&str>| {
        let mut a = vec!["doc", f, "--replace", "## Rationale", "--with", "## Why"];
        if let Some(l) = line {
            a.extend(["--line", l]);
        }
        tyr(p, &a)
    };
    let r = edit(None);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("occurs 2 times") && r.stderr.contains("(`--line`)"),
        "{}",
        r.stderr
    );
    assert_eq!(edit(Some("4")).code, 0);
    assert_eq!(
        read(p, f),
        "# Notes\n\n## Rationale\n\nOne.\n\n## Why\n\nTwo.\n"
    );
}

/// <tyr-item id="9b9919fb-909a-4479-b94b-18ee3cf4e62a" type="integrationtest">
/// Documents with fields: the model declares them under `documents:`, `tyr set PATH`
/// (also from a subdirectory, and on a file that is no document yet) writes them into a
/// `<tyr-doc>` (added below a heading, after front matter, and in a source file), checks
/// uniqueness among documents and tells what the write changed, `tyr check` reports
/// unknown, invalid and missing ones and bad ids, `tyr list --type tyr-doc` lists,
/// selects, filters, counts (`1 item`) and queries documents, a query of items sees
/// `doc`, and `tyr show` and `tyr doc` name the fields (also of a document without items).
/// <tyr-link type="verifies" target="20770f89-fb25-44a2-94f9-9e8cddede19d"></tyr-link>
/// <tyr-link type="verifies" target="07c34bad-d990-4338-913a-ce915300d82f"></tyr-link>
/// <tyr-link type="verifies" target="caa36905-40d6-4f87-8f99-8dde42ceb3e5"></tyr-link>
/// <tyr-link type="verifies" target="bbbdefa5-8f88-4a56-b7b0-9cd1e274008d"></tyr-link>
/// <tyr-link type="verifies" target="c8834e29-f366-454a-916d-da304297b361"></tyr-link>
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// </tyr-item>
#[test]
fn documents_with_fields() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    // From a model without `documents:` (the example's taken out, with its tag).
    let example_model = read(p, "tyr-model.yaml");
    let start = example_model.find("# Fields of the documents").unwrap();
    let end = example_model
        .find("# How the Document perspective")
        .unwrap();
    let model = format!("{}{}", &example_model[..start], &example_model[end..]);
    std::fs::write(path(p, "tyr-model.yaml"), &model).unwrap();
    let tag = "```xml tyr\n<tyr-doc owner=\"Brake team\" status=\"approved\"/>\n```\n\n";
    let text = read(p, sys);
    assert!(text.contains(tag), "{text}");
    std::fs::write(path(p, sys), text.replace(tag, "")).unwrap();

    // Without `documents:`, a document has no fields to set.
    let r = tyr(p, &["set", sys, "owner=ana"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("the model gives them none"),
        "{}",
        r.stderr
    );

    // The model declares them; names of tyr's own and built-in fields are refused.
    for (bad, msg) in [
        (
            "links:\n  - {name: tyr-x, from: sys_req, to: sw_req}\n",
            "names starting with 'tyr-' are tyr's own",
        ),
        (
            "documents:\n  fields:\n    - {name: dir, type: string}\n",
            "documents have it built in",
        ),
        (
            "documents:\n  fields:\n    - {name: doc, type: string}\n",
            "the name is reserved",
        ),
    ] {
        let text = match bad.strip_prefix("links:\n") {
            Some(rule) => model.replacen("links:\n", &format!("links:\n{rule}"), 1),
            None => format!("{model}\n{bad}"),
        };
        std::fs::write(path(p, "tyr-model.yaml"), text).unwrap();
        let r = tyr(p, &["check"]);
        assert!(r.stderr.contains(msg), "{bad}: {}", r.stderr);
    }
    std::fs::write(
        path(p, "tyr-model.yaml"),
        format!(
            "{model}\ndocuments:\n  fields:\n    - {{name: owner, type: string, required: true}}\n    - {{name: state, type: {{type: enum, values: [draft, released]}}}}\n  paths: [\"requirements/system/**\"]\n"
        ),
    )
    .unwrap();
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout.contains("documents (tyr-doc; built in: name, key, dir):\n  required fields under requirements/system/**\n    owner: string (required)\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    assert_eq!(j["documents"]["fields"][0]["name"], "owner", "{j}");

    // A required field missing; `set` writes the tag below the first heading.
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(&format!(
            "{sys}:1:1: error[missing-field]: required field 'owner' (string) is missing"
        )),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["set", sys, "owner=ana", "state=draft"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, sys).starts_with(
            "# System requirements: braking\n\n```xml tyr\n<tyr-doc owner=\"ana\" state=\"draft\"/>\n```\n\n"
        ),
        "{}",
        read(p, sys)
    );
    let r = tyr(p, &["set", sys, "state=released"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sys).contains("<tyr-doc owner=\"ana\" state=\"released\"/>"));
    for (args, msg) in [
        (vec!["set", sys, "state=gone"], "field 'state'"),
        (
            vec!["set", sys, "owner="],
            "is required and cannot be removed",
        ),
        (
            vec!["set", sys, "dir=x"],
            "'dir' of a document is not set: it comes from its file, which tyr does not rename",
        ),
        (
            vec!["set", sys, "id=x"],
            "its `<tyr-doc>` tag gives it, else its path is its id",
        ),
        (vec!["set", sys, "type=x"], "it is always `tyr-doc`"),
        (
            vec!["set", sys, "--title", "T"],
            "a document's title and text",
        ),
    ] {
        let r = tyr(p, &args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    // In a source file, in a line comment at the top.
    let r = tyr(p, &["set", "src/lib.rs", "state=draft"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, "src/lib.rs").starts_with("// <tyr-doc state=\"draft\"/>\n"),
        "{}",
        read(p, "src/lib.rs")
    );
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("missing-field"), "{}", r.stdout);

    // Lists and queries of documents, and of items by their document.
    let j = tyr(p, &["list", "--type", "tyr-doc", "--format", "json"]).json();
    let keys: Vec<&str> = (j["items"].as_array().unwrap().iter())
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert!(keys.contains(&sys) && keys.contains(&"src/lib.rs"), "{j}");
    assert!(
        j["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["type"] == "tyr-doc")
    );
    let r = tyr(
        p,
        &[
            "list",
            "--type",
            "tyr-doc",
            "-q",
            "state == \"draft\"",
            "--select",
            "key,name,dir,state",
        ],
    );
    assert_eq!(r.stdout, "src/lib.rs\tlib.rs\tsrc\tdraft\n");
    let r = tyr(
        p,
        &[
            "list",
            "--type",
            "tyr-doc",
            "--field",
            "owner=ana",
            "--count",
        ],
    );
    // One item: said in the singular.
    assert_eq!(r.stdout, "1 item\n");
    let r = tyr(
        p,
        &["list", "-q", "doc.owner == \"ana\"", "--select", "key"],
    );
    assert_eq!(r.stdout, "SYS-BRK-1\nSYS-BRK-2\n");
    let r = tyr(
        p,
        &[
            "list", "--type", "tyr-doc", "--field", "dir=src", "--select", "key",
        ],
    );
    assert_eq!(r.stdout, "src/lib.rs\n");
    for args in [
        vec!["list", "--type", "tyr-doc", "--type", "sys_req"],
        vec!["list", "--type", "tyr-doc", "--linked-to", "SYS-BRK-1"],
        vec!["list", "--type", "tyr-doc", "--field", "nope=1"],
    ] {
        assert_eq!(tyr(p, &args).code, 2, "{args:?}");
    }

    // A path from the current directory; a file that is no document yet becomes one.
    let r = tyr(
        &p.join("requirements/system"),
        &["set", "brake.md", "state=draft"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sys).contains("<tyr-doc owner=\"ana\" state=\"draft\"/>"));
    std::fs::write(
        path(p, "requirements/system/notes.md"),
        "---\ntitle: Notes\n---\nNotes\n=====\n\nText.\n",
    )
    .unwrap();
    let r = tyr(p, &["set", "requirements/system/notes.md", "owner=bo"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        read(p, "requirements/system/notes.md"),
        "---\ntitle: Notes\n---\nNotes\n=====\n\n```xml tyr\n<tyr-doc owner=\"bo\"/>\n```\n\nText.\n"
    );
    // A document without items is shown by `doc` with its fields.
    let r = tyr(p, &["doc", "requirements/system/notes.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("owner=bo\nno items\n"), "{}", r.stdout);
    std::fs::remove_file(path(p, "requirements/system/notes.md")).unwrap();
    let r = tyr(p, &["set", sys, "state=released"]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    // `show` and `doc` name the fields.
    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout
            .contains("document: System requirements: braking  owner=ana  state=released\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(j["doc"]["key"], sys, "{j}");
    assert_eq!(j["doc"]["fields"]["owner"], "ana", "{j}");
    let r = tyr(p, &["doc"]);
    assert!(
        r.stdout.contains("2 items  owner=ana  state=released\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["doc", sys, "--outline"]);
    assert!(
        r.stdout
            .starts_with(&format!("{sys}\nowner=ana  state=released\n\n")),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["doc", sys]);
    assert!(
        r.stdout.starts_with("owner=ana  state=released\n\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["doc", sys, "--format", "json"]).json();
    assert_eq!(j["fields"]["state"], "released", "{j}");

    // A unique field is unique among documents; a written tag that moves lines is told.
    let m = read(p, "tyr-model.yaml").replace(
        "{name: owner, type: string, required: true}",
        "{name: owner, type: string, required: true}\n    - {name: code, type: string, unique: true}",
    );
    std::fs::write(path(p, "tyr-model.yaml"), m).unwrap();
    assert_eq!(tyr(p, &["set", sys, "code=A"]).code, 0);
    let r = tyr(p, &["set", "src/lib.rs", "code=A"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains(&format!("'A' is used by the document {sys}")),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["set", "tests/test_latency.cpp", "code=B"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("warning[stale-ref]: "), "{}", r.stdout);

    // Checks of the tag: unknown and invalid fields, ids, and links to documents.
    let text = read(p, sys).replace(
        "<tyr-doc owner=\"ana\" state=\"released\" code=\"A\"/>",
        "<tyr-doc id=\"nope\" owner=\"ana\" state=\"gone\" layout=\"x\"/>",
    );
    std::fs::write(path(p, sys), &text).unwrap();
    let r = tyr(p, &["check"]);
    for want in [
        "error[invalid-id]: id 'nope' is not a UUID",
        "error[invalid-field-value]: field 'state'",
        "error[unknown-field]: unknown field 'layout' for tyr-doc (known: owner, code, state); the layout is named by tyr-layout=\"…\"",
    ] {
        assert!(r.stdout.contains(want), "{want}: {}", r.stdout);
    }
    let id = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    std::fs::write(
        path(p, sys),
        text.replace("id=\"nope\"", &format!("id=\"{id}\""))
            .replace(" state=\"gone\" layout=\"x\"", ""),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains(&format!("error[duplicate-id]: id {}", &id[..8])),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="49e61140-692a-4a0b-ba0b-c5911d608984" type="integrationtest">
/// `doc --all` lists every other Markdown file with the documents, as "no items yet"
/// where an item type may be and "no items" where none may, in JSON with `items: 0` and
/// the item types that may be in it (none for a README outside every type's paths); `--outline` reads such a file's prose with its
/// line and hash; any Markdown file of the project opens, the hint to make items only
/// where a type may be.
/// <tyr-link type="verifies" target="77f1ed84-59fe-4617-95ba-c5dcceadd85c"></tyr-link>
/// </tyr-item>
#[test]
fn doc_lists_files_without_items() {
    let d = example();
    let p = d.path();
    write_file(p, "specs/legacy.md", "# Legacy\n\nThe brake shall hold.\n");
    let r = tyr(p, &["doc", "--all"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let row = r
        .stdout
        .lines()
        .find(|l| l.starts_with("specs/legacy.md"))
        .unwrap_or_default();
    assert!(row.ends_with("no items yet"), "{}", r.stdout);
    // Counted apart from the documents.
    assert!(r.stdout.contains("without items\n"), "{}", r.stdout);
    assert!(
        r.stdout.lines().any(|l| l.starts_with("README.md")),
        "{}",
        r.stdout
    );
    let plain = tyr(p, &["doc"]).stdout;
    assert!(!plain.contains("specs/legacy.md"), "{plain}");
    let j = tyr(p, &["doc", "--all", "--format", "json"]).json();
    let legacy = (j["documents"].as_array().unwrap().iter())
        .find(|d| d["file"] == "specs/legacy.md")
        .cloned();
    assert_eq!(
        legacy.as_ref().map(|l| &l["items"]),
        Some(&serde_json::json!(0))
    );
    assert!(
        legacy
            .as_ref()
            .is_some_and(|l| l["item_types"].as_array().is_some_and(|t| !t.is_empty())),
        "{legacy:?}"
    );
    let j = tyr(
        p,
        &["doc", "specs/legacy.md", "--outline", "--format", "json"],
    )
    .json();
    assert_eq!(j["parts"][0]["line"], 1, "{j}");
    assert!(j["parts"][0]["hash"].is_string(), "{j}");
    // A Markdown file outside every item type's paths opens too, without the hint to
    // make items of it (no type may be there); a file outside the project does not.
    let md = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/markdown");
    let r = tyr(&md, &["doc", "README.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("# Example: Markdown in tyr"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("--prose"), "{}", r.stdout);
    // Listed too, as a file no item may be in.
    let r = tyr(&md, &["doc", "--all"]);
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("README.md") && l.ends_with("no items")),
        "{}",
        r.stdout
    );
    let j = tyr(&md, &["doc", "--all", "--format", "json"]).json();
    assert_eq!(j["documents"][0]["file"], "README.md", "{j}");
    assert_eq!(
        j["documents"][0]["item_types"],
        serde_json::json!([]),
        "{j}"
    );
    assert!(j["documents"][1].get("item_types").is_none(), "{j}");
    assert!(
        tyr(p, &["doc", "specs/legacy.md"])
            .stdout
            .contains("--prose")
    );
    let r = tyr(&md, &["doc", "../brake/README.md"]);
    assert!(r.stderr.contains("outside the project"), "{}", r.stderr);
}

/// <tyr-item id="3e9a4c71-5b28-4d0f-a6e3-8f1b2c7d4a96" type="integrationtest">
/// `tyr doc FILE` of a Markdown file without items shows its prose rendered with
/// `--rendered` (headings without `#`, a table as a grid, a plain key as written, front
/// matter as written, an image as `[image: ALT]`), as
/// written with `--plain` and when piped, without line numbers; a text file without items
/// is refused saying only a Markdown file's text is shown, and a `.markdown` file the
/// model does not read as Markdown names how to add the extension.
/// <tyr-link type="verifies" target="c90344fb-5997-41fd-ba31-ede180a5dc95"></tyr-link>
/// </tyr-item>
#[test]
fn doc_renders_a_markdown_file_without_items() {
    let d = example();
    let p = d.path();
    let text = "# Notes\n\nThe brake: SW-BRK-1.\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";
    write_file(p, "notes.md", text);
    let r = tyr(p, &["doc", "notes.md", "--rendered"]);
    // Rendering is the terminal UI's: a build without it refuses.
    let renders = cfg!(feature = "tui");
    if !renders {
        assert!(r.stderr.contains("without the terminal UI"), "{}", r.stderr);
    } else {
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(r.stdout.starts_with("notes.md\n\nNotes\n"), "{}", r.stdout);
        assert!(
            !r.stdout.contains('#') && !r.stdout.contains("|---"),
            "{}",
            r.stdout
        );
        assert!(r.stdout.contains("1 │ 2"), "{}", r.stdout);
        assert!(r.stdout.contains("SW-BRK-1"), "{}", r.stdout);
    }
    let plain = tyr(p, &["doc", "notes.md", "--plain"]);
    // As written (the hint to make items of it may follow).
    assert!(
        plain.stdout.starts_with(&format!("notes.md\n\n{text}")),
        "{}{}",
        plain.stdout,
        plain.stderr
    );
    assert_eq!(tyr(p, &["doc", "notes.md"]).stdout, plain.stdout);
    // Front matter as written, an image named.
    write_file(
        p,
        "front.md",
        "---\ntitle: Plan\n---\n\n# Plan\n\n![the plan](img/plan.png)\n",
    );
    let r = tyr(p, &["doc", "front.md", "--rendered"]);
    assert!(
        !renders
            || r.stdout
                .starts_with("front.md\n\n---\ntitle: Plan\n---\n\nPlan\n\n[image: the plan]\n"),
        "{}",
        r.stdout
    );
    // In an item type's paths: made of; hidden there, never (no scan would find it).
    write_file(p, "requirements/system/draft.md", "# Draft\n");
    let r = tyr(p, &["doc", "requirements/system/draft.md"]);
    assert!(r.stdout.contains("no items yet: make one"), "{}", r.stdout);
    write_file(p, "requirements/system/.draft.md", "# Draft\n");
    let r = tyr(p, &["doc", "requirements/system/.draft.md"]);
    assert!(r.code == 0 && r.stdout.starts_with("requirements/system/.draft.md\n"));
    assert!(!r.stdout.contains("make one"), "{}", r.stdout);

    write_file(p, "notes.txt", "Text.\n");
    let r = tyr(p, &["doc", "notes.txt"]);
    assert!(
        r.code != 0
            && r.stderr
                .contains("no items in 'notes.txt', and only a Markdown file's text is shown\n"),
        "{}",
        r.stderr
    );
    write_file(p, "page.markdown", "# Page\n");
    let r = tyr(p, &["doc", "page.markdown"]);
    assert!(
        r.code != 0
            && r.stderr
                .contains(".markdown is not an extension of the model's Markdown file type"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="34acd5f3-1650-479d-a4bb-7df469c08e9a" type="integrationtest">
/// A flag that would do nothing is refused with what to do, and nothing is written: `--all`,
/// `--plain`, `--rendered` and `--containing`, which choose what `tyr doc` shows, beside each
/// way to change prose, and `tyr model --expected` without a change. With `--check` alone
/// `--expected` says whether the file is the one read.
/// <tyr-link type="verifies" target="e6e3b038-b497-45a8-baea-6dde80a7ddd8"></tyr-link>
/// </tyr-item>
#[test]
fn flags_that_would_do_nothing_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = "items:\n  - {name: req, files: [markdown]}\n";
    write_file(p, "tyr-model.yaml", model);
    let whole = "# Pump\n\nLow.\n\n## Modes\n\nOn.\n";
    write_file(p, "a.md", whole);
    write_file(p, "edits.json", r#"[{"add": "End."}]"#);
    for change in [
        &["--replace", "Low.", "--with", "High."][..],
        &["--add", "End."],
        &["--move", "Modes", "--to", "b.md"],
        &["--from", "edits.json"],
    ] {
        for flag in ["--all", "--plain", "--rendered"] {
            let r = tyr(p, &[&["doc", "a.md"], change, &[flag]].concat());
            assert_eq!(r.code, 2, "{change:?} {flag}: {}", r.stdout);
            assert!(
                r.stderr
                    .contains("this command changes files: leave them out"),
                "{}",
                r.stderr
            );
            assert_eq!(read(p, "a.md"), whole, "{change:?} {flag}");
        }
    }
    let r = tyr(p, &["doc", "--containing", "R-1", "--from", "edits.json"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("--containing choose what"),
        "{}",
        r.stderr
    );

    let hash = tyr(p, &["model", "--raw", "--format", "json"]).json()["hash"].clone();
    let hash = hash.as_str().unwrap();
    let r = tyr(p, &["model", "--expected", hash]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("changes nothing: leave it out"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["model", "--check", "--expected", hash]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["model", "--check", "--expected", "0000"]);
    assert!(
        r.code != 0 && r.stderr.contains("changed since it was read"),
        "{}",
        r.stderr
    );
    let change = [
        "model",
        "--replace",
        "req",
        "--with",
        "need",
        "--expected",
        hash,
    ];
    assert_eq!(tyr(p, &change).code, 0);
    assert_eq!(read(p, "tyr-model.yaml"), model.replace("req", "need"));
}

/// <tyr-item id="f9338ed6-e9d3-4788-a6fa-0ffb68182d76" type="integrationtest">
/// `--readonly` and `--no-mouse` belong to `--tui`: beside a change (`doc --add`,
/// `model --replace`, `check --fix`, `review ITEM`) they are refused, and no file is written.
/// <tyr-link type="verifies" target="b7492f43-1ad8-46f5-b5c5-60bacd2ca573"></tyr-link>
/// </tyr-item>
#[test]
fn readonly_is_refused_beside_a_change() {
    let d = example();
    let p = d.path();
    let files = ["tyr-model.yaml", "requirements/overview.md"];
    let before = files.map(|f| read(p, f));
    for args in [
        &["doc", "requirements/overview.md", "--add", "More."][..],
        &[
            "model",
            "--replace",
            "id: tyr/brake",
            "--with",
            "id: tyr/brakes",
        ],
        &["check", "--fix"],
        &["review", "SW-BRK-1"],
    ] {
        for flag in ["--readonly", "--no-mouse"] {
            let r = tyr(p, &[args, &[flag]].concat());
            assert_eq!(r.code, 2, "{args:?} {flag}: {}", r.stdout);
            assert!(r.stderr.contains("--tui"), "{args:?} {flag}: {}", r.stderr);
        }
    }
    assert_eq!(files.map(|f| read(p, f)), before);
}

/// <tyr-item id="cdb42093-dca0-459b-9298-15e6f416c9f9" type="integrationtest">
/// `tyr doc FILE --from-line N` gives the file from line N on, in one piece, with a last line
/// saying which lines; past the end, or without a file, it is refused. A file of an external
/// project is refused with the command that reads it there, which does.
/// <tyr-link type="verifies" target="f770d495-a836-47d4-8f52-a23fde07fea8"></tyr-link>
/// </tyr-item>
#[test]
fn a_document_from_a_line() {
    let d = example();
    let p = d.path();
    let long: String = (1..=9000).map(|n| format!("Line {n} of it.\n\n")).collect();
    std::fs::write(p.join("long.md"), format!("# Long\n\n{long}")).unwrap();
    let r = tyr(p, &["doc", "long.md", "--outline", "--from-line", "4003"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!r.stdout.contains("Line 2000 of it."));
    assert!((2001..=9000).all(|n| r.stdout.contains(&format!("Line {n} of it."))));
    let last = r.stdout.lines().last().unwrap();
    assert_eq!(last, "Lines 4003 to 18002 of 18002: the end of the file.");
    let r = tyr(p, &["doc", "long.md", "--from-line", "18003"]);
    assert!(r.stderr.contains("has 18002 lines"), "{}", r.stderr);
    assert_ne!(tyr(p, &["doc", "--from-line", "3"]).code, 0);
    let r = tyr(p, &["doc", "requirements/customer.md", "--outline"]);
    let how = "tyr --project tyr/brake-customer-reqs doc requirements/customer.md";
    assert!(r.stderr.contains(&format!("`{how}`")), "{}", r.stderr);
    let r = tyr(p, &how.split(' ').skip(1).collect::<Vec<_>>());
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// <tyr-item id="f994d451-c31f-415f-85e9-7ea67f3001c9" type="integrationtest">
/// `tyr doc FILE` and `tyr show FILE --use-layout` head an item of another project by its own
/// project's key, never by a field that is unique only here nor by its short id, and, rendered,
/// name its fields and values as that project does, also where a layout of the document
/// places them; the project's own items of the same type name keep their names, values and key.
/// <tyr-link type="verifies" target="bddbb086-978a-4e8f-9e4b-274d2abc0ee1"></tyr-link>
/// </tyr-item>
#[test]
fn listed_items_read_as_in_their_own_project() {
    let d = tempfile::tempdir().unwrap();
    contradicting::contradicting(d.path());
    // Each item as its first line's margin and right edge, then its lines of values.
    let shown = |dir: &str, args: &[&str]| -> Vec<String> {
        let r = tyr(&d.path().join(dir), args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        (r.stdout.lines())
            .filter(|l| l.contains('╎'))
            .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|l| l != "╎" && l != "╎ It shall." && !l.starts_with("╎ from "))
            .collect()
    };
    let plain = [
        "PRD-4 ╎ ## Interval in_review",
        "RIG-7 ╎ ## Rig new",
        "bay nine ╎ ## Bay in_review",
        "NOTE-1 ╎ ## Note new",
    ];
    let rendered = [
        "PRD-4 ╎ Interval Under review",
        "RIG-7 ╎ Rig Being built",
        "bay nine ╎ Bay Waiting for customer",
        "NOTE-1 ╎ Note Just in",
    ];
    // `own.md` holds items and lists the other project's: its lines with a dashed bar.
    for (dir, others) in [("vehicle", 0..2), ("platform", 2..4)] {
        for (args, rows) in [
            (&["doc", "list.md"][..], 0..4),
            (&["doc", "own.md"], others.clone()),
            (&["show", "own.md", "--use-layout"], others.clone()),
        ] {
            let with = |mode| [args, &[mode]].concat();
            let at = format!("{dir} {args:?}");
            assert_eq!(shown(dir, &with("--plain")), plain[rows.clone()], "{at}");
            if cfg!(feature = "tui") {
                assert_eq!(shown(dir, &with("--rendered")), rendered[rows], "{at}");
            }
        }
    }
    assert_eq!(
        shown("vehicle", &["doc", "found.md", "--plain"]),
        ["in_review ╎ ## Interval PRD-4", "new ╎ ## Rig RIG-7"]
    );
    if cfg!(feature = "tui") {
        let full = shown("vehicle", &["doc", "full.md", "--rendered"]);
        for want in [
            "╎ Safety grade ASIL B",
            "PRD-4 ╎ Interval Under review",
            "╎ Paint grade Bee",
            "bay nine ╎ Bay Waiting for customer",
        ] {
            assert!(full.iter().any(|l| l == want), "{want}\n{full:#?}");
        }
        assert!(full.iter().any(|l| l.contains("Switched on")), "{full:#?}");
    }
    let j = tyr(
        &d.path().join("vehicle"),
        &["show", "own.md", "--use-layout", "--format", "json"],
    )
    .json();
    let left: Vec<_> = (j["items"].as_array().unwrap().iter())
        .map(|i| i["left"][0].as_str().unwrap())
        .collect();
    assert_eq!(left, ["bay nine", "NOTE-1", "PRD-4", "RIG-7"]);
}

/// <tyr-item id="030262ea-4f88-4234-9045-d53a18b89e3d" type="integrationtest">
/// `tyr doc --add` with a heading and `tyr create --heading` are written and say what stands
/// under the new heading now; `--format json` has it as `now_under`.
/// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_heading_says_what_it_takes() {
    let item = |n: usize| {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\nText {n}.\n</tyr-item>\n\n",
            used_id('a', n)
        )
    };
    let text = format!("# D\n\n{}{}{}", item(1), item(2), item(3));
    for (args, says) in [
        (
            &["doc", "a.md", "--add", "## New", "--after", "R-1"][..],
            "  the text is under D, after R-1, a.md:7\n  R-2 and R-3 stand under New now\n",
        ),
        (
            &[
                "create",
                "req",
                "--after",
                "R-2",
                "--title",
                "X",
                "--heading",
                "## New",
            ],
            "\n  R-3 stands under New now\n",
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        write_file(
            p,
            "tyr-model.yaml",
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        );
        write_file(p, "a.md", &text);
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(r.stdout.contains(says), "{}", r.stdout);
        write_file(p, "a.md", &text);
        let r = tyr(p, &[args, &["--format", "json"]].concat());
        assert_eq!(r.json()["now_under"][0]["heading"], "New", "{}", r.stdout);
    }
}
