//! Every write: what it reports after, refusals, moves and deletions, and one at a time.

use super::*;

/// <tyr-item id="32dbcc8f-155b-4069-b9f9-e5e7c384129b" type="integrationtest">
/// `tyr obsolete` retires an item and reports who still links to it; list, trace, info
/// and completion leave it out unless asked; show still shows it.
/// <tyr-link type="verifies" target="d13da0f9-f315-45e6-a2a5-2762294f361f"></tyr-link>
/// <tyr-link type="verifies" target="2e31cd7e-ae7d-4611-a839-17b1d2e86df4"></tyr-link>
/// </tyr-item>
#[test]
fn obsolete_hidden_by_default() {
    let d = example();
    let p = d.path();
    let j = tyr(p, &["obsolete", "SW-BRK-2", "--format", "json"]).json();
    assert_eq!(j["obsolete"], true);
    assert_eq!(j["changed"], true);
    assert_eq!(j["linked_from"][0]["file"], "tests/test_light.py");
    assert_eq!(j["item"]["obsolete"], true);

    let keys = |args: &[&str]| -> Vec<String> {
        let mut a = vec!["list", "--format", "json"];
        a.extend_from_slice(args);
        tyr(p, &a).json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["key"].as_str().map(str::to_string))
            .collect()
    };
    assert_eq!(keys(&["-t", "sw_req"]), ["SW-BRK-1"]);
    assert_eq!(
        keys(&["-t", "sw_req", "--obsolete"]),
        ["SW-BRK-1", "SW-BRK-2"]
    );
    assert_eq!(keys(&["-q", "obsolete"]), ["SW-BRK-2"]);
    assert_eq!(
        keys(&["-q", "!obsolete && type == \"sw_req\""]),
        ["SW-BRK-1"]
    );
    let r = tyr(p, &["list", "--obsolete", "-t", "sw_req"]);
    assert!(
        r.stdout.contains("(obsolete) Brake light output"),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["trace", "SYS-BRK-2", "--down"]);
    assert!(!r.stdout.contains("SW-BRK-2 53f01fb8"), "{}", r.stdout);
    let r = tyr(p, &["trace", "SYS-BRK-2", "--down", "--obsolete"]);
    assert!(
        r.stdout
            .contains("SW-BRK-2 53f01fb8 sw_req  Brake light output (obsolete)"),
        "{}",
        r.stdout
    );

    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(
        (j["items"].as_u64(), j["obsolete"].as_u64()),
        (Some(7), Some(1))
    );
    assert_eq!(j["items_by_type"]["sw_req"], 1);
    assert!(
        tyr(p, &["info"])
            .stdout
            .contains("and 1 obsolete, not counted")
    );

    let r = tyr(p, &["show", "SW-BRK-2"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("(obsolete)"), "{}", r.stdout);

    assert_eq!(complete(p, &["tyr", "show", "SW-BRK"]), ["SW-BRK-1"]);
    assert_eq!(
        complete(p, &["tyr", "obsolete", "--undo", "SW-BRK"]),
        ["SW-BRK-1", "SW-BRK-2"]
    );

    let r = tyr(p, &["obsolete", "SW-BRK-2", "--undo"]);
    assert!(
        r.stdout.starts_with("active again: SW-BRK-2"),
        "{}",
        r.stdout
    );
    assert_eq!(keys(&["-t", "sw_req"]), ["SW-BRK-1", "SW-BRK-2"]);
}

/// <tyr-item id="feb828c3-1e4f-4126-a294-c97fcf72a7c1" type="integrationtest">
/// Obsolete items are still checked (their keys stay taken), but neither need nor give
/// coverage, and links to them are warnings; an invalid obsolete value and a field named
/// obsolete are refused.
/// <tyr-link type="verifies" target="de0600a2-4ff6-4b3f-927d-0d7d8b1db422"></tyr-link>
/// <tyr-link type="verifies" target="d13da0f9-f315-45e6-a2a5-2762294f361f"></tyr-link>
/// </tyr-item>
#[test]
fn obsolete_items_still_checked() {
    let d = example();
    let p = d.path();
    // A link to an obsolete item is a warning and does not count for required links.
    assert_eq!(tyr(p, &["obsolete", "SYS-BRK-2"]).code, 0);
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout
            .contains("warning[link-to-obsolete]: SW-BRK-2: 'refines' link to SYS-BRK-2"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("error[missing-outgoing-link]"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["obsolete", "SYS-BRK-2", "--undo"]).code, 0);

    // Links from an obsolete test do not cover a requirement.
    assert_eq!(tyr(p, &["obsolete", "4a31d54d"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[missing-incoming-link]"),
        "{}",
        r.stdout
    );
    let s = tyr(p, &["info"]).stdout;
    assert!(
        s.contains("needs a verifies link from test: 3/4 (75%)"),
        "{s}"
    );
    assert_eq!(tyr(p, &["obsolete", "4a31d54d", "--undo"]).code, 0);

    // An obsolete item needs no links, but its key stays taken.
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "Old",
            "-f",
            "key=SW-BRK-#",
            "-f",
            "asil=A",
        ],
    );
    assert!(r.stdout.contains("created SW-BRK-3 "), "{}", r.stdout);
    assert_eq!(tyr(p, &["check"]).code, 1);
    assert_eq!(tyr(p, &["obsolete", "SW-BRK-3"]).code, 0);
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "New",
            "-f",
            "key=SW-BRK-3",
            "-f",
            "asil=A",
        ],
    );
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("SW-BRK-3"), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "--title",
            "New",
            "-f",
            "key=SW-BRK-#",
            "-f",
            "asil=A",
        ],
    );
    assert!(r.stdout.contains("SW-BRK-4"), "{}", r.stdout);

    // Invalid values and a field named obsolete.
    let t = read(p, "requirements/software/brake-sw.md")
        .replace("obsolete=\"true\"", "obsolete=\"yes\"");
    std::fs::write(p.join("requirements/software/brake-sw.md"), t).unwrap();
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("error[invalid-obsolete]"), "{}", r.stdout);
    let m = read(p, "tyr-model.yaml").replace(
        "      - {name: latency_ms",
        "      - {name: obsolete, type: string}\n      - {name: latency_ms",
    );
    std::fs::write(p.join("tyr-model.yaml"), m).unwrap();
    let r = tyr(p, &["check"]);
    assert!(r.stderr.contains("the name is reserved"), "{}", r.stderr);
}

