//! `tyr create`: one item, many from a file, templates and places.

use super::*;

/// <tyr-item id="a8e3fb1d-98c3-43b3-b635-2eedfb088c07" type="integrationtest">
/// The link of a new item without a text waits for a review, by the built-in template and by one
/// of the type's own, and the answer says why; with a text it is reviewed.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_of_an_item_without_text_waits() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml");
    let builtin = model.replace("    template: templates/sw_req.md.j2\n", "");
    assert_ne!(model, builtin);
    let why = "to be reviewed: the new item's title or text is still a placeholder";
    for (k, model) in [model, builtin].iter().enumerate() {
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        for text in [
            None,
            Some("When it is dark, the brake software shall light the lamp."),
        ] {
            let file = format!("requirements/software/new{k}{}.md", text.is_some());
            let mut args = vec!["create", "sw_req", &file, "--title", "Lamp", "-f", "asil=B"];
            args.extend(["-l", "SYS-BRK-1", "-f", "key=SW-BRK-#"]);
            args.extend(text.iter().flat_map(|t| ["--text", t]));
            let r = tyr(p, &args);
            assert_eq!(r.code, 0, "{}", r.stderr);
            assert_eq!(r.stdout.contains(why), text.is_none(), "{}", r.stdout);
            assert_eq!(read(p, &file).contains("reviewed="), text.is_some());
        }
    }
    // Of a test, whose title is its text.
    for title in [None, Some("Lights the lamp.")] {
        let file = format!("tests/test_new{}.py", title.is_some());
        std::fs::write(p.join(&file), "def test_a():\n    pass\n").unwrap();
        let mut args = vec!["create", "test", &file, "--line", "1", "-l", "SW-BRK-1"];
        args.extend(title.iter().flat_map(|t| ["--title", t]));
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(r.stdout.contains(why), title.is_none(), "{}", r.stdout);
        assert_eq!(read(p, &file).contains("reviewed="), title.is_some());
    }
}

