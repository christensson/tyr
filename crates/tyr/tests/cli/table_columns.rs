//! Tables over another project's items: whose columns count, and whose names stand above them
//! (ADR 0071).

use super::*;
use common::contradicting::{PRD, contradicting};
use std::path::Path;

const THEIRS: &str = "<tyr-query project=\"t/platform\" q='type == \"prd_req\"'/>";

fn read(dir: &Path, file: &str) -> String {
    std::fs::read_to_string(dir.join(file)).unwrap()
}

/// <tyr-item id="cb2a0c8b-f24b-4d20-ad30-9e2b744ea62d" type="integrationtest">
/// `check --fix` writes a table with a column that only another project has, headed by the
/// names of the projects it asks, in each form a table is written in: a pipe table, with Windows
/// line ends too, a grid, records, and a text fence in a documentation comment. `check` finds
/// nothing then, and a second `--fix` changes no byte. Opened from either project.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[test]
fn columns_of_both_projects_are_written() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    for (dir, other, heads) in [
        ("vehicle", "t/platform", "Safety grade / Paint grade"),
        ("platform", "t/vehicle", "Paint grade / Safety grade"),
    ] {
        let p = d.path().join(dir);
        // What the lists of the fixture hold is not written yet.
        assert_eq!(tyr(&p, &["check", "--fix"]).code, 0);
        let table = |columns: &str, before: &str| {
            [
                format!("<tyr-table columns=\"{columns}\">"),
                format!("<tyr-query project=\"{other}\" q='type == \"prd_req\"'></tyr-query>"),
                "<tyr-query q='type == \"prd_req\"'></tyr-query>".to_string(),
                "</tyr-table>".to_string(),
            ]
            .map(|l| format!("{before}{l}\n"))
            .concat()
        };
        let (few, many) = ("title, grade, code", "id, title, grade, code, notes, file");
        let files = [
            ("t.md", format!("# T\n\n{}", table(few, ""))),
            (
                "crlf.md",
                format!("# T\n\n{}", table(few, "")).replace('\n', "\r\n"),
            ),
            ("grid.py", table(few, "# ")),
            ("records.py", table(many, "# ")),
            ("fence.rs", format!("{}fn f() {{}}\n", table(few, "/// "))),
        ];
        for (f, text) in &files {
            write_file(&p, f, text);
        }
        let r = tyr(&p, &["check", "--fix"]);
        assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
        let pipe = format!("| Title    | {heads} | Code |");
        for f in ["t.md", "crlf.md"] {
            assert!(read(&p, f).contains(&pipe), "{}", read(&p, f));
        }
        assert!(read(&p, "crlf.md").contains("|\r\n| Bay"));
        let grid = format!("# Title     {heads}  Code\n");
        assert!(
            read(&p, "grid.py").contains(&grid),
            "{}",
            read(&p, "grid.py")
        );
        let record = format!("# {heads}: asil_b\n");
        let records = read(&p, "records.py");
        assert!(records.contains(&record), "{records}");
        let fence = format!("/// ```text\n/// Title     {heads}  Code\n");
        assert!(
            read(&p, "fence.rs").contains(&fence),
            "{}",
            read(&p, "fence.rs")
        );

        let written: Vec<String> = files.iter().map(|(f, _)| read(&p, f)).collect();
        let r = tyr(&p, &["check"]);
        assert!(r.stdout.contains("0 errors, 0 warnings"), "{}", r.stdout);
        assert_eq!(tyr(&p, &["check", "--fix"]).code, 0);
        for ((f, _), was) in files.iter().zip(&written) {
            assert_eq!(read(&p, f), *was, "{f}");
        }
    }
}

