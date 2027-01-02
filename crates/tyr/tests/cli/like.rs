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
        "  not taken: serial (unique), status (outside a review), stage (a status is never taken), ",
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
    // Not in its random id.
    let new = new.split_once(" type=").unwrap().1;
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
        &[
            &["--like", "R-1", "--title", "A", "--text", "B."],
            &typed[..],
        ]
        .concat(),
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

/// The project of [`MODEL`] with the text of R-1 being `text`.
fn with_text(text: &str) -> tempfile::TempDir {
    let d = project("");
    let was = read(d.path(), "reqs.md");
    let now = was.replacen("The pump shall stop.", text, 1);
    write_file(d.path(), "reqs.md", &now);
    // The links of the tests are reviewed, but T-3 is not.
    ok(d.path(), &["review", "T-1", "T-2", "--to", "R-1"]);
    d
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d21" type="integrationtest">
/// A split puts the piece into a new item like the original and takes it out of the original,
/// which keeps its tags, status and place. The links of its tests, reviewed before, are suspect,
/// and the answer counts them and names their review; `coverage` misses the new item's test. A
/// heading that starts the piece is the title. The place of the new item is told as it is
/// after the original above it got shorter; `under` alone names a heading of the original's file.
/// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
/// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
/// </tyr-item>
#[test]
fn a_piece_split_off_leaves_the_tests_to_review() {
    let text = "The pump shall stop. It shall\nwarn before.\n\n- It logs.\n- It rests.";
    let d = with_text(text);
    let p = d.path();
    let was = read(p, "reqs.md");
    let args = ["create", "--like", "R-1", "--title", "Warn"];
    let out = ok(
        p,
        &[&args[..], &["--prose", "It shall\nwarn before."]].concat(),
    );
    assert!(out.starts_with("created R-3 after R-1, reqs.md:"), "{out}");
    let says = "  R-1 no longer has this text: 3 links to it need a review: `tyr review --list --to R-1`\n";
    assert!(out.contains(says), "{out}");
    let now = read(p, "reqs.md");
    let shorter = was.replacen("stop. It shall\nwarn before.\n", "stop.\n", 1);
    assert!(
        now.starts_with(
            shorter
                .split("<tyr-item id=\"00000011")
                .next()
                .unwrap()
                .trim_end()
        )
    );
    assert_eq!(now.matches("warn before.").count(), 1);
    assert!(ok(p, &["show", "R-3"]).contains("It shall\n    warn before."));
    let list = ok(p, &["review", "--list", "--to", "R-1"]);
    for t in ["T-1", "T-2", "T-3"] {
        assert!(list.contains(t), "{t}: {list}");
    }
    let cov = tyr(p, &["coverage"]).stdout;
    assert!(cov.contains("R-3"), "{cov}");

    // An entry given without its marker, under a heading of the same file further down.
    let more = read(p, "reqs.md") + "\n## Later\n\nWords.\n";
    write_file(p, "reqs.md", &more);
    let args = [
        "--like", "R-1", "--title", "Log", "--prose", "It logs.", "--under", "Later",
    ];
    let v = made(p, &args);
    let lines: Vec<String> = read(p, "reqs.md").lines().map(str::to_string).collect();
    let at = v["place"]["line"].as_u64().unwrap() as usize;
    assert_eq!(lines[at - 1], "## Later", "{v}");
    let at = v["line"].as_u64().unwrap() as usize;
    assert!(lines[at - 1].contains(v["id"].as_str().unwrap()), "{v}");
    assert_eq!(v["like"]["split"]["to_review"], 3, "{v}");
    let left = v["like"]["split"]["text"].as_str().unwrap();
    assert_eq!(left, "### Stop\n\nThe pump shall stop.\n\n- It rests.");

    // Into a new document.
    let args = [
        "req",
        "new/more.md",
        "--like",
        "R-1",
        "--title",
        "Rest",
        "--prose",
        "- It rests.",
    ];
    assert_eq!(made(p, &args)["file"], "new/more.md");
    assert!(read(p, "new/more.md").contains("- It rests."));
    assert!(!read(p, "reqs.md").contains("It rests."));

    let d = with_text("It stops.\n\n#### Warn early\n\nIt warns.");
    let v = made(
        d.path(),
        &["--like", "R-1", "--prose", "#### Warn early\n\nIt warns."],
    );
    let shown = ok(d.path(), &["show", v["key"].as_str().unwrap()]);
    assert!(
        shown.contains("### Warn early\n    \n    It warns."),
        "{shown}"
    );
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d22" type="integrationtest">
/// A split that is refused leaves both files as they were: a piece that is not there, is in a
/// field, stands twice or cuts something; no title, or two; an original that changed since it was
/// read; a field that has to be given, a new file the model does not allow and a line without
/// code, which are found only once the item is made; a footnote left in the other file.
/// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
/// </tyr-item>
#[test]
fn a_refused_split_changes_no_file() {
    let d = with_text("It stops. It warns[^1]. It stops.\n\n[^1]: By light.");
    let p = d.path();
    write_file(p, "t.rs", "fn a() {}\n\n");
    let files = || ["reqs.md", "tests.md", "goals.md", "t.rs"].map(|f| read(p, f));
    let was = files();
    let hash = "0000000000000000";
    let warns = "It warns[^1].";
    let both = "It warns[^1]. It stops.\n\n[^1]: By light.";
    for (args, says) in [
        (
            &["--title", "X", "--prose", "It blinks."][..],
            "not in the text of R-1",
        ),
        (
            &["--title", "X", "--prose", "Second."],
            "in field 'why' of R-1",
        ),
        (
            &["--title", "X", "--prose", "It stops."],
            "occurs 2 times in R-1",
        ),
        (&["--title", "X", "--prose", "It war"], "inside a word"),
        (&["--prose", warns], "give `--title`"),
        (&["--title", "X", "--prose", "### Stop"], "holds the title"),
        (
            &["--title", "X", "--prose", warns, "--expected", hash],
            "changed",
        ),
        (
            &["--title", "X", "--prose", warns, "-f", "prio=odd"],
            "prio",
        ),
        (
            &["--title", "X", "--prose", warns, "--under", "Nowhere"],
            "Nowhere",
        ),
        (
            &["req", "other.md", "--title", "X", "--prose", warns],
            "[^1]",
        ),
        (
            &[
                "req", "t.rs", "--line", "2", "--title", "X", "--prose", both,
            ],
            "line 2",
        ),
    ] {
        let r = tyr(p, &[&["create", "--like", "R-1"], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
        assert_eq!(files(), was, "{args:?}");
        assert!(!p.join("other.md").exists(), "{args:?}");
    }
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d23" type="integrationtest">
/// A piece of an item in a comment goes to a document or above other code: the comment, its
/// markers and the code below stay, with both line ends, and the items whose links are not
/// reviewed are named, to be read again.
/// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
/// </tyr-item>
#[test]
fn a_piece_of_a_comment_is_split_off() {
    for nl in ["\n", "\r\n"] {
        let d = project("");
        let p = d.path();
        let source = format!(
            "/// <tyr-item id=\"{}\" type=\"req\" key=\"R-7\">\n/// Stops.\n///\n/// It is loud.\n///\n/// It is quick.\n/// </tyr-item>\nfn stop() {{}}\n\nfn loud() {{}}\n",
            id(50)
        )
        .replace('\n', nl);
        write_file(p, "t.rs", &source);
        ok(p, &["link", "R-2", "relates", "R-7"]);
        let args = [
            "--like",
            "R-7",
            "--title",
            "Is loud.",
            "--prose",
            "It is loud.",
        ];
        let v = made(p, &[&args[..], &["--line", "10"]].concat());
        assert_eq!(v["code_below"], "fn loud", "{v}");
        assert_eq!(v["like"]["split"]["read_again"][0]["key"], "R-2", "{v}");
        let now = read(p, "t.rs");
        let left = source.replacen(&format!("/// It is loud.{nl}///{nl}"), "", 1);
        let upto = left.find("fn loud").unwrap();
        assert!(now.starts_with(&left[..upto]), "{now}");
        assert!(now.ends_with(&format!("fn loud() {{}}{nl}")), "{now}");
        assert_eq!(now.matches("It is loud.").count(), 1, "{now}");
        assert_eq!(now.contains("\r\n"), nl == "\r\n");
        assert_eq!(now.replace("\r\n", "").contains('\n'), nl == "\n");
    }
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d41" type="integrationtest">
/// `+=` on a field that is not taken names the values that the new item has not. In a list the
/// lines are those of the file as it is in the end. An item that would come between the original
/// and the items below its title says so, with a command that puts it after them.
/// <tyr-link type="verifies" target="cd9361b6-be87-4132-b775-186cc5e12726"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_like_another_says_what_it_displaces() {
    let d = project("");
    let p = d.path();
    let model = MODEL.replace("multiple: true}", "multiple: true, suspect: false}");
    write_file(p, "tyr-model.yaml", &model);
    let v = made(p, &["--like", "R-1", "--title", "A", "-f", "parts+=c"]);
    let parts = ("parts".to_string(), "not_reviewed".to_string());
    assert!(left(&v).contains(&parts), "{v}");
    assert!(ok(p, &["show", "R-3"]).contains("c"));

    let list = r#"[{"like": "R-2", "title": "B"}, {"like": "R-1", "title": "C"}]"#;
    let r = tyr_stdin(p, &["create", "--from", "-", "--format", "json"], list);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let doc = read(p, "reqs.md");
    let lines: Vec<&str> = doc.lines().collect();
    for made in r.json()["created"].as_array().unwrap() {
        let at = made["line"].as_u64().unwrap() as usize;
        assert!(
            lines[at - 1].contains(made["id"].as_str().unwrap()),
            "{made}"
        );
    }

    let deeper = read(p, "reqs.md") + &item(99, "type=\"req\" key=\"R-9\"", "Sub", "S.", "");
    write_file(p, "reqs.md", &deeper.replace("### Sub", "#### Sub"));
    let v = made(p, &["--like", "R-4", "--title", "D"]);
    let key = v["key"].as_str().unwrap();
    let note = v["place"]["note"].as_str().unwrap();
    let command = format!("tyr move {key} --after R-9");
    assert!(
        note.starts_with("R-9 below it stood under R-4") && note.contains(&command),
        "{v}"
    );
    ok(p, &["move", key, "--after", "R-9"]);
    let doc = read(p, "reqs.md");
    assert!(doc.find("#### Sub") < doc.find("### D\n"), "{doc}");
}

/// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c821" type="integrationtest">
/// The full stop after a piece stands at the word before it, without a space, and one in the
/// middle of the text keeps its spaces; with `--text` the new item gets those words, and the
/// answer names what is in neither text now. A lead-in left without its list is named too.
/// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_leaves_no_loose_ends() {
    let d = with_text("It turns on the lamp and logs the heat. It stops when:\n\n- one,\n- two.");
    let p = d.path();
    let args = [
        "create",
        "--like",
        "R-1",
        "--title",
        "Log",
        "--prose",
        "and logs the heat",
        "--text",
        "The pump shall log the heat.",
    ];
    let out = ok(p, &args);
    assert!(
        out.contains("  in neither text now: \"and logs\"\n"),
        "{out}"
    );
    assert!(read(p, "reqs.md").contains("It turns on the lamp. It stops when:"));
    let shown = ok(p, &["show", "R-3"]);
    assert!(shown.contains("The pump shall log the heat."), "{shown}");
    assert!(!out.contains("still says"), "{out}");

    let args = [
        "create",
        "--like",
        "R-1",
        "--title",
        "Rest",
        "--prose",
        "- one,\n- two.",
    ];
    let out = ok(p, &args);
    let says = "  R-1 still says \"It stops when:\", and the list after it is gone\n";
    assert!(out.contains(says), "{out}");
    assert!(!out.contains("in neither"), "{out}");
}

/// <tyr-item id="60f8aaf4-3929-457d-a892-9e8f4f077852" type="integrationtest">
/// A piece split off with `create` takes the reviews off the original's own links: the answer
/// counts them, names the list of them and how to remove one, and says which links to tests the
/// new item has none of; `impact` and `diff` then say that the review was removed. An item
/// without a reviewed link gets no such line.
/// <tyr-link type="verifies" target="d0b3ff00-c7c1-432a-b813-518bc46a605e"></tyr-link>
/// <tyr-link type="verifies" target="0ab54cb5-bb3d-419e-897c-f14c35471888"></tyr-link>
/// </tyr-item>
#[test]
fn a_piece_split_off_leaves_the_own_links_to_review() {
    let d = with_text("It stops. It warns.");
    let p = d.path();
    ok(p, &["review", "R-1", "--to", "G-1"]);
    let was = read(p, "reqs.md");
    let seen = was.split("reviewed=").nth(1).unwrap();
    let seen = format!(" reviewed={}", &seen[..seen[1..].find('"').unwrap() + 2]);
    let git = git(p, &["init", "-q"]) && git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "A"]);
    let args = ["create", "--like", "R-1", "--title", "Warn"];
    let out = ok(p, &[&args[..], &["--prose", "It warns."]].concat());
    let says = concat!(
        "  R-1's own links were judged with its old text, 1 needs a review: `tyr review R-1 --list`\n",
        "    one that no longer fits: `tyr unlink R-1 refines G-1`\n",
        "  R-3 has no shown_by link; R-1 has 1\n",
    );
    assert!(out.contains(says), "{out}");
    let now = read(p, "reqs.md");
    let shorter = was.replacen(" It warns.", "", 1).replace(&seen, "");
    let old = shorter.split("<tyr-item id=\"00000011").next().unwrap();
    assert!(now.starts_with(old.trim_end()), "{now}");
    assert!(ok(p, &["review", "--list", "R-1"]).contains("G-1"));
    if git {
        let m = std::fs::read_to_string(p.join("tyr-model.yaml")).unwrap();
        write_file(p, "tyr-model.yaml", &format!("vcs: git\n{m}"));
        let impact = tyr(p, &["impact"]).stdout;
        assert!(impact.contains("(review removed, text)"), "{impact}");
        let diff = tyr(p, &["diff", "R-1"]).stdout;
        let line = diff.lines().find(|l| l.contains("refines → G-1")).unwrap();
        assert!(line.ends_with("(review removed)"), "{diff}");
    }
    ok(p, &["unlink", "R-1", "refines", "G-1"]);

    let args = [
        "create", "--like", "R-2", "--title", "Far", "--prose", "pump",
    ];
    let out = tyr(p, &args).stdout;
    assert!(
        !out.contains("own links") && !out.contains("shown_by"),
        "{out}"
    );
}