/// <tyr-item id="c8540660-ea02-4b1b-8be4-6ac409e797d6" type="integrationtest">
/// `create` puts a new file under the first base where its folder exists inside the
/// project: from an index's directory a path relative to the project and one relative
/// to the top both land in the project, as with `-C`; a folder found nowhere is made
/// under the project.
/// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
/// <tyr-link type="verifies" target="ee4189ca-9c06-4259-a743-3780a580ef75"></tyr-link>
/// </tyr-item>
#[test]
fn create_finds_the_folder_of_a_new_file() {
    let d = example();
    let top = d.top();
    let create = |dir: &std::path::Path, args: &[&str], file: &str| {
        let mut all = args.to_vec();
        all.extend([
            "create",
            "sys_req",
            file,
            "--title",
            "New",
            "-f",
            "key=SYS-BRK-#",
        ]);
        all.extend(["-f", "asil=QM"]);
        let r = tyr(dir, &all);
        assert_eq!(r.code, 0, "{all:?}: {}", r.stderr);
        assert!(r.stdout.contains("requirements/system/"), "{}", r.stdout);
    };
    // With -C, from the top: the path from the top, as before the path from the project.
    create(top, &["-C", "brake"], "brake/requirements/system/c1.md");
    create(top, &["-C", "brake"], "requirements/system/c2.md");
    std::fs::write(top.join("tyr-index.yaml"), "projects: [brake]\n").unwrap();
    create(top, &[], "requirements/system/i1.md");
    create(top, &[], "brake/requirements/system/i2.md");
    for f in ["c1", "c2", "i1", "i2"] {
        assert!(
            d.path()
                .join(format!("requirements/system/{f}.md"))
                .is_file(),
            "{f}"
        );
    }
    assert!(!d.path().join("brake").exists());
    let r = tyr(top, &["create", "note", "notes/n.md", "--title", "N"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(d.path().join("notes/n.md").is_file());
}

/// <tyr-item id="195c1509-a3d7-4b9c-a7d8-992e32d74469" type="integrationtest">
/// `create --after` inserts after an item; without a file it prints.
/// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
/// </tyr-item>
#[test]
fn create_after_and_to_stdout() {
    let d = example();
    let p = d.path();
    let r = tyr(
        p,
        &[
            "create", "note", "--after", "SW-BRK-1", "--title", "Between",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, "requirements/software/brake-sw.md");
    let a = text.find("Pedal to actuator latency").unwrap();
    let b = text.find("### Between").unwrap();
    let c = text.find("Brake light output").unwrap();
    assert!(a < b && b < c);

    let r = tyr(p, &["create", "test", "--title", "Paste me"]);
    assert!(r.stdout.starts_with("// <tyr-item id=\""), "{}", r.stdout);
    assert!(r.stdout.contains("// Paste me\n// </tyr-item>\n"));
}

/// <tyr-item id="c61d4e8b-7a05-4f93-b2c8-0e9a5d3f1b27" type="integrationtest">
/// `create --line` puts a test above its function and its `#[test]`, and says which code
/// it is above, in text and in JSON.
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// </tyr-item>
#[test]
fn create_at_a_line() {
    let d = example();
    let p = d.path();
    let lib = path(p, "src/lib.rs");
    let mut text = read(p, "src/lib.rs");
    text.push_str(concat!(
        "\n#[cfg(test)]\nmod more {\n    #[test]\n",
        "    fn pressure_is_kept() {\n        assert_eq!(super::apply(3), 3);\n    }\n}\n"
    ));
    std::fs::write(&lib, &text).unwrap();
    let r = tyr(
        p,
        &[
            "create",
            "test",
            "src/lib.rs",
            "--line",
            "23",
            "-l",
            "verifies=SW-BRK-1",
            "--title",
            "Pressure is kept.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("  src/lib.rs:22, above `fn pressure_is_kept`"),
        "{}",
        r.stdout
    );
    let now = read(p, "src/lib.rs");
    assert!(
        now.contains("    /// </tyr-item>\n    #[test]\n    fn pressure_is_kept() {"),
        "{now}"
    );
    let r = tyr(
        p,
        &[
            "--format",
            "json",
            "create",
            "test",
            "src/lib.rs",
            "--line",
            "4",
            "--title",
            "Applies.",
        ],
    );
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    assert_eq!(v["code_below"], "pub fn apply", "{}", r.stdout);
}

/// <tyr-item id="f3c9c8b0-b152-4a35-823b-d882c053f063" type="integrationtest">
/// `create --line N --expected CODE` writes above the code only where line N still reads as
/// CODE, its indentation aside. Other code there is a conflict that names both and where
/// CODE is now, or that it is gone or there twice, and the file stays as it is; also for a
/// line that is blank or past the end by now. Without a line of code it is refused.
/// <tyr-link type="verifies" target="96f67ea5-0300-4a08-94fb-11d39b8cf848"></tyr-link>
/// <tyr-link type="verifies" target="79019159-f7fe-4c62-94ef-88b444e7d6cd"></tyr-link>
/// </tyr-item>
#[test]
fn create_at_a_line_as_it_was_read() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: test\n  - name: req\n",
    )
    .unwrap();
    let c = |body: &str| format!("void test_one(void) {{\n}}\n\n{body}\nint last;\n");
    let file = p.join("t.c");
    let two = "  void test_two(void) {\n  }\n";
    let make = |line: &str, code: &str| {
        let args = ["create", "test", "t.c", "--line", line, "--expected", code];
        tyr(p, &[&args[..], &["--title", "Two."]].concat())
    };
    for (now, line, said) in [
        // Two lines came above it.
        (
            c(&format!("void test_new(void) {{\n}}\n{two}")),
            "4",
            "line 4 of t.c changed since it was read: it holds `void test_new(void) {` now, not `void test_two(void) {`, which is on line 6 now",
        ),
        (
            c("void test_2(void) {\n}\n"),
            "4",
            "which the file no longer has: read the file again",
        ),
        (
            c(&format!("\n{two}{two}")),
            "4",
            "it is blank now, not `void test_two(void) {`, which is there 2 times now, first on line 5",
        ),
        (c(two), "40", "it is past the end of the file now, not"),
    ] {
        std::fs::write(&file, &now).unwrap();
        let r = make(line, "void test_two(void) {");
        assert_ne!(r.code, 0);
        assert!(r.stderr.contains(said), "{said}: {}", r.stderr);
        assert_eq!(read(p, "t.c"), now);
    }
    std::fs::write(&file, c(two)).unwrap();
    // Without it, what stands there gets the item, as before.
    let r = make("4", "void test_two(void) {");
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("above `void test_two`"), "{}", r.stdout);

    std::fs::write(p.join("r.md"), "# R\n\n## Limits\n").unwrap();
    for args in [&["t.c"][..], &["r.md", "--under", "Limits", "--line", "3"]] {
        let more = ["--title", "T", "--expected", "x"];
        let r = tyr(p, &[&["create", "req"], args, &more].concat());
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(r.stderr.contains("with `--line`"), "{}", r.stderr);
    }
}

/// <tyr-item id="0d7e3b96-5a21-4c8f-b4e0-9f6a2c1d8e53" type="integrationtest">
/// `create --before` in a Rust file puts the new test into the other one's comment, above
/// its tag, about the same function.
/// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
/// </tyr-item>
#[test]
fn create_before_in_a_source_file() {
    let d = example();
    let p = d.path();
    let r = tyr(
        p,
        &[
            "create",
            "test",
            "--before",
            "a40ea637",
            "-l",
            "verifies=SW-BRK-2",
            "--title",
            "Light goes off again.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("  src/lib.rs:10, above `fn light_on_while_braking`"),
        "{}",
        r.stdout
    );
    let text = read(p, "src/lib.rs");
    assert!(
        text.contains("    /// Light goes off again.\n")
            && text.contains(concat!(
                "    /// </tyr-item>\n    ///\n",
                "    /// <tyr-item id=\"a40ea637-768d-40ac-9d46-af6af887a459\" type=\"test\">\n"
            )),
        "{text}"
    );
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
}

/// <tyr-item id="6ac15646-60dd-47e2-a75d-679127ba3a78" type="integrationtest">
/// `create --text` puts the text below the title, from an argument or from standard input,
/// in templates with and without a `text` slot.
/// <tyr-link type="verifies" target="8935eb81-07ed-49d8-a1f2-0ac7a149e479"></tyr-link>
/// </tyr-item>
#[test]
fn create_with_text() {
    let d = example();
    let p = d.path();
    // The example's sw_req template has no text slot: the text follows the title line.
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/new.md",
            "--title",
            "Hold",
            "-f",
            "key=SW-BRK-9",
            "-f",
            "asil=QM",
            "--text",
            "The brake shall hold.\n\nSecond.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let t = read(p, "requirements/software/new.md");
    assert!(t.contains("### Hold\n\nThe brake shall hold."), "{t}");
    assert!(!t.contains("When [trigger]"), "{t}");

    // The built-in template has one; `-` reads standard input.
    let mut child = tyr_core::vcs::command_outside_repository(env!("CARGO_BIN_EXE_tyr"))
        .args(["create", "note", "--title", "Piped", "--text", "-"])
        .current_dir(p)
        .env("NO_COLOR", "1")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"From standard input.\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("### Piped\n\nFrom standard input.\n"), "{s}");
    assert!(!s.contains("TODO"), "{s}");
}

/// <tyr-item id="d5d62805-e5f1-400a-a77d-6854917b6a88" type="integrationtest">
/// An item written without a key where its type leaves it optional says so, in text and
/// JSON, with the `tyr set` that gives it one: the prefix of the nearest item above, the
/// field whatever its name, never a derived one; that command then gives the next free
/// number. With a key, or only printed, nothing is said; a taken key names the next free.
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn create_without_a_key_says_how_to_add_one() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "items:\n",
            "  - name: req\n    files: [markdown]\n    fields:\n",
            "      - {name: full, type: string, unique: true, derive: '{ref}/{part}'}\n",
            "      - {name: ref, type: {type: pattern, regex: '[A-Z]+-\\d+'}, unique: true}\n",
            "      - {name: part, type: string}\n",
            "  - name: note\n    files: [markdown]\n    fields:\n",
            "      - {name: part, type: string}\n",
        ),
    )
    .unwrap();
    let new = |file: &str, more: &[&str]| {
        let r = tyr(
            p,
            &[&["create", "req", file, "--title", "T"], more].concat(),
        );
        assert_eq!(r.code, 0, "{}", r.stderr);
        r
    };
    // No req has a key yet, and the pattern gives no prefix.
    let r = new("a.md", &[]);
    assert!(r.stdout.contains(" ref=PREFIX-#` gives it"), "{}", r.stdout);
    assert!(!new("a.md", &["-f", "ref=PED-1"]).stdout.contains("no key"));
    new("b.md", &["-f", "ref=LMP-7"]);
    new("b.md", &["-f", "ref=LMP-8"]);

    let r = new("a.md", &[]);
    let id = r.stdout.split_whitespace().nth(1).unwrap()[..8].to_string();
    let how = format!("no key: `tyr set {id} ref=PED-#` gives it the next free one");
    assert!(r.stdout.ends_with(&format!("\n  {how}\n")), "{}", r.stdout);
    let r = tyr(p, &["set", &id, "ref=PED-#"]);
    assert!(r.stdout.contains("ref: + PED-2"), "{}", r.stdout);
    let j = new("b.md", &["--format", "json"]).json();
    assert!(j["no_key"].as_str().unwrap().contains(" ref=LMP-#`"), "{j}");

    let r = tyr(p, &["create", "note", "a.md", "--title", "N"]);
    assert!(!r.stdout.contains("no key"), "{}", r.stdout);
    assert!(!tyr(p, &["create", "req"]).stdout.contains("no key"));
    let r = tyr(p, &["create", "req", "a.md", "-f", "ref=PED-1"]);
    assert!(
        r.stderr.contains("'PED-1' is already used by") && r.stderr.contains("next free is PED-3"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="e0f4d47e-69b3-469b-9e9e-7752af83be92" type="integrationtest">
/// `PREFIX#` takes the next free number (past gaps, keeping zero padding), a missing
/// required key with a fixed prefix is filled, the result reports both, and completion
/// offers `PREFIX#`.
/// <tyr-link type="verifies" target="36e71163-08fb-4ce4-84e1-e18b0f10597a"></tyr-link>
/// </tyr-item>
#[test]
fn create_next_free_key() {
    let d = example();
    let p = d.path();
    let new = |key: &str| {
        tyr(
            p,
            &[
                "create",
                "sw_req",
                "requirements/software/new.md",
                "--title",
                "N",
                "-f",
                key,
                "-f",
                "asil=QM",
                "--format",
                "json",
            ],
        )
    };
    let r = new("key=SW-BRK-#");
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.json()["assigned"]["key"], "SW-BRK-3");
    assert_eq!(new("key=SW-BRK-010").code, 0);
    let r = new("key=SW-BRK-#");
    assert_eq!(r.json()["assigned"]["key"], "SW-BRK-011");
    let r = new("key=SW-NEW-#");
    assert_eq!(r.json()["assigned"]["key"], "SW-NEW-1");
    // Text output names the chosen value.
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/new.md",
            "--title",
            "N",
            "-f",
            "key=SW-NEW-#",
            "-f",
            "asil=QM",
        ],
    );
    assert!(
        r.stdout
            .starts_with("created SW-NEW-2 at the end of new.md, "),
        "{}",
        r.stdout
    );
    let c = complete(p, &["tyr", "create", "sw_req", "-f", "key="]);
    assert!(c.contains(&"key=SW-BRK-#".to_string()), "{c:?}");
    assert!(c.contains(&"key=SW-NEW-#".to_string()), "{c:?}");

    // A required unique key whose pattern is a fixed prefix and a number is filled in.
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: req\n    files: [markdown]\n    fields:\n      - {name: key, type: {type: pattern, regex: 'REQ-\\d+'}, required: true, unique: true}\n",
    )
    .unwrap();
    for want in ["REQ-1", "REQ-2"] {
        let r = tyr(
            p,
            &[
                "create", "req", "reqs.md", "--title", "R", "--format", "json",
            ],
        );
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert_eq!(r.json()["assigned"]["key"], want);
    }
    assert_eq!(tyr(p, &["check"]).code, 0);
}

