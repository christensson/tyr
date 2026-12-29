//! `tyr create --like`: an item with the type, fields and links upstream of another, and a
//! piece split off its text (ADR 0064).

use super::*;

/// The id of item `n`.
fn id(n: usize) -> String {
    format!("{n:08x}-0000-4000-8000-0000000000aa")
}

/// A `tyr-item` with `attrs`, a heading `title`, `text` and `links`.
fn item(n: usize, attrs: &str, title: &str, text: &str, links: &str) -> String {
    format!(
        "<tyr-item id=\"{}\" {attrs}>\n\n### {title}\n\n{text}\n\n{links}</tyr-item>\n\n",
        id(n)
    )
}

fn link(ty: &str, n: usize) -> String {
    format!("<tyr-link type=\"{ty}\" target=\"{}\"/>\n", id(n))
}

/// A model with a field for each reason to take one or not: requirements `req` (`R-n`), their
/// parents `goal` (`G-n`), tests `test` (`T-n`) that `verifies` them, reviewed.
const MODEL: &str = r#"id: demo/app
files:
  - {name: markdown, tags: hidden}
  - {name: rust}
items:
  - name: goal
    fields: [{name: key, type: string, unique: true}]
  - name: req
    fields:
      - {name: key, type: string, unique: true, required: true}
      - {name: serial, type: string, unique: true}
      - {name: prio, type: {type: enum, values: [high, low]}}
      - {name: parts, type: string, multiple: true}
      - {name: status, type: {type: enum, values: [draft, approved]}, suspect: false}
      - {name: stage, type: {type: enum, values: [open, closed], done: [closed]}}
      - {name: method, type: string}
      - {name: how, derive: "{method}"}
      - {name: why, type: text}
      - {name: waiver, type: string}
  - name: test
    fields: [{name: key, type: string, unique: true}]
links:
  - {name: refines, from: req, to: goal, review: true}
  - {name: relates, from: req, to: req}
  - {name: shown_by, from: req, to: test, direction: down}
  - name: verifies
    from: test
    to: req
    review: true
    require_incoming:
      severity: error
      except:
        - {items: 'how == "analysis"', reason: shown by analysis}
        - {items: 'has(fields.waiver)', reason: waived}
"#;

/// The project of [`MODEL`]: G-1 (1), G-2 (2) and the obsolete G-3 (3); R-1 (16) with a value
/// in every field, `extra` among its attributes; and the tests T-1 to T-3 (32 to 34) of R-1.
fn project(extra: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    write_file(d.path(), "tyr-model.yaml", MODEL);
    let goals = item(1, "type=\"goal\" key=\"G-1\"", "Safe", "It is safe.", "")
        + &item(2, "type=\"goal\" key=\"G-2\"", "Fast", "It is fast.", "")
        + &item(
            3,
            "type=\"goal\" key=\"G-3\" obsolete=\"true\"",
            "Old",
            "It was.",
            "",
        );
    write_file(d.path(), "goals.md", &goals);
    let reviewed = link("refines", 1).replace("/>", " reviewed=\"v2:sha256:0011223344556677\"/>");
    let links = [
        reviewed,
        link("refines", 3),
        link("refines", 77),
        link("shown_by", 32),
        link("relates", 16),
    ];
    let attrs = format!(
        "type=\"req\" key=\"R-1\" serial=\"17\" prio=\"high\" parts=\"a, b\" \
         status=\"approved\" stage=\"closed\"{extra}"
    );
    let long = "<tyr-field name=\"why\">\nFirst.\nSecond.\n</tyr-field>\n".to_string();
    let r1 = item(
        16,
        &attrs,
        "Stop",
        "The pump shall stop.",
        &(long + &links.concat()),
    );
    let last = item(
        17,
        "type=\"req\" key=\"R-2\"",
        "Go",
        "The pump shall go.",
        "",
    );
    write_file(d.path(), "reqs.md", &(r1 + &last));
    let tests: String = (1..=3)
        .map(|n| {
            let attrs = format!("type=\"test\" key=\"T-{n}\"");
            item(
                31 + n,
                &attrs,
                "Test",
                "It is tested.",
                &link("verifies", 16),
            )
        })
        .collect();
    write_file(d.path(), "tests.md", &tests);
    d
}

fn ok(p: &std::path::Path, args: &[&str]) -> String {
    let r = tyr(p, args);
    assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
    r.stdout
}

fn made(p: &std::path::Path, args: &[&str]) -> Value {
    let args = [&["create", "--format", "json"], args].concat();
    serde_json::from_str(&ok(p, &args)).unwrap()
}

