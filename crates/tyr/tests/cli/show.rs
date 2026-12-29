//! `tyr show` and `tyr trace`, plain and rendered.

use super::*;

/// <tyr-item id="84981147-e30c-416e-bb24-3432b5549658" type="integrationtest">
/// `show` and `trace` by key and id prefix, as text and JSON.
/// <tyr-link type="verifies" target="1735adaf-4ec9-412d-ae62-b6be824ac8f3"></tyr-link>
/// <tyr-link type="verifies" target="5efaac47-d7c4-4e65-9468-01988658cfac"></tyr-link>
/// <tyr-link type="verifies" target="63192457-75ca-4ffd-9ff7-91138bca2a03"></tyr-link>
/// </tyr-item>
#[test]
fn show_and_trace() {
    let d = example();
    let s = tyr(d.path(), &["show", "SW-BRK-1"]).stdout;
    assert!(s.contains("latency_ms: 10.0"));
    assert!(s.contains("refines → SYS-BRK-1"));
    assert!(s.contains("verifies ←"));
    let j = tyr(d.path(), &["show", "SW-BRK-1", "--format", "json"]).json();
    assert_eq!(j["links_out"][0]["item"]["key"], "SYS-BRK-1");

    let t = tyr(d.path(), &["trace", "SYS-BRK-1", "--down"]).stdout;
    assert!(t.contains("refines ← SW-BRK-1"), "{t}");
    assert!(t.contains("│  └─ verifies ←"), "{t}");
    let j = tyr(d.path(), &["trace", "SW-BRK-1", "--format", "json"]).json();
    let up = j["upstream"].as_array().unwrap();
    assert!(
        up.iter()
            .any(|n| n["link"] == "refines" && n["item"]["key"] == "SYS-BRK-1"),
        "{up:?}"
    );
    // `relates` is declared direction: down, so the note that relates to SW-BRK-1 is upstream.
    assert!(
        j["upstream"]
            .as_array()
            .unwrap()
            .iter()
            .any(|n| n["link"] == "relates")
    );

    let r = tyr(d.path(), &["show", "zzz"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no item matches 'zzz'"));
}

/// <tyr-item id="4fc598f0-fdaa-483a-911f-868faa04ae82" type="integrationtest">
/// `show` and `trace` present links alike: grouped upstream and downstream, in the same
/// order and with the same arrows, an empty side says `(none)`, and a broken link is shown
/// by both. `show` adds each linked item's location.
/// <tyr-link type="verifies" target="1735adaf-4ec9-412d-ae62-b6be824ac8f3"></tyr-link>
/// </tyr-item>
#[test]
fn show_and_trace_present_links_alike() {
    let d = example();
    let p = d.path();
    // The note's `relates` is written in the note but points down to it, so it is
    // upstream of SW-BRK-1 in both, before the system requirement (file order).
    let s = tyr(p, &["show", "SW-BRK-1"]).stdout;
    let up = s.find("Upstream (2)\n").expect(&s);
    let down = s.find("Downstream (1)\n").expect(&s);
    let note = s.find("relates ← ").expect(&s);
    let sys = s.find("refines → SYS-BRK-1").expect(&s);
    let test = s.find("verifies ← ").expect(&s);
    assert!(up < note && note < sys && sys < down && down < test, "{s}");
    assert!(
        s.contains("Brake on pedal press  requirements/system/brake.md:"),
        "{s}"
    );
    assert!(!s.contains("Links out") && !s.contains("Links in"), "{s}");
    let t = tyr(p, &["trace", "SW-BRK-1"]).stdout;
    let (tup, tdown) = (
        t.find("Upstream\n").expect(&t),
        t.find("Downstream\n").expect(&t),
    );
    let (tnote, tsys) = (
        t.find("relates ← ").expect(&t),
        t.find("refines → SYS-BRK-1").expect(&t),
    );
    assert!(tup < tnote && tnote < tsys && tsys < tdown, "{t}");
    assert!(!t.contains("brake.md:"), "{t}");

    // JSON: each link once, with its direction.
    let j = tyr(p, &["show", "SW-BRK-1", "--format", "json"]).json();
    assert!(
        j.get("upstream").is_none() && j.get("downstream").is_none(),
        "{j}"
    );
    assert_eq!(j["links_out"][0]["item"]["key"], "SYS-BRK-1");
    assert_eq!(j["links_out"][0]["direction"], "up");
    let ins = j["links_in"].as_array().unwrap();
    assert_eq!(ins.len(), 2);
    let dir = |t: &str| {
        ins.iter()
            .find(|l| l["type"] == t)
            .map(|l| l["direction"].clone())
            .unwrap()
    };
    assert_eq!(
        (dir("relates"), dir("verifies")),
        (json!("up"), json!("down"))
    );

    // Nothing upstream is said, not left out.
    let s = tyr(p, &["show", "CUS-BRK-1"]).stdout;
    assert!(s.contains("Upstream (0)\n  (none)"), "{s}");
    let t = tyr(p, &["trace", "CUS-BRK-1"]).stdout;
    assert!(t.contains("Upstream\n  (none)"), "{t}");

    // A broken link: on its link type's side, in both.
    let file = "requirements/software/brake-sw.md";
    let text = read(p, file).replace(
        "target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"",
        "target=\"7712bd70-0000-4000-8000-000000000000\"",
    );
    std::fs::write(path(p, file), text).unwrap();
    let s = tyr(p, &["show", "SW-BRK-1"]).stdout;
    let up = s.find("Upstream (2)\n").expect(&s);
    let broken = s
        .find("refines → 7712bd70-0000-4000-8000-000000000000 (missing)")
        .expect(&s);
    assert!(up < broken && broken < s.find("Downstream").unwrap(), "{s}");
    let t = tyr(p, &["trace", "SW-BRK-1"]).stdout;
    let broken = t
        .find("└─ refines → 7712bd70-0000-4000-8000-000000000000 (missing)")
        .expect(&t);
    assert!(broken < t.find("Downstream").unwrap(), "{t}");
    let j = tyr(p, &["trace", "SW-BRK-1", "--up", "--format", "json"]).json();
    let n = j["upstream"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["missing"] == true)
        .expect("broken link in the trace");
    assert!(n["item"].is_null());
    assert_eq!(n["target"], "7712bd70-0000-4000-8000-000000000000");
    // A link-type filter applies to broken links too.
    let t = tyr(p, &["trace", "SW-BRK-1", "--link", "relates"]).stdout;
    assert!(!t.contains("(missing)"), "{t}");
}

/// <tyr-item id="e6e1ab1e-94fb-45a2-9c3e-3dce418b8edb" type="integrationtest">
/// `tyr show` shows the text as written when piped (as before) and with --plain, rendered
/// with --rendered: an aligned table without its Markdown, emphasis without stars, a link
/// field by its title, clickable links with colour on; --plain with --rendered is refused,
/// and a build without the TUI refuses --rendered.
/// <tyr-link type="verifies" target="851253dd-d6a6-413a-9a1a-32f72f81719b"></tyr-link>
/// </tyr-item>
#[test]
fn show_rendered_or_plain() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let md = root.join("markdown");
    let piped = tyr(&md, &["show", "MD-7"]);
    assert_eq!(piped.code, 0);
    assert!(
        piped
            .stdout
            .contains("    | Signal | Source | Budget (ms) |"),
        "{}",
        piped.stdout
    );
    assert!(!piped.stdout.contains("rendered markdown"));
    assert_eq!(tyr(&md, &["show", "MD-7", "--plain"]).stdout, piped.stdout);
    if cfg!(not(feature = "tui")) {
        let r = tyr(&md, &["show", "MD-7", "--rendered"]);
        assert_eq!(r.code, 2);
        assert!(r.stderr.contains("without the terminal UI"), "{}", r.stderr);
        return;
    }
    let r = tyr(&md, &["show", "MD-7", "--rendered"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    assert!(
        out.contains("rendered markdown (--plain shows the text as written)"),
        "{out}"
    );
    assert!(
        out.contains("    brake light │    body    │         100"),
        "{out}"
    );
    assert!(
        !out.contains("|---") && !out.contains("### Tables"),
        "{out}"
    );
    assert!(!out.contains('\x1b'), "no styles when piped: {out}");
    let r = tyr(&md, &["show", "MD-2", "--rendered"]);
    assert!(
        !r.stdout.contains("**") && r.stdout.contains("bold italic"),
        "{}",
        r.stdout
    );
    let r = tyr(&md, &["show", "MD-8", "--rendered", "--color", "always"]);
    assert!(
        r.stdout
            .contains("\x1b]8;;https://spec.commonmark.org/\x1b\\"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains("\x1b]8;;https://spec.commonmark.org/0.31.2/#links\x1b\\"),
        "the ref field"
    );
    let r = tyr(&md, &["show", "MD-15", "--rendered", "--color", "always"]);
    assert!(
        r.stdout
            .contains("\x1b]8;;https://spec.commonmark.org/0.31.2/\x1b\\")
            && r.stdout.contains("\x1b]8;;http://www.commonmark.org\x1b\\"),
        "bare addresses: {}",
        r.stdout
    );
    let r = tyr(&root.join("brake"), &["show", "SYS-BRK-1", "--rendered"]);
    assert!(
        r.stdout
            .contains("  Standard: ISO 26262 functional safety\n"),
        "{}",
        r.stdout
    );
    let r = tyr(&md, &["show", "MD-7", "--plain", "--rendered"]);
    assert_eq!(r.code, 2);
    // JSON is the text as written.
    let j = tyr(&md, &["show", "MD-7", "--rendered", "--format", "json"]).json();
    assert!(j["data"].as_str().unwrap().contains("|:-------|"));
}

/// <tyr-item id="27ea6c56-2b0a-4bd0-8a30-2f372fe2c7f4" type="integrationtest">
/// `tyr show` with several items: each headed by a rule naming it, in the order given and
/// each once, also an item of another project; a reference that names nothing shows
/// nothing and says which; one item is shown as before; JSON holds several under
/// `items`; `--tui` takes one.
/// <tyr-link type="verifies" target="344b4723-eb7f-4fd5-9c60-fe31cca90fde"></tyr-link>
/// </tyr-item>
#[test]
fn show_several_items() {
    let d = example();
    let p = d.path();
    let one = tyr(p, &["show", "SW-BRK-1"]);
    assert!(!one.stdout.contains("━━"), "{}", one.stdout);
    let r = tyr(
        p,
        &["show", "SYS-BRK-1", "SW-BRK-1", "8b8e724f", "CUS-BRK-1"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let rules: Vec<&str> = r.stdout.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(
        rules.len(),
        3,
        "the same item twice is shown once: {}",
        r.stdout
    );
    assert!(
        rules[0].starts_with("━━ SYS-BRK-1  sys_req  Brake on pedal press ━"),
        "{rules:?}"
    );
    assert!(rules[1].starts_with("━━ SW-BRK-1  sw_req  Pedal to actuator latency ━"));
    assert!(
        rules[2]
            .contains("CUS-BRK-1  customer_req  Braking on demand  [tyr/brake-customer-reqs] ━")
    );
    assert!(r.stdout.starts_with("━━ SYS-BRK-1"), "{}", r.stdout);
    // Each item's body is what `show` gives for it alone.
    let body = r.stdout.split("━━ SW-BRK-1").nth(1).unwrap();
    let body = &body[body.find('\n').unwrap() + 1..];
    let body = &body[..body.find("\n━━ ").unwrap() + 1];
    assert_eq!(body, format!("{}\n", one.stdout), "{body}");
    // A reference that names nothing: nothing shown, and which one is said.
    let r = tyr(p, &["show", "SW-BRK-1", "NOPE-1"]);
    assert_eq!(r.code, 2);
    assert!(r.stdout.is_empty(), "{}", r.stdout);
    assert!(
        r.stderr
            .contains("'NOPE-1' (argument 2 of 2); nothing shown"),
        "{}",
        r.stderr
    );
    let j = tyr(p, &["show", "SW-BRK-1", "SYS-BRK-1", "--format", "json"]).json();
    let keys: Vec<&str> = j["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["SW-BRK-1", "SYS-BRK-1"]);
    let j = tyr(p, &["show", "SW-BRK-1", "--format", "json"]).json();
    assert_eq!(j["key"], "SW-BRK-1", "one item: the object as before");
    if cfg!(feature = "tui") {
        let r = tyr(p, &["show", "SW-BRK-1", "SYS-BRK-1", "--tui"]);
        assert_eq!(r.code, 2);
        assert!(r.stderr.contains("--tui opens one item"), "{}", r.stderr);
    }
}

/// <tyr-item id="7f3a80c5-e3aa-4267-89a5-321d387b5496" type="integrationtest">
/// `tyr show --rendered` draws the alerts of the Markdown example by their labels, without
/// the `[!TYPE]` markers, and the GitLab form with a lower-case type and a title.
/// <tyr-link type="verifies" target="6aa6b00d-7adb-4937-ba28-cf19c78fad6d"></tyr-link>
/// </tyr-item>
#[test]
fn show_renders_alerts() {
    if cfg!(not(feature = "tui")) {
        return;
    }
    let md = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/markdown");
    let r = tyr(&md, &["show", "MD-13", "--rendered"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    for label in ["Note", "Tip", "Important", "Warning", "Caution"] {
        assert!(out.contains(&format!("    ▎ {label}\n")), "{label}: {out}");
    }
    assert!(out.contains("    ▎ Warning: Safety review\n"), "{out}");
    assert!(
        out.contains("    ▎ • a review by the safety manager;"),
        "{out}"
    );
    assert!(!out.contains("[!"), "{out}");
}

/// <tyr-item id="77352ce0-66f9-47d6-a235-325cdb70498d" type="integrationtest">
/// `tyr show --use-layout` shows each item as the document view does, by its file's
/// layout, also for an item given by key: a line naming the file and the layout, the
/// left values in the margin with the bar, the right ones at the right edge, the before
/// and after lines, and the text; no link, no other field, no location and no text
/// outside items. The JSON gives the same per item; `--tui` refuses it.
/// <tyr-link type="verifies" target="c02937bc-f108-4993-a7a5-8402d8a3459d"></tyr-link>
/// <tyr-link type="verifies" target="ccd33080-cd78-41b6-add1-bfd99f347f73"></tyr-link>
/// </tyr-item>
#[test]
fn show_use_layout() {
    let d = example();
    let p = d.path();
    let show = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let out = show(&["show", "requirements", "--use-layout", "--plain"]);
    let lines: Vec<&str> = out.lines().collect();
    // First the items overview.md lists, by its layout, with a dashed bar and where each
    // is held; then the documents' own items.
    assert_eq!(
        lines[0], "requirements/overview.md  default layout",
        "{out}"
    );
    assert_eq!(
        lines[2].trim_end(),
        "          ╎ from requirements/software/brake-sw.md:4",
        "{out}"
    );
    assert!(
        out.contains("SW-BRK-1  ╎ ### Pedal to actuator latency"),
        "{out}"
    );
    assert!(
        out.contains("\nrequirements/software/brake-sw.md  sw-spec (paths)\n"),
        "{out}"
    );
    let first = lines
        .iter()
        .find(|l| l.starts_with("SW-BRK-1 ▌ "))
        .expect(&out);
    assert!(
        first.ends_with(" approved") && first.chars().count() == 80,
        "{first:?}"
    );
    assert!(out.contains("         ▌ asil D · latency_ms 10"), "{out}");
    // Without a key on the left: its short id.
    assert!(out.contains("224333b9 ▌ ### Sensor filtering"), "{out}");
    assert!(
        out.contains("\nrequirements/system/brake.md  sys-spec (paths)\n"),
        "{out}"
    );
    assert!(out.contains("          ▌ asil D · standard "), "{out}");
    assert!(
        out.contains("SYS-BRK-1 ▌ ### Brake on pedal press"),
        "{out}"
    );
    for gone in [
        "Upstream",
        "Downstream",
        "refines",
        "━━",
        "This document holds",
    ] {
        assert!(!out.contains(gone), "{gone}: {out}");
    }
    // No location but where a listed item is held.
    assert_eq!(
        out.matches("brake-sw.md:").count(),
        out.matches("╎ from requirements/software/brake-sw.md:")
            .count(),
        "{out}"
    );

    // An item by key: its file's layout; rendered, with the TUI built in.
    let one = show(&["show", "SYS-BRK-2", "--use-layout", "--plain"]);
    assert!(
        one.starts_with("requirements/system/brake.md  sys-spec (paths)"),
        "{one}"
    );
    assert!(one.contains("SYS-BRK-2 ▌ ### Brake light"), "{one}");
    if cfg!(feature = "tui") {
        let one = show(&["show", "SYS-BRK-2", "--use-layout", "--rendered"]);
        assert!(
            one.contains("SYS-BRK-2 ▌ Brake light") && !one.contains("###"),
            "{one}"
        );
        assert!(one.contains("• while the pedal is pressed;"), "{one}");
    }

    let j = tyr(p, &["show", "SW-BRK-1", "--use-layout", "--format", "json"]).json();
    let it = &j["items"][0];
    assert_eq!(it["key"], "SW-BRK-1", "{j}");
    assert_eq!(it["layout"], "sw-spec (paths)", "{j}");
    assert_eq!(it["left"], serde_json::json!(["SW-BRK-1"]), "{j}");
    assert_eq!(it["right"], serde_json::json!(["approved"]), "{j}");
    assert_eq!(
        it["after"],
        serde_json::json!([{"name": "asil", "value": "D"}, {"name": "latency_ms", "value": 10.0}]),
        "{j}"
    );
    assert!(
        it["text"]
            .as_str()
            .unwrap()
            .starts_with("### Pedal to actuator latency")
    );
    for gone in ["links", "upstream", "downstream", "fields"] {
        assert!(it.get(gone).is_none(), "{gone}: {j}");
    }
    let j = tyr(
        p,
        &[
            "show",
            "requirements/software",
            "--use-layout",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(
        j["items"][2]["left"],
        serde_json::json!(["224333b9"]),
        "{j}"
    );

    let r = tyr(p, &["show", "SW-BRK-1", "--use-layout", "--tui"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
}

/// <tyr-item id="b9c1bc86-c9a4-4111-a4d1-2f352b6c715e" type="integrationtest">
/// `tyr show PATH` shows the items of a file, a directory or a glob in file order and
/// then the order in the file, mixed with item references and each once; any path gives
/// the several-items form; a path without items, or outside the project, is an error
/// before anything is shown; `--tui` refuses a path.
/// <tyr-link type="verifies" target="344b4723-eb7f-4fd5-9c60-fe31cca90fde"></tyr-link>
/// </tyr-item>
#[test]
fn show_paths() {
    let d = example();
    let p = d.path();
    let rules = |args: &[&str]| -> Vec<String> {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
            .lines()
            .filter(|l| l.starts_with("━━ "))
            .map(|l| {
                l.split("  ")
                    .next()
                    .unwrap()
                    .trim_start_matches("━━ ")
                    .to_string()
            })
            .collect()
    };
    assert_eq!(
        rules(&["show", "requirements/software/brake-sw.md"]),
        ["SW-BRK-1", "SW-BRK-2", "224333b9"]
    );
    let all = ["SW-BRK-1", "SW-BRK-2", "224333b9", "SYS-BRK-1", "SYS-BRK-2"];
    assert_eq!(rules(&["show", "requirements"]), all);
    assert_eq!(rules(&["show", "requirements/"]), all);
    assert_eq!(rules(&["show", "requirements/**/*.md"]), all);
    assert_eq!(
        rules(&["show", "SYS-BRK-2", "requirements/system/brake.md"]),
        ["SYS-BRK-2", "SYS-BRK-1"]
    );
    // From a subdirectory, relative to it.
    let r = tyr(&p.join("requirements"), &["show", "system"]);
    assert!(r.stdout.contains("━━ SYS-BRK-1 "), "{}", r.stdout);

    // Any path gives the several-items form, even with one item in it.
    let j = tyr(p, &["show", "tests/test_light.py", "--format", "json"]).json();
    assert_eq!(j["items"].as_array().unwrap().len(), 1, "{j}");
    let j = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(j["key"], "SYS-BRK-1");

    for (args, msg) in [
        (
            &["show", "SYS-BRK-1", "templates"][..],
            "no items in 'templates' (argument 2 of 2); nothing shown",
        ),
        (
            &["show", "../brake-customer-reqs"][..],
            "is outside the project",
        ),
        (
            &["show", "nope/x.md"][..],
            "no file or directory 'nope/x.md' (paths are relative to ",
        ),
        (&["show", "nope"][..], "no item matches 'nope'"),
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stdout.is_empty(), "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    if cfg!(feature = "tui") {
        let r = tyr(p, &["show", "requirements", "--tui"]);
        assert_ne!(r.code, 0);
        assert!(r.stderr.contains("tyr tui PATH"), "{}", r.stderr);
    }
}

/// A project of its own with autolinks: an item whose text, `markdown` field and `text`
/// fields mention tracker items.
fn autolink_project() -> (tempfile::TempDir, std::path::PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let p = common::real_path(tmp.path());
    std::fs::write(
        p.join("tyr-model.yaml"),
        concat!(
            "autolinks:\n",
            "  - {name: tracker, match: 'BUG-(\\d+)', url: 'https://issues.example.com/browse/BUG-$1'}\n",
            "items:\n  - name: r\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "      - {name: why, type: markdown}\n",
            "      - {name: log, type: text, autolinks: [tracker]}\n",
            "      - {name: notes, type: text}\n",
        ),
    )
    .unwrap();
    std::fs::write(
        p.join("a.md"),
        concat!(
            "<tyr-item id=\"00000000-0000-4000-8000-000000000001\" type=\"r\" key=\"R-1\">\n",
            "Fixes BUG-42, not `BUG-7`.\n",
            "<tyr-field name=\"why\">**Because** of BUG-43.</tyr-field>\n",
            "<tyr-field name=\"log\">Seen in BUG-44.</tyr-field>\n",
            "<tyr-field name=\"notes\">Also BUG-45.</tyr-field>\n",
            "</tyr-item>\n",
        ),
    )
    .unwrap();
    (tmp, p)
}

/// <tyr-item id="22856e5d-f682-48e0-8f13-a72ad3f0e115" type="integrationtest">
/// `tyr show` rendered makes autolinks clickable in the text, in a `markdown` field drawn
/// as the text is, and in a `text` field that names rules, not in one that does not nor in
/// code (also in the Markdown example's MD-19); `--plain` and JSON give the text and fields
/// as written.
/// <tyr-link type="verifies" target="43eab1f9-4683-46d5-a854-d8a373f59ed0"></tyr-link>
/// </tyr-item>
#[test]
fn show_renders_autolinks() {
    let (_tmp, p) = autolink_project();
    let link = |n: u32| format!("\x1b]8;;https://issues.example.com/browse/BUG-{n}\x1b\\");
    let plain = tyr(&p, &["show", "R-1", "--plain", "--color", "always"]);
    assert_eq!(plain.code, 0, "{}", plain.stderr);
    assert!(
        !plain.stdout.contains("\x1b]8;;https://issues"),
        "{}",
        plain.stdout
    );
    assert!(
        plain.stdout.contains("**Because** of BUG-43."),
        "{}",
        plain.stdout
    );
    let j = tyr(&p, &["show", "R-1", "--format", "json"]).json();
    assert_eq!(j["data"], "Fixes BUG-42, not `BUG-7`.");
    assert_eq!(j["fields"]["why"], "**Because** of BUG-43.");
    if cfg!(not(feature = "tui")) {
        return;
    }
    let r = tyr(&p, &["show", "R-1", "--rendered", "--color", "always"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    for n in [42, 43, 44] {
        assert!(out.contains(&link(n)), "BUG-{n}: {out}");
    }
    for n in [7, 45] {
        assert!(!out.contains(&link(n)), "BUG-{n}: {out}");
    }
    assert!(!out.contains("**Because**"), "the field is rendered: {out}");
    // Piped, rendered: the same text without styles or links.
    let r = tyr(&p, &["show", "R-1", "--rendered"]);
    assert!(!r.stdout.contains('\x1b'), "{}", r.stdout);
    assert!(
        r.stdout.contains("  Why:\n      Because of BUG-43.\n"),
        "{}",
        r.stdout
    );
    // The Markdown example's MD-19: its mention linked, the one in code not.
    let md = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/markdown");
    let r = tyr(&md, &["show", "MD-19", "--rendered", "--color", "always"]);
    assert_eq!(r.stdout.matches(&link(42)).count(), 1, "{}", r.stdout);
}

/// <tyr-item id="e6a3c9f1-5d2b-4e8a-b7c4-9f1d3a6e2c58" type="integrationtest">
/// Rendered, `tyr show` and `tyr doc` show field names and fixed values as the model's
/// `display:` gives them; piped, with `--plain` and in JSON they stay as written.
/// <tyr-link type="verifies" target="ed2198e7-9c3e-4020-af1f-b86f96bcbc95"></tyr-link>
/// </tyr-item>
#[test]
fn show_names_and_values_in_plain_words() {
    let d = example();
    let p = d.path();
    let model = read(p, "tyr-model.yaml");
    write_file(
        p,
        "tyr-model.yaml",
        &model
            .replacen(
                "field_types:\n",
                "display: {values: sentence, words: [ASIL]}\nfield_types:\n",
                1,
            )
            .replacen(
                "    values: [draft, review, approved]\n",
                "    values: [draft, review, approved]\n    labels: {review: In review}\n",
                1,
            ),
    );
    let piped = tyr(p, &["show", "SW-BRK-2"]);
    assert!(piped.stdout.contains("  asil:   B\n"), "{}", piped.stdout);
    assert!(
        piped.stdout.contains("  status: draft\n"),
        "{}",
        piped.stdout
    );
    assert_eq!(
        tyr(p, &["show", "SW-BRK-2", "--plain"]).stdout,
        piped.stdout
    );
    let j = tyr(p, &["show", "SW-BRK-2", "--format", "json"]).json();
    assert_eq!(j["fields"]["status"], "draft");
    let doc = tyr(p, &["doc", "requirements/software/brake-sw.md", "--plain"]);
    assert!(doc.stdout.contains("asil B"), "{}", doc.stdout);
    if cfg!(not(feature = "tui")) {
        return;
    }
    let r = tyr(p, &["show", "SW-BRK-2", "--rendered"]);
    assert!(r.stdout.contains("  ASIL:   B\n"), "{}", r.stdout);
    assert!(r.stdout.contains("  Status: Draft\n"), "{}", r.stdout);
    let r = tyr(
        p,
        &["doc", "requirements/software/brake-sw.md", "--rendered"],
    );
    assert!(r.stdout.contains("ASIL B"), "{}", r.stdout);
    assert!(
        r.stdout.contains("In review") || r.stdout.contains("Approved"),
        "{}",
        r.stdout
    );
    let j = tyr(
        p,
        &[
            "show",
            "requirements/software/brake-sw.md",
            "--use-layout",
            "--format",
            "json",
        ],
    )
    .json();
    assert!(j.to_string().contains("\"approved\""), "{j}");
}
