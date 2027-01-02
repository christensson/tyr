//! `tyr check`: what it reports, words and fixes.

use super::*;

/// <tyr-item id="53bd4205-d934-4394-9d7e-ecd1c5aae7b3" type="integrationtest">
/// A test deleted from its file with its comment left is one `no-test-function` warning of
/// `check`, with its item, and fails `check --strict`; without `test_function: true` nothing is
/// said. The commands it names work: `delete` ends it and shows the requirement without a test,
/// `move --line` puts the item above its test, and a new item may stand at no test.
/// <tyr-link type="verifies" target="b990cfdc-ef20-4470-84eb-b647c0d39300"></tyr-link>
/// </tyr-item>
#[test]
fn a_test_that_is_gone() {
    let d = tempfile::tempdir().unwrap();
    let p = common::real_path(d.path());
    let id = "aaaaaaaa-0000-4000-8000-00000000000a";
    let model = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        "  - {name: test, test_function: true}\n",
        "links:\n  - {name: verifies, from: test, to: req, require_incoming: true}\n",
    );
    let req = "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\n\nIt opens.\n\n</tyr-item>\n";
    let item = format!(
        "/// <tyr-item id=\"{id}\" type=\"test\">\n/// It opens.\n/// <tyr-link type=\"verifies\" target=\"aaaaaaaa-0000-4000-8000-000000000001\"></tyr-link>\n/// </tyr-item>\n"
    );
    let test = "#[test]\nfn opens() {}\n";
    let write = |file: &str, text: &str| std::fs::write(p.join(file), text).unwrap();
    write("tyr-model.yaml", model);
    write("r.md", req);
    write("t.rs", &format!("{item}{test}\nfn main() {{}}\n"));
    assert_eq!(tyr(&p, &["check", "--strict"]).code, 0);

    // The test goes, its comment stays.
    let left = format!("{item}fn main() {{}}\n\n{test}");
    write("t.rs", &left);
    let r = tyr(&p, &["check", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    let j = r.json();
    assert_eq!(j["diagnostics"].as_array().unwrap().len(), 1, "{j}");
    let found = &j["diagnostics"][0];
    assert_eq!(found["code"], "no-test-function");
    assert_eq!(found["severity"], "warning");
    assert_eq!(found["item"], id);
    assert_eq!(found["line"], 1);
    assert_eq!(
        found["message"],
        "stands above no test function, but above fn main: move it above its test (`tyr move aaaaaaaa-0000-4000-8000-00000000000a --line N`) or, if the test is gone, delete it (`tyr delete aaaaaaaa-0000-4000-8000-00000000000a`)"
    );
    assert_eq!(tyr(&p, &["check", "--strict"]).code, 1);

    // Its place, as the message says.
    let r = tyr(&p, &["move", id, "--line", "8"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(tyr(&p, &["check", "--strict"]).code, 0);

    // Or the item goes too: now the requirement has no test.
    write("t.rs", &left);
    let r = tyr(&p, &["delete", id]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(&p, &["check", "--format", "json"]).json();
    let codes: Vec<&Value> = (j["diagnostics"].as_array().unwrap().iter())
        .map(|d| &d["code"])
        .collect();
    assert_eq!(codes, ["missing-incoming-link"]);

    // A new one at no test is written, and told.
    let r = tyr(&p, &["create", "test", "t.rs", "--title", "Closes."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(&p, &["check"]);
    assert!(r.stdout.contains("no-test-function"), "{}", r.stdout);

    // Without the key nothing is said.
    write("t.rs", &left);
    write(
        "tyr-model.yaml",
        &model.replace(", test_function: true", ""),
    );
    assert_eq!(tyr(&p, &["check", "--strict"]).code, 0);
}

/// <tyr-item id="815041b2-4d62-4f69-8bd0-2cc86750373c" type="integrationtest">
/// Broken files give `file:line:col` diagnostics; `--fix` assigns ids.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// <tyr-link type="verifies" target="e98d3af7-a9b1-432d-8ef4-ae8f82f6c7fe"></tyr-link>
/// <tyr-link type="verifies" target="7f58930a-86e1-466c-9f5f-d1e028bc3c37"></tyr-link>
/// <tyr-link type="verifies" target="430f6f47-3f8e-48a5-a9b6-d01b99596632"></tyr-link>
/// </tyr-item>
#[test]
fn diagnostics_for_broken_files() {
    let d = example();
    std::fs::write(
        path(d.path(), "requirements/software/broken.md"),
        r#"<tyr-item type="sw_req" asil="E" bogus="1">
x
<tyr-link type="refines" target="00000000-0000-4000-8000-000000000000"/>
<tyr-link type="nope" target="x"/>
</tyr-item>
<tyr-item id="not-a-uuid" type="sw_req" asil="A" key="SW-BRK-1">
<tyr-field name="asil">B</tyr-field>
</tyr-item>
<tyr-item id="11111111-2222-4333-8444-555555555555" type="sys_req" asil="A" key="SYS-X-1">
</tyr-item>
<tyr-item id="11111111-2222-4333-8444-555555555556" type="mystery">
<tyr-link target="x"/>
<tyr-item id="nested">
</tyr-item>
</tyr-item>
<tyr-item id="22222222-2222-4333-8444-555555555555" type="note">
"#,
    )
    .unwrap();
    std::fs::write(path(d.path(), "tests/bad.py"), "# <tyr-item id=\"33333333-2222-4333-8444-555555555555\" type=\"sw_req\" key=\"SW-PY-1\" asil=\"A\">\n# </tyr-item>\n").unwrap();
    let r = tyr(d.path(), &["check", "--format", "json"]);
    assert_eq!(r.code, 1);
    let j = r.json();
    let codes: std::collections::BTreeSet<String> = j["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["code"].as_str().unwrap().to_string())
        .collect();
    for want in [
        "missing-id",
        "invalid-id",
        "invalid-field-value",
        "unknown-field",
        "missing-field",
        "duplicate-field",
        "duplicate-unique-value",
        "dangling-link",
        "unknown-link-type",
        "path-not-allowed",
        "file-type-not-allowed",
        "unknown-item-type",
        "malformed-tag",
        "nested-item",
        "stray-close",
        "unterminated-item",
        "missing-outgoing-link",
        "missing-incoming-link",
    ] {
        assert!(codes.contains(want), "missing {want} in {codes:?}");
    }
    // Text form is file:line:col: severity[code]: message
    let t = tyr(d.path(), &["check"]).stdout;
    assert!(
        t.contains("requirements/software/broken.md:1:1: error[missing-id]:"),
        "{t}"
    );

    // --fix assigns the missing id.
    let r = tyr(d.path(), &["check", "--fix"]);
    assert!(
        r.stdout.contains("broken.md: assigned 1 new id"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("missing-id"));
}

/// <tyr-item id="97403fd9-4d28-4da7-986a-223100fc1fca" type="integrationtest">
/// `check` warns about the other tag style, for items and the document's `<tyr-doc>`, and
/// `check --fix` rewrites both.
/// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
/// <tyr-link type="verifies" target="e027db37-cc87-4262-a221-6eab95dd17ce"></tyr-link>
/// </tyr-item>
#[test]
fn tag_style_warning_and_fix() {
    let d = example();
    let f = "requirements/system/brake.md";
    let fenced = read(d.path(), f);
    // Plain tags are flagged and `check --fix` puts them in `xml tyr` blocks again.
    let plain: String = fenced
        .lines()
        .filter(|l| !matches!(*l, "```xml tyr" | "```"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(d.path().join(f), &plain).unwrap();
    let r = tyr(d.path(), &["check"]);
    assert_eq!(r.code, 0, "warnings only: {}", r.stdout);
    assert!(
        r.stdout.contains("brake.md:8:1: warning[tag-style]:"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains("brake.md:3:1: warning[tag-style]: the document's <tyr-doc> is not in an ```xml tyr block"),
        "{}",
        r.stdout
    );
    let r = tyr(d.path(), &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("brake.md: rewrote the tags of 2 items and the document's tag\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
    assert_eq!(read(d.path(), f), fenced);

    // Tags written as code spans, by tyr before fences, are flagged and rewritten as fences.
    let spans = plain
        .lines()
        .map(|l| {
            if l.starts_with("<tyr-") || l.starts_with("</tyr-") {
                format!("`{l}`\n\n")
            } else {
                format!("{l}\n")
            }
        })
        .collect::<String>()
        .replace("\n\n\n", "\n\n")
        .trim_end()
        .to_string()
        + "\n";
    std::fs::write(d.path().join(f), &spans).unwrap();
    let r = tyr(d.path(), &["check"]);
    assert!(
        r.stdout
            .contains("brake.md:3:2: warning[tag-style]: the document's <tyr-doc>"),
        "{}",
        r.stdout
    );
    let r = tyr(d.path(), &["check", "--fix"]);
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
    assert_eq!(read(d.path(), f), fenced);

    // With `tags: hidden` the fenced tags are flagged instead, and new items are plain.
    let model = read(d.path(), "tyr-model.yaml");
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        format!("files:\n  - {{name: markdown, tags: hidden}}\n{model}"),
    )
    .unwrap();
    let r = tyr(d.path(), &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("brake.md: rewrote the tags of 2 items and the document's tag\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
    assert_eq!(read(d.path(), f), plain);
    let r = tyr(d.path(), &["create", "note", "notes.md", "--title", "N"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(d.path(), "notes.md").starts_with("<tyr-item id="));
}

/// <tyr-item id="9ec73485-99ed-469d-9279-b2e216fffadf" type="integrationtest">
/// `check --strict` reports items without a title and requirements without one of their
/// type's required words, not counting words in an alert; without `--strict` the same
/// project is ok.
/// <tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"></tyr-link>
/// </tyr-item>
#[test]
fn check_strict_wording() {
    let d = example();
    let model = path(d.path(), "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap().replace(
        "    template: templates/sw_req.md.j2\n",
        "    template: templates/sw_req.md.j2\n    required_words: [shall, Must]\n",
    );
    std::fs::write(&model, m).unwrap();
    let r = tyr(d.path(), &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);

    // A requirement worded as a wish, and a note without text.
    let f = path(d.path(), "requirements/software/brake-sw.md");
    let t = std::fs::read_to_string(&f).unwrap();
    let t = t.replacen("shall", "will", 1);
    std::fs::write(&f, t).unwrap();
    std::fs::write(
        path(d.path(), "requirements/note.md"),
        "```xml tyr\n<tyr-item id=\"44444444-2222-4333-8444-555555555555\" type=\"note\">\n</tyr-item>\n```\n",
    )
    .unwrap();
    assert_eq!(tyr(d.path(), &["check"]).code, 0);
    let r = tyr(d.path(), &["check", "--strict", "--format", "json"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let j = r.json();
    let codes: Vec<(&str, &str)> = j["diagnostics"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["code"].as_str().unwrap(), d["file"].as_str().unwrap()))
        .collect();
    assert_eq!(
        codes,
        [
            ("missing-title", "requirements/note.md"),
            ("missing-required-word", "requirements/software/brake-sw.md"),
            // The test's link was reviewed against the old wording.
            ("suspect-link", "tests/test_latency.cpp")
        ],
        "{j}"
    );
    let text = tyr(d.path(), &["check", "--strict"]).stdout;
    assert!(
        text.contains("the text has none of the words shall, must"),
        "{text}"
    );
    assert!(!text.contains("alert do not count"), "{text}");

    // A required word only in a note does not count, and the message says why.
    let t = std::fs::read_to_string(&f).unwrap().replacen(
        "within 10 ms[^budget].\n",
        "within 10 ms[^budget].\n\n> [!NOTE]\n> The actuator shall be fast.\n",
        1,
    );
    std::fs::write(&f, t).unwrap();
    let text = tyr(d.path(), &["check", "--strict"]).stdout;
    assert!(
        text.contains(
            "shall, must (required_words of sw_req) (words in a note or other alert do not count)"
        ),
        "{text}"
    );
}

/// <tyr-item id="6f0b2a37-94c5-4e1d-8a86-2d7c51e9b034" type="integrationtest">
/// A check that says ok says beside its counts how many findings only `--strict` has, and so do
/// the first and the last line of a report and the line To repair of `info`, in one number that
/// is the number of errors with `--strict`; the exit status is as before. Limited to a file
/// without one, with `--strict` and in a project without one, nothing is said of it.
/// <tyr-link type="verifies" target="4116197f-04d5-4822-be54-026f28577949"></tyr-link>
/// </tyr-item>
#[test]
fn an_ok_says_what_only_strict_finds() {
    let d = example();
    let p = d.path();
    let said = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    for args in [&["check"][..], &["report"], &["info"]] {
        assert!(!said(args).contains("only with"), "{args:?}");
    }
    std::fs::write(
        path(p, "requirements/note.md"),
        concat!(
            "```xml tyr\n<tyr-item id=\"44444444-2222-4333-8444-555555555555\" type=\"note\">\n",
            "</tyr-item>\n```\n"
        ),
    )
    .unwrap();
    let last = |s: &str| s.lines().last().unwrap().to_string();
    let check = last(&said(&["check"]));
    assert!(check.starts_with("ok: 9 items"), "{check}");
    assert!(
        check.ends_with("; 0 errors, 0 warnings, 1 only with --strict"),
        "{check}"
    );
    let report = said(&["report"]);
    assert_eq!(
        last(&report),
        "ok: 0 errors, 0 warnings, 1 only with --strict"
    );
    assert!(
        report.contains("**Check:** ok (0 errors, 0 warnings, 1 only with --strict) · "),
        "{report}"
    );
    assert!(
        said(&["info"])
            .contains("\nTo repair   0 errors, 0 warnings, 1 only with --strict  (`tyr check`)\n")
    );
    let json: Value = serde_json::from_str(&said(&["check", "--format", "json"])).unwrap();
    assert_eq!(json["only_strict"], 1);

    // As errors, and not once more beside them.
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 1);
    assert!(last(&r.stdout).ends_with("; 1 error, 0 warnings"));
    let strict = last(&said(&["report", "--strict"]));
    assert_eq!(strict, "failed: 1 error, 0 warnings");
    for args in [["check"], ["info"], ["report"]] {
        let other = [&args[..], &["tests"]].concat();
        assert!(!said(&other).contains("only with"), "{other:?}");
    }
}

/// <tyr-item id="210b325a-a0b6-4469-bc78-627dfda20936" type="integrationtest">
/// `check --strict` applies an item type's wording rules: a forbidden phrase, a missing
/// `Acceptance:` paragraph and two sentences with a required word are errors naming what
/// was found and what to do; text in an alert or a table and the "shall" of the acceptance
/// paragraph and its list do not count, and without `--strict` the rules do not run.
/// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
/// </tyr-item>
#[test]
fn check_wording_rules() {
    let d = example();
    let model = path(d.path(), "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap().replace(
        "    template: templates/sw_req.md.j2\n",
        concat!(
            "    template: templates/sw_req.md.j2\n    required_words: [shall]\n",
            "    forbidden_words: [quickly, as appropriate]\n",
            "    required_paragraphs: [\"Acceptance:\"]\n    one_requirement: true\n",
        ),
    );
    std::fs::write(&model, m).unwrap();
    let f = path(d.path(), "requirements/software/brake-sw.md");
    let t = std::fs::read_to_string(&f).unwrap().replacen(
        "within 10 ms[^budget].\n",
        concat!(
            "within 10 ms[^budget].\n\n**Acceptance**:\n\n- the bench test shall pass;\n",
            "- the vehicle test shall pass.\n\n| Test | It shall |\n|---|---|\n\n",
            "> [!NOTE]\n> It shall react quickly. It shall log.\n",
        ),
        1,
    );
    std::fs::write(&f, t).unwrap();
    let codes = |d: &std::path::Path| -> Vec<(String, String)> {
        let r = tyr(d, &["check", "--strict", "--format", "json"]);
        r.json()["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["code"] != "suspect-link")
            .map(|d| {
                let item = d["item"].as_str().unwrap().to_string();
                (d["code"].as_str().unwrap().to_string(), item)
            })
            .collect()
    };
    // SW-BRK-1 passes (its "shall" in the note and acceptance do not count); SW-BRK-2 lacks
    // the paragraph.
    assert_eq!(
        codes(d.path()),
        [("missing-paragraph".to_string(), "SW-BRK-2".to_string())]
    );
    assert_eq!(tyr(d.path(), &["check"]).code, 0);

    let t = std::fs::read_to_string(&f).unwrap().replacen(
        "within 10 ms[^budget].\n",
        "within 10 ms[^budget]. As appropriate, it shall also log.\n",
        1,
    );
    std::fs::write(&f, t).unwrap();
    let text = tyr(d.path(), &["check", "--strict"]).stdout;
    assert!(
        text.contains(
            "error[forbidden-word]: SW-BRK-1: the text uses \"as appropriate\" (forbidden_words of sw_req)"
        ),
        "{text}"
    );
    assert!(
        text.contains(concat!(
            "error[several-requirements]: SW-BRK-1: 2 sentences hold one of the words shall ",
            "(one_requirement of sw_req): \"When the pedal sensor reports a…\", ",
            "\"As appropriate, it shall also log.\"; split the item, one requirement each"
        )),
        "{text}"
    );
    assert!(
        text.contains(
            "SW-BRK-2: no paragraph starts with \"Acceptance:\" (required_paragraphs of sw_req): add one starting so"
        ),
        "{text}"
    );
}

/// <tyr-item id="2b11e93c-c829-4fcc-923b-c0f47763ba60" type="integrationtest">
/// `tyr model` shows an item type's wording rules in its text and JSON and every link
/// type's direction, and `check --strict` notes the item types it found no rules for.
/// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// </tyr-item>
#[test]
fn wording_rules_are_shown() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["check", "--strict"]);
    assert!(
        r.stdout.contains(
            "note: no wording rules for 'sys_req', 'sw_req', 'test', 'note': --strict checks only that \
             their items have titles (`tyr model --schema` describes required_words and the \
             rest)\n"
        ),
        "{}",
        r.stdout
    );
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap().replace(
        "    template: templates/sw_req.md.j2\n",
        concat!(
            "    template: templates/sw_req.md.j2\n    required_words: [shall, should]\n",
            "    forbidden_words: [easily, quickly]\n",
            "    required_paragraphs: [\"Acceptance:\"]\n    one_requirement: true\n",
        ),
    );
    std::fs::write(&model, m).unwrap();
    let text = tyr(p, &["model"]).stdout;
    assert!(
        text.contains(
            "    wording (--strict): one of shall, should; not easily, quickly; paragraphs \
             Acceptance:; one requirement\n"
        ) && text.matches("wording (--strict)").count() == 1,
        "{text}"
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    let sw = j["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "sw_req");
    let sw = sw.unwrap();
    assert_eq!(sw["required_words"], json!(["shall", "should"]));
    assert_eq!(sw["forbidden_words"], json!(["easily", "quickly"]));
    assert_eq!(sw["required_paragraphs"], json!(["Acceptance:"]));
    assert_eq!(sw["one_requirement"], true);
    let sys = j["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == "sys_req");
    assert!(sys.unwrap().get("required_words").is_none(), "{j}");
    let dirs: Vec<(&str, &str)> = (j["links"].as_array().unwrap().iter())
        .map(|l| {
            (
                l["name"].as_str().unwrap(),
                l["direction"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        dirs,
        [
            ("satisfies", "up"),
            ("refines", "up"),
            ("verifies", "up"),
            ("relates", "down")
        ]
    );
    let j = tyr(p, &["check", "--strict", "--format", "json"]).json();
    let notes = j["notes"].as_array().unwrap();
    assert!(
        notes[0]
            .as_str()
            .unwrap()
            .starts_with("no wording rules for 'sys_req', 'test', 'note':"),
        "{j}"
    );
    assert!(
        tyr(p, &["check", "--format", "json"])
            .json()
            .get("notes")
            .is_none()
    );
}

/// <tyr-item id="20815c54-1266-4ad1-8030-0a9e7075e8fa" type="integrationtest">
/// Keys written as plain text: not looked for by default; with `plain_keys: warn` each in
/// a document's prose or an item's text is a warning naming `tyr ref`, with `--all` for one
/// of several mentions (not in headings, code, links, paths, HTML, link definitions or
/// longer words, nor an item's own key); with `fix`, `check --fix` writes them as
/// references, reviewed links to a changed item stay current and are reported, and a second
/// run finds nothing; another value is a model error.
/// <tyr-link type="verifies" target="1f35b15d-bd9a-4a18-8c93-f93e7fd69096"></tyr-link>
/// </tyr-item>
#[test]
fn plain_keys_warn_and_fix() {
    let d = example();
    let p = d.path();
    let doc = path(p, "requirements/overview.md");
    let mut t = std::fs::read_to_string(&doc).unwrap();
    t.push_str(concat!(
        "\n## About SW-BRK-1\n\nThe latency SW-BRK-1 sets. Not `SW-BRK-2`, ",
        "[SW-BRK-2](x.md), SW-BRK-10 nor xSW-BRK-1.\n",
        // Words that something else reads: none is a plain key.
        "\nNor docs/SW-BRK-1.md, example.com/SW-BRK-1, SW-BRK-1.2, [SW-BRK-1],\n",
        "<a href=\"SW-BRK-1\">a</a>, <SW-BRK-1> or <!-- SW-BRK-1 -->.\n\n",
        "[def]: x.md \"SW-BRK-1\"\n\n    SW-BRK-1 in code\n\nSW-BRK-2 as a heading\n---\n",
    ));
    std::fs::write(&doc, t).unwrap();
    let sys = path(p, "requirements/system/brake.md");
    let t = std::fs::read_to_string(&sys).unwrap().replacen(
        "presses the brake pedal.",
        "presses the brake pedal (see SYS-BRK-2, SYS-BRK-1, again SYS-BRK-2).",
        1,
    );
    std::fs::write(&sys, t).unwrap();
    // The links to SYS-BRK-1 reviewed against the new wording.
    let r = tyr(p, &["review", "SW-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["review", "1cb97a70", "--to", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let plain = |p: &std::path::Path| -> Vec<String> {
        tyr(p, &["check"])
            .stdout
            .lines()
            .filter(|l| l.contains("plain-key") || l.contains("suspect"))
            .map(str::to_string)
            .collect()
    };
    assert!(plain(p).is_empty(), "{:?}", plain(p));

    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("{m}plain_keys: warn\n")).unwrap();
    assert_eq!(
        plain(p),
        [
            concat!(
                "requirements/overview.md:53:13: warning[plain-key]: SW-BRK-1 is written as ",
                "plain text; `tyr ref requirements/overview.md SW-BRK-1` writes it as a reference"
            ),
            concat!(
                "requirements/system/brake.md:16:90: warning[plain-key]: SYS-BRK-1: SYS-BRK-2 is ",
                "written as plain text; it stands 2 times in SYS-BRK-1's text: ",
                "`tyr ref SYS-BRK-1 --all` writes it and every other key there as references"
            ),
            concat!(
                "requirements/system/brake.md:16:118: warning[plain-key]: SYS-BRK-1: SYS-BRK-2 is ",
                "written as plain text; it stands 2 times in SYS-BRK-1's text: ",
                "`tyr ref SYS-BRK-1 --all` writes it and every other key there as references"
            ),
        ]
    );

    std::fs::write(&model, format!("{m}plain_keys: fix\n")).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("requirements/overview.md: turned 1 plain key into a reference"),
        "{}",
        r.stdout
    );
    // The links to SYS-BRK-1, current before, stay so.
    assert!(
        r.stdout
            .contains("tests/test_latency.cpp: recorded 1 reviewed link again"),
        "{}",
        r.stdout
    );
    assert!(plain(p).is_empty(), "{:?}", plain(p));
    let t = std::fs::read_to_string(&doc).unwrap();
    assert!(
        t.contains("The latency <tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\">"),
        "{t}"
    );
    assert!(t.contains("## About SW-BRK-1\n"), "{t}");
    assert!(
        t.contains("<!-- SW-BRK-1 -->") && t.contains("SW-BRK-2 as a heading\n"),
        "{t}"
    );
    let again = tyr(p, &["check", "--fix"]);
    assert!(!again.stdout.contains("plain key"), "{}", again.stdout);

    std::fs::write(&model, format!("{m}plain_keys: always\n")).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stderr
            .contains("plain_keys: 'always' is not one of warn, fix"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="28057120-115f-4bb6-92f7-5fe2b39e52d4" type="integrationtest">
/// Every example under `examples/` checks clean with `--strict`, has a README, and the
/// expected examples are there: the two brake projects, the Markdown specification and the
/// two tractor projects.
/// <tyr-link type="verifies" target="0ea71a82-b8e0-41f7-92c9-7a619c85f6de"></tyr-link>
/// </tyr-item>
#[test]
fn examples_check_clean() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let mut names = Vec::new();
    for e in std::fs::read_dir(&root).unwrap() {
        let dir = e.unwrap().path();
        if !dir.join("tyr-model.yaml").is_file() {
            continue;
        }
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert!(dir.join("README.md").is_file(), "{name}: no README");
        let r = tyr(&dir, &["check", "--strict"]);
        assert_eq!(r.code, 0, "{name}: {}{}", r.stdout, r.stderr);
        assert!(
            r.stdout.contains("0 errors, 0 warnings"),
            "{name}: {}",
            r.stdout
        );
        names.push(name);
    }
    names.sort();
    assert_eq!(
        names,
        [
            "brake",
            "brake-customer-reqs",
            "markdown",
            "tractor",
            "tractor-regulations",
            "wiper-platform",
            "wiper-vehicle"
        ]
    );
    // The Markdown specification: one requirement per feature, each refining MD-0.
    let md = root.join("markdown");
    let j = tyr(&md, &["list", "--format", "json"]).json();
    assert_eq!(j["items"].as_array().unwrap().len(), 20);
    let r = tyr(&md, &["trace", "MD-0", "--down"]);
    assert_eq!(r.stdout.matches("refines ←").count(), 19, "{}", r.stdout);
}

/// <tyr-item id="c9f15082-fa39-4b93-b99a-d95ea1a2390a" type="integrationtest">
/// With `line_width` set, `check` reports a long opening tag, `check --fix` wraps it, and
/// `create` writes new items wrapped.
/// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
/// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
/// <tyr-link type="verifies" target="f717bac5-4d24-45e4-8d9b-312f19cc71ad"></tyr-link>
/// </tyr-item>
#[test]
fn long_tags_wrapped() {
    let d = example();
    let model = read(d.path(), "tyr-model.yaml");
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        format!("files:\n  - {{name: markdown, line_width: 80}}\n{model}"),
    )
    .unwrap();
    let f = "requirements/software/brake-sw.md";
    let r = tyr(d.path(), &["check"]);
    assert!(
        r.stdout.contains("brake-sw.md:4:1: warning[long-tag]:"),
        "{}",
        r.stdout
    );
    let r = tyr(d.path(), &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("brake-sw.md: wrapped 2 long opening tags")
            && r.stdout.contains("brake.md: wrapped 2 long opening tags"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
    assert!(read(d.path(), f).contains(
        "```xml tyr\n<tyr-item id=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\" type=\"sw_req\"\n  asil=\"D\"\n  status=\"approved\"\n  latency_ms=\"10\">\n```\n"
    ));
    let r = tyr(
        d.path(),
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "N",
            "-f",
            "key=SW-BRK-#",
            "-f",
            "asil=B",
            "-f",
            "status=draft",
            "-f",
            "latency_ms=20",
            "--text",
            "The brake software shall hold the brakes.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let t = read(d.path(), f);
    let open = t.rfind("<tyr-item").unwrap();
    assert!(t[open..].lines().nth(1).unwrap().starts_with("  "), "{t}");
    let tag = &t[open..open + t[open..].find('>').unwrap()];
    assert!(
        tag.lines().count() > 1 && tag.lines().all(|l| l.chars().count() <= 80),
        "{t}"
    );
    // The new draft is one more item the overview's query finds; nothing else to say.
    let r = tyr(d.path(), &["check"]);
    assert!(
        r.stdout.contains("errors, 1 warning\n") && r.stdout.contains("stale-query"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="36f23b7c-e3e1-45c7-9078-6bf8af9564e8" type="integrationtest">
/// Links of one type that go round in a cycle (three items, or an item linking to itself)
/// are a `link-cycle` warning, once for the link that closes one, with its path, in the answer
/// of the `link` that closes it and in `check`; links of a type that names no types (`relates`)
/// written both ways are not. Of two cycles closed by one link, one is named, and the other
/// once the first is opened.
/// <tyr-link type="verifies" target="fc356e8c-6451-4f9b-abf1-71e43cf13722"></tyr-link>
/// </tyr-item>
#[test]
fn link_cycles_are_warned() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "items:\n  - name: req\n    files: [markdown]\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "links:\n  - {name: refines, from: req, to: req, direction: up}\n",
            "  - {name: relates, direction: down}\n"
        ),
    )
    .unwrap();
    for k in ["R-1", "R-2", "R-3", "R-4"] {
        let r = tyr(
            p,
            &[
                "create",
                "req",
                "reqs.md",
                "--title",
                k,
                "--text",
                "Text.",
                "-f",
                &format!("key={k}"),
            ],
        );
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    for (a, b) in [("R-1", "R-2"), ("R-2", "R-3")] {
        let r = tyr(p, &["link", a, "refines", b]);
        assert!(!r.stdout.contains("link-cycle"), "{}", r.stdout);
    }
    let r = tyr(p, &["link", "R-3", "refines", "R-1"]);
    assert!(
        r.stdout.contains(
            "warning[link-cycle]: the 'refines' links go round in a cycle: R-1 → R-2 → R-3 → R-1"
        ),
        "{}",
        r.stdout
    );
    // `link` refuses a link from an item to itself; one written by hand is a cycle.
    assert_eq!(tyr(p, &["link", "R-4", "refines", "R-3"]).code, 0);
    let j = tyr(p, &["show", "R-3", "R-4", "--format", "json"]).json();
    let id = |n: usize| j["items"][n]["id"].as_str().unwrap().to_string();
    let text = read(p, "reqs.md");
    let at = text.rfind(&format!("target=\"{}\"", id(0))).unwrap();
    let own = text[at..].replacen(&id(0), &id(1), 1);
    std::fs::write(p.join("reqs.md"), format!("{}{own}", &text[..at])).unwrap();
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("cycle: R-4 → R-4"), "{}", r.stdout);
    assert_eq!(tyr(p, &["link", "R-1", "relates", "R-4"]).code, 0);
    assert_eq!(tyr(p, &["link", "R-4", "relates", "R-1"]).code, 0);
    let r = tyr(p, &["check"]);
    assert_eq!(r.stdout.matches("link-cycle").count(), 2, "{}", r.stdout);
    assert!(
        r.stdout
            .contains("warning[link-cycle]: R-3: the 'refines' links"),
        "{}",
        r.stdout
    );
    // R-3 → R-1 closes R-1 → R-2 → R-3 and R-1 → R-3.
    let items = |links: [&[usize]; 3]| {
        let id = |n: usize| format!("0000000{n}-0000-4000-8000-000000000000");
        let item = |(n, to): (usize, &&[usize])| {
            let link = |t: &usize| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(*t));
            let links: String = to.iter().map(link).collect();
            let n = n + 1;
            let open = format!("<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">", id(n));
            format!("{open}\nText.\n{links}</tyr-item>\n\n")
        };
        links.iter().enumerate().map(item).collect::<String>()
    };
    for (links, path) in [
        ([&[2, 3][..], &[3], &[1]], "R-1 → R-2 → R-3 → R-1"),
        ([&[3], &[3], &[1]], "R-1 → R-3 → R-1"),
    ] {
        std::fs::write(p.join("reqs.md"), items(links)).unwrap();
        let r = tyr(p, &["check"]);
        assert_eq!(r.stdout.matches("link-cycle").count(), 1, "{}", r.stdout);
        assert!(r.stdout.contains(&format!("cycle: {path}")), "{}", r.stdout);
    }
}

/// <tyr-item id="125a6eb8-ae46-485e-8c17-91360fe5e50b" type="integrationtest">
/// A misspelt attribute on a link is an `unknown-attribute` warning naming what the tag
/// takes and the likely name, and stays one after `review`; a misspelt field gets the
/// likely name too.
/// <tyr-link type="verifies" target="ce13f460-8685-474f-a122-23b32e2f33be"></tyr-link>
/// </tyr-item>
#[test]
fn misspelt_attributes() {
    let d = market_project();
    let p = d.path();
    let args = [
        "create",
        "test",
        "tests.md",
        "--title",
        "T",
        "--text",
        "Text.",
        "-f",
        "key=T-1",
        "--link",
        "verifies=R-1",
    ];
    assert_eq!(tyr(p, &args).code, 0);
    let file = p.join("tests.md");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains(" reviewed=\"v2:sha256:"), "{text}");
    std::fs::write(
        &file,
        text.replace(" reviewed=\"v2:sha256:", " reviewd=\"v2:sha256:"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains(concat!(
            "warning[unknown-attribute]: T-1: <tyr-link> has no attribute 'reviewd', so it is ",
            "ignored (it takes type, target, project, reviewed); did you mean 'reviewed'?"
        )),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["review", "T-1"]).code, 0);
    assert!(
        tyr(p, &["check"])
            .stdout
            .contains("warning[unknown-attribute]")
    );

    let r1 = p.join("reqs.md");
    let text = std::fs::read_to_string(&r1).unwrap();
    std::fs::write(&r1, text.replacen("asil=\"D\"", "asl=\"D\"", 1)).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "unknown field 'asl' for req (known: key, market, asil); did you mean 'asil'?"
        ),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="f3fddd4a-7e27-4992-a25d-31f383cf5180" type="integrationtest">
/// Check of multiple fields: each value against the type, a repeated value a warning,
/// several values in a single field an error that names `multiple: true`, and a reviewed
/// link stays reviewed when the values are only reordered.
/// <tyr-link type="verifies" target="63055caa-f339-48c7-9f5a-6b7646c7cf0b"></tyr-link>
/// </tyr-item>
#[test]
fn check_multiple_fields() {
    let d = market_project();
    let p = d.path();
    let r = tyr(
        p,
        &[
            "create",
            "test",
            "tests.md",
            "--title",
            "T",
            "--text",
            "The test shows it.",
            "-f",
            "key=T-1",
            "--link",
            "verifies=R-1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["review", "T-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);
    let edit = |from: &str, to: &str| {
        let t = read(p, "reqs.md");
        assert!(t.contains(from), "no '{from}' in {t}");
        std::fs::write(p.join("reqs.md"), t.replacen(from, to, 1)).unwrap();
    };
    edit(r#"market="eu, uk""#, r#"market="uk,eu""#);
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);

    edit(r#"market="uk,eu""#, r#"market="uk, eu, uk""#);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("field 'market' gives uk more than once"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("repeated-value"), "{}", r.stdout);
    edit(r#"market="uk, eu, uk""#, r#"market="uk, xx""#);
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(r.stdout.contains("'xx' is not one of"), "{}", r.stdout);
    edit(r#"asil="D""#, r#"asil="A, D""#);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("give it `multiple: true` in the model"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="0af64bdd-fd8e-45d5-af64-b4768277f748" type="integrationtest">
/// A dangling link, a duplicate key and a link to an obsolete item each name the command
/// that fixes them, the two items sharing a key by short id, and the command pasted fixes
/// it.
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
/// </tyr-item>
#[test]
fn problems_name_their_remedy() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let gone = "9c3ce621-5a1e-4c1b-9a43-0d2b6c1f7e10";
    let text = read(p, f).replacen(
        "<tyr-field name=\"key\">SW-BRK-1</tyr-field>\n",
        &format!(
            "<tyr-field name=\"key\">SW-BRK-1</tyr-field>\n\
             <tyr-link type=\"relates\" target=\"{gone}\"/>\n"
        ),
        1,
    );
    let text = text.replacen(
        "<tyr-field name=\"key\">SW-BRK-2</tyr-field>",
        "<tyr-field name=\"key\">SW-BRK-1</tyr-field>",
        1,
    );
    std::fs::write(path(p, f), text).unwrap();
    // The command between the backticks after `before` in `out`.
    let command = |out: &str, before: &str| -> Vec<String> {
        let at = out
            .find(before)
            .unwrap_or_else(|| panic!("{before}: {out}"));
        let rest = &out[at..];
        let start = rest.find("(`tyr ").unwrap() + 6;
        let end = start + rest[start..].find('`').unwrap();
        rest[start..end].split(' ').map(String::from).collect()
    };
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(&format!(
            "error[dangling-link]: 8b8e724f: link 'relates' points to {gone}, which no item \
             here has. If the item was lost in an edit or a merge, bring it back; if another \
             took its place, link that one instead; or remove the link, which ends this trace \
             (`tyr unlink 8b8e724f relates {gone}`)"
        )),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains(
            "error[duplicate-unique-value]: 53f01fb8: field 'key' must be unique, but \
             'SW-BRK-1' is also used by 8b8e724f at requirements/software/brake-sw.md:4; "
        ) && r
            .stdout
            .contains("; the next free is SW-BRK-2 (`tyr set 53f01fb8 --field key=SW-BRK-2`)"),
        "{}",
        r.stdout
    );
    // Both pasted: the key first, so that SW-BRK-1 names one item again.
    let set = command(&r.stdout, "error[duplicate-unique-value]");
    let set: Vec<&str> = set.iter().map(String::as_str).collect();
    assert_eq!(tyr(p, &set).code, 0);
    let r = tyr(p, &["check"]);
    let unlink = command(&r.stdout, "error[dangling-link]");
    assert_eq!(
        unlink[..3],
        ["unlink", "SW-BRK-1", "relates"],
        "{}",
        r.stdout
    );
    let unlink: Vec<&str> = unlink.iter().map(String::as_str).collect();
    assert_eq!(tyr(p, &unlink).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        !r.stdout.contains("dangling-link") && !r.stdout.contains("duplicate-unique-value"),
        "{}",
        r.stdout
    );

    // A link to an obsolete item: the replacement in its place, or the link removed.
    assert_eq!(tyr(p, &["obsolete", "SW-BRK-1"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "warning[link-to-obsolete]: 224333b9: 'relates' link to SW-BRK-1, which is obsolete: \
             point it at the item that replaced it (`tyr link 224333b9 relates NEW --instead-of \
             SW-BRK-1`); without a replacement, removing it (`tyr unlink 224333b9 relates \
             SW-BRK-1`) ends this trace"
        ),
        "{}",
        r.stdout
    );
    let unlink = command(
        &r.stdout[r.stdout.find("[link-to-obsolete]: 224333b9").unwrap()..],
        "without a replacement, removing it",
    );
    let unlink: Vec<&str> = unlink.iter().map(String::as_str).collect();
    assert_eq!(tyr(p, &unlink).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        !r.stdout.contains("224333b9: 'relates' link"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="9c4f0b52-7e1d-4a8b-b3f6-2d5e8a1c7f90" type="integrationtest">
/// An item missing its closing tag gives one `nested-item` error naming the item read into
/// it, with no follow-on duplicates; an item without an id is named by its key, else its title.
/// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
/// </tyr-item>
#[test]
fn one_diagnostic_per_cause() {
    let d = example();
    let p = d.path();
    let sw = p.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    let close = concat!(
        "reviewed=\"v2:sha256:ddcaac33df16733a\"/>\n",
        "</tyr-item>\n"
    );
    assert!(text.contains(close));
    std::fs::write(
        &sw,
        text.replace(close, "reviewed=\"v2:sha256:ddcaac33df16733a\"/>\n"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "error[nested-item]: SW-BRK-1: <tyr-item> inside another item (item 53f01fb8 is ",
            "read as part of it, so it is missing); is the previous item missing </tyr-item>?"
        )),
        "{}",
        r.stdout
    );
    for code in ["duplicate-field", "duplicate-link", "text-in-tag-block"] {
        assert!(!r.stdout.contains(code), "{code}: {}", r.stdout);
    }
    std::fs::write(&sw, &text).unwrap();

    let doc = p.join("requirements/new.md");
    std::fs::write(
        &doc,
        concat!(
            "```xml tyr\n<tyr-item type=\"note\">\n```\n\n",
            "A note written by hand, without a key, and long enough to be cut.\n\n",
            "```xml tyr\n</tyr-item>\n```\n"
        ),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "error[missing-id]: \"A note written by hand, without a key,…\": item has no id"
        ),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="f4b8e2a9-1c6d-4e73-8a05-6d2c9b7e1f38" type="integrationtest">
/// A link the model does not allow between two types names what the source type may link
/// to, in `link`'s refusal and in `check`.
/// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
/// </tyr-item>
#[test]
fn refused_link_names_what_is_allowed() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "items:\n  - name: stk\n    fields:\n      - {name: key, type: string, unique: true}\n",
            "  - name: sys\n    fields:\n      - {name: key, type: string, unique: true}\n",
            "links:\n  - {name: satisfies, from: sys, to: stk}\n"
        ),
    )
    .unwrap();
    std::fs::write(
        p.join("r.md"),
        concat!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"sys\" key=\"S-1\">\nOne.\n</tyr-item>\n\n",
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002\" type=\"sys\" key=\"S-2\">\nTwo.\n",
            "<tyr-link type=\"satisfies\" target=\"aaaaaaaa-0000-4000-8000-000000000001\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    let r = tyr(p, &["link", "S-1", "S-2"]);
    assert!(
        r.stderr
            .contains("no link type is allowed from sys to sys; sys may link: satisfies → stk"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "'satisfies' links from sys to sys are not allowed; sys may link: ",
            "satisfies → stk"
        )),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="8e1d5c3b-4a72-4f96-b0e8-2c7a9f6d3b15" type="integrationtest">
/// A required link whose only target is obsolete is missing, and the message says that
/// link is there but does not count.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// </tyr-item>
#[test]
fn obsolete_target_does_not_count() {
    let d = example();
    let p = d.path();
    assert_eq!(tyr(p, &["obsolete", "SYS-BRK-2"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "error[missing-outgoing-link]: SW-BRK-2: needs at least one outgoing 'refines' link ",
            "to sys_req; the link to SYS-BRK-2 does not count: it is obsolete"
        )),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="69b57471-1009-4d17-aeac-e17b8973a907" type="integrationtest">
/// A link written by key that the model does not allow, to an item of this project or of
/// the external one, is reported at once as `link-not-allowed`, not as `link-by-key`, and
/// `check --fix` leaves it as written.
/// <tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"></tyr-link>
/// </tyr-item>
#[test]
fn forbidden_links_written_by_key() {
    let d = example();
    let p = d.path();
    let sw = p.join("requirements/software/brake-sw.md");
    let key = "<tyr-field name=\"key\">SW-BRK-2</tyr-field>\n";
    let text = std::fs::read_to_string(&sw).unwrap();
    assert!(text.contains(key));
    let forbidden = concat!(
        "<tyr-link type=\"refines\" target=\"SW-BRK-1\"/>\n",
        "<tyr-link type=\"refines\" target=\"CUS-BRK-1\"/>\n"
    );
    std::fs::write(&sw, text.replace(key, &format!("{key}{forbidden}"))).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains(
            "error[link-not-allowed]: SW-BRK-2: 'refines' links from sw_req to sw_req are not allowed"
        ) && r.stdout.contains(concat!(
            "error[link-not-allowed]: SW-BRK-2: 'refines' links from sw_req to ",
            "tyr/brake-customer-reqs:customer_req are not allowed"
        )) && !r.stdout.contains("link-by-key")
            && r.stdout.contains("2 errors, 0 warnings"),
        "{}",
        r.stdout
    );
    let before = std::fs::read_to_string(&sw).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(!r.stdout.contains("wrote the target's id"), "{}", r.stdout);
    assert_eq!(std::fs::read_to_string(&sw).unwrap(), before);
}

/// <tyr-item id="1c499df0-538d-4e43-b92e-a2394f7c89b2" type="integrationtest">
/// A suspect link is a warning: `check` passes, `check --strict` fails (exit status 1,
/// `failed:`, `ok` false in JSON).
/// <tyr-link type="verifies" target="42212ede-3b50-45c3-9f68-a364464a6708"></tyr-link>
/// </tyr-item>
#[test]
fn strict_fails_on_warnings() {
    let d = example();
    let p = d.path();
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);
    let r = tyr(
        p,
        &["set", "SYS-BRK-1", "--replace", "shall", "--with", "must"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(r.stdout.contains("ok: "), "{}", r.stdout);
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("[suspect-link]"), "{}", r.stdout);
    assert!(
        r.stdout.contains("failed: 8 items") && r.stdout.contains("0 errors, 2 warnings"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["check", "--strict", "--format", "json"]).json();
    assert_eq!(j["ok"], false, "{j}");
    assert_eq!(j["errors"], 0, "{j}");
    let j = tyr(p, &["check", "--format", "json"]).json();
    assert_eq!(j["ok"], true, "{j}");
}

/// <tyr-item id="016a13d2-6c0a-4c84-8423-eab426486605" type="integrationtest">
/// `tyr check --unscanned` reports a tag in a file the scan skips as an `unscanned-tag`
/// error, in text, JSON and the summary, and only within the paths given; without the flag
/// the check is as before.
/// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
/// </tyr-item>
#[test]
fn check_unscanned_files() {
    let d = example();
    let p = d.path();
    std::fs::write(
        path(p, "tests/extra.inc"),
        "// helpers\n// <tyr-item type=\"test\">\n// </tyr-item>\n",
    )
    .unwrap();
    std::fs::write(path(p, "tests/extra.c"), "/* <tyr-item type=\"test\"> */\n").unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(!r.stdout.contains("unscanned"), "{}", r.stdout);

    let r = tyr(p, &["check", "--unscanned"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(
        r.stdout.contains(concat!(
            "tests/extra.inc:2:4: error[unscanned-tag]: holds `<tyr-item` but no file type ",
            "reads .inc files: add .inc to a file type's extensions in the model, or the file ",
            "to .tyrignore"
        )),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains(concat!(
            "tests/extra.c:1:4: error[unscanned-tag]: holds `<tyr-item` but no item type ",
            "lists file type 'c' in its files"
        )),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["check", "--unscanned", "--format", "json"]);
    let codes: Vec<&str> = (r.json()["diagnostics"].as_array().unwrap().iter())
        .filter(|d| d["code"] == "unscanned-tag")
        .map(|d| d["file"].as_str().unwrap())
        .map(|f| if f.ends_with(".c") { "c" } else { "inc" })
        .collect();
    assert_eq!(codes, ["c", "inc"], "{}", r.stdout);

    let r = tyr(
        p,
        &["check", "--unscanned", "--summary", "--format", "json"],
    );
    assert!(r.stdout.contains("unscanned-tag"), "{}", r.stdout);
    assert_eq!(r.json()["errors"], 2, "{}", r.stdout);

    let r = tyr(p, &["check", "--unscanned", "requirements"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    let r = tyr(p, &["check", "--unscanned", "tests/extra.c"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(!r.stdout.contains("extra.inc"), "{}", r.stdout);
}

/// <tyr-item id="f9fd8d81-413e-400f-8bf8-308cddfa8029" type="integrationtest">
/// The binary gives the reports `validation/cases` expects, with exit status 1 where the
/// check fails: a case for each of `--strict`, `--require-externals`, `--unscanned`, a
/// PATH and `--rule`, and links made suspect, with the list `review --list` gives.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// <tyr-link type="verifies" target="5fdfffaf-15fb-4009-a19d-654e1d2aed0f"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn validation_cases_through_the_binary() {
    let cases = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../validation/cases");
    for name in [
        "wording",
        "external-unavailable-required",
        "unscanned-tag",
        "coverage-path-scope",
        "coverage-any-of",
        "fingerprint-differs",
    ] {
        let t = tempfile::tempdir().unwrap();
        copy_dir(&cases.join(name), t.path());
        let root = real_path(t.path());
        let expected: Value =
            serde_json::from_str(&std::fs::read_to_string(root.join("expected.json")).unwrap())
                .unwrap();
        let args: Vec<&str> = (expected["args"].as_array().unwrap().iter())
            .map(|a| a.as_str().unwrap())
            .collect();
        let coverage_args: Vec<&str> = (args.iter().copied())
            .filter(|a| !matches!(*a, "--strict" | "--unscanned" | "--require-externals"))
            .collect();
        // Check takes neither coverage's flags nor their values.
        let coverage_only = |i: usize| {
            let flag = |a: &str| matches!(a, "--type" | "--rule");
            flag(args[i]) || (i > 0 && flag(args[i - 1]))
        };
        let check_args: Vec<&str> = (0..args.len())
            .filter(|&i| !coverage_only(i))
            .map(|i| args[i])
            .collect();
        // Each string with the copy's root as `<case>` and `/` after it, as the cases'
        // harness writes them (a Windows path in JSON is escaped: parse first).
        fn under(v: &mut Value, root: &str) {
            match v {
                Value::String(s) if s.contains(root) => {
                    *s = s.replace(root, "<case>").replace('\\', "/")
                }
                Value::Array(a) => a.iter_mut().for_each(|v| under(v, root)),
                Value::Object(o) => o.values_mut().for_each(|v| under(v, root)),
                _ => {}
            }
        }
        let normalised = |r: &Run| {
            let mut v: Value = serde_json::from_str(&r.stdout)
                .unwrap_or_else(|e| panic!("{name}: {e}: {}", r.stdout));
            under(&mut v, &root.to_string_lossy());
            v
        };
        let check = tyr(
            &root,
            &[&["check", "--format", "json"], &check_args[..]].concat(),
        );
        assert_eq!(normalised(&check), expected["check"], "{name}");
        let failed = expected["check"]["ok"] == json!(false);
        assert_eq!(check.code, i32::from(failed), "{name}");
        let coverage = tyr(
            &root,
            &[&["coverage", "--format", "json"], &coverage_args[..]].concat(),
        );
        assert_eq!(normalised(&coverage), expected["coverage"], "{name}");
        assert_eq!(coverage.code, 0, "{name}");
        if expected.get("review").is_some() {
            let review = tyr(&root, &["review", "--list", "--format", "json"]);
            assert_eq!(normalised(&review), expected["review"], "{name}");
            assert_eq!(review.code, 0, "{name}");
        }
    }
}

/// <tyr-item id="0715c0e1-d100-4f48-ade5-257318d4cf86" type="integrationtest">
/// A check over no items warns `no-items`, which `--strict` fails on; coverage counts a
/// rule over no items apart from those met, and says there is nothing to cover when no
/// rule has an item. `coverage --strict` that fails with no link missing says why in its last
/// line: a rule without items, without one that needs the link or not checked, or no rule.
/// <tyr-link type="verifies" target="28009434-ea4b-4c9c-891f-dc8ee79e9fb0"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// </tyr-item>
#[test]
fn a_check_over_nothing_does_not_pass() {
    let t = tempfile::tempdir().unwrap();
    let root = real_path(t.path());
    std::fs::write(
        root.join("tyr-model.yaml"),
        concat!(
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n  - name: test\n",
            "links:\n  - {name: refines, from: req, to: req, require_outgoing: true}\n",
            "  - {name: verifies, from: test, to: req, require_outgoing: true}\n"
        ),
    )
    .unwrap();
    let last = |r: &Run| r.stdout.lines().last().unwrap_or("").to_string();
    let r = tyr(&root, &["check", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("warning[no-items]"), "{}", r.stdout);
    assert_eq!(tyr(&root, &["check"]).code, 0);
    let r = tyr(&root, &["coverage"]);
    assert_eq!(
        last(&r),
        "no items yet: 2 rules, nothing to cover",
        "{}",
        r.stdout
    );
    std::fs::write(
        root.join("r.md"),
        concat!(
            "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\">\nA.\n",
            "<tyr-link type=\"refines\" target=\"aaaaaaaa-0000-4000-8000-000000000001\"/>\n",
            "</tyr-item>\n"
        ),
    )
    .unwrap();
    let r = tyr(&root, &["coverage"]);
    assert!(r.stdout.contains("none written yet"), "{}", r.stdout);
    assert_eq!(
        last(&r),
        "covered: 1 rule, every item has its links; no items yet: 1 rule",
        "{}",
        r.stdout
    );
    // The gate says why it fails, though nothing is missing.
    let strict = |model: &str, args: &[&str]| {
        let model = format!(
            "files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n  - name: test\n{model}"
        );
        std::fs::write(root.join("tyr-model.yaml"), model).unwrap();
        let mut all = vec!["coverage", "--strict"];
        all.extend(args);
        let r = tyr(&root, &all);
        (r.code, last(&r))
    };
    let refines = "links:\n  - {name: refines, from: req, to: req, require_outgoing: true}\n";
    let verifies = "  - {name: verifies, from: test, to: req, require_outgoing: true}\n";
    let excused = "  - {name: verifies, from: req, to: req, require_outgoing: {except: [{items: 'true', reason: Why.}]}}\n";
    let away = "  - {name: verifies, from: req, to: 'demo/up:need', require_incoming: true}\nexternals:\n  - {id: demo/up, path: ../nowhere}\nid: demo/down\n";
    let met = "covered: 1 rule, every item has its links";
    for (model, args, code, want) in [
        (
            format!("{refines}{verifies}"),
            &[] as &[&str],
            1,
            "failed: 1 rule holds for no item yet, and --strict asks for at least one",
        ),
        (
            format!("{refines}{verifies}"),
            &["r.md"],
            1,
            "failed: 1 rule holds for no item in scope, and --strict asks for at least one",
        ),
        (
            format!("{refines}{excused}"),
            &[],
            1,
            "failed: no item needs the link of 1 rule, and --strict asks for at least one",
        ),
        (
            format!("{refines}{away}"),
            &[],
            1,
            "failed: not checked: links into demo/up (not available)",
        ),
        (
            String::new(),
            &[],
            1,
            "failed: no coverage rule in the model (require_incoming / require_outgoing), and --strict asks for a rule that is met",
        ),
        (refines.to_string(), &[], 0, met),
        (
            format!("{refines}{verifies}"),
            &["--rule", "refines"],
            0,
            met,
        ),
    ] {
        let got = strict(&model, args);
        assert_eq!(got, (code, want.to_string()), "{model}");
    }
}

/// <tyr-item id="c50847fa-01ec-48ec-aa7c-7c4993c9c56f" type="integrationtest">
/// The last line of `check` says how many of the items it counts are obsolete, of those in
/// the paths given only, and nothing where none is; JSON has the number as `obsolete`.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// </tyr-item>
#[test]
fn check_counts_obsolete_items() {
    let d = example();
    let p = d.path();
    let last = |args: &[&str]| {
        let r = tyr(p, args);
        r.stdout.lines().last().unwrap_or_default().to_string()
    };
    assert!(!last(&["check"]).contains("obsolete"));
    let before = tyr(p, &["check", "--format", "json"]).json();
    assert!(before.get("obsolete").is_none(), "{before}");
    let r = tyr(p, &["obsolete", "SW-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v = tyr(p, &["check", "--format", "json"]).json();
    assert_eq!((&v["items"], &v["obsolete"]), (&before["items"], &1.into()));
    let line = last(&["check"]);
    let want = format!(": {} items (1 obsolete), ", v["items"]);
    assert!(line.contains(&want), "{line}");
    let line = last(&["check", "requirements/system"]);
    assert!(!line.contains("obsolete"), "{line}");
}

/// <tyr-item id="3a457083-07b8-433b-ad6e-3bb5f5362e42" type="integrationtest">
/// A misspelt tag fails `tyr check` without `--strict`, naming the tag meant. A text with one is
/// refused by `set`, `create` and `doc`, with the same words; an edit of
/// something else in a file that holds one works and keeps it, one in backticks may be written,
/// and one that is there can be mended with `set` and `doc`.
/// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
/// </tyr-item>
#[test]
fn an_unknown_tag_fails_the_check_and_is_not_written() {
    let d = example();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let before = read(p, sw);
    let said = "`<tyr-lnik>` is no tag tyr knows: it is read as text; did you mean `<tyr-link>`?";
    let bad = "See <tyr-lnik type=\"refines\" target=\"x\"/>.";
    for args in [
        &["set", "SW-BRK-1", "--text", bad][..],
        &["set", "SW-BRK-1", "--replace", "shall", "--with", bad],
        &[
            "create",
            "sw_req",
            sw,
            "-f",
            "key=SW-BRK-#",
            "-f",
            "asil=B",
            "--text",
            bad,
        ],
        &["doc", sw, "--add", bad],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}{}", r.stdout, r.stderr);
        assert!(r.stderr.contains(said), "{args:?}: {}", r.stderr);
        assert_eq!(read(p, sw), before, "{args:?}");
    }
    // Judged where it lands: put together by the edit, or an example in its line.
    let r = tyr(p, &["doc", sw, "--add", "See &lt;tyr-lnik>."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["doc", sw, "--replace", "&lt;", "--with", "<"]);
    assert!(r.code == 2 && r.stderr.contains(said), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "doc",
            sw,
            "--replace",
            "&lt;tyr-lnik>",
            "--with",
            "`<tyr-lnik>`",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["doc", sw, "--add", "Ask <tyr-users@example.org>."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let quoted = "See `<tyr-lnik>` for the wrong way.";
    let r = tyr(p, &["doc", sw, "--add", quoted]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    // By hand, at the end of the document.
    let text = read(p, sw) + "\n" + bad + "\n";
    std::fs::write(p.join(sw), &text).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let line = text.lines().count();
    let found = format!("{sw}:{line}:5: error[unknown-tag]: {said}");
    assert!(r.stdout.contains(&found), "{}", r.stdout);
    assert_eq!(r.stdout.matches("unknown-tag").count(), 1, "{}", r.stdout);
    let r = tyr(p, &["set", "SW-BRK-1", "asil=B"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["doc", sw, "--add", "A last line."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sw).contains(&format!("{bad}\n")), "{}", read(p, sw));

    // And mended, in the document and in an item's text.
    let r = tyr(p, &["doc", sw, "--replace", bad, "--with", "Mended."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, sw).replacen("shall command", "<tyr-note> shall command", 1);
    std::fs::write(p.join(sw), &text).unwrap();
    assert_eq!(tyr(p, &["check"]).code, 1);
    let r = tyr(
        p,
        &[
            "set",
            "SW-BRK-1",
            "--replace",
            "<tyr-note> shall",
            "--with",
            "shall",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("unknown-tag"), "{}", r.stdout);
}

/// <tyr-item id="29481679-ef81-4cee-85f5-d1c9cf984aeb" type="integrationtest">
/// With paths `check` fails for the mistakes of these files, of the model and of the list of
/// known gaps, and for an outdated entry of an item in these files, but for none of an item
/// in another file, of one that is gone or of another project, which the check of the whole
/// project and one of the list report.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// <tyr-link type="verifies" target="dcc7d53c-fd02-4c70-8100-3e1dfedd5f04"></tyr-link>
/// </tyr-item>
#[test]
fn outdated_gaps_of_other_files_fail_no_check_of_a_file() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let id = |n: u32| format!("{n:08}-0000-4000-8000-000000000000");
    let write = |file: &str, text: &str| std::fs::write(p.join(file), text).unwrap();
    let model = concat!(
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: req\n  - name: test\n",
        "links:\n  - {name: verifies, from: test, to: req, require_incoming: true}\n",
    );
    write("tyr-model.yaml", model);
    let item = |n: u32, ty: &str, more: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\">\n### I{n}\n{more}</tyr-item>\n\n",
            id(n)
        )
    };
    let verifies = |n: u32| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(n));
    write("a.md", &item(1, "req", ""));
    write("b.md", &item(2, "req", ""));
    write(
        "t.md",
        &(item(3, "test", &verifies(1)) + &item(4, "test", &verifies(2))),
    );
    let gaps = |missing: &str, items: &[String]| {
        let items: String = items.iter().map(|i| format!("      - {i}\n")).collect();
        format!("  - missing: {missing}\n    reason: Later.\n    items:\n{items}")
    };
    let closed = "incoming verifies from test";
    // The lines of the list that a check of `args` names, and whether it passes.
    let told = |args: &[&str]| {
        let all = [&["check", "--strict", "--format", "json"], args].concat();
        let r = tyr(p, &all);
        let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
        let lines: Vec<u64> = (v["diagnostics"].as_array().unwrap().iter())
            .filter(|d| d["file"] == "tyr-known-gaps.yaml")
            .map(|d| d["line"].as_u64().unwrap())
            .collect();
        (lines, r.code == 0)
    };
    write(
        "tyr-known-gaps.yaml",
        &format!("gaps:\n{}", gaps(closed, &[id(1), id(9)])),
    );
    assert_eq!(told(&[]), (vec![5, 6], false));
    assert_eq!(told(&["b.md"]), (vec![], true));
    assert_eq!(told(&["b.md", "t.md"]), (vec![], true));
    assert_eq!(told(&["a.md"]), (vec![5], false));
    assert_eq!(told(&["tyr-known-gaps.yaml", "b.md"]), (vec![5, 6], false));
    // On one line, each is told for itself.
    for list in [
        format!(
            "  - missing: {closed}\n    reason: Later.\n    items: [{}, {}]\n",
            id(1),
            id(9)
        ),
        format!(
            "  - {{missing: {closed}, reason: Later., items: [{}, {}]}}\n",
            id(1),
            id(9)
        ),
    ] {
        write("tyr-known-gaps.yaml", &format!("gaps:\n{list}"));
        assert_eq!(told(&[]).0.len(), 2);
        assert_eq!(told(&["a.md"]).0.len(), 1);
        assert_eq!(told(&["b.md"]), (vec![], true));
    }
    // What is wrong with an entry itself: its rule, its project; and with the whole list.
    let other = format!("demo/none:{}", id(1));
    let list = gaps("incoming checks from test", &[id(1)]) + &gaps(closed, &[other]);
    write("tyr-known-gaps.yaml", &format!("gaps:\n{list}"));
    assert_eq!(told(&["b.md"]), (vec![2, 9], false));
    write("tyr-known-gaps.yaml", "gaps:\n  - missing: nothing\n");
    assert!(!told(&["b.md"]).1);
    std::fs::remove_file(p.join("tyr-known-gaps.yaml")).unwrap();
    assert_eq!(told(&["b.md"]), (vec![], true));
    // The model's own: another project that is not there, in one line though its model is broken.
    std::fs::create_dir(p.join("part")).unwrap();
    write("part/tyr-model.yaml", "items:\n  - name: [\n  x: {\n");
    write(
        "tyr-model.yaml",
        &format!("id: demo/top\nexternals:\n  - {{id: demo/part, path: part}}\n{model}"),
    );
    let r = tyr(p, &["check", "--strict", "b.md"]);
    assert_eq!(r.code, 1, "{}{}", r.stdout, r.stderr);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 3, "{}", r.stdout);
    assert!(lines[0].contains("warning[external-unavailable]: project 'demo/part'"));
    assert!(lines[0].ends_with("(see `tyr projects`)"), "{}", lines[0]);
}

/// <tyr-item id="9e60fba0-54de-4643-8222-261276d6af9d" type="integrationtest">
/// A requirement whose tags are in capitals fails `check`, which names the right spelling,
/// and `coverage --strict`, and is no requirement; `--unscanned` finds one in a file that is
/// not read. A table in a comment that shows such a title holds no tag after `--fix`.
/// <tyr-link type="verifies" target="ce1360d8-608b-4da4-aa45-f3ea7863d740"></tyr-link>
/// <tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"></tyr-link>
/// <tyr-link type="verifies" target="e378f115-c475-48ea-b222-bc802a148028"></tyr-link>
/// </tyr-item>
#[test]
fn a_requirement_in_capitals_is_not_overlooked() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let write = |file: &str, text: &str| std::fs::write(p.join(file), text).unwrap();
    write(
        "tyr-model.yaml",
        concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: req\n  - name: test\n    files: [markdown, rust]\n",
            "links:\n  - {name: verifies, from: test, to: req, require_incoming: true}\n",
        ),
    );
    let good = "<tyr-item id=\"00000001-0000-4000-8000-000000000000\" type=\"req\">\n### The `<TYR-ITEM>` tag, &lt;Tyr-Link>\n</tyr-item>\n";
    let test = concat!(
        "/// <tyr-item id=\"00000002-0000-4000-8000-000000000000\" type=\"test\">\n/// Reads it.\n",
        "/// <tyr-link type=\"verifies\" target=\"00000001-0000-4000-8000-000000000000\"></tyr-link>\n",
        "/// </tyr-item>\n#[test]\nfn reads() {}\n\n",
        "/// <tyr-table columns=\"title\">\n/// <tyr-query q='type == \"req\"'></tyr-query>\n/// </tyr-table>\n",
        "/// See <tyr-ref target=\"00000001-0000-4000-8000-000000000000\" show=\"key-title\"></tyr-ref>.\nfn table() {}\n",
    );
    write("r.md", good);
    write("t.rs", test);
    let fixed = tyr(p, &["check", "--fix"]);
    assert_eq!(fixed.code, 0, "{}", fixed.stdout);
    let written = std::fs::read_to_string(p.join("t.rs")).unwrap();
    assert!(written.contains("&lt;TYR-ITEM>"), "{written}");
    let strict = tyr(p, &["check", "--strict"]);
    assert_eq!(strict.code, 0, "{}{written}", strict.stdout);

    let id = "00000003-0000-4000-8000-000000000000";
    write(
        "r.md",
        &format!("{good}\n<TYR-ITEM id=\"{id}\" type=\"req\">\n### Lost\n</TYR-ITEM>\n"),
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("r.md:5:1: error[unknown-tag]: `<TYR-ITEM>` is no tag tyr knows: it is read as text; did you mean `<tyr-item>`?\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("failed: 2 items"), "{}", r.stdout);
    assert_eq!(tyr(p, &["coverage", "--strict"]).code, 1);
    // A file that is not read.
    write("r.md", good);
    write("notes.txt", "<Tyr-Item type=\"req\">\n");
    assert_eq!(tyr(p, &["check"]).code, 0);
    let r = tyr(p, &["check", "--unscanned"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("notes.txt:1:1: error[unscanned-tag]: holds `<Tyr-Item` but no file type reads .txt files"),
        "{}",
        r.stdout
    );
}