/// The names of what was left out, each with the reason.
fn left(v: &Value) -> Vec<(String, String)> {
    (v["like"]["left_out"].as_array().unwrap().iter())
        .map(|l| {
            let text = |k: &str| l[k].as_str().unwrap().to_string();
            (text("name"), text("why"))
        })
        .collect()
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d01" type="integrationtest">
/// An item like another gets its type, short values and the link upstream, without a fingerprint,
/// right after it, and no more: the answer names each value and link taken, and each left out
/// with the reason (unique, long, outside a review, decided, downstream, obsolete, gone, to
/// itself, unknown), and the tests of the original with the commands that point one. The
/// original and its tests stay as they were.
/// <tyr-link type="verifies" target="cd9361b6-be87-4132-b775-186cc5e12726"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_like_another_names_what_it_took() {
    let d = project(" colour=\"red\"");
    let p = d.path();
    let (reqs, tests) = (read(p, "reqs.md"), read(p, "tests.md"));
    let out = ok(p, &["create", "--like", "R-1", "--title", "Stop early"]);
    let says = concat!(
        "  as R-1: parts=a, b, prio=high, refines → G-1 (to review)\n",
        "  not taken: serial (unique), status (outside a review), stage (says it is decided), ",
        "colour (not known), why (long text), refines → G-3 (obsolete), ",
        "refines → 0000004d (not found), shown_by → T-1 (downstream), relates → R-1 (to itself)\n",
        "  3 items link to R-1, none to R-3: T-1, T-2, T-3\n",
        "    one that belongs to R-3: `tyr link T-1 R-3 --instead-of R-1`; ",
        "to both: `tyr link T-1 verifies R-3 --unreviewed`\n",
    );
    assert!(out.starts_with("created R-3 after R-1, reqs.md:"), "{out}");
    assert!(out.contains(says), "{out}");
    assert!(out.contains("(`tyr review R-3 --to G-1`)"), "{out}");
    assert_eq!(read(p, "tests.md"), tests);

    // Between the two items that were there, and nothing else changed.
    let now = read(p, "reqs.md");
    let at = reqs.find("<tyr-item id=\"00000011").unwrap();
    assert!(now.starts_with(reqs[..at].trim_end()), "{now}");
    assert!(now.ends_with(&reqs[at..]), "{now}");
    let new = &now[reqs[..at].trim_end().len()..now.len() - reqs[at..].len()];
    assert!(new.contains(&link("refines", 1)), "{new}");
    assert_eq!(new.matches("<tyr-link").count(), 1, "{new}");
    assert!(new.contains("### Stop early"), "{new}");
    for no in [
        "reviewed", "approved", "closed", "17", "red", "First", "obsolete",
    ] {
        assert!(!new.contains(no), "{no}: {new}");
    }

    // The commands of the answer do what they say.
    ok(p, &["link", "T-1", "R-3", "--instead-of", "R-1"]);
    ok(p, &["link", "T-2", "verifies", "R-3", "--unreviewed"]);
    let list = ok(p, &["review", "--list", "--to", "R-3"]);
    assert!(list.contains("T-1") && list.contains("T-2"), "{list}");
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d02" type="integrationtest">
/// The new item is missing its test for `coverage`, also when the original has tests, when it is
/// excused by a value, and when it is excused by one that a derived field is computed from:
/// what the exception reads is left out, and taken where it excuses nothing. Where the call
/// itself gives such a value the item is excused, and the answer says by which exception.
/// <tyr-link type="verifies" target="cd9361b6-be87-4132-b775-186cc5e12726"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_like_another_is_not_excused_by_it() {
    let missing = |p: &std::path::Path| {
        let r = tyr(p, &["coverage"]).stdout;
        r.lines().any(|l| l.contains("R-3"))
    };
    for (extra, field) in [
        ("", None),
        (" method=\"analysis\"", Some("method")),
        (" waiver=\"by the board\"", Some("waiver")),
    ] {
        let d = project(extra);
        let p = d.path();
        let v = made(p, &["--like", "R-1", "--title", "Stop early"]);
        let why = |n: &str| left(&v).into_iter().find(|(f, _)| f == n).map(|(_, w)| w);
        if let Some(f) = field {
            assert_eq!(why(f).as_deref(), Some("excuses"), "{v}");
        }
        assert!(v["like"]["excused"].is_null(), "{v}");
        assert!(missing(p), "{extra}: {}", tyr(p, &["coverage"]).stdout);
    }
    let d = project(" method=\"test\"");
    let p = d.path();
    let v = made(p, &["--like", "R-1", "--title", "Stop early"]);
    assert_eq!(v["like"]["fields"]["method"], "test", "{v}");
    assert!(missing(p));

    let d = project("");
    let p = d.path();
    let args = ["--like", "R-1", "--title", "Early", "-f", "waiver=yes"];
    let out = ok(p, &[&["create"], &args[..]].concat());
    let says = "R-3 needs no 'verifies' link to it: waived: is that so for R-3 too?";
    assert!(out.contains(says), "{out}");
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d03" type="integrationtest">
/// What is typed wins over what is taken: a value, `NAME=` for none, `+=` onto the values
/// taken, a link in place of those of its type, `LINKTYPE=` for none. The answer counts none
/// of these as taken or left out.
/// <tyr-link type="verifies" target="cd9361b6-be87-4132-b775-186cc5e12726"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_typed_wins_over_the_item_it_is_like() {
    let d = project("");
    let p = d.path();
    let typed = [
        "-f",
        "prio=low",
        "-f",
        "status=draft",
        "-f",
        "parts+=c",
        "-f",
        "serial=18",
        "-l",
        "refines=G-2",
    ];
    let v = made(
        p,
        &[&["--like", "R-1", "--title", "A"], &typed[..]].concat(),
    );
    assert!(
        v["like"]["fields"].is_null() && v["like"]["links"].is_null(),
        "{v}"
    );
    let names: Vec<String> = left(&v).into_iter().map(|(n, _)| n).collect();
    assert_eq!(
        names,
        ["stage", "why", "shown_by → T-1", "relates → R-1"],
        "{v}"
    );
    let shown = ok(p, &["show", "R-3"]);
    for has in ["low", "draft", "a, b, c", "18", "refines → G-2"] {
        assert!(shown.contains(has), "{has}: {shown}");
    }
    assert!(!shown.contains("G-1"), "{shown}");
    // The link typed records what was read, as without `--like`.
    assert!(
        !tyr(p, &["review", "--list", "--to", "G-2"])
            .stdout
            .contains("R-3")
    );

    let v = made(
        p,
        &[
            "--like", "R-1", "--title", "B", "-f", "prio=", "-l", "refines=",
        ],
    );
    assert!(v["like"]["fields"]["prio"].is_null(), "{v}");
    assert!(v["like"]["links"].is_null(), "{v}");
    let shown = ok(p, &["show", "R-4"]);
    assert!(
        !shown.contains("prio") && !shown.contains("refines"),
        "{shown}"
    );
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d04" type="integrationtest">
/// Refused, with every file as it was: another type than the original's; a required field
/// that is not taken, with the reason; an original in a source file without a place, and one
/// that is not there. In a source file the place
/// given is used, and `line` alone means the original's file.
/// <tyr-link type="verifies" target="cd9361b6-be87-4132-b775-186cc5e12726"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_like_another_that_is_refused() {
    let d = project("");
    let p = d.path();
    let source = format!(
        "/// <tyr-item id=\"{}\" type=\"test\" key=\"T-9\">\n/// Stops.\n/// <tyr-link type=\"verifies\" target=\"{}\"></tyr-link>\n/// </tyr-item>\n#[test]\nfn stops() {{}}\n\n#[test]\nfn early() {{}}\n",
        id(48),
        id(16)
    );
    write_file(p, "t.rs", &source);
    let was = [read(p, "reqs.md"), read(p, "t.rs")];
    for (args, says) in [
        (
            &["test", "--like", "R-1"][..],
            "R-1 is a req, not a test: an item like it has its type",
        ),
        (&["--like", "R-9"], "no item matches 'R-9'"),
        (&["--like", "T-9"], "T-9 is in a source file"),
    ] {
        let r = tyr(p, &[&["create", "--title", "X"], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    }
    let needed = MODEL.replace("suspect: false}", "suspect: false, required: true}");
    write_file(p, "tyr-model.yaml", &needed);
    let r = tyr(p, &["create", "--like", "R-1", "--title", "X"]);
    let says = "status (enum [draft, approved]; not taken from R-1: outside a review); give them";
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains(says), "{}", r.stderr);
    assert_eq!([read(p, "reqs.md"), read(p, "t.rs")], was);

    let v = made(
        p,
        &["--like", "T-9", "--line", "8", "--title", "Stops early."],
    );
    assert_eq!(v["code_below"], "fn early", "{v}");
    let t = read(p, "t.rs");
    assert!(
        t.starts_with(source.split("#[test]\nfn early").next().unwrap()),
        "{t}"
    );
    assert!(!t.contains("reviewed="), "{t}");
    assert_eq!(v["like"]["links"][0]["to"]["key"], "R-1", "{v}");
}