/// <tyr-item id="70c9b3e5-46d8-4a1f-a2be-9d5e08f7c134" type="integrationtest">
/// A name `create --from` does not know is refused with the one meant and its line, before
/// anything is written, where the link it gave would be left out.
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// </tyr-item>
#[test]
fn create_from_a_file_refuses_unknown_names() {
    let d = example();
    let p = d.path();
    let list = "[\n  {\"title\": \"Hold\", \"links\": [\"refines=SYS-BRK-1\"]}\n]\n";
    std::fs::write(p.join("items.json"), list).unwrap();
    let file = "requirements/software/many.md";
    let r = tyr(p, &["create", "sw_req", file, "--from", "items.json"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    let says =
        "--from items.json: unknown argument 'links' at line 2 column 27; did you mean 'link'?";
    assert!(r.stderr.contains(says), "{}", r.stderr);
    assert!(!p.join(file).exists());
}

/// <tyr-item id="c4a7e2b9-1d3f-4e6a-8b5c-7f0e9d2a1b63" type="integrationtest">
/// `tyr create --from FILE` makes several items from a JSON list, as the `items` argument
/// of the operation does: TYPE and FILE apply to all, keys count up, later items link to
/// earlier ones, and fields come as an object or as name=value strings.
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// </tyr-item>
#[test]
fn create_many_from_a_file() {
    let d = example();
    let p = d.path();
    std::fs::write(
        p.join("items.json"),
        r#"[
            {"title": "Hold on a slope", "fields": {"key": "SW-BRK-#", "asil": "B"}, "link": ["refines=SYS-BRK-1"]},
            {"title": "Release smoothly", "fields": ["key=SW-BRK-#", "asil=A"], "link": ["refines=SYS-BRK-1"]}
        ]"#,
    )
    .unwrap();
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/many.md",
            "--from",
            "items.json",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    let keys: Vec<&str> = j["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys.len(), 2, "{j}");
    assert_ne!(keys[0], keys[1]);
    let t = read(p, "requirements/software/many.md");
    assert!(
        t.find("Hold on a slope").unwrap() < t.find("Release smoothly").unwrap(),
        "{t}"
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "x.md",
            "--from",
            "items.json",
            "--title",
            "No",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
}

/// <tyr-item id="5c0ffb45-9f5f-446b-abad-424a855ffbfa" type="integrationtest">
/// A heading that starts `--text` keeps its level: the built-in template writes the title
/// at it (else at `###`), a template of its own gets it as `level`, and one that does not
/// use `level` has its title heading set to it; seven `#` or `#hashtag` are no heading.
/// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
/// </tyr-item>
#[test]
fn create_keeps_heading_level() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    std::fs::create_dir_all(p.join("t")).unwrap();
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "items:\n  - name: req\n  - name: deep\n    template: t/deep.md.j2\n",
            "  - name: plain\n    template: t/plain.md.j2\n",
            "  - name: fixed\n    template: t/fixed.md.j2\n"
        ),
    )
    .unwrap();
    // Templates without `level`: one placing the text, one leaving it out.
    std::fs::write(p.join("t/plain.md.j2"), "### {{ title }}\n\n{{ text }}\n").unwrap();
    std::fs::write(p.join("t/fixed.md.j2"), "### {{ title }}\n\nShall ...\n").unwrap();
    std::fs::write(
        p.join("t/deep.md.j2"),
        "{{ \"#\" * (level or 2) }} {{ title }}\n\n{{ text }}\n",
    )
    .unwrap();
    for (ty, args) in [
        ("req", &["--text", "#### Deep\n\nBody one."][..]),
        ("req", &["--title", "Flat", "--text", "Body two."]),
        ("deep", &["--text", "##### Five\n\nBody three."]),
        ("deep", &["--title", "Two", "--text", "Body four."]),
        ("plain", &["--text", "#### Plain\n\nBody five."]),
        ("fixed", &["--text", "# Fixed\n\nBody six."]),
        ("req", &["--text", "####### Seven"]),
        ("req", &["--text", "#hashtag"]),
    ] {
        let mut all = vec!["create", ty, "a.md"];
        all.extend(args);
        let r = tyr(p, &all);
        assert_eq!(r.code, 0, "{all:?}: {}", r.stderr);
    }
    let text = read(p, "a.md");
    for want in [
        "#### Deep\n\nBody one.\n",
        "### Flat\n\nBody two.\n",
        "##### Five\n\nBody three.\n",
        "## Two\n\nBody four.\n",
        "#### Plain\n\nBody five.\n",
        "# Fixed\n\nBody six.\n",
        "### TODO: title\n\n####### Seven\n",
        "### TODO: title\n\n#hashtag\n",
    ] {
        assert!(text.contains(want), "{want:?}: {text}");
    }
}

