//! Many items in one change (ADR 0052): `set`, `link`, `unlink` and `move` of the items
//! named or of all that a query finds.

use std::path::Path;

use super::*;

/// Every file of the example under `dir`, with its bytes.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            match p.is_dir() {
                true => todo.push(p),
                false => out.push((p.display().to_string(), std::fs::read(&p).unwrap())),
            }
        }
    }
    out.sort();
    out
}

fn suspect(p: &Path) -> i64 {
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let links = j["links"].as_array().unwrap_or_else(|| panic!("{j}"));
    links.iter().filter(|l| l["state"] == "suspect").count() as i64
}

/// A project of its own: `n` system items in `a.md`, and one item per system item in
/// `b.md` that refines it, reviewed.
fn lamps(n: usize) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "name: lamps\nversion: 1\n",
            "field_types:\n  - {name: status, type: enum, values: [draft, in_review, approved]}\n",
            "items:\n",
            "  - name: sys\n    fields:\n",
            "      - {name: key, type: string, unique: true, show: true}\n",
            "      - {name: status, type: status}\n",
            "  - name: sw\n    fields:\n",
            "      - {name: key, type: string, unique: true, show: true}\n",
            "      - {name: status, type: status}\n",
            "      - {name: why, type: text}\n",
            "links:\n  - {name: refines, from: sw, to: sys, review: true}\n",
        ),
    )
    .unwrap();
    let (mut a, mut b) = (String::from("# A\r\n"), String::from("# B\n"));
    for i in 1..=n {
        let id = format!("{i:08x}-0000-4000-8000-0000000000aa");
        a.push_str(&format!(
            "\r\n```xml tyr\r\n<tyr-item id=\"{id}\" type=\"sys\" key=\"SYS-{i}\" status=\"in_review\">\r\n```\r\n\r\n### Lamp {i}\r\n\r\nThe lamp shall light.\r\n\r\n```xml tyr\r\n</tyr-item>\r\n```\r\n"
        ));
        b.push_str(&format!(
            "\n```xml tyr\n<tyr-item id=\"{i:08x}-0000-4000-8000-0000000000bb\" type=\"sw\" key=\"SW-{i}\" status=\"draft\">\n```\n\n### Light {i}\n\nThe software shall light the lamp.\n\n```xml tyr\n<tyr-link type=\"refines\" target=\"{id}\"/>\n</tyr-item>\n```\n"
        ));
    }
    std::fs::write(p.join("a.md"), a).unwrap();
    std::fs::write(p.join("b.md"), b).unwrap();
    let r = tyr(p, &["review", "."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    d
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a01" type="integrationtest">
/// `tyr set` of several items, or of all a query finds, changes them in one call, in the
/// files' own line endings, and answers with the changes grouped by value; obsolete items
/// are left out of a query and counted, unless it uses `obsolete`.
/// <tyr-link type="verifies" target="d8527060-e25a-4d8c-b460-9d4bbff04cd7"></tyr-link>
/// </tyr-item>
#[test]
fn set_many_items() {
    let d = lamps(25);
    let p = d.path();
    assert_eq!(tyr(p, &["obsolete", "SYS-3"]).code, 0);
    let before = read(p, "a.md");
    let q = "type == \"sys\" && status == \"in_review\"";
    let r = tyr(p, &["set", "-q", q, "status=approved"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with(concat!(
            "changed 24 items in 1 file\n",
            "  status: in_review → approved  24: SYS-1, SYS-2, SYS-4 and 21 more\n",
            "  1 obsolete item left out\n",
            "  24 reviewed links turn suspect (`tyr review --list`)\n",
        )),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("[suspect-link]: 24 now, such as: "),
        "{}",
        r.stdout
    );
    // The value alone, the obsolete item as it was.
    let want = before.replace("status=\"in_review\"", "status=\"approved\"");
    let at = want.find("key=\"SYS-3\"").unwrap();
    let want = format!(
        "{}{}",
        &want[..at],
        want[at..].replacen("\"approved\"", "\"in_review\"", 1)
    );
    assert_eq!(read(p, "a.md"), want);
    // A query that asks for obsolete items gets them.
    let q = "obsolete && type == \"sys\"";
    let j = tyr(p, &["set", "-q", q, "status=draft", "--format", "json"]).json();
    assert_eq!((&j["items"], j.get("obsolete")), (&1.into(), None), "{j}");

    // Several named, over two files, one of them twice and one that has the value.
    let j = tyr(
        p,
        &[
            "set",
            "SW-1",
            "SYS-2",
            "SW-1",
            "SW-4",
            "status=draft",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["items"], 1, "{j}");
    assert_eq!(j["unchanged"], 2, "{j}");
    assert_eq!(
        j["changed"][0]["items"],
        serde_json::json!(["SYS-2"]),
        "{j}"
    );
    // Nothing left to do is no error, and one item answers as it always did.
    let r = tyr(p, &["set", "SW-1", "SW-2", "status=draft"]);
    assert_eq!(
        (r.code, r.stdout.as_str()),
        (0, "nothing to change\n  2 have it already\n")
    );
    let r = tyr(p, &["set", "SW-1", "status=approved"]);
    assert!(r.stdout.starts_with("changed: SW-1 "), "{}", r.stdout);

    // `#` counts up in the order given, and a rekeyed item's findings are no new ones.
    let r = tyr(p, &["set", "SW-2", "SW-1", "key=L-#"]);
    assert_eq!(
        r.stdout,
        concat!(
            "changed 2 items in 1 file\n",
            "  key: SW-2 → L-1  1: SW-2\n",
            "  key: SW-1 → L-2  1: SW-1\n",
        ),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a02" type="integrationtest">
/// When one item of many cannot take the change, nothing is written and each item in the
/// way is named with why, the same reason once; so are a query that finds nothing, an item
/// of another project, a unique value for several items, and what goes for one item only.
/// <tyr-link type="verifies" target="d8527060-e25a-4d8c-b460-9d4bbff04cd7"></tyr-link>
/// </tyr-item>
#[test]
fn set_many_all_or_nothing() {
    let d = lamps(12);
    let p = d.path();
    let was = files(p);
    let refused = |args: &[&str], code: i32, msg: &str| {
        let r = tyr(p, args);
        assert_eq!(r.code, code, "{args:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
        assert_eq!(files(p), was, "{args:?}");
    };
    // Ten named, the others counted.
    refused(
        &["set", "-q", "type == \"sys\"", "why=x"],
        2,
        "12 of 12 items cannot be: SYS-1, SYS-2, SYS-3, SYS-4, SYS-5, SYS-6, SYS-7, SYS-8, \
         SYS-9, SYS-10: ",
    );
    refused(
        &["set", "-q", "type == \"sys\"", "why=x"],
        2,
        "; and 2 more",
    );
    refused(
        &["set", "SYS-1", "SW-1", "SYS-2", "status=nope"],
        2,
        "nothing was changed: 3 of 3 items cannot be: SYS-1, SW-1, SYS-2: field 'status': 'nope'",
    );
    refused(
        &["set", "SW-1", "SW-99", "status=draft"],
        2,
        "1 of 2 items cannot be: SW-99: ",
    );
    refused(&["set", "SW-1", "SW-2", "key=X"], 2, "ending in `#`");
    refused(
        &["set", "SW-1", "SW-2", "--title", "T"],
        2,
        "one item at a time",
    );
    refused(
        &["set", "-q", "key == \"NONE\"", "status=draft"],
        2,
        "finds no item of this project",
    );
    refused(&["set", "-q", "", "status=draft"], 2, "the query is empty");
    refused(
        &["set", "-q", "true", "SW-1", "status=draft"],
        2,
        "not both",
    );
    refused(&["set", "-q", "true"], 2, "at least one name=value");
    refused(
        &[
            "set",
            "SW-1",
            "SW-2",
            "status=approved",
            "--expected",
            "aa,bb",
        ],
        2,
        "changed since",
    );

    // An external project's items are named, never found.
    let d = example();
    let p = d.path();
    let was = files(p);
    let other = tyr(
        p,
        &[
            "list",
            "--project",
            "tyr/brake-customer-reqs",
            "--select",
            "id",
            "--format",
            "json",
        ],
    )
    .json();
    let other = format!(
        "tyr/brake-customer-reqs:{}",
        other["rows"][0][0].as_str().unwrap()
    );
    let r = tyr(p, &["set", "SYS-BRK-2", &other, "status=draft"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains(&format!("{other}: ")), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "set",
            "-q",
            "true",
            "status=draft",
            "--project",
            "tyr/brake-customer-reqs",
        ],
    );
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert_eq!(files(p), was);
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a03" type="integrationtest">
/// `tyr set --check` writes nothing and answers what the same call without it then does:
/// the items, files, values and the number of reviewed links that turn suspect, which is
/// the number `tyr review --list` then has more; for one item too, with the number `#`
/// takes, and for its title or text with the changed lines and what the check then says.
/// <tyr-link type="verifies" target="146c16b3-6d2c-460f-bfcd-e78b6d3a04b7"></tyr-link>
/// </tyr-item>
#[test]
fn check_says_what_set_does() {
    let d = lamps(9);
    let p = d.path();
    // Suspect before: not counted again.
    assert_eq!(tyr(p, &["set", "SYS-1", "status=draft"]).code, 0);
    for args in [
        &["set", "-q", "type == \"sys\"", "status=approved"][..],
        &["set", "-q", "key != \"SYS-2\"", "key=N-#", "status=draft"],
        &["set", "N-9", "SYS-2", "N-10", "status="],
        &["set", "SYS-2", "key=N-#"],
        &["set", "N-9", "N-18", "N-1", "status=draft"],
    ] {
        let (was, reviews) = (files(p), suspect(p));
        let json = [args, &["--format", "json"]].concat();
        let looked = tyr(p, &[&json[..], &["--check"]].concat());
        assert_eq!(looked.code, 0, "{args:?}: {}", looked.stderr);
        assert_eq!(files(p), was, "{args:?}: --check wrote");
        let mut looked = looked.json();
        assert_eq!(looked["checked"], true, "{looked}");
        looked.as_object_mut().unwrap().remove("checked");
        let mut did = tyr(p, &json).json();
        // Known after the write only; and one item is named as it is then.
        did.as_object_mut().unwrap().remove("findings");
        did.as_object_mut().unwrap().remove("item");
        looked.as_object_mut().unwrap().remove("item");
        assert_eq!(looked, did, "{args:?}");
        let more = suspect(p) - reviews;
        assert_eq!(
            did["suspect"].as_i64().unwrap_or(0),
            more,
            "{args:?}: {did}"
        );
    }
    let r = tyr(p, &["set", "N-9", "status=approved", "--check"]);
    assert!(
        r.stdout.starts_with("would change: N-9 ") && r.stdout.ends_with("  nothing written\n"),
        "{}",
        r.stdout
    );
    // A title or text, also with a key: what the check would say too.
    let d = lamps(3);
    let p = d.path();
    for args in [
        &["set", "SYS-1", "--title", "A lamp"][..],
        &[
            "set",
            "SYS-2",
            "--replace",
            "shall light",
            "--with",
            "shall TBD",
        ],
        &[
            "set",
            "SYS-3",
            "key=SYS-9",
            "--text",
            "New.",
            "--title",
            "Third",
        ],
        &["set", "SW-1", "--title", "Light 1"],
    ] {
        let (was, reviews) = (files(p), suspect(p));
        let json = [args, &["--format", "json"]].concat();
        let looked = tyr(p, &[&json[..], &["--check"]].concat());
        assert_eq!(looked.code, 0, "{args:?}: {}", looked.stderr);
        assert_eq!(files(p), was, "{args:?}: --check wrote");
        let (looked, did) = (looked.json(), tyr(p, &json).json());
        assert_eq!(looked["checked"], true, "{looked}");
        for k in ["changed", "lines", "suspect", "names", "findings"] {
            assert_eq!(looked[k], did[k], "{args:?}: {k}");
        }
        let more = suspect(p) - reviews;
        assert_eq!(
            did["suspect"].as_i64().unwrap_or(0),
            more,
            "{args:?}: {did}"
        );
    }
    let r = tyr(
        p,
        &[
            "set",
            "SW-2",
            "--title",
            "T",
            "--replace",
            "x",
            "--with",
            "y",
            "--check",
        ],
    );
    assert!(
        r.code == 2 && r.stderr.contains("replacing that text"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="0514e025-18db-4494-a5d5-fb28827a987b" type="integrationtest">
/// What only the writing of a tag finds, an item in a blockquote, one without a body for a
/// visible field and a field given twice, `tyr set` refuses with `--check` in the same
/// words as without, for one item and for many, where each such item is named; `tyr link`
/// names each too.
/// <tyr-link type="verifies" target="146c16b3-6d2c-460f-bfcd-e78b6d3a04b7"></tyr-link>
/// <tyr-link type="verifies" target="d8527060-e25a-4d8c-b460-9d4bbff04cd7"></tyr-link>
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn check_refuses_what_set_refuses() {
    let d = lamps(3);
    let p = d.path();
    let model = read(p, "tyr-model.yaml").replace(
        "      - {name: why, type: text}\n",
        "      - {name: why, type: text}\n      - {name: note, type: string, show: true}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let id = |n: u32| format!("{n:08x}-0000-4000-8000-0000000000cc");
    std::fs::write(
        p.join("c.md"),
        format!(
            "# C\n\n<tyr-item id=\"{}\" type=\"sw\" key=\"BARE\"/>\n\n> <tyr-item id=\"{}\" type=\"sw\" key=\"QUOTED\">\n>\n> Text\n>\n> </tyr-item>\n\n<tyr-item id=\"{}\" type=\"sw\" key=\"TWICE\" note=\"a\">\n<tyr-field name=\"note\">b</tyr-field>\n\nText\n\n</tyr-item>\n",
            id(1),
            id(2),
            id(3)
        ),
    )
    .unwrap();
    let was = files(p);
    for (args, named) in [
        (&["set", "BARE", "note=x"][..], &["no body"][..]),
        (&["set", "BARE", "why=x"], &["no body"]),
        (&["set", "QUOTED", "status=draft"], &["blockquote"]),
        (&["set", "TWICE", "note="], &["unexpectedly"]),
        (
            &["set", "SW-1", "BARE", "QUOTED", "TWICE", "SW-2", "note="],
            &["1 of 5 items cannot be: ", "TWICE: "],
        ),
        (
            &["set", "-q", "type == \"sw\"", "note=x"],
            &["2 of 6 items cannot be: ", "BARE: ", "QUOTED: "],
        ),
    ] {
        let looked = tyr(p, &[args, &["--check"]].concat());
        let did = tyr(p, args);
        assert_eq!(
            (looked.code, did.code),
            (2, 2),
            "{args:?}: {}",
            looked.stdout
        );
        let words = |t: &str| t.trim_end().replace("; nothing was changed", "");
        assert_eq!(words(&looked.stderr), words(&did.stderr), "{args:?}");
        for n in named {
            assert!(did.stderr.contains(n), "{args:?}: {}", did.stderr);
        }
        assert_eq!(files(p), was, "{args:?}");
    }
    let r = tyr(p, &["link", "-q", "type == \"sw\"", "refines", "SYS-3"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    for n in ["2 of 6 items cannot be: ", "BARE: ", "QUOTED: "] {
        assert!(r.stderr.contains(n), "{}", r.stderr);
    }
    assert_eq!(files(p), was);
    // The others alone go.
    let r = tyr(p, &["set", "SW-1", "SW-2", "note=x"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a05" type="integrationtest">
/// When a key changes, `tyr set` writes the new one in the references, lists, tables and
/// link texts that show the old one, as `tyr check --fix` would, and says how many in which
/// files; `--check` says the same first and writes nothing. Plain words, queries and the
/// model stay, each named with its place, a query whose list loses the item apart, and the listed projects that show the old key,
/// with the command for each. A change of another field says none of this.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_changed_key_and_what_names_it() {
    let top = tempfile::tempdir().unwrap();
    let (p, other) = (&top.path().join("lib"), &top.path().join("app"));
    let id = |n: u32| format!("{n:08x}-0000-4000-8000-0000000000aa");
    std::fs::create_dir_all(p).unwrap();
    std::fs::create_dir_all(other).unwrap();
    let model = |own: &str, their: &str, more: &str| {
        format!(
            "id: demo/{own}\nname: {own}\nversion: 1\nlink_text: true\nexternals:\n  - {{id: demo/{their}, path: ../{their}}}\nitems:\n  - name: req\n    fields:\n      - {{name: key, type: string, unique: true, show: true}}\n      - {{name: owner, type: string}}\nlinks:\n  - {{name: uses, from: req, to: [req, \"demo/{their}:req\"]}}\n{more}"
        )
    };
    let write = |dir: &Path, name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
    write(
        p,
        "tyr-model.yaml",
        &model("lib", "app", "# LAMP-1 is the first\n"),
    );
    write(other, "tyr-model.yaml", &model("app", "lib", ""));
    let item = |n: u32, key: &str, body: &str| {
        format!(
            "```xml tyr\n<tyr-item id=\"{}\" type=\"req\" key=\"{key}\">\n```\n\n### {key} title\n\n{body}\n\n```xml tyr\n</tyr-item>\n```\n\n",
            id(n)
        )
    };
    write(
        p,
        "a.md",
        &format!("# A\n\n{}", item(1, "LAMP-1", "It lights.")),
    );
    let b = format!(
        "# B\n\nSee <tyr-ref target=\"{0}\"/> and LAMP-1 and LAMP-10.\n\n<tyr-list>\n<tyr-query q=\"key == 'LAMP-1'\"/>\n</tyr-list>\n\n<tyr-table columns=\"key,title\">\n<tyr-ref target=\"{0}\"/>\n</tyr-table>\n\n{1}",
        id(1),
        item(
            2,
            "LAMP-2",
            &format!(
                "As LAMP-1 does.\n\n<tyr-link type=\"uses\" target=\"{}\"/>",
                id(1)
            )
        )
    );
    write(p, "b.md", &b);
    let theirs = format!(
        "# C\n\nSee <tyr-ref target=\"{}\" project=\"demo/lib\"/>.\n",
        id(1)
    );
    write(other, "c.md", &theirs);
    for dir in [p, other] {
        let r = tyr(dir, &["check", "--fix"]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    }
    let line = |needle: &str| {
        let t = read(p, "b.md");
        t.lines().position(|l| l.contains(needle)).unwrap() + 1
    };
    let was = files(top.path());
    let looked = tyr(
        p,
        &["set", "LAMP-1", "key=L-#", "--check", "--format", "json"],
    )
    .json();
    assert_eq!(files(top.path()), was);
    let names = &looked["names"];
    // The reference, the query's rows, the table and the link's text.
    assert_eq!(names["shown"], 4, "{names}");
    assert_eq!(names["files"], serde_json::json!(["b.md"]), "{names}");
    let place = |line: usize, kind: &str, file: &str| serde_json::json!({"file": file, "line": line, "key": "LAMP-1", "kind": kind});
    assert_eq!(
        names["places"],
        serde_json::json!([
            place(line("<tyr-query"), "dropped", "b.md"),
            place(line("and LAMP-1 and"), "text", "b.md"),
            place(line("As LAMP-1"), "text", "b.md"),
            place(14, "model", "tyr-model.yaml"),
        ]),
        "{names}"
    );
    assert_eq!(
        names["projects"],
        serde_json::json!([{
            "project": "demo/app", "shown": 1, "command": "tyr --project demo/app check --fix",
        }]),
        "{names}"
    );
    let did = tyr(p, &["set", "LAMP-1", "key=L-#"]);
    for part in [
        "  4 references rewritten in 1 file: b.md\n",
        "  the old key stays in plain words: b.md:3, b.md:",
        "  lists that lost the item, whose queries name the old key (write the new one there): b.md:",
        "  the old key stays in the model: tyr-model.yaml:14\n",
        "  project demo/app shows the old key in 1 reference (`tyr --project demo/app check --fix` there)\n",
    ] {
        assert!(
            did.stdout.contains(part),
            "{part}: {}{}",
            did.stdout,
            did.stderr
        );
    }
    let r = tyr(p, &["check"]).stdout;
    assert!(!r.contains("[stale-"), "{r}");
    let t = read(p, "b.md");
    // Left: the plain words, the query, and a title that says it.
    for shown in ["[LAMP-1]", ">LAMP-1<"] {
        assert!(!t.contains(shown), "{t}");
    }
    assert_eq!(t.matches("[L-1](").count(), 2, "{t}");
    assert!(t.contains(">L-1</tyr-link>"), "{t}");
    assert!(read(other, "c.md").contains("[LAMP-1]("));
    let r = tyr(p, &["--project", "demo/app", "check", "--fix"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(
        read(other, "c.md").contains("[L-1]("),
        "{}",
        read(other, "c.md")
    );

    let j = tyr(p, &["set", "LAMP-2", "owner=ana", "--format", "json"]).json();
    assert!(j.get("names").is_none(), "{j}");
}

/// <tyr-item id="5b0f3a86-3c0c-4d38-8a4e-5f2d9a3e7c15" type="integrationtest">
/// A link or reference that names an item by a key about to change gets its id with the
/// change, so that it still leads there; a link the model does not allow is left as it is
/// and named before the plain words, not among the places left out.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_reference_by_key_gets_the_id() {
    let top = tempfile::tempdir().unwrap();
    let p = top.path();
    let write = |name: &str, text: &str| std::fs::write(p.join(name), text).unwrap();
    write(
        "tyr-model.yaml",
        "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n  - name: test\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: verifies, from: test, to: req}\n",
    );
    let words = "LAMP-1 here.\n\n".repeat(25);
    let lamp = concat!(
        "<tyr-item id=\"00000001-0000-4000-8000-0000000000aa\" type=\"req\" key=\"LAMP-1\">\n\n",
        "# Lamp\n\n</tyr-item>\n"
    );
    write("a.md", &format!("{words}{lamp}"));
    write(
        "z.md",
        concat!(
            "<tyr-ref target=\"LAMP-1\"/>\n\n",
            "<tyr-item id=\"00000002-0000-4000-8000-0000000000aa\" type=\"test\">\n\n# Test\n\n",
            "<tyr-link type=\"verifies\" target=\"LAMP-1\"/>\n\n</tyr-item>\n\n",
            "<tyr-item id=\"00000003-0000-4000-8000-0000000000aa\" type=\"req\">\n\n# Req\n\n",
            "<tyr-link type=\"verifies\" target=\"LAMP-1\"/>\n\n</tyr-item>\n",
        ),
    );
    let names = tyr(
        p,
        &["set", "LAMP-1", "key=LAMP-9", "--check", "--format", "json"],
    )
    .json()["names"]
        .clone();
    assert_eq!(names["places"][0]["file"], "z.md", "{names}");
    assert_eq!(names["places"][0]["kind"], "target", "{names}");
    assert_eq!(names["places"][0]["line"], 15, "{names}");
    assert_eq!(names["shown"], 2, "{names}");
    assert_eq!(names["places"].as_array().unwrap().len(), 20);
    assert_eq!(names["more"], 6);
    let did = tyr(p, &["set", "LAMP-1", "key=LAMP-9"]);
    assert_eq!(did.code, 0, "{}", did.stderr);
    let z = read(p, "z.md");
    let id = "target=\"00000001-0000-4000-8000-0000000000aa\"";
    assert_eq!(z.matches(id).count(), 2, "{z}");
    assert!(z.starts_with(&format!("<tyr-ref {id}>[LAMP-9](")), "{z}");
    assert_eq!(z.matches("LAMP-1").count(), 1, "{z}");
}

/// Two items and a document that shows the first's key: in a reference, in one whose text
/// was out of date before, and in a query's rows in another file.
fn shown_key() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let write = |name: &str, text: &str| std::fs::write(d.path().join(name), text).unwrap();
    write(
        "tyr-model.yaml",
        "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: note, type: string}\n",
    );
    let item = |n: u32| {
        format!(
            "<tyr-item id=\"0000000{n}-0000-4000-8000-0000000000aa\" type=\"req\" key=\"SW-{n}\">\n\n# Title {n}\n\n</tyr-item>\n\n"
        )
    };
    write("a.md", &format!("{}{}", item(1), item(2)));
    let to = "<tyr-ref target=\"00000001-0000-4000-8000-0000000000aa\"";
    write(
        "b.md",
        &format!("See {to}/>.\n\nOld: {to} show=\"key-title\"/>.\n"),
    );
    write(
        "c.md",
        "<tyr-list>\n<tyr-query q=\"type == 'req'\" sort=\"key\"/>\n</tyr-list>\n",
    );
    assert_eq!(tyr(d.path(), &["check", "--fix"]).code, 0);
    let b = read(d.path(), "b.md").replace("Title 1", "Another title");
    write("b.md", &b);
    d
}

/// <tyr-item id="3e0c2f0b-6d0e-4b43-9a44-0d6c1c1f5a21" type="integrationtest">
/// With a new key only what is out of date because of it is rewritten: a reference whose
/// text was out of date before keeps it, is named, and is still reported. A field changed
/// in the same call, a title and several items at once with their keys do the same, each
/// file once; keys may count up over the items.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn only_what_the_key_puts_out_of_date_is_rewritten() {
    let d = shown_key();
    let p = d.path();
    let r = tyr(p, &["set", "SW-1", "key=SW-9", "note=x", "--title", "New"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for part in [
        "  2 references rewritten in 2 files: b.md, c.md\n",
        "  the old key stays in references out of date before (`tyr check --fix` writes them): b.md:3\n",
    ] {
        assert!(r.stdout.contains(part), "{part}: {}", r.stdout);
    }
    let b = read(p, "b.md");
    assert!(b.contains("[SW-9]("), "{b}");
    assert!(b.contains("[SW-1: Another title]("), "{b}");
    assert!(read(p, "a.md").contains("note=\"x\""));
    assert!(tyr(p, &["check"]).stdout.contains("b.md:3"));
    // The rows follow the order of the keys, and so they move.
    let c = read(p, "c.md");
    assert!(c.find("SW-2").unwrap() < c.find("SW-9").unwrap(), "{c}");

    let d = shown_key();
    let p = d.path();
    let args = ["set", "SW-1", "SW-2", "key=N-#", "note=y"];
    let looked = tyr(p, &[&args[..], &["--check"]].concat()).stdout;
    let line = "2 references would be rewritten in 2 files: b.md, c.md\n";
    assert!(looked.contains(line), "{looked}");
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let line = "2 references rewritten in 2 files: b.md, c.md\n";
    assert!(r.stdout.contains(line), "{}", r.stdout);
    let c = read(p, "c.md");
    assert!(c.contains("[N-1: ") && c.contains("[N-2: "), "{c}");
    assert_eq!(read(p, "a.md").matches("note=\"y\"").count(), 2);
    assert!(read(p, "b.md").contains("[N-1]("));
}

/// <tyr-item id="c8d5a1f4-2b7e-4c96-8e0b-7a3f1d9e6b52" type="integrationtest">
/// A key is changed with every reference that shows it or not at all: a file with an
/// unresolved merge conflict refuses it, with `--check` too, naming the file, and every
/// file is as it was.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_reference_in_a_merge_conflict_refuses_the_key() {
    let d = shown_key();
    let p = d.path();
    let c = read(p, "c.md");
    let marks = "\n<<<<<<< ours\nA\n=======\nB\n>>>>>>> theirs\n";
    std::fs::write(p.join("c.md"), format!("{c}{marks}")).unwrap();
    let was = files(p);
    for args in [
        &["set", "SW-1", "key=SW-9"][..],
        &["set", "SW-1", "key=SW-9", "--check"],
        &["set", "SW-1", "SW-2", "key=N-#"],
    ] {
        let r = tyr(p, args);
        assert_ne!(r.code, 0, "{}", r.stdout);
        for part in [
            "the references in c.md cannot get the new key",
            "unresolved merge conflict",
        ] {
            assert!(r.stderr.contains(part), "{}", r.stderr);
        }
        assert_eq!(files(p), was);
    }
}

/// <tyr-item id="b55edc0a-c3ce-4e8d-9f35-a8f49e5fa51e" type="integrationtest">
/// Links written several at once wait for a review: from what a query finds, be it one item, and
/// from one item to several. The answer says so, with the command that lists them. One item named
/// for one target counts as reviewed, also named twice, unless `--unreviewed` asks otherwise.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// <tyr-link type="verifies" target="d8527060-e25a-4d8c-b460-9d4bbff04cd7"></tyr-link>
/// </tyr-item>
#[test]
fn several_links_wait_for_a_review() {
    let waiting = |p: &Path| {
        let j = tyr(p, &["review", "--list", "--format", "json"]).json();
        j["links"].as_array().unwrap().len()
    };
    let link = |p: &Path, args: &[&str]| {
        let r = tyr(p, &[&["link"], args].concat());
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    for (args, links, lists) in [
        (
            &["-q", "type == \"sw\"", "SYS-1"][..],
            2,
            "`tyr review --list --to SYS-1`",
        ),
        (
            &["-q", "key == \"SW-2\"", "SYS-1"],
            1,
            "`tyr review --list --to SYS-1`",
        ),
        (&["SW-1", "SYS-2", "SYS-3"], 2, "`tyr review SW-1 --list`"),
        (
            &["-q", "type == \"sw\"", "SYS-1", "SYS-2"],
            4,
            "`tyr review --list`",
        ),
    ] {
        let d = lamps(3);
        let p = d.path();
        let out = link(p, args);
        let word = if links == 1 { "link" } else { "links" };
        let said = format!("  {links} {word} to review: read both items, then {lists}\n");
        assert!(out.contains(&said), "{args:?}: {out}");
        assert!(!out.contains("reviewed: the target"), "{out}");
        assert_eq!(waiting(p), links, "{args:?}");
        let cmd: Vec<&str> = lists.trim_matches('`').split(' ').skip(1).collect();
        let listed = tyr(p, &cmd).stdout;
        assert!(
            listed.contains(&format!("{links} {word} to review")),
            "{listed}"
        );
    }
    let d = lamps(3);
    let p = d.path();
    let out = link(p, &["SW-1", "SYS-2"]);
    assert!(
        out.contains("(reviewed: records the target as it is now)"),
        "{out}"
    );
    link(p, &["SW-1", "SYS-3", "SYS-3"]);
    assert_eq!(waiting(p), 0);
    link(p, &["SW-2", "SYS-1", "--unreviewed"]);
    assert_eq!(waiting(p), 1);
    // A second link beside one that is there: that one keeps its review.
    link(p, &["SW-3", "SYS-3", "SYS-1"]);
    assert_eq!(waiting(p), 2);
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a06" type="integrationtest">
/// `tyr link` links each item named, or that a query finds, to each target, counting the
/// links that are there, and `tyr unlink` takes them out again, leaving the files as they
/// were; when one link is not allowed nothing is written and the item is named. A link of
/// one item to one other answers as before.
/// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
/// </tyr-item>
#[test]
fn link_many_items() {
    let d = lamps(4);
    let p = d.path();
    let was = files(p);
    // SW-1 and SW-2 have one of the links each; SW-4 is obsolete.
    assert_eq!(tyr(p, &["obsolete", "SW-4"]).code, 0);
    let j = tyr(
        p,
        &[
            "link",
            "-q",
            "type == \"sw\"",
            "refines",
            "SYS-1",
            "SYS-2",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(
        (
            &j["links"],
            &j["items"],
            &j["files"],
            &j["unchanged"],
            &j["obsolete"],
            &j["unreviewed"]
        ),
        (
            &4.into(),
            &3.into(),
            &1.into(),
            &2.into(),
            &1.into(),
            &4.into()
        ),
        "{j}"
    );
    assert_eq!(
        j["changed"],
        serde_json::json!([
            {"link_type": "refines", "to": "SYS-2", "count": 2, "from": ["SW-1", "SW-3"]},
            {"link_type": "refines", "to": "SYS-1", "count": 2, "from": ["SW-2", "SW-3"]},
        ]),
        "{j}"
    );
    assert_eq!(
        tyr(p, &["check", "--strict"])
            .stdout
            .matches("suspect")
            .count(),
        0
    );
    assert_eq!(j.get("reviewed"), None, "{j}");
    assert_eq!(tyr(p, &["obsolete", "SW-4", "--undo"]).code, 0);
    let r = tyr(p, &["unlink", "SW-1", "SYS-2"]);
    assert!(r.stdout.starts_with("unlinked: SW-1 "), "{}", r.stderr);
    assert_eq!(tyr(p, &["unlink", "SW-2", "refines", "SYS-1"]).code, 0);
    let r = tyr(p, &["unlink", "SW-3", "refines", "SYS-1", "SYS-2"]);
    assert!(
        r.stdout.starts_with("removed 2 links in 1 item, 1 file\n"),
        "{}",
        r.stdout
    );
    assert_eq!(files(p), was);
    // Links needing a review, and links there already.
    let r = tyr(p, &["link", "SW-1", "SYS-2", "SYS-3", "--unreviewed"]);
    assert!(r.stdout.contains("  2 links to review: "), "{}", r.stdout);
    let r = tyr(p, &["link", "SW-1", "SYS-2", "SYS-3"]);
    assert_eq!(
        r.stdout, "nothing to change\n  2 links there already\n",
        "{}",
        r.stderr
    );

    let was = files(p);
    for (args, msg) in [
        (
            &["link", "-q", "true", "SYS-1"][..],
            "4 of 8 items cannot be: SYS-1: an item cannot link to itself; SYS-2, SYS-3, SYS-4: ",
        ),
        (
            &["link", "SW-1", "SYS-1", "SYS-99"],
            "no item matches 'SYS-99'",
        ),
        (&["link", "SW-1", "refines"], "no item matches 'refines'"),
        (
            &["link", "SW-1", "nope", "SYS-1"],
            "'nope' is neither a link type",
        ),
        (&["link", "SW-1"], "expected FROM [LINKTYPE] TO…"),
        (
            &["unlink", "SW-1", "SYS-4", "SW-2"],
            "nothing was changed: SW-1 has no link to SYS-4; SW-1 has no link to SW-2\n",
        ),
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
        assert_eq!(files(p), was, "{args:?}");
    }
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a07" type="integrationtest">
/// `tyr link` refuses a link from an item to itself, and one that the model allows only
/// the other way round with the command that writes that one.
/// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
/// </tyr-item>
#[test]
fn refused_links_say_the_way() {
    let d = lamps(2);
    let p = d.path();
    let was = files(p);
    let r = tyr(p, &["link", "SW-1", "SW-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("an item cannot link to itself"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["link", "SYS-2", "SW-1"]);
    let hint = "the other way round it is: `tyr link SW-1 SYS-2`";
    assert!(r.stderr.contains(hint), "{}", r.stderr);
    let r = tyr(p, &["link", "SYS-2", "refines", "SW-1"]);
    let hint = "the other way round it is: `tyr link SW-1 refines SYS-2`";
    assert!(r.stderr.contains(hint), "{}", r.stderr);
    assert_eq!(files(p), was);
    assert_eq!(tyr(p, &["link", "SW-1", "refines", "SYS-2"]).code, 0);
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a08" type="integrationtest">
/// `tyr move -q` moves what the query finds in the project's order, naming the first 20
/// and counting the others and the obsolete ones it left out; when one item cannot go
/// there after others went, every file is as it was, CRLF line endings included.
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn move_what_a_query_finds() {
    let d = lamps(23);
    let p = d.path();
    assert_eq!(tyr(p, &["obsolete", "SYS-5"]).code, 0);
    let was = files(p);
    let sys = "type == \"sys\"";
    let r = tyr(p, &["move", "-q", sys, "--to", "c.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.stdout.matches("moved SYS-").count(), 20, "{}", r.stdout);
    assert!(
        r.stdout.contains("and 2 more\n1 obsolete item left out\n"),
        "{}",
        r.stdout
    );
    let keys = |file: &str| -> Vec<String> {
        (read(p, file).split("key=\"").skip(1))
            .map(|t| t.split('"').next().unwrap().to_string())
            .collect()
    };
    let want: Vec<String> = (1..=23)
        .filter(|n| *n != 5)
        .map(|n| format!("SYS-{n}"))
        .collect();
    assert_eq!(keys("c.md"), want);
    assert_eq!(keys("a.md"), ["SYS-5"]);
    assert_eq!(tyr(p, &["check"]).code, 0);
    // Back where they were: the obsolete one last, moved with a query that asks for it.
    let q = format!("{sys} && !obsolete");
    assert_eq!(tyr(p, &["move", "-q", &q, "--before", "SYS-5"]).code, 0);
    assert_eq!(
        tyr(p, &["move", "-q", "obsolete", "--after", "SYS-4"]).code,
        0
    );
    assert_eq!(files(p).len(), was.len());
    assert_eq!(files(p), was);

    // The last one is not terminated: found only when its turn comes.
    let a = read(p, "a.md");
    let at = a.rfind("```xml tyr\r\n</tyr-item>").unwrap();
    std::fs::write(p.join("a.md"), &a[..at]).unwrap();
    let was = files(p);
    let r = tyr(p, &["move", "-q", sys, "--to", "c.md"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("not terminated"), "{}", r.stderr);
    assert_eq!(files(p), was);
    let r = tyr(p, &["move", "-q", "false", "--to", "c.md"]);
    assert!(r.stderr.contains("finds no item"), "{}", r.stderr);
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a09" type="integrationtest">
/// A value renamed in the model is found by the old name while items have it, with a note
/// of how many, so that `tyr set -q` renames it in them all; a value no item has, and one
/// in a `<tyr-query>`, stay refused.
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// <tyr-link type="verifies" target="d8527060-e25a-4d8c-b460-9d4bbff04cd7"></tyr-link>
/// </tyr-item>
#[test]
fn a_value_the_model_dropped() {
    let d = lamps(3);
    let p = d.path();
    let model = read(p, "tyr-model.yaml").replace("in_review", "under_review");
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let note = "'in_review' is no value of status any more; 3 items still have it";
    let q = "status == \"in_review\"";
    for args in [["-q", q], ["-f", "status=in_review"]] {
        let j = tyr(p, &["list", args[0], args[1], "--format", "json"]).json();
        assert_eq!(j["items"].as_array().unwrap().len(), 3, "{j}");
        assert_eq!(j["notes"], serde_json::json!([note]), "{j}");
        let r = tyr(p, &["list", "--count", args[0], args[1]]);
        assert_eq!(r.stdout, format!("3 items\nnote: {note}\n"));
    }
    let bad = |q: &str| tyr(p, &["list", "-q", q]);
    assert!(
        bad("status == \"approvd\"")
            .stderr
            .contains("did you mean 'approved'?")
    );
    assert_eq!(bad(&format!("{q} || status == \"nope\"")).code, 2);
    let r = tyr(p, &["ref", "a.md", "-q", q]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    let r = tyr(p, &["set", "-q", q, "status=under_review"]);
    assert!(
        r.stdout
            .contains("status: in_review → under_review  3: SYS-1, SYS-2, SYS-3\n"),
        "{}{}",
        r.stdout,
        r.stderr
    );
    // Now nobody has it.
    let r = bad(q);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("'in_review' is no value of status"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="32ea25a4-2313-49ef-895d-2f1154c3ab81" type="integrationtest">
/// A key changed with `tyr set` leaves every file of the example as changing it by hand and
/// running `tyr check --fix` does, and the check has nothing to report of the references.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_key_writes_what_the_fix_writes() {
    let (set, hand) = (example(), example());
    for d in [&set, &hand] {
        assert_eq!(tyr(d.path(), &["check", "--fix"]).code, 0);
    }
    let r = tyr(set.path(), &["set", "SW-BRK-1", "key=SW-BRK-77"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains(" rewritten in "), "{}", r.stdout);
    let file = "requirements/software/brake-sw.md";
    let text = read(hand.path(), file);
    let by_hand = (text.replacen("key=\"SW-BRK-1\"", "key=\"SW-BRK-77\"", 1)).replacen(
        ">SW-BRK-1</tyr-field>",
        ">SW-BRK-77</tyr-field>",
        1,
    );
    assert_ne!(text, by_hand);
    std::fs::write(hand.path().join(file), by_hand).unwrap();
    assert_eq!(tyr(hand.path(), &["check", "--fix"]).code, 0);
    let of = |d: &Path| -> Vec<(String, Vec<u8>)> {
        (files(d).into_iter())
            .map(|(p, b)| (p.replace(&d.display().to_string(), ""), b))
            .collect()
    };
    for (a, b) in of(set.path()).iter().zip(&of(hand.path())) {
        assert_eq!(a.0, b.0);
        assert_eq!(
            String::from_utf8_lossy(&a.1),
            String::from_utf8_lossy(&b.1),
            "{}",
            a.0
        );
    }
}

/// <tyr-item id="413891bd-4785-4896-a46d-5980b1abbdeb" type="integrationtest" runs_on="linux, macos">
/// When one of the files that show a key cannot be written, the key and the references in
/// the others are as they were, and the error says that nothing was changed; a key computed
/// of the field that is set, and a first key, are written in the references too.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_key_with_a_reference_that_cannot_be_written() {
    use std::os::unix::fs::PermissionsExt;
    let d = shown_key();
    let p = d.path();
    std::fs::create_dir(p.join("z")).unwrap();
    let model = read(p, "tyr-model.yaml").replace(
        "      - {name: note, type: string}\n",
        "      - {name: note, type: string}\n  - name: part\n    fields:\n      - {name: no, type: int}\n      - {name: ref, derive: 'P-{no}', unique: true}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let part = "<tyr-item id=\"0000000a-0000-4000-8000-0000000000aa\" type=\"part\" no=\"1\">\n\n# Part\n\n</tyr-item>\n\n";
    let bare = "<tyr-item id=\"0000000b-0000-4000-8000-0000000000aa\" type=\"req\">\n\n# Bare\n\n</tyr-item>\n";
    std::fs::write(p.join("p.md"), format!("{part}{bare}")).unwrap();
    std::fs::write(
        p.join("z/z.md"),
        concat!(
            "<tyr-ref target=\"00000001-0000-4000-8000-0000000000aa\"/>\n\n",
            "<tyr-ref target=\"0000000a-0000-4000-8000-0000000000aa\"/>\n\n",
            "<tyr-ref target=\"0000000b-0000-4000-8000-0000000000aa\"/>\n",
        ),
    )
    .unwrap();
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    let z = read(p, "z/z.md");
    assert!(z.contains("[P-1](") && z.contains("[0000000b]("), "{z}");

    let may = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(p.join("z"), mode).unwrap();
    };
    may(0o500);
    // Root writes there all the same.
    if std::fs::write(p.join("z/probe"), "").is_err() {
        let was = files(p);
        for args in [
            &["set", "SW-1", "key=SW-9"][..],
            &["set", "SW-1", "SW-2", "key=N-#"],
        ] {
            let r = tyr(p, args);
            assert_ne!(r.code, 0, "{}", r.stdout);
            assert!(r.stderr.contains("nothing was changed"), "{}", r.stderr);
            assert_eq!(files(p), was);
        }
    }
    may(0o700);
    for (item, field) in [("P-1", "no=7"), ("0000000b", "key=SW-5")] {
        let r = tyr(p, &["set", item, field]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(r.stdout.contains(" rewritten in "), "{}", r.stdout);
    }
    let z = read(p, "z/z.md");
    assert!(z.contains("[P-7](") && z.contains("[SW-5]("), "{z}");
}

/// <tyr-item id="3aa12ee4-5423-48e3-9465-d4c58b50ece0" type="integrationtest">
/// What the answer names is so: a row whose title holds the old key as a word is not
/// called out of date; a target by another unique value the change takes away gets the id;
/// a key with a dot is found; a list that gets shorter in a source file leaves no reference
/// to the lines below it out of date; and repairing one of two references that were out of
/// date is no new finding.
/// <tyr-link type="verifies" target="3d8d5060-6c23-475e-a107-c51976bd432f"></tyr-link>
/// </tyr-item>
#[test]
fn what_a_new_key_leaves_is_named_as_it_is() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let write = |name: &str, text: &str| std::fs::write(p.join(name), text).unwrap();
    write(
        "tyr-model.yaml",
        concat!(
            "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
            "  - name: part\n    fields:\n      - {name: no, type: int, unique: true}\n",
            "      - {name: ref, derive: 'P-{no}', unique: true}\n",
        ),
    );
    let id = |n: u32| format!("0000000{n}-0000-4000-8000-0000000000aa");
    let item = |n: u32, key: &str, title: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"{key}\">\n\n# {title}\n\n</tyr-item>\n\n",
            id(n)
        )
    };
    write(
        "a.md",
        &format!(
            "{}{}{}<tyr-item id=\"{}\" type=\"part\" no=\"1\">\n\n# Part\n\n</tyr-item>\n",
            item(1, "A-1", "Lamp"),
            item(2, "A-2", "Works with A-1"),
            item(3, "1.2", "Dotted"),
            id(4)
        ),
    );
    write(
        "s.rs",
        &format!(
            "// <tyr-list>\n// <tyr-query q=\"key.startsWith('A-')\"/>\n// </tyr-list>\n\n// <tyr-item id=\"{}\" type=\"req\" key=\"C-4\">\n// Below.\n// </tyr-item>\n",
            id(5)
        ),
    );
    let rows = format!(
        "<tyr-table columns=\"title\">\n<tyr-ref target=\"{}\"/>\n<tyr-ref target=\"{}\"/>\n</tyr-table>\n",
        id(1),
        id(2)
    );
    write("t.md", &rows);
    write("c.md", &format!("<tyr-ref target=\"{}\"/>\n", id(5)));
    // Twice: the rows written move the lines below them.
    for _ in 0..2 {
        assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    }

    // The table shows titles only, and is as it was.
    let r = tyr(p, &["set", "A-1", "key=B-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!r.stdout.contains("out of date"), "{}", r.stdout);
    let check = tyr(p, &["check"]).stdout;
    assert!(!check.contains("[stale-"), "{check}");

    write("d.md", "<tyr-ref target=\"P-1\"/>\n");
    let r = tyr(p, &["set", "P-1", "no=7"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, "d.md");
    assert!(text.contains(&id(4)) && text.contains(">[7]("), "{text}");

    let to = format!("<tyr-ref target=\"{}\">[1.2](zz)</tyr-ref>\n", id(3));
    write("e.md", &format!("{to}\n{to}"));
    let r = tyr(p, &["set", "1.2", "key=1.9"]);
    let line =
        "stays in references out of date before (`tyr check --fix` writes them): e.md:1, e.md:3";
    assert!(r.stdout.contains(line), "{}", r.stdout);
    assert!(!r.stdout.contains("[stale-ref]"), "{}", r.stdout);

    // Fewer out of date than before: the reference by key gets the id.
    write("e.md", &format!("{to}\n<tyr-ref target=\"1.9\"/>\n"));
    let r = tyr(p, &["set", "1.9", "key=2.0"]);
    assert!(
        r.stdout.contains("1 reference rewritten in 1 file: e.md"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("[stale-ref]"), "{}", r.stdout);
}
