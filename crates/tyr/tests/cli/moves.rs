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