/// <tyr-item id="c9f1daf4-8421-469a-822c-43e3deab1333" type="integrationtest">
/// A type's own template left as it wrote it, without text given, is a `placeholder`
/// warning naming the template, also when the template writes a field's value; a text
/// written over it, or one that only starts like it, is not.
/// <tyr-link type="verifies" target="76ab6d7b-da3e-4fbc-8ea0-2ca070d519f5"></tyr-link>
/// </tyr-item>
#[test]
fn own_template_left_is_a_placeholder() {
    let d = market_project();
    let p = d.path();
    std::fs::write(
        p.join("req.md.j2"),
        concat!(
            "### {{ title }}\n\n",
            "{% if text %}{{ text }}{% else %}The cab shall ...",
            "{% if fields.asil %} (ASIL {{ fields.asil }}){% endif %}{% endif %}\n"
        ),
    )
    .unwrap();
    let model = p.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let text = text.replacen(
        "    files: [markdown]\n",
        "    files: [markdown]\n    template: req.md.j2\n",
        1,
    );
    std::fs::write(&model, text).unwrap();
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);
    for args in [
        vec!["--title", "Quiet", "-f", "key=R-3"],
        vec!["--title", "Safe", "-f", "key=R-4", "-f", "asil=D"],
        vec![
            "--title",
            "Calm",
            "-f",
            "key=R-5",
            "--text",
            "The cab shall ... (ASIL D) and more.",
        ],
    ] {
        let mut all = vec!["create", "req", "reqs.md"];
        all.extend(args);
        let r = tyr(p, &all);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "warning[placeholder]: R-3: the text is still the placeholder of the template ",
            "req.md.j2 (`The cab shall ...`): write the real one (`tyr set R-3 --text TEXT`)"
        )),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("warning[placeholder]: R-4:"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("R-5"), "{}", r.stdout);
    assert_eq!(
        tyr(p, &["set", "R-3", "--text", "The cab shall be quiet."]).code,
        0
    );
    assert_eq!(
        tyr(p, &["set", "R-4", "--text", "The cab shall be safe."]).code,
        0
    );
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);
}