/// <tyr-item id="9a791c16-0697-452e-9abc-4b3f9be214ac" type="integrationtest">
/// A table of the project's own items is written as ever, also where a label holds a `|` and
/// another project has a field of the same name; above another project's column a `|` is escaped,
/// so that the table stays one. The other project's new label is asked for at once: the table is
/// out of date with no file of this project changed.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[test]
fn a_label_stands_above_its_own_projects_values() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    let p = d.path().join("vehicle");
    let relabel = |dir: &str, from: &str, to: &str| {
        let m = read(&d.path().join(dir), "tyr-model.yaml");
        assert!(m.contains(from), "{m}");
        write_file(&d.path().join(dir), "tyr-model.yaml", &m.replace(from, to));
    };
    relabel("vehicle", "Paint grade", "'Paint|grade'");
    let own =
        "<tyr-table columns=\"site, grade\">\n<tyr-query q='type == \"prd_req\"'/>\n</tyr-table>\n";
    write_file(&p, "own-table.md", own);
    write_file(
        &p,
        "theirs.md",
        &own.replace("<tyr-query", "<tyr-query project=\"t/platform\""),
    );
    let fix = || assert_eq!(tyr(&p, &["check", "--fix"]).code, 0);
    fix();
    let mine = read(&p, "own-table.md");
    assert!(mine.contains("| Site     | Paint|grade |\n"), "{mine}");
    assert!(read(&p, "theirs.md").contains("| Site      | Safety grade |\n"));

    relabel("platform", "Safety grade", "'Safety|grade'");
    let r = tyr(&p, &["check"]);
    let stale: Vec<&str> = r
        .stdout
        .lines()
        .filter(|l| l.contains("stale-table"))
        .collect();
    // (`table.md` asks both projects.)
    assert_eq!(stale.len(), 2, "{}", r.stdout);
    assert!(stale[0].starts_with("table.md:3:1:"), "{}", stale[0]);
    assert!(stale[1].starts_with("theirs.md:1:1:"), "{}", stale[1]);
    fix();
    assert!(read(&p, "theirs.md").contains("| Site      | Safety\\|grade |\n"));
    assert_eq!(read(&p, "own-table.md"), mine);
}

