//! Edits of source files whose code stands between two tags: none may change it.

use super::*;

const T: &str = "11111111-1111-4111-8111-111111111111";
const U: &str = "22222222-2222-4222-8222-222222222222";
const R: &str = "33333333-3333-4333-8333-333333333333";

const MODEL: &str = r##"version: 1
files:
  - {name: markdown}
  - {name: rust}
  - {name: c}
  - {name: python, extensions: [py], syntax: python}
  - {name: yaml, extensions: [yml], syntax: yaml}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true, show: true}
  - name: test
    fields:
      - {name: key, type: string, unique: true, show: true}
      - {name: status, type: string}
      - {name: note, type: text}
links:
  - {name: verifies, from: test, to: req}
"##;

/// A project with the document `a.md`, holding SW-1, and the files given.
fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let req =
        format!("<tyr-item id=\"{R}\" type=\"req\" key=\"SW-1\">\n```\n\n# Pump\n\n```xml tyr\n");
    let req = format!("```xml tyr\n{req}</tyr-item>\n```\n");
    let all = [("tyr-model.yaml", MODEL), ("a.md", &req)];
    for (f, text) in all.iter().chain(files) {
        std::fs::write(d.path().join(f), text).unwrap();
    }
    d
}

/// The item `id` with `key` and the lines `inner` in the comments of `file`; the line `CODE`
/// stands outside them, as code of that language.
fn item(file: &str, id: &str, key: &str, inner: &str) -> String {
    let (line, code) = match file.rsplit('.').next().unwrap() {
        "rs" => ("///", "fn t() {}"),
        "py" => ("#", "def t(): pass"),
        "yml" => ("#", "t: 1"),
        _ if file.starts_with("block") => ("", "int t;"),
        _ => ("//", "int t;"),
    };
    let text =
        format!("<tyr-item id=\"{id}\" type=\"test\" key=\"{key}\">\nTests.\n{inner}\n</tyr-item>");
    let mut out = String::new();
    let mut open = false;
    for l in text.lines() {
        out += &match (l, line, open) {
            ("CODE", "", true) => format!(" */\n{code}\n"),
            ("CODE", ..) => format!("{code}\n"),
            (_, "", false) => format!("/**\n * {l}\n"),
            (_, "", true) => format!(" * {l}\n"),
            _ => format!("{line} {l}\n"),
        };
        open = l != "CODE";
    }
    if line.is_empty() {
        out += " */\n";
    }
    out
}