/// <tyr-item id="4729abb0-f61e-4647-b44a-e3d7a6fb1042" type="integrationtest">
/// `create` takes a heading that starts `--text` as the title and refuses it with
/// `--title` too; the template's placeholders left in an item are a `placeholder` warning
/// naming the `tyr set` to run, an error with `--strict`. A tag in the text is written when
/// shown as code and refused otherwise.
/// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
/// <tyr-link type="verifies" target="76ab6d7b-da3e-4fbc-8ea0-2ca070d519f5"></tyr-link>
/// </tyr-item>
#[test]
fn create_title_from_heading_and_placeholders() {
    let d = market_project();
    let p = d.path();
    let r = tyr(
        p,
        &[
            "create",
            "req",
            "reqs.md",
            "--text",
            "### Quiet cab\n\nThe cab is quiet.",
            "-f",
            "key=R-3",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(p, &["show", "R-3", "--format", "json"]).json();
    assert_eq!(j["title"], "Quiet cab", "{j}");
    let text = std::fs::read_to_string(p.join("reqs.md")).unwrap();
    assert!(
        text.contains("### Quiet cab\n\nThe cab is quiet.\n"),
        "{text}"
    );
    assert!(!text.contains("TODO"), "{text}");
    let r = tyr(
        p,
        &[
            "create",
            "req",
            "reqs.md",
            "--title",
            "X",
            "--text",
            "## Y\n\nZ.",
            "-f",
            "key=R-4",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("the title is given twice"),
        "{}",
        r.stderr
    );
    assert_eq!(tyr(p, &["check", "--strict"]).code, 0);

    // No title and no text: the template's placeholders.
    assert_eq!(
        tyr(p, &["create", "req", "reqs.md", "-f", "key=R-5"]).code,
        0
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains(concat!(
            "warning[placeholder]: R-5: the title is still the template's placeholder ",
            "(`TODO: …`): write the real one (`tyr set R-5 --title TITLE`)"
        )),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    assert!(r.stdout.contains("error[placeholder]: R-5"), "{}", r.stdout);
    assert_eq!(tyr(p, &["set", "R-5", "--title", "Real"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("R-5: the text is still")
            && r.stdout.contains("(`tyr set R-5 --text TEXT`)"),
        "{}",
        r.stdout
    );

    // A tag in the text: as code it is text, written as such; outside code it is refused.
    let new = |text: &str| {
        tyr(
            p,
            &[
                "create", "req", "reqs.md", "--title", "Tags", "--text", text,
            ],
        )
    };
    let r = new("Close it with </tyr-item> here.");
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("the item's text holds a tyr tag"),
        "{}",
        r.stderr
    );
    let r = new("See <tyr-link type=\"x\" target=\"R-1\"/> here.");
    assert!(
        r.stderr.contains("give links with `--link`"),
        "{}",
        r.stderr
    );
    assert_eq!(new("Close it with `</tyr-item>` here.").code, 0);
    assert!(read(p, "reqs.md").contains("Close it with `</tyr-item>` here."));
}

/// <tyr-item id="55e4084a-194b-4ae3-b6b2-a051beca96a5" type="integrationtest">
/// `create --prose` makes an item of a document's text in its place, the text given or
/// read from standard input, its place chosen by `--line` when it stands twice; a stale
/// `--expected` is refused; `--from` makes several in one write; a text that starts inside
/// a paragraph is refused, saying to give whole paragraphs, and a heading alone, saying to
/// give the text under it.
/// <tyr-link type="verifies" target="20c9ed42-c82a-457d-b345-d3a8c8bf99b3"></tyr-link>
/// <tyr-link type="verifies" target="f7e0d976-16ef-4dda-9327-eac251e976d3"></tyr-link>
/// </tyr-item>
#[test]
fn create_items_of_a_documents_text() {
    let d = example();
    let p = d.path();
    let legacy = concat!(
        "# Legacy\n",
        "\n",
        "The brake shall engage within 100 ms.\n",
        "\n",
        "Rationale: as fast as the driver.\n",
        "\n",
        "The brake shall release.\n",
        "\n",
        "Again.\n",
        "\n",
        "Again.\n",
    );
    write_file(p, "requirements/system/legacy.md", legacy);
    let file = "requirements/system/legacy.md";
    let fields = ["-f", "key=SYS-BRK-#", "-f", "asil=QM"];
    let mut args = vec![
        "create",
        "sys_req",
        file,
        "--prose",
        "The brake shall engage within 100 ms.",
    ];
    args.extend(fields);
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, file);
    assert!(
        text.contains("```\n\nThe brake shall engage within 100 ms.\n\n```xml tyr\n"),
        "{text}"
    );
    // From standard input; a text standing twice needs --line.
    let mut args = vec!["create", "sys_req", file, "--prose", "-"];
    args.extend(fields);
    let r = tyr_stdin(p, &args, "The brake shall release.\n");
    assert_eq!(r.code, 0, "{}", r.stderr);
    let mut args = vec!["create", "sys_req", file, "--prose", "Again."];
    args.extend(fields);
    let r = tyr(p, &args);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("(`--line`)") || r.stderr.contains("(`line`)"),
        "{}",
        r.stderr
    );
    let last = read(p, file).lines().count();
    let l = last.to_string();
    args.extend(["--line", &l]);
    let r = tyr(p, &args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, file).trim_end().ends_with("```"),
        "{}",
        read(p, file)
    );
    // A stale hash, a text inside a paragraph: refused, the file unchanged.
    let before = read(p, file);
    let mut args = vec![
        "create",
        "sys_req",
        file,
        "--prose",
        "Again.",
        "--expected",
        "0000",
    ];
    args.extend(fields);
    let r = tyr(p, &args);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("changed since it was read"),
        "{}",
        r.stderr
    );
    let mut args = vec![
        "create",
        "sys_req",
        file,
        "--prose",
        "as fast as the driver.",
    ];
    args.extend(fields);
    let r = tyr(p, &args);
    assert!(
        r.stderr.contains("starts inside a paragraph (line"),
        "{}",
        r.stderr
    );
    assert!(r.stderr.contains("give whole paragraphs"), "{}", r.stderr);
    let mut args = vec!["create", "sys_req", file, "--prose", "# Legacy"];
    args.extend(fields);
    let r = tyr(p, &args);
    assert!(
        r.stderr.contains("the text is a heading alone (line 1)")
            && r.stderr.contains("give the heading with the text under it"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, file), before);
    // Several from a JSON list, in one write, keys down the document.
    write_file(
        p,
        "requirements/system/more.md",
        "First shall.\n\nSecond shall.\n",
    );
    let items = r#"[{"prose": "Second shall.", "fields": {"key": "SYS-BRK-#", "asil": "QM"}},
                    {"prose": "First shall.", "fields": {"key": "SYS-BRK-#", "asil": "QM"}}]"#;
    let r = tyr_stdin(
        p,
        &[
            "create",
            "sys_req",
            "requirements/system/more.md",
            "--from",
            "-",
            "--format",
            "json",
        ],
        items,
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
    let keys: Vec<&str> = (v["created"].as_array().unwrap().iter())
        .map(|c| c["key"].as_str().unwrap())
        .collect();
    let n = |k: &str| k.rsplit('-').next().unwrap().parse::<u32>().unwrap();
    assert_eq!(n(keys[0]), n(keys[1]) + 1, "{keys:?}");
    let more = read(p, "requirements/system/more.md");
    assert!(
        more.find("First shall.") < more.find("Second shall."),
        "{more}"
    );
    assert_eq!(more.matches("<tyr-item").count(), 2, "{more}");
}

/// <tyr-item id="5b94db32-8144-4997-8805-b706a444821f" type="integrationtest">
/// `delete --keep-text` turns an item made with `--prose` back into text: the file is as
/// it was; with `--title` the heading stays and the answer names it; a linked item is
/// refused as `delete` refuses it.
/// <tyr-link type="verifies" target="73a18650-9ee5-48ca-b049-c1dbdf2340ab"></tyr-link>
/// </tyr-item>
#[test]
fn turn_an_item_back_into_text() {
    let d = example();
    let p = d.path();
    let file = "requirements/system/legacy.md";
    let legacy = "# Legacy\n\n## Brakes\n\nThe brake shall engage.\n\nThe brake shall release.\n";
    write_file(p, file, legacy);
    let make = |prose: &str, more: &[&str]| {
        let mut args = vec![
            "create",
            "sys_req",
            file,
            "--prose",
            prose,
            "-f",
            "key=SYS-BRK-#",
            "-f",
            "asil=QM",
            "--format",
            "json",
        ];
        args.extend(more);
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
        v["key"].as_str().unwrap().to_string()
    };
    let one = make("The brake shall engage.", &[]);
    let two = make("The brake shall release.", &["--title", "Release"]);
    assert_ne!(read(p, file), legacy);
    let r = tyr(p, &["delete", &one, "--keep-text"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains(&format!("turned {one} back into text: {file}:5\n")),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["delete", &two, "--keep-text"]);
    assert!(
        r.stdout.contains("its heading stays: ### Release"),
        "{}",
        r.stdout
    );
    assert_eq!(
        read(p, file),
        legacy.replace(
            "The brake shall release.",
            "### Release\n\nThe brake shall release."
        )
    );
    let r = tyr(p, &["delete", "SYS-BRK-1", "--keep-text"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("is linked from"), "{}", r.stderr);
}

/// A document of the cases a heading can be: with text, with two of one text, with
/// nothing under it, and a title far above its items.
const CHAPTERS: &str = concat!(
    "# Pedal\n\n## Limits\n\nWhat the limits are for.\n\n### Tests\n\n",
    "## Empty chapter\n## Diagnostics\n\n### Tests\n"
);

/// <tyr-item id="6072332c-14bc-482c-a992-cd2e32c5d7fc" type="integrationtest">
/// `tyr create --under HEADING` puts items last in a heading's own text, with `--first` right
/// below it, several of a list in order, also in an empty chapter and one of two equal
/// headings by `--line`; the answer says where in words and as data. Refused, writing
/// nothing: two equal headings, one not there, an item's name, a source file, a missing one,
/// and flags that do not go together; `--after` a heading names `--under`.
/// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
/// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
/// </tyr-item>
#[test]
fn create_under_a_heading() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/pedal.md";
    write_file(p, f, CHAPTERS);
    let new = |at: &[&str], title: &str| {
        let mut args = vec!["create", "sw_req", f, "--title", title];
        args.extend(["-f", "key=SW-PED-#", "-f", "asil=B"]);
        args.extend(at);
        tyr(p, &args)
    };
    let first_line = |r: &Run| {
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout.lines().next().unwrap().to_string()
    };
    for (at, says) in [
        (
            &["--under", "Limits"][..],
            "SW-PED-1 under Limits, after its text",
        ),
        (
            &["--under", "## Limits"],
            "SW-PED-2 under Limits, after SW-PED-1",
        ),
        (
            &["--under", "Limits", "--first"],
            "SW-PED-3 first under Limits, above its text",
        ),
        (
            &["--under", "Empty chapter", "--first"],
            "SW-PED-4 under Empty chapter",
        ),
        (
            &["--under", "Tests", "--line", "60"],
            "SW-PED-5 under Tests (in Diagnostics)",
        ),
        (
            &[],
            "SW-PED-6 at the end of pedal.md, under Tests (in Diagnostics)",
        ),
    ] {
        let line = first_line(&new(at, "Travel"));
        let start = format!("created {says}, {f}:");
        assert!(line.starts_with(&start), "{line}");
    }
    let t = read(p, f);
    let at = |s: &str| t.find(s).unwrap_or_else(|| panic!("{s}: {t}"));
    let order = [
        "## Limits",
        "SW-PED-3",
        "What the limits",
        "SW-PED-1",
        "SW-PED-2",
        "### Tests",
        "## Empty",
        "SW-PED-4",
        "## Diagnostics",
        "SW-PED-5",
        "SW-PED-6",
    ];
    for w in order.windows(2) {
        assert!(at(w[0]) < at(w[1]), "{w:?}: {t}");
    }

    // Several, each after the one before it, and the place as data.
    let fields = json!({"key": "SW-PED-#", "asil": "B"});
    let list = json!([
        {"fields": fields, "text": "#### One\n\nIt shall."},
        {"fields": fields, "title": "Two"},
    ]);
    let args = [
        "create", "sw_req", f, "--under", "Pedal", "--from", "-", "--format", "json",
    ];
    let r = tyr_stdin(p, &args, &list.to_string());
    assert_eq!(r.code, 0, "{}", r.stderr);
    let made = &r.json()["created"];
    assert_eq!(made[0]["place"]["text"], "under Pedal");
    assert_eq!(
        made[1]["place"],
        json!({"text": "under Pedal, after SW-PED-7", "under": "Pedal", "line": 1,
            "after": "SW-PED-7", "note": "its title is level 2; SW-PED-7 beside it is level 4"})
    );

    let before = read(p, f);
    for (at, says) in [
        (
            &["--under", "Tests"][..],
            "2 headings read 'Tests' in requirements/software/pedal.md: line ",
        ),
        (&["--under", "Limit"], "close to it: 'Limits' (line "),
        (
            &["--under", "SW-PED-1"],
            "SW-PED-1 is an item, not a heading",
        ),
        (
            &["--after", "Limits"],
            "it is a heading of requirements/software/pedal.md: `--under` puts an item there",
        ),
        (&["--first"], "--under"),
        (
            &["--under", "Limits", "--after", "SW-PED-1"],
            "cannot be used with",
        ),
        (
            &["--under", "Limits", "--heading", "New"],
            "cannot be used with",
        ),
    ] {
        let r = new(at, "Travel");
        assert_eq!(r.code, 2, "{at:?}: {}", r.stdout);
        assert!(r.stderr.contains(says), "{at:?}: {}", r.stderr);
    }
    assert_eq!(read(p, f), before);
    for (ty, file, says) in [
        ("test", "src/lib.rs", "src/lib.rs is not one"),
        ("sw_req", "requirements/software/none.md", "does not exist"),
    ] {
        let r = tyr(p, &["create", ty, file, "--under", "X", "-f", "asil=B"]);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains(says), "{}", r.stderr);
    }
}

/// <tyr-item id="db37eecd-fcad-4a0f-81f0-27ecd303ff32" type="integrationtest">
/// In a document of a `#` title with `###` items, a new item under the title gets `##`,
/// and the answer says the item beside it is level 3; one after or before an item gets that
/// item's level; a text's own heading keeps its level; at the end of the file it is the
/// template's.
/// <tyr-link type="verifies" target="334e16fa-cb8e-4d2e-8739-e1c620ed7c99"></tyr-link>
/// <tyr-link type="verifies" target="2559a5cc-ff90-4a22-9409-3c2ce1280b14"></tyr-link>
/// </tyr-item>
#[test]
fn a_new_title_at_the_level_of_its_place() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let new = |at: &[&str], title: &str| {
        let mut args = vec!["create", "sw_req", "-f", "key=SW-NEW-#", "-f", "asil=B"];
        if !at.contains(&"--after") && !at.contains(&"--before") {
            args.push(f);
        }
        args.extend(at);
        args.extend(["--title", title]);
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    let out = new(&["--under", "Software requirements: braking"], "Under");
    let note = "its title is level 2; 224333b9 beside it is level 3";
    assert_eq!(out.lines().nth(1).unwrap().trim(), note, "{out}");
    for (at, title) in [
        (&["--after", "SW-NEW-1"][..], "After"),
        (&["--before", "SW-NEW-1"], "Before"),
        (&["--after", "SW-BRK-1"], "Beside"),
        (&[], "End"),
    ] {
        let out = new(at, title);
        let differs = title == "End";
        assert_eq!(
            out.contains("its title is level"),
            differs,
            "{title}: {out}"
        );
    }
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "--after",
            "SW-NEW-1",
            "-f",
            "key=SW-NEW-#",
            "-f",
            "asil=B",
            "--text",
            "##### Own\n\nIt shall.",
        ],
    );
    assert!(
        r.stdout
            .contains("its title is level 5; SW-NEW-1 beside it is level 2"),
        "{}",
        r.stdout
    );
    let t = read(p, f);
    for h in [
        "\n## Under\n",
        "\n## After\n",
        "\n## Before\n",
        "\n### Beside\n",
        "\n### End\n",
        "\n##### Own\n",
    ] {
        assert!(t.contains(h), "{h}: {t}");
    }
}

