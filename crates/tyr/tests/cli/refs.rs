//! References, lists, queries and tables in text (ADR 0015).

use super::*;

/// <tyr-item id="67aa2cf3-54a4-4914-bc6d-c78d25a87ddc" type="integrationtest">
/// `ref` places a new table after a heading's section and `doc --add` prose before a
/// heading; `ref --remove` turns a mention back into its text (answering the link it made
/// suspect), takes a list's entries out and the list with its last one, and a table by
/// its line, leaving the file as it was before, CRLF line ends included; in a source
/// comment too; with TO and a line, only from that list, each answer naming the list or
/// table on the line. Placing in an item is refused.
/// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
/// </tyr-item>
#[test]
fn references_placed_and_removed() {
    let d = example();
    let p = d.path();
    let doc = "requirements/overview.md";
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r
    };
    // CRLF line ends, kept by every write below.
    let original = read(p, doc).replace('\n', "\r\n");
    std::fs::write(p.join(doc), &original).unwrap();
    let r = ok(&[
        "ref",
        doc,
        "-q",
        "asil == \"D\"",
        "--columns",
        "key,title",
        "--after",
        "Software requirements",
    ]);
    assert!(
        r.stdout
            .contains("in a table at requirements/overview.md:21"),
        "{}",
        r.stdout
    );
    let text = read(p, doc);
    let table = text.find("<tyr-table columns=\"key, title\">").unwrap();
    assert!(table < text.find("## Not yet approved").unwrap(), "{text}");
    assert!(text[..table].ends_with("</tyr-list>\r\n\r\n"), "{text}");
    assert!(!text.replace("\r\n", "").contains('\n'), "LF only: {text}");
    ok(&[
        "doc",
        doc,
        "--add",
        "Ahead of the levels.",
        "--before",
        "## Safety levels",
    ]);
    assert!(read(p, doc).contains("Ahead of the levels.\r\n\r\n## Safety levels"));
    ok(&[
        "doc",
        doc,
        "--replace",
        "Ahead of the levels.\r\n\r\n",
        "--with",
        "",
    ]);
    let r = ok(&["ref", doc, "--remove", "--line", "22"]);
    assert!(
        r.stdout
            .starts_with("removed: the <tyr-table> at line 20 (query `asil == \"D\"`) from requirements/overview.md"),
        "{}",
        r.stdout
    );
    assert_eq!(read(p, doc), original);
    // A list's entries, one by one: the last takes the list along.
    let r = ok(&["ref", doc, "SW-BRK-1", "--remove"]);
    assert!(
        r.stdout
            .starts_with("removed: 1 reference from requirements/overview.md"),
        "{}",
        r.stdout
    );
    let text = read(p, doc);
    assert!(!text.contains("8b8e724f-75cb"), "{text}");
    // The blank line before the next entry stays.
    assert!(
        text.contains("<tyr-list>\r\n\r\n- <tyr-ref target=\"53f01fb8"),
        "{text}"
    );
    ok(&["ref", doc, "SW-BRK-2", "--remove"]);
    let text = read(p, doc);
    assert!(
        text.contains("## Software requirements\r\n\r\n## Not yet approved"),
        "{text}"
    );
    assert_eq!(text.matches("<tyr-list>").count(), 1, "{text}");
    // A mention becomes its text; the link to SW-BRK-2 turns suspect.
    let r = ok(&["ref", "SW-BRK-2", "SYS-BRK-2", "--remove"]);
    assert!(r.stdout.contains("suspect-link"), "{}", r.stdout);
    assert!(
        read(p, "requirements/software/brake-sw.md")
            .contains("output high, as SYS-BRK-2 requires.")
    );
    // In a source comment: a list added and removed leaves the file as it was.
    let test = "tests/test_latency.cpp";
    let before = read(p, test);
    ok(&["ref", "1cb97a70", "SW-BRK-2", "SYS-BRK-1", "--list"]);
    assert_ne!(read(p, test), before);
    ok(&["ref", "1cb97a70", "SW-BRK-2", "SYS-BRK-1", "--remove"]);
    assert_eq!(read(p, test), before);
    // Refused: a place in an item.
    let r = tyr(
        p,
        &[
            "ref",
            "SW-BRK-1",
            "SYS-BRK-1",
            "--list",
            "--after",
            "SW-BRK-2",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("place a list or table in a document"),
        "{}",
        r.stderr
    );
    // With a line, an item is taken out of that list only: not out of the table.
    ok(&["ref", doc, "SW-BRK-1", "--table"]);
    let r = ok(&["ref", doc, "SW-BRK-1", "--list"]);
    let line = r.stdout.trim_end().rsplit(':').next().unwrap().to_string();
    let r = ok(&["ref", doc, "SW-BRK-1", "--remove", "--line", &line]);
    assert!(
        r.stdout
            .contains("in the <tyr-list> at line 18 (query `has(fields.status)"),
        "{}",
        r.stdout
    );
    let text = read(p, doc);
    assert_eq!(text.matches("8b8e724f-75cb").count(), 1, "{text}");
    assert_eq!(
        text.matches("<tyr-list>").count(),
        1,
        "the query's list only: {text}"
    );
    let r = tyr(p, &["ref", doc, "SW-BRK-2", "--remove", "--line", "1"]);
    assert!(
        r.stderr.contains("no list or table at line 1"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["ref", doc, "--remove", "--line", "1"]);
    assert!(
        r.stderr.contains("no list or table at line 1"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="d7a43185-a439-45c4-a16a-28e94dc4c5d0" type="integrationtest">
/// A list or table is removed as it was read: with its `list_hash` from `doc`, one that moved is
/// removed where it stands now, one changed is refused, and so is one that moved where two read
/// the same; one of two that reads so on its line goes. The hash without a line is refused.
/// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
/// </tyr-item>
#[test]
fn a_list_is_removed_by_its_hash() {
    let d = example();
    let p = d.path();
    let doc = "lists.md";
    let list = |key: &str| {
        format!("<tyr-list>\n\n- <tyr-ref target=\"{key}\">{key}</tyr-ref>\n\n</tyr-list>\n\n")
    };
    let (a, b) = (list("SW-BRK-1"), list("SW-BRK-2"));
    let put = |text: &str| std::fs::write(p.join(doc), text).unwrap();
    let hashes = || {
        let r = tyr(p, &["doc", doc, "--outline", "--format", "json"]);
        let v: serde_json::Value = serde_json::from_str(&r.stdout).unwrap();
        (v["parts"].as_array().unwrap().iter())
            .filter_map(|p| Some((p["line"].as_u64()?, p["list_hash"].as_str()?.to_string())))
            .collect::<Vec<_>>()
    };
    let remove = |line: &str, hash: &str| {
        tyr(
            p,
            &["ref", doc, "--remove", "--line", line, "--expected", hash],
        )
    };
    put(&format!("# Lists\n\n{a}{b}"));
    let got = hashes();
    let [(_, of_a), (line_b, of_b)] = &got[..] else {
        panic!("{got:?}")
    };
    assert_ne!(of_a, of_b);
    // Another list stands on that line by now: the one read goes.
    put(&format!("# Lists\n\n{a}{a}{b}"));
    let r = remove(&line_b.to_string(), of_b);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        read(p, doc).trim_end(),
        format!("# Lists\n\n{a}{a}").trim_end()
    );
    // Changed, and another stands there.
    let before = read(p, doc);
    let r = remove("3", of_b);
    assert_ne!(r.code, 0);
    let said = "the list or table on line 3 of lists.md was changed meanwhile: nothing written";
    assert!(r.stderr.contains(said), "{}", r.stderr);
    assert_eq!(read(p, doc), before);
    // Two that read the same: one on its line goes, else it is not known which.
    let r = remove("1", of_a);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("moved, and 2 there read the same"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, doc), before);
    let r = tyr(p, &["ref", doc, "SW-BRK-1", "--remove", "--expected", of_a]);
    assert!(
        r.stderr.contains("say on which `--line` it is"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, doc), before);
    let r = remove("3", of_a);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        read(p, doc).trim_end(),
        format!("# Lists\n\n{a}").trim_end()
    );
}

/// <tyr-item id="a0942c1a-2561-4c27-826b-4140be8f2071" type="integrationtest">
/// References in a document without items: `check` reports a missing target, one named by
/// key or short id, empty and out-of-date text and a misplaced reference; `check --fix`
/// writes ids and links with anchors (or `#L` lines for a source file), and the check is
/// then clean; references into the external project link through its `path`.
/// <tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"></tyr-link>
/// <tyr-link type="verifies" target="4c9f7594-a78b-4e85-af06-cc3730eae25b"></tyr-link>
/// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
/// </tyr-item>
#[test]
fn references_are_checked_and_fixed() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    write_file(
        p,
        f,
        "# Overview\n\n\
         Braking starts with <tyr-ref target=\"SYS-BRK-1\"/> and the light follows \
         <tyr-ref target=\"90d90628\" show=\"key-title\">old</tyr-ref>.\n\
         Tested by <tyr-ref target=\"a40ea637-768d-40ac-9d46-af6af887a459\"></tyr-ref>; \
         asked for in <tyr-ref target=\"CUS-BRK-1\" project=\"tyr/brake-customer-reqs\"/>.\n\
         Gone: <tyr-ref target=\"nope\"/>.\n\n\
         ```xml tyr\n<tyr-ref target=\"SYS-BRK-1\">[SYS-BRK-1](system/brake.md#brake-on-pedal-press)</tyr-ref>\n```\n",
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    for want in [
        "notes.md:3:21: warning[stale-ref]: reference names SYS-BRK-1 by key; `tyr check --fix` writes its id",
        "warning[stale-ref]: reference names SYS-BRK-2 by short id",
        "warning[stale-ref]: reference to a40ea637 has no text",
        "warning[stale-ref]: reference names tyr/brake-customer-reqs:CUS-BRK-1 by key",
        "notes.md:5:7: error[dangling-ref]: reference to nope, which no item here has",
        "notes.md:8:1: warning[misplaced-ref]: <tyr-ref> in an ```xml tyr block",
        "10 links, 14 references in",
    ] {
        assert!(r.stdout.contains(want), "{want}\n{}", r.stdout);
    }

    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("requirements/notes.md: rewrote 5 references"),
        "{}",
        r.stdout
    );
    let text = read(p, f);
    for want in [
        "<tyr-ref target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\">[SYS-BRK-1](system/brake.md#brake-on-pedal-press)</tyr-ref>",
        "<tyr-ref target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\" show=\"key-title\">[SYS-BRK-2: Brake light](system/brake.md#brake-light)</tyr-ref>",
        "<tyr-ref target=\"a40ea637-768d-40ac-9d46-af6af887a459\">[a40ea637](../src/lib.rs#L10)</tyr-ref>",
        "project=\"tyr/brake-customer-reqs\">[CUS-BRK-1](../../brake-customer-reqs/requirements/customer.md#braking-on-demand)</tyr-ref>",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }

    // A changed title makes the reference stale; the fix follows it.
    let sys = read(p, "requirements/system/brake.md").replacen(
        "### Brake light\n",
        "### Brake light signal\n",
        1,
    );
    write_file(p, "requirements/system/brake.md", &sys);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "reference to SYS-BRK-2 is out of date: it reads \"[SYS-BRK-2: Brake light](system/brake.md#brake-light)\" where tyr writes \"[SYS-BRK-2: Brake light signal](system/brake.md#brake-light-signal)\""
        ),
        "{}",
        r.stdout
    );
    tyr(p, &["check", "--fix"]);
    let text = read(p, f);
    let text = text.replace("Gone: <tyr-ref target=\"nope\"/>.\n", "");
    write_file(p, f, &text[..text.find("```xml tyr").unwrap()]);
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("-ref]"), "{}", r.stdout);
    assert!(!r.stdout.contains("misplaced"), "{}", r.stdout);
}

