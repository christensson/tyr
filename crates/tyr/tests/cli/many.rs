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
            "  24 reviewed links turn suspect\n",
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
/// takes.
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
    let r = tyr(p, &["set", "N-9", "--title", "T", "--check"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a05" type="integrationtest">
/// When a key changes, `tyr set` and its `--check` say what names the old one: the
/// references, lists, tables and link texts that `tyr check --fix` then writes, which are
/// exactly those the check reports out of date after; plain words, queries, the model and
/// targets written by key, which stay, each with its place; and the listed projects that
/// show it, with the command for each. A change of another field says none of this.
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
            place(line("and LAMP-1 and"), "text", "b.md"),
            place(line("<tyr-query"), "query", "b.md"),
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
        "  4 references in 1 file show the old key (`tyr check --fix` writes the new one)\n",
        "  the old key stays in plain words: b.md:3, b.md:",
        "  the old key stays in queries: b.md:",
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
    // What it counted is what the check finds, and what the fix writes.
    let check = tyr(p, &["check"]).stdout;
    let stale = check.lines().filter(|l| l.contains("[stale-")).count();
    assert_eq!(stale, 4, "{check}");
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