/// <tyr-item id="2c9a9c1d-e571-4569-85bb-dcfa2c0ceda4" type="integrationtest">
/// A list under a heading with `first`: its first item right below the heading, the next
/// after it, all one level below the heading, at most 6; a `heading` or a `first` of an
/// item's own there is refused before any is made. An item put next to another with a new
/// heading before it is one level below that.
/// <tyr-link type="verifies" target="8a170d38-5061-48db-a3b5-792349804fc3"></tyr-link>
/// <tyr-link type="verifies" target="334e16fa-cb8e-4d2e-8739-e1c620ed7c99"></tyr-link>
/// </tyr-item>
#[test]
fn a_list_under_a_heading() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/deep.md";
    write_file(p, f, "# Deep\n\n###### Six\n\nText.\n");
    let fields = json!({"key": "SW-DP-#", "asil": "B"});
    let run = |at: &[&str], list: Value| {
        let mut args = vec!["create", "sw_req", f, "--from", "-", "--format", "json"];
        args.extend(at);
        tyr_stdin(p, &args, &list.to_string())
    };
    let two = json!([{"title": "One", "fields": fields}, {"title": "Two", "fields": fields}]);
    let r = run(&["--under", "Six", "--first"], two);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let made = &r.json()["created"];
    assert_eq!(made[0]["place"]["text"], "first under Six, above its text");
    assert_eq!(made[1]["place"]["text"], "after SW-DP-1");
    let t = read(p, f);
    assert!(
        t.contains("\n###### One\n") && t.contains("\n###### Two\n"),
        "{t}"
    );
    assert!(
        t.find("###### Two").unwrap() < t.find("Text.").unwrap(),
        "{t}"
    );

    for (extra, says) in [
        (json!({"heading": "### S"}), "leave out its `heading`"),
        (json!({"first": true}), "`first` goes with `under`"),
    ] {
        let mut bad = json!({"title": "Bad", "fields": fields});
        for (k, v) in extra.as_object().unwrap() {
            bad[k] = v.clone();
        }
        let ok = json!({"title": "Ok", "fields": fields});
        let r = run(&["--under", "Six"], json!([ok, bad]));
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(
            r.stderr.contains("item 2 of 2") && r.stderr.contains(says),
            "{}",
            r.stderr
        );
    }
    assert_eq!(read(p, f), t);

    let new = [
        "create",
        "sw_req",
        "--after",
        "SW-DP-2",
        "--heading",
        "#### Sub",
    ];
    let mut args = new.to_vec();
    args.extend(["--title", "Three", "-f", "key=SW-DP-#", "-f", "asil=B"]);
    let r = tyr(p, &args);
    assert!(
        r.stdout.starts_with("created SW-DP-3 under Sub"),
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert!(read(p, f).contains("\n#### Sub\n"));
    assert!(read(p, f).contains("\n##### Three\n"));
}