/// <tyr-item id="656a0579-bd1f-4d04-af78-2b8ac8f074be" type="integrationtest">
/// While the project that has a column is not on this machine, `check` passes and counts the
/// column in the warning about that project, `--fix` keeps every byte, the rows too, and
/// `--require-externals` fails; a column of a table over what is there is judged all the same.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[test]
fn a_column_of_a_project_that_is_away_is_counted() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    let p = d.path().join("vehicle");
    for f in ["own.md", "list.md", "full.md", "found.md"] {
        std::fs::remove_file(p.join(f)).unwrap();
    }
    write_file(
        &p,
        "a.md",
        &format!("<tyr-table columns=\"key, code\">\n{THEIRS}\n</tyr-table>\n"),
    );
    assert_eq!(tyr(&p, &["check", "--fix"]).code, 0);
    let written = [read(&p, "a.md"), read(&p, "table.md")];
    assert!(
        written.iter().all(|t| t.contains("[PRD-4](")),
        "{written:?}"
    );

    std::fs::rename(d.path().join("platform"), d.path().join("gone")).unwrap();
    let says = "0 links, 2 queries and 2 table columns into it were not checked";
    for args in [&["check"][..], &["check", "--fix"], &["check"]] {
        let r = tyr(&p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stdout);
        assert!(r.stdout.contains(says), "{args:?}: {}", r.stdout);
        assert!(!r.stdout.contains("has column"), "{}", r.stdout);
        assert!(!r.stdout.contains("stale-table"), "{}", r.stdout);
        assert_eq!([read(&p, "a.md"), read(&p, "table.md")], written);
    }
    let r = tyr(&p, &["check", "--require-externals"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout.contains("error[external-unavailable]"),
        "{}",
        r.stdout
    );

    write_file(
        &p,
        "b.md",
        "<tyr-table columns=\"key, code\">\n</tyr-table>\n",
    );
    let r = tyr(&p, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout.contains("b.md:1:1: error[malformed-tag]"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="40007643-b9e7-4af9-b72c-ae1f0b7dda59" type="integrationtest">
/// `tyr ref --columns` takes a column of the project of the query or of an item given, and
/// writes its rows; one that no project asked has is refused in the words of `check`, before
/// anything is written, also when only a project not asked has it.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// <tyr-link type="verifies" target="f13a314b-93b1-4286-b32b-731d138e0626"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_table_takes_the_columns_of_the_projects_asked() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    let p = d.path().join("vehicle");
    write_file(&p, "new.md", "# New\n");
    let query = [
        "--query",
        "type == \"prd_req\"",
        "--query-project",
        "t/platform",
    ];
    let there = format!("t/platform:{PRD}");
    let own = ["--query", "type == \"prd_req\""];
    let before = read(&p, "new.md");
    for (args, columns, says) in [
        (
            &query[..],
            "key,cod",
            "column 'cod', which is no field of t/platform; did you mean 'code'?",
        ),
        (
            &[there.as_str()],
            "key,cod",
            "which is no field of t/platform; did you mean",
        ),
        (
            &own,
            "key,code",
            "which is no field of this project; another project has it: t/platform",
        ),
        (&own, ",", "<tyr-table> needs columns"),
    ] {
        let all = [&["ref", "new.md"], args, &["--columns", columns]].concat();
        let r = tyr(&p, &all);
        assert_eq!(r.code, 2, "{all:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{all:?}: {}", r.stderr);
        assert_eq!(read(&p, "new.md"), before, "{all:?}");
    }
    for args in [&query[..], &[there.as_str()]] {
        let r = tyr(
            &p,
            &[&["ref", "new.md"], args, &["--columns", "key,code"]].concat(),
        );
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let text = read(&p, "new.md");
    assert_eq!(text.matches("| [PRD-4](").count(), 2, "{text}");
}

/// <tyr-item id="9ce03cb8-96a6-463f-b2b6-3b58aa3b918f" type="integrationtest">
/// `doc` gives a table's headings in JSON, those its text has; in text, a table with a wrong
/// column is a note that says so, not rows without columns, as in an item's text shown.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[test]
fn doc_gives_the_headings_of_a_table() {
    let d = tempfile::tempdir().unwrap();
    contradicting(d.path());
    for (dir, grade) in [
        ("vehicle", "Safety grade / Paint grade"),
        ("platform", "Paint grade / Safety grade"),
    ] {
        let p = d.path().join(dir);
        let r = tyr(&p, &["doc", "table.md", "--outline", "--format", "json"]);
        let v: Value = serde_json::from_str(&r.stdout).unwrap();
        let parts = v["parts"].as_array().unwrap();
        let t = &parts.iter().find(|x| !x["table"].is_null()).unwrap()["table"];
        assert_eq!(
            t["columns"],
            json!(["key", "grade", "status", "site", "code"])
        );
        assert_eq!(
            t["headings"],
            json!(["Key", grade, "Status", "Site", "Code"])
        );
        assert_eq!(tyr(&p, &["check", "--fix"]).code, 0);
        let text = read(&p, "table.md");
        let head =
            (text.lines().find(|l| l.starts_with("| Key"))).unwrap_or_else(|| panic!("{text}"));
        let written: Vec<&str> = head.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(json!(written), t["headings"]);
    }
    let p = d.path().join("vehicle");
    let text = read(&p, "table.md").replace("site, code", "site, cod");
    write_file(&p, "table.md", &text);
    let r = tyr(&p, &["doc", "table.md", "--outline"]);
    assert!(
        r.stdout
            .contains("   3  a table without valid columns (see `tyr check`)\n"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("not known"), "{}", r.stdout);
    // Nor does the text of an item show one that is wrong as an empty one (`--rendered` comes
    // with the terminal UI).
    if !cfg!(feature = "tui") {
        return;
    }
    let item = "eeeeeeee-0000-4000-8000-000000000009";
    let show = |table: &str| {
        let text = format!("<tyr-item id=\"{item}\" type=\"van_note\">\n\n{table}\n</tyr-item>\n");
        write_file(&p, "shown.md", &text);
        tyr(&p, &["show", item, "--rendered"]).stdout
    };
    let table = |columns: &str, child: &str| {
        format!("<tyr-table columns=\"{columns}\">\n{child}\n</tyr-table>\n")
    };
    let theirs = "<tyr-query project=\"t/platform\" q='true'/>";
    let note = "A table without valid columns (see ";
    let out = show(&table("key, cod", theirs));
    assert!(out.contains(note) && !out.contains("Cod"), "{out}");
    for right in [
        table("key, code", theirs),
        table("key, cod", "<tyr-query project=\"t/none\" q='true'/>"),
    ] {
        let out = show(&right);
        assert!(!out.contains(note), "{out}");
    }
}

/// <tyr-item id="0390fbb6-73c0-46f8-8cad-479c18d96388" type="integrationtest">
/// A selection whose table shows a column of the product selects what it selects without it:
/// `events` judges the same. With a misspelt one the selection is not known, as its rows wait,
/// and `events` fails; it is not counted as a place where items may be missing.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// </tyr-item>
#[test]
fn a_selection_may_show_the_products_columns() {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let p = d.path();
    let log = "../wiper-platform/test-results/rig-base.log";
    let events = || {
        let r = tyr(p, &["events", log, "--strict", "--format", "json"]);
        let v: Value =
            serde_json::from_str(&r.stdout).unwrap_or_else(|_| panic!("{}{}", r.stdout, r.stderr));
        (r.code, v)
    };
    let was = events();
    assert_eq!(was.0, 0, "{}", was.1);
    let scope = "requirements/scope.md";
    let text = read(p, scope);
    let with = |name: &str| {
        let new = text.replace(
            "columns=\"key, title\"",
            &format!("columns=\"key, title, {name}\""),
        );
        assert_ne!(new, text);
        write_file(p, scope, &new);
        tyr(p, &["check", "--fix"])
    };
    assert_eq!(with("needs").code, 0);
    assert!(read(p, scope).contains("| Needs"), "{}", read(p, scope));
    assert_eq!(events(), was);

    let r = with("neds");
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("did you mean 'needs'?"), "{}", r.stdout);
    let (code, v) = events();
    let all = v.to_string();
    assert_eq!(code, 1, "{all}");
    assert!(
        all.contains("not known") && all.contains("column 'neds'"),
        "{all}"
    );
    assert!(!all.contains("items-not-read"), "{all}");
}

/// <tyr-item id="3d571b1e-5e88-48c6-9040-c58e52cd164c" type="integrationtest">
/// The product's new label puts a selection's table out of date, as any other: no item is said
/// to have come or gone, whether its rows are a pipe table or records, whose lines start with
/// the label, the key's own label included.
/// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
/// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
/// </tyr-item>
#[test]
fn a_products_new_label_moves_no_item_of_a_selection() {
    let d = tempfile::tempdir().unwrap();
    let (app, lib) = (d.path().join("app"), d.path().join("lib"));
    let lib_model = |key: &str, needs: &str| {
        format!(
            "id: demo/lib\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: need\n    fields:\n      - {{name: key, type: string, unique: true{key}}}\n      - {{name: needs, type: string{needs}}}\n"
        )
    };
    write_file(&lib, "tyr-model.yaml", &lib_model("", ""));
    let need = |n: usize, text: &str| {
        format!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-00000000000{n}\" type=\"need\" key=\"N-{n}\" needs=\"rain: heavy, or snow\">\n{text}\n</tyr-item>\n\n"
        )
    };
    let long = "Title: the lamp shall light up in every weather: rain, snow and fog, for as long as the driver keeps the switch pressed down in a hard winter or in fog:";
    write_file(&lib, "n.md", &(need(1, long) + &need(2, "Beep.")));
    write_file(
        &app,
        "tyr-model.yaml",
        "id: demo/app\nexternals:\n  - {id: demo/lib, path: ../lib}\nitems:\n  - {name: scope, selection: true}\n",
    );
    let table = |before: &str, columns: &str| {
        [
            "Our part.",
            &format!("<tyr-table columns=\"{columns}\">"),
            "<tyr-query project=\"demo/lib\" q='type == \"need\"'/>",
            "</tyr-table>",
        ]
        .map(|l| format!("{before}{l}\n"))
        .concat()
    };
    let item = |n: usize, before: &str, columns: &str| {
        format!(
            "{before}<tyr-item id=\"bbbbbbbb-0000-4000-8000-00000000000{n}\" type=\"scope\">\n{}{before}</tyr-item>\n",
            table(before, columns)
        )
    };
    let columns = "needs, key, title, id";
    write_file(&app, "a.md", &item(1, "", columns));
    write_file(&app, "b.py", &item(2, "# ", columns));
    write_file(
        &app,
        "c.py",
        &item(3, "# ", "needs, title, file, type, short_id"),
    );
    let r = tyr(&app, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let b = read(&app, "b.py");
    assert!(
        b.contains("# Needs: rain") && b.contains("\n# ---\n"),
        "{b}"
    );

    for (key, needs) in [
        ("", ", label: Rain needs"),
        (", label: No.", ", label: 'For: rain'"),
    ] {
        write_file(&lib, "tyr-model.yaml", &lib_model(key, needs));
        let r = tyr(&app, &["check"]);
        assert_eq!(r.stdout.matches("stale-table").count(), 3, "{}", r.stdout);
        assert_eq!(
            r.stdout.matches("is out of date").count(),
            3,
            "{}",
            r.stdout
        );
        assert!(!r.stdout.contains("its selection changed"), "{}", r.stdout);
    }
    // What came since is still named, beside the new labels.
    write_file(
        &lib,
        "n.md",
        &(need(1, long) + &need(2, "Beep.") + &need(3, "Blink.")),
    );
    let r = tyr(&app, &["check"]);
    assert_eq!(r.stdout.matches("(+N-3)").count(), 2, "{}", r.stdout);
}
