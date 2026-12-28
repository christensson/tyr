//! `tyr move` out of Markdown into source files and back: what an item keeps, and what a
//! file cannot hold.

use super::*;

const A: &str = "11111111-1111-4111-8111-111111111111";
const B: &str = "22222222-2222-4222-8222-222222222222";

const MODEL: &str = r##"version: 1
id: org/here
files:
  - name: markdown
  - name: rust
  - {name: docs, extensions: [rsd], syntax: rust, comment: "///"}
  - {name: python, extensions: [py], syntax: python}
  - {name: c, extensions: [c], syntax: c, comment: "/*"}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true, show: true}
      - {name: note, type: string}
      - {name: more, type: text}
links:
  - {name: refines, from: req, to: req}
externals:
  - {id: org/there, path: ../there}
"##;

/// A project with the document `a.md`: the item B-1, and below it A-1 with `attrs` on its
/// tag and the `nodes`.
fn project(attrs: &str, nodes: &str) -> (tempfile::TempDir, String) {
    let d = tempfile::tempdir().unwrap();
    let text = format!(
        "# Doc\n\n```xml tyr\n<tyr-item id=\"{B}\" type=\"req\">\n```\n\n## Other\n\n```xml tyr\n<tyr-field name=\"key\">B-1</tyr-field>\n</tyr-item>\n```\n\n```xml tyr\n<tyr-item id=\"{A}\" type=\"req\"{attrs}>\n```\n\n## Title\n\nText.\n\n```xml tyr\n{nodes}</tyr-item>\n```\n"
    );
    std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
    std::fs::write(d.path().join("a.md"), &text).unwrap();
    (d, text)
}

const KEY: &str = "<tyr-field name=\"key\">A-1</tyr-field>\n";

/// <tyr-item id="187cfbec-f50a-4dcf-a207-be82e7768a4a" type="integrationtest">
/// An item moved from a document into a source file and back keeps every byte, whatever the
/// comments there (`//`, `///` with paired tags, `#`, `/* */`): also attributes tyr does not
/// know on the item, a field and a link, a link into another project written first, and a
/// field given twice; and in the source file they stand on the tags they were on.
/// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_into_source_and_back_keeps_every_part() {
    let link = format!("<tyr-link type=\"refines\" target=\"{B}\"");
    let parts = [
        (String::new(), format!("{KEY}{link}/>\n")),
        (
            " origin=\"a &lt; b\"".into(),
            format!(
                "<tyr-field name=\"key\" x-by=\"tool &amp; co\">A-1</tyr-field>\n{link} x-seen=\"1\" x-by=\"&quot;me&quot;\"/>\n"
            ),
        ),
        (
            " obsolete=\"false\"".into(),
            format!(
                "{KEY}<tyr-field name=\"note\">1</tyr-field>\n<tyr-field name=\"note\">2</tyr-field>\n{link} project=\"org/there\" x-seen=\"2\"/>\n{link}/>\n"
            ),
        ),
    ];
    for (attrs, nodes) in &parts {
        for (file, mark) in [
            ("x.rs", "// "),
            ("x.rsd", "/// "),
            ("x.py", "# "),
            ("x.c", " * "),
        ] {
            let (d, text) = project(attrs, nodes);
            let p = d.path();
            let r = tyr(p, &["move", "A-1", "--to", file]);
            assert_eq!(r.code, 0, "{file} {nodes}: {}", r.stderr);
            let there = read(p, file);
            for tag in nodes.lines() {
                let tag = match (mark, tag.strip_suffix("/>")) {
                    ("/// ", Some(open)) => format!("{open}></tyr-link>"),
                    _ => tag.to_string(),
                };
                assert!(there.contains(&format!("{mark}{tag}\n")), "{tag}\n{there}");
            }
            assert!(
                there.contains(&format!("type=\"req\"{attrs}>\n")),
                "{there}"
            );
            let r = tyr(p, &["move", "A-1", "--to", "a.md"]);
            assert_eq!(r.code, 0, "{file} {nodes}: {}", r.stderr);
            assert_eq!(read(p, "a.md"), text, "{file}");
        }
    }
    // From one source file to another.
    let (d, _) = project(&parts[1].0, &parts[1].1);
    for to in ["x.c", "x.py", "x.rs"] {
        assert_eq!(tyr(d.path(), &["move", "A-1", "--to", to]).code, 0);
        let there = read(d.path(), to);
        assert!(
            there.contains("x-seen=\"1\"") && there.contains("x-by=\"tool &amp; co\""),
            "{there}"
        );
    }
}