/// <tyr-item id="72cd2ced-251e-4b1a-8459-b446b4e9201a" type="integrationtest">
/// When the heading that goes before a new item cannot be written, the item is not either: the
/// document stays as it was, byte for byte, and a new one and the folder made for it are not
/// there.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_whose_heading_fails_is_not_written() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = "items:\n  - {name: note, files: [markdown]}\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let text = "# D\r\n\r\nText.\r\n";
    std::fs::write(p.join("d.md"), text).unwrap();
    let bad = "Of a <tyr-item id=\"x\">";
    for file in ["d.md", "new/n.md"] {
        let r = tyr(
            p,
            &["create", "note", file, "--title", "N", "--heading", bad],
        );
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(
            r.stderr.contains("prose may not contain tyr tags"),
            "{}",
            r.stderr
        );
        assert_eq!(read(p, "d.md"), text);
        assert!(!p.join("new").exists());
    }
}

/// <tyr-item id="59990a3b-e84d-4051-bc7f-8eaab24431d9" type="integrationtest">
/// When an item of a list cannot be written (its heading, a field's value), none of the list is:
/// the file that was there is as it was, one made for an item before it is gone with its folder,
/// and the error names the item and says that nothing was changed. The list repaired, all are
/// created with the keys the first try gave.
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// </tyr-item>
#[test]
fn create_from_a_list_is_all_or_none() {
    let d = example();
    let p = d.path();
    let there = "requirements/software/brake-sw.md";
    let was = read(p, there);
    let item = |title: &str| json!({"title": title, "file": there, "fields": {"key": "SW-BRK-#", "asil": "B"}});
    let new = json!({"title": "Two", "file": "requirements/software/new/two.md",
                     "fields": {"key": "SW-BRK-#", "asil": "B"}});
    let create = |last: serde_json::Value| {
        let list = json!([item("One"), new, last]).to_string();
        tyr_stdin(p, &["create", "sw_req", "--from", "-"], &list)
    };
    let mut heading = item("Three");
    heading["heading"] = json!("Of a <tyr-item id=\"x\">");
    let mut value = item("Three");
    value["fields"]["asil"] = json!("Z");
    for last in [heading, value] {
        let r = create(last);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains("item 3 of 3: "), "{}", r.stderr);
        assert_eq!(
            r.stderr.matches("; nothing was changed").count(),
            1,
            "{}",
            r.stderr
        );
        assert_eq!(read(p, there), was);
        assert!(!p.join("requirements/software/new").exists());
    }
    let r = create(item("Three"));
    assert_eq!(r.code, 0, "{}", r.stderr);
    let now = read(p, there);
    assert!(
        now.contains("SW-BRK-3") && now.contains("SW-BRK-5"),
        "{now}"
    );
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d31" type="integrationtest">
/// Items of a list whose own entries name the same item, by `after`, `before` or `like`, stand
/// there in the order of the list, and each answer names the one it stands after. Another
/// entry between them keeps its own place.
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// </tyr-item>
#[test]
fn a_list_beside_one_item_keeps_its_order() {
    let d = example();
    let p = d.path();
    let list = r#"[
        {"type": "sw_req", "title": "A", "after": "SW-BRK-1", "fields": {"key": "SW-BRK-#", "asil": "B"}},
        {"type": "sw_req", "title": "X", "before": "SW-BRK-2", "fields": {"key": "SW-BRK-#", "asil": "B"}},
        {"title": "B", "like": "SW-BRK-1"},
        {"type": "sw_req", "title": "C", "after": "8b8e724f", "fields": {"key": "SW-BRK-#", "asil": "B"}},
        {"type": "sw_req", "title": "Y", "before": "SW-BRK-2", "fields": {"key": "SW-BRK-#", "asil": "B"}}
    ]"#;
    let r = tyr_stdin(p, &["create", "--from", "-", "--format", "json"], list);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let made = r.json()["created"].clone();
    let keys: Vec<&str> = (0..5).map(|n| made[n]["key"].as_str().unwrap()).collect();
    let after: Vec<&str> = (0..5)
        .map(|n| made[n]["place"]["after"].as_str().unwrap())
        .collect();
    assert_eq!(after, ["SW-BRK-1", keys[0], keys[0], keys[2], keys[1]]);
    let doc = read(p, "requirements/software/brake-sw.md");
    let titles: Vec<&str> = (doc.lines())
        .filter_map(|l| l.strip_prefix("### "))
        .filter(|t| t.len() == 1)
        .collect();
    assert_eq!(titles, ["A", "B", "C", "X", "Y"]);
}

