//! `tyr set`: fields, title and text.

use super::*;

/// <tyr-item id="e3ce78cc-7724-4143-bbea-a0ea601c62ce" type="integrationtest">
/// `tyr set` changes, adds and removes fields as attributes and as `<tyr-field>` nodes,
/// keeps the rest of the file, refuses what the model does not allow without writing
/// anything, and reports in text and JSON.
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// </tyr-item>
#[test]
fn set_fields() {
    let d = example();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let before = read(p, sw);
    let r = tyr(p, &["set", "SW-BRK-1", "status=review", "latency_ms=12"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("changed: SW-BRK-1 "), "{}", r.stdout);
    assert!(
        r.stdout.contains("status: approved → review"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("latency_ms: 10 → 12"), "{}", r.stdout);
    let after = read(p, sw);
    assert!(
        after.contains(r#"asil="D" status="review" latency_ms="12">"#),
        "{after}"
    );
    // Only that line changed.
    let changed: Vec<(&str, &str)> = before
        .lines()
        .zip(after.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");

    // The key is a field node and stays one.
    let r = tyr(p, &["set", "SW-BRK-1", "key=SW-BRK-9"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sw).contains("<tyr-field name=\"key\">SW-BRK-9</tyr-field>"));
    let r = tyr(p, &["show", "SW-BRK-9"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    // Removed and added back; the same value again is no change.
    tyr(p, &["set", "SW-BRK-9", "latency_ms="]);
    assert!(!read(p, sw).contains("latency_ms"));
    let r = tyr(p, &["set", "SW-BRK-9", "status=review"]);
    assert!(r.stdout.starts_with("unchanged: "), "{}", r.stdout);
    let j = tyr(p, &["set", "SW-BRK-9", "latency_ms=5", "--format", "json"]).json();
    assert_eq!(j["changed"][0]["name"], "latency_ms");
    assert!(j["changed"][0].get("old").is_none());
    assert_eq!(j["changed"][0]["new"], "5");
    assert_eq!(tyr(p, &["check"]).code, 0);

    // Refused, and nothing written.
    let now = read(p, sw);
    for (args, msg) in [
        (
            &["set", "SW-BRK-9", "status=nope"][..],
            "not one of the allowed values",
        ),
        (&["set", "SW-BRK-9", "key=SW-BRK-2"], "must be unique"),
        (&["set", "SW-BRK-9", "asil="], "required"),
        (&["set", "SW-BRK-9", "colour=red"], "has no field 'colour'"),
        (&["set", "SW-BRK-9", "obsolete=true"], "tyr obsolete"),
        (&["set", "SW-BRK-9", "type=sys_req"], "not a field"),
        (&["set", "SW-BRK-9", "latency_ms=-1"], "latency_ms"),
        (&["set", "SW-BRK-9", "status"], "name=value"),
        (&["set", "SW-BRK-9", "status=draft", "asil=X"], "asil"),
        (
            &["set", "CUS-BRK-1", "priority=must"],
            "tyr/brake-customer-reqs",
        ),
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    assert_eq!(read(p, sw), now, "nothing written");
}

/// <tyr-item id="b63ec81d-d76a-4cad-aea9-e7c204a16acd" type="integrationtest">
/// `tyr set` changes an item's title and a piece of its text, in Markdown and in a source
/// comment (a line break given without the comment marker, and one added with it), keeps the
/// rest of the file, lists `text` among the changed fields, and refuses text that is
/// missing (naming the field that holds it), ambiguous or touches a tag, a title with a
/// field as its source, and an incomplete pair, without writing anything.
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn set_title_and_text() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    let before = read(p, sys);
    let j = tyr(
        p,
        &[
            "set",
            "SYS-BRK-1",
            "--title",
            "Brake when the pedal is pressed",
            "--replace",
            "presses the brake pedal.",
            "--with",
            "presses the brake pedal,\nwithin 100 ms.",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["changed"][0]["name"], "title");
    assert_eq!(j["changed"][0]["new"], "Brake when the pedal is pressed");
    assert_eq!(j["changed"][1], json!({"name": "text"}), "{j}");
    assert_eq!(j["text_changed"], true);
    let after = read(p, sys);
    assert!(
        after.contains("### Brake when the pedal is pressed\n")
            && after.contains("presses the brake pedal,\nwithin 100 ms.\n"),
        "{after}"
    );
    // Only the title line and the sentence changed.
    assert_eq!(after.lines().count(), before.lines().count() + 1, "{after}");
    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(r.stdout.contains("within 100 ms."), "{}", r.stdout);

    // A Python comment: matched across lines without `#`, continued with it.
    let py = "tests/test_light.py";
    let r = tyr(
        p,
        &[
            "set",
            "4a31d54d",
            "--replace",
            "actuator command.",
            "--with",
            "actuator command,\nwithin one cycle.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("text changed"), "{}", r.stdout);
    assert!(
        read(p, py).contains(
            "    # The brake light output follows the actuator command,\n    # within one cycle.\n"
        ),
        "{}",
        read(p, py)
    );
    let r = tyr(
        p,
        &[
            "set",
            "4a31d54d",
            "--replace",
            "command,\nwithin",
            "--with",
            "command within",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, py).contains("actuator command within one cycle.\n"));
    assert_eq!(tyr(p, &["check"]).code, 0);

    // Refused, and nothing written.
    let (s0, p0) = (read(p, sys), read(p, py));
    for (args, msg) in [
        (
            &[
                "set",
                "SYS-BRK-1",
                "--replace",
                "no such words",
                "--with",
                "x",
            ][..],
            "not in the text",
        ),
        (
            &["set", "SYS-BRK-1", "--replace", "e", "--with", "x"],
            "occurs",
        ),
        (
            &[
                "set",
                "SYS-BRK-1",
                "--replace",
                "functional safety",
                "--with",
                "x",
            ],
            "the text to replace is not in the text of SYS-BRK-1; it is in field 'standard', \
             which `--replace` does not change (`tyr set SYS-BRK-1 --field standard=VALUE`)",
        ),
        (
            &["set", "4a31d54d", "--replace", "verifies", "--with", "x"],
            "not in the text",
        ),
        (
            &[
                "set",
                "SYS-BRK-1",
                "--replace",
                "brakes",
                "--with",
                "<tyr-link/>",
            ],
            "tyr tags",
        ),
        (&["set", "SYS-BRK-1", "--replace", "brakes"], "--with"),
        (&["set", "SYS-BRK-1", "--title", ""], "empty"),
        (
            &["set", "SYS-BRK-1", "status=nope", "--title", "Other"],
            "status",
        ),
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    assert_eq!((read(p, sys), read(p, py)), (s0, p0), "nothing written");
}

/// <tyr-item id="a8d37d91-f25b-464f-81dd-4d589aefe189" type="integrationtest">
/// A url field in the brake example: shown as title <url> by show, with title and address
/// in JSON, reached by a query, checked by set; --no-mouse is accepted and tyr config
/// shows the mouse setting and how often the tree is walked (15 s unless set).
/// <tyr-link type="verifies" target="d9b4400a-fca1-413a-ac37-9f2eb8d19554"></tyr-link>
/// <tyr-link type="verifies" target="b9a83248-5b50-412d-a7bf-33bd136f1219"></tyr-link>
/// <tyr-link type="verifies" target="e7316939-68fb-43d0-a114-6c54b86d6ad5"></tyr-link>
/// </tyr-item>
#[test]
fn url_fields() {
    let d = example();
    let p = d.path();
    let url = "https://en.wikipedia.org/wiki/ISO_26262";
    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout
            .contains(&format!("standard: ISO 26262 functional safety <{url}>")),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(j["fields"]["standard"]["url"], url);
    assert_eq!(
        j["fields"]["standard"]["title"],
        "ISO 26262 functional safety"
    );
    let r = tyr(p, &["list", "-q", "standard.url.contains(\"ISO_26262\")"]);
    assert!(
        r.stdout.contains("SYS-BRK-1") && !r.stdout.contains("SYS-BRK-2"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["check"]).code, 0);
    let r = tyr(p, &["set", "SYS-BRK-2", "standard=see ISO 26262"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is not a link"), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-2",
            "standard=[ISO 26262](https://www.iso.org/standard/68388.html)",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "requirements/system/brake.md").contains(
        "<tyr-field name=\"standard\">[ISO 26262](https://www.iso.org/standard/68388.html)</tyr-field>"
    ));
    if cfg!(feature = "tui") {
        let r = tyr(p, &["tui", "NOPE-1", "--no-mouse"]);
        assert!(
            r.stderr.contains("no item, file or directory"),
            "{}",
            r.stderr
        );
    }
    let r = tyr(p, &["config"]);
    assert!(r.stdout.contains("TUI mouse on"), "{}", r.stdout);
    assert!(r.stdout.contains("Walk every 15 s"), "{}", r.stdout);
    std::fs::create_dir_all(p.join(".no-user-config")).unwrap();
    std::fs::write(
        p.join(".no-user-config/tyr-config.yml"),
        "tui:\n  mouse: false\nwatch:\n  walk_every: 60\n",
    )
    .unwrap();
    let r = tyr(p, &["config"]);
    assert!(r.stdout.contains("TUI mouse off"), "{}", r.stdout);
    assert!(r.stdout.contains("Walk every 60 s"), "{}", r.stdout);
    let r = tyr(p, &["config", "--format", "json"]);
    assert!(r.stdout.contains(r#""walk_every": 60"#), "{}", r.stdout);
}

/// <tyr-item id="892866c7-1e88-4e1e-a9a6-453b842e1a47" type="integrationtest">
/// `tyr set --text` and `--replace` change an item whose text has a line ending in spaces
/// and several blank lines in a row, given as `tyr show` prints it: only the line changed is
/// written, in Markdown and in a source comment.
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn set_text_with_trailing_spaces() {
    let d = example();
    let p = d.path();
    let file = "requirements/system/brake.md";
    let before = read(p, file).replace(
        "- while the pedal is pressed;",
        "- while the pedal is pressed;  ",
    );
    let before = before.replace("### ", "\n\n### ");
    std::fs::write(p.join(file), &before).unwrap();
    let text = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json()["data"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!text.contains("pressed;  "), "{text}");
    let new = text.replace("emergency stop", "emergency brake");
    assert_ne!(new, text);
    let r = tyr(p, &["set", "SYS-BRK-2", "--text", &new]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let once = |s: &str| s.replacen("emergency stop", "emergency brake", 1);
    let at = before.find("while the pedal is pressed;  ").unwrap();
    let start = before[..at].rfind("<tyr-item").unwrap();
    let want = format!("{}{}", &before[..start], once(&before[start..]));
    assert_eq!(read(p, file), want);
}

/// <tyr-item id="2d7f4a9c-8b1e-4c63-9e05-6a3b8d1f7c42" type="integrationtest">
/// `tyr set` applies several replacements from `--from` in order and shows the changed
/// lines; when one fails nothing is written and the failing one is named; `--text` replaces
/// the whole text, also from standard input, and with `--title` the text below the title;
/// without a heading of its own it keeps the heading title and replaces the text below it.
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn set_several_edits_and_the_whole_text() {
    let d = example();
    let p = d.path();
    let file = "requirements/system/brake.md";
    let edits = p.join("edits.json");
    std::fs::write(
        &edits,
        json!([
            {"replace": "while the pedal is pressed", "with": "while the pedal is pressed by more than 5 %"},
            {"replace": "by more than 5 %", "with": "by more than 5 % of its travel"},
        ])
        .to_string(),
    )
    .unwrap();
    let r = tyr(p, &["set", "SYS-BRK-2", "--from", edits.to_str().unwrap()]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("- - while the pedal is pressed;")
            && r.stdout
                .contains("+ - while the pedal is pressed by more than 5 % of its travel;"),
        "{}",
        r.stdout
    );
    let now = read(p, file);
    std::fs::write(
        &edits,
        json!([
            {"replace": "emergency stop", "with": "emergency brake"},
            {"replace": "not there", "with": "x"},
        ])
        .to_string(),
    )
    .unwrap();
    let r = tyr(p, &["set", "SYS-BRK-2", "--from", edits.to_str().unwrap()]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("`edits` entry 2 of 2") && r.stderr.contains("nothing was changed"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, file), now, "nothing written");

    let r = tyr_stdin(
        p,
        &["set", "SYS-BRK-2", "--text", "-", "--format", "json"],
        "### Brake light\n\nThe brake controller **shall** light the brake light while braking.\n",
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["text_changed"], true, "{j}");
    assert!(
        j["lines"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l == "+ The brake controller **shall** light the brake light while braking."),
        "{j}"
    );
    let text = read(p, file);
    assert!(
        text.contains("while braking.") && !text.contains("emergency"),
        "{text}"
    );
    // With --title, --text is the text below it; a heading in it as well is refused.
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-2",
            "--title",
            "Light",
            "--text",
            "## Light\n\nx",
        ],
    );
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("the title is given twice"),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-2",
            "--title",
            "Light",
            "--text",
            "The lamp shall glow.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, file);
    assert!(
        text.contains("### Light\n\nThe lamp shall glow.\n"),
        "{text}"
    );
    // Without --title and without a heading, --text is the text below the heading title,
    // which stays.
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-2",
            "--text",
            "The lamp shall glow red. It shall not blink.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, file);
    assert!(
        text.contains("### Light\n\nThe lamp shall glow red. It shall not blink.\n"),
        "{text}"
    );
    let j = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json();
    assert_eq!(j["title"], "Light", "{j}");
    // An underlined title stays too; a text starting with a heading of any level is the
    // whole text, its heading the new title.
    std::fs::write(
        p.join(file),
        read(p, file).replace("### Light\n", "Light\n-----\n"),
    )
    .unwrap();
    let r = tyr(
        p,
        &["set", "SYS-BRK-2", "--text", "The lamp shall glow amber."],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, file);
    assert!(
        text.contains("Light\n-----\n\nThe lamp shall glow amber.\n"),
        "{text}"
    );
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-2",
            "--text",
            "# Lamp\n\nThe lamp shall glow.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json();
    assert_eq!(j["title"], "Lamp", "{j}");
}

/// <tyr-item id="e8e7f211-7cbc-40aa-aa94-dbef2c7ae6cf" type="integrationtest">
/// `tyr set` whose field cannot be written after another field or the title was puts the
/// file back as it was, byte for byte, and says that nothing was changed; so does a
/// document's field.
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// <tyr-link type="verifies" target="bbbdefa5-8f88-4a56-b7b0-9cd1e274008d"></tyr-link>
/// </tyr-item>
#[test]
fn set_puts_the_file_back_when_a_later_field_fails() {
    let d = example();
    let p = d.path();
    let file = "requirements/system/extra.md";
    let text = concat!(
        "# Extra\r\n\r\n```xml tyr\r\n",
        "<tyr-item id=\"565a520e-3d05-4a00-98d1-f0f32dafdc63\" type=\"sys_req\" key=\"SYS-BRK-90\" asil=\"QM\"/>\r\n",
        "```\r\n",
    );
    std::fs::write(p.join(file), text).unwrap();
    // `status` is an attribute, written first; `standard` is shown, a node the
    // self-closing item has no body for.
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-90",
            "status=review",
            "standard=https://example.com/x",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("field 'standard'")
            && r.stderr.contains("no body")
            && r.stderr.contains("nothing was changed"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, file), text, "the file as it was");

    // With `title` and `text` the title is written first, then taken back.
    let brake = "requirements/system/brake.md";
    let was = read(p, brake);
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-2",
            "--title",
            "Lamp",
            "--text",
            "Some text.",
            "bogus=1",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("no field 'bogus'") && r.stderr.contains("nothing was changed"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, brake), was, "the title taken back");

    // A document's second field, a line break in a string the write refuses.
    let r = tyr(p, &["set", brake, "status=draft", "owner=a\nb"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("field 'owner'") && r.stderr.contains("nothing was changed"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, brake), was, "the document as it was");
}

/// <tyr-item id="7341f729-0aa2-4124-a80c-3e4f40d437e3" type="integrationtest">
/// `tyr set` whose first write fails says why as it did when that write was tried before
/// writing, and leaves the file untouched, its bytes and its time: a `--replace` not in
/// the text, a `--text` with a tag (with the hint on giving parts with `edits`), and a
/// `--title` with a tag given with a field.
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn set_fails_before_its_first_write() {
    let d = example();
    let p = d.path();
    let brake = path(p, "requirements/system/brake.md");
    let was = std::fs::read(&brake).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
    let cases: [(&[&str], &str); 3] = [
        (
            &["--replace", "not there", "--with", "x"],
            "error: the text to replace is not in the text of SYS-BRK-2\n",
        ),
        // A text under the item's heading: the heading is kept, and the whole is put
        // back, which is the file as it was.
        (
            &["--text", "Some <tyr-link/> text."],
            "change fields with `set` and links with `link` and `unlink`; nothing was changed\n",
        ),
        (
            &["--title", "Lamp <tyr-item>", "status=draft"],
            "error: the text may not contain tyr tags other than",
        ),
    ];
    for (args, says) in cases {
        let f = std::fs::File::options().write(true).open(&brake).unwrap();
        f.set_modified(old).unwrap();
        drop(f);
        let r = tyr(p, &[&["set", "SYS-BRK-2"], args].concat());
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
        assert_eq!(
            r.stderr.matches("nothing was changed").count(),
            usize::from(args[0] == "--text"),
            "{}",
            r.stderr
        );
        assert_eq!(std::fs::read(&brake).unwrap(), was, "{args:?}");
        let time = std::fs::metadata(&brake).unwrap().modified().unwrap();
        assert_eq!(time, old, "{args:?}: written again");
    }
}

/// <tyr-item id="e60502be-d77d-44f6-a7c0-332a97d00a08" type="integrationtest">
/// A text may name a tyr tag as code within a line, in an item and in a document's text, and a
/// text that does can be changed; a tag that tyr reads (as text, alone on its line between
/// backticks, or in an `xml tyr` block) is refused, also in a new file.
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn a_tag_as_code_is_text() {
    let d = example();
    let p = d.path();
    let doc = "requirements/system/brake.md";
    let r = tyr(
        p,
        &["set", "SYS-BRK-2", "--text", "An `<tyr-item>` is one."],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let with = ["--with", "An `<tyr-item>` or `</tyr-item>`"];
    let r = tyr(
        p,
        &[
            &["set", "SYS-BRK-2", "--replace", "An `<tyr-item>`"][..],
            &with,
        ]
        .concat(),
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["doc", doc, "--add", "Written as `<tyr-item>`."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, doc);
    assert!(text.contains("An `<tyr-item>` or `</tyr-item>` is one."));
    let r = tyr(p, &["doc", doc, "--add", "Written as <tyr-item>."]);
    assert!(
        r.stderr.contains("unless as code within a line of text"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, doc), text);
    // One the parser reads is refused, also where there is no item yet to compare with.
    let block = "```xml tyr\n<tyr-item id=\"0a\" type=\"sys_req\">\n```\n\nX.";
    for (file, text) in [(doc, block), ("new.md", block), ("new.md", "`<tyr-item>`")] {
        let r = tyr(p, &["doc", file, "--add", text]);
        assert!(r.stderr.contains("within a line of text"), "{}", r.stderr);
    }
    assert!(!p.join("new.md").exists());
}

/// <tyr-item id="b109d62b-7f11-41c6-8114-37f1b3c00890" type="integrationtest">
/// `set` and `create` on a multiple field: `=` replaces, `+=` adds and `-=` removes, adding
/// a value already there or removing one that is not changes nothing, and each mistake is
/// refused with what to type; the file holds the values in the model's order.
/// <tyr-link type="verifies" target="7c2584fc-10f7-47f2-9ec7-5fe171caa675"></tyr-link>
/// </tyr-item>
#[test]
fn set_multiple_fields() {
    let d = market_project();
    let p = d.path();
    assert!(read(p, "reqs.md").contains(r#"market="eu, uk""#));
    let set = |args: &[&str]| {
        let mut a = vec!["set"];
        a.extend(args);
        a.extend(["--format", "json"]);
        tyr(p, &a)
    };
    let r = set(&["R-1", "market+=us"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let c = &r.json()["changed"][0];
    assert_eq!(
        (c["old"].as_str(), c["new"].as_str()),
        (Some("eu, uk"), Some("eu, uk, us"))
    );
    assert_eq!(c["added"], serde_json::json!(["us"]));
    let r = set(&["R-1", "market-=eu,uk"]);
    assert_eq!(
        r.json()["changed"][0]["removed"],
        serde_json::json!(["eu", "uk"])
    );
    assert!(read(p, "reqs.md").contains(r#"market="us""#));
    // Repeating a call changes nothing.
    for again in ["market+=us", "market-=eu", "market=us"] {
        let r = set(&["R-1", again]);
        assert_eq!(r.code, 0, "{again}: {}", r.stderr);
        assert_eq!(r.json()["changed"], serde_json::json!([]), "{again}");
    }
    let r = tyr(p, &["set", "R-1", "market=uk,eu"]);
    assert!(
        r.stdout.contains("market: us → eu, uk  (+eu +uk -us)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["set", "R-1", "market=eu,uk,"]);
    assert!(r.stdout.contains("unchanged"), "{}", r.stdout);
    // Removing every value removes the field.
    assert_eq!(set(&["R-1", "market-=eu,uk"]).code, 0);
    assert!(!read(p, "reqs.md").contains("market="));

    // `=` and `-=` repair a value the model refuses.
    let bad = read(p, "reqs.md").replacen(r#"key="R-2""#, r#"key="R-2" market="eu, xx""#, 1);
    std::fs::write(p.join("reqs.md"), bad).unwrap();
    assert_eq!(set(&["R-2", "market-=xx"]).code, 0);
    assert!(read(p, "reqs.md").contains(r#"market="eu""#));
    let bad = read(p, "reqs.md").replacen(r#"market="eu""#, r#"market="eu, xx""#, 1);
    std::fs::write(p.join("reqs.md"), bad).unwrap();
    assert_eq!(set(&["R-2", "market=uk"]).code, 0);
    assert_eq!(set(&["R-2", "market="]).code, 0);

    // Refusals.
    for (args, want) in [
        (vec!["R-1", "market+=xx"], "'xx' is not one of"),
        (
            vec!["R-1", "asil+=A"],
            "asil=VALUE (+= and -= are for multiple fields)",
        ),
        (vec!["R-1", "market=eu", "market+=uk"], "say it once"),
    ] {
        let r = tyr(p, &[&["set"][..], &args].concat());
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains(want), "{args:?}: {}", r.stderr);
    }
    let r = tyr(
        p,
        &[
            "create",
            "req",
            "reqs.md",
            "--title",
            "N",
            "-f",
            "key=R-3",
            "-f",
            "market-=eu",
        ],
    );
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no values to remove from 'market'"),
        "{}",
        r.stderr
    );
    let new = |more: &[&str]| {
        let mut a = vec!["create", "req", "reqs.md", "--title", "N", "-f", "key=R-3"];
        a.extend(more);
        tyr(p, &a)
    };
    let r = new(&["-f", "asil-=A"]);
    assert!(
        r.stderr.contains("+= and -= are for multiple fields"),
        "{}",
        r.stderr
    );
    let r = new(&["-f", "market=eu", "-f", "market=uk"]);
    assert!(r.stderr.contains("say it once"), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "create",
            "req",
            "reqs.md",
            "--title",
            "N",
            "-f",
            "key=R-3",
            "-f",
            "market+=us,eu",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "reqs.md").contains(r#"market="eu, us""#));

    // Completion offers values after a comma, and after -= the values the item has.
    let c = complete(p, &["tyr", "set", "R-3", "market=eu,"]);
    assert!(c.contains(&"market=eu,uk".to_string()), "{c:?}");
    let c = complete(p, &["tyr", "set", "R-3", "market-="]);
    assert_eq!(c, ["market-=eu", "market-=us"]);
    let c = complete(p, &["tyr", "set", "R-3", "market+="]);
    assert_eq!(c, ["market+=uk"]);
    assert!(complete(p, &["tyr", "set", "R-3", "asil-="]).is_empty());
    assert!(complete(p, &["tyr", "create", "req", "-f", "market-="]).is_empty());
    let c = complete(p, &["tyr", "create", "req", "-f", "market+="]);
    assert_eq!(c.len(), 3, "{c:?}");
}

/// <tyr-item id="5d9c2e7a-b4f1-4a36-8e0c-6f2a1b9d4c85" type="integrationtest">
/// Fields of several lines are written with the item's closing tags: a Markdown value
/// between two tag blocks, from standard input; a text value inside the block, from a
/// file; each line of a value in a source comment with its marker. `show` prints them as
/// blocks, `check` warns of a heading in a Markdown value, `create` sets one, a value with
/// `<tyr-` is refused, and removing the fields leaves the file as it was.
/// <tyr-link type="verifies" target="9f34370f-20fb-4bce-9466-6effe82bd3b6"></tyr-link>
/// </tyr-item>
#[test]
fn fields_of_several_lines_are_written() {
    let ex = example();
    let p = ex.path();
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model)
        .unwrap()
        .replace(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            "      - {name: latency_ms, type: {type: float, min: 0}}\n      - {name: rationale, type: markdown}\n      - {name: notes, type: text}\n",
        )
        .replace(
            "  - name: test\n    files: [cpp, py, rust]\n",
            "  - name: test\n    files: [cpp, py, rust]\n    fields:\n      - {name: steps, type: markdown}\n",
        );
    std::fs::write(&model, m).unwrap();
    let f = "requirements/software/brake-sw.md";
    let original = read(p, f);

    let r = tyr_stdin(
        p,
        &["set", "SW-BRK-2", "rationale=@-"],
        "Follow the **actuator**:\n\n- drivers behind react\n- a held pedal is not enough\n",
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("  rationale: + Follow the **actuator**: … (4 lines)"),
        "{}",
        r.stdout
    );
    let notes = p.join("notes.txt");
    std::fs::write(&notes, "one\n  two\nthree\n").unwrap();
    let r = tyr(
        p,
        &["set", "SW-BRK-2", &format!("notes=@{}", notes.display())],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, f);
    assert!(
        text.contains(concat!(
            "```xml tyr\n<tyr-field name=\"rationale\">\n```\n\n",
            "Follow the **actuator**:\n\n- drivers behind react\n- a held pedal is not enough\n\n",
            "```xml tyr\n</tyr-field>\n<tyr-field name=\"notes\">\none\n  two\nthree\n</tyr-field>\n",
            "<tyr-field name=\"key\">SW-BRK-2</tyr-field>\n",
        )),
        "{text}"
    );
    let j = tyr(p, &["show", "SW-BRK-2", "--format", "json"]).json();
    assert_eq!(
        j["fields"]["rationale"],
        json!("Follow the **actuator**:\n\n- drivers behind react\n- a held pedal is not enough")
    );
    assert!(
        !j["data"].as_str().unwrap().contains("actuator**"),
        "not the item's text"
    );
    let r = tyr(p, &["show", "SW-BRK-2"]);
    assert!(
        r.stdout
            .contains("  notes:\n      one\n        two\n      three\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains(" 0 errors, "), "{}", r.stdout);
    // In the document view, under the item's text; in a table, its first 80 characters.
    let m = read(p, "tyr-model.yaml").replace(
        "after: [asil, latency_ms] # on a line below the text",
        "after: [asil, rationale]",
    );
    std::fs::write(&model, m).unwrap();
    let r = tyr(p, &["show", "SW-BRK-2", "--use-layout", "--plain"]);
    assert!(
        r.stdout.contains("▌ asil B\n")
            && r.stdout.contains("▌ rationale\n")
            && r.stdout.contains("▌   Follow the **actuator**:\n")
            && r.stdout.contains("▌   - drivers behind react\n"),
        "{}",
        r.stdout
    );
    // `doc` names the kind of a value of several lines, which the UIs draw as a block.
    let j = tyr(
        p,
        &[
            "doc",
            "requirements/software/brake-sw.md",
            "--item-text",
            "--format",
            "json",
        ],
    )
    .json();
    let after = (j["parts"].as_array().unwrap().iter())
        .find_map(|x| {
            (x["item"]["item"] == "SW-BRK-2").then(|| x["item"]["placed"]["after"].clone())
        })
        .unwrap();
    assert_eq!(after[1]["name"], "rationale");
    assert_eq!(after[1]["kind"], "markdown");
    assert!(after[0].get("kind").is_none(), "{after}");
    tyr(
        p,
        &[
            "set",
            "SW-BRK-2",
            &format!("rationale={}\n\nmore", "word ".repeat(30)),
        ],
    );
    let r = tyr(
        p,
        &[
            "ref",
            "requirements/overview.md",
            "--query",
            "key == \"SW-BRK-2\"",
            "--columns",
            "key,rationale",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    tyr(p, &["check", "--fix"]);
    let cut = format!(" | {}… |\n", "word ".repeat(16).trim_end());
    assert!(
        read(p, "requirements/overview.md").contains(&cut),
        "{}",
        read(p, "requirements/overview.md")
    );

    // A value that would break the tag blocks is refused before anything is written,
    // also the other fields of the same call.
    let file = read(p, "requirements/software/brake-sw.md");
    for bad in ["```c\nno end", "```xml tyr\nx\n```"] {
        let r = tyr(
            p,
            &["set", "SW-BRK-2", "asil=A", &format!("rationale={bad}")],
        );
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(
            r.stderr.contains("field 'rationale': the value "),
            "{}",
            r.stderr
        );
        assert_eq!(read(p, "requirements/software/brake-sw.md"), file);
    }
    // A heading in a Markdown value; `<tyr-` in a value.
    tyr(p, &["set", "SW-BRK-2", "rationale=## Why\n\nBecause."]);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "warning[heading-in-field]: SW-BRK-2: field 'rationale' holds the heading '## Why'"
        ),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["set", "SW-BRK-2", "notes=see <tyr-ref target=\"x\"/>"]);
    assert!(r.stderr.contains("the value holds `<tyr-`"), "{}", r.stderr);

    // Removed: the file is as it was.
    let r = tyr(p, &["set", "SW-BRK-2", "rationale=", "notes="]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(read(p, f), original);

    // In a source comment, every line with its marker.
    let t = "tests/test_light.py";
    let r = tyr(
        p,
        &[
            "set",
            "4a31d54d",
            "steps=1. Press the pedal\n2. Read the light",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, t).contains(concat!(
            "    # <tyr-field name=\"steps\">\n    # 1. Press the pedal\n    # 2. Read the light\n",
            "    # </tyr-field>\n    # <tyr-link type=\"verifies\"",
        )),
        "{}",
        read(p, t)
    );

    // Created with one.
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            f,
            "--title",
            "Hazard lights",
            "-f",
            "asil=A",
            "-f",
            "key=SW-BRK-9",
            "-f",
            "rationale=First line.\n\nSecond paragraph.",
            "--text",
            "The brake software shall flash the hazard lights.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(p, &["show", "SW-BRK-9", "--format", "json"]).json();
    assert_eq!(
        j["fields"]["rationale"],
        json!("First line.\n\nSecond paragraph.")
    );
    // Only the links the new item lacks, once the table is written again.
    tyr(p, &["check", "--fix"]);
    let r = tyr(p, &["check"]);
    let other: Vec<&str> = (r.stdout.lines())
        .filter(|l| l.contains("error[") || l.contains("warning["))
        .filter(|l| !l.contains("-link]: SW-BRK-9: needs at least one"))
        .collect();
    assert!(other.is_empty(), "{}", r.stdout);
}

/// <tyr-item id="f7638362-4cdc-46ad-bbf9-9a7373913dd5" type="integrationtest">
/// `tyr set ITEM key=PREFIX-#` gives the next free number, padded as in use, as `create`
/// does, and completion offers the prefixes; a taken key names the next free one, and a
/// value ending in `#` of a field that is not unique is written as it is.
/// <tyr-link type="verifies" target="24deb66e-6331-467f-a6a2-a973afb88a1d"></tyr-link>
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn set_the_next_free_key() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml");
    let with = "      - {name: status, type: status";
    assert!(model.contains(with), "{model}");
    let model = model.replace(
        with,
        &format!("      - {{name: language, type: string}}\n{with}"),
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let r = tyr(p, &["set", "SW-BRK-1", "key=SW-BRK-#", "language=C#"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("key: SW-BRK-1 → SW-BRK-3") && r.stdout.contains("language: + C#"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["set", "SW-BRK-2", "key=SW-PED-009"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["set", "SW-BRK-3", "-f", "key=SW-PED-#"]);
    assert!(r.stdout.contains("→ SW-PED-010"), "{}", r.stdout);
    let r = tyr(p, &["set", "SW-PED-010", "key=SW-PED-009"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("next free is SW-PED-011"), "{}", r.stderr);
    let c = complete(p, &["tyr", "set", "SW-PED-010", "key="]);
    assert!(c.contains(&"key=SW-PED-#".to_string()), "{c:?}");
}

/// <tyr-item id="6c9a7fcc-5f74-4a0c-8f63-e5c6e7b1a8f7" type="integrationtest">
/// `tyr set`, `unlink`, `link --instead-of`, `ref` and a split say last, in one line, that an
/// item is decided as before with another content, `--check` that it would be; nothing else of
/// the answer, the exit status or the check differs by it, and JSON has it as `still`.
/// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
/// </tyr-item>
#[test]
fn says_what_stays_decided() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/report-change-decided/base");
    for f in ["tyr-model.yaml", "r.md"] {
        write_file(p, f, &read(&case, f).replace("vcs: git\n", ""));
    }
    let back = |item: &str| format!("(`tyr set {item} status=in_review` sets it back)");
    let last = |args: &[&str], line: &str| {
        let r = tyr(p, args);
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{args:?}");
        assert_eq!(r.stdout.matches(" agreed").count(), 1, "{}", r.stdout);
        assert!(
            r.stdout.ends_with(&format!("  {line}\n")),
            "{args:?}\n{}",
            r.stdout
        );
    };
    last(
        &["set", "R-2", "--replace", "2 s", "--with", "4 s", "--check"],
        "R-2 would stay agreed, with another text\n  nothing written",
    );
    last(
        &["set", "R-2", "--replace", "2 s", "--with", "4 s"],
        &format!("R-2 stays agreed, now with another text {}", back("R-2")),
    );
    last(
        &["set", "R-2", "R-3", "R-8", "limit=4"],
        "R-2 and R-3 stay agreed, now with another limit \
         (`tyr set R-2 R-3 status=in_review` sets them back)",
    );
    last(
        &["link", "R-3", "R-2", "--instead-of", "R-1"],
        &format!(
            "R-3 stays agreed, now without its link refines R-1 {}",
            back("R-3")
        ),
    );
    last(
        &["unlink", "R-4", "R-1"],
        &format!(
            "R-4 stays agreed, now without its link refines R-1 {}",
            back("R-4")
        ),
    );
    last(
        &["ref", "R-4", "R-1", "--list"],
        &format!("R-4 stays agreed, now with another text {}", back("R-4")),
    );
    last(
        &["ref", "R-4", "R-1", "--remove"],
        &format!("R-4 stays agreed, now with another text {}", back("R-4")),
    );
    let more = ["set", "R-6", "--text", "The tank holds 5 l. It is red."];
    last(
        &more,
        &format!("R-6 stays agreed, now with another text {}", back("R-6")),
    );
    let split = [
        "create",
        "--like",
        "R-6",
        "--prose",
        "It is red.",
        "--title",
        "Red",
        "-f",
        "key=R-20",
    ];
    let r = tyr(p, &split);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let line = format!(
        "  R-6 stays agreed, now with another text {}\n",
        back("R-6")
    );
    assert!(r.stdout.contains(&line), "{}", r.stdout);

    let j = tyr(
        p,
        &[
            "set",
            "-q",
            "status == 'agreed'",
            "limit=9",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["still"]["count"], 8);
    assert_eq!(
        j["still"]["items"],
        serde_json::json!(["R-1", "R-2", "R-3"])
    );
    assert_eq!(j["still"]["parts"], serde_json::json!(["limit"]));
    assert_eq!(j["still"]["back"], "tyr set R-1 status=in_review");
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);
    // The command given sets it back, and nothing agreed changed by that or after it.
    for args in [
        &["set", "R-2", "status=in_review"][..],
        &["set", "R-2", "limit=8"],
        &["set", "R-5", "owner=Bo"],
        &["link", "R-5", "R-2"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(!r.stdout.contains(" stay"), "{}", r.stdout);
    }
}

/// <tyr-item id="b1f0c6de-2a53-4d0e-9a3c-7c1e5d2f4a96" type="integrationtest" runs_on="linux, macos">
/// `tyr edit` says before the check's result that the item changed in the editor is decided as
/// before; of an item of another project the command names that project, as `set --project` does.
/// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn says_what_stays_decided_after_the_editor() {
    use std::os::unix::fs::PermissionsExt;
    let d = tempfile::tempdir().unwrap();
    let (app, lib) = (d.path().join("app"), d.path().join("lib"));
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/report-change-decided/base");
    let model = read(&case, "tyr-model.yaml").replace("vcs: git\n", "");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::create_dir_all(&lib).unwrap();
    write_file(&lib, "tyr-model.yaml", &format!("id: demo/lib\n{model}"));
    write_file(&lib, "r.md", &read(&case, "r.md"));
    let externals = "id: demo/app\nexternals:\n  - {id: demo/lib, path: ../lib}\n";
    write_file(&app, "tyr-model.yaml", &format!("{externals}{model}"));
    let script = d.path().join("ed");
    write_file(
        d.path(),
        "ed",
        "#!/bin/sh\nfor f; do :; done\nf=${f%%:*}\nsed 's/within 2 s/within 4 s/' \"$f\" > \"$f.new\" && mv \"$f.new\" \"$f\"\n",
    );
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let ed = script.to_str().unwrap();
    let edit = |p: &std::path::Path, args: &[&str]| {
        let r = tyr_env(p, args, &[("EDITOR", ed), ("VISUAL", ed)]);
        assert_eq!((r.code, r.stderr.as_str()), (0, ""), "{}", r.stdout);
        r
    };
    let text = edit(&app, &["edit", "R-2"]).stdout;
    let line = "  R-2 stays agreed, now with another text (`tyr set R-2 status=in_review --project demo/lib` sets it back)\n";
    assert!(text.starts_with(line), "{text}");
    // Nothing changed in the editor.
    assert!(!edit(&app, &["edit", "R-2"]).stdout.contains(" stays "));
    let j = edit(&lib, &["edit", "R-3", "--format", "json"]).json();
    assert!(j.get("still").is_none(), "{j}");
    write_file(&lib, "r.md", &read(&case, "r.md"));
    let j = edit(&lib, &["edit", "R-2", "--format", "json"]).json();
    assert_eq!(j["still"]["back"], "tyr set R-2 status=in_review");
    let r = tyr(&app, &["set", "R-3", "limit=7", "--project", "demo/lib"]);
    assert!(
        r.stdout
            .contains("(`tyr set R-3 status=in_review --project demo/lib` sets it back)"),
        "{}",
        r.stdout
    );
}