/// <tyr-item id="6c0ee893-9ea8-4724-8e93-3f535b281e3b" type="integrationtest">
/// A stale query names the first line that differs and how many more do, and a dangling
/// reference the text it reads and the `tyr ref --remove` that takes it out by its id.
/// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"></tyr-link>
/// <tyr-link type="verifies" target="e427d6c5-85fc-4684-9705-9caccbfe95c7"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn stale_queries_and_dangling_references_say_what_differs() {
    let d = example();
    let p = d.path();
    let f = "requirements/overview.md";
    let r = tyr(p, &["set", "SW-BRK-2", "--title", "Brake light signal"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "warning[stale-query]: <tyr-query>'s text is out of date: its line 1 reads \
             \"- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)\" \
             where the query gives \"- [SW-BRK-2: Brake light signal]\
             (software/brake-sw.md#brake-light-signal)\"; `tyr check --fix` rewrites it"
        ),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["set", "SYS-BRK-2", "status=approved"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "where the query gives \"- [SW-BRK-2: Brake light signal]\
             (software/brake-sw.md#brake-light-signal)\" (and 1 more line);"
        ),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert_eq!(tyr(p, &["set", "SYS-BRK-2", "status=draft"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "its line 2 is missing: the query gives \"- [SYS-BRK-2: Brake light]\
             (system/brake.md#brake-light)\""
        ),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);

    // A reference to an item that is gone: its text names what it meant.
    let gone = "9c3ce621-5a1e-4c1b-9a43-0d2b6c1f7e10";
    let text = read(p, f).replace("1cb97a70-cc5a-4ccf-91ee-d78f779ec5da", gone);
    std::fs::write(path(p, f), text).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(&format!(
            "error[dangling-ref]: reference to {gone} (it reads \
             \"[1cb97a70](../tests/test_latency.cpp#L4)\"), which no item here has: bring the \
             item back if it was lost, point the reference at the item meant, or remove it (`tyr ref {f} --remove {gone}`)"
        )),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["ref", f, "--remove", gone]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, f);
    assert!(
        !text.contains(gone) && text.contains("measured by the test 1cb97a70."),
        "{text}"
    );
    // A target neither an item nor a reference there names is still refused.
    let r = tyr(p, &["ref", f, "--remove", gone]);
    assert_ne!(r.code, 0);
    assert!(!tyr(p, &["check"]).stdout.contains("dangling-ref"));
}

/// <tyr-item id="a8528556-d2dd-43e3-aa8f-2c588f9809c7" type="integrationtest">
/// A file with references and no item is a document: `tyr doc` lists it with its counts
/// (also as JSON); a reference's text, and the id `check --fix` writes for its key, leave
/// the fingerprint of the item it is in alone, so a reviewed link to that item stays
/// current, while naming another item makes it suspect; its tags stay out of the item's
/// title; text set or added may hold references, lists, queries and tables but no other
/// tag.
/// <tyr-link type="verifies" target="eb32e96a-37e6-4455-a9b3-92ab943aaaa5"></tyr-link>
/// <tyr-link type="verifies" target="28f2a3ec-ce79-43b6-b5aa-28db3fde576d"></tyr-link>
/// </tyr-item>
#[test]
fn documents_with_references_and_fingerprints() {
    let d = example();
    let p = d.path();
    write_file(
        p,
        "requirements/notes.md",
        "# Overview\n\n<tyr-list>\n\n- <tyr-ref target=\"SYS-BRK-1\"/>\n- <tyr-ref target=\"SYS-BRK-2\"/>\n\n</tyr-list>\n",
    );
    let r = tyr(p, &["doc"]);
    assert!(
        r.stdout
            .contains("requirements/notes.md              0 items, 2 references, 1 list\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("8 items in 7 documents"), "{}", r.stdout);
    let j = tyr(p, &["doc", "--format", "json"]).json();
    assert_eq!(
        j["documents"][0],
        json!({"file": "requirements/notes.md", "items": 0, "obsolete": 0, "refs": 2, "lists": 1})
    );

    // A reference at the start of SYS-BRK-2's heading, whose text then changes: the links
    // reviewed against SYS-BRK-2 stay current, and the title has no tag.
    let sys = "requirements/system/brake.md";
    let original = read(p, sys);
    let with_ref = |content: &str| {
        original.replacen(
            "### Brake light\n",
            &format!(
                "### Brake light\n\nAs <tyr-ref target=\"SYS-BRK-1\">{content}</tyr-ref> says.\n"
            ),
            1,
        )
    };
    write_file(
        p,
        sys,
        &with_ref("[SYS-BRK-1](brake.md#brake-on-pedal-press)"),
    );
    for from in ["SW-BRK-2", "a40ea637"] {
        let r = tyr(p, &["review", from, "--to", "SYS-BRK-2"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);
    // `--fix` writes the id for the key: the links stay current.
    let r = tyr(p, &["check", "--fix"]);
    assert!(r.stdout.contains("rewrote 1 reference"), "{}", r.stdout);
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);
    write_file(p, sys, &with_ref("anything"));
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);
    assert!(r.stdout.contains("warning[stale-ref]"), "{}", r.stdout);
    // Naming another item is a change of the text: the links become suspect.
    write_file(
        p,
        sys,
        &with_ref("anything").replace("target=\"SYS-BRK-1\"", "target=\"SW-BRK-1\""),
    );
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("suspect"), "{}", r.stdout);
    write_file(
        p,
        sys,
        &original.replacen(
            "### Brake light\n",
            "### <tyr-ref target=\"SYS-BRK-1\">SYS-BRK-1</tyr-ref> light\n",
            1,
        ),
    );
    let j = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json();
    assert_eq!(j["title"], "SYS-BRK-1 light");

    // Text written into an item or into prose may hold references, not other tags.
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-1",
            "--replace",
            "the brake pedal",
            "--with",
            "the brake pedal (see <tyr-ref target=\"SYS-BRK-2\"/>)",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "set",
            "SYS-BRK-1",
            "--replace",
            "the brake pedal",
            "--with",
            "<tyr-link type=\"x\" target=\"y\"/>",
        ],
    );
    assert_ne!(r.code, 0);
    assert!(
        r.stderr
            .contains("other than <tyr-ref>, <tyr-list>, <tyr-query> and <tyr-table>"),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "doc",
            "requirements/notes.md",
            "--add",
            "Also <tyr-ref target=\"SW-BRK-1\"/>.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
}