/// <tyr-item id="68a5074f-8975-4a62-987b-810f251c85d7" type="integrationtest">
/// Every write says what it changed in `check`'s report about the items it touched, as
/// `check` prints it: `create` a missing required link (not the missing incoming one; a
/// batch once all are written), `link` and `unlink` for both ends, `set` the links to the
/// item that turned suspect (the exact `tyr review` for one) and text out of date; what was
/// reported before the write, and a write that changed nothing, report none. `set` takes
/// `-f NAME=VALUE` as `create` does, `--title` with `--text` for the text below the title,
/// and `unlink` names a missing target as written.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn writes_report_the_check() {
    let d = example();
    let p = d.path();
    let new = "requirements/software/new.md";
    let missing = "error[missing-outgoing-link]: needs at least one outgoing 'refines' link to \
         sys_req (`tyr link SW-BRK-3 refines TARGET`)";
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            new,
            "--title",
            "Ramp",
            "--text",
            "The software shall ramp.",
            "-f",
            "key=SW-BRK-3",
            "-f",
            "asil=B",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.json()["findings"], json!([missing]));

    // Both ends: the link fixes SW-BRK-3, unlinking the only test of it breaks SW-BRK-3.
    let r = tyr(p, &["link", "SW-BRK-3", "refines", "SYS-BRK-1"]);
    assert!(
        !r.stdout.contains("missing") && !r.stdout.contains("error"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["link", "SW-BRK-3", "refines", "SYS-BRK-1"]);
    assert!(
        r.stdout.starts_with("already linked") && r.stdout.lines().count() == 2,
        "{}",
        r.stdout
    );
    let r = tyr(p, &["unlink", "SW-BRK-3", "SYS-BRK-1"]);
    assert!(
        r.stdout.contains(&format!("\n  {missing}\n")),
        "{}",
        r.stdout
    );
    // A batch: what each has once all are written; the test then unlinked leaves SW-BRK-4
    // without one, which is reported at that end.
    let batch = json!([
        {"type": "sw_req", "file": new, "title": "Hold", "text": "The software shall hold.", "fields": {"key": "SW-BRK-4", "asil": "B"}, "link": ["SYS-BRK-1"]},
        {"type": "test", "file": "tests/hold_test.py", "title": "Hold test", "link": ["SW-BRK-4"]}
    ]);
    let r = tyr_stdin(
        p,
        &["create", "sw_req", "--from", "-", "--format", "json"],
        &batch.to_string(),
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["created"][0]["findings"], json!(null), "{j}");
    assert_eq!(j["created"][1]["findings"], json!(null), "{j}");
    let test = j["created"][1]["id"].as_str().unwrap().to_string();
    let r = tyr(p, &["unlink", &test, "SW-BRK-4"]);
    assert!(
        r.stdout.contains("\n  error[missing-incoming-link]: needs at least one incoming 'verifies' link from test\n"),
        "{}",
        r.stdout
    );

    // `set`: the links to the item that turned suspect, and text out of date elsewhere.
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-1",
            "--title",
            "Brake when the pedal is pressed",
            "--text",
            "The brake controller shall apply the brakes.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("title: Brake on pedal press → Brake when the pedal is pressed"),
        "{}",
        r.stdout
    );
    assert!(read(p, "requirements/system/brake.md").contains(
        "### Brake when the pedal is pressed\n\nThe brake controller shall apply the brakes.\n"
    ));
    assert!(
        r.stdout.contains("warning[suspect-link]: ")
            && r.stdout
                .contains(" links to SYS-BRK-1 are suspect now, from ")
            && r.stdout.contains("(`tyr review --list`)"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains("  warning[stale-ref]: 1 reference is out of date (`tyr check --fix`)\n"),
        "{}",
        r.stdout
    );
    // Already reported: not again.
    let r = tyr(
        p,
        &["set", "SYS-BRK-1", "--replace", "apply", "--with", "engage"],
    );
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);
    let r = tyr(p, &["set", "SW-BRK-1", "-f", "status=review"]);
    assert!(
        r.stdout.contains("status: approved → review") && !r.stdout.contains("suspect"),
        "{}",
        r.stdout
    );
    let r = tyr(
        p,
        &["set", "SW-BRK-1", "-f", "status=review", "--format", "json"],
    );
    assert_eq!(r.json()["findings"], json!(null));
    // One suspect link: the command that confirms it.
    let r = tyr(
        p,
        &[
            "set",
            "SW-BRK-1",
            "--replace",
            "within 10 ms",
            "--with",
            "in 10 ms",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let list = tyr(p, &["review", "--list", "--format", "json"]).json();
    let from = list["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["target"]["key"] == "SW-BRK-1")
        .map(|l| l["item"]["short_id"].as_str().unwrap().to_string())
        .unwrap();
    assert!(r.stdout.contains(&format!("warning[suspect-link]: the link from {from} to SW-BRK-1 is suspect now (`tyr review {from} --to SW-BRK-1` once it is checked)")), "{}", r.stdout);

    // A missing target is named as written.
    let file = p.join(new);
    let text = std::fs::read_to_string(&file).unwrap();
    let at = text.find("</tyr-item>").unwrap();
    std::fs::write(
        &file,
        format!(
            "{}<tyr-link type=\"refines\" target=\"SYS-BRK-99\"/>\n{}",
            &text[..at],
            &text[at..]
        ),
    )
    .unwrap();
    let j = tyr(p, &["unlink", "SW-BRK-3", "SYS-BRK-99", "--format", "json"]).json();
    assert_eq!(j["to"]["short_id"], "SYS-BRK-99", "{j}");
}

/// <tyr-item id="fbfe00fa-17d8-4600-81ae-5bc92f10fc9c" type="integrationtest">
/// `tyr move` puts items next to another item or at the end of a file, several in the
/// order given, keeping their ids, links and fingerprints, removes a file left empty, moves
/// an item between source files in the destination's style, and refuses a destination
/// the item type forbids with every file left as it was.
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn move_items() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let sw = "requirements/software/brake-sw.md";
    let original = read(p, sw);
    let clean = |p: &std::path::Path| {
        let out = tyr(p, &["check"]).stdout;
        assert!(out.contains("0 errors, 0 warnings"), "{out}");
    };

    // In the same file.
    let out = ok(&["move", "SW-BRK-2", "--before", "SW-BRK-1"]);
    assert!(
        out.starts_with("moved SW-BRK-2 before SW-BRK-1, requirements/software/brake-sw.md:4\n"),
        "{out}"
    );
    let t = read(p, sw);
    assert!(
        t.find("SW-BRK-2").unwrap() < t.find("SW-BRK-1").unwrap(),
        "{t}"
    );
    clean(p);
    // Two items to a new file, in the order given; back again, and the file is gone.
    ok(&[
        "move",
        "SW-BRK-1",
        "224333b9",
        "--to",
        "requirements/software/more.md",
    ]);
    let more = read(p, "requirements/software/more.md");
    assert!(more.find("SW-BRK-1").unwrap() < more.find("Sensor filtering").unwrap());
    assert!(!read(p, sw).contains("SW-BRK-1"));
    let out = ok(&["move", "SW-BRK-1", "224333b9", "--after", "SW-BRK-2"]);
    assert!(
        out.contains("removed requirements/software/more.md"),
        "{out}"
    );
    assert!(!p.join("requirements/software/more.md").exists());
    ok(&["move", "SW-BRK-1", "--before", "SW-BRK-2"]);
    // Byte for byte as before: so the reviewed links to them are still current.
    assert_eq!(read(p, sw), original);
    clean(p);

    // Between source files, written in the destination's comment style.
    ok(&["move", "4a31d54d", "--after", "a40ea637"]);
    assert!(!read(p, "tests/test_light.py").contains("tyr-item"));
    let rs = read(p, "src/lib.rs");
    assert!(
        rs.contains("The brake light output follows the actuator command."),
        "{rs}"
    );
    assert_eq!(rs.matches("<tyr-item").count(), 2, "{rs}");
    clean(p);

    // Refused: a type's paths, before an item in a source file, an item next to itself.
    let before = read(p, sw);
    for (args, says) in [
        (
            &["move", "SW-BRK-1", "--to", "requirements/system/x.md"][..],
            "may not be in requirements/system/x.md",
        ),
        (
            &["move", "SW-BRK-1", "--to", "src/x.rs"][..],
            "may not be in rust files",
        ),
        (
            &["move", "4a31d54d", "--before", "a40ea637"][..],
            "goes `--after` another, above the code on a `--line`",
        ),
        (
            &["move", "SW-BRK-1", "--after", "SW-BRK-1"][..],
            "next to itself",
        ),
    ] {
        let r = tyr(p, args);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    }
    assert_eq!(read(p, sw), before);
    assert!(!p.join("requirements/system/x.md").exists());
    assert!(!p.join("src/x.rs").exists());
}

/// <tyr-item id="31ffc5fb-3b1c-4862-b096-838f7cb22dea" type="integrationtest">
/// `tyr move ITEM --line N` puts a test's comment above the function on that line, of its
/// own file or of `--to`: above the attributes, indented, joined to the comment there, the
/// next items after it; the answer names the code. The line is the file's before the move, also
/// below the item. Where it is already, nothing is written. A comment, a blank line, a
/// Markdown document, a missing file and no `--line` beside `--after` are refused, and the
/// file stays.
/// <tyr-link type="verifies" target="e7274b8c-bb5f-4751-8e58-9398475599e0"></tyr-link>
/// </tyr-item>
#[test]
fn move_above_code() {
    let d = example();
    let p = d.path();
    let item = |k: u8, title: &str| {
        format!(
            "/// <tyr-item id=\"{0}{0}{0}{0}-0000-4000-8000-000000000001\" type=\"test\">\n/// {title}\n/// </tyr-item>\n",
            format!("{k}{k}")
        )
    };
    let text = format!(
        "{}#[test]\nfn a() {{}}\n\nmod m {{\n    #[test]\n    #[ignore]\n    fn plain() {{}}\n}}\n\n{}#[test]\nfn b() {{}}\n",
        item(1, "Horn"),
        item(2, "Lamp"),
    );
    let file = "tests/moves.rs";
    std::fs::write(p.join(file), &text).unwrap();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let line = |code: &str| {
        let t = read(p, file);
        (t.lines().position(|l| l.trim() == code).unwrap() + 1).to_string()
    };
    // Down, though the item stands above the line.
    let out = ok(&["move", "11111111", "--line", &line("fn plain() {}")]);
    assert_eq!(out, "moved 11111111 above fn plain, tests/moves.rs:5\n");
    let own = item(1, "Horn");
    let indented: String = own.lines().map(|l| format!("    {l}\n")).collect();
    let moved =
        (text.replace(&own, "")).replace("    #[test]\n", &format!("{indented}    #[test]\n"));
    assert_eq!(read(p, file), moved);
    // By its attribute's line it is the same place.
    let out = ok(&["move", "11111111", "--line", &line("#[ignore]")]);
    assert_eq!(out, "11111111 is already above fn plain; nothing written\n");
    let out = ok(&[
        "move",
        "11111111",
        "--to",
        file,
        "--line",
        &line("fn a() {}"),
    ]);
    assert_eq!(out, "moved 11111111 above fn a, tests/moves.rs:1\n");
    assert_eq!(read(p, file), text);
    // Two from two places, the second after the first; it stands there already.
    let out = ok(&[
        "move",
        "22222222",
        "11111111",
        "--line",
        &line("fn plain() {}"),
    ]);
    assert_eq!(
        out,
        "moved 22222222 above fn plain, tests/moves.rs:5\nmoved 11111111 after 22222222, above fn plain, tests/moves.rs:9\n"
    );
    let out = ok(&["move", "11111111", "--line", &line("fn plain() {}")]);
    assert!(out.ends_with("; nothing written\n"), "{out}");
    ok(&["move", "22222222", "--line", &line("fn b() {}")]);
    ok(&["move", "11111111", "--line", &line("fn a() {}")]);
    assert_eq!(read(p, file), text);

    let sw = "requirements/software/brake-sw.md";
    for (args, says) in [
        (
            &["--line", "2"][..],
            "line 2 of tests/moves.rs is in a comment",
        ),
        (&["--line", "6"], "line 6 of tests/moves.rs is blank"),
        (
            &["--line", "99"],
            "line 99 is past the end of tests/moves.rs",
        ),
        (
            &["--line", "1", "--to", sw],
            "in a Markdown document it goes with `--under`",
        ),
        (
            &["--line", "1", "--to", "tests/none.rs"],
            "tests/none.rs does not exist",
        ),
        (
            &["--line", "5", "--after", "22222222"],
            "cannot be used with",
        ),
    ] {
        let r = tyr(p, &[&["move", "11111111"], args].concat());
        assert_ne!(r.code, 0, "{args:?}");
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    }
    assert_eq!(read(p, file), text);
}

/// <tyr-item id="67429c63-ab3c-4df8-9734-0a6559fd80e1" type="integrationtest">
/// An item moved in a Markdown document and back leaves every byte as it was, with LF and
/// CRLF: past an item in a list's entry, or one closed right above text or another item,
/// to the end of a document that ends with a heading and a blank line, and from above three
/// blank lines, at the top of the document or under a heading. Text that stood apart is not
/// joined.
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn moved_there_and_back() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(p.join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let item = |k: u8| {
        format!(
            "<tyr-item id=\"{0}{0}{0}{0}-0000-4000-8000-000000000001\" type=\"req\">\n### Item {k}\n</tyr-item>\n",
            format!("{k}{k}")
        )
    };
    let (one, two) = (item(1), item(2));
    let nested: String = two.lines().map(|l| format!("  {l}\n")).collect();
    let (a, b) = ("11111111", "22222222");
    let top = format!("# R\n\n## A\n\n{one}\n");
    for (text, there, back) in [
        (
            format!("{top}## B\n\n- a list\n{nested}- more\n"),
            &["--after", b][..],
            &["--under", "A"][..],
        ),
        (
            format!("{top}## B\n\n{two}Text.\n"),
            &["--after", b],
            &["--under", "A"],
        ),
        (
            format!("{top}## B\n\n{two}{}", item(3)),
            &["--after", b],
            &["--under", "A"],
        ),
        (
            format!("{top}## B\n\n"),
            &["--under", "B"],
            &["--under", "A"],
        ),
        (
            format!("{top}## B\n\n"),
            &["--to", "r.md"],
            &["--under", "A"],
        ),
        (
            format!("{one}\n\n\n{two}\nText.\n"),
            &["--after", b],
            &["--before", b],
        ),
        (
            format!("# R\n\n{one}\n\n\n## A\n\n{two}"),
            &["--after", b],
            &["--under", "R"],
        ),
    ] {
        for text in [text.clone(), text.replace('\n', "\r\n")] {
            std::fs::write(p.join("r.md"), &text).unwrap();
            for (args, same) in [(there, false), (back, true)] {
                let r = tyr(p, &[&["move", a], args].concat());
                assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
                assert_eq!(
                    read(p, "r.md") == text,
                    same,
                    "{args:?}: {:?}",
                    read(p, "r.md")
                );
            }
        }
    }
    // Between two paragraphs the blank line stays.
    std::fs::write(
        p.join("r.md"),
        format!("# R\n\nAbove.\n\n{one}Below.\n\n## A\n"),
    )
    .unwrap();
    assert_eq!(tyr(p, &["move", a, "--under", "A"]).code, 0);
    assert!(read(p, "r.md").starts_with("# R\n\nAbove.\n\nBelow.\n"));
}

/// <tyr-item id="6d76ff95-9897-4d13-adc6-699163fc6398" type="integrationtest">
/// Items that share a tag block (one closed and the next opened in it, or both whole in
/// it) move one by one: each gets blocks of its own, every other byte is kept, also of
/// the item moved next to, below a heading further down, with CRLF, a longer fence and the
/// document's tag in the block, or a byte order mark before it; a new item goes next to
/// one of them too, and a comment beside a lone item goes with it. Tags sharing a line and
/// a block left open are refused, saying what to do.
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[test]
fn moves_items_out_of_a_shared_tag_block() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/shared.md";
    let open = |n: usize| {
        format!(
            "<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-SHR-{n}\" asil=\"B\">"
        )
    };
    let block = |tags: &str| format!("```xml tyr\n{tags}\n```\n");
    let part = |n: usize| {
        format!(
            "{}\n### Item {n}\n\nText {n}.\n\n{}",
            block(&open(n)),
            block("</tyr-item>")
        )
    };
    let end = "</tyr-item>";
    // One, two and three share the blocks between them.
    let shared = format!(
        "# Doc\n\n{}\n### Item 1\n\nText 1.\n\n{}\n### Item 2\n\nText 2.\n\n{}\n### Item 3\n\nText 3.\n\n{}\n## Last\n\nThe end.\n",
        block(&open(1)),
        block(&format!("{end}\n{}", open(2))),
        block(&format!("{end}\n\n{}", open(3))),
        block(end)
    );
    let (one, two, three) = (part(1), part(2), part(3));
    let last = "## Last\n\nThe end.\n";
    let two_three = format!(
        "{}\n### Item 2\n\nText 2.\n\n{}\n### Item 3\n\nText 3.\n\n{}",
        block(&open(2)),
        block(&format!("{end}\n\n{}", open(3))),
        block(end)
    );
    let one_two = format!(
        "{}\n### Item 1\n\nText 1.\n\n{}\n### Item 2\n\nText 2.\n\n{}",
        block(&open(1)),
        block(&format!("{end}\n{}", open(2))),
        block(end)
    );
    for (args, want) in [
        (
            &["SW-SHR-2", "--under", "Last"][..],
            format!("# Doc\n\n{one}\n{three}\n{last}\n{two}"),
        ),
        (
            &["SW-SHR-1", "--under", "Last", "--first"],
            format!("# Doc\n\n{two_three}\n## Last\n\n{one}\nThe end.\n"),
        ),
        (
            &["SW-SHR-3", "--before", "SW-SHR-2"],
            format!("# Doc\n\n{one}\n{three}\n{two}\n{last}"),
        ),
        (
            &["SW-SHR-3", "--after", "SW-SHR-1"],
            format!("# Doc\n\n{one}\n{three}\n{two}\n{last}"),
        ),
        (
            &["SW-SHR-3", "--to", f],
            format!("# Doc\n\n{one_two}\n{last}\n{three}"),
        ),
    ] {
        for crlf in [false, true] {
            let nl = |t: &str| match crlf {
                true => t.replace('\n', "\r\n"),
                false => t.to_string(),
            };
            std::fs::write(p.join(f), nl(&shared)).unwrap();
            let r = tyr(p, &[&["move"], args].concat());
            assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
            assert_eq!(read(p, f), nl(&want), "{args:?} crlf {crlf}");
        }
    }

    // Whole in one block, with the document's tag, in a longer fence.
    let whole = |n: usize| format!("{}\n{end}", open(n));
    let text = format!(
        "# Doc\n\n````xml tyr\n<tyr-doc/>\n{}\n{}\n````\n",
        whole(1),
        whole(2)
    );
    std::fs::write(p.join(f), &text).unwrap();
    let r = tyr(
        p,
        &["move", "SW-SHR-1", "--to", "requirements/software/more.md"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        read(p, f),
        format!(
            "# Doc\n\n````xml tyr\n<tyr-doc/>\n````\n\n````xml tyr\n{}\n````\n",
            whole(2)
        )
    );
    assert_eq!(
        read(p, "requirements/software/more.md"),
        format!("````xml tyr\n{}\n````\n", whole(1))
    );

    // Tags on one line, without blocks.
    let text = format!(
        "{}\nOne.\n{end}{}\nTwo.\n{end}\n\n## Last\n",
        open(1),
        open(2)
    );
    std::fs::write(p.join(f), &text).unwrap();
    std::fs::remove_file(p.join("requirements/software/more.md")).unwrap();
    let r = tyr(p, &["move", "SW-SHR-2", "--under", "Last"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains(
            "the tags of item SW-SHR-2 share a line with other tags in requirements/software/shared.md; put them on lines of their own in the file first"
        ),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, f), text);
    // Nor next to one, saying so of that one.
    std::fs::write(p.join(f), format!("{text}\n{three}")).unwrap();
    let r = tyr(p, &["move", "SW-SHR-3", "--after", "SW-SHR-1"]);
    assert!(
        r.stderr
            .contains("the tags of item SW-SHR-1 share a line with other tags"),
        "{}",
        r.stderr
    );

    // A byte order mark before the block's fence; a new item next to one in the block.
    let pair = block(&format!("{}\n{}", whole(1), whole(2)));
    std::fs::write(p.join(f), format!("\u{feff}{pair}\n## Last\n")).unwrap();
    let r = tyr(p, &["move", "SW-SHR-1", "--under", "Last"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let (first, second) = (block(&whole(1)), block(&whole(2)));
    assert_eq!(read(p, f), format!("\u{feff}{second}\n## Last\n\n{first}"));
    for (side, order) in [("--after", [1, 9, 2]), ("--before", [9, 1, 2])] {
        std::fs::write(p.join(f), &pair).unwrap();
        let args = [
            "create",
            "sw_req",
            side,
            "SW-SHR-1",
            "--title",
            "New",
            "-f",
            "asil=B",
            "-f",
            "key=SW-SHR-9",
        ];
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{side}: {}", r.stderr);
        let t = read(p, f);
        let at = order.map(|n| t.find(&format!("SW-SHR-{n}")).unwrap());
        assert!(at.is_sorted(), "{side}: {t}");
    }

    // A comment beside a lone item goes with it, as before; an open fence is named.
    let lone = block(&format!("<!-- about 1 -->\n{}", whole(1)));
    std::fs::write(p.join(f), format!("{lone}\n## Last\n")).unwrap();
    let r = tyr(p, &["move", "SW-SHR-1", "--under", "Last"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(read(p, f), format!("## Last\n\n{lone}"));
    let open_end = format!("{three}\n```xml tyr\n{}\n{}\n", whole(1), whole(2));
    std::fs::write(p.join(f), &open_end).unwrap();
    let r = tyr(p, &["move", "SW-SHR-3", "--after", "SW-SHR-2"]);
    assert!(
        r.stderr.contains("is not closed; close it with its fence"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, f), open_end);
}

/// <tyr-item id="34d3e1d9-0d48-4a15-b90a-4f7b0ca57976" type="integrationtest">
/// `tyr delete` takes an item out of a tag block it shares with others (one closed and
/// the next opened in it, also on one line of it), with and without `--keep-text`, one or
/// several at once, with LF and CRLF, in a list and in a quote: the neighbours keep every
/// byte, and prose above and below stays two paragraphs. Without a block, tags or text on a
/// line with the item's tags are refused with the line in the file, as is an item another
/// one opens in before it is closed, and the file stays as it was.
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
/// </tyr-item>
#[test]
fn deletes_items_out_of_a_shared_tag_block() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/shared.md";
    let open = |n: usize| {
        format!(
            "<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-SHR-{n}\" asil=\"B\">"
        )
    };
    let end = "</tyr-item>";
    let block = |tags: &str| format!("```xml tyr\n{tags}\n```\n");
    let text = |n: usize| format!("### Item {n}\n\nText {n}.\n");
    // The items `ns`, sharing the blocks between them.
    let run = |ns: &[usize], between: &str| {
        let mut t = block(&open(ns[0]));
        for (k, n) in ns.iter().enumerate() {
            t += &format!("\n{}\n", text(*n));
            t += &match ns.get(k + 1) {
                Some(next) => block(&format!("{end}{between}{}", open(*next))),
                None => block(end),
            };
        }
        t
    };
    let doc = |body: &str| format!("# Doc\n\nAbove.\n\n{body}\nBelow.\n");
    let indented = |t: &str| -> String {
        (t.split_inclusive('\n'))
            .map(|l| match l {
                "\n" => l.to_string(),
                _ => format!("  {l}"),
            })
            .collect()
    };
    let quoted = |t: &str| -> String {
        (t.split_inclusive('\n'))
            .map(|l| format!("> {l}"))
            .collect()
    };
    let check = |was: &str, args: &[&str], want: &str| {
        for crlf in [false, true] {
            let nl = |t: &str| match crlf {
                true => t.replace('\n', "\r\n"),
                false => t.to_string(),
            };
            std::fs::write(p.join(f), nl(was)).unwrap();
            let r = tyr(p, &[&["delete"], args].concat());
            assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
            assert_eq!(read(p, f), nl(want), "{args:?} crlf {crlf}");
        }
    };
    let (one, two, three) = ("SW-SHR-1", "SW-SHR-2", "SW-SHR-3");
    for between in ["\n", "\n\n", ""] {
        let all = doc(&run(&[1, 2, 3], between));
        let apart = format!("{}\n{}", run(&[1], between), run(&[3], between));
        check(&all, &[one], &doc(&run(&[2, 3], between)));
        check(&all, &[two], &doc(&apart));
        check(&all, &[three], &doc(&run(&[1, 2], between)));
        check(&all, &[two, one], &doc(&run(&[3], between)));
        check(
            &all,
            &[one, two, three],
            &doc("").replace("\n\nBelow", "\nBelow"),
        );
        let kept = |a: &str, b: &str| doc(&format!("{a}\n{b}"));
        let keep = "--keep-text";
        check(&all, &[one, keep], &kept(&text(1), &run(&[2, 3], between)));
        check(
            &all,
            &[two, keep],
            &doc(&format!(
                "{}\n{}\n{}",
                run(&[1], between),
                text(2),
                run(&[3], between)
            )),
        );
        check(
            &all,
            &[three, keep],
            &kept(&run(&[1, 2], between), &text(3)),
        );
        check(
            &all,
            &[one, two, keep],
            &doc(&format!("{}\n{}\n{}", text(1), text(2), run(&[3], between))),
        );
    }
    let pair = run(&[1, 2], "\n");
    for (gone, left) in [(one, 2), (two, 1)] {
        let list = |t: &str| format!("- Entry\n\n{}", indented(t));
        check(&list(&pair), &[gone], &list(&run(&[left], "\n")));
    }
    // In a quote the fences are text: no item there is written.
    std::fs::write(p.join(f), quoted(&pair)).unwrap();
    let r = tyr(p, &["delete", two]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is in a blockquote"), "{}", r.stderr);
    assert_eq!(read(p, f), quoted(&pair));

    let whole = |n: usize| format!("{}\nText {n}.\n{end}", open(n));
    for (was, item, why) in [
        (
            format!("{}{}\n", whole(1), whole(2)),
            one,
            "the tags of item SW-SHR-1 share a line with other tags in requirements/software/shared.md; put them on lines of their own",
        ),
        (
            format!("{}{}\n", whole(1), whole(2)),
            two,
            "the tags of item SW-SHR-2 share a line with other tags",
        ),
        (
            format!("{} More prose.\n\n{}\n", whole(1), whole(2)),
            one,
            "item 00000001 has text on a line with its tags (line 3)",
        ),
        (
            format!("<tyr-doc/>{}\n\n{}\n", whole(1), whole(2)),
            one,
            "item 00000001 has text on a line with its tags (line 1)",
        ),
        (
            format!("{}\nText 1.\n\n{}\n", open(1), whole(2)),
            one,
            "another item opens inside item 00000001; close 00000001 with </tyr-item> before it first",
        ),
        (
            format!("{} <!-- c --> More prose.\n", whole(1)),
            one,
            "item 00000001 has text on a line with its tags (line 3)",
        ),
        (
            format!("{} <!-- begin\nmore -->\n", whole(1)),
            one,
            "item 00000001 has text on a line with its tags (line 3)",
        ),
        // The line as it is in the file, though the block is split first.
        (
            format!(
                "{}\nText 1.\n\n{}\nText 2.\n{end} More.\n",
                block(&open(1)),
                block(&format!("{end}\n{}", open(2)))
            ),
            two,
            "item 00000002 has text on a line with its tags (line 13)",
        ),
    ] {
        for more in [&[][..], &["--keep-text"]] {
            std::fs::write(p.join(f), &was).unwrap();
            let r = tyr(p, &[&["delete", item], more].concat());
            assert_eq!(r.code, 2, "{was}");
            assert!(r.stderr.contains(why), "{}", r.stderr);
            assert_eq!(read(p, f), was);
        }
    }
    // Several at once: the line, before the first is gone.
    let was = format!("{}\n\n{} More.\n", whole(1), whole(2));
    std::fs::write(p.join(f), &was).unwrap();
    let r = tyr(p, &["delete", one, two]);
    assert!(r.stderr.contains("tags (line 7)"), "{}", r.stderr);
    assert_eq!(read(p, f), was);

    // List markers and comments are no text, a tag only named is no item, and the text
    // above and below stays apart.
    let named = "The <tyr-items> element and \\<tyr-item>.";
    for (was, want) in [
        (format!("1. {}\n2. Next.\n", whole(1)), "2. Next.\n"),
        (format!("- [x] {}\n- Next.\n", whole(1)), "- Next.\n"),
        (format!("{} <!-- c -->\n\nNext.\n", whole(1)), "Next.\n"),
        (
            format!("Above.\n\n{}\n{named}\n{end}\n", open(1)),
            "Above.\n",
        ),
        (
            format!("Above.\n{}\n---\n", run(&[1], "\n")),
            "Above.\n\n---\n",
        ),
        (
            format!("Above.\n{}---\n", run(&[1], "\n")),
            "Above.\n\n---\n",
        ),
        (
            format!("Above.\n\n{}---\n", run(&[1], "\n")),
            "Above.\n\n---\n",
        ),
    ] {
        check(&was, &[one], want);
    }
}

/// <tyr-item id="3cd7383c-ec36-4897-a1df-75f4def07fb6" type="integrationtest">
/// A line `# …` in a code block of an item is no heading, whether `~~~` or a longer fence
/// opens the block: `tyr doc --move` takes the chapter's items along and
/// `tyr doc --add --after HEADING` writes after them; an item whose title is a heading of
/// the chapter's level still ends the chapter, a deeper one in its text does not.
/// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
/// </tyr-item>
#[test]
fn a_code_comment_ends_no_section() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
    };
    let f = "requirements/software/chapters.md";
    let item = |n: usize, title: &str, code: &str| {
        format!(
            "<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-CHP-{n}\" asil=\"B\">\n\n{title}\n\nThe software shall run this.\n\n{code}\n\n</tyr-item>\n\n"
        )
    };
    let first = item(
        1,
        "### Tilde",
        "~~~sh\n# a comment\nrun\n~~~\n\n## Notes\n\nMore.",
    );
    let second = item(2, "### Longer", "````md\n```\n# a comment\n```\n````");
    let own = item(3, "## Own chapter", "Its text.");
    let full = format!("## Full\n\nIts prose.\n\n{first}{second}");
    let rest = "## Last\n\nThe end.\n";
    std::fs::write(p.join(f), format!("# Software\n\n{full}{own}{rest}")).unwrap();
    ok(&["doc", f, "--add", "Added.", "--after", "Full"]);
    assert_eq!(
        read(p, f),
        format!("# Software\n\n{full}Added.\n\n{own}{rest}")
    );
    std::fs::write(p.join(f), format!("# Software\n\n{full}{own}{rest}")).unwrap();
    ok(&["doc", f, "--move", "Full", "--after", "Last"]);
    assert_eq!(
        read(p, f),
        format!("# Software\n\n{own}{rest}\n{}\n", full.trim_end())
    );
}

/// <tyr-item id="3c32913a-2c48-4006-a118-02c4def9af4f" type="integrationtest">
/// A heading further down in the text of an item without a title of its own ends no
/// chapter: `tyr doc --move` takes the item and those after it along, whatever stands above
/// the heading (text, a list, code), and a new item next to it gets the template's level; a
/// heading the text starts with, below a comment too, is its title and ends the chapter.
/// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
/// </tyr-item>
#[test]
fn a_heading_in_an_items_text_ends_no_section() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let f = "requirements/software/chapters.md";
    let item = |n: usize, text: &str| {
        format!(
            "```xml tyr\n<tyr-item id=\"0000000{n}-0000-4000-8000-000000000000\" type=\"sw_req\" key=\"SW-CHP-{n}\" asil=\"B\">\n```\n\n{text}\n\n```xml tyr\n</tyr-item>\n```\n\n"
        )
    };
    let titled = item(9, "<!--\n### Old\n-->\n\n## Own chapter\n\nIts text.");
    let rest = "## Last\n\nThe end.\n";
    for above in [
        "The software shall run.",
        "- A list.",
        "~~~sh\n# a comment\n~~~",
    ] {
        let first = item(1, &format!("{above}\n\n## Notes\n\nMore."));
        let full = format!("## Full\n\nIts prose.\n\n{first}{}", item(2, "Second."));
        std::fs::write(p.join(f), format!("# Software\n\n{full}{titled}{rest}")).unwrap();
        ok(&["doc", f, "--move", "Full", "--after", "Last"]);
        assert_eq!(
            read(p, f),
            format!("# Software\n\n{titled}{rest}\n{}\n", full.trim_end())
        );
    }
    // Notes gives the new item's title no level: it is the template's.
    let new = ["create", "sw_req", "--after", "SW-CHP-1", "--title", "New"];
    ok(&[&new[..], &["-f", "asil=B", "-f", "key=SW-CHP-3"]].concat());
    assert!(read(p, f).contains("\n### New\n"), "{}", read(p, f));
}

/// <tyr-item id="7347c72c-f1cf-4b56-a5de-c63904462d0a" type="integrationtest">
/// `tyr doc FILE --move HEADING` moves a chapter with what it holds before or after a
/// heading, to another document and back, and leaves the documents as they were; setext
/// headings end a section, a batch edit takes the outer file, a move next to what the
/// section holds or where its items' type may not be is refused, and stale references
/// are reported.
/// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
/// </tyr-item>
#[test]
fn move_sections() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let f = "requirements/overview.md";
    let original = read(p, f);
    ok(&[
        "doc",
        f,
        "--move",
        "Safety levels",
        "--before",
        "Software requirements",
    ]);
    let t = read(p, f);
    assert!(t.find("## Safety levels").unwrap() < t.find("## Software requirements").unwrap());
    assert!(
        t.contains("</tyr-table>\n\n## Software requirements"),
        "{t}"
    );
    ok(&[
        "doc",
        f,
        "--move",
        "Safety levels",
        "--after",
        "Not yet approved",
    ]);
    assert_eq!(read(p, f), original);
    // To another document, created, and back.
    ok(&[
        "doc",
        f,
        "--move",
        "Not yet approved",
        "--to",
        "requirements/other.md",
    ]);
    assert!(read(p, "requirements/other.md").starts_with("# Not yet approved"));
    assert!(!read(p, f).contains("Not yet approved"));
    ok(&[
        "doc",
        "requirements/other.md",
        "--move",
        "Not yet approved",
        "--before",
        "Safety levels",
        "--to",
        f,
    ]);
    assert_eq!(read(p, f), original);
    assert!(!p.join("requirements/other.md").exists());
    // A chapter that is not there.
    let r = tyr(
        p,
        &["doc", f, "--move", "Nowhere", "--before", "Safety levels"],
    );
    assert_ne!(r.code, 0);
    assert!(
        r.stderr
            .contains("no heading 'Nowhere' outside items in requirements/overview.md"),
        "{}",
        r.stderr
    );

    // A setext heading ends a chapter; the first heading counts after a byte order mark.
    let g = "requirements/g.md";
    std::fs::write(
        p.join(g),
        "\u{feff}# Top\n\n## Alpha\n\nA.\n\nGamma\n-----\n\nG.\n\n## Beta\n\nB.\n\n### Sub\n\nS.\n",
    )
    .unwrap();
    ok(&["doc", g, "--move", "Alpha", "--after", "Beta"]);
    assert_eq!(
        read(p, g),
        "\u{feff}# Top\n\nGamma\n-----\n\nG.\n\n## Beta\n\nB.\n\n### Sub\n\nS.\n\n## Alpha\n\nA.\n"
    );
    // In a batch, an edit takes the outer file.
    let batch = p.join("batch.json");
    std::fs::write(&batch, r#"[{"move": "Alpha", "before": "Gamma"}]"#).unwrap();
    ok(&["doc", g, "--from", batch.to_str().unwrap()]);
    assert!(read(p, g).starts_with("\u{feff}# Top\n\n## Alpha\n\nA.\n\nGamma\n"));
    // Refused: next to what the chapter holds; where the items' type may not be.
    let r = tyr(p, &["doc", g, "--move", "Beta", "--before", "Sub"]);
    assert!(
        r.stderr.contains("cannot be moved next to what it holds"),
        "{}",
        r.stderr
    );
    let sw = "requirements/software/brake-sw.md";
    ok(&["doc", sw, "--add", "## Group", "--before", "SW-BRK-1"]);
    let before = read(p, sw);
    let r = tyr(
        p,
        &[
            "doc",
            sw,
            "--move",
            "Group",
            "--to",
            "requirements/system/x.md",
        ],
    );
    assert!(
        r.stderr
            .contains("sw_req items may not be in requirements/system/x.md"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, sw), before);
    assert!(!p.join("requirements/system/x.md").exists());
    // Moved to another file: the references now out of date are reported.
    let out = ok(&[
        "doc",
        sw,
        "--move",
        "Group",
        "--to",
        "requirements/software/g.md",
    ]);
    assert!(out.contains("warning[stale-"), "{out}");
}

/// <tyr-item id="1b0f7c52-6a0e-4a37-9f0c-5d1f1d6d7a0a" type="integrationtest">
/// Of two headings that read the same, `line` names the one meant, the first on or after
/// it: for `doc --add` and `ref` beside a heading, for the chapter `doc --move` moves, and
/// for the heading it goes next to, also when the chapter came from above it. Without it
/// the refusal gives the lines of both; a line after the last, and one with nothing to
/// tell apart, are refused. Where `line` says which chapter moves, the heading beside it is
/// named with its own (`Tests:19`).
/// <tyr-link type="verifies" target="0b7cc107-2d39-4abb-999d-6d82cc370fbc"></tyr-link>
/// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
/// </tyr-item>
#[test]
fn one_of_two_equal_headings() {
    let d = example();
    let p = d.path();
    let f = "requirements/g.md";
    let text = concat!(
        "# Top\n\n## Limits\n\nL.\n\n### Tests\n\nOne.\n\n",
        "## Doors\n\nD.\n\n### Tests\n\nTwo.\n\n## Last\n\nEnd.\n"
    );
    let run = |args: &[&str]| {
        std::fs::write(p.join(f), text).unwrap();
        let r = tyr(p, args);
        (r.code, r.stderr.clone(), read(p, f))
    };
    let two = "2 headings read 'Tests' in requirements/g.md, on lines 7, 15; say which with `--line`, such as 15";
    for args in [
        &["doc", f, "--add", "New.", "--after", "Tests"][..],
        &["doc", f, "--move", "Tests", "--before", "Limits"],
        &["doc", f, "--move", "Last", "--after", "Tests"],
        &["ref", f, "SYS-BRK-1", "--list", "--after", "Tests"],
    ] {
        let (code, err, after) = run(args);
        assert_eq!((code, after.as_str()), (2, text), "{args:?}");
        assert!(err.contains(two), "{args:?}: {err}");
    }
    // An entry of a list has `line`, no flag.
    let edits = serde_json::json!([{"file": f, "add": "New.", "after": "Tests"}]);
    std::fs::write(p.join("edits.json"), edits.to_string()).unwrap();
    let (_, err, after) = run(&["doc", f, "--from", "edits.json"]);
    assert_eq!(after, text);
    assert!(err.contains("say which with `line`, such as 15"), "{err}");
    let (code, err, after) = run(&["doc", f, "--add", "New.", "--after", "Tests", "--line", "8"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(after, text.replace("Two.\n", "Two.\n\nNew.\n"));
    let (code, err, after) = run(&[
        "doc", f, "--move", "Tests", "--before", "Limits", "--line", "15",
    ]);
    assert_eq!(code, 0, "{err}");
    let moved = text.replacen("### Tests\n\nTwo.\n\n", "", 1);
    assert_eq!(
        after,
        moved.replace("## Limits", "## Tests\n\nTwo.\n\n## Limits")
    );
    // Beside the second, from above both and from between them.
    let (code, err, after) = run(&[
        "doc", f, "--move", "Limits", "--after", "Tests", "--line", "15",
    ]);
    assert_eq!(code, 0, "{err}");
    let limits = "## Limits\n\nL.\n\n### Tests\n\nOne.\n\n";
    let want = text.replace(limits, "").replace(
        "## Last",
        &format!("{}## Last", limits.replace("## ", "### ")),
    );
    assert_eq!(after, want);
    // Two others below the chapter that moves: the lines named are the file's, and the
    // second of them takes the second.
    let below = text.replace("# Top\n\n", "# Top\n\n## First\n\nF.\n\n");
    std::fs::write(p.join(f), &below).unwrap();
    let r = tyr(p, &["doc", f, "--move", "First", "--before", "Tests"]);
    assert!(
        r.stderr
            .contains("on lines 11, 19; say which with `--line`, such as 19"),
        "{}",
        r.stderr
    );
    let args = [
        "doc", f, "--move", "First", "--before", "Tests", "--line", "19",
    ];
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let want = text.replace("### Tests\n\nTwo.", "### First\n\nF.\n\n### Tests\n\nTwo.");
    assert_eq!(read(p, f), want);
    // `line` tells the chapter to move, so not the heading it goes next to as well: that one
    // has its line in its name.
    let twice = below.replace("## Last", "## First");
    std::fs::write(p.join(f), &twice).unwrap();
    let r = tyr(
        p,
        &[
            "doc", f, "--move", "First", "--before", "Tests", "--line", "3",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr
            .contains("on lines 11, 19; say which by its line, such as `Tests:19`"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, f), twice);
    let args = [
        "doc", f, "--move", "First", "--before", "Tests:19", "--line", "3",
    ];
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(read(p, f), want.replace("## Last", "## First"));
    let (code, err, after) = run(&["doc", f, "--add", "New.", "--after", "Tests:15"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(after, text.replace("Two.\n", "Two.\n\nNew.\n"));
    let args = [
        "ref",
        f,
        "SYS-BRK-1",
        "--list",
        "--after",
        "Tests",
        "--line",
        "15",
    ];
    let (code, err, after) = run(&args);
    assert_eq!(code, 0, "{err}");
    assert!(after.contains("Two.\n\n<tyr-list>"), "{after}");
    for (args, msg) in [
        (
            &[
                "doc", f, "--add", "New.", "--after", "Tests", "--line", "16",
            ][..],
            "the last one is on line 15",
        ),
        (
            &["doc", f, "--add", "New.", "--line", "3"],
            "`--line` goes with",
        ),
        (
            &[
                "ref",
                f,
                "SYS-BRK-1",
                "--list",
                "--after",
                "SYS-BRK-1",
                "--line",
                "3",
            ],
            "is an item",
        ),
    ] {
        let (code, err, after) = run(args);
        assert_eq!((code, after.as_str()), (2, text), "{args:?}");
        assert!(err.contains(msg), "{args:?}: {err}");
    }
}

/// <tyr-item id="6e2f7a90-54c1-4b8e-b3d5-0c9a7e1f4d63" type="integrationtest">
/// Each command that takes `--expected` compares it: `set`, `link`, `unlink`, `ref`, `ref --remove`,
/// `obsolete`, `delete`, `move` and `review` write with the hashes read, refuse one that is out of
/// date as a conflict, and of two items one hash alone. For a document, which has none, `set`,
/// `ref` and `ref --remove` refuse it and say so, and write without it. Refused, no file changes.
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn expected_is_compared_or_refused() {
    let make = || {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        write_file(
            p,
            "tyr-model.yaml",
            concat!(
                "files:\n  - {name: markdown, tags: hidden}\n",
                "documents:\n  fields: [{name: state, type: string}]\n",
                "items:\n",
                "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
                "  - {name: test, fields: [{name: key, type: string, unique: true}, {name: note, type: string}]}\n",
                "links:\n  - {name: verifies, from: test, to: req, review: true}\n",
            ),
        );
        let item = |c, n, ty: &str, key: &str, more: &str| {
            let id = used_id(c, n);
            format!(
                "<tyr-item id=\"{id}\" type=\"{ty}\" key=\"{key}\">\nSee R-2, R-3.\n{more}</tyr-item>\n\n"
            )
        };
        let link = format!(
            "<tyr-link type=\"verifies\" target=\"{}\"/>\n",
            used_id('a', 1)
        );
        let seen = format!("<tyr-ref target=\"{}\">R-3</tyr-ref>\n", used_id('a', 3));
        let reqs: String = (1..4)
            .map(|n| item('a', n, "req", &format!("R-{n}"), ""))
            .collect();
        write_file(
            p,
            "a.md",
            &format!("# A\n\n<tyr-doc state=\"draft\"/>\n\nSee R-1. {seen}\n{reqs}"),
        );
        let tests = item('b', 1, "test", "T-1", &link) + &item('b', 2, "test", "T-2", &seen);
        write_file(p, "t.md", &tests);
        d
    };
    let d = make();
    let hash = |key: &str| {
        let r = tyr(d.path(), &["show", key, "--format", "json"]);
        r.json()["hash"].as_str().unwrap().to_string()
    };
    let (one, two, req) = (hash("T-1"), hash("T-2"), hash("R-1"));
    let both = [one.as_str(), two.as_str()];
    let cases: [(&[&str], &[&str]); 9] = [
        (&["set", "T-1", "T-2", "note=x"], &both),
        (&["link", "T-1", "R-2"], &both[..1]),
        (&["unlink", "T-1", "R-1"], &both[..1]),
        (&["ref", "T-1", "R-2"], &both[..1]),
        (&["ref", "T-2", "R-3", "--remove"], &both[1..]),
        (&["obsolete", "T-1"], &both[..1]),
        (&["delete", "T-1", "T-2"], &both),
        (&["move", "T-1", "T-2", "--to", "a.md"], &both),
        (&["review", "T-1", "--to", "R-1"], &[&req]),
    ];
    for (args, hashes) in cases {
        let with = |hashes: &[&str]| {
            let d = make();
            let before = files_under(d.path());
            let mut all = args.to_vec();
            all.extend(hashes.iter().flat_map(|h| ["--expected", h]));
            let r = tyr(d.path(), &all);
            (r, before == files_under(d.path()))
        };
        let (r, same) = with(hashes);
        assert_eq!((r.code, same), (0, false), "{args:?}: {}", r.stderr);
        let mut old = hashes.to_vec();
        *old.last_mut().unwrap() = "0123456789abcdef";
        let (r, same) = with(&old);
        assert_eq!((r.code, same), (2, true), "{args:?}: {}", r.stdout);
        assert!(
            r.stderr.contains("changed since it was read"),
            "{}",
            r.stderr
        );
        if hashes.len() == 2 {
            let (r, same) = with(&hashes[..1]);
            assert_eq!((r.code, same), (2, true), "{args:?}: {}", r.stdout);
            assert!(r.stderr.contains("1 hashes for 2 items"), "{}", r.stderr);
        }
    }
    for args in [
        &["set", "a.md", "state=done"][..],
        &["ref", "a.md", "R-1"],
        &["ref", "a.md", "R-3", "--remove"],
    ] {
        let d = make();
        let before = files_under(d.path());
        let r = tyr(d.path(), &[args, &["--expected", &one]].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        // Only one list or table has a hash there, by its line.
        let said = match args.contains(&"--remove") {
            true => "`--expected` is the `list_hash` of one list or table of a.md",
            false => "`--expected` goes with an item; a.md is a document: leave it out",
        };
        assert!(r.stderr.contains(said), "{}", r.stderr);
        assert!(before == files_under(d.path()), "{args:?}");
        let r = tyr(d.path(), args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        assert!(before != files_under(d.path()), "{args:?}");
    }
}

/// <tyr-item id="1f48f421-2a2a-4555-8bb7-d62b033948db" type="integrationtest">
/// `doc --outline --format json` gives the hash of each heading's chapter, which `doc --move`
/// takes as `--expected`: the chapter goes where it is told while it is as it was read, also when
/// the text beside it changed, and the move is refused as a conflict, with nothing written, once
/// an item in it is another. `--expected` with `--add` is refused.
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn a_chapters_move_compares_its_hash() {
    for nl in ["\n", "\r\n"] {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        write_file(
            p,
            "tyr-model.yaml",
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: req}\n",
        );
        let item = format!(
            "<tyr-item id=\"{}\" type=\"req\">\n\n### Own title\n\nText.\n\n</tyr-item>\n\n",
            used_id('a', 1)
        );
        let doc = format!("# A\n\n## One\n\n{item}### Sub\n\nMore.\n\n## Two\n\nLast.\n");
        let write = |t: &str| write_file(p, "a.md", &t.replace('\n', nl));
        write(&doc);
        let r = tyr(p, &["doc", "a.md", "--outline", "--format", "json"]);
        let all = r.json()["headings"].as_array().unwrap().clone();
        let names: Vec<_> = all.iter().map(|h| h["text"].as_str().unwrap()).collect();
        assert_eq!(names, ["A", "One", "Sub", "Two"]);
        let hash = all[1]["hash"].as_str().unwrap();
        let moving = |hash| {
            let args = ["doc", "a.md", "--move", "One", "--after", "Two"];
            tyr(p, &[&args[..], &["--expected", hash]].concat())
        };
        write(&doc.replace("Text.", "Other."));
        let before = files_under(p);
        let r = moving(hash);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(
            r.stderr
                .contains("the chapter 'One' changed since it was read"),
            "{}",
            r.stderr
        );
        assert!(before == files_under(p));
        write(&doc.replace("Last.", "The last."));
        let r = moving(hash);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let now = std::fs::read_to_string(p.join("a.md")).unwrap();
        assert!(now.find("## Two") < now.find("## One"), "{now}");
        let r = tyr(p, &["doc", "a.md", "--add", "X", "--expected", hash]);
        assert_eq!(r.code, 2, "{}", r.stdout);
    }
}

/// <tyr-item id="d3b0a6f4-1d55-4f43-9a40-6b3a8f2c5e21" type="integrationtest">
/// `show` gives an item's hash; `set`, `link` and `obsolete` with `--expected` and a hash the
/// item no longer has fail with a conflict and change no file, and with the current hash
/// they write. `model --raw` gives the model file's hash, and `model --expected` refuses a
/// stale one; `doc FILE` gives each prose part's, and `doc --replace --expected` refuses a
/// stale one.
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn expected_hash_refuses_stale_writes() {
    let d = example();
    let p = d.path();
    let hash = |key: &str| -> String {
        let r = tyr(p, &["show", key, "--format", "json"]);
        let v: Value = serde_json::from_str(&r.stdout).unwrap();
        v["hash"].as_str().unwrap().to_string()
    };
    let old = hash("SW-BRK-1");
    assert_eq!(old.len(), 16);
    // Someone else changes the item.
    let r = tyr(p, &["set", "SW-BRK-1", "--title", "Brake on time"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let file = read(p, "requirements/software/brake-sw.md");
    for args in [
        vec!["set", "SW-BRK-1", "--title", "Mine", "--expected", &old],
        vec!["link", "SW-BRK-1", "SYS-BRK-2", "--expected", &old],
        vec!["obsolete", "SW-BRK-1", "--expected", &old],
    ] {
        let r = tyr(p, &args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(
            r.stderr.contains("SW-BRK-1 changed since it was read"),
            "{}",
            r.stderr
        );
        assert!(r.stderr.contains("`tyr show SW-BRK-1`"), "{}", r.stderr);
    }
    assert_eq!(read(p, "requirements/software/brake-sw.md"), file);
    let now = hash("SW-BRK-1");
    assert_ne!(now, old);
    let r = tyr(
        p,
        &["set", "SW-BRK-1", "--title", "Mine", "--expected", &now],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);

    let r = tyr(p, &["model", "--raw", "--format", "json"]);
    let v: Value = serde_json::from_str(&r.stdout).unwrap();
    let model_hash = v["hash"].as_str().unwrap().to_string();
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "name:",
            "--with",
            "name:",
            "--expected",
            "0000000000000000",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("the model changed since it was read"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["model", "--check", "--expected", &model_hash]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    let sw = "requirements/software/brake-sw.md";
    let r = tyr(p, &["doc", sw, "--outline", "--format", "json"]);
    let v: Value = serde_json::from_str(&r.stdout).unwrap();
    let doc_hash = v["parts"][0]["hash"].as_str().unwrap().to_string();
    assert_eq!(doc_hash.len(), 16);
    let edit = |expected: &str| {
        tyr(
            p,
            &[
                "doc",
                sw,
                "--replace",
                "# Software requirements: braking",
                "--with",
                "# Software requirements: braking and holding",
                "--expected",
                expected,
            ],
        )
    };
    let r = edit(&doc_hash);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let file = read(p, sw);
    let r = edit(&doc_hash);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr
            .contains(&format!("{sw} changed since it was read")),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, sw), file);
}

/// <tyr-item id="7ac2fd0b-b130-438b-87fa-1ad68097a034" type="integrationtest">
/// `obsolete`, `delete` and `doc --replace` answer what they changed in the check: a
/// reference to the item now obsolete, the reference a forced delete left dangling, a
/// reference written by key; `delete` without `--force` is refused, naming the reference
/// and the command that removes it, and one that its comment does not let go before that. The
/// item of a test then goes, forced, and its function is named.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// </tyr-item>
#[test]
fn every_write_answers_findings() {
    let d = example();
    let p = d.path();
    // SYS-BRK-2 is named in overview.md and in SW-BRK-2's text, and linked from SW-BRK-2.
    let j = tyr(p, &["obsolete", "SYS-BRK-2", "--format", "json"]).json();
    let f = j["findings"].to_string();
    assert!(f.contains("warning[ref-to-obsolete]"), "{j}");
    assert!(f.contains("warning[link-to-obsolete]"), "{j}");
    let r = tyr(p, &["obsolete", "SYS-BRK-2", "--undo"]);
    assert!(!r.stdout.contains("warning["), "{}", r.stdout);

    // An item a list names: refused, naming the place, then forced.
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "Temp",
            "-f",
            "key=SW-BRK-#",
            "-f",
            "asil=B",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(
        p,
        &["ref", "requirements/overview.md", "SW-BRK-3", "--list"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["delete", "SW-BRK-3"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr
            .contains("SW-BRK-3 is named at requirements/overview.md:")
            && r.stderr
                .contains("`tyr ref requirements/overview.md --remove SW-BRK-3`")
            && r.stderr.contains("`tyr delete SW-BRK-3 --force`"),
        "{}",
        r.stderr
    );
    assert!(read(p, "requirements/software/brake-sw.md").contains("Temp"));
    let r = tyr(p, &["delete", "SW-BRK-3", "--force"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("deleted: SW-BRK-3"), "{}", r.stdout);
    assert!(
        r.stdout.contains("  error[dangling-ref]: reference to "),
        "{}",
        r.stdout
    );
    // An item in a source file is refused first: `--force` would not delete it either.
    let r = tyr(
        p,
        &["ref", "requirements/overview.md", "a40ea637", "--list"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let lib = read(p, "src/lib.rs");
    let in_the_way = lib.replacen(
        "    /// </tyr-item>",
        "    const A: u8 = 1; /// </tyr-item>",
        1,
    );
    std::fs::write(p.join("src/lib.rs"), &in_the_way).unwrap();
    let r = tyr(p, &["delete", "a40ea637"]);
    assert!(
        r.stderr.contains(
            "code stands between its tags, on line 13; edit src/lib.rs:10-13 (`tyr edit a40ea637`)"
        ) && !r.stderr.contains("--force"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, "src/lib.rs"), in_the_way);
    std::fs::write(p.join("src/lib.rs"), &lib).unwrap();
    let r = tyr(p, &["delete", "a40ea637"]);
    assert!(r.stderr.contains("--force"), "{}", r.stderr);
    let r = tyr(p, &["show", "a40ea637"]);
    let above = "src/lib.rs:10, above fn light_on_while_braking\n";
    assert!(r.stdout.contains(above), "{}", r.stdout);
    let r = tyr(p, &["delete", "a40ea637", "--force"]);
    for said in [
        "  its comment is gone, lines 10-13; fn light_on_while_braking stays, now on line 11, without a test item\n",
        "  verifies → SYS-BRK-2 went with it; no other item verifies SYS-BRK-2\n",
        "  error[missing-incoming-link]: ",
        "  error[dangling-ref]: ",
    ] {
        assert!(r.stdout.contains(said), "{said}: {}", r.stdout);
    }
    let kept: Vec<&str> = lib.lines().filter(|l| !l.starts_with("    /// ")).collect();
    assert_eq!(read(p, "src/lib.rs").lines().collect::<Vec<_>>(), kept);

    // Prose: a reference written by key.
    let j = tyr(
        p,
        &[
            "doc",
            "requirements/overview.md",
            "--replace",
            "The latency is measured",
            "--with",
            "See <tyr-ref target=\"SW-BRK-1\"/>. The latency is measured",
            "--format",
            "json",
        ],
    )
    .json();
    assert!(
        j["findings"].to_string().contains("warning[stale-ref]"),
        "{j}"
    );
}

/// Run `tyr create note notes.md --title TITLE` in `dir` and say whether it succeeded within
/// 10 s; one still running then (waiting for the write lock) is stopped.
#[cfg(unix)]
fn creates_soon(dir: &std::path::Path, title: &str) -> bool {
    let mut c = tyr_core::vcs::command_outside_repository(EXE)
        .args(["create", "note", "notes.md", "--title", title])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Some(status) = c.try_wait().unwrap() {
            return status.success();
        }
        if std::time::Instant::now() > until {
            let _ = c.kill();
            let _ = c.wait();
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

/// <tyr-item id="e779507a-0c90-4cca-b32a-8f82fe13b614" type="integrationtest" runs_on="linux, macos">
/// A command waiting for its standard input (`--text -`) or for the editor
/// (`create --edit`) does not hold the project's write lock: another writer goes on
/// meanwhile, and the first then writes what it was given.
/// <tyr-link type="verifies" target="5c3aadd9-aad5-4c05-aad1-af070bae8d4b"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn waiting_for_the_user_holds_no_lock() {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    let d = example();
    let p = d.path();
    // Standard input stays open until the second writer is done.
    let mut first = tyr_core::vcs::command_outside_repository(EXE)
        .args([
            "create", "note", "notes.md", "--title", "Typed", "--text", "-",
        ])
        .current_dir(p)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", p.join(".no-user-config/tyr-config.yml"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        creates_soon(p, "While typing"),
        "a writer waiting for its standard input holds the lock"
    );
    let mut stdin = first.stdin.take().unwrap();
    stdin.write_all(b"From standard input.\n").unwrap();
    drop(stdin);
    let out = first.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let t = read(p, "notes.md");
    assert!(t.contains("### While typing"), "{t}");
    assert!(t.contains("### Typed\n\nFrom standard input.\n"), "{t}");

    // An editor that stays open until told to close.
    let tmp = tempfile::tempdir().unwrap();
    let close = tmp.path().join("close");
    let script = tmp.path().join("editor");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nwhile [ ! -e '{}' ]; do sleep 0.05; done\n",
            close.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = tmp.path().join("tyr-config.yml");
    let command = format!("editor:\n  command: ['{}', '{{file}}']\n", script.display());
    std::fs::write(&cfg, command).unwrap();
    let mut first = tyr_core::vcs::command_outside_repository(EXE)
        .args(["create", "note", "notes.md", "--title", "Edited", "--edit"])
        .current_dir(p)
        .env("NO_COLOR", "1")
        .env("TYR_CONFIG", &cfg)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    // Written before the editor opens.
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !read(p, "notes.md").contains("### Edited") {
        assert!(std::time::Instant::now() < until, "not written");
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    std::thread::sleep(std::time::Duration::from_millis(200));
    let meanwhile = creates_soon(p, "While editing");
    std::fs::write(&close, "").unwrap();
    assert!(first.wait().unwrap().success());
    assert!(meanwhile, "a writer waiting for the editor holds the lock");
    assert!(read(p, "notes.md").contains("### While editing"));
}

/// <tyr-item id="427499ab-be98-4cfb-9fa9-42545eb110b7" type="integrationtest">
/// A command waiting for the project's write lock says on standard error, after 1.5 s,
/// whom it waits for by pid and command line, and at its time limit (`TYR_LOCK_WAIT`)
/// fails with exit status 2 and an error naming the holder; once the lock is free it
/// writes.
/// <tyr-link type="verifies" target="feed83e4-197d-4f1a-affc-ab110a483501"></tyr-link>
/// <tyr-link type="verifies" target="5c3aadd9-aad5-4c05-aad1-af070bae8d4b"></tyr-link>
/// </tyr-item>
#[test]
fn a_writer_waiting_for_the_lock_names_the_holder() {
    let d = example();
    let p = d.path();
    let holder = tyr_core::lock::WriteLock::acquire(p).unwrap();
    let pid = std::process::id();
    let start = std::time::Instant::now();
    let args = ["set", "SW-BRK-1", "--title", "Held"];
    let r = tyr_env(p, &args, &[("TYR_LOCK_WAIT", "2")]);
    assert!(start.elapsed() >= std::time::Duration::from_secs(2));
    assert_eq!(r.code, 2, "{}", r.stderr);
    let named = format!("(pid {pid}: ");
    assert!(
        r.stderr.starts_with(&format!(
            "waiting for another tyr writing to this project {named}"
        )),
        "{}",
        r.stderr
    );
    assert!(
        r.stderr.contains(&format!(
            "error: another tyr held this project's write lock for the 2 s this write waited \
             {named}"
        )),
        "{}",
        r.stderr
    );
    assert!(!read(p, "requirements/software/brake-sw.md").contains("Held"));
    drop(holder);
    let r = tyr_env(p, &args, &[("TYR_LOCK_WAIT", "2")]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stderr.is_empty(), "{}", r.stderr);
}

/// <tyr-item id="5e463816-5571-48cf-82c9-343dbfe1aeb5" type="integrationtest">
/// `tyr move --under HEADING` puts items under a heading of their own document, up and down
/// past other headings of the same text, first under it, in the order given, or of another
/// document with `--to`; bytes and title level stay, the answer
/// says when the levels differ. One already there writes nothing and says so. Refused,
/// writing nothing: items of several files without `--to`, equal headings, a source file.
/// <tyr-link type="verifies" target="bebb5b27-ed56-46b5-a6c4-9fcdd7d6cf06"></tyr-link>
/// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
/// </tyr-item>
#[test]
fn move_items_under_a_heading() {
    let d = example();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let run = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let original = read(p, sw);
    let chapters = "\n## Tests\n\n## Limits\n\nIntro.\n\n## Tests\n";
    write_file(p, sw, &format!("{original}{chapters}"));
    let (one, two) = (
        original.find("\n```xml tyr\n<tyr-item").unwrap() + 1,
        "SW-BRK-1</tyr-field>",
    );
    assert!(original[one..].contains(two));

    // Down, past an equal heading: the line is that of the file as it was.
    let line = |t: &str, h: &str, n: usize| {
        let mut at = t.lines().enumerate().filter(|(_, l)| *l == h);
        (at.nth(n).unwrap().0 + 1).to_string()
    };
    let last = line(&read(p, sw), "## Tests", 1);
    let out = run(&[
        "move", "SW-BRK-1", "SW-BRK-2", "--under", "Tests", "--line", &last,
    ]);
    let mut lines = out.lines();
    let says = lines.next().unwrap();
    assert!(says.starts_with("moved SW-BRK-1 under Tests (in "), "{out}");
    let says = lines.next().unwrap();
    assert!(says.starts_with("moved SW-BRK-2 under Tests (in "), "{out}");
    assert!(says.contains("), after SW-BRK-1, "), "{out}");
    let t = read(p, sw);
    assert!(t.rfind("## Tests").unwrap() < t.find(two).unwrap(), "{t}");
    assert!(
        t.find(two).unwrap() < t.find("SW-BRK-2</tyr-field>").unwrap(),
        "{t}"
    );

    // There already: nothing is written.
    let there = [
        "move", "SW-BRK-1", "SW-BRK-2", "--under", "Tests", "--line", "9999",
    ];
    assert_eq!(tyr(p, &there).code, 2);
    let last = line(&t, "## Tests", 1);
    let there = [
        "move", "SW-BRK-1", "SW-BRK-2", "--under", "Tests", "--line", &last,
    ];
    let out = run(&there);
    assert!(out.contains("SW-BRK-1 is already under Tests"), "{out}");
    assert!(out.contains("; nothing written"), "{out}");
    let mut json = there.to_vec();
    json.extend(["--format", "json"]);
    assert_eq!(tyr(p, &json).json()["unchanged"], true);
    assert_eq!(read(p, sw), t);

    // Up, first and last; a title keeps its level.
    let out = run(&["move", "SW-BRK-2", "--under", "Limits", "--first"]);
    assert!(
        out.starts_with("moved SW-BRK-2 first under Limits, above its text, "),
        "{out}"
    );
    let out = run(&["move", "SW-BRK-1", "--under", "Limits"]);
    assert!(
        out.starts_with("moved SW-BRK-1 under Limits, after its text, "),
        "{out}"
    );
    let t = read(p, sw);
    let item = &original[one..];
    let item = &item[..item.find("</tyr-item>").unwrap()];
    assert!(t.contains(item), "{t}");
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors"), "{}", r.stdout);

    // Another document, and its level beside one there.
    let other = "requirements/software/lamps.md";
    write_file(p, other, "# Lamps\n\n## Rear lamp\n\n## Front lamp\n");
    run(&[
        "create",
        "sw_req",
        other,
        "--under",
        "Lamps",
        "--title",
        "L",
        "-f",
        "key=SW-LMP-1",
        "-f",
        "asil=B",
    ]);
    let out = run(&["move", "SW-BRK-1", "--to", other, "--under", "Lamps"]);
    assert!(
        out.starts_with("moved SW-BRK-1 under Lamps, after SW-LMP-1, "),
        "{out}"
    );
    assert!(
        out.contains("its title is level 3; SW-LMP-1 beside it is level 2"),
        "{out}"
    );
    let j = tyr(
        p,
        &[
            "move",
            "SW-BRK-1",
            "--under",
            "Rear lamp",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["moved"][0]["key"], "SW-BRK-1");
    assert_eq!(j["moved"][0]["place"]["under"], "Rear lamp");
    let t = read(p, other);
    assert_eq!(
        j["moved"][0]["place"]["line"].to_string(),
        line(&t, "## Rear lamp", 0)
    );

    let before = (read(p, sw), t);
    for (args, says) in [
        (
            &["SW-BRK-1", "SW-BRK-2", "--under", "Limits"][..],
            "in several files",
        ),
        (&["SW-BRK-2", "--under", "Tests"], "2 headings read 'Tests'"),
        (
            &["SW-BRK-2", "--under", "Limits", "--to", other],
            "no heading 'Limits'",
        ),
        (
            &["SW-BRK-2", "--under", "Limits", "--after", "SW-BRK-1"],
            "cannot be used with",
        ),
        (
            &["SW-BRK-2", "--after", "Limits"],
            "it is a heading of requirements/software/brake-sw.md",
        ),
        (&["4a31d54d", "--under", "Limits"], "is not one"),
    ] {
        let mut a = vec!["move"];
        a.extend(args);
        let r = tyr(p, &a);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    }
    assert_eq!((read(p, sw), read(p, other)), before);
}

/// <tyr-item id="1cac82a5-f0b5-4894-94d5-fe33c92702f4" type="integrationtest">
/// `tyr move --under` takes an item out of a source file into a document, written in its
/// style, and is refused, with every file as it was, where the item's type may not be.
/// <tyr-link type="verifies" target="bebb5b27-ed56-46b5-a6c4-9fcdd7d6cf06"></tyr-link>
/// </tyr-item>
#[test]
fn move_from_a_source_file_under_a_heading() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(
        p,
        "tyr-model.yaml",
        "items:\n  - name: note\n    paths: [src/**, docs/**]\n    fields:\n      - {name: key, type: string, unique: true}\n",
    );
    write_file(p, "docs/a.md", "# A\n\n## One\n\n## Two\n");
    write_file(p, "other/b.md", "# B\n");
    write_file(p, "src/x.py", "def f():\n    pass\n");
    let r = tyr(
        p,
        &[
            "create", "note", "src/x.py", "--title", "N", "-f", "key=N-1", "--line", "1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["move", "N-1", "--to", "other/b.md", "--under", "B"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("may not be in other/b.md"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, "other/b.md"), "# B\n");
    let r = tyr(p, &["move", "N-1", "--to", "docs/a.md", "--under", "One"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with("moved N-1 under One, docs/a.md:"),
        "{}",
        r.stdout
    );
    let t = read(p, "docs/a.md");
    assert!(t.find("N-1").unwrap() < t.find("## Two").unwrap(), "{t}");
    assert!(!read(p, "src/x.py").contains("tyr-item"));
}

/// <tyr-item id="a1d23ede-ab76-4830-a66b-9663458cc49c" type="integrationtest">
/// Where the runtime directory cannot be used (it cannot be created), every command that
/// writes, `tyr init`, `tyr check --fix` and `tyr projects add --local` too, is refused with exit status 2, naming the
/// path and `TYR_RUNTIME_DIR`, as `tyr pin` is, and changes no file. Commands that only
/// read, and a `tyr create` that only prints its item, work. `tyr projects add --local`
/// also works in a directory of no project.
/// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
/// </tyr-item>
#[test]
fn no_write_without_a_usable_runtime_directory() {
    let d = example();
    let p = d.path();
    let new = tempfile::tempdir().unwrap();
    // Below a file: it cannot be created, by an administrator either.
    let other = tempfile::tempdir().unwrap();
    let file = other.path().join("file");
    std::fs::write(&file, "").unwrap();
    let rt = file.join("rt");
    let env = [("TYR_RUNTIME_DIR", rt.to_str().unwrap())];
    // Something for `check --fix` to do.
    write_file(
        p,
        "requirements/software/more.md",
        "# More\n\n<tyr-item type=\"sw_req\">\n\n### No id yet\n\n</tyr-item>\n",
    );
    let sw = "requirements/software/brake-sw.md";
    let files = [
        sw,
        "requirements/software/more.md",
        "requirements/system/brake.md",
        "tyr-model.yaml",
    ];
    let before = files.map(|f| read(p, f));
    let model = before[3].clone() + "\n# More\n";
    let writes: &[&[&str]] = &[
        &["set", "SW-BRK-1", "--title", "Unlocked"],
        &["create", "sw_req", sw, "-f", "key=SW-BRK-#", "-f", "asil=B"],
        &["link", "SW-BRK-1", "SYS-BRK-2"],
        &["unlink", "SW-BRK-1", "SYS-BRK-1"],
        &["ref", "SW-BRK-1", "SW-BRK-2"],
        &["delete", "SW-BRK-1", "--force"],
        &["obsolete", "SW-BRK-1"],
        &["review", "SW-BRK-1"],
        &["move", "SW-BRK-1", "--after", "SW-BRK-2"],
        &["doc", sw, "--replace", "a", "--with", "b"],
        &["projects", "add", "--local", "."],
        &["check", "--fix"],
        &["model", "--content", &model],
    ];
    let refused = |r: &common::Run, what: &str| {
        assert_eq!(r.code, 2, "{what}: {}", r.stderr);
        assert!(
            r.stderr.starts_with(&format!(
                "error: nothing written, no write lock: cannot create {}: ",
                rt.display()
            )) && r
                .stderr
                .contains("; set `TYR_RUNTIME_DIR` to a private directory"),
            "{what}: {}",
            r.stderr
        );
    };
    for args in writes {
        refused(&tyr_env(p, args, &env), &args.join(" "));
    }
    refused(&tyr_env(new.path(), &["init"], &env), "init");
    assert_eq!(std::fs::read_dir(new.path()).unwrap().count(), 0);
    assert_eq!(files.map(|f| read(p, f)), before);
    let project = p.to_str().unwrap();
    let add = ["projects", "add", "--local", project];
    refused(&tyr_env(new.path(), &add, &env), "projects add");
    let r = tyr(new.path(), &add);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(new.path().join("tyr-projects.yml").is_file());
    // The pins say the same of the directory.
    let r = tyr_env(p, &["pin", "SW-BRK-1"], &env);
    assert_eq!(r.code, 2, "{}", r.stderr);
    let cause = format!("error: cannot create {}: ", rt.display());
    assert!(r.stderr.starts_with(&cause), "{}", r.stderr);

    let reads: &[&[&str]] = &[
        &["list"],
        &["show", "SW-BRK-1"],
        &["doc", sw],
        &["info"],
        &["coverage"],
        &["trace", "SW-BRK-1"],
        &["model"],
        &["model", "--check"],
        &["pins"],
        &["create", "sw_req", "-f", "key=SW-BRK-#", "-f", "asil=B"],
    ];
    for args in reads {
        let r = tyr_env(p, args, &env);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
    }
    let r = tyr_env(p, &["check"], &env);
    assert!(
        r.code == 1 && r.stdout.contains("missing-id"),
        "{}",
        r.stdout
    );
    assert_eq!(files.map(|f| read(p, f)), before);
}

/// <tyr-item id="05b99f65-22c3-47c2-9d88-cb81df4be7af" type="integrationtest" runs_on="linux, macos">
/// A write with a runtime directory others can write (mode 775) is refused and changes
/// nothing, naming the `chmod 700` command and `TYR_RUNTIME_DIR`; once it is private the
/// write goes on. Without any of the variables that place the directory (`env -i`, as in a
/// container) a write and `tyr init` work, with the lock in a directory of the temporary one
/// that has the account's number in its name.
/// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_shared_runtime_directory_is_refused_and_a_bare_environment_writes() {
    use std::os::unix::fs::PermissionsExt;
    let d = example();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let before = read(p, sw);
    let other = tempfile::tempdir().unwrap();
    let rt = other.path().join("rt");
    std::fs::create_dir(&rt).unwrap();
    let mode = |m| std::fs::set_permissions(&rt, std::fs::Permissions::from_mode(m)).unwrap();
    mode(0o775);
    let env = [("TYR_RUNTIME_DIR", rt.to_str().unwrap())];
    let args = ["set", "SW-BRK-1", "--title", "Shared"];
    let r = tyr_env(p, &args, &env);
    assert_eq!(r.code, 2, "{}", r.stderr);
    let rt = rt.display().to_string();
    // In quotes where the folder's name needs them.
    let word = match rt.contains('\\') {
        true => format!("'{rt}'"),
        false => rt.clone(),
    };
    let cause = format!(
        "{rt} is not a private directory (writable by others): `chmod 700 {word}` makes it \
         one, or set `TYR_RUNTIME_DIR` to a private directory, the same for every tyr\n"
    );
    assert_eq!(
        r.stderr,
        format!("error: nothing written, no write lock: {cause}")
    );
    assert_eq!(read(p, sw), before);
    let r = tyr_env(p, &["pin", "SW-BRK-1"], &env);
    assert_eq!(r.stderr, format!("error: {cause}"));
    mode(0o700);
    let r = tyr_env(p, &args, &env);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sw).contains("### Shared"));

    let tmp = other.path().join("tmp");
    let new = other.path().join("new");
    for dir in [&tmp, &new] {
        std::fs::create_dir(dir).unwrap();
    }
    let bare = |dir: &std::path::Path, args: &[&str]| {
        let o = std::process::Command::new(common::EXE)
            .args(args)
            .current_dir(dir)
            .env_clear()
            .env("TMPDIR", &tmp)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    };
    bare(p, &["set", "SW-BRK-1", "--title", "Bare"]);
    assert!(read(p, sw).contains("### Bare"));
    bare(&new, &["init"]);
    assert!(new.join("tyr-model.yaml").is_file());
    let uid = std::os::unix::fs::MetadataExt::uid(&std::fs::metadata(&tmp).unwrap());
    let locks = std::fs::read_dir(tmp.join(format!("tyr-uid-{uid}"))).unwrap();
    let locks = locks.flatten().map(|e| e.file_name());
    let locks = locks.filter(|n| n.to_string_lossy().ends_with(".lock"));
    assert_eq!(locks.count(), 2);
}

/// <tyr-item id="9cb641df-9ccf-4d14-8996-c2978a6e8526" type="integrationtest">
/// A copied item's id names neither item: `tyr set` and `tyr show` name both places, exit
/// with 2 and write nothing, and the check says what to do.
/// <tyr-link type="verifies" target="3c943c1a-272c-4d93-8361-747647f53bd3"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn a_copied_id_names_no_item() {
    let d = example();
    let p = d.path();
    let file = "requirements/software/brake-sw.md";
    let text = read(p, file);
    std::fs::write(p.join("requirements/software/copy.md"), &text).unwrap();
    let id = &text.split("<tyr-item id=\"").nth(1).unwrap()[..8];
    for args in [&["set", id, "status=draft"][..], &["show", id]] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{}", r.stderr);
        let says = format!("'{id}' is the id of 2 items: {file}:");
        assert!(r.stderr.contains(&says), "{}", r.stderr);
        assert!(r.stderr.contains("software/copy.md:"), "{}", r.stderr);
    }
    assert_eq!(read(p, file), text);
    let r = tyr(p, &["check"]);
    // The two are alike, so nothing is said to differ.
    let place = format!("also used at {file}:");
    assert!(r.stdout.contains(&place), "{}", r.stdout);
    assert!(!r.stdout.contains("differ"), "{}", r.stdout);
    let says = "or give this one an id of its own (remove `id=\"…\"` from its tag, then `tyr check --fix`)";
    assert!(r.stdout.contains(says), "{}", r.stdout);
    assert!(!r.stdout.contains("duplicate-unique-value"), "{}", r.stdout);
}

/// <tyr-item id="701e5bbf-d23b-4cb4-883d-de94bcae2b37" type="integrationtest">
/// With a relative `TYR_RUNTIME_DIR`, which would give each directory tyr starts in a lock of
/// its own, a write is refused, naming what to set, and makes no such directory; reading works.
/// <tyr-link type="verifies" target="d6e1ac44-9765-4fe7-8ffd-5d32899e4e34"></tyr-link>
/// </tyr-item>
#[test]
fn a_relative_runtime_directory_is_refused() {
    let d = example();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let before = read(p, sw);
    let env = [("TYR_RUNTIME_DIR", "rt")];
    let r = tyr_env(p, &["set", "SW-BRK-1", "--title", "Own lock"], &env);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert_eq!(
        r.stderr,
        "error: nothing written, no write lock: the runtime directory 'rt' is a relative path, \
         another directory wherever tyr starts; set `TYR_RUNTIME_DIR` to the absolute path of a \
         private directory, the same for every tyr\n"
    );
    assert_eq!(read(p, sw), before);
    assert_eq!(tyr_env(p, &["list"], &env).code, 0);
    assert!(!p.join("rt").exists());
}

/// <tyr-item id="e2ff5bfd-21c6-400b-b122-2217afbcd89a" type="integrationtest" runs_on="linux, macos">
/// A move that is refused before its first write leaves a link that leads nowhere at the file it names, which
/// reads as a file that is not there, and the item's file as it was.
/// <tyr-link type="verifies" target="7b0d2614-9079-42d6-a6ed-769a087c36a3"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_refused_move_leaves_a_link() {
    let d = example();
    let p = d.path();
    let code = concat!(
        "/// <tyr-item id=\"8aa15014-0a1b-4c2d-8e3f-000000000001\" type=\"note\">\n",
        "/// One\n///\n/// ```\n/// not closed\n/// </tyr-item>\nfn a() {}\n"
    );
    std::fs::write(p.join("a.rs"), code).unwrap();
    std::os::unix::fs::symlink("nowhere.md", p.join("link.md")).unwrap();
    let r = tyr(p, &["move", "8aa15014", "--to", "link.md"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    let to = std::fs::read_link(p.join("link.md")).unwrap();
    assert_eq!(to.to_str(), Some("nowhere.md"), "{}", r.stderr);
    assert_eq!(read(p, "a.rs"), code);
}

/// Everything under `dir`, links not followed: a file with its bytes, a link with where it leads.
#[cfg(any(unix, windows))]
fn all_under(dir: &std::path::Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let kind = p.symlink_metadata().unwrap().file_type();
        if kind.is_symlink() {
            let to = std::fs::read_link(&p).unwrap();
            out.insert(p, format!("-> {}", to.display()).into_bytes());
        } else if kind.is_dir() {
            out.extend(all_under(&p));
        } else {
            let bytes = std::fs::read(&p).unwrap();
            out.insert(p, bytes);
        }
    }
    out
}

/// <tyr-item id="4029c31c-e60d-4aee-997b-8b053be5e193" type="integrationtest" runs_on="linux, macos">
/// No command writes through a link below the project's root: one to a file inside or outside the
/// project, one that leads nowhere, a file behind a linked folder. Creating, moving an item or a
/// chapter there, and changing text there, alone or in a list, is refused with exit status 2,
/// naming the real file where there is one, and every file and link stays as it was. So is a
/// change of a model that is a link, and `init --force` on it. A project reached through a link
/// is written as any other.
/// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
/// <tyr-link type="verifies" target="af3051e2-63e0-491a-9aac-09e01caaa7e9"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn links_are_not_written_through() {
    use std::os::unix::fs::symlink;
    let d = example();
    let p = d.path();
    let out = tempfile::tempdir().unwrap();
    let outside = out.path().canonicalize().unwrap();
    std::fs::write(outside.join("o.md"), "# Out\n\nOld text.\n").unwrap();
    std::fs::write(
        p.join("plain.md"),
        "# Plain\n\nOld text.\n\n## Part\n\nMore.\n",
    )
    .unwrap();
    symlink("plain.md", p.join("in.md")).unwrap();
    symlink(outside.join("o.md"), p.join("out.md")).unwrap();
    symlink("nowhere.md", p.join("gone.md")).unwrap();
    symlink("requirements", p.join("ri")).unwrap();
    symlink(&outside, p.join("ro")).unwrap();
    symlink("no-folder", p.join("rn")).unwrap();
    let far = outside.join("o.md").display().to_string();
    let cases = [
        (
            "in.md",
            "'in.md' is a link to 'plain.md': change that file instead".to_string(),
        ),
        (
            "out.md",
            format!("'out.md' is a link to a file outside the project, {far}"),
        ),
        ("gone.md", "'gone.md' is a link that leads nowhere".into()),
        ("ri/new.md", "name the file as 'requirements/new.md'".into()),
        (
            "ro/new.md",
            format!(
                "a link to {}, a folder outside the project",
                outside.display()
            ),
        ),
        (
            "ro/o.md",
            format!(
                "a link to {}, a folder outside the project",
                outside.display()
            ),
        ),
        (
            "rn/new.md",
            "'rn/new.md' is in 'rn', a link that leads nowhere".into(),
        ),
    ];
    let before = (all_under(p), all_under(&outside));
    for (file, why) in &cases {
        let list = json!([
            {"file": "plain.md", "replace": "Old", "with": "New"},
            {"file": file, "add": "More."}
        ])
        .to_string();
        let calls: [(&[&str], &str); 6] = [
            (&["create", "note", file, "--title", "N"], ""),
            (&["move", "SW-BRK-1", "--to", file], ""),
            (&["doc", file, "--add", "More."], ""),
            (&["doc", file, "--replace", "Old", "--with", "New"], ""),
            (&["doc", "plain.md", "--move", "Part", "--to", file], ""),
            (&["doc", "--from", "-"], &list),
        ];
        for (args, input) in calls {
            let r = tyr_stdin(p, args, input);
            assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
            // A document outside is not read either, which is said first.
            let read = format!("'{file}' is a link to a file outside the project");
            assert!(
                r.stderr.contains(why) || r.stderr.contains(&read),
                "{args:?}: {}",
                r.stderr
            );
            assert!(before == (all_under(p), all_under(&outside)), "{args:?}");
        }
    }
    // The model, shared by a link.
    std::fs::rename(p.join("tyr-model.yaml"), outside.join("m.yaml")).unwrap();
    symlink(outside.join("m.yaml"), p.join("tyr-model.yaml")).unwrap();
    let before = (all_under(p), all_under(&outside));
    let why = format!(
        "'tyr-model.yaml' is a link to a file outside the project, {}: change",
        outside.join("m.yaml").display()
    );
    for args in [
        &[
            "model",
            "--replace",
            "name: Brake controller",
            "--with",
            "name: X",
        ][..],
        &["init", "--force"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(&why), "{args:?}: {}", r.stderr);
        assert!(before == (all_under(p), all_under(&outside)), "{args:?}");
    }
    // The other files are written as before, also where the project is reached by a link.
    let there = outside.join("project");
    symlink(p, &there).unwrap();
    let r = tyr(&there, &["set", "SW-BRK-1", "--title", "Through the root"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "requirements/software/brake-sw.md").contains("Through the root"));
}

/// <tyr-item id="2ecf731b-e837-448b-a0ff-6676fbde6515" type="integrationtest" runs_on="windows">
/// A junction, the link to a folder that Windows lets everybody make, counts as a link: no file
/// behind one is made or changed, whether it leads out of the project or not.
/// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
/// </tyr-item>
#[cfg(windows)]
#[test]
fn a_junction_is_not_written_through() {
    let d = example();
    let p = d.path();
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("o.md"), "# Out\n\nOld text.\n").unwrap();
    let inside = p.join("requirements");
    for (name, to) in [("ro", out.path()), ("ri", inside.as_path())] {
        let made = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .args([p.join(name).as_os_str(), to.as_os_str()])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
    }
    let before = (all_under(p), all_under(out.path()));
    for (file, why) in [
        ("ro/new.md", "a folder outside the project"),
        ("ro/o.md", "outside the project"),
        ("ri/new.md", "name the file as 'requirements/new.md'"),
    ] {
        for args in [
            &["create", "note", file, "--title", "N"][..],
            &["doc", file, "--add", "More."],
        ] {
            let r = tyr(p, args);
            assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
            assert!(r.stderr.contains(why), "{args:?}: {}", r.stderr);
            assert!(before == (all_under(p), all_under(out.path())), "{args:?}");
        }
    }
}

/// Mark `file` read-only; returns its permissions before.
fn set_read_only(file: &std::path::Path) -> std::fs::Permissions {
    let was = std::fs::metadata(file).unwrap().permissions();
    let mut now = was.clone();
    now.set_readonly(true);
    std::fs::set_permissions(file, now).unwrap();
    was
}

/// <tyr-item id="773b1179-9fa5-4e78-9b6d-1aa5cabb4d4d" type="integrationtest">
/// A file whose permissions mark it read-only is not changed, moved out of or into, or removed:
/// each command is refused with exit status 2, naming the file, and no file changes, also where
/// it is the last of the three files that `tyr set --query` changes. A model that is read-only is
/// neither edited nor replaced by `init --force`. Made writable, the file is changed again.
/// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
/// </tyr-item>
#[test]
fn read_only_files_are_refused() {
    let d = example();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let more = "requirements/software/more.md";
    let last = "requirements/software/zz.md";
    for (file, key) in [(more, "SW-BRK-7"), (last, "SW-BRK-8")] {
        let key = format!("key={key}");
        let args = [
            "create", "sw_req", file, "--title", "T", "-f", &key, "-f", "asil=B",
        ];
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let all = |args: &[&str], file: &str| {
        let before = all_under(p);
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
        let why = format!("'{file}' is read-only (its file permissions); make it writable");
        assert!(r.stderr.contains(&why), "{args:?}: {}", r.stderr);
        assert!(before == all_under(p), "{args:?}");
    };
    let was = set_read_only(&p.join(last));
    let by_query = ["set", "--query", "type == 'sw_req'", "status=review"];
    for args in [
        &["set", "SW-BRK-8", "--title", "X"][..],
        &by_query,
        &["obsolete", "SW-BRK-8"],
        &["delete", "SW-BRK-8"],
        &["delete", "SW-BRK-7", "SW-BRK-8"],
        &["move", "SW-BRK-8", "--to", sw],
        &["move", "SW-BRK-7", "--to", last],
        &["create", "note", last, "--title", "N"],
        &["doc", last, "--add", "Text."],
        &["doc", last, "--move", "T", "--to", more],
    ] {
        all(args, last);
    }
    std::fs::set_permissions(p.join(last), was).unwrap();
    let r = tyr(p, &by_query);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, last).contains("status=\"review\""));

    let model = p.join("tyr-model.yaml");
    let was = set_read_only(&model);
    let args = [
        "model",
        "--replace",
        "name: Brake controller",
        "--with",
        "name: X",
    ];
    all(&args, "tyr-model.yaml");
    all(&["init", "--force"], "tyr-model.yaml");
    std::fs::set_permissions(&model, was).unwrap();
    assert_eq!(tyr(p, &args).code, 0);
}

/// <tyr-item id="6eb6c703-195d-4855-b7a1-5b686bfa10a6" type="integrationtest">
/// `check --fix` leaves a read-only file as it is and names it in a note, while
/// the findings in it stay reported: its stale reference is not written, that of another file
/// is. Made writable, the file is fixed too, and nothing is noted.
/// <tyr-link type="verifies" target="bbba286c-3ee9-4ff2-85fb-03f160c1dc62"></tyr-link>
/// </tyr-item>
#[test]
fn fix_leaves_a_read_only_file() {
    let d = example();
    let p = d.path();
    let kept = "requirements/overview.md";
    let fixed = "requirements/software/brake-sw.md";
    let stale = |file: &str, text: &str| {
        let was = read(p, file);
        assert!(was.contains(text), "{was}");
        std::fs::write(p.join(file), was.replacen(text, "[Old](old.md)", 1)).unwrap();
    };
    stale(kept, "[SYS-BRK-1](system/brake.md#brake-on-pedal-press)");
    stale(fixed, "[SYS-BRK-2](../system/brake.md#brake-light)");
    let note = format!("note: not fixed: '{kept}' is read-only (its file permissions)");
    let (before, was) = (read(p, kept), set_read_only(&p.join(kept)));
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(
        r.stdout.matches(&note).count(),
        1,
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert!(
        r.stdout
            .contains(&format!("{fixed}: rewrote 1 reference\n")),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains(&format!("{kept}:")), "{}", r.stdout);
    assert_eq!(read(p, kept), before);
    assert!(!read(p, fixed).contains("[Old]"));

    std::fs::set_permissions(p.join(kept), was).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert!(!r.stdout.contains("not fixed"), "{}", r.stdout);
    assert!(!read(p, kept).contains("[Old]"));
}

/// <tyr-item id="9986b32c-1c96-4175-a6df-7369b8385af3" type="integrationtest" runs_on="linux, macos">
/// A document with mode 600 that an edit of a list emptied by moving its chapter out is back with
/// that mode when a later edit is refused, and the file made for the chapter is gone with its
/// folders.
/// <tyr-link type="verifies" target="ae3593c9-9da8-4ff5-b48b-9c9be7ab7b67"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn undo_gives_back_the_mode() {
    use std::os::unix::fs::PermissionsExt;
    let d = example();
    let p = d.path();
    let (file, text) = (p.join("own.md"), "## Own\n\nText.\n");
    std::fs::write(&file, text).unwrap();
    std::fs::set_permissions(&file, PermissionsExt::from_mode(0o600)).unwrap();
    let edits = serde_json::json!([
        {"file": "own.md", "move": "Own", "to": "new/deep/there.md"},
        {"file": "requirements/overview.md", "replace": "not there", "with": "x"}
    ]);
    let r = tyr_stdin(p, &["doc", "--from", "-"], &edits.to_string());
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("edit 2 of 2: ") && r.stderr.contains("; nothing was changed"));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let mode = file.metadata().unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(!p.join("new").exists());
}

/// <tyr-item id="de03b67d-7d26-4c08-a6f1-9dffc27c15a8" type="integrationtest">
/// After a write cut off, `tyr check` says so on standard error, each time, with the report
/// (text and JSON) and exit status as without it; the next write says it once, first, and does
/// what it was asked; a refused one says it too; then nothing says it. Another runtime
/// directory, which has a lock of its own, shows nothing.
/// <tyr-link type="verifies" target="6efbed66-22f5-4283-9184-1008b64c4937"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_cut_off_is_said_by_the_next_command() {
    let d = example();
    let p = d.path();
    let json = ["check", "--format", "json"];
    let before = [tyr(p, &["check"]), tyr(p, &json)];
    let sw = "requirements/software/brake-sw.md";
    common::cut_off(p, &[("requirements/overview.md", true), (sw, false)]);
    let said = format!(
        "warning: the last write (tyr set SW-BRK-2 key=SW-BRK-9) was cut off: \
         requirements/overview.md is written, {sw} is not; look at these files, then finish the \
         change or undo it\n"
    );
    for _ in 0..2 {
        for (args, was) in [(&["check"][..], &before[0]), (&json, &before[1])] {
            let r = tyr(p, args);
            assert_eq!((r.code, &r.stdout), (was.code, &was.stdout));
            assert_eq!(r.stderr, format!("{}{said}", was.stderr));
        }
    }
    let other = tempfile::tempdir().unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let private = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(other.path(), private).unwrap();
    }
    let env = [("TYR_RUNTIME_DIR", other.path().to_str().unwrap())];
    assert!(!tyr_env(p, &["check"], &env).stderr.contains("cut off"));

    let r = tyr(p, &["set", "SW-BRK-1", "status=nonsense"]);
    assert!(r.code == 2 && r.stderr.starts_with(&said), "{}", r.stderr);
    let r = tyr(p, &["set", "SW-BRK-1", "status=draft"]);
    assert_eq!((r.code, r.stderr), (0, said));
    for args in [&["check"][..], &["set", "SW-BRK-1", "status=approved"]] {
        assert!(!tyr(p, args).stderr.contains("cut off"));
    }
}

/// <tyr-item id="151a336f-be45-4ff2-a468-2066a8ffbcc2" type="integrationtest">
/// `tyr model` says how many lines a change of the model adds and removes, with `--check` too;
/// one that replaces the whole file without `--expected` says how to have it refused over
/// somebody else's change, one that adds alone or gives the hash does not, and with an old
/// hash nothing is written.
/// <tyr-link type="verifies" target="eea5b798-13dc-4ce0-9996-c1792659452c"></tyr-link>
/// </tyr-item>
#[test]
fn a_model_change_says_its_lines() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let old = "# Ours\nitems:\n  - name: req\n  - name: test\n";
    write_file(p, "tyr-model.yaml", old);
    let run = |args: &[&str]| {
        let r = tyr(p, &[&["model"], args].concat());
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    let whole = "items:\n  - name: need\n  - name: test\n";
    assert_eq!(
        run(&["--content", whole, "--check"]),
        "valid, not written: tyr-model.yaml, 1 line added, 2 removed (2 item types, 0 link rules)\n"
    );
    assert_eq!(read(p, "tyr-model.yaml"), old);
    let r = run(&["--raw", "--format", "json"]);
    let hash = serde_json::from_str::<serde_json::Value>(&r).unwrap()["hash"]
        .as_str()
        .unwrap()
        .to_string();
    let said = run(&["--content", whole]);
    assert!(
        said.contains("; `tyr model --content TEXT --expected HASH`, with the hash that"),
        "{said}"
    );
    let r = tyr(p, &["model", "--content", old, "--expected", &hash]);
    assert!(
        r.code != 0 && r.stderr.contains("changed since"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, "tyr-model.yaml"), whole);
    for args in [
        &["--content", &format!("{whole}  - name: note\n")][..],
        &["--replace", "  - name: note\n", "--with", ""],
    ] {
        let said = run(args);
        assert!(!said.contains("--expected"), "{said}");
    }
    let said = run(&["--replace", "  - name: test\n", "--with", ""]);
    assert!(
        said.starts_with("changed: tyr-model.yaml, 1 line removed (1 item type, 0 link rules)\n"),
        "{said}"
    );
}