/// <tyr-item id="d1c0f6a2-3b84-4e57-9a61-0f5e7c2b8d32" type="integrationtest">
/// With `--from` the type may be left out where each item names its own, and is asked for with
/// the number of the item that names none; a first word that is a file and no type is the
/// file, also with `--like`. Without a type and with none to take, nothing is written.
/// <tyr-link type="verifies" target="b16adbd2-9f9c-4ee7-b4e2-8da449d38fd1"></tyr-link>
/// </tyr-item>
#[test]
fn the_type_of_a_list_may_be_left_out() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let was = read(p, f);
    let two = |second: &str| {
        let first = r#"{"type": "note", "title": "One"}"#;
        format!("[{first}, {{{second}\"title\": \"Two\"}}]")
    };
    let r = tyr_stdin(p, &["create", f, "--from", "-"], &two(""));
    assert_eq!(r.code, 2, "{}", r.stdout);
    let says = "item 2 of 2: give the item type (the model defines: sys_req, sw_req, test, note)";
    assert!(r.stderr.contains(says), "{}", r.stderr);
    let r = tyr(p, &["create", f, "--title", "X"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("give the item type"), "{}", r.stderr);
    assert_eq!(read(p, f), was);

    let r = tyr_stdin(
        p,
        &["create", f, "--from", "-"],
        &two(r#""type": "note", "#),
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, f).contains("### Two"));
    let new = "requirements/software/new.md";
    let r = tyr(
        p,
        &["create", new, "--like", "SW-BRK-1", "--title", "Three"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, new).contains("Three"));
}

/// <tyr-item id="c58843b9-81f2-4899-a1b6-2aa058b0b4f3" type="integrationtest">
/// `create --prose --check` and `--from FILE --check` write no byte and make no file, in the
/// project or in its runtime folder: they answer with the keys, what `check` would say, the
/// number a text starts with where the key is another, and what stands between the items and
/// is in none, by line, as the write itself then does; `--check` without `--prose` is refused.
/// <tyr-link type="verifies" target="a690e053-74bf-4709-b994-1f1336eeb492"></tyr-link>
/// <tyr-link type="verifies" target="85129867-158a-4aea-bc1b-c33b0e23f19a"></tyr-link>
/// </tyr-item>
#[test]
fn items_of_a_text_are_looked_at_before_writing() {
    let d = tempfile::tempdir().unwrap();
    let p = &real_path(d.path());
    write_file(
        p,
        "tyr-model.yaml",
        concat!(
            "items:\n  - name: req\n    required_words: [shall]\n    fields:\n",
            "      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true}\n",
        ),
    );
    let old = "# Lamp\n\nR-5 It can.\n\nR-6 It shall.\n\nR-7 It must.\n\nThe end.\n";
    write_file(p, "old.md", old);
    let items = r##"[{"prose": "R-5 It can.", "fields": {"key": "R-#"}},
                     {"prose": "R-7 It must.", "fields": {"key": "R-7"}}]"##;
    write_file(p, "items.json", items);
    let files = || {
        let mut all: Vec<String> = (std::fs::read_dir(p).unwrap())
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        all.sort();
        all
    };
    let before = files();
    let from = ["create", "req", "old.md", "--from", "items.json"];
    let mut look = from.to_vec();
    look.push("--check");
    let r = tyr(p, &look);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for said in [
        "would make R-1 of the text at old.md:3\n  its text begins with R-5, but its key is R-1\n",
        "would make R-7 of the text at old.md:7\n",
        "missing-required-word",
        "left out, between these items and in none:\n  line 5  R-6 It shall.\n",
        "above the first and below the last: 1 text in no item\n",
    ] {
        assert!(r.stdout.contains(said), "{said}: {}", r.stdout);
    }
    assert!(r.stdout.ends_with("nothing written\n"), "{}", r.stdout);
    assert_eq!((read(p, "old.md").as_str(), files()), (old, before));
    // The same as JSON: what is left out by line and words, no id.
    look.extend(["--format", "json"]);
    let v: serde_json::Value = serde_json::from_str(&tyr(p, &look).stdout).unwrap();
    assert_eq!(v["checked"], true);
    assert_eq!(
        v["left_out"],
        serde_json::json!([{"line": 5, "text": "R-6 It shall."}])
    );
    assert_eq!(v["created"][0]["number"], "R-5");
    assert!(v["created"][0].get("id").is_none(), "{v}");

    let one = tyr(
        p,
        &["create", "req", "old.md", "--prose", "The end.", "--check"],
    );
    assert!(one.stdout.starts_with("would make "), "{}", one.stdout);
    assert_eq!(read(p, "old.md"), old);
    let r = tyr(p, &["create", "req", "old.md", "--title", "T", "--check"]);
    assert!(
        r.code != 0 && r.stderr.contains("goes with `--prose`"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, "old.md"), old);

    // Written, the answer names it too, on the line it has now.
    let r = tyr(p, &from);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let now = read(p, "old.md");
    let at = 1 + now.lines().position(|l| l == "R-6 It shall.").unwrap();
    let said = format!("left out, between these items and in none:\n  line {at}  R-6 It shall.\n");
    assert!(r.stdout.contains(&said), "{}", r.stdout);
    assert!(!r.stdout.contains("nothing written"), "{}", r.stdout);
}