/// <tyr-item id="5b0b7c3f-3a6b-4f0c-9a54-0e2f8f5d7c11" type="integrationtest">
/// In Rust, C, Python and YAML, in line and in block comments, code between the tags of a link,
/// a field, a reference and a query is never lost: `unlink`, `set` of the field to another value
/// and to none, and `set` of the key that the reference in another file names are refused with
/// the file, the line, what to do and the command that opens the item, and leave every file as
/// it was. `check --fix` leaves the file, says so and why, and repairs another. With the closing
/// tag above the code each is made, and the code stays.
/// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
/// </tyr-item>
#[test]
fn code_between_two_tags_stays() {
    let link = format!("<tyr-link type=\"verifies\" target=\"{R}\">\nCODE\n</tyr-link>");
    let field = "<tyr-field name=\"note\">\na\nCODE\nb\n</tyr-field>";
    let reference = "See <tyr-ref target=\"SW-1\">\nCODE\nold</tyr-ref>.";
    let query = "<tyr-list>\n<tyr-query q=\"type == 'req'\">\nCODE\n</tyr-query>\n</tyr-list>";
    let cases: [(&str, usize, &[&str]); 6] = [
        (&link, 4, &["unlink", "T-1", "SW-1"]),
        (field, 5, &["set", "T-1", "note="]),
        (field, 5, &["set", "T-1", "note=x"]),
        (reference, 4, &["set", "SW-1", "key=SW-2"]),
        (reference, 4, &["check", "--fix"]),
        (query, 5, &["check", "--fix"]),
    ];
    let other = item(
        "z.rs",
        U,
        "U-1",
        "See <tyr-ref target=\"SW-1\">old</tyr-ref>.",
    );
    for file in ["a.rs", "a.c", "block.c", "a.py", "a.yml"] {
        for (inner, line, args) in &cases {
            let text = item(file, T, "T-1", inner);
            let d = project(&[(file, &text), ("z.rs", &other)]);
            let p = d.path();
            let req = read(p, "a.md");
            let r = tyr(p, args);
            let what = format!("{file} {args:?}: {}{}", r.stdout, r.stderr);
            // The marks that open and close the comment above the code.
            let line = if file == "block.c" { line + 2 } else { *line };
            let why = format!(
                "{file}:{line} holds code between two tags, which this would change; \
                 put the closing tag above the code first (`tyr edit T-1`)"
            );
            assert_eq!(read(p, file), text, "{what}");
            assert_eq!(read(p, "a.md"), req, "{what}");
            if args[0] == "check" {
                let note = format!("note: not fixed: {why}\n");
                assert!(r.stdout.contains(&note), "{what}");
                assert!(r.stdout.contains("z.rs: rewrote 1 reference"), "{what}");
            } else {
                assert_eq!(r.code, 2, "{what}");
                assert!(r.stderr.contains(&why), "{what}");
                assert_eq!(read(p, "z.rs"), other, "{what}");
            }

            // The code below the closing tag of the node.
            let mut inner: Vec<&str> = inner.lines().filter(|l| *l != "CODE").collect();
            inner.push("CODE");
            let inner = inner.join("\n").replace("SW-1\">\nold", "SW-1\">old");
            let text = item(file, T, "T-1", &inner);
            std::fs::write(p.join(file), &text).unwrap();
            let r = tyr(p, args);
            let what = format!("{file} {args:?}: {}{}", r.stdout, r.stderr);
            assert_eq!(r.code, 0, "{what}");
            assert!(!r.stdout.contains("not fixed"), "{what}");
            let now = read(p, file);
            assert_ne!(now, text, "{what}");
            let code = |t: &str| {
                let outside = |l: &&str| !["/", "#", " *"].iter().any(|c| l.starts_with(c));
                t.lines()
                    .filter(outside)
                    .map(String::from)
                    .collect::<Vec<_>>()
            };
            assert_eq!(code(&now), code(&text), "{what}");
        }
    }
}