/// <tyr-item id="7015e270-a492-49a7-9722-40460cd9d36f" type="integrationtest">
/// A move into a source file that cannot hold a part of an item is refused and names it,
/// with every file as it was: a value of several lines in line comments, one with the
/// comment's end in it, a link without a target, a field without a name, and a field with
/// both a value and text. A `/* */` comment holds a value of several lines. Another cause is
/// not blamed on such a value, and a value with blanks around it moves.
/// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_names_what_the_file_cannot_hold() {
    let link = format!("<tyr-link type=\"refines\" target=\"{B}\"");
    let of_link = "of the `refines` link to 22222222";
    let cases = [
        (
            "",
            format!("{KEY}{link} x-note=\"a\nb\"/>\n"),
            "x.rs",
            format!("the attribute `x-note` {of_link} has several lines"),
        ),
        (
            "",
            format!("{KEY}{link} x-note=\"a */ b\"/>\n"),
            "x.c",
            format!("the attribute `x-note` {of_link} has `*/` in it"),
        ),
        (
            "",
            "<tyr-field name=\"key\" x-note=\"a\nb\">A-1</tyr-field>\n".into(),
            "x.py",
            "the attribute `x-note` of the field `key` has several lines".into(),
        ),
        (
            " origin=\"a\nb\"",
            KEY.into(),
            "x.rsd",
            "the attribute `origin` has several lines".into(),
        ),
        (
            "",
            format!("{KEY}<tyr-field name=\"more\">\nOne.\n\nTwo.\n</tyr-field>\n"),
            "x.rs",
            "the field `more` has several lines".into(),
        ),
        (
            "",
            format!("{KEY}<tyr-link type=\"refines\" x-to=\"later\"/>\n"),
            "x.rs",
            "a <tyr-link> without a type or a target (a.md:24)".into(),
        ),
        (
            "",
            format!("{KEY}<tyr-field>lost</tyr-field>\n"),
            "x.rs",
            "a <tyr-field> without a name (a.md:24)".into(),
        ),
        (
            "",
            format!("{KEY}<tyr-field name=\"note\" value=\"v\">lost</tyr-field>\n"),
            "x.c",
            "a <tyr-field> with both a value attribute and text (a.md:24)".into(),
        ),
    ];
    for (attrs, nodes, file, says) in &cases {
        let (d, text) = project(attrs, nodes);
        let r = tyr(d.path(), &["move", "A-1", "--to", file]);
        assert_ne!(r.code, 0, "{nodes}");
        assert!(
            r.stderr.contains("A-1 ") && r.stderr.contains(says.as_str()),
            "{says}\n{}",
            r.stderr
        );
        assert_eq!(read(d.path(), "a.md"), text, "{nodes}");
        assert!(!d.path().join(file).exists(), "{nodes}");
    }
    // Only what the comment there cannot hold is named: here the text, not the field before it.
    let (d, text) = project(
        "",
        &format!("{KEY}<tyr-field name=\"more\">\nOne.\n\nTwo.\n</tyr-field>\n"),
    );
    std::fs::write(d.path().join("a.md"), text.replace("Text.", "Any */ text.")).unwrap();
    let r = tyr(d.path(), &["move", "A-1", "--to", "x.c"]);
    assert!(r.stderr.contains("the text has `*/` in it"), "{}", r.stderr);
    let nodes = format!("{KEY}<tyr-field name=\"note\">a */ b</tyr-field>\n");
    let (d, text) = project("", &nodes);
    std::fs::write(
        d.path().join("a.md"),
        text.replace("Text.", "Text.\n\n<tyr-comment>x</tyr-comment>"),
    )
    .unwrap();
    let r = tyr(d.path(), &["move", "A-1", "--to", "x.rs"]);
    assert!(
        r.stderr.contains("`<tyr-comment>` is no tag"),
        "{}",
        r.stderr
    );
    // A value with blanks around it reads the same as text.
    let (d, _) = project(
        "",
        &format!("{KEY}<tyr-field name=\"note\" value=\" pad \"/>\n"),
    );
    let r = tyr(d.path(), &["move", "A-1", "--to", "x.rs"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    // A tag in a new item's text is refused with an attribute tyr does not know, too.
    let text = "Hello.\n\n<tyr-field name=\"note\" valeu=\"v\"/>";
    let r = tyr(d.path(), &["create", "req", "n.rs", "--text", text]);
    assert_ne!(r.code, 0, "{}", r.stdout);
    assert!(!d.path().join("n.rs").exists());
    let (d, text) = project(cases[0].0, &cases[0].1);
    assert_eq!(tyr(d.path(), &["move", "A-1", "--to", "x.c"]).code, 0);
    assert!(read(d.path(), "x.c").contains("x-note=\"a\nb\"/>\n"));
    assert_eq!(tyr(d.path(), &["move", "A-1", "--to", "a.md"]).code, 0);
    assert_eq!(read(d.path(), "a.md"), text);
}

/// <tyr-item id="7514013a-2b24-48f7-9d7b-1894537c273f" type="integrationtest">
/// Between documents an item, and a chapter with it, keeps the bytes of its tags: attributes
/// tyr does not know, a link without a target, and its fields and links in any order.
/// <tyr-link type="verifies" target="01465e13-d9c3-4287-9d8b-849f99aff2d4"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_between_documents_keeps_the_tags() {
    let nodes = format!(
        "<tyr-link target='{B}' x-seen=\"1\" type=\"refines\"/>\n{KEY}<tyr-link type=\"refines\"/>\n<tyr-field x-by=\"tool\" name=\"note\" value=\"v\"/>\n"
    );
    for args in [
        &["move", "A-1", "--to", "b.md"][..],
        &["doc", "a.md", "--move", "Chapter", "--to", "b.md"],
    ] {
        let (d, text) = project(" origin='x'", &nodes);
        // As a chapter, the item stands under a heading of its own.
        let text = text.replace(
            "```\n\n```xml tyr\n<tyr-item id=\"1",
            "```\n\n## Chapter\n\n```xml tyr\n<tyr-item id=\"1",
        );
        std::fs::write(d.path().join("a.md"), text.replace("## Title", "### Title")).unwrap();
        let r = tyr(d.path(), args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let there = read(d.path(), "b.md");
        assert!(
            there.contains(&nodes) && there.contains(" origin='x'>"),
            "{there}"
        );
        assert!(!read(d.path(), "a.md").contains("x-seen"));
    }
}

/// <tyr-item id="cd929ad9-3570-4cae-98a0-8c7f8538c5ef" type="integrationtest">
/// Two copies of an id that differ only in an attribute tyr does not know are said to
/// differ in it, so that neither is deleted as the same.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn copies_that_differ_in_an_unknown_attribute() {
    let (d, text) = project("", KEY);
    let says = || tyr(d.path(), &["check"]).stdout;
    std::fs::write(d.path().join("b.md"), &text).unwrap();
    let r = says();
    assert!(r.contains("duplicate-id") && !r.contains("differ"), "{r}");
    let other = text.replace("name=\"key\">A-1", "name=\"key\" x-by=\"tool\">A-1");
    std::fs::write(d.path().join("b.md"), other).unwrap();
    let r = says();
    assert!(
        r.contains(", and the two differ in an attribute tyr does not know"),
        "{r}"
    );
}