/// <tyr-item id="6c3a9337-4820-4ade-9f70-d1f8ee5f0f6d" type="integrationtest">
/// A `<tyr-query>` in a list: `check` warns when its text is not what it finds and
/// `check --fix` writes the items, as Markdown links in a document and with the comment's
/// prefix in a source file; `sort`, `limit` and `show` shape them; a failing query, one
/// outside a list and malformed attributes are reported; `write_results: false` keeps the
/// text empty; the text is not in the fingerprint, the query is; `info` counts queries,
/// `show` names the queries that find an item and `doc` shows their items.
/// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
/// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"></tyr-link>
/// <tyr-link type="verifies" target="72bd15ff-9d80-4b71-ac77-3e9688d99285"></tyr-link>
/// </tyr-item>
#[test]
fn queries_in_lists() {
    let d = example();
    let p = d.path();
    let f = "requirements/overview.md";
    assert!(tyr(p, &["check"]).stdout.contains("0 warnings"));
    let written = "<tyr-query q='has(fields.status) && status != \"approved\"' sort=\"key\">\n\n- [SW-BRK-2: Brake light output](software/brake-sw.md#brake-light-output)\n- [SYS-BRK-2: Brake light](system/brake.md#brake-light)\n\n</tyr-query>";
    assert!(read(p, f).contains(written), "{}", read(p, f));

    // An item that now matches makes the text stale; --fix writes it, in key order.
    let r = tyr(p, &["set", "SW-BRK-1", "status=draft"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("requirements/overview.md:27:1: warning[stale-query]: <tyr-query>'s text is out of date: its line 1 is missing: the query gives \"- [SW-BRK-1: Pedal to actuator latency](software/brake-sw.md#pedal-to-actuator-latency)\"; `tyr check --fix` rewrites it"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(j["refs"]["queries"], 2);
    assert_eq!(j["refs"]["stale_queries"], 1);
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("requirements/overview.md: rewrote the items of 1 query"),
        "{}",
        r.stdout
    );
    assert!(read(p, f).contains("\n\n- [SW-BRK-1: Pedal to actuator latency](software/brake-sw.md#pedal-to-actuator-latency)\n- [SW-BRK-2: Brake light output]"), "{}", read(p, f));
    assert!(tyr(p, &["check"]).stdout.contains("0 warnings"));

    // The text is not in the fingerprint, the query is.
    let suspect = |p: &std::path::Path| {
        without_end_lines(tyr(p, &["review", "--list", "--format", "json"]).json())
    };
    let unchanged = suspect(p);
    let host = "requirements/software/brake-sw.md";
    let text = read(p, host).replacen(
        "requires.\n\n```xml tyr\n<tyr-field name=\"key\">SW-BRK-2",
        "requires, tested by\n\n<tyr-list>\n\n<tyr-query q='type == \"test\"' show=\"key\" limit=\"2\"/>\n\n</tyr-list>\n\n```xml tyr\n<tyr-field name=\"key\">SW-BRK-2",
        1,
    );
    assert_ne!(text, read(p, host));
    write_file(p, host, &text);
    let before = suspect(p);
    assert_ne!(before, unchanged);
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout.contains("rewrote the items of 1 query"),
        "{}",
        r.stdout
    );
    let now = read(p, host);
    let rows = now.split("limit=\"2\">\n\n").nth(1).unwrap();
    let rows: Vec<&str> = rows.lines().take_while(|l| !l.is_empty()).collect();
    assert_eq!(
        rows,
        [
            "- [a40ea637](../../src/lib.rs#L10)",
            "- [1cb97a70](../../tests/test_latency.cpp#L4)"
        ],
        "{now}"
    );
    assert_eq!(suspect(p), before);

    // In a source comment: one line per item, with the comment's prefix.
    let src = "tests/test_latency.cpp";
    let text = read(p, src).replacen(
        "// that it stays below 10 ms.\n",
        "// that it stays below 10 ms. Upstream:\n// <tyr-list>\n// <tyr-query q='type == \"sys_req\"' show=\"key\"/>\n// </tyr-list>\n",
        1,
    );
    write_file(p, src, &text);
    tyr(p, &["check", "--fix"]);
    assert!(
        read(p, src).contains("// <tyr-query q='type == \"sys_req\"' show=\"key\">\n// - SYS-BRK-1\n// - SYS-BRK-2\n// </tyr-query>\n"),
        "{}",
        read(p, src)
    );
    // (The query added to SW-BRK-2 made the reviewed link to it suspect.)
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("query"), "{}", r.stdout);

    // After code, in a one-line block comment and in a blockquote: the rows continue the
    // comment (never repeating the code or the opener) or the quote.
    let lib = "src/lib.rs";
    let text = format!(
        "{}pub fn b() {{}} // <tyr-list><tyr-query q='type == \"sw_req\"' show=\"key\"/></tyr-list>\n/* <tyr-list><tyr-query q='type == \"sys_req\"' show=\"key\"/></tyr-list> */\n",
        read(p, lib)
    );
    write_file(p, lib, &text);
    write_file(
        p,
        "requirements/notes.md",
        "# Notes\n\n> <tyr-list>\n>\n> <tyr-query q='type == \"note\"' show=\"key\"/>\n>\n> </tyr-list>\n",
    );
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(read(p, lib).ends_with(
        "pub fn b() {} // <tyr-list><tyr-query q='type == \"sw_req\"' show=\"key\">\n// - SW-BRK-1\n// - SW-BRK-2\n// </tyr-query></tyr-list>\n/* <tyr-list><tyr-query q='type == \"sys_req\"' show=\"key\">\n * - SYS-BRK-1\n * - SYS-BRK-2\n * </tyr-query></tyr-list> */\n"
    ), "{}", read(p, lib));
    assert!(read(p, "requirements/notes.md").contains(
        "> <tyr-query q='type == \"note\"' show=\"key\">\n>\n> - [224333b9](software/brake-sw.md#sensor-filtering)\n>\n> </tyr-query>\n"
    ), "{}", read(p, "requirements/notes.md"));
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("query"), "{}", r.stdout);
    std::fs::remove_file(path(p, "requirements/notes.md")).unwrap();

    // A query's attribute and rows are no mention for `tyr ref`.
    let r = tyr(p, &["ref", "1cb97a70", "SYS-BRK-2"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr
            .contains("'SYS-BRK-2' is not mentioned in the text"),
        "{}",
        r.stderr
    );

    // show names the queries that find an item; doc shows their items in place.
    let r = tyr(p, &["show", "SYS-BRK-2"]);
    assert!(r.stdout.contains("Listed by (4)"), "{}", r.stdout);
    assert!(
        r.stdout.contains("query ← requirements/overview.md:27"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json();
    assert_eq!(j["listed_by"][0]["file"], "requirements/overview.md");
    assert_eq!(j["listed_by"][1]["file"], "requirements/overview.md");
    assert_eq!(j["listed_by"][2]["file"], "src/lib.rs");
    assert_eq!(j["listed_by"][3]["item"]["short_id"], "1cb97a70");
    let j = tyr(p, &["doc", f, "--outline", "--format", "json"]).json();
    let listed: Vec<&str> = j["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x["listed"] == true && x["line"] == 27)
        .map(|x| x["item"]["item"].as_str().unwrap())
        .collect();
    assert_eq!(listed, ["SW-BRK-1", "SW-BRK-2", "SYS-BRK-2"]);
    let r = tyr(p, &["doc", f, "--outline"]);
    assert!(
        r.stdout.contains("  27  [SYS-BRK-2 sys_req] Brake light"),
        "{}",
        r.stdout
    );

    // Errors: a query that fails, one outside a list, malformed attributes.
    write_file(
        p,
        "requirements/notes.md",
        "# Notes\n\n<tyr-list>\n\n<tyr-query q='frob(1)'/>\n\n<tyr-query q='true' sort=\"size\"/>\n\n<tyr-query limit=\"0\"/>\n\n</tyr-list>\n\n<tyr-query q='true'/>\n",
    );
    let r = tyr(p, &["check"]);
    for t in [
        "requirements/notes.md:5:1: error[invalid-query]: <tyr-query q='frob(1)'>: unknown variable 'frob' in query",
        "requirements/notes.md:7:1: error[malformed-tag]: <tyr-query> has sort=\"size\"; it takes file or key",
        "requirements/notes.md:9:1: error[malformed-tag]: <tyr-query> has limit=\"0\"; it takes a number above 0",
        "requirements/notes.md:13:1: error[misplaced-ref]: <tyr-query> outside a <tyr-list> or <tyr-table>; put it in one",
    ] {
        assert!(r.stdout.contains(t), "{t}\n{}", r.stdout);
    }
    std::fs::remove_file(path(p, "requirements/notes.md")).unwrap();

    // write_results: false keeps the text empty, and --fix takes it out.
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("write_results: false\n{m}")).unwrap();
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("warning[stale-query]: <tyr-query> holds text, which the model keeps out of files (`write_results: false`)"), "{}", r.stdout);
    tyr(p, &["check", "--fix"]);
    assert!(read(p, f).contains("sort=\"key\"/>"), "{}", read(p, f));
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("query"), "{}", r.stdout);
    // Its items are still shown.
    let r = tyr(p, &["show", "SYS-BRK-2"]);
    assert!(
        r.stdout.contains("query ← requirements/overview.md:27"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="631e87bf-d9d3-4ae7-a497-c09a703777a4" type="integrationtest">
/// `tyr show` lists an item's references and those that name it, both ways, with the
/// place of one outside items, in text and JSON; rendered, a reference is its target's
/// label; `tyr doc FILE` of a document of references only shows the items its list names
/// with a dashed bar and where each is held, and over JSON marks them listed.
/// <tyr-link type="verifies" target="ccd33080-cd78-41b6-add1-bfd99f347f73"></tyr-link>
/// </tyr-item>
#[test]
fn references_shown() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let out = ok(&["show", "SW-BRK-2", "--plain"]);
    assert!(
        out.contains(
            "References (1)\n  ref → SYS-BRK-2 90d90628 sys_req  Brake light  requirements/system/brake.md:30\n"
        ),
        "{out}"
    );
    assert!(
        out.contains(
            "Referenced by (2)\n  ref ← requirements/overview.md:16\n  ref ← a40ea637 test"
        ),
        "{out}"
    );
    // Without references, no such section.
    let out = ok(&["show", "SYS-BRK-1", "--plain"]);
    assert!(
        out.contains("Referenced by (1)") && !out.contains("References ("),
        "{out}"
    );

    let j = tyr(p, &["show", "SW-BRK-2", "--format", "json"]).json();
    assert_eq!(j["refs"][0]["item"]["key"], "SYS-BRK-2", "{j}");
    assert_eq!(
        j["referenced_by"][0]["item"],
        serde_json::Value::Null,
        "{j}"
    );
    assert_eq!(
        j["referenced_by"][0]["file"], "requirements/overview.md",
        "{j}"
    );
    assert_eq!(j["referenced_by"][1]["item"]["short_id"], "a40ea637", "{j}");

    if cfg!(feature = "tui") {
        let out = ok(&["show", "SW-BRK-2", "--rendered"]);
        assert!(
            out.contains("brake light output high, as SYS-BRK-2 requires."),
            "{out}"
        );
        assert!(
            !out.contains("tyr-ref") && !out.contains("brake.md#"),
            "{out}"
        );
    }

    let out = ok(&["doc", "requirements/overview.md", "--plain"]);
    assert!(
        out.starts_with("requirements/overview.md  default layout\n"),
        "{out}"
    );
    for t in [
        "          ╎ from requirements/software/brake-sw.md:4",
        "SW-BRK-1  ╎ ### Pedal to actuator latency",
        "SW-BRK-2  ╎ ### Brake light output",
    ] {
        assert!(out.contains(t), "{t}: {out}");
    }
    let j = tyr(p, &["doc", "requirements/overview.md", "--format", "json"]).json();
    assert_eq!(
        j["items"][1]["listed_in"], "requirements/overview.md",
        "{j}"
    );
}

/// <tyr-item id="ac965bdb-cac5-48e1-a24e-7fb91a02d0dc" type="integrationtest">
/// `tyr ref` turns an item's mention of a key into a reference with its text written,
/// `--show key-title` included, refuses a missing mention with the hint naming
/// `--mention` and `--list`, adds items to a document's list (a new one first, then the
/// same one, leaving out an item listed already; a new list in an item whose text ends
/// with a footnote starts where the text does, not inside the footnote, and one in a
/// code comment after code repeats the comment marker, not the code), says what it
/// wrote and where, and refuses a file that does not exist with the command that starts
/// one.
/// <tyr-link type="verifies" target="15bd7c8b-0138-4327-8548-5009a7a6e88f"></tyr-link>
/// </tyr-item>
#[test]
fn references_written() {
    let d = example();
    let p = d.path();
    let run = |args: &[&str]| tyr(p, args);
    let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap();

    // SW-BRK-1's footnote mentions CUS-BRK-2, an item of the customer project.
    let r = run(&["ref", "SW-BRK-1", "CUS-BRK-2", "--show", "key-title"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with(
            "referred: SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency\n  ref → CUS-BRK-2"
        ),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("at requirements/software/brake-sw.md:25"),
        "{}",
        r.stdout
    );
    let sw = read("requirements/software/brake-sw.md");
    assert!(
        sw.contains("allows (<tyr-ref target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\" show=\"key-title\">[CUS-BRK-2: Short reaction time]("),
        "{sw}"
    );
    // Nothing for check to fix.
    let c = run(&["check"]);
    assert!(!c.stdout.contains("stale-ref"), "{}", c.stdout);

    // Not mentioned: the hint names both ways on.
    let r = run(&["ref", "SW-BRK-2", "SYS-BRK-1"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr
            .contains("'SYS-BRK-1' is not mentioned in the text")
            && r.stderr
                .contains("`tyr ref SW-BRK-2 SYS-BRK-1 --mention TEXT`")
            && r.stderr.contains("`tyr ref SW-BRK-2 SYS-BRK-1 --list`"),
        "{}",
        r.stderr
    );
    let r = run(&[
        "ref",
        "SW-BRK-2",
        "SYS-BRK-1",
        "--mention",
        "the actuator command",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    // A document of prose only gets a new list at its end, then more in the same list.
    std::fs::write(p.join("requirements/notes.md"), "# Notes\n\nSome prose.\n").unwrap();
    let r = run(&["ref", "requirements/notes.md", "SW-BRK-1", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with("referred: requirements/notes.md\n"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("in a list at requirements/notes.md:7"),
        "{}",
        r.stdout
    );
    let r = run(&[
        "ref",
        "requirements/notes.md",
        "SW-BRK-1",
        "SW-BRK-2",
        "--list",
    ]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        !r.stdout.contains("ref → SW-BRK-1") && r.stdout.contains("ref → SW-BRK-2"),
        "{}",
        r.stdout
    );
    assert_eq!(
        read("requirements/notes.md"),
        concat!(
            "# Notes\n\nSome prose.\n\n<tyr-list>\n\n",
            "- <tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\">[SW-BRK-1](software/brake-sw.md#pedal-to-actuator-latency)</tyr-ref>\n",
            "- <tyr-ref target=\"53f01fb8-6050-41b0-82f1-4868135b4f67\">[SW-BRK-2](software/brake-sw.md#brake-light-output)</tyr-ref>\n",
            "\n</tyr-list>\n"
        )
    );
    let r = run(&["ref", "requirements/notes.md", "SW-BRK-2", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.starts_with("already listed: SW-BRK-2"),
        "{}",
        r.stdout
    );
    // SW-BRK-1's text ends with a footnote, whose last line is indented.
    let r = run(&["ref", "SW-BRK-1", "SW-BRK-2", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let sw = read("requirements/software/brake-sw.md");
    assert!(
        sw.contains("  to the actuator and the brakes.\n\n<tyr-list>\n\n- <tyr-ref "),
        "{sw}"
    );
    // In a code comment after code, the new list's lines start with the comment marker,
    // never with the code before the tag.
    std::fs::write(
        p.join("tests/x.cpp"),
        concat!(
            "int x = 1; // <tyr-item id=\"11111111-2222-4333-8444-555555555555\" type=\"unittest\">Code text\n",
            "           // more text.\n",
            "           // </tyr-item>\n",
            "int y = 2; // <tyr-item id=\"21111111-2222-4333-8444-555555555555\" type=\"unittest\">Only line</tyr-item>\n",
        )
        ,
    )
    .unwrap();
    for item in ["11111111", "21111111"] {
        let r = run(&["ref", item, "SW-BRK-1", "--list"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let code = read("tests/x.cpp");
    assert!(
        code.contains("           // more text.\n           //\n           // <tyr-list>\n"),
        "{code}"
    );
    assert!(code.contains("Only line\n//\n// <tyr-list>\n"), "{code}");
    assert_eq!(code.matches("int ").count(), 2, "{code}");

    let j = tyr(
        p,
        &[
            "ref",
            "requirements/notes.md",
            "SYS-BRK-1",
            "--list",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["file"], "requirements/notes.md", "{j}");
    assert_eq!(j["list"], true, "{j}");
    assert_eq!(j["to"][0]["key"], "SYS-BRK-1", "{j}");

    let r = run(&["ref", "requirements/nope.md", "SW-BRK-1", "--list"]);
    assert!(
        r.code != 0
            && r.stderr
                .contains("`tyr doc requirements/nope.md --add TITLE`"),
        "{}",
        r.stderr
    );
    let r = run(&["ref", "SW-BRK-1", "SW-BRK-2", "SYS-BRK-1"]);
    assert!(
        r.code != 0 && r.stderr.contains("give one item, or `--list`"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="ccf38b94-6b9e-4ad0-ade9-0c48105be78a" type="integrationtest">
/// `tyr ref` writes in every kind of host as the file is written: a new list and then more
/// in it inside a Python comment item, with its comment marker; a list after an item's
/// closing code fence; CRLF kept in a CRLF file; a key in a link's label or address or in
/// a heading is no mention.
/// <tyr-link type="verifies" target="15bd7c8b-0138-4327-8548-5009a7a6e88f"></tyr-link>
/// </tyr-item>
#[test]
fn references_written_where_they_belong() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap();

    // A comment item: the list in its comment, and a second item in the same list.
    ok(&["ref", "4a31d54d", "SW-BRK-1", "--list"]);
    ok(&["ref", "4a31d54d", "SW-BRK-2", "--list"]);
    let py = read("tests/test_light.py");
    assert!(
        py.contains(concat!(
            "    # The brake light output follows the actuator command.\n",
            "    #\n",
            "    # <tyr-list>\n",
            "    #\n",
            "    # - <tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\">SW-BRK-1</tyr-ref>\n",
            "    # - <tyr-ref target=\"53f01fb8-6050-41b0-82f1-4868135b4f67\">SW-BRK-2</tyr-ref>\n",
            "    #\n",
            "    # </tyr-list>\n",
            "    # <tyr-link"
        )),
        "{py}"
    );

    // After a closing code fence, in a CRLF file.
    let sw = p.join("requirements/software/brake-sw.md");
    let text = read("requirements/software/brake-sw.md").replace(
        "filtered with a 3-sample median before use.\n",
        "filtered with a 3-sample median before use.\n\n```c\nmedian3(x);\n```\n",
    );
    std::fs::write(&sw, text.replace('\n', "\r\n")).unwrap();
    ok(&["ref", "224333b9", "SW-BRK-2", "--list"]);
    let text = read("requirements/software/brake-sw.md");
    assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
    assert!(
        text.contains("median3(x);\r\n```\r\n\r\n<tyr-list>\r\n\r\n- <tyr-ref"),
        "{text:?}"
    );

    // Links and headings are no mentions.
    std::fs::write(
        p.join("requirements/notes.md"),
        "# About SYS-BRK-2\n\nSee [SYS-BRK-2 here](system/brake.md) and <https://x.org/SYS-BRK-2>; SYS-BRK-2 matters.\n",
    )
    .unwrap();
    ok(&["ref", "requirements/notes.md", "SYS-BRK-2"]);
    let notes = read("requirements/notes.md");
    assert!(
        notes.starts_with("# About SYS-BRK-2\n\nSee [SYS-BRK-2 here](system/brake.md) and <https://x.org/SYS-BRK-2>; <tyr-ref "),
        "{notes}"
    );
}

/// <tyr-item id="b3f2a7c1-5d4e-4f60-9a8b-7c6d5e4f3a21" type="integrationtest">
/// A `<tyr-table>` mixes references and queries: `check` reports it without text, `--fix`
/// writes a pipe table in Markdown (the key a link, the reference left without text) and an
/// ASCII grid in a source comment, records when it does not fit `line_width`; an unknown
/// column is reported; `write_results: false` on a file type keeps its tables empty and
/// `model` shows it; the text is not in the fingerprint; `info` counts tables and `doc`
/// gives the rows, `named` where a reference names one; a value starting with `>` or quoting a tag is written as text and
/// converges; `doc --add` writes a table as prose.
/// <tyr-link type="verifies" target="ae6c8a00-bc5a-4c45-b5a0-180950d9008e"></tyr-link>
/// <tyr-link type="verifies" target="1a733861-d0f6-4399-8c09-bbd3fdc0cf65"></tyr-link>
/// <tyr-link type="verifies" target="a9821e23-943c-4fd0-ab15-6e4960161bff"></tyr-link>
/// <tyr-link type="verifies" target="319f5f52-c081-494c-9458-8eb74bd3c9f2"></tyr-link>
/// <tyr-link type="verifies" target="4a51276f-6e2a-405c-a5e0-409b21322b83"></tyr-link>
/// </tyr-item>
#[test]
fn tables_in_documents() {
    let d = example();
    let p = d.path();
    let f = "requirements/overview.md";
    let src = "src/lib.rs";
    let suspect = |p: &std::path::Path| {
        without_end_lines(tyr(p, &["review", "--list", "--format", "json"]).json())
    };
    let unchanged = suspect(p);
    write_file(
        p,
        f,
        &format!(
            "{}\n## All\n\n<tyr-table columns=\"key, title, asil\">\n<tyr-ref target=\"SW-BRK-1\"/>\n<tyr-query q='type == \"sys_req\"' sort=\"key\"/>\n</tyr-table>\n",
            read(p, f)
        ),
    );
    write_file(
        p,
        src,
        &read(p, src).replacen(
            "    /// Brake light switches on while braking,",
            "    /// Covers:\n    /// <tyr-table columns=\"key, title, status\">\n    /// <tyr-query q='type == \"sys_req\"'/>\n    /// </tyr-table>\n    /// Brake light switches on while braking,",
            1,
        ),
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "warning[stale-table]: <tyr-table> has no text; `tyr check --fix` writes its 3 rows"
        ),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("src/lib.rs:12:9: warning[stale-table]"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(j["refs"]["tables"], 3);
    assert_eq!(j["refs"]["stale_tables"], 2);
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("requirements/overview.md: rewrote the rows of 1 table"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("src/lib.rs: rewrote the rows of 1 table"),
        "{}",
        r.stdout
    );
    let table = concat!(
        "<tyr-table columns=\"key, title, asil\">\n",
        "<tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"/>\n",
        "<tyr-query q='type == \"sys_req\"' sort=\"key\"/>\n\n",
        "| Key                                                        | Title                     | Asil |\n",
        "| ---------------------------------------------------------- | ------------------------- | ---- |\n",
        "| [SW-BRK-1](software/brake-sw.md#pedal-to-actuator-latency) | Pedal to actuator latency | D    |\n",
        "| [SYS-BRK-1](system/brake.md#brake-on-pedal-press)          | Brake on pedal press      | D    |\n",
        "| [SYS-BRK-2](system/brake.md#brake-light)                   | Brake light               | B    |\n\n",
        "</tyr-table>",
    );
    assert!(read(p, f).contains(table), "{}", read(p, f));
    let grid = concat!(
        "    /// <tyr-query q='type == \"sys_req\"'></tyr-query>\n",
        "    ///\n",
        "    /// ```text\n",
        "    /// Key        Title                 Status\n",
        "    /// ---------  --------------------  --------\n",
        "    /// SYS-BRK-1  Brake on pedal press  approved\n",
        "    /// SYS-BRK-2  Brake light           review\n",
        "    /// ```\n",
        "    ///\n",
        "    /// </tyr-table>",
    );
    assert!(read(p, src).contains(grid), "{}", read(p, src));
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
    // The rows tyr wrote do not make links suspect.
    assert_eq!(suspect(p)["items"], unchanged["items"]);

    // The rows, as `doc` gives them.
    let j = tyr(p, &["doc", f, "--outline", "--format", "json"]).json();
    let t = j["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|x| x.get("table"))
        .next_back()
        .unwrap()
        .clone();
    assert_eq!(t["columns"], serde_json::json!(["key", "title", "asil"]));
    assert_eq!(t["rows"][2]["item"]["item"], "SYS-BRK-2");
    // The row a reference names is marked: removing the table takes that reference along.
    assert_eq!(t["rows"][0]["named"], true);
    assert_eq!(t["written"], 1);
    // What its query asks and finds, in the JSON and as text.
    assert_eq!(
        t["caption"],
        serde_json::json!({
            "finds": "2 items",
            "asks": "where type == \"sys_req\"",
            "more": "and 1 row by reference",
        })
    );
    let r = tyr(p, &["doc", f, "--outline"]);
    let line = "2 items · where type == \"sys_req\" · and 1 row by reference\n      Key ";
    assert!(r.stdout.contains(line), "{}", r.stdout);
    assert!(t["rows"][2].get("named").is_none());
    assert_eq!(
        t["rows"][2]["cells"],
        serde_json::json!(["SYS-BRK-2", "Brake light", "B"])
    );

    // Too wide for line_width: one record per row.
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("line_width: 40\n{m}")).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout.contains("src/lib.rs: rewrote the rows of 1 table"),
        "{}",
        r.stdout
    );
    let records = "    /// Key:    SYS-BRK-1\n    /// Title:  Brake on pedal press\n    /// Status: approved\n    /// ---\n    /// Key:    SYS-BRK-2\n";
    assert!(read(p, src).contains(records), "{}", read(p, src));
    std::fs::write(&model, &m).unwrap();

    // An unknown column.
    write_file(
        p,
        src,
        &read(p, src).replacen("key, title, status", "key, colour", 1),
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains("<tyr-table> has column 'colour', which is no field"),
        "{}",
        r.stdout
    );
    // `list --select` takes `hash`, a table does not: it would go stale.
    write_file(
        p,
        src,
        &read(p, src).replacen("key, colour", "key, hash", 1),
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains("<tyr-table> has column 'hash', which is no field"),
        "{}",
        r.stdout
    );
    write_file(
        p,
        src,
        &read(p, src).replacen("key, hash", "key, title, status", 1),
    );

    // write_results: false on Markdown files only.
    std::fs::write(
        &model,
        format!("{m}\nfiles:\n  - name: markdown\n    write_results: false\n"),
    )
    .unwrap();
    let r = tyr(p, &["model"]);
    assert!(r.stdout.contains("results not written"), "{}", r.stdout);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("requirements/overview.md:53:1: warning[stale-table]: <tyr-table> holds text, which the model keeps out of files (`write_results: false`)"),
        "{}",
        r.stdout
    );
    tyr(p, &["check", "--fix"]);
    assert!(
        read(p, f).contains("sort=\"key\"/>\n</tyr-table>"),
        "{}",
        read(p, f)
    );
    // Source files still get theirs.
    assert!(read(p, src).contains("Brake light           review"));
    assert!(tyr(p, &["check"]).stdout.contains("0 warnings"));
    std::fs::write(&model, &m).unwrap();

    // A value starting with `>`, and a title quoting a tag, read back and converge.
    write_file(
        p,
        "src/quoted.rs",
        concat!(
            "// <tyr-item id=\"0f0e0d0c-0b0a-4908-8706-050403020100\" type=\"test\">\n",
            "// > 5 bar, as `<tyr-ref target=\"SYS-BRK-1\">` says\n",
            "// </tyr-item>\n",
            "\n",
            "// <tyr-table columns=\"title, key\">\n",
            "// <tyr-query q='id.startsWith(\"0f0e0d0c\")'/>\n",
            "// </tyr-table>\n",
        ),
    );
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("src/quoted.rs: rewrote the rows of 1 table"),
        "{}{}",
        r.stdout,
        r.stderr
    );
    assert!(
        read(p, "src/quoted.rs")
            .contains("// > 5 bar, as `&lt;tyr-ref target=\"SYS-BRK-1\">` says  0f0e0d0c\n"),
        "{}",
        read(p, "src/quoted.rs")
    );
    let r = tyr(p, &["check", "src/quoted.rs"]);
    assert!(!r.stdout.contains("table"), "{}", r.stdout);

    // A table added as prose, then written by --fix.
    let r = tyr(
        p,
        &[
            "doc",
            "requirements/notes.md",
            "--add",
            "# Notes\n\n<tyr-table columns=\"key\">\n<tyr-query q='asil == \"D\"' sort=\"key\"/>\n</tyr-table>",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    tyr(p, &["check", "--fix"]);
    assert!(
        read(p, "requirements/notes.md").contains("| [SW-BRK-1]("),
        "{}",
        read(p, "requirements/notes.md")
    );
}

/// <tyr-item id="bfaf0183-43fc-4250-8569-5f4da7cf1255" type="integrationtest">
/// A table in a documentation comment (`///`, `/**`) written without a text fence is
/// stale; `--fix` writes its rows in one, padded by blank comment lines, and check is then
/// clean. A plain `//` comment keeps its rows without a fence.
/// <tyr-link type="verifies" target="27c84702-11f0-4064-bc5c-9b90967a6a21"></tyr-link>
/// </tyr-item>
#[test]
fn tables_in_documentation_comments() {
    let d = example();
    let p = d.path();
    let item = |id: &str, m: &str, c: &str| {
        format!(
            concat!(
                "{m}<tyr-item id=\"{id}\" type=\"test\">\n",
                "{m}Shows the system requirements.\n",
                "{m}<tyr-table columns=\"key\">\n",
                "{m}<tyr-query q='type == \"sys_req\"'/>\n",
                "{m}</tyr-table>\n",
                "{m}<tyr-link type=\"verifies\" target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\"/>\n",
                "{m}</tyr-item>\n{c}",
            ),
            id = id,
            m = m,
            c = c,
        )
    };
    write_file(
        p,
        "src/doc.rs",
        &item(
            "bfaf0183-0000-4000-8000-000000000001",
            "/// ",
            "fn a() {}\n",
        ),
    );
    write_file(
        p,
        "src/doc.cpp",
        &format!(
            "/**\n{}*/\nvoid b();\n{}",
            item("bfaf0183-0000-4000-8000-000000000002", " * ", ""),
            item("bfaf0183-0000-4000-8000-000000000003", "// ", "void c();\n"),
        ),
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.stdout.matches("stale-table").count(), 3, "{}", r.stdout);
    tyr(p, &["check", "--fix"]);
    let rows = |m: &str| {
        let b = m.trim_end();
        format!(
            "{m}<tyr-query q='type == \"sys_req\"'></tyr-query>\n{b}\n{m}```text\n{m}Key\n{m}---------\n{m}SYS-BRK-1\n{m}SYS-BRK-2\n{m}```\n{b}\n{m}</tyr-table>\n"
        )
    };
    assert!(
        read(p, "src/doc.rs").contains(&rows("/// ")),
        "{}",
        read(p, "src/doc.rs")
    );
    let cpp = read(p, "src/doc.cpp");
    assert!(cpp.contains(&rows(" * ")), "{cpp}");
    assert!(
        cpp.contains(concat!(
            "// <tyr-query q='type == \"sys_req\"'/>\n",
            "// Key\n// ---------\n// SYS-BRK-1\n// SYS-BRK-2\n// </tyr-table>\n"
        )),
        "{cpp}"
    );
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("stale"), "{}", r.stdout);
    assert!(r.stdout.contains(" 0 errors"), "{}", r.stdout);
}

/// <tyr-item id="390607de-2f52-46f0-bb4e-8eb4cb24e653" type="integrationtest">
/// In a documentation comment, a link tyr adds is written paired and the user's
/// self-closing link keeps its bytes; check warns about it (`self-closing-tag`) and
/// `--fix` writes it paired, then check is clean. A plain `//` comment keeps self-closing
/// tags without a warning.
/// <tyr-link type="verifies" target="574e53ed-e40e-4856-9f02-9eca58442892"></tyr-link>
/// </tyr-item>
#[test]
fn tags_in_documentation_comments() {
    let d = example();
    let p = d.path();
    let link = "<tyr-link type=\"verifies\" target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\"/>";
    write_file(
        p,
        "src/tags.rs",
        &format!(
            concat!(
                "/// <tyr-item id=\"577ff874-df2a-4ebc-b020-68917ee601de\" type=\"test\">\n",
                "/// Checks the brakes.\n/// {link}\n/// </tyr-item>\nfn a() {{}}\n",
                "// <tyr-item id=\"577ff874-0000-4000-8000-000000000001\" type=\"test\">\n",
                "// Checks the light.\n// {link}\n// </tyr-item>\nfn b() {{}}\n",
            ),
            link = link
        ),
    );
    let r = tyr(p, &["check"]);
    assert_eq!(
        r.stdout.matches("warning[self-closing-tag]").count(),
        1,
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains("src/tags.rs:3:5: warning[self-closing-tag]"),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["link", "577ff874-d", "verifies", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, "src/tags.rs");
    assert!(text.contains(&format!("/// {link}\n")), "{text}");
    let added = text.lines().find(|l| l.contains("7712bd70")).unwrap();
    assert!(
        added.starts_with("/// <tyr-link type=\"verifies\" target=\"7712bd70-")
            && added.ends_with("\"></tyr-link>"),
        "{text}"
    );

    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("src/tags.rs: paired 1 self-closing tag in documentation comments"),
        "{}",
        r.stdout
    );
    let text = read(p, "src/tags.rs");
    assert!(
        text.contains(&format!(
            "/// {}></tyr-link>\n",
            link.trim_end_matches("/>")
        )),
        "{text}"
    );
    assert!(text.contains(&format!("// {link}\n")), "{text}");
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("self-closing-tag"), "{}", r.stdout);
    assert!(r.stdout.contains(" 0 errors"), "{}", r.stdout);
}

/// <tyr-item id="3a9b8c7d-6e5f-4a1b-9c2d-8e7f6a5b4c3d" type="integrationtest">
/// `tyr ref --query` adds a query to a list (a new one, then the last one) with its items
/// written; `--columns` makes a new table, mixing named items and a query, with its rows;
/// `--table` adds to the last table; in a source comment the table is a grid. Markdown
/// gets blank lines before a query and an item after one. A failing query, an unknown
/// column, and --sort without --query are refused before anything is written; MCP takes
/// the same arguments.
/// <tyr-link type="verifies" target="f13a314b-93b1-4286-b32b-731d138e0626"></tyr-link>
/// </tyr-item>
#[test]
fn writing_queries_and_tables() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    write_file(p, f, "# Notes\n");
    let r = tyr(
        p,
        &["ref", f, "--query", "type == \"sys_req\"", "--sort", "key"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout,
        "referred: requirements/notes.md\n  query type == \"sys_req\": 2 items\n  in a list at requirements/notes.md:5\n"
    );
    let r = tyr(p, &["ref", f, "SW-BRK-1", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        read(p, f),
        concat!(
            "# Notes\n\n<tyr-list>\n\n",
            "<tyr-query q='type == \"sys_req\"' sort=\"key\">\n\n",
            "- [SYS-BRK-1: Brake on pedal press](system/brake.md#brake-on-pedal-press)\n",
            "- [SYS-BRK-2: Brake light](system/brake.md#brake-light)\n\n",
            "</tyr-query>\n\n",
            "- <tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\">[SW-BRK-1](software/brake-sw.md#pedal-to-actuator-latency)</tyr-ref>\n\n",
            "</tyr-list>\n",
        )
    );

    // A new table of a named item and a query, then an item added to it.
    let r = tyr(
        p,
        &[
            "ref",
            f,
            "SW-BRK-1",
            "-q",
            "asil == \"B\"",
            "--columns",
            "key,asil",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("in a table at requirements/notes.md:"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["ref", f, "SYS-BRK-1", "--table", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.json()["table"], true);
    assert!(
        read(p, f).ends_with(concat!(
            "<tyr-table columns=\"key, asil\">\n",
            "<tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"/>\n",
            "<tyr-query q='asil == \"B\"'/>\n",
            "<tyr-ref target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n\n",
            "| Key                                                        | Asil |\n",
            "| ---------------------------------------------------------- | ---- |\n",
            "| [SW-BRK-1](software/brake-sw.md#pedal-to-actuator-latency) | D    |\n",
            "| [SW-BRK-2](software/brake-sw.md#brake-light-output)        | B    |\n",
            "| [SYS-BRK-2](system/brake.md#brake-light)                   | B    |\n",
            "| [SYS-BRK-1](system/brake.md#brake-on-pedal-press)          | D    |\n\n",
            "</tyr-table>\n",
        )),
        "{}",
        read(p, f)
    );

    // In a source comment: a grid.
    let r = tyr(
        p,
        &[
            "ref",
            "a40ea637",
            "-q",
            "type == \"sys_req\"",
            "--columns",
            "key,title",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, "src/lib.rs").contains(
            "    /// SYS-BRK-2  Brake light\n    /// ```\n    ///\n    /// </tyr-table>\n"
        ),
        "{}",
        read(p, "src/lib.rs")
    );
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("stale"), "{}", r.stdout);
    assert!(r.stdout.contains(" 0 errors"), "{}", r.stdout);

    // In an item that has a list, a new table goes after it; a query with `&&` is escaped.
    let b = "requirements/system/brake.md";
    assert_eq!(tyr(p, &["ref", "SYS-BRK-2", "SW-BRK-2", "--list"]).code, 0);
    let r = tyr(
        p,
        &[
            "ref",
            "SYS-BRK-2",
            "-q",
            "asil == \"B\" && type == \"sw_req\"",
            "--columns",
            "key",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, b);
    assert!(
        text.contains(concat!(
            "</tyr-list>\n\n<tyr-table columns=\"key\">\n",
            "<tyr-query q='asil == \"B\" &amp;&amp; type == \"sw_req\"'/>\n"
        )),
        "{text}"
    );

    // Appended inside a blockquote, the lines keep its `>`.
    let q = "requirements/quoted.md";
    write_file(
        p,
        q,
        concat!(
            "# Quoted\n\n> <tyr-list>\n>\n",
            "> - <tyr-ref target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\">[SW-BRK-1](software/brake-sw.md#pedal-to-actuator-latency)</tyr-ref>\n",
            ">\n> </tyr-list>\n",
        ),
    );
    let r = tyr(p, &["ref", q, "SW-BRK-2", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, q).contains("\n> - <tyr-ref target="),
        "{}",
        read(p, q)
    );
    assert!(!read(p, q).contains("\n- <tyr-ref"), "{}", read(p, q));
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("stale"), "{}", r.stdout);
    assert!(r.stdout.contains(" 0 errors"), "{}", r.stdout);

    // Refused, and nothing written.
    let before = read(p, f);
    for (args, msg) in [
        (
            vec!["ref", f, "--query", "frob(1)"],
            "the query fails: unknown variable 'frob'",
        ),
        (
            vec!["ref", f, "SW-BRK-1", "--columns", "key,colour"],
            "has column 'colour'",
        ),
        (vec!["ref", f, "SW-BRK-1", "--sort", "key"], "--query"),
    ] {
        let r = tyr(p, &args);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    assert_eq!(read(p, f), before);
}

/// <tyr-item id="5e8a1c3f-7b2d-4e96-a4f0-1c9d7b3e5a82" type="integrationtest">
/// `tyr ref --query QUERY --query-project ID` writes the query with the external
/// project's whole id, given by the id's last part, and its rows are that project's
/// items; an ID that is no external is refused naming the externals, and
/// `--query-project` without `--query` is refused, before anything is written.
/// <tyr-link type="verifies" target="3712e218-401c-4529-ab1a-1a09c6b71712"></tyr-link>
/// </tyr-item>
#[test]
fn query_over_an_external_project() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    write_file(p, f, "# Notes\n");
    let q = "type == \"customer_req\"";
    let n = tyr(
        p,
        &[
            "list",
            "--project",
            "brake-customer-reqs",
            "-q",
            q,
            "--count",
        ],
    );
    assert_eq!(n.code, 0, "{}", n.stderr);
    let n: usize = n.stdout.split_whitespace().next().unwrap().parse().unwrap();
    assert!(n > 0);
    let r = tyr(
        p,
        &[
            "ref",
            f,
            "--table",
            "-q",
            q,
            "--query-project",
            "brake-customer-reqs",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains(&format!("query {q}: {n} items")),
        "{}",
        r.stdout
    );
    let text = read(p, f);
    assert!(
        text.contains(&format!(
            "<tyr-query q='{q}' project=\"tyr/brake-customer-reqs\"/>"
        )),
        "{text}"
    );
    assert_eq!(text.matches("| [CUS-").count(), n, "{text}");
    assert!(tyr(p, &["check"]).stdout.contains(" 0 errors, 0 warnings"));
    let before = read(p, f);
    for (args, msg) in [
        (
            vec!["ref", f, "-q", q, "--query-project", "nope"],
            "'nope' is no external project of this one (externals: tyr/brake-customer-reqs)",
        ),
        (
            vec!["ref", f, "SW-BRK-1", "--query-project", "x"],
            "--query",
        ),
    ] {
        let r = tyr(p, &args);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    assert_eq!(read(p, f), before);
}

/// `j` without the items' `end_line`, which text written inside an item moves.
fn without_end_lines(mut j: Value) -> Value {
    match &mut j {
        Value::Object(m) => {
            m.remove("end_line");
            for v in m.values_mut() {
                *v = without_end_lines(v.take());
            }
        }
        Value::Array(a) => {
            for v in a.iter_mut() {
                *v = without_end_lines(v.take());
            }
        }
        _ => {}
    }
    j
}

/// <tyr-item id="c1e5a7f3-9b2d-4c8e-a6f1-3d7b9e2c5a84" type="integrationtest">
/// A table's headings follow the model's `display:`: the default reads as before, a word
/// added to `display.words` makes the table stale once, `--fix` writes the new heading and
/// converges, and the cells keep their values as written.
/// <tyr-link type="verifies" target="0ed77831-e271-41c6-8494-ac56f34c3bd1"></tyr-link>
/// </tyr-item>
#[test]
fn table_headings_follow_the_display_names() {
    let d = example();
    let p = d.path();
    let f = "requirements/overview.md";
    write_file(
        p,
        f,
        &format!(
            "{}\n## All\n\n<tyr-table columns=\"key, asil\">\n<tyr-query q='type == \"sys_req\"' sort=\"key\"/>\n</tyr-table>\n",
            read(p, f)
        ),
    );
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert!(read(p, f).contains("| Key "), "{}", read(p, f));
    assert!(read(p, f).contains("| Asil |"), "{}", read(p, f));
    let model = read(p, "tyr-model.yaml");
    write_file(
        p,
        "tyr-model.yaml",
        &format!("display: {{words: [ASIL, sys]}}\n{model}"),
    );
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("warning[stale-table]"), "{}", r.stdout);
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    let text = read(p, f);
    assert!(text.contains("| ASIL |"), "{text}");
    assert!(text.contains("| D    |"), "{text}");
    assert!(text.contains("[SYS-BRK-1]"), "{text}");
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("stale-table"), "{}", r.stdout);
}

/// <tyr-item id="eb39ea23-23a3-47c8-92bc-d1863c490d2c" type="integrationtest">
/// An empty list or table written as its tags in the middle of a text (an item's text,
/// an item in a documentation comment, a document's prose), as the web editor writes one
/// at its caret, gets its rows from `tyr check --fix FILE` where it stands: the text
/// around it unchanged, in the comment the rows in a `text` fence with the comment's
/// prefix.
/// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
/// </tyr-item>
#[test]
fn tags_written_mid_text_are_filled_where_they_stand() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r
    };
    let table =
        "<tyr-table columns=\"key, title\">\n<tyr-query q='key == \"SW-BRK-1\"'/>\n</tyr-table>";
    // An item's text in Markdown: between two paragraphs.
    let sw = "requirements/software/brake-sw.md";
    ok(&[
        "set",
        "SW-BRK-2",
        "--replace",
        "While the actuator",
        "--with",
        &format!("Lead.\n\n{table}\n\nWhile the actuator"),
    ]);
    ok(&["check", "--fix", sw]);
    let text = read(p, sw);
    let at = text.find("Lead.\n\n<tyr-table").unwrap();
    let rest = &text[at..];
    let end = rest
        .find("</tyr-table>\n\nWhile the actuator command")
        .unwrap();
    assert!(
        rest[..end].contains(
            "| [SW-BRK-1](brake-sw.md#pedal-to-actuator-latency) | Pedal to actuator latency |"
        ),
        "{text}"
    );
    // An item in a documentation comment: the comment's prefix on every line, the rows
    // in a `text` fence.
    let lib = "src/lib.rs";
    ok(&[
        "set",
        "a40ea637",
        "--replace",
        "Brake light switches on",
        "--with",
        &format!("Lead.\n\n{table}\n\nBrake light switches on"),
    ]);
    ok(&["check", "--fix", lib]);
    let code = read(p, lib);
    let from = code.find("    /// Lead.\n").unwrap();
    let to = code.find("    /// Brake light switches on").unwrap();
    let block = &code[from..to];
    assert!(block.lines().all(|l| l.starts_with("    ///")), "{block}");
    assert!(block.contains("    /// ```text\n"), "{block}");
    assert!(
        block.contains("SW-BRK-1  Pedal to actuator latency"),
        "{block}"
    );
    assert!(code.starts_with("//! Brake controller (example).\n\n/// Applies the brakes.\n"));
    // A document's prose.
    let doc = "requirements/overview.md";
    let before = read(p, doc);
    let para = "This document holds no requirement of its own.";
    ok(&[
        "doc",
        doc,
        "--replace",
        para,
        "--with",
        &format!("{para}\n\n{table}\n\nIt refers"),
    ]);
    ok(&["check", "--fix", doc]);
    let text = read(p, doc);
    let at = text.find(&format!("{para}\n\n<tyr-table")).unwrap();
    assert!(
        text[at..].contains("| [SW-BRK-1](software/brake-sw.md#pedal-to-actuator-latency) | Pedal to actuator latency |\n\n</tyr-table>\n\nIt refers"),
        "{text}"
    );
    let tail = &before[before.find("## Software requirements").unwrap()..];
    assert!(text.ends_with(tail), "{text}");
}

/// <tyr-item id="d5aeeddd-11b6-4d9f-bd7c-566a73d50081" type="integrationtest">
/// `check` reports a `<tyr-query>` that can never match as an error at its line, naming the
/// project that has the type it asks for, and `--fix` leaves its text, not writing the rows
/// it finds; `ref` refuses to write one.
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// <tyr-link type="verifies" target="6ac45fa9-55eb-469c-aa85-c1b31141df1e"></tyr-link>
/// </tyr-item>
#[test]
fn impossible_queries_in_documents() {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let p = &d.top().join("wiper-vehicle");
    write_file(
        p,
        "notes.md",
        "# Notes\n\n<tyr-list>\n\n<tyr-query q='type != \"prd_req\"'>\n\n- As written\n\n</tyr-query>\n\n</tyr-list>\n",
    );
    let before = read(p, "notes.md");
    let why = "unknown item type 'prd_req' (the model defines: veh_req, platform_scope); another project has it: project=\"tyr/wiper-platform\"";
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 1, "{}", r.stdout);
    let at =
        format!("notes.md:5:1: error[invalid-query]: <tyr-query q='type != \"prd_req\"'>: {why}");
    assert!(r.stdout.contains(&at), "{}", r.stdout);
    assert!(!r.stdout.contains("stale-query"), "{}", r.stdout);
    assert_eq!(read(p, "notes.md"), before);
    let r = tyr(p, &["ref", "VEH-1", "-q", r#"type == "prd_req""#]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains(why), "{}", r.stderr);
}

/// <tyr-item id="ec12b499-65e5-49c3-aa80-77217e146d44" type="integrationtest">
/// `tyr ref FILE --all` writes the keys typed in a file and its items as references and says how
/// many, where, which, and how many links stay reviewed; `--check` says so and writes nothing;
/// a second run finds no plain key. `--check` alone, and `--all` beside TO or `--list`, are
/// refused.
/// <tyr-link type="verifies" target="71f9e7a5-4e76-487a-b2cf-f8ca86ab2cef"></tyr-link>
/// </tyr-item>
#[test]
fn every_plain_key_of_a_file() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    let text = read(p, sys).replacen(
        "presses the brake pedal.",
        "presses the brake pedal (see SYS-BRK-2, again SYS-BRK-2).",
        1,
    );
    std::fs::write(
        p.join(sys),
        format!("{text}\nAfter SW-BRK-1, `SW-BRK-2`.\n"),
    )
    .unwrap();
    for args in [
        vec!["review", "SW-BRK-1"],
        vec!["review", "1cb97a70", "--to", "SYS-BRK-1"],
    ] {
        let r = tyr(p, &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    let before = files_under(p);
    let r = tyr(p, &["ref", sys, "--all", "--check"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let said = |checked: bool, out: &str| {
        let (head, became) = match checked {
            true => ("would refer", "would become"),
            false => ("referred", "became"),
        };
        let start = format!(
            "{head}: {sys}\n  3 keys {became} references in 1 item and the text of {sys}: SYS-BRK-2, SW-BRK-1\n"
        );
        assert!(out.starts_with(&start), "{out}");
        assert!(
            out.contains(" stay reviewed: the text means the same\n"),
            "{out}"
        );
        assert!(!out.contains("suspect"), "{out}");
        assert_eq!(out.ends_with("  nothing written\n"), checked, "{out}");
    };
    said(true, &r.stdout);
    assert_eq!(files_under(p), before);
    let r = tyr(p, &["ref", sys, "--all"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    said(false, &r.stdout);
    assert!(read(p, sys).contains("`SW-BRK-2`.\n"));
    let r = tyr(p, &["ref", sys, "--all"]);
    assert_eq!(r.stdout, format!("no plain keys: {sys}\n"));

    for args in [
        vec!["ref", sys, "--all", "SW-BRK-1"],
        vec!["ref", sys, "--all", "--list"],
        vec!["ref", sys, "SW-BRK-1", "--check"],
    ] {
        assert_eq!(tyr(p, &args).code, 2, "{args:?}");
    }
}

/// <tyr-item id="8e5ceba9-ef3f-4456-a4b3-82e1a2d6b14b" type="integrationtest">
/// A target written as commands name an item of another project, `PROJECT:KEY`, is told how a tag
/// says it: the project in its own attribute and the item's id, for a reference and a link, which
/// then are right; so is one of this project, and one whose item is not there, without an id. No
/// message sends the reader to look for a lost item. A table in an `xml tyr` block is called a table.
/// <tyr-link type="verifies" target="cea337a6-7328-431c-bf64-ebdfcdf5669f"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn a_project_written_in_a_target_is_told_its_attribute() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let id = |n: u32| format!("aaaaaaaa-0000-4000-8000-00000000000{n}");
    let fields = "    fields:\n      - {name: key, type: string, unique: true, show: true}\n";
    let lib = format!("id: x/lib\nitems:\n  - name: need\n{fields}");
    write_file(top, "lib/tyr-model.yaml", &lib);
    let need = format!(
        "<tyr-item id=\"{}\" type=\"need\" key=\"N-1\">\nStop.\n</tyr-item>\n",
        id(1)
    );
    write_file(top, "lib/n.md", &need);
    let model = format!(
        "id: x/app\nexternals:\n  - {{id: x/lib, path: ../lib}}\nitems:\n  - name: req\n{fields}links:\n  - {{name: meets, from: req, to: \"x/lib:need\"}}\n"
    );
    write_file(top, "app/tyr-model.yaml", &model);
    let p = top.join("app");
    let write = |link: &str, tags: &str| {
        let item = format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-1\">\nGo.\n<tyr-link type=\"meets\" {link}/>\n</tyr-item>\n\n",
            id(2)
        );
        write_file(&p, "r.md", &format!("{item}{tags}\n"));
        tyr(&p, &["check"]).stdout
    };
    let right = format!("target=\"{}\" project=\"x/lib\"", id(1));
    for written in ["x/lib:N-1", "lib:N-1"] {
        let target = format!("target=\"{written}\"");
        let out = write(&target, &format!("See <tyr-ref {target}/>."));
        for what in ["link 'meets' points to", "reference to"] {
            let want = format!(
                "{what} {written}: a tag names the project in an attribute of its own: write {right}"
            );
            assert!(out.contains(&want), "{want}\n{out}");
        }
        assert!(!out.contains("bring"), "{out}");
    }
    let own = format!("write target=\"{}\"\n", id(2));
    let out = write(
        &right,
        "See <tyr-ref target=\"x/app:R-1\"/>, <tyr-ref target=\"x/lib:N-9\"/>.",
    );
    assert!(out.contains(&own), "{out}");
    assert!(
        out.contains("write target=\"N-9\" project=\"x/lib\"; no item N-9 is found there"),
        "{out}"
    );
    // As told, it is right; a project the model does not list stays an item that is not here.
    let out = write(
        &right,
        &format!("See <tyr-ref {right}/>, <tyr-ref target=\"y/z:N-1\"/>."),
    );
    assert!(!out.contains("attribute of its own"), "{out}");
    assert_eq!(out.matches("error[").count(), 1, "{out}");
    assert!(
        out.contains("reference to y/z:N-1, which no item here has"),
        "{out}"
    );

    let out = write(
        &right,
        "```xml tyr\n<tyr-table columns=\"key\">\n</tyr-table>\n<tyr-list>\n</tyr-list>\n```",
    );
    for want in [
        "<tyr-table> in an ```xml tyr block, where rendered Markdown shows its rows as code",
        "<tyr-list> in an ```xml tyr block, where rendered Markdown shows its items as code",
    ] {
        assert!(out.contains(want), "{want}\n{out}");
    }
}