/// <tyr-item id="e2a4f6b8-1c3d-4e5f-8a7b-9c0d1e2f3a4b" type="integrationtest">
/// Edits that leave the code between the tags of an item's link as it is are made: a field, a
/// mark as obsolete, an item after it. A text that ends its block comment, also in a new file, or
/// opens one in it is refused: other text would be code. Where each line is a comment of its own,
/// a new text is written so.
/// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
/// </tyr-item>
#[test]
fn edits_beside_code_between_tags() {
    let link = format!("<tyr-link type=\"verifies\" target=\"{R}\">\nCODE\n</tyr-link>");
    let d = project(&[("a.rs", &item("a.rs", T, "T-1", &link))]);
    let p = d.path();
    for args in [
        &["set", "T-1", "status=done"][..],
        &["obsolete", "T-1"],
        &[
            "create", "test", "--after", "T-1", "--title", "New", "-f", "key=N-1",
        ],
    ] {
        let was = read(p, "a.rs");
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let now = read(p, "a.rs");
        assert_ne!(now, was, "{args:?}");
        assert_eq!(now.matches("\nfn t() {}\n").count(), 1, "{args:?}: {now}");
    }

    let text = item("block.c", T, "B-1", "More.");
    let d = project(&[("block.c", &text)]);
    let r = tyr(d.path(), &["set", "B-1", "--text", "a */ int x; /* b"]);
    let why = "the text holds `*/`, which would end its comment in block.c";
    assert!(
        r.code == 2 && r.stderr.contains(why),
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert_eq!(read(d.path(), "block.c"), text);

    // The same in a new file, whose first comment it would end.
    let model = MODEL.replace("{name: c}", "{name: c, comment: \"/*\"}");
    std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
    let args = [
        "create",
        "test",
        "n.c",
        "--title",
        "N",
        "--text",
        "a */ int x; /* b",
    ];
    let r = tyr(d.path(), &args);
    assert!(
        r.code == 2
            && r.stderr
                .contains("holds `*/`, which would end its comment in n.c"),
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert!(!d.path().join("n.c").exists());

    // One that opens a comment inside Rust's, which nest: the code below would be in it.
    let id = format!("<tyr-item id=\"{T}\" type=\"test\" key=\"T-1\">");
    let text = format!("/* {id}\n   Tests.\n   </tyr-item> */\nfn a() {{}}\n");
    let d = project(&[("a.rs", &text)]);
    let r = tyr(d.path(), &["set", "T-1", "--text", "Reads src/*.rs."]);
    let why = "the text holds `/*`, which opens a comment in its comment that nothing ends in a.rs";
    assert!(
        r.code == 2 && r.stderr.contains(why),
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert_eq!(read(d.path(), "a.rs"), text);

    // Each line a comment of its own: a new text is written so too.
    for file in ["a.rs", "a.c"] {
        let text =
            format!("/** {id} */\n/** T. */\n/** Plain. */\n/** </tyr-item> */\nfn a() {{}}\n");
        let d = project(&[(file, &text)]);
        let r = tyr(d.path(), &["set", "T-1", "--text", "New.\nMore."]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let now = read(d.path(), file);
        assert!(
            now.contains("New. */\n/** More. */\n/** </tyr-item> */\nfn a() {}\n"),
            "{now}"
        );
    }
}

/// <tyr-item id="84211837-48df-4664-8c50-095e2ec5ba37" type="integrationtest">
/// A text, title, field or link's text that holds what ends the comment it goes into is
/// refused before anything is written, naming the mark, wherever it is written: by `create` at
/// the end, after an item, at a line and in a documentation comment, by `set` and by `move`;
/// also where it would open another comment behind it. In Rust, whose comments nest, a `/*`
/// without its end is refused, and one with it taken. In line comments both are text.
/// <tyr-link type="verifies" target="28846a8a-9079-4b73-976c-826d5c0618af"></tyr-link>
/// </tyr-item>
#[test]
fn a_text_never_ends_its_comment() {
    let block = item(
        "block.c",
        T,
        "T-1",
        &format!("<tyr-link type=\"verifies\" target=\"{R}\"></tyr-link>"),
    );
    let c = format!("{block}int t;\n\n/** Doc. */\nint d;\n");
    let rs = "/** Doc. */\nfn d() {}\n";
    let line = item("line.c", U, "T-2", "");
    let files = [("block.c", c.as_str()), ("a.rs", rs), ("line.c", &line)];
    let d = project(&files);
    let p = d.path();
    let mark =
        "holds `*/`, which would end its comment in block.c; leave it out, or put a space in it";
    let create = ["create", "test", "block.c", "--title"];
    let line_d = (c.lines().position(|l| l == "int d;").unwrap() + 1).to_string();
    let all = |a: &[&'static str], b: &[&str]| -> Vec<String> {
        a.iter().chain(b).map(|s| s.to_string()).collect()
    };
    for (args, what) in [
        (all(&create, &["A */ b"]), "the item's text"),
        (all(&create, &["A */ int x; /* b"]), "the item's text"),
        (all(&create, &["A */ /* b"]), "the item's text"),
        (
            all(&create, &["A */ b", "--after", "T-1"]),
            "the item's text",
        ),
        (
            all(&create, &["A */ b", "--line", &line_d]),
            "the item's text",
        ),
        (
            all(&create, &["A", "-f", "status=a */ b"]),
            "the field `status`",
        ),
        (all(&["set", "T-1", "--text"], &["A */ b"]), "the text"),
        (all(&["set", "T-1", "--text"], &["A */ /* b"]), "the text"),
        (all(&["set", "T-1", "--title"], &["A */ b"]), "the title"),
        (
            all(&["set", "T-1", "--replace"], &["Tests", "--with", "*/"]),
            "the text",
        ),
        (
            all(&["set", "T-1"], &["status=a */ /* b"]),
            "the field `status`",
        ),
        (
            all(&["set", "T-1"], &["note=a */ /* b"]),
            "the field `note`",
        ),
    ] {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = tyr(p, &args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        let said = format!("{what} {mark}");
        assert!(r.stderr.contains(&said), "{args:?}: {}", r.stderr);
        assert_eq!(read(p, "block.c"), c, "{args:?}");
    }
    let rust = |title: &str| {
        tyr(
            p,
            &["create", "test", "a.rs", "--line", "2", "--title", title],
        )
    };
    let r = rust("A /* b");
    assert_eq!(r.code, 2, "{}", r.stdout);
    let said = "the item's text holds `/*`, which opens a comment in its comment that nothing ends";
    assert!(r.stderr.contains(said), "{}", r.stderr);
    assert_eq!(read(p, "a.rs"), rs);
    let r = rust("A /* b */ c");
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["set", "T-2", "--text", "A */ b /* c"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["move", "T-2", "--to", "block.c"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("has `*/` in it"), "{}", r.stderr);
    assert_eq!(read(p, "block.c"), c);
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// <tyr-item id="3e1a1963-3c47-480d-9373-2669904d0ade" type="integrationtest">
/// A `/*` in an item's text, such as `/dev/*`, or in a string above it opens no comment: in a
/// documentation comment the tags written behind it are paired, `check` reports one that is not
/// and `--fix` pairs it, and in a plain comment they stay as they are.
/// <tyr-link type="verifies" target="574e53ed-e40e-4856-9f02-9eca58442892"></tyr-link>
/// </tyr-item>
#[test]
fn a_comment_starts_where_it_opens() {
    let doc = format!(
        "const char *s = \"/* \";\n/**\n * <tyr-item id=\"{T}\" type=\"test\" key=\"T-1\">\n * Reads /dev/* there.\n * </tyr-item>\n */\nint t;\n"
    );
    let plain = doc
        .replace("/**\n", "/*\n")
        .replace(T, U)
        .replace("T-1", "T-2");
    let plain = plain.replace("/dev/*", "/dev/** and /**");
    let d = project(&[("a.c", &doc), ("b.c", &plain)]);
    let p = d.path();
    let r = tyr(p, &["link", "T-1", "verifies", "SW-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let paired = read(p, "a.c");
    assert!(paired.contains("></tyr-link>\n"), "{paired}");
    std::fs::write(p.join("a.c"), paired.replace("></tyr-link>", "/>")).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("a.c:5:4: warning[self-closing-tag]"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert_eq!(read(p, "a.c"), paired);
    let r = tyr(p, &["link", "T-2", "verifies", "SW-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, "b.c");
    assert!(
        text.contains("\"/>\n") && !text.contains("</tyr-link>"),
        "{text}"
    );
    assert!(!tyr(p, &["check"]).stdout.contains("self-closing-tag"));
}

/// <tyr-item id="d63b746e-819c-4110-bde2-46cc22b3bab8" type="integrationtest">
/// Where each line of an item is a comment of its own (`/** … */`), `check --fix` writes the rows
/// of a query and of a table below their tag, under the text, so that the item reads as it did;
/// a second run changes nothing.
/// <tyr-link type="verifies" target="574e53ed-e40e-4856-9f02-9eca58442892"></tyr-link>
/// </tyr-item>
#[test]
fn rows_where_each_line_is_a_comment() {
    let item = |id: &str, tag: &str| {
        format!(
            "/** <tyr-item id=\"{id}\" type=\"test\"> */\n/** Tests. */\n/** {tag} */\n/** </tyr-item> */\nint t;\n"
        )
    };
    let query = "<tyr-query q='type == \"req\"'></tyr-query>";
    let list = item(T, &format!("<tyr-list>{query}</tyr-list>"));
    let table = item(
        U,
        &format!("<tyr-table columns=\"key\">{query}</tyr-table>"),
    );
    let d = project(&[("a.c", &list), ("b.c", &table)]);
    let p = d.path();
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    let (a, b) = (read(p, "a.c"), read(p, "b.c"));
    assert!(
        a.contains("\n *  - SW-1: Pump\n *  </tyr-query></tyr-list> */\n"),
        "{a}"
    );
    assert!(b.contains("\n *  SW-1\n"), "{b}");
    assert_eq!(tyr(p, &["check", "--fix", "--strict"]).code, 0);
    assert_eq!((read(p, "a.c"), read(p, "b.c")), (a, b));
}