/// <tyr-item id="53d43f72-7dd8-4e45-bbe2-430df3612fdf" type="integrationtest">
/// Whichever way an item is moved, code between its tags is never taken along: next to
/// another item, above code, into a document, to another file, and as one of several, where
/// the first moves alone; each is refused with the line and the command that opens it, and
/// every file stays as it was. Without the code it moves, and a source file that holds nothing
/// then stays, empty, while a document goes.
/// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn a_move_never_takes_code_along() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let item = |id: &str, code: &str| {
        format!("/// <tyr-item id=\"{id}\" type=\"req\">\n/// Text.\n{code}/// </tyr-item>\n")
    };
    let files = [
        ("tyr-model.yaml", MODEL.to_string()),
        ("a.rs", item(A, "fn t() {}\n") + "fn u() {}\n"),
        ("b.rs", item(B, "") + "fn v() {}\n\nfn w() {}\n"),
        ("c.md", "# Doc\n".to_string()),
    ];
    for (f, text) in &files {
        std::fs::write(p.join(f), text).unwrap();
    }
    let why = "11111111 cannot be moved out of its comment: code stands between its tags, on line 3; edit a.rs:1-4 (`tyr edit 11111111`)";
    for args in [
        &["11111111", "--after", "22222222"][..],
        &["11111111", "--line", "6", "--to", "b.rs"],
        &["11111111", "--line", "4", "--to", "b.rs"],
        &["11111111", "--to", "b.rs"],
        &["11111111", "--to", "new.rs"],
        &["11111111", "--to", "c.md"],
        &["11111111", "--under", "Doc", "--to", "c.md"],
        &["22222222", "11111111", "--to", "new.rs"],
        &["-q", "type == \"req\"", "--to", "c.md"],
    ] {
        let r = tyr(p, &[&["move"], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(why), "{args:?}: {}", r.stderr);
        for (f, text) in &files {
            assert_eq!(read(p, f), *text, "{args:?}: {f}");
        }
        assert!(!p.join("new.rs").exists(), "{args:?}");
    }
    std::fs::write(p.join("a.rs"), item(A, "")).unwrap();
    let r = tyr(p, &["move", "11111111", "--to", "new.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("\na.rs is empty now; it stays\n"),
        "{}",
        r.stdout
    );
    assert_eq!(read(p, "a.rs"), "");
    let r = tyr(p, &["move", "11111111", "--to", "a.rs"]);
    assert!(r.stdout.contains("removed new.md"), "{}", r.stdout);
    assert!(!p.join("new.md").exists());
}

/// <tyr-item id="68f3a940-ca3e-4715-88cc-fab708a132b4" type="integrationtest">
/// `move` and `create` with a line of a C or C++ declaration of several lines put the item above
/// all of it, with a template's head and its attributes, whichever of its lines is given; one
/// that stood among its lines moves up, and one above it stays, nothing written. The answer
/// names the code by all of its lines.
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
/// </tyr-item>
#[test]
fn above_a_whole_declaration() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let both = "  - {name: c, comment: \"//\"}\n  - {name: cpp, comment: \"//\"}";
    let c = "  - {name: c, extensions: [c], syntax: c, comment: \"/*\"}";
    let model = MODEL.replace(c, both);
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let item = |indent: &str| {
        format!(
            "{indent}// <tyr-item id=\"{A}\" type=\"req\">\n{indent}// Text.\n{indent}// </tyr-item>\n"
        )
    };
    let c =
        "int first;\n\nstatic void\ntest_gnu_style(int a,\n               int b)\n{\n  a = b;\n}\n";
    let cpp = "int first;\n\ntemplate <typename T,\n          int N>\n[[nodiscard]]\nstatic int\ntest_gnu_style(T a)\n{\n  return N;\n}\n";
    for (file, code, body) in [("a.c", c, 7), ("a.cpp", cpp, 9)] {
        let lines: Vec<&str> = code.split_inclusive('\n').collect();
        let above = [&lines[..2].concat(), &item("")[..], &lines[2..].concat()].concat();
        let type_line = lines.iter().position(|l| l.starts_with("static")).unwrap();
        for n in (3..=lines.len()).filter(|n| *n != body) {
            std::fs::write(p.join(file), code).unwrap();
            std::fs::write(p.join("b.c"), item("")).unwrap();
            let line = n.to_string();
            let r = tyr(p, &["move", "11111111", "--line", &line, "--to", file]);
            assert_eq!(r.code, 0, "{line}: {}", r.stderr);
            assert_eq!(read(p, file), above, "{file}: line {n}");
            assert!(r.stdout.contains("above static "), "{}", r.stdout);
            assert!(r.stdout.contains("test_gnu_style"), "{}", r.stdout);
            let line = (n + 3).to_string();
            let r = tyr(p, &["move", "11111111", "--line", &line]);
            assert!(r.stdout.contains("nothing written"), "{}", r.stdout);
            std::fs::remove_file(p.join("b.c")).unwrap();

            std::fs::write(p.join(file), code).unwrap();
            let args = [
                "create",
                "req",
                file,
                "--line",
                &n.to_string(),
                "--title",
                "T",
            ];
            let r = tyr(p, &args);
            assert_eq!(r.code, 0, "{line}: {}", r.stderr);
            let said = format!("{file}:3, above `static ");
            assert!(r.stdout.contains(&said), "{}", r.stdout);
        }
        // Between its type and its name, as an older tyr put it.
        let among = [
            &lines[..=type_line].concat(),
            &item("")[..],
            &lines[type_line + 1..].concat(),
        ]
        .concat();
        std::fs::write(p.join(file), among).unwrap();
        let line = (type_line + 5).to_string();
        let r = tyr(p, &["move", "11111111", "--line", &line]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(read(p, file), above);
        std::fs::remove_file(p.join(file)).unwrap();
    }
}

/// <tyr-item id="5d6700ee-b639-4c59-9080-507eaa865d1a" type="integrationtest">
/// Where it is not known what a line of C or C++ belongs to, no item goes there without a word:
/// a line whose declaration starts inside an `#if` that has ended is refused with the line to
/// give, which is taken; a macro right above the code that may be a part of it is named in the
/// answer, and a line below it moves the item above it. Nor does one go behind a `\\` that takes a
/// line on to the next, in C or in Python: a macro's lines stay together.
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
/// </tyr-item>
#[test]
fn a_place_that_is_not_sure() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(p.join("tyr-model.yaml"), MODEL).unwrap();
    let make =
        |file: &str, line: &str| tyr(p, &["create", "req", file, "--line", line, "--title", "T"]);
    let c = "#ifdef FAST\nstatic\n#endif\nint a(void);\n\nEXPORT(int)\nstatic b(void);\n\n#define C(x) \\\n  f(x)\n";
    let write = || std::fs::write(p.join("a.c"), c).unwrap();
    write();
    let r = make("a.c", "4");
    assert_eq!(r.code, 2, "{}", r.stdout);
    let said = "line 4 of a.c goes on with code that starts on line 2, inside an `#if` that ends before it, so tyr cannot tell where all of it starts; give line 2";
    assert!(r.stderr.contains(said), "{}", r.stderr);
    assert_eq!(read(p, "a.c"), c);
    assert_eq!(make("a.c", "2").code, 0);

    write();
    let r = make("a.c", "7");
    let said = "  `EXPORT(int)` on line 6 may be a part of `static b`; the item stands between them: if it is one, move the item above line 6\n";
    assert!(r.stdout.contains(said), "{}", r.stdout);
    let id = r.stdout.split_whitespace().next().unwrap();
    let r = tyr(p, &["move", id, "--line", "6"]);
    assert!(r.stdout.contains("above EXPORT(int)"), "{}", r.stdout);
    let r = tyr(p, &["move", id, "--line", "12", "--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert!(v["note"].as_str().unwrap().contains("`EXPORT(int)`"), "{v}");

    write();
    assert_eq!(make("a.c", "10").code, 0);
    let text = read(p, "a.c");
    assert!(text.ends_with("*/\n#define C(x) \\\n  f(x)\n"), "{text}");
    let py = "a = 1 + \\\n    2\n";
    std::fs::write(p.join("a.py"), py).unwrap();
    let r = make("a.py", "2");
    assert_eq!(r.code, 2, "{}", r.stdout);
    let said = "line 2 of a.py goes on from the line above it, which ends in \\";
    assert!(r.stderr.contains(said), "{}", r.stderr);
    assert_eq!(read(p, "a.py"), py);
    // One in a comment takes no line on.
    std::fs::write(p.join("b.py"), "a = 1  # in C:\\dir\\\nb = 2\n").unwrap();
    let r = make("b.py", "2");
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// <tyr-item id="c926df4c-2c9c-41a1-b608-7cb71f0e9cbb" type="integrationtest">
/// `move --line N --expected-line CODE` moves the item only where line N still reads as CODE, its
/// indentation aside: other code there is a conflict that names both and where CODE is now, and
/// nothing is written. Without a line of code it is refused.
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
/// </tyr-item>
#[test]
fn move_to_a_line_as_it_was_read() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let item = format!("// <tyr-item id=\"{A}\" type=\"req\">\n// Text.\n// </tyr-item>\n");
    let to = "fn new() {}\nmod m {\n    fn b() {}\n}\n";
    let files = [
        ("tyr-model.yaml", MODEL),
        ("a.rs", &item),
        ("b.rs", to),
        ("c.md", "# Doc\n"),
    ];
    for (f, text) in files {
        std::fs::write(p.join(f), text).unwrap();
    }
    let go = |line: &str| {
        let at = ["--line", line, "--expected-line", "fn b() {}"];
        tyr(
            p,
            &[&["move", "11111111", "--to", "b.rs"], &at[..]].concat(),
        )
    };
    let r = go("1");
    assert_ne!(r.code, 0);
    let said = "line 1 of b.rs changed since it was read: it holds `fn new() {}` now, not `fn b() {}`, which is on line 3 now";
    assert!(r.stderr.contains(said), "{}", r.stderr);
    for (f, text) in files {
        assert_eq!(read(p, f), text);
    }
    let r = go("3");
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "b.rs").starts_with("fn new() {}\nmod m {\n    // <tyr-item"));
    for args in [
        &["--to", "b.rs"][..],
        &["--to", "c.md", "--under", "Doc", "--line", "1"],
    ] {
        let r = tyr(
            p,
            &[&["move", "11111111", "--expected-line", "x"], args].concat(),
        );
        assert_eq!(r.code, 2, "{}", r.stdout);
    }
}
