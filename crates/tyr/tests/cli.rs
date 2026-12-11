mod common;

use common::*;
use serde_json::{Value, json};

/// <tyr-item id="066103ba-9924-42ab-860a-e8af9da76e55" type="integrationtest">
/// `check`, `info` and `coverage` on the example project, as text and JSON: `info` names
/// the project, gives the check's result, documents per file type, items, links, review
/// counts, external projects with the links and references into them, and coverage in
/// numbers; `coverage` (and `cov`) lists the rules, narrowed by `--rule` and `--type`,
/// refuses an unknown link name or type, and succeeds whatever the coverage.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// <tyr-link type="verifies" target="63192457-75ca-4ffd-9ff7-91138bca2a03"></tyr-link>
/// <tyr-link type="verifies" target="eea2e843-2d28-4208-836c-5250d4fcc6df"></tyr-link>
/// </tyr-item>
#[test]
fn check_info_and_coverage_on_example() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert!(
        r.stdout
            .contains("ok: 8 items, 10 links, 8 references in 7 files"),
        "{}",
        r.stdout
    );

    let s = tyr(p, &["info"]).stdout;
    assert!(s.starts_with("Project     tyr/brake-example  "), "{s}");
    assert!(s.contains(", model tyr-model.yaml\n"), "{s}");
    assert!(
        s.contains("\nCheck       ok: 0 errors, 0 warnings  (`tyr check`)\n"),
        "{s}"
    );
    assert!(
        s.contains(concat!(
            "\nDocuments   6 in 7 files scanned: 5 with items, 1 with only references, ",
            "lists or tables\n",
            "  cpp          1\n  markdown     3\n  py           1\n  rust         1\n",
        )),
        "{s}"
    );
    assert!(s.contains("\nReview      0 suspect, 0 unreviewed\n"), "{s}");
    assert!(
        s.contains("\nExternals   1  (`tyr projects`)\n  tyr/brake-customer-reqs  3 items; from here 3 links, 1 reference\n"),
        "{s}"
    );
    assert!(
        s.contains("\nCoverage    (`tyr coverage` lists the items without the link)\n"),
        "{s}"
    );
    assert!(
        s.contains("  sw_req → refines to sys_req: 2/2 (100%)\n"),
        "{s}"
    );
    assert!(!s.contains("missing:"), "{s}");

    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(j["project"]["id"], "tyr/brake-example");
    assert_eq!(j["check"], json!({"errors": 0, "warnings": 0}));
    assert_eq!(j["documents"]["by_file_type"]["markdown"], 3);
    assert_eq!(j["items_by_type"]["test"], 3);
    assert_eq!(j["externals"][0]["links"], 3);
    assert_eq!(j["coverage"][2]["total"], 4);

    // Coverage: every rule, then narrowed.
    let r = tyr(p, &["coverage"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(r.stdout.lines().count(), 4, "{}", r.stdout);
    assert!(
        r.stdout
            .ends_with("covered: 3 rules, every item has its links\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["cov", "--rule", "verifies", "--type", "sw_req"]);
    assert_eq!(
        r.stdout,
        concat!(
            "  sw_req|sys_req ← verifies from test: 2/2 (100%)\n",
            "covered: 1 rule, every item has its links\n"
        ),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["coverage", "--rule", "frob"]);
    assert_ne!(r.code, 0);
    assert!(
        r.stderr.contains("unknown link type 'frob'"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["cov", "-t", "sw_req", "--rule", "satisfies"]);
    assert_eq!(
        r.stdout,
        "No coverage rule of those link names or item types applies.\n"
    );
    // A rule without from/to applies to every type, so --type keeps it.
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(
        &model,
        m.replace(
            "  - name: relates\n    direction: down\n",
            "  - name: relates\n    direction: down\n    require_outgoing: warn\n",
        ),
    )
    .unwrap();
    let r = tyr(p, &["cov", "-t", "note", "--summary"]);
    assert!(r.stdout.starts_with("  any → relates: "), "{}", r.stdout);
    std::fs::write(&model, &m).unwrap();
    let r = tyr(p, &["coverage", "--type", "frob"]);
    assert!(
        r.stderr.contains("unknown item type 'frob'"),
        "{}",
        r.stderr
    );

    // Exit status 0 with an item missing its link.
    tyr(p, &["unlink", "SW-BRK-1", "refines", "SYS-BRK-1"]);
    let r = tyr(p, &["coverage", "--rule", "refines"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("1/2 (50%)\n    missing: SW-BRK-1 "),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.ends_with("gaps: 1 rule, 0 met; 1 missing link\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="7567d75e-1a5e-4afc-822e-6f7294a68e22" type="integrationtest">
/// From the directory of a `tyr-index.yaml`, or one under it, tyr opens the project it
/// names as `-C` that directory does: `check` and `list` answer the same, with paths
/// relative to the project root, and a path argument is found relative to the project
/// or to where tyr started, and `info` names the index (a path in the home directory with
/// `~`); without an index the error names the projects below.
/// <tyr-link type="verifies" target="fc09d6bf-0625-4dcd-ab77-bd8eb2cbf31a"></tyr-link>
/// <tyr-link type="verifies" target="eea2e843-2d28-4208-836c-5250d4fcc6df"></tyr-link>
/// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
/// </tyr-item>
#[test]
fn index_opens_the_project_below() {
    let d = example();
    let top = d.top();
    let r = tyr(top, &["check"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains(
            "Projects lie below, in brake, brake-customer-reqs: open one with `tyr -C brake \
             check`, or write tyr-index.yaml to open one from here with `tyr init --index \
             brake`"
        ),
        "{}",
        r.stderr
    );
    std::fs::write(top.join("tyr-index.yaml"), "projects:\n  - brake\n").unwrap();
    std::fs::create_dir_all(top.join("docs/notes")).unwrap();
    let here = tyr(d.path(), &["check"]);
    for dir in [top.to_path_buf(), top.join("docs/notes")] {
        let r = tyr(&dir, &["check"]);
        assert_eq!(
            (r.code, &r.stdout),
            (here.code, &here.stdout),
            "{}",
            r.stderr
        );
    }
    let r = tyr(top, &["-C", "brake", "check"]);
    assert_eq!(r.stdout, here.stdout);
    let keys = |r: Run| -> Vec<String> {
        assert_eq!(r.code, 0, "{}", r.stderr);
        let j = r.json();
        let items = j["items"].as_array().unwrap();
        items
            .iter()
            .map(|i| i["key"].as_str().unwrap().to_string())
            .collect()
    };
    let system = keys(tyr(
        d.path(),
        &["list", "requirements/system", "--format", "json"],
    ));
    assert!(!system.is_empty());
    for path in ["requirements/system", "brake/requirements/system"] {
        assert_eq!(keys(tyr(top, &["list", path, "--format", "json"])), system);
    }
    let r = tyr(top, &["list", "requirements/system", "--format", "json"]);
    assert_eq!(r.json()["items"][0]["file"], "requirements/system/brake.md");
    // info names the index; without one, nothing. Its text writes a path in the home
    // directory with `~`, as Windows' temporary directory is: the home is set here, for all.
    let home = top.parent().unwrap().display().to_string();
    let r = tyr_env(
        top,
        &["info"],
        &[("HOME", home.as_str()), ("USERPROFILE", home.as_str())],
    );
    let first = r.stdout.lines().next().unwrap();
    let (sep, name) = (
        std::path::MAIN_SEPARATOR,
        top.file_name().unwrap().to_string_lossy(),
    );
    assert!(
        first.contains(&format!("  ~{sep}{name}{sep}brake, model tyr-model.yaml, "))
            && first.ends_with(&format!(", via tyr-index.yaml (~{sep}{name})")),
        "{first}"
    );
    let j = tyr(top, &["info", "--format", "json"]).json();
    let index = top.join("tyr-index.yaml");
    assert_eq!(j["project"]["index"], index.display().to_string());
    let j = tyr(d.path(), &["info", "--format", "json"]).json();
    assert!(j["project"].get("index").is_none());
    // An index beside a model is refused.
    std::fs::write(top.join("tyr-model.yaml"), "items:\n  - name: x\n").unwrap();
    let r = tyr(top, &["check"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("both tyr-model.yaml and tyr-index.yaml"),
        "{}",
        r.stderr
    );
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

/// <tyr-item id="aedea2bb-12d3-4311-802f-82ca1ea00ca9" type="integrationtest">
/// The model is found from a subdirectory and items resolve by key.
/// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
/// <tyr-link type="verifies" target="5efaac47-d7c4-4e65-9468-01988658cfac"></tyr-link>
/// </tyr-item>
#[test]
fn finds_model_from_subdirectory() {
    let d = example();
    let r = tyr(
        &d.path().join("tests"),
        &["list", "-t", "sys_req", "--format", "json"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let keys: Vec<_> = r.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].clone())
        .collect();
    assert_eq!(keys, ["SYS-BRK-1", "SYS-BRK-2"]);
    // -C works the same way.
    let r = tyr(
        &std::env::temp_dir(),
        &[
            "-C",
            d.path().join("src").to_str().unwrap(),
            "show",
            "SYS-BRK-2",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("Brake light"));
}

/// <tyr-item id="6d6555b4-9353-4f4a-9a7b-03e00287df44" type="integrationtest">
/// A query's `text` reads as the reader sees it: a reference's target id and a link's
/// address do not match it, its key does; `data`, the text as written, matches them all.
/// `check` warns about a `<tyr-query>` looking for `<tyr-` in `text`, not in `data`.
/// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
/// </tyr-item>
#[test]
fn query_text_is_read_without_markup() {
    let d = example();
    let keys = |q: &str| -> Vec<String> {
        let r = tyr(d.path(), &["list", "-q", q, "--select", "key"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout.lines().map(str::to_string).collect()
    };
    // SW-BRK-2 refers to SYS-BRK-2 (id 90d90628…) through `../system/brake.md#brake-light`.
    let sw = |q: &str| keys(q).contains(&"SW-BRK-2".to_string());
    assert!(!sw("text.contains(\"90d90628\")"));
    assert!(!sw("text.contains(\"brake-light\")"));
    assert!(!sw("text.contains(\"tyr-ref\")"));
    assert!(sw("text.contains(\"as SYS-BRK-2 requires\")"));
    assert!(sw("data.contains(\"90d90628\")"));
    assert!(sw("data.contains(\"brake-light\")"));

    // A `<tyr-query>` looking for a tag in `text` finds nothing: check says to use `data`.
    let f = d.path().join("requirements/tags.md");
    std::fs::write(
        &f,
        "# Tags\n\n<tyr-list>\n<tyr-query q='text.contains(\"<tyr-ref\")'></tyr-query>\n</tyr-list>\n",
    )
    .unwrap();
    let r = tyr(d.path(), &["check", "requirements/tags.md"]);
    assert!(
        r.stdout.contains("warning[invalid-query]")
            && r.stdout.contains("looks for `<tyr-` in `text`")
            && r.stdout.contains("use `data`"),
        "{}",
        r.stdout
    );
    std::fs::write(
        &f,
        "# Tags\n\n<tyr-list>\n<tyr-query q='data.contains(\"<tyr-ref\")'></tyr-query>\n</tyr-list>\n",
    )
    .unwrap();
    let r = tyr(d.path(), &["check", "requirements/tags.md"]);
    assert!(!r.stdout.contains("invalid-query"), "{}", r.stdout);
}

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

/// <tyr-item id="1c0aa829-a68d-4594-a3d9-464bdf639f9c" type="integrationtest">
/// `list` with type, field and link filters and with queries.
/// <tyr-link type="verifies" target="514dd768-5f27-4bdb-8e32-e5203e941d03"></tyr-link>
/// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
/// </tyr-item>
#[test]
fn list_filters_and_queries() {
    let d = example();
    let keys = |args: &[&str]| -> Vec<String> {
        let mut a = vec!["list", "--format", "json"];
        a.extend_from_slice(args);
        let r = tyr(d.path(), &a);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                i["key"]
                    .as_str()
                    .unwrap_or(i["title"].as_str().unwrap())
                    .to_string()
            })
            .collect()
    };
    assert_eq!(keys(&["-q", "asil == \"D\""]), ["SW-BRK-1", "SYS-BRK-1"]);
    assert_eq!(keys(&["-f", "status=draft"]), ["SW-BRK-2"]);
    assert_eq!(keys(&["-t", "sw_req", "-f", "latency_ms"]), ["SW-BRK-1"]);
    assert_eq!(keys(&["-q", "latency_ms < 20.0"]), ["SW-BRK-1"]);
    assert_eq!(
        keys(&["-q", "reaches(\"SYS-BRK-1\", \"refines\")"]),
        ["SW-BRK-1"]
    );
    assert_eq!(
        keys(&["--linked-to", "SW-BRK-1", "-t", "sys_req"]),
        ["SYS-BRK-1"]
    );
    assert_eq!(
        keys(&["-q", "type == \"sw_req\" && !linked_from(\"relates\")"]),
        ["SW-BRK-2"]
    );
    let bad = tyr(d.path(), &["list", "-q", "type =="]);
    assert_eq!(bad.code, 2);
    assert!(bad.stderr.contains("invalid query"));
    let bad = tyr(d.path(), &["list", "-t", "nope"]);
    assert!(bad.stderr.contains("unknown item type 'nope'"));
}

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

/// <tyr-item id="8f98a9b5-1af0-48c7-9d7a-c8c916260093" type="integrationtest">
/// `create`, `link` and `unlink` round trip, with refused invalid requests.
/// <tyr-link type="verifies" target="af3051e2-63e0-491a-9aac-09e01caaa7e9"></tyr-link>
/// <tyr-link type="verifies" target="c7ab9d72-972f-488a-b2bc-35b118410c74"></tyr-link>
/// <tyr-link type="verifies" target="579361a5-57f4-4b55-a326-fc811e5b84f5"></tyr-link>
/// </tyr-item>
#[test]
fn create_link_unlink_round_trip() {
    let d = example();
    let p = d.path();
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "Brake release",
            "-f",
            "key=SW-BRK-3",
            "-f",
            "asil=C",
            "-l",
            "SYS-BRK-1",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let id = r.json()["id"].as_str().unwrap().to_string();
    assert!(
        read(p, "requirements/software/brake-sw.md").contains(&format!(
            "<tyr-item id=\"{id}\" type=\"sw_req\" asil=\"C\">"
        ))
    );

    // Not verified yet.
    let c = tyr(p, &["check"]);
    assert_eq!(c.code, 1);
    assert!(c.stdout.contains("missing-incoming-link"), "{}", c.stdout);

    // A test verifying it; the link type is inferred (verifies beats the catch-all relates).
    let r = tyr(
        p,
        &[
            "create",
            "test",
            "tests/test_release.py",
            "--title",
            "Release test",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let test_id = r.stdout.split_whitespace().next().unwrap().to_string();
    let r = tyr(p, &["link", &test_id, "SW-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("linked:"));
    // `verifies` is reviewed in the example: the link records SW-BRK-3 as it is.
    let release = read(p, "tests/test_release.py");
    assert!(
        release.contains(&format!(
            "# <tyr-link type=\"verifies\" target=\"{id}\" reviewed=\"sha256:"
        )),
        "{release}"
    );
    assert!(
        tyr(p, &["review", "--list", &test_id])
            .stdout
            .contains("nothing to review")
    );
    assert!(
        tyr(p, &["link", &test_id, "SW-BRK-3"])
            .stdout
            .starts_with("already linked:")
    );
    let c = tyr(p, &["check"]);
    assert_eq!(c.code, 0, "{}", c.stdout);

    // Unlink restores the file exactly.
    let before = read(p, "requirements/software/brake-sw.md");
    assert_eq!(
        tyr(p, &["link", "SW-BRK-2", "refines", "SYS-BRK-1"]).code,
        0
    );
    assert_ne!(read(p, "requirements/software/brake-sw.md"), before);
    assert_eq!(tyr(p, &["unlink", "SW-BRK-2", "SYS-BRK-1"]).code, 0);
    assert_eq!(read(p, "requirements/software/brake-sw.md"), before);

    // Refusals.
    let r = tyr(p, &["link", "SW-BRK-1", "verifies", "SYS-BRK-1"]);
    assert!(r.stderr.contains("not allowed"), "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/system/x.md",
            "-f",
            "key=SW-X-1",
            "-f",
            "asil=A",
        ],
    );
    assert!(
        r.stderr.contains("may not be in requirements/system/x.md"),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/x.md",
            "-f",
            "key=SW-BRK-1",
            "-f",
            "asil=A",
        ],
    );
    assert!(r.stderr.contains("must be unique"), "{}", r.stderr);
    let r = tyr(p, &["create", "note", "../outside.md"]);
    assert!(
        r.stderr.contains("outside the project root"),
        "{}",
        r.stderr
    );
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

/// <tyr-item id="97f005a1-42fd-49e8-8e7f-9932b6c493d0" type="integrationtest">
/// `init --index PATH` writes the index and, where PATH holds no model, the starter model
/// first, naming both; where it holds one, only the index. A path out, an existing index
/// without `--force`, a model beside it and a directory inside a project are refused,
/// and so is `init` beside an index.
/// <tyr-link type="verifies" target="ddc4291b-c8b2-4549-9795-4196bfefebf2"></tyr-link>
/// </tyr-item>
#[test]
fn init_writes_an_index() {
    let d = example();
    let top = d.top();
    let r = tyr(top, &["init", "--index", "docs/reqs", "--id", "acme/docs"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(
        top,
        &[
            "init",
            "--index",
            "docs/reqs",
            "--force",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["path"], Value::Null, "the model exists now: {j}");
    std::fs::remove_file(top.join("tyr-index.yaml")).unwrap();
    std::fs::remove_dir_all(top.join("docs")).unwrap();
    let j = tyr(
        top,
        &[
            "init",
            "--index",
            "docs/reqs",
            "--id",
            "acme/docs",
            "--format",
            "json",
        ],
    )
    .json();
    let model = top.join("docs").join("reqs").join("tyr-model.yaml");
    assert_eq!(j["path"], model.display().to_string());
    assert_eq!(j["index"], top.join("tyr-index.yaml").display().to_string());
    std::fs::remove_file(top.join("tyr-index.yaml")).unwrap();
    std::fs::remove_dir_all(top.join("docs")).unwrap();
    let r = tyr(top, &["init", "--index", "docs/reqs", "--id", "acme/docs"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout.lines().next().unwrap(),
        format!(
            "created docs/reqs/tyr-model.yaml and tyr-index.yaml in {}",
            top.display()
        )
    );
    assert!(read(top, "docs/reqs/tyr-model.yaml").contains("\nid: acme/docs\n"));
    assert!(read(top, "tyr-index.yaml").ends_with("projects:\n  - docs/reqs\n"));
    let r = tyr(top, &["info", "--format", "json"]);
    assert_eq!(r.json()["project"]["id"], "acme/docs", "{}", r.stdout);
    // A project that exists: only the index, in JSON too.
    let r = tyr(top, &["init", "--index", "brake"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("already exists (overwrite it with force)"),
        "{}",
        r.stderr
    );
    let r = tyr(top, &["init", "--index", "brake", "--force"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout.lines().next().unwrap(),
        format!(
            "created tyr-index.yaml in {}: it opens the project in brake",
            top.display()
        )
    );
    let r = tyr(
        top,
        &["init", "--index", "brake", "--force", "--format", "json"],
    );
    let j = r.json();
    assert!(j.get("path").is_none(), "{j}");
    assert_eq!(j["opens"], "brake");
    assert_eq!(j["index"], top.join("tyr-index.yaml").display().to_string());
    let r = tyr(top, &["check"]);
    assert_eq!(r.stdout, tyr(d.path(), &["check"]).stdout);
    for (args, why) in [
        (
            &["init", "--index", "../x"][..],
            "not a path below the index",
        ),
        (
            &["init"][..],
            "holds tyr-index.yaml, which opens the project in brake",
        ),
        (
            &["init", "--force"][..],
            "start a project in another directory with `tyr -C PATH init`",
        ),
    ] {
        let r = tyr(top, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains(why), "{args:?}: {}", r.stderr);
    }
    let r = tyr(d.path(), &["init", "--index", "src"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("already holds tyr-model.yaml"),
        "{}",
        r.stderr
    );
    // Inside a project an index would hide it from the directories under it.
    let r = tyr(
        &d.path().join("requirements"),
        &["init", "--index", "sub/p"],
    );
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("is inside the project at"),
        "{}",
        r.stderr
    );
    assert!(!d.path().join("requirements/tyr-index.yaml").exists());
}

/// <tyr-item id="65b21a2d-7089-427c-8601-056e46ff6b26" type="integrationtest">
/// `init` writes a model; commands without a model fail clearly.
/// <tyr-link type="verifies" target="9387e01a-25ee-47ef-a6ff-1d4d40e2fe72"></tyr-link>
/// </tyr-item>
#[test]
fn init_and_empty_project() {
    let d = tempfile::tempdir().unwrap();
    let r = tyr(d.path(), &["init"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(d.path().join("tyr-model.yaml").is_file());
    assert_eq!(tyr(d.path(), &["init"]).code, 2);
    let r = tyr(d.path(), &["check"]);
    assert_eq!(r.code, 0);
    assert!(r.stdout.contains("ok: 0 items"));
    let r = tyr(
        d.path(),
        &[
            "create",
            "sys_req",
            "reqs/system.md",
            "--title",
            "First",
            "-f",
            "key=REQ-SYS-1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(tyr(d.path(), &["check"]).code, 0);
}

/// <tyr-item id="e09b9780-c085-4073-bae1-7d2aa5f5f511" type="integrationtest">
/// `model` describes the model; a bad model is reported.
/// <tyr-link type="verifies" target="0a68948b-f4c7-4631-8b42-6d8af300eff8"></tyr-link>
/// <tyr-link type="verifies" target="d362e0fd-1fa4-4674-9b79-cce4851e5865"></tyr-link>
/// </tyr-item>
#[test]
fn model_command_and_bad_model() {
    let d = example();
    let j = tyr(d.path(), &["model", "--format", "json"]).json();
    assert_eq!(j["items"][1]["fields"][0]["regex"], "SW-[A-Z]+-\\d+");
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: a\n    files: [nope]\n",
    )
    .unwrap();
    let r = tyr(d.path(), &["check"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("unknown file type 'nope'"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="6241ff3b-42bd-435e-83c0-62d60310fc69" type="integrationtest">
/// A directory with its own model is not scanned.
/// <tyr-link type="verifies" target="46c6c6e5-a7a6-4bed-9492-d14bd6caa245"></tyr-link>
/// </tyr-item>
#[test]
fn nested_project_is_not_scanned() {
    let d = example();
    let sub = d.path().join("vendor/other");
    std::fs::create_dir_all(&sub).unwrap();
    std::fs::write(sub.join("tyr-model.yaml"), "items:\n  - name: x\n").unwrap();
    std::fs::write(
        sub.join("a.md"),
        "<tyr-item id=\"44444444-2222-4333-8444-555555555555\" type=\"x\">\nx\n</tyr-item>\n",
    )
    .unwrap();
    std::fs::write(d.path().join(".tyrignore"), "tests/\n").unwrap();
    let r = tyr(d.path(), &["check"]);
    // The nested project's item is not seen; tests/ is ignored, so requirements lose
    // their verification.
    assert!(!r.stdout.contains("unknown-item-type"), "{}", r.stdout);
    assert!(r.stdout.contains("missing-incoming-link"), "{}", r.stdout);
    let r = tyr(&sub, &["check"]);
    assert!(r.stdout.contains("ok: 1 item"), "{}", r.stdout);
}

/// <tyr-item id="9e4eb8d1-25c2-467d-85f4-146db815ce15" type="integrationtest">
/// Dynamic completion of commands, types, link types and items.
/// <tyr-link type="verifies" target="9eb86eac-40df-4597-9106-bfd00a214602"></tyr-link>
/// </tyr-item>
#[test]
fn completion() {
    let d = example();
    let p = d.path();
    assert_eq!(
        complete(p, &["tyr", "create", ""])[..4],
        ["sys_req", "sw_req", "test", "note"]
    );
    assert_eq!(
        complete(p, &["tyr", "show", "SYS"]),
        ["SYS-BRK-1", "SYS-BRK-2"]
    );
    assert_eq!(
        complete(p, &["tyr", "create", "sw_req", "-f", "asil="]),
        ["asil=QM", "asil=A", "asil=B", "asil=C", "asil=D"]
    );
    let c = complete(p, &["tyr", "link", "SW-BRK-1", ""]);
    assert!(
        c.contains(&"refines".to_string()) && !c.contains(&"verifies".to_string()),
        "{c:?}"
    );
    let c = complete(p, &["tyr", "link", "SW-BRK-1", "refines", ""]);
    assert!(
        c.contains(&"SYS-BRK-2".to_string()) && !c.contains(&"SW-BRK-2".to_string()),
        "{c:?}"
    );
    let c = complete(p, &["tyr", "unlink", "SW-BRK-1", "SYS"]);
    assert_eq!(c, ["SYS-BRK-1"]);
    let outside = tempfile::tempdir().unwrap();
    assert!(complete(outside.path(), &["tyr", "show", "S"]).is_empty());
    // The registration script names the shell function.
    let r = tyr(p, &["completions", "bash"]);
    assert!(r.stdout.contains("complete -o nospace"), "{}", r.stdout);
    for sh in ["zsh", "fish", "powershell", "elvish"] {
        assert_eq!(tyr(p, &["completions", sh]).code, 0);
    }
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

/// <tyr-item id="f68c267d-ee70-4829-90a7-51388cd06d9b" type="integrationtest">
/// `tyr schema` prints every operation with its kind and JSON Schemas, and the API version.
/// <tyr-link type="verifies" target="89ca6405-c79f-4dd0-8696-cd188ba604cf"></tyr-link>
/// </tyr-item>
#[test]
fn schema_command() {
    let d = example();
    let r = tyr(d.path(), &["schema"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["api_version"], 1);
    let ops = j["operations"].as_array().unwrap();
    assert_eq!(ops.len(), 28);
    for o in ops {
        assert_eq!(o["args"]["type"], "object", "{o}");
        assert_eq!(o["result"]["type"], "object", "{o}");
        assert!(["read", "write", "destructive"].contains(&o["kind"].as_str().unwrap()));
    }
    let j = tyr(d.path(), &["schema", "list"]).json();
    assert_eq!(j["operations"].as_array().unwrap().len(), 1);
    assert!(j["operations"][0]["args"]["properties"]["full"].is_object());
    let r = tyr(d.path(), &["schema", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown operation"), "{}", r.stderr);
}

/// <tyr-item id="1cf135b3-12a3-4f79-b117-9a09f067e83c" type="integrationtest">
/// JSON results are objects; `list --full` adds fields, text and outgoing links that match
/// `show`, without what repeats: the short id, the key among the fields; link targets come
/// with their keys.
/// <tyr-link type="verifies" target="282b3a55-8604-4b5d-ac10-b637776107a7"></tyr-link>
/// </tyr-item>
#[test]
fn list_full_matches_show() {
    let d = example();
    let plain = tyr(d.path(), &["list", "-t", "sw_req", "--format", "json"]).json();
    assert!(plain["items"][0].get("fields").is_none());
    let full = tyr(
        d.path(),
        &["list", "-t", "sw_req", "--full", "--format", "json"],
    )
    .json();
    let items = full["items"].as_array().unwrap();
    assert_eq!(items.len(), plain["items"].as_array().unwrap().len());
    for it in items {
        let key = it["key"].as_str().unwrap();
        let show = tyr(d.path(), &["show", key, "--format", "json"]).json();
        assert!(it.get("short_id").is_none(), "{it}");
        let mut fields = show["fields"].clone();
        fields.as_object_mut().unwrap().remove("key");
        assert_eq!(it["fields"], fields, "{key}");
        assert_eq!(it["data"], show["data"], "{key}");
        let out: Vec<_> = show["links_out"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| serde_json::json!({"type": l["type"], "target": l["target"], "key": l["item"]["key"]}))
            .collect();
        assert_eq!(it["links"], serde_json::Value::from(out), "{key}");
    }
    for cmd in [
        &["check"][..],
        &["info"],
        &["model"],
        &["trace", "SW-BRK-1"],
    ] {
        let mut a = cmd.to_vec();
        a.extend(["--format", "json"]);
        assert!(tyr(d.path(), &a).json().is_object(), "{cmd:?}");
    }
}

/// <tyr-item id="b075260a-883a-4f0d-9ff9-00ba7b6c058f" type="integrationtest">
/// `info` reports the load time per phase and the bytes scanned, as text and JSON.
/// <tyr-link type="verifies" target="6585ef0e-aa78-43b8-b446-bbe3e3dd481a"></tyr-link>
/// </tyr-item>
#[test]
fn info_load_time() {
    let d = example();
    let j = tyr(d.path(), &["info", "--format", "json"]).json();
    let t = &j["timing"];
    let f = |k: &str| t[k].as_f64().unwrap_or_else(|| panic!("{k} in {t}"));
    for k in ["model_ms", "scan_ms", "index_ms", "total_ms"] {
        assert!(f(k) >= 0.0, "{k}");
    }
    assert!(f("total_ms") > 0.0);
    let sum = f("model_ms") + f("scan_ms") + f("index_ms");
    assert!((sum - f("total_ms")).abs() < 0.05, "{t}");
    // Every file of a scanned type is read: Markdown, C++, Python and Rust here.
    fn size(dir: &std::path::Path) -> u64 {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .map(|p| match p.extension().and_then(|e| e.to_str()) {
                _ if p.is_dir() => size(&p),
                Some("md" | "cpp" | "py" | "rs") => std::fs::metadata(&p).unwrap().len(),
                _ => 0,
            })
            .sum()
    }
    let size = size(d.path());
    assert!(size > 0);
    assert_eq!(t["bytes_scanned"].as_u64().unwrap(), size, "{t}");
    let text = tyr(d.path(), &["info"]).stdout;
    let line = text.lines().last().unwrap();
    assert!(
        line.starts_with("Load time ") && line.contains(" ms: model "),
        "{text}"
    );
    assert!(line.contains("(7 files, "), "{line}");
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
/// a document's prose or an item's text is a warning naming `tyr ref`, or how to write one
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
                "written as plain text; it stands 2 times in SYS-BRK-1's text: write ",
                "`<tyr-ref target=\"SYS-BRK-2\"/>` in its place and run `tyr check --fix`, or set ",
                "`plain_keys: fix` to write all"
            ),
            concat!(
                "requirements/system/brake.md:16:118: warning[plain-key]: SYS-BRK-1: SYS-BRK-2 is ",
                "written as plain text; it stands 2 times in SYS-BRK-1's text: write ",
                "`<tyr-ref target=\"SYS-BRK-2\"/>` in its place and run `tyr check --fix`, or set ",
                "`plain_keys: fix` to write all"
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

/// <tyr-item id="fcbfb35d-6770-4c09-ad3a-4d2b71e2d494" type="integrationtest">
/// From a subdirectory, PATHs limit list, info, coverage and check to files and directories there
/// (globs too), while links to items elsewhere still count; the query is `-q`, and a
/// positional argument that reads like a query gets a hint.
/// <tyr-link type="verifies" target="ee4189ca-9c06-4259-a743-3780a580ef75"></tyr-link>
/// <tyr-link type="verifies" target="c1643eb7-8b15-46b6-ae18-ed1b2d884960"></tyr-link>
/// </tyr-item>
#[test]
fn paths_limit_commands() {
    let d = example();
    let sw = path(d.path(), "requirements/software");
    let keys = |dir: &std::path::Path, args: &[&str]| -> Vec<String> {
        let mut a = vec!["list", "--format", "json"];
        a.extend_from_slice(args);
        let r = tyr(dir, &a);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["key"].as_str().unwrap_or("-").to_string())
            .collect()
    };
    assert_eq!(keys(&sw, &["."]), ["SW-BRK-1", "SW-BRK-2", "-"]);
    assert_eq!(
        keys(&sw, &["brake-sw.md", "-q", "status == \"draft\""]),
        ["SW-BRK-2"]
    );
    assert_eq!(keys(&sw, &["../system"]), ["SYS-BRK-1", "SYS-BRK-2"]);
    assert_eq!(keys(&sw, &["../**/*.md"]).len(), 5);
    assert_eq!(keys(&sw, &[]).len(), 8);
    let none = tyr(&sw, &["list", "-q", "key == \"x\"", "."]);
    assert_eq!(none.stdout, "No items in requirements/software/\n");

    // Info and coverage: counts and coverage of the scope; refines to system requirements
    // count.
    let s = tyr(&sw, &["info", "."]).stdout;
    assert!(
        s.contains("\nScope       requirements/software/ (3 of 8 items)\n"),
        "{s}"
    );
    assert!(s.contains("\nItems       3\n"), "{s}");
    let c = tyr(&sw, &["coverage", "."]).stdout;
    assert!(
        c.starts_with("Scope requirements/software/ (3 of 8 items)\n"),
        "{c}"
    );
    assert!(s.contains("sw_req → refines to sys_req: 2/2 (100%)"), "{s}");
    let j = tyr(&sw, &["info", "--format", "json", "../system"]).json();
    assert_eq!(
        j["scope"]["paths"],
        serde_json::json!(["requirements/system/"])
    );
    assert_eq!(j["items"], 2);

    // Check reports only the scope's problems, and its exit code follows.
    std::fs::write(
        path(d.path(), "requirements/system/bad.md"),
        "`<tyr-item type=\"sys_req\" asil=\"A\" key=\"SYS-X-1\">`\n\nX\n\n`</tyr-item>`\n",
    )
    .unwrap();
    let r = tyr(&sw, &["check", "."]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("in requirements/software/;"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(&sw, &["check"]).code, 1);
    assert_eq!(tyr(&sw, &["check", "../system"]).code, 1);

    // Errors: missing path, outside the project, and a query given as a path.
    let r = tyr(&sw, &["list", "nope"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no file or directory 'nope'"),
        "{}",
        r.stderr
    );
    let r = tyr(&sw, &["info", "../../.."]);
    assert!(r.stderr.contains("is outside the project"), "{}", r.stderr);
    let r = tyr(&sw, &["list", "asil == \"D\""]);
    assert!(
        r.stderr
            .contains("To filter with a query, use -q 'asil == \"D\"'"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="a36dc1dd-427d-44fe-b3e3-a40e9ecd79ed" type="integrationtest">
/// With TYR_CONFIG naming a tyr-config.yml, `tyr edit` and `tyr create --edit` run the
/// configured editor with the item's file, line and column, and `tyr config` shows it.
/// <tyr-link type="verifies" target="25751a1c-737f-4248-8754-db20be3db25a"></tyr-link>
/// <tyr-link type="verifies" target="b9a83248-5b50-412d-a7bf-33bd136f1219"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn editor_from_user_config() {
    use std::os::unix::fs::PermissionsExt;
    let d = example();
    let cfg_dir = tempfile::tempdir().unwrap();
    let log = cfg_dir.path().join("args.txt");
    let script = cfg_dir.path().join("fake-editor");
    std::fs::write(
        &script,
        format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display()),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = cfg_dir.path().join("tyr-config.yml");
    std::fs::write(
        &cfg,
        format!(
            "editor:\n  command: ['{}', '{{file}}', '+{{line}}', 'c{{column}}']\n",
            script.display()
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let out = tyr_core::vcs::command_outside_repository(EXE)
            .args(args)
            .current_dir(d.path())
            .env("NO_COLOR", "1")
            .env("TYR_CONFIG", &cfg)
            .output()
            .unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    let (code, out) = run(&["edit", "SW-BRK-2"]);
    assert_eq!(code, 0, "{out}");
    let file = d.path().join("requirements/software/brake-sw.md");
    assert_eq!(
        std::fs::read_to_string(&log).unwrap(),
        format!("{} +35 c1\n", file.display())
    );
    assert!(out.contains("ok: 3 items"), "{out}");

    let (code, out) = run(&["create", "note", "notes.md", "--title", "N", "--edit"]);
    assert_eq!(code, 0, "{out}");
    let last = std::fs::read_to_string(&log).unwrap();
    assert!(
        last.ends_with(&format!("{} +2 c1\n", d.path().join("notes.md").display())),
        "{last}"
    );

    let (_, out) = run(&["config"]);
    assert!(out.contains(&format!("Config {}", cfg.display())), "{out}");
    assert!(out.contains("(from tyr-config.yml)"), "{out}");
    std::fs::remove_file(&cfg).unwrap();
    let (code, out) = run(&["config", "--init"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        std::fs::read_to_string(&cfg)
            .unwrap()
            .contains("windows_paths")
    );
    assert_ne!(run(&["config", "--init"]).0, 0);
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
        r.stdout.lines().next().unwrap().ends_with("key=SW-NEW-2"),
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

/// Run git in `dir` without the user's or system's configuration or git's environment
/// (`GIT_DIR`, …); false when it fails or git is missing.
fn git(dir: &std::path::Path, args: &[&str]) -> bool {
    tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .output()
        .is_ok_and(|o| o.status.success())
}

/// Run git as [`git`] does, with author and commit date `date`.
fn git_at(dir: &std::path::Path, date: &str, args: &[&str]) -> bool {
    tyr_core::vcs::command_outside_repository("git")
        .args(["-c", "user.name=tyr", "-c", "user.email=tyr@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// <tyr-item id="6c2e9b14-8f3a-4d7e-a1b5-0e9d3c7f2a68" type="integrationtest">
/// `impact` in a project counts the changed items of its external projects, each read in
/// its own repository, and lists the items here that link to them; a change that only
/// touches fields marked `suspect: false` is listed without affecting anything downstream.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_across_projects() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (home, regs) = (top.join("home"), top.join("regs"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&regs).unwrap();
    std::fs::write(
        home.join("tyr-model.yaml"),
        "id: home\nvcs: git\nexternals:\n  - {id: acme/regs, path: ../regs}\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: complies_with, from: req, to: 'acme/regs:obligation'}\n",
    )
    .unwrap();
    std::fs::write(
        regs.join("tyr-model.yaml"),
        "id: acme/regs\nvcs: git\nitems:\n  - name: regulation\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: edition, type: string, suspect: false}\n  - name: obligation\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: part_of, from: obligation, to: regulation}\n",
    )
    .unwrap();
    let reg = "aaaaaaaa-0000-4000-8000-000000000001";
    let (c1, c2) = (
        "aaaaaaaa-0000-4000-8000-000000000002",
        "aaaaaaaa-0000-4000-8000-000000000003",
    );
    std::fs::write(
        regs.join("regs.md"),
        format!(
            "<tyr-item id=\"{reg}\" type=\"regulation\" key=\"EU-1\" edition=\"2015\">\nBraking act\n</tyr-item>\n\n\
             <tyr-item id=\"{c1}\" type=\"obligation\" key=\"EU-1-C1\">\nThe brake shall hold 18 %.\n<tyr-link type=\"part_of\" target=\"{reg}\"/>\n</tyr-item>\n\n\
             <tyr-item id=\"{c2}\" type=\"obligation\" key=\"EU-1-C2\">\nThe light shall warn.\n<tyr-link type=\"part_of\" target=\"{reg}\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("reqs.md"),
        format!(
            "<tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\nHold on a slope.\n<tyr-link type=\"complies_with\" target=\"{c1}\" project=\"acme/regs\"/>\n</tyr-item>\n\n\
             <tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000002\" type=\"req\" key=\"R-2\">\nWarn.\n<tyr-link type=\"complies_with\" target=\"{c2}\" project=\"acme/regs\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    assert!(git(&top, &["init", "-q"]));
    assert!(git(&top, &["add", "-A"]));
    assert!(git(&top, &["commit", "-q", "-m", "First"]));
    assert_eq!(
        tyr(&home, &["check"]).code,
        0,
        "{}",
        tyr(&home, &["check"]).stdout
    );

    // The amendment: one obligation's text, and the act's edition (not suspect).
    let text = read(&regs, "regs.md")
        .replace("hold 18 %", "hold 20 %")
        .replace("edition=\"2015\"", "edition=\"2026\"");
    std::fs::write(regs.join("regs.md"), text).unwrap();

    let r = tyr(&home, &["impact", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    let changed: Vec<String> = j["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            format!(
                "{} {} {} {}",
                c["change"].as_str().unwrap(),
                c["item"]["project"].as_str().unwrap_or("-"),
                c["item"]["key"].as_str().unwrap(),
                c.get("affects").is_none()
            )
        })
        .collect();
    assert_eq!(
        changed,
        [
            "modified acme/regs EU-1 false",
            "modified acme/regs EU-1-C1 true"
        ],
        "{j}"
    );
    let affected: Vec<String> = j["affected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            format!(
                "{} {} {}",
                a["item"]["key"].as_str().unwrap(),
                a["link"].as_str().unwrap(),
                a["via"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(affected, ["R-1 complies_with acme/regs:EU-1-C1"], "{j}");
    let out = tyr(&home, &["impact"]).stdout;
    assert!(
        out.contains("(affects nothing downstream)") && out.contains("[acme/regs]"),
        "{out}"
    );
    // Limited to paths of this project, the externals are left out.
    let j = tyr(&home, &["impact", "reqs.md", "--format", "json"]).json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 0, "{j}");
}

/// <tyr-item id="88a8265b-ef15-4adb-981b-92a1db685344" type="integrationtest">
/// In a git repository: `impact` lists modified, added and removed items and what lies
/// downstream of them, between the last commit and the working tree or two commits, and
/// limited to paths; `log` lists an item's commits and its uncommitted changes.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// <tyr-link type="verifies" target="b4120430-c8e9-4653-b507-1af81f6a7b01"></tyr-link>
/// </tyr-item>
#[test]
fn impact_and_log_with_git() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout
            .contains("No item changed from the last commit to the working tree."),
        "{}{}",
        r.stdout,
        r.stderr
    );

    // Change SYS-BRK-1's text, remove SW-BRK-2, add a note.
    let sys = read(p, "requirements/system/brake.md").replace(
        "when the driver presses the brake pedal",
        "within 100 ms of the driver pressing the brake pedal",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let sw = read(p, "requirements/software/brake-sw.md");
    let a = sw.find("```xml tyr\n<tyr-item id=\"53f01fb8").unwrap();
    let b = a + sw[a..].find("</tyr-item>\n```\n").unwrap() + "</tyr-item>\n```\n".len();
    std::fs::write(
        p.join("requirements/software/brake-sw.md"),
        format!("{}{}", &sw[..a], &sw[b..]),
    )
    .unwrap();
    assert_eq!(
        tyr(p, &["create", "note", "notes.md", "--title", "N"]).code,
        0
    );

    // The text names the default base as the help does, and the affected items as JSON.
    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout
            .contains("Changed from the last commit to the working tree")
            && r.stdout.contains("Affected downstream (links away)"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["impact", "--format", "json"]).json();
    let changed: Vec<(String, String)> = j["changed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let key = c["item"]["key"].as_str().or(c["item"]["title"].as_str());
            (c["change"].as_str().unwrap().into(), key.unwrap().into())
        })
        .collect();
    assert_eq!(
        changed,
        [
            ("added".into(), "N".into()),
            ("removed".into(), "SW-BRK-2".into()),
            ("modified".into(), "SYS-BRK-1".into()),
        ],
        "{j}"
    );
    let affected: Vec<String> = j["affected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| format!("{} {} {}", a["distance"], a["item"]["file"], a["via"]))
        .collect();
    assert_eq!(
        affected,
        [
            "1 \"requirements/software/brake-sw.md\" \"SYS-BRK-1\"",
            "1 \"tests/test_latency.cpp\" \"SYS-BRK-1\"",
            "1 \"tests/test_light.py\" \"SW-BRK-2\"",
        ],
        "{j}"
    );
    // Limited to a directory, from a subdirectory.
    let r = tyr(&p.join("requirements"), &["impact", "system"]);
    assert!(
        r.stdout.contains("Scope: requirements/system/"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("modified  SYS-BRK-1") && !r.stdout.contains("SW-BRK-2 "),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["log", "SYS-BRK-1"]);
    assert!(
        r.stdout.contains("uncommitted changes") && r.stdout.contains("First"),
        "{}",
        r.stdout
    );
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "Second"]));
    let j = tyr(p, &["log", "SYS-BRK-1", "--format", "json"]).json();
    let summaries: Vec<&str> = j["commits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["summary"].as_str().unwrap())
        .collect();
    assert_eq!(summaries, ["Second", "First"]);
    assert_eq!(j["uncommitted"], false);
    assert_eq!(
        tyr(p, &["log", "SYS-BRK-2", "--format", "json"]).json()["commits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Between two commits gives the same changes.
    let j = tyr(
        p,
        &[
            "impact", "--base", "HEAD~1", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 3, "{j}");
    assert_eq!(j["head"], "HEAD");
    let r = tyr(p, &["impact", "--base", "nope"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("unknown revision 'nope'"), "{}", r.stderr);
}

/// <tyr-item id="e1e92c70-0b45-4e66-8695-d3b560239064" type="integrationtest">
/// A review alone is not a change of the item: `impact` and `log` list it as reviewed,
/// affecting nothing, in text and JSON.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// </tyr-item>
#[test]
fn a_review_shows_as_reviewed() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let sw = read(p, "requirements/software/brake-sw.md").replace(
        "the brake software shall command the actuator",
        "the brake software shall command the brake actuator",
    );
    std::fs::write(p.join("requirements/software/brake-sw.md"), sw).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(p, &["review", "1cb97a70", "--to", "SW-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout.contains("  reviewed  1cb97a70")
            && r.stdout.contains("tests/test_latency.cpp:")
            && !r.stdout.contains("modified")
            && !r.stdout.contains("affects nothing"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["impact", "--format", "json"]).json();
    assert_eq!(j["changed"][0]["change"], "reviewed", "{j}");
    assert_eq!(j["changed"][0]["affects"], false, "{j}");
    assert_eq!(j["affected"], json!([]), "{j}");
    let r = tyr(p, &["log"]);
    assert!(r.stdout.contains("  reviewed  1cb97a70"), "{}", r.stdout);
}

/// <tyr-item id="c435613b-767e-446e-92c6-fadd75a7eb09" type="integrationtest">
/// `tyr diff` in a git repository: one item, paths and the whole project; the working
/// tree, one commit and two revisions; the three layouts; only some parts or fields;
/// ignoring whitespace; JSON; the exit code on request; the hint for an item with no
/// uncommitted change; an item that has been removed; refused without version control,
/// for an item of another project, and for a version given as the item (pointed to
/// `--base`).
/// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
/// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn diff_with_git() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["diff", "SYS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let file = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, file);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(p.join(file), text.replacen(from, to, 1)).unwrap();
    };

    // Nothing to compare yet.
    let r = tyr(p, &["diff"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("No item changed from"), "{}", r.stdout);
    let r = tyr(p, &["diff", "SYS-BRK-1", "--exit-code"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout
            .contains("SYS-BRK-1 has no uncommitted changes. It last changed in")
            && r.stdout.contains("First (tyr diff SYS-BRK-1 -c "),
        "{}",
        r.stdout
    );

    edit(
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    edit(
        "The brake controller shall apply the brakes when the driver presses the brake pedal.",
        "The brake controller shall apply the brakes\nwithin 100 ms of the driver pressing the brake pedal.",
    );
    assert!(git(p, &["commit", "-q", "-am", "Second"]));
    edit(
        "<tyr-link type=\"satisfies\" target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\" reviewed=\"sha256:febfa99abded34fd\"/>\n",
        "",
    );
    let text = read(p, file);
    let cut = text.find("```xml tyr\n<tyr-item id=\"90d90628").unwrap();
    std::fs::write(p.join(file), &text[..cut]).unwrap();

    // The working tree: one link gone from SYS-BRK-1, SYS-BRK-2 removed.
    let r = tyr(p, &["diff"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    assert!(out.contains("Second  →  working tree"), "{out}");
    assert!(out.contains("modified  SYS-BRK-1"), "{out}");
    assert!(out.contains("- satisfies → CUS-BRK-2"), "{out}");
    assert!(out.contains("[tyr/brake-customer-reqs]"), "{out}");
    assert!(out.contains("removed   SYS-BRK-2"), "{out}");
    assert!(
        out.contains("- asil: B") && out.contains("-### Brake light"),
        "{out}"
    );
    assert_eq!(tyr(p, &["diff", "--exit-code"]).code, 1);
    assert_eq!(tyr(p, &["diff", "SW-BRK-1", "--exit-code"]).code, 0);
    // In summary: field names and that the text changed, no values or lines.
    let r = tyr(p, &["diff", "--summary"]);
    let out = &r.stdout;
    assert!(
        out.contains("removed   SYS-BRK-2")
            && out.contains("~ asil")
            && out.contains("text changed")
            && !out.contains("- asil: B")
            && !out.contains("-### Brake light"),
        "{out}"
    );
    // Paths limit it; an item that is gone is still found.
    let r = tyr(p, &["diff", "requirements/software"]);
    assert!(r.stdout.contains("No item changed"), "{}", r.stdout);
    let r = tyr(p, &["diff", "requirements/system", "--only", "links"]);
    assert!(
        r.stdout.contains("- satisfies → CUS-BRK-2") && !r.stdout.contains("-### Brake light"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["diff", "SYS-BRK-2", "--field", "asil"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("removed   SYS-BRK-2") && r.stdout.contains("- asil: B"),
        "{}",
        r.stdout
    );
    assert!(
        !r.stdout.contains("links") && !r.stdout.contains("status"),
        "{}",
        r.stdout
    );

    // One commit, in each layout.
    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    assert!(out.contains("before ") && out.contains("Second\n"), "{out}");
    assert!(out.contains("~ status: approved → review"), "{out}");
    assert!(out.contains("@@ -1,6 +1,7 @@"), "{out}");
    assert!(
        out.contains("\n-The brake controller shall apply the brakes when the driver presses")
            && out.contains("\n+The brake controller shall apply the brakes\n+within 100 ms"),
        "{out}"
    );
    assert!(out.contains("\n ### Brake on pedal press\n"), "{out}");
    let same = tyr(
        p,
        &["diff", "SYS-BRK-1", "--base", "HEAD~1", "--head", "HEAD"],
    );
    assert!(
        same.stdout.contains("~ status: approved → review"),
        "{}",
        same.stdout
    );
    assert!(same.stdout.contains("First  →  "), "{}", same.stdout);
    // No context lines.
    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD", "-U", "0"]);
    assert!(r.stdout.contains("@@ -3,1 +3,2 @@"), "{}", r.stdout);
    assert!(
        !r.stdout.contains("\n ### Brake on pedal press"),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD", "--style", "words"]);
    assert!(
        r.stdout.contains(
            "apply the brakes\n[-when-] {+within 100 ms of+} the driver [-presses-] {+pressing+} the brake pedal."
        ),
        "{}",
        r.stdout
    );
    let r = tyr(
        p,
        &["diff", "SYS-BRK-1", "-c", "HEAD", "--style", "side-by-side"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let row = r
        .stdout
        .lines()
        .find(|l| l.contains("when the driver presses"))
        .unwrap_or_else(|| panic!("{}", r.stdout));
    let (left, right) = row.split_once(" │ ").unwrap();
    assert!(left.starts_with("- The brake controller"), "{row}");
    assert_eq!(
        right, "+ The brake controller shall apply the brakes",
        "{row}"
    );
    assert!(
        r.stdout.contains("\n  ### Brake on pedal press"),
        "{}",
        r.stdout
    );

    // A paragraph that was only wrapped differently is no change when asked.
    let wrapped = read(p, file).replace("apply the brakes\nwithin", "apply\nthe brakes within");
    std::fs::write(p.join(file), wrapped).unwrap();
    let r = tyr(p, &["diff", "SYS-BRK-1", "--only", "text"]);
    assert!(r.stdout.contains("+the brakes within"), "{}", r.stdout);
    let r = tyr(
        p,
        &["diff", "SYS-BRK-1", "--only", "text", "-w", "--exit-code"],
    );
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("SYS-BRK-1 did not change"),
        "{}",
        r.stdout
    );

    // JSON carries the same, structured.
    let j = tyr(p, &["diff", "SYS-BRK-1", "-c", "HEAD", "--format", "json"]).json();
    assert_eq!(j["vcs"], "git");
    assert_eq!(j["head"]["commit"]["summary"], "Second");
    let item = &j["items"][0];
    assert_eq!(item["change"], "modified");
    assert_eq!(item["item"]["key"], "SYS-BRK-1");
    assert_eq!(item["fields"][0]["name"], "status");
    assert_eq!(item["fields"][0]["old"], "approved");
    let lines = item["text"]["hunks"][0]["lines"].as_array().unwrap();
    assert!(
        lines
            .iter()
            .any(|l| l["op"] == "insert" && l["new_line"] == 4)
    );
    assert!(lines.iter().any(|l| l["op"] == "delete"
        && l["segments"].as_array().is_some_and(|s| !s.is_empty())));
    assert!(item["text"].get("old").is_none());

    // What cannot be compared: an external project's item without a history.
    let r = tyr(p, &["diff", "CUS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("project 'tyr/brake-customer-reqs' sets no `vcs:`"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["diff", "NOPE-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no item 'NOPE-1'") && !r.stderr.contains("is a version"),
        "{}",
        r.stderr
    );
    // A version where the item goes: pointed to --base.
    let r = tyr(p, &["diff", "HEAD~1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("; 'HEAD~1' is a version: compare with it by `tyr diff --base HEAD~1`"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["diff", "SYS-BRK-1", "--field", "nope"]);
    assert!(r.stderr.contains("no field 'nope'"), "{}", r.stderr);
    assert_ne!(tyr(p, &["diff", "-c", "HEAD", "--base", "HEAD"]).code, 0);
    assert_ne!(tyr(p, &["diff", "--only", "nope"]).code, 0);

    // A link reviewed again is shown as reviewed, not as a change of how it is written.
    assert!(git(p, &["commit", "-qam", "Third"]));
    let r = tyr(p, &["review", "SW-BRK-1", "--to", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = tyr(p, &["diff", "SW-BRK-1", "--format", "json"]).json();
    let item = &j["items"][0];
    assert_eq!(item["links"][0]["change"], "reviewed", "{j}");
    assert!(item.get("formatting_only").is_none(), "{j}");
    let r = tyr(p, &["diff", "SW-BRK-1"]);
    assert!(r.stdout.contains("(reviewed)"), "{}", r.stdout);
}

/// <tyr-item id="e83cfc72-4d0e-4de2-bda7-305e42c9bff3" type="integrationtest">
/// `tyr diff --tui` and `tyr log --tui` report what cannot be compared as an ordinary
/// error, without starting the terminal UI: no version control, an unknown revision or
/// item, also for all items with versions, and options that have no meaning there
/// (`--exit-code`, `--patch`).
/// <tyr-link type="verifies" target="1b9ae097-34d2-4877-a5f7-e55332b79d7d"></tyr-link>
/// </tyr-item>
#[test]
fn diff_tui_refusals() {
    let d = example();
    let p = d.path();
    if cfg!(not(feature = "tui")) {
        let r = tyr(p, &["diff", "SYS-BRK-1", "--tui"]);
        assert_eq!(r.code, 2);
        assert!(r.stderr.contains("without the terminal UI"), "{}", r.stderr);
        return;
    }
    for args in [&["diff", "SYS-BRK-1", "--tui"][..], &["diff", "--tui"]] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
    }
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let r = tyr(p, &["diff", "SYS-BRK-1", "-c", "nope", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown revision 'nope'"), "{}", r.stderr);
    for args in [
        &["diff", "NOPE-1", "--tui"][..],
        &["log", "NOPE-1", "--tui"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains("no item") && r.stderr.contains("'NOPE-1'"),
            "{}",
            r.stderr
        );
    }
    let r = tyr(p, &["diff", "CUS-BRK-1", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("tyr/brake-customer-reqs"), "{}", r.stderr);
    // All items with versions are compared too: an unknown one is refused.
    let r = tyr(p, &["diff", "--base", "nope", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("unknown revision 'nope'"), "{}", r.stderr);
    assert_ne!(
        tyr(p, &["diff", "SYS-BRK-1", "--tui", "--exit-code"]).code,
        0
    );
    assert_ne!(tyr(p, &["log", "--tui", "-p"]).code, 0);
}

/// <tyr-item id="cbaa37bb-5454-468a-aaf1-4572b8c902a0" type="integrationtest">
/// `--tui` on `list`, `trace`, `check`, `coverage`, `review` and `impact` refuses what its
/// view cannot honour, naming the argument, before the terminal UI starts: the shapes of
/// `list`, `--depth`/`--link`, `--fix` with the commands to run instead, `--summary`,
/// a confirming `review` with the listing command, `--head`, `--format`, `--project` of
/// `list`, a url field's value, an unknown rule, item or revision, a project without
/// version control or a reviewed link type; a build without the terminal UI refuses them.
/// <tyr-link type="verifies" target="b7492f43-1ad8-46f5-b5c5-60bacd2ca573"></tyr-link>
/// </tyr-item>
#[test]
fn command_tui_refusals() {
    let d = example();
    let p = d.path();
    let refused = |args: &[&str], says: &str| {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(r.stderr.contains(says), "{args:?}: {}", r.stderr);
    };
    if cfg!(not(feature = "tui")) {
        for args in [
            &["list", "--tui"][..],
            &["trace", "SW-BRK-1", "--tui"],
            &["check", "--tui"],
            &["coverage", "--tui"],
            &["review", "--tui"],
            &["impact", "--tui"],
        ] {
            refused(args, "without the terminal UI");
        }
        return;
    }
    for (args, says) in [
        (&["list", "--count", "--tui"][..], "'--count'"),
        (&["list", "--select", "key", "--tui"], "'--select"),
        (&["list", "--group-by", "type", "--tui"], "'--group-by"),
        (&["list", "--limit", "2", "--tui"], "'--limit"),
        (&["trace", "SW-BRK-1", "--depth", "1", "--tui"], "'--depth"),
        (
            &["trace", "SW-BRK-1", "--link", "refines", "--tui"],
            "'--link",
        ),
        (&["check", "--summary", "--tui"], "'--summary'"),
        (&["coverage", "--summary", "--tui"], "'--summary'"),
        (&["review", "--to", "SYS-BRK-1", "--tui"], "'--to"),
        (&["impact", "--head", "HEAD", "--tui"], "'--head"),
        (&["list", "--readonly"], "--tui"),
        (
            &["check", "--fix", "--tui"],
            "`tyr check --fix`, then open it with `tyr check --tui`",
        ),
        (
            &["review", "SW-BRK-1", "--tui"],
            "`tyr review --list SW-BRK-1 --tui`",
        ),
        (&["list", "--tui", "--format", "json"], "--format"),
        (&["--format", "json", "check", "--tui"], "--format"),
        (
            &["--project", "tyr/brake-customer-reqs", "list", "--tui"],
            "`tyr --project tyr/brake-customer-reqs tui`",
        ),
        (
            &["list", "-f", "standard=x", "--tui"],
            "url field 'standard'",
        ),
        (&["list", "-t", "nope", "--tui"], "unknown item type 'nope'"),
        (
            &["coverage", "--rule", "nope", "--tui"],
            "unknown link type 'nope'",
        ),
        (&["trace", "NOPE-1", "--tui"], "'NOPE-1'"),
        (&["review", "--list", "NOPE-1", "--tui"], "NOPE-1"),
        // The copy has no version control.
        (&["impact", "--tui"], "vcs: git"),
    ] {
        refused(args, says);
    }
    let w = example_without_review();
    let r = tyr(w.path(), &["review", "--tui"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("review: true"), "{}", r.stderr);
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    refused(
        &["impact", "--base", "nope", "--tui"],
        "unknown revision 'nope'",
    );
}

/// Run tyr as [`tyr_env`] does, with standard input empty and the output captured, killed
/// after `secs` seconds: `None` when it had not ended by then.
fn tyr_within(
    dir: &std::path::Path,
    args: &[&str],
    env: &[(&str, &str)],
    secs: u64,
) -> Option<Run> {
    let mut child = tyr_core::vcs::command_outside_repository(EXE)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("COMPLETE")
        .env_remove("TYR_PROJECTS")
        .env("TYR_CONFIG", dir.join(".no-user-config/tyr-config.yml"))
        .envs(env.iter().copied())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let out = child.wait_with_output().unwrap();
    Some(Run {
        code: out.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    })
}

/// <tyr-item id="d2481a7f-4ed5-487b-bc0c-ee56f98936da" type="integrationtest">
/// Without a terminal (standard input empty, output captured, as an agent or a script
/// runs it) `tyr tui`, `tyr tui --mcp` and `--tui` refuse at once with exit status 2,
/// saying standard input and output are not one and pointing to `tyr show ITEM` and
/// `tyr point`; `--mcp` registers no UI. An argument's error still comes first, also
/// with `--mcp`.
/// <tyr-link type="verifies" target="10b15aa2-0e18-495c-9585-f5551b8971ec"></tyr-link>
/// </tyr-item>
#[test]
fn tui_needs_a_terminal() {
    if cfg!(not(feature = "tui")) {
        return;
    }
    let d = example();
    let p = d.path();
    let rt = p.join(".runtime");
    let rt_s = rt.to_string_lossy().into_owned();
    let env = [("TYR_RUNTIME_DIR", rt_s.as_str())];
    let mcp = cfg!(feature = "mcp-http");
    let mut runs = vec![
        &["tui"][..],
        &["tui", "SW-BRK-1"],
        &["show", "SW-BRK-1", "--tui"],
        &["check", "--tui"],
    ];
    if mcp {
        runs.push(&["tui", "--mcp"]);
    }
    for args in runs {
        let r = tyr_within(p, args, &env, 20)
            .unwrap_or_else(|| panic!("{args:?} still runs after 20 s"));
        assert_eq!(r.code, 2, "{args:?}: {}", r.stderr);
        assert!(
            r.stderr.contains(
                "the terminal UI needs a terminal: standard input and output are not one"
            ) && r.stderr.contains(
                "An agent reads with `tyr show ITEM` and shows the user places with `tyr point`"
            ),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stdout.is_empty(), "{args:?}: {}", r.stdout);
    }
    let registered = std::fs::read_dir(&rt)
        .map(|d| {
            d.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with("ui-"))
                .count()
        })
        .unwrap_or(0);
    assert_eq!(registered, 0);
    // What the arguments ask wrongly is said first.
    let mut wrong = vec![
        (&["tui", "NOPE-1"][..], "'NOPE-1'"),
        (&["tui", "-q", "((("], "((("),
    ];
    if mcp {
        wrong.push((&["tui", "NOPE-1", "--mcp"], "'NOPE-1'"));
        wrong.push((&["tui", "--mcp", "-q", "((("], "((("));
    }
    for (args, says) in wrong {
        let r = tyr_within(p, args, &env, 20).expect("still runs");
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains(says) && !r.stderr.contains("needs a terminal"),
            "{args:?}: {}",
            r.stderr
        );
    }
}

/// <tyr-item id="a3d56dd9-93b5-484f-b488-891c05630d0b" type="integrationtest">
/// On Linux, with `script` installed: `tyr tui` on a pseudo-terminal, SIGHUP ignored,
/// stops within a few seconds once the terminal goes away (`script` killed), instead of
/// reading its ended input forever.
/// <tyr-link type="verifies" target="10b15aa2-0e18-495c-9585-f5551b8971ec"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
fn tui_stops_when_the_terminal_goes_away() {
    /// Kills what the test started when it ends, also when it fails: a process by its id.
    struct KillOnDrop(Vec<String>);

    impl Drop for KillOnDrop {
        fn drop(&mut self) {
            for pid in &self.0 {
                let _ = std::process::Command::new("kill")
                    .args(["-9", pid])
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        }
    }

    if cfg!(not(feature = "tui")) {
        return;
    }
    let has_script = std::process::Command::new("script")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !has_script {
        eprintln!("script is not installed: skipped");
        return;
    }
    let d = example();
    let p = d.path();
    let pid_file = p.join("tui.pid");
    // `script` runs it with $SHELL, which writes its own id and becomes tyr.
    let command = format!(
        "trap '' HUP; stty cols 100 rows 30; echo $$ > '{}'; exec '{EXE}' tui",
        pid_file.display()
    );
    let script = tyr_core::vcs::command_outside_repository("script")
        .args(["-qfec", &command, "/dev/null"])
        .current_dir(p)
        .env("SHELL", "/bin/sh")
        .env("NO_COLOR", "1")
        .env("TERM", "xterm-256color")
        .env_remove("COMPLETE")
        .env_remove("TYR_PROJECTS")
        .env("TYR_CONFIG", p.join(".no-user-config/tyr-config.yml"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut started = KillOnDrop(vec![script.id().to_string()]);
    let wait = |what: &str, secs: u64, done: &dyn Fn() -> bool| {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        while !done() {
            assert!(std::time::Instant::now() < deadline, "{what}");
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    };
    wait("the TUI did not start", 20, &|| {
        std::fs::read_to_string(&pid_file).is_ok_and(|s| s.ends_with('\n'))
    });
    let pid = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .to_string();
    started.0.push(pid.clone());
    // Running, and on its terminal (the process's name is tyr's).
    let comm = format!("/proc/{pid}/comm");
    wait("not tyr", 20, &|| {
        std::fs::read_to_string(&comm).is_ok_and(|c| c.trim() == "tyr")
    });
    std::thread::sleep(std::time::Duration::from_secs(1));
    let mut script = script;
    script.kill().unwrap();
    script.wait().unwrap();
    // Gone, or a zombie its new parent has not reaped yet.
    wait(
        "tyr tui still runs 10 s after its terminal went away",
        10,
        &|| {
            std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |s| {
                s.rsplit(')')
                    .next()
                    .is_some_and(|r| r.trim_start().starts_with('Z'))
            })
        },
    );
}

/// <tyr-item id="2fa0aca6-b9e1-4194-9048-5203a2eb01ca" type="integrationtest">
/// `tyr log -p`: each commit as a rule with the item's diff behind a gutter, for an item
/// and for paths; the uncommitted changes first; the diff options imply `-p` and filter
/// the commits; the layouts of `tyr diff`; JSON with the diffs; `tyr log` without `-p`
/// as before.
/// <tyr-link type="verifies" target="5dcfb12d-9802-40e9-833c-8d870dc318b7"></tyr-link>
/// </tyr-item>
#[test]
fn log_with_diffs() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let file = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, file);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(p.join(file), text.replacen(from, to, 1)).unwrap();
    };
    edit("when the driver presses", "as soon as the driver presses");
    assert!(git(p, &["commit", "-q", "-am", "Second"]));
    edit(
        r#"asil="D" status="approved""#,
        r#"asil="D" status="review""#,
    );
    assert!(git(p, &["commit", "-q", "-am", "Third"]));
    edit("as soon as the driver presses", "once the driver presses");

    // Without -p: as before.
    let plain = tyr(p, &["log", "SYS-BRK-1"]);
    let lines: Vec<&str> = plain.stdout.lines().collect();
    assert_eq!(lines.len(), 5, "{}", plain.stdout);
    assert!(lines[0].starts_with("SYS-BRK-1 "), "{}", plain.stdout);
    assert_eq!(lines[1], "  uncommitted changes");
    assert!(
        lines[2].ends_with("  Third  tyr") && lines[2].starts_with("  "),
        "{}",
        plain.stdout
    );
    assert!(!plain.stdout.contains('━') && !plain.stdout.contains('│'));

    // An item's log with diffs.
    let r = tyr(p, &["log", "SYS-BRK-1", "-p"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let out = &r.stdout;
    let rules: Vec<&str> = out.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(rules.len(), 4, "{out}");
    assert!(rules[0].starts_with("━━ uncommitted changes ━━"), "{out}");
    assert!(
        rules[1].contains("  Third  tyr ━━") && rules[1].chars().count() == 80,
        "{out}"
    );
    assert!(rules[3].contains("  First  tyr ━━"), "{out}");
    // Each rule follows an empty line, and the diff lines stand behind the gutter.
    assert!(out.contains("\n\n━━ uncommitted changes"), "{out}");
    let third = out.split("━━ ").nth(2).unwrap();
    assert!(
        third.contains("\n  modified  SYS-BRK-1 ")
            && third.contains("\n  │ fields\n  │ ~ status: approved → review\n"),
        "{third}"
    );
    assert!(!third.contains("│ text"), "{third}");
    let second = out.split("━━ ").nth(3).unwrap();
    assert!(
        second.contains("\n  │ text\n  │ @@ -1,6 +1,6 @@\n")
            && second.contains("\n  │ -The brake controller shall apply the brakes when")
            && second.contains("\n  │ +The brake controller shall apply the brakes as soon as"),
        "{second}"
    );
    assert!(
        out.split("━━ ")
            .nth(4)
            .unwrap()
            .contains("\n  added     SYS-BRK-1 "),
        "{out}"
    );
    for line in out.lines().skip(1).filter(|l| !l.is_empty()) {
        assert!(
            line.starts_with("━━ ") || line.starts_with("  │") || line.starts_with("  "),
            "{line}"
        );
    }

    // The diff options imply -p and filter the commits; -n counts those shown.
    let r = tyr(p, &["log", "SYS-BRK-1", "--field", "status"]);
    let rules: Vec<&str> = r.stdout.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(rules.len(), 2, "{}", r.stdout);
    assert!(
        rules[0].contains("  Third  ") && rules[1].contains("  First  "),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--only", "text", "-n", "2"]);
    let rules: Vec<&str> = r.stdout.lines().filter(|l| l.starts_with("━━ ")).collect();
    assert_eq!(rules.len(), 3, "{}", r.stdout);
    assert!(
        rules[0].contains("uncommitted changes") && rules[2].contains("  First  "),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--style", "words", "-n", "1"]);
    assert!(
        r.stdout.contains(
            "  │ The brake controller shall apply the brakes [-as soon as-] {+once+} the driver"
        ),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "-U", "0", "-n", "1"]);
    assert!(r.stdout.contains("│ @@ -3,1 +3,1 @@"), "{}", r.stdout);
    let r = tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "-p",
            "--style",
            "side-by-side",
            "-n",
            "1",
        ],
    );
    assert!(
        r.stdout
            .lines()
            .any(|l| l.starts_with("  │ - The brake controller") && l.contains(" │ + The brake")),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--field", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no field 'nope'"), "{}", r.stderr);

    // Paths and the whole project.
    let r = tyr(p, &["log", "requirements/system", "-p", "-n", "1"]);
    let out = &r.stdout;
    assert!(
        out.starts_with("Scope: requirements/system/\n\n━━ uncommitted changes"),
        "{out}"
    );
    assert_eq!(
        out.lines().filter(|l| l.starts_with("━━ ")).count(),
        2,
        "{out}"
    );
    assert!(out.contains("  Third  tyr ━━"), "{out}");
    let r = tyr(p, &["log", "-p"]);
    let first = r.stdout.split("━━ ").last().unwrap().to_string();
    assert!(
        first.contains("  added     SW-BRK-1 ") && first.contains("  added     SYS-BRK-2 "),
        "{first}"
    );
    assert!(first.contains("  │ + satisfies → CUS-BRK-3"), "{first}");
    let r = tyr(p, &["log", "requirements/software", "--field", "status"]);
    assert_eq!(
        r.stdout.lines().filter(|l| l.starts_with("━━ ")).count(),
        1,
        "{}",
        r.stdout
    );

    // JSON carries the diffs.
    let j = tyr(p, &["log", "SYS-BRK-1", "-p", "--format", "json"]).json();
    assert_eq!(j["working_tree_diffs"][0]["change"], "modified");
    assert_eq!(j["commits"][0]["summary"], "Third");
    assert_eq!(j["commits"][0]["diffs"][0]["fields"][0]["new"], "review");
    let j = tyr(p, &["log", "SYS-BRK-1", "--format", "json"]).json();
    assert!(j.get("working_tree_diffs").is_none());
    assert!(j["commits"][0].get("diffs").is_none());
}

/// <tyr-item id="3c77db1b-6801-4f41-8ad8-25e94536a277" type="integrationtest">
/// `tyr tui ITEM` and `tyr show ITEM --tui` report what cannot be opened as an ordinary
/// error, without starting the terminal UI: a reference to nothing, an item given twice,
/// `--tui` with `--format`, and a build without the terminal UI.
/// <tyr-link type="verifies" target="ae6375b9-1cab-4457-adfe-bed416432fce"></tyr-link>
/// </tyr-item>
#[test]
fn tui_on_item_refusals() {
    let d = example();
    let p = d.path();
    if cfg!(not(feature = "tui")) {
        for args in [&["tui", "SW-BRK-1"][..], &["show", "SW-BRK-1", "--tui"]] {
            let r = tyr(p, args);
            assert_eq!(r.code, 2, "{args:?}");
            assert!(r.stderr.contains("without the terminal UI"), "{}", r.stderr);
        }
        return;
    }
    for args in [
        &["tui", "NOPE-1"][..],
        &["tui", "--id", "NOPE-1"],
        &["show", "NOPE-1", "--tui"],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(
            r.stderr.contains("no item, file or directory 'NOPE-1'"),
            "{args:?}: {}",
            r.stderr
        );
        assert!(r.stdout.is_empty(), "{args:?}: {}", r.stdout);
    }
    let r = tyr(p, &["tui", "SW-BRK-1", "--id", "SYS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("not both"), "{}", r.stderr);
    let r = tyr(p, &["show", "SW-BRK-1", "--tui", "--format", "json"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("cannot be combined with --format"),
        "{}",
        r.stderr
    );
    // Without --tui, show is as before.
    let r = tyr(p, &["show", "SW-BRK-1"]);
    assert_eq!(r.code, 0);
    assert!(
        r.stdout.contains("Pedal to actuator latency"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="c54a9559-3102-4b88-97e3-f7dc9956d3ae" type="integrationtest">
/// The logo stands above the top-level help, for `tyr` alone, `--help` and `-h`: without
/// colour codes when piped or with `--color never`, with them for `--color always`, in
/// ASCII when the locale is not UTF-8; not above a subcommand's help, with `--version`
/// or in an error.
/// <tyr-link type="verifies" target="f07d5a75-15d9-4744-bfb8-86a2c3bcac42"></tyr-link>
/// </tyr-item>
#[test]
fn logo_above_help() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let version = env!("CARGO_PKG_VERSION");
    let utf8 = [("LC_ALL", "en_US.UTF-8")];
    let unicode =
        format!("    ╱│╲\n   ╱ │ ╲    tyr  {version}\n     │      Type Your Requirements\n\n");
    let ascii =
        format!("    /|\\\n   / | \\    tyr  {version}\n     |      Type Your Requirements\n\n");
    for args in [
        &[][..],
        &["--help"],
        &["-h"],
        &["--color", "never", "--help"],
    ] {
        let r = tyr_env(p, args, &utf8);
        // Without a command the help goes to the error stream.
        let out = if r.stdout.is_empty() {
            &r.stderr
        } else {
            &r.stdout
        };
        assert!(out.starts_with(&unicode), "{args:?}: {out}");
        assert!(!out.contains('\x1b'), "{args:?}: {out}");
        assert!(
            out.contains("Requirements management in plain text files"),
            "{out}"
        );
        assert!(out.contains("Usage: tyr"), "{out}");
    }
    for locale in ["C", "POSIX", "en_US.ISO-8859-1"] {
        let r = tyr_env(p, &["--help"], &[("LC_ALL", locale)]);
        if cfg!(unix) {
            assert!(r.stdout.starts_with(&ascii), "{locale}: {}", r.stdout);
        }
    }
    // LC_ALL wins over LANG.
    let r = tyr_env(
        p,
        &["--help"],
        &[("LC_ALL", ""), ("LC_CTYPE", ""), ("LANG", "sv_SE.utf8")],
    );
    assert!(r.stdout.starts_with(&unicode), "{}", r.stdout);

    let r = tyr_env(p, &["--color", "always", "--help"], &utf8);
    assert!(
        r.stdout.contains("\x1b[") && r.stdout.contains('╱'),
        "{}",
        r.stdout
    );
    let r = tyr_env(p, &["--color=always", "-h"], &utf8);
    assert!(r.stdout.contains("\x1b["), "{}", r.stdout);

    // Not where it would be in the way.
    for args in [&["check", "--help"][..], &["--version"], &["log", "-h"]] {
        let r = tyr_env(p, args, &utf8);
        assert_eq!(r.code, 0, "{args:?}");
        assert!(
            !r.stdout.contains('╱') && !r.stdout.contains("Type Your"),
            "{args:?}: {}",
            r.stdout
        );
    }
    let r = tyr_env(p, &["nope"], &utf8);
    assert_eq!(r.code, 2);
    assert!(!r.stderr.contains('╱'), "{}", r.stderr);
}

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
             which `replace` does not change (`tyr set SYS-BRK-1 --field standard=VALUE`)",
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

/// <tyr-item id="1adb2a19-df46-4c68-a10e-b39c8f50320a" type="integrationtest">
/// A document built with tyr alone: `doc --add` starts a new file with its title and
/// introduction, items are created in it, headings go in before items, `create --before`
/// places an item, `doc --replace` changes prose but not item text, `doc --outline` shows
/// prose and items in order (`--item-text` with each item's id and text), and `delete` removes an item but not one that is linked to.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
/// <tyr-link type="verifies" target="5a9f887f-320a-47e1-ab19-8af46625a5ef"></tyr-link>
/// <tyr-link type="verifies" target="b8b7eb2e-4dae-42e7-a7e1-2965cbbcc65c"></tyr-link>
/// </tyr-item>
#[test]
fn documents_with_tyr_alone() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    assert_eq!(tyr(p, &["init"]).code, 0);
    let f = "reqs/system.md";
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    ok(&[
        "doc",
        f,
        "--add",
        "# System requirements\n\nWhat the system shall do.",
    ]);
    let id = |out: String| out.split_whitespace().next().unwrap()[..8].to_string();
    let start = id(ok(&[
        "create",
        "sys_req",
        f,
        "--title",
        "Start",
        "--text",
        "It shall start.",
    ]));
    let stop = id(ok(&[
        "create",
        "sys_req",
        f,
        "--title",
        "Stop",
        "--text",
        "It shall stop.",
    ]));
    ok(&["doc", "--add", "## Stopping", "--before", &stop]);
    ok(&["doc", "--add", "## Starting", "--before", &start]);
    let power = id(ok(&[
        "create", "sys_req", "--before", &start, "--title", "Power on",
    ]));
    ok(&[
        "doc",
        f,
        "--replace",
        "shall do.",
        "--with",
        "shall do, from power on to stop.",
    ]);
    let r = tyr(
        p,
        &["doc", f, "--replace", "It shall start.", "--with", "x"],
    );
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("not in the prose"), "{}", r.stderr);

    let j = tyr(p, &["doc", f, "--outline", "--format", "json"]).json();
    let parts: Vec<String> = j["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p["text"].as_str() {
            Some(t) => t.lines().last().unwrap().to_string(),
            None => p["item"]["title"].as_str().unwrap().to_string(),
        })
        .collect();
    assert_eq!(
        parts,
        ["## Starting", "Power on", "Start", "## Stopping", "Stop"]
    );
    assert!(
        j["parts"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with("# System requirements\n\nWhat the system shall do, from power on")
    );
    assert!(j["parts"][1]["item"].get("text").is_none());
    assert!(j["parts"][1]["item"].get("id").is_none(), "{j}");
    let j = tyr(p, &["doc", f, "--outline"]);
    assert!(
        j.stdout.contains("[") && j.stdout.contains("Power on"),
        "{}",
        j.stdout
    );
    // With --item-text: the items' ids and text too, in order with the prose.
    let j = tyr(p, &["doc", f, "--item-text", "--format", "json"]).json();
    let text = j["parts"][1]["item"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("Power on"), "{j}");
    for part in j["parts"].as_array().unwrap() {
        if let Some(id) = part["item"].get("id") {
            let shown = tyr(p, &["show", id.as_str().unwrap(), "--format", "json"]).json();
            assert_eq!(shown["id"], *id, "{shown}");
        } else {
            assert!(part.get("item").is_none(), "{part}");
        }
    }
    assert!(
        tyr(p, &["doc", f, "--item-text"])
            .stdout
            .contains("Power on"),
        "text form"
    );

    // Delete: not while something links to it.
    let sw = id(ok(&[
        "create",
        "sw_req",
        "reqs/sw.md",
        "--title",
        "S",
        "-l",
        &power,
    ]));
    let r = tyr(p, &["delete", &power]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is linked from"), "{}", r.stderr);
    // Several at once, in any order: a link between them does not count. The last item of
    // a file takes the file with it.
    let out = ok(&["delete", &power, &sw]);
    assert!(out.contains("removed reqs/sw.md"), "{out}");
    assert_eq!(out.matches("deleted: ").count(), 2, "{out}");
    let text = read(p, f);
    assert!(!text.contains("Power on"), "{text}");
    assert!(text.contains("## Starting\n\n```xml tyr\n"), "{text}");
    assert!(!p.join("reqs/sw.md").exists());
    assert!(tyr(p, &["check"]).stdout.contains("ok: 2 items"));
}

/// <tyr-item id="1c8e5a3f-7b2d-4f9c-b4a6-3e0d9c2b8f75" type="integrationtest">
/// On the command line a document starts with `create --doc-title --intro --heading`, and
/// `tyr doc FILE --from` applies several prose edits at once.
/// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
/// </tyr-item>
#[test]
fn a_document_on_the_command_line() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    let r = tyr(
        p,
        &[
            "create",
            "note",
            f,
            "--title",
            "First",
            "--doc-title",
            "Notes",
            "--intro",
            "Loose ends.",
            "--heading",
            "Open",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = read(p, f);
    assert!(
        text.starts_with("# Notes\n\nLoose ends.\n\n## Open\n"),
        "{text}"
    );
    std::fs::write(p.join("edits.json"), json!([{"replace": "Loose ends.", "with": "Loose ends, kept."}, {"replace": "## Open", "with": "## Still open"}]).to_string()).unwrap();
    let r = tyr(p, &["doc", f, "--from", "edits.json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("2 edits"), "{}", r.stdout);
    let text = read(p, f);
    assert!(
        text.contains("Loose ends, kept.") && text.contains("## Still open"),
        "{text}"
    );
    assert_eq!(tyr(p, &["check"]).code, 0);
}

/// <tyr-item id="5f3b8d2e-9a1c-4e7b-8d6f-2c4a0e9b7d31" type="integrationtest">
/// `check --summary` counts the diagnostics per code and link rule with the first three and
/// the keys of the first 20 items, then how many more, keeping totals and exit status, and
/// `coverage --summary` gives coverage without the uncovered items.
/// <tyr-link type="verifies" target="ce20e746-d2fa-4c42-b096-04a33011d54e"></tyr-link>
/// </tyr-item>
#[test]
fn check_and_coverage_in_brief() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: req\n  - name: test\nlinks:\n  - {name: verifies, from: test, to: req, require_incoming: warn}\n  - {name: implements, from: test, to: req, require_incoming: warn}\n",
    )
    .unwrap();
    let mut text = String::new();
    for n in 1..=25 {
        text.push_str(&format!(
            "<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"req\">\nReq {n}\n</tyr-item>\n\n"
        ));
    }
    std::fs::write(p.join("r.md"), text).unwrap();
    let full = tyr(p, &["check", "--format", "json"]).json();
    let r = tyr(p, &["check", "--summary", "--format", "json"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["warnings"], full["warnings"]);
    assert!(j.get("diagnostics").is_none(), "{j}");
    let rules: Vec<&serde_json::Value> = j["summary"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["code"] == "missing-incoming-link")
        .collect();
    assert_eq!(rules.len(), 2, "{j}");
    let missing = rules
        .iter()
        .find(|c| c["rule"].as_str().unwrap().contains("'verifies'"))
        .unwrap();
    assert_eq!(missing["count"], 25, "{j}");
    assert_eq!(missing["examples"].as_array().unwrap().len(), 3);
    assert_eq!(missing["items"].as_array().unwrap().len(), 20, "{j}");
    assert_eq!(missing["items_more"], 5, "{j}");
    let text = tyr(p, &["check", "--summary"]).stdout;
    assert!(
        text.contains("and 22 more: 00000004, 00000005")
            && text.contains("00000014, and 5 more items (`tyr check`)")
            && text.contains("25 needs at least one incoming 'implements' link"),
        "{text}"
    );

    let j = tyr(p, &["coverage", "--summary", "--format", "json"]).json();
    assert_eq!(j["rules"][0]["total"], 25, "{j}");
    assert!(j["rules"][0].get("uncovered").is_none(), "{j}");
    let j = tyr(p, &["cov", "--format", "json"]).json();
    assert_eq!(j["rules"][0]["uncovered"].as_array().unwrap().len(), 25);
}

/// <tyr-item id="7a1c4e8f-2b6d-4c9a-b3e5-8d0f1a6c2e47" type="integrationtest">
/// `tyr model --replace … --with …` changes the model when the result is valid, `--check`
/// validates without writing, `--raw` prints the file as written, and `--from -` applies
/// several replacements in order, all or nothing.
/// <tyr-link type="verifies" target="eea5b798-13dc-4ce0-9996-c1792659452c"></tyr-link>
/// </tyr-item>
#[test]
fn change_the_model_on_the_command_line() {
    let d = example();
    let p = d.path();
    let before = read(p, "tyr-model.yaml");
    assert_eq!(tyr(p, &["model", "--raw"]).stdout, before);
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "  - name: note\n",
            "--with",
            "  - name: memo\n    files: [markdown]\n  - name: note\n",
            "--check",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("valid, not written"), "{}", r.stdout);
    assert_eq!(read(p, "tyr-model.yaml"), before);
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "  - name: note\n",
            "--with",
            "  - name: memo\n    files: [markdown]\n  - name: note\n",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "tyr-model.yaml").contains("  - name: memo\n"));
    // A written model sends the user to check the items against it.
    assert!(r.stdout.contains("`tyr check --summary`"), "{}", r.stdout);
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "  - name: memo\n    files: [markdown]\n",
            "--with",
            "  - name: memo\n    files: [nope]\n",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("unknown file type 'nope'"),
        "{}",
        r.stderr
    );
    assert_eq!(tyr(p, &["check"]).code, 0);

    // Several replacements from standard input, all or nothing; a failing one is named.
    let now = read(p, "tyr-model.yaml");
    let edits = r#"[{"replace": "  - name: memo\n", "with": "  - name: memo2\n"},
                    {"replace": "no such text", "with": "x"}]"#;
    let r = tyr_stdin(p, &["model", "--from", "-"], edits);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(r.stderr.contains("`edits` entry 2 of 2"), "{}", r.stderr);
    assert_eq!(read(p, "tyr-model.yaml"), now);
    let edits = r#"[{"replace": "  - name: memo\n", "with": "  - name: memo2\n"},
                    {"replace": "  - name: memo2\n", "with": "  - name: memo3\n"}]"#;
    let r = tyr_stdin(p, &["model", "--from", "-"], edits);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "tyr-model.yaml").contains("  - name: memo3\n"));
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

/// <tyr-item id="1111c641-abec-423e-8d70-aaf5394395da" type="integrationtest">
/// `--select` gives what a front end keeps of each item instead of `--full`: `hash` and
/// `end_line` as `--full` gives them, and `link_ids` the outgoing links with each target's
/// whole id.
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// </tyr-item>
#[test]
fn list_selects_hash_and_link_ids() {
    let d = example();
    let p = d.path();
    let q = "key == \"SW-BRK-1\"";
    let full = tyr(p, &["list", "--full", "-q", q, "--format", "json"]).json();
    let it = &full["items"][0];
    let j = tyr(
        p,
        &[
            "list",
            "--select",
            "id,hash,end_line,link_ids",
            "-q",
            q,
            "--format",
            "json",
        ],
    )
    .json();
    let row = &j["rows"][0];
    assert_eq!(row[0], it["id"]);
    assert_eq!(row[1], it["hash"]);
    assert_eq!(row[2], it["end_line"]);
    let target = it["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["type"] == "refines")
        .unwrap();
    let sys = tyr(
        p,
        &[
            "list",
            "--select",
            "id",
            "-q",
            &format!("key == \"{}\"", target["key"].as_str().unwrap()),
            "--format",
            "json",
        ],
    )
    .json();
    let want = format!("refines {}", sys["rows"][0][0].as_str().unwrap());
    assert!(row[3].as_array().unwrap().contains(&json!(want)), "{j}");
}

/// <tyr-item id="26cfe4f0-fb1d-4357-8206-3fa9df93331b" type="integrationtest">
/// `list` answers with what was asked: `--select` gives columns and one row per item (null
/// for a missing field), `--count` the number, `--group-by` counts per combination (also
/// by type), `--limit` cuts the list and says how many matched, and an unknown name is
/// refused. `key` gives an item without a key its short id.
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// <tyr-link type="verifies" target="3c7ee04c-2ee6-4c6e-836f-025198756b9c"></tyr-link>
/// </tyr-item>
#[test]
fn list_answers_sized_to_the_question() {
    let d = example();
    let p = d.path();
    let j = tyr(
        p,
        &[
            "list",
            "-t",
            "sw_req",
            "--select",
            "key,asil,latency_ms",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["columns"], json!(["key", "asil", "latency_ms"]));
    let rows = j["rows"].as_array().unwrap();
    assert_eq!(rows[0], json!(["SW-BRK-1", "D", 10.0]));
    assert!(rows.iter().any(|r| r[2].is_null()), "{j}");
    assert_eq!(j["items"].as_array().unwrap().len(), 0);
    assert!(j.get("count").is_none());
    // Outgoing links by key, as a column.
    let j = tyr(
        p,
        &[
            "list",
            "--select",
            "key,links",
            "-q",
            "key == \"SW-BRK-1\"",
            "--format",
            "json",
        ],
    )
    .json();
    assert!(
        j["rows"][0][1]
            .as_array()
            .unwrap()
            .contains(&json!("refines SYS-BRK-1")),
        "{j}"
    );
    // The text as `text` in queries too, and regular expressions with matches.
    let j = tyr(
        p,
        &[
            "list",
            "-q",
            "text.matches(\"(?i)BRAKE\")",
            "--count",
            "--format",
            "json",
        ],
    )
    .json();
    assert!(j["count"].as_u64().unwrap() > 0, "{j}");
    let r = tyr(p, &["list", "-q", "txt == \"x\""]);
    assert!(
        r.stderr.contains("functions: reaches") && r.stderr.contains("matches"),
        "{}",
        r.stderr
    );

    let all = tyr(p, &["list", "--format", "json"]).json()["items"]
        .as_array()
        .unwrap()
        .len();
    let j = tyr(p, &["list", "--count", "--format", "json"]).json();
    assert_eq!(j["count"], all);
    assert_eq!(
        tyr(p, &["list", "--count"]).stdout,
        format!("{all} items\n")
    );

    let j = tyr(p, &["list", "--group-by", "type", "--format", "json"]).json();
    let groups = j["groups"].as_array().unwrap();
    let sum: u64 = groups.iter().map(|g| g["count"].as_u64().unwrap()).sum();
    assert_eq!(sum as usize, all);
    assert!(
        groups
            .windows(2)
            .all(|w| w[0]["count"].as_u64() >= w[1]["count"].as_u64())
    );
    let j = tyr(
        p,
        &[
            "list",
            "-t",
            "sw_req",
            "--group-by",
            "asil",
            "--format",
            "json",
        ],
    )
    .json();
    assert!(j["groups"][0]["values"].get("asil").is_some(), "{j}");

    let j = tyr(p, &["list", "--limit", "2", "--format", "json"]).json();
    assert_eq!(j["items"].as_array().unwrap().len(), 2);
    assert_eq!(j["count"], all);
    assert!(
        tyr(p, &["list", "--limit", "2"])
            .stdout
            .contains(&format!("2 of {all} items"))
    );

    let r = tyr(
        p,
        &["list", "-q", r#"type == "note""#, "--select", "key,title"],
    );
    assert!(
        r.stdout.contains("224333b9\tSensor filtering"),
        "{}",
        r.stdout
    );

    let r = tyr(p, &["list", "--select", "key,colour"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("'colour' is not a field"), "{}", r.stderr);
    let r = tyr(p, &["list", "--group-by", "title"]);
    assert_eq!(r.code, 2);
}

/// <tyr-item id="4f2b9c71-0d3e-4a86-b5c2-7e1f9a3d6b58" type="integrationtest">
/// `list --offset` skips matches before `--limit` and says how many matched; `--search`
/// keeps the items whose title, key or text holds every word in any case (those with
/// every word in the title or key first), or the documents whose title or key does, with
/// the other filters.
/// <tyr-link type="verifies" target="dedc7ed9-94a7-48dd-b650-da1a4b98e3d6"></tyr-link>
/// </tyr-item>
#[test]
fn list_pages_and_words() {
    let d = example();
    let p = d.path();
    let keys = |args: &[&str]| -> Vec<String> {
        let mut a = vec!["list", "--select", "key", "--format", "json"];
        a.extend_from_slice(args);
        let j = tyr(p, &a).json();
        (j["rows"].as_array().unwrap().iter())
            .map(|r| r[0].as_str().unwrap().to_string())
            .collect()
    };
    let all = keys(&[]);
    assert_eq!(keys(&["--offset", "2", "--limit", "3"]), all[2..5]);
    assert_eq!(keys(&["--offset", "99"]), Vec::<String>::new());
    let j = tyr(p, &["list", "--offset", "1", "--format", "json"]).json();
    assert_eq!(j["count"], all.len(), "{j}");
    // Every word in the title first; then those with a word only in the text.
    assert_eq!(
        keys(&["--search", "PEDAL brake"]),
        ["SYS-BRK-1", "SW-BRK-1", "SYS-BRK-2"]
    );
    let text_only = keys(&["-s", "rationale"]);
    assert!(!text_only.is_empty());
    assert_eq!(keys(&["-s", "sw-brk-1"]), ["SW-BRK-1"]);
    assert!(keys(&["-s", "brake", "-t", "sys_req"]).len() < keys(&["-s", "brake"]).len());
    assert_eq!(keys(&["-s", "no such words"]), Vec::<String>::new());
    let r = tyr(
        p,
        &["list", "-t", "tyr-doc", "-s", "overview", "--select", "key"],
    );
    assert_eq!(r.stdout, "requirements/overview.md\n");
}

/// <tyr-item id="b83e5d14-7c2a-4f90-9e61-3d5a8c0b2f47" type="integrationtest">
/// `list --select laid` gives each item's values where its own document's layout places
/// them, as `doc` does.
/// <tyr-link type="verifies" target="f15b22e5-419f-4aaf-8e40-4f37e4f2a658"></tyr-link>
/// </tyr-item>
#[test]
fn list_gives_laid_values() {
    let d = example();
    let p = d.path();
    let j = tyr(
        p,
        &[
            "list", "-s", "SW-BRK-2", "--select", "key,laid", "--format", "json",
        ],
    )
    .json();
    let laid = &j["rows"][0][1];
    assert_eq!(laid["left"][0]["value"], "SW-BRK-2", "{j}");
    let doc = tyr(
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
    let placed = (doc["parts"].as_array().into_iter().flatten())
        .find(|part| part["item"]["item"] == "SW-BRK-2")
        .map(|part| part["item"]["placed"].clone())
        .unwrap();
    assert_eq!(&placed, laid, "{doc}");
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

/// <tyr-item id="ccae6d46-7b71-4f54-9ba0-d8342875636e" type="integrationtest">
/// `tyr` alone prints the short help on standard output and succeeds; it and `tyr --help`
/// list the commands under the headings in their order, each command once, and end with
/// examples.
/// <tyr-link type="verifies" target="2b561d14-1045-41c3-aadb-3d9b2f11f3ee"></tyr-link>
/// </tyr-item>
#[test]
fn top_level_help() {
    let d = tempfile::tempdir().unwrap();
    let headings = [
        "Start:",
        "Find and read:",
        "Your pinned items (not the project's):",
        "Check:",
        "Change:",
        "History (needs vcs: git in the model):",
        "Project:",
        "For tools:",
        "Options:",
        "Examples",
    ];
    for args in [&[][..], &["--help"], &["-h"]] {
        let r = tyr(d.path(), args);
        assert_eq!(r.code, 0, "{args:?}");
        assert!(r.stderr.is_empty(), "{args:?}: {}", r.stderr);
        let out = &r.stdout;
        let mut at = 0;
        for h in headings {
            let found = out[at..]
                .find(&format!("\n{h}"))
                .unwrap_or_else(|| panic!("{args:?}: no {h} after {at}: {out}"));
            at += found + 1;
        }
        let changes = &out[out.find("\nChange:").unwrap()..out.find("\nHistory").unwrap()];
        for c in ["create", "set", "link", "unlink", "obsolete", "edit"] {
            assert!(changes.contains(&format!("\n  {c} ")), "{c}: {changes}");
        }
        assert_eq!(out.matches("\n  tui ").count(), 1, "{out}");
        assert!(out.contains("tyr set SW-BRK-1 status=approved"), "{out}");
    }
}

/// <tyr-item id="e6a7f7f2-58ee-4528-82a1-e0e71d3cc183" type="integrationtest">
/// The README's Commands section follows `tyr --help`: the same headings in the same
/// order, every command under the heading the help puts it, and each entry starting with
/// the command's summary.
/// <tyr-link type="verifies" target="2b561d14-1045-41c3-aadb-3d9b2f11f3ee"></tyr-link>
/// </tyr-item>
#[test]
fn readme_follows_help() {
    let d = tempfile::tempdir().unwrap();
    let help = tyr(d.path(), &["-h"]).stdout;
    let readme = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../README.md"),
    )
    .unwrap();
    let start = readme.find("\n## Commands\n").expect("a Commands section");
    let end = start + readme[start..].find("\n**Paths.**").expect("its end");
    let section = &readme[start..end];
    // The help's groups: a heading line ending in ':', then "  name  summary" lines.
    let body = &help[help.find("\nUsage:").unwrap()..help.find("\nOptions:").unwrap()];
    let mut groups: Vec<(String, Vec<(String, String)>)> = Vec::new();
    for line in body.lines().skip(2) {
        if let Some(h) = line.strip_suffix(':').filter(|_| !line.starts_with(' ')) {
            groups.push((h.to_string(), Vec::new()));
        } else if let Some(rest) = line.strip_prefix("  ") {
            let (name, summary) = rest.split_once(' ').unwrap();
            groups
                .last_mut()
                .unwrap()
                .1
                .push((name.to_string(), summary.trim().to_string()));
        }
    }
    assert_eq!(groups.len(), 8, "{body}");
    let mut at = 0;
    for (heading, commands) in &groups {
        let label = format!("\n**{heading}**\n");
        let found = section[at..]
            .find(&label)
            .unwrap_or_else(|| panic!("README: no {label:?} after the previous group"));
        at += found + label.len();
        let next = section[at..].find("\n**").map_or(section.len(), |n| at + n);
        let table = &section[at..next];
        for (name, summary) in commands {
            if name == "help" {
                continue;
            }
            let row = table
                .lines()
                .find(|l| {
                    // `tyr pin` is not `tyr pins`.
                    let rest = l.strip_prefix(&format!("| `tyr {name}"));
                    rest.is_some_and(|r| r.starts_with([' ', '`']))
                })
                .unwrap_or_else(|| panic!("README: `tyr {name}` not under {heading}"));
            // The command cell ends with "` | "; the rest is what it does.
            let does = row.split_once("` | ").unwrap().1;
            assert!(
                does.starts_with(summary.trim_end_matches('.')),
                "README: `tyr {name}` should start with \"{summary}\": {does}"
            );
        }
    }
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
            "tractor-regulations"
        ]
    );
    // The Markdown specification: one requirement per feature, each refining MD-0.
    let md = root.join("markdown");
    let j = tyr(&md, &["list", "--format", "json"]).json();
    assert_eq!(j["items"].as_array().unwrap().len(), 20);
    let r = tyr(&md, &["trace", "MD-0", "--down"]);
    assert_eq!(r.stdout.matches("refines ←").count(), 19, "{}", r.stdout);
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
            .contains("  standard: ISO 26262 functional safety\n"),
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

/// <tyr-item id="1d32a701-bbee-4ed7-a41a-5de9158eed53" type="integrationtest">
/// In a git repository, `log` without an item lists the commits that changed items, newest
/// first, each with those items, after uncommitted changes; commits that change no item
/// are left out, also when they move items; paths, globs and `-n` limit it; one argument
/// that is not a path is an item.
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn project_log_with_git() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));

    // Change SYS-BRK-1's text, remove SW-BRK-2, add a note.
    let sys = read(p, "requirements/system/brake.md").replace(
        "when the driver presses the brake pedal",
        "within 100 ms of the driver pressing the brake pedal",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let sw = read(p, "requirements/software/brake-sw.md");
    let a = sw.find("```xml tyr\n<tyr-item id=\"53f01fb8").unwrap();
    let b = a + sw[a..].find("</tyr-item>\n```\n").unwrap() + "</tyr-item>\n```\n".len();
    std::fs::write(
        p.join("requirements/software/brake-sw.md"),
        format!("{}{}", &sw[..a], &sw[b..]),
    )
    .unwrap();
    assert_eq!(
        tyr(p, &["create", "note", "notes.md", "--title", "N"]).code,
        0
    );
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "Second"]));
    // Text outside every item, moving the items below it: no item changed.
    let sys = read(p, "requirements/system/brake.md").replace(
        "# System requirements: braking\n",
        "# System requirements: brakes\n\nAn introduction\nof two lines.\n",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    assert!(git(p, &["commit", "-q", "-am", "Heading"]));
    let j = tyr(
        p,
        &[
            "impact", "--base", "HEAD~1", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 0, "{j}");

    let changes = |c: &serde_json::Value| -> Vec<String> {
        c.as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let i = &c["item"];
                let name = i["key"].as_str().or(i["title"].as_str()).unwrap();
                format!("{} {name}", c["change"].as_str().unwrap())
            })
            .collect()
    };
    let j = tyr(p, &["log", "--format", "json"]).json();
    let commits = j["commits"].as_array().unwrap();
    let summaries: Vec<&str> = commits
        .iter()
        .map(|c| c["summary"].as_str().unwrap())
        .collect();
    assert_eq!(summaries, ["Second", "First"], "{j}");
    assert_eq!(
        changes(&commits[0]["changed"]),
        ["added N", "removed SW-BRK-2", "modified SYS-BRK-1"],
        "{j}"
    );
    assert!(
        changes(&commits[1]["changed"])
            .iter()
            .all(|c| c.starts_with("added ")),
        "{j}"
    );
    assert!(
        j.get("working_tree").is_none() && j.get("scope").is_none(),
        "{j}"
    );
    assert_eq!(
        tyr(p, &["log", "-n", "1", "--format", "json"]).json()["commits"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Limited to a directory, from a subdirectory, and by a glob.
    let r = tyr(&p.join("requirements"), &["log", "system"]);
    assert!(
        r.stdout.contains("Scope: requirements/system/"),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.contains("modified  SYS-BRK-1") && !r.stdout.contains("SW-BRK-2 "),
        "{}",
        r.stdout
    );
    let j = tyr(
        p,
        &["log", "requirements/**/brake-sw.md", "--format", "json"],
    )
    .json();
    assert_eq!(
        changes(&j["commits"][0]["changed"]),
        ["removed SW-BRK-2"],
        "{j}"
    );

    // Uncommitted changes come first.
    let sys = read(p, "requirements/system/brake.md").replace("100 ms", "80 ms");
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let r = tyr(p, &["log"]);
    assert!(
        r.stdout
            .starts_with("uncommitted changes\n  modified  SYS-BRK-1"),
        "{}",
        r.stdout
    );

    // One argument that is not a path is an item; the item log is unchanged.
    let j = tyr(p, &["log", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(j["item"]["key"], "SYS-BRK-1");
    assert_eq!(j["uncommitted"], true);
    assert_eq!(j["commits"].as_array().unwrap().len(), 2, "{j}");
    let r = tyr(p, &["log", "nope"]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains("no item, file or directory 'nope'"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="036b8c84-1311-4eed-acb4-a8d7a4a15254" type="integrationtest">
/// Without `vcs:` in the model, or with `vcs: git` outside a repository, `impact` and
/// `log` fail and say what to do; `init` sets `vcs: git` inside a repository only.
/// <tyr-link type="verifies" target="9ec8ab73-e917-4fb4-9e1f-05e3c0e289a9"></tyr-link>
/// <tyr-link type="verifies" target="b3159d90-1ad6-4bfe-b206-039018dfd8c8"></tyr-link>
/// </tyr-item>
#[test]
fn history_needs_version_control() {
    let d = example();
    let p = d.path();
    for args in [&["impact"][..], &["log", "SYS-BRK-1"][..], &["log"][..]] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{}", r.stderr);
        assert!(r.stderr.contains("add `vcs: git`"), "{}", r.stderr);
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let r = tyr(p, &["impact"]);
    assert!(
        r.stderr.contains("not inside a git work tree"),
        "{}",
        r.stderr
    );
    // git cannot be run at all.
    let out = tyr_core::vcs::command_outside_repository(env!("CARGO_BIN_EXE_tyr"))
        .arg("impact")
        .current_dir(p)
        .env("PATH", "")
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("cannot run git"), "{err}");
    std::fs::write(
        p.join("tyr-model.yaml"),
        read(p, "tyr-model.yaml").replace("vcs: git", "vcs: svn"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stderr
            .contains("unknown vcs 'svn'; expected one of: git, none"),
        "{}",
        r.stderr
    );

    let e = tempfile::tempdir().unwrap();
    assert_eq!(tyr(e.path(), &["init"]).code, 0);
    assert!(read(e.path(), "tyr-model.yaml").contains("\nvcs: none\n"));
    if git(e.path(), &["--version"]) {
        let e = tempfile::tempdir().unwrap();
        assert!(git(e.path(), &["init", "-q"]));
        let r = tyr(e.path(), &["init"]);
        assert!(r.stdout.contains("found a git repository"), "{}", r.stdout);
        assert!(read(e.path(), "tyr-model.yaml").contains("\nvcs: git\n"));
    }
}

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
    assert!(s.contains("verifies from test: 3/4 (75%)"), "{s}");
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
    assert!(r.stdout.contains("key=SW-BRK-3"), "{}", r.stdout);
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

/// <tyr-item id="c9f15082-fa39-4b93-b99a-d95ea1a2390a" type="integrationtest">
/// With `line_width` set, `check` reports a long opening tag, `check --fix` wraps it, and
/// `create` writes new items wrapped.
/// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
/// <tyr-link type="verifies" target="81c935ff-cacb-4019-a063-b4d5159bfa36"></tyr-link>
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

/// <tyr-item id="72a4f289-4d26-4412-a1e0-c68672eab206" type="integrationtest">
/// `tyr projects` lists the project and its externals with where each was found;
/// `projects add` records a project in the user's file or, with `--local`, in the
/// checkout's own file, which wins; a second checkout is refused without `--force`;
/// `TYR_PROJECTS` and `--project-path` win over both; `remove` deletes an entry; two
/// folders of checkouts each see their own partner.
/// <tyr-link type="verifies" target="c054fa44-96de-40b2-85ae-15a4e35d3969"></tyr-link>
/// <tyr-link type="verifies" target="f1f60819-8d63-4e7f-9f80-d5f1cdc0765b"></tyr-link>
/// </tyr-item>
#[test]
fn projects_command() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    let items = "items:\n  - name: req\n";
    let project = |dir: &std::path::Path, model: &str| {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
    };
    let a_model = format!("id: org/a\nexternals:\n  - id: org/b\n{items}");
    // Two folders of checkouts, as two agents with worktrees would have, and a main clone.
    for w in ["main", "wt1", "wt2"] {
        project(&top.join(w).join("a"), &a_model);
        project(&top.join(w).join("b"), &format!("id: org/b\n{items}"));
    }
    let cfg = top.join("cfg/tyr-config.yml");
    let cfg_s = cfg.to_str().unwrap().to_string();
    let run =
        |dir: &str, args: &[&str]| tyr_env(&top.join(dir), args, &[("TYR_CONFIG", cfg_s.as_str())]);
    let b_path = |dir: &str| -> String {
        let j = run(dir, &["projects", "--format", "json"]).json();
        j["projects"][1]["path"].as_str().unwrap_or("-").to_string()
    };
    let at = |w: &str| top.join(w).join("b").to_str().unwrap().to_string();

    // Nothing knows org/b yet.
    let r = run("main/a", &["projects"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("this project"), "{}", r.stdout);
    assert!(
        r.stdout.contains("not found") && r.stdout.contains("tyr projects add org/b PATH"),
        "{}",
        r.stdout
    );

    // Record the main clone in the user's file, from inside it.
    let r = run("main/b", &["projects", "add"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("recorded org/b"), "{}", r.stdout);
    assert!(top.join("cfg/tyr-projects.yml").is_file());
    for w in ["main", "wt1", "wt2"] {
        assert_eq!(b_path(&format!("{w}/a")), at("main"));
    }
    // Another checkout of the same id is refused there, and offered --local.
    let r = run("wt1/b", &["projects", "add"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("already recorded") && r.stderr.contains("--local"),
        "{}",
        r.stderr
    );

    // Each folder of checkouts records its own partner; that wins over the user's file.
    for w in ["wt1", "wt2"] {
        let r = run(&format!("{w}/a"), &["projects", "add", "--local", "../b"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let file = read(&top.join(w).join("a"), "tyr-projects.yml");
        assert!(file.contains("org/b: \"../b\""), "{file}");
        assert_eq!(b_path(&format!("{w}/a")), at(w));
    }
    assert_eq!(b_path("main/a"), at("main"));
    let r = run("wt1/a", &["projects"]);
    assert!(
        r.stdout.contains("tyr-projects.yml") && r.stdout.contains("0 items"),
        "{}",
        r.stdout
    );

    // An override for the run wins over both files.
    let over = format!("org/b={}", at("wt2"));
    let r = tyr_env(
        &top.join("wt1/a"),
        &["projects", "--format", "json"],
        &[
            ("TYR_CONFIG", cfg_s.as_str()),
            ("TYR_PROJECTS", over.as_str()),
        ],
    );
    assert_eq!(r.json()["projects"][1]["path"], at("wt2").as_str());
    assert_eq!(r.json()["projects"][1]["source"], "given for this run");
    let j = run(
        "wt1/a",
        &[
            "--project-path",
            &format!("org/b={}", at("main")),
            "projects",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["projects"][1]["path"], at("main").as_str());
    let r = run("wt1/a", &["--project-path", "nonsense", "projects"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("expected ID=PATH"), "{}", r.stderr);
    let j = run("wt1/a", &["--no-externals", "projects", "--format", "json"]).json();
    assert_eq!(j["projects"][1]["available"], false);

    // A wrong id for the directory, and a model without an id, are refused.
    let r = run("main/a", &["projects", "add", "org/zz", "../b"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("holds project 'org/b', not 'org/zz'"),
        "{}",
        r.stderr
    );
    project(&top.join("noid"), items);
    let r = run("noid", &["projects", "add"]);
    assert!(r.stderr.contains("has no id"), "{}", r.stderr);
    let r = run("noid", &["projects"]);
    assert!(
        r.stdout.contains("(no id)") && r.stdout.contains("Add `id:"),
        "{}",
        r.stdout
    );

    // --all shows what the files know and this project does not use; remove forgets.
    assert_eq!(run("main/a", &["projects", "add"]).code, 0);
    let r = run("noid", &["projects", "--all"]);
    assert!(
        r.stdout.contains("org/a") && r.stdout.contains("(not used here)"),
        "{}",
        r.stdout
    );
    assert_eq!(run("wt1/b", &["projects", "add", "--force"]).code, 0);
    assert_eq!(b_path("main/a"), at("wt1"));
    assert_eq!(run("main/a", &["projects", "remove", "org/b"]).code, 0);
    assert_eq!(b_path("main/a"), "-");
    assert_eq!(run("main/a", &["projects", "remove", "org/b"]).code, 2);
    assert_eq!(
        run("wt1/a", &["projects", "remove", "org/b", "--local"]).code,
        0
    );
    assert_eq!(b_path("wt1/a"), "-");

    // `tyr init` proposes the directory's name as the id.
    let fresh = top.join("New Thing");
    std::fs::create_dir(&fresh).unwrap();
    assert_eq!(tyr(&fresh, &["init"]).code, 0);
    assert!(read(&fresh, "tyr-model.yaml").contains("\nid: new-thing\n"));
    assert!(tyr(&fresh, &["model"]).stdout.contains("id: new-thing"));
}

/// <tyr-item id="4ac55f21-5236-4338-8ee6-33c9fac10697" type="integrationtest">
/// The brake example links into the customer project beside it: `check` is clean and
/// coverage counts the customer's items; `link`, `unlink` and `create --link` write and
/// remove links with the project's id, also by `PROJECT:REF`; a target deleted over there
/// is a dangling link; without the other project there is one warning, an error with
/// `--require-externals`.
/// <tyr-link type="verifies" target="41cd19df-ec94-4065-8f4c-f046727e0e6e"></tyr-link>
/// <tyr-link type="verifies" target="c0ed239b-99f7-4702-8572-be5ae4e86555"></tyr-link>
/// </tyr-item>
#[test]
fn links_into_another_project() {
    let d = example();
    let p = d.path();
    let customer = d.top().join("brake-customer-reqs");
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}{}", r.stdout, r.stderr);
    assert_eq!(tyr(&customer, &["check"]).code, 0);
    let s = tyr(p, &["info"]).stdout;
    assert!(
        s.contains("tyr/brake-customer-reqs:customer_req ← satisfies from sys_req: 3/3 (100%)"),
        "{s}"
    );

    // Remove a link: the customer requirement is no longer covered.
    let r = tyr(p, &["unlink", "SYS-BRK-2", "CUS-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!read(p, "requirements/system/brake.md").contains("bb96ba9b"));
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("[tyr/brake-customer-reqs] requirements/customer.md")
            && r.stdout.contains("CUS-BRK-3 of project 'tyr/brake-customer-reqs' needs at least one incoming 'satisfies' link"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["coverage", "--format", "json"]).json();
    assert_eq!(j["rules"][0]["covered"], 2);
    assert_eq!(j["rules"][0]["uncovered"][0]["key"], "CUS-BRK-3");
    assert_eq!(
        j["rules"][0]["uncovered"][0]["project"],
        "tyr/brake-customer-reqs"
    );

    // Link again: the link type follows from the rules, the project id is written.
    let r = tyr(
        p,
        &[
            "link",
            "SYS-BRK-2",
            "brake-customer-reqs:CUS-BRK-3",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let j = r.json();
    assert_eq!(j["link_types"][0], "satisfies");
    assert_eq!(j["to"]["project"], "tyr/brake-customer-reqs");
    assert_eq!(j["reviewed"], true, "{j}");
    assert!(
        read(p, "requirements/system/brake.md")
            .contains("<tyr-link type=\"satisfies\" target=\"bb96ba9b-")
    );
    // `satisfies` is reviewed: the link records CUS-BRK-3 as it is in its own project.
    assert!(
        read(p, "requirements/system/brake.md")
            .contains("\" project=\"tyr/brake-customer-reqs\" reviewed=\"sha256:")
    );
    assert_eq!(
        tyr(p, &["link", "SYS-BRK-2", "CUS-BRK-3", "--format", "json"]).json()["changed"],
        false
    );
    assert_eq!(tyr(p, &["check"]).code, 0);
    // The rules allow it from system requirements only.
    let r = tyr(p, &["link", "SW-BRK-1", "CUS-BRK-1"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains(
            "no link type is allowed from sw_req to tyr/brake-customer-reqs:customer_req"
        ),
        "{}",
        r.stderr
    );

    // A new item with a link into the other project.
    let r = tyr(
        p,
        &[
            "create",
            "sys_req",
            "requirements/system/brake.md",
            "--title",
            "Hold",
            "-f",
            "key=SYS-BRK-#",
            "-f",
            "asil=B",
            "-l",
            "CUS-BRK-1",
            "--format",
            "json",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let new_id = r.json()["id"].as_str().unwrap().to_string();
    let j = tyr(p, &["show", &new_id, "--format", "json"]).json();
    assert_eq!(j["links_out"][0]["item"]["key"], "CUS-BRK-1");
    assert_eq!(j["links_out"][0]["project"], "tyr/brake-customer-reqs");
    // Retire it again: nothing verifies it.
    assert_eq!(tyr(p, &["obsolete", &new_id]).code, 0);

    // The target goes away over there: a dangling link here.
    let text = read(&customer, "requirements/customer.md");
    let a = text.find("```xml tyr\n<tyr-item id=\"bb96ba9b").unwrap();
    std::fs::write(customer.join("requirements/customer.md"), &text[..a]).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("error[dangling-link]")
            && r.stdout
                .contains("in project 'tyr/brake-customer-reqs', which does not exist there"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["show", "SYS-BRK-2", "--format", "json"]).json();
    assert!(j["links_out"][0]["item"].is_null(), "{j}");
    let t = tyr(p, &["trace", "SYS-BRK-2", "--up"]).stdout;
    assert!(
        t.contains("satisfies → bb96ba9b")
            && t.contains("(not found in project tyr/brake-customer-reqs)"),
        "{t}"
    );
    // It can still be removed by its id.
    let r = tyr(
        p,
        &[
            "unlink",
            "SYS-BRK-2",
            "bb96ba9b-2b0f-4e4d-a4d0-000000000000",
        ],
    );
    assert_ne!(r.code, 0);
    let id = j["links_out"][0]["target"].as_str().unwrap().to_string();
    assert_eq!(tyr(p, &["unlink", "SYS-BRK-2", &id]).code, 0);

    // Without the other project: one warning, links not checked, still a success.
    std::fs::rename(&customer, d.top().join("moved")).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout
            .contains("tyr-model.yaml:1:1: warning[external-unavailable]")
            && r.stdout
                .contains("3 links and 1 reference into it were not checked"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("0 errors, 1 warning"), "{}", r.stdout);
    let r = tyr(p, &["check", "--require-externals"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("error[external-unavailable]"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout
            .contains("(not found in project tyr/brake-customer-reqs)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["link", "SYS-BRK-2", "brake-customer-reqs:CUS-BRK-1"]);
    assert!(r.stderr.contains("is not available"), "{}", r.stderr);
    // Found again where this run says it is.
    let moved = format!(
        "tyr/brake-customer-reqs={}",
        d.top().join("moved").display()
    );
    let r = tyr(p, &["--project-path", &moved, "check"]);
    assert!(r.stdout.contains("0 warnings"), "{}", r.stdout);
}

/// <tyr-item id="500f3421-1ce4-42d6-b19e-11ea688837e2" type="integrationtest">
/// A changed item in an external project makes the reviewed link to it suspect here:
/// `check` names the `tyr review` command, `review --list` lists the link, the command
/// clears it; the external project's own check sees nothing (it cannot see its users).
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn suspect_link_into_another_project() {
    let d = example();
    let p = d.path();
    let customer = d.top().join("brake-customer-reqs");
    let file = customer.join("requirements/customer.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let changed = text.replace("no later than 150 ms", "no later than 120 ms");
    assert_ne!(text, changed);
    std::fs::write(&file, changed).unwrap();

    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "warning[suspect-link]: SYS-BRK-1: 'satisfies' link to CUS-BRK-2 is suspect: ",
            "CUS-BRK-2 changed since the link was reviewed ",
            "(`tyr review SYS-BRK-1 --to CUS-BRK-2`)"
        )),
        "{}",
        r.stdout
    );
    assert!(tyr(&customer, &["check"]).stdout.contains("0 warnings"));
    let r = tyr(p, &["review", "--list"]);
    assert!(
        r.stdout.contains("CUS-BRK-2 e2e3234d customer_req  Short reaction time  [tyr/brake-customer-reqs] (suspect)")
            && r.stdout.contains("1 link to review (1 suspect)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["review", "SYS-BRK-1", "--to", "CUS-BRK-2"]);
    assert!(
        r.stdout.contains("(was suspect)"),
        "{}{}",
        r.stdout,
        r.stderr
    );
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors, 0 warnings"), "{}", r.stdout);
}

/// <tyr-item id="e64c66a1-6660-4e39-b264-c8d330de32fb" type="integrationtest">
/// A link the model does not allow, or one to an obsolete item, is not to be reviewed:
/// `check` reports it without asking for a review, `review` leaves it unchanged and lists
/// it under `not reviewed:` with the reason and the `tyr unlink` command (`skipped` in
/// JSON), and `show` does not mark it.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_skips_links_to_fix() {
    let d = market_project();
    let p = d.path();
    for (key, link) in [("T-1", "verifies=R-1"), ("T-2", "verifies=R-2")] {
        let k = format!("key={key}");
        let args = [
            "create", "test", "tests.md", "--title", key, "--text", "Text.", "-f", &k, "--link",
            link,
        ];
        assert_eq!(tyr(p, &args).code, 0);
    }
    // T-2 also `verifies` T-1: a test to a test is not allowed. Written by hand.
    let t1 = tyr(p, &["show", "T-1", "--format", "json"]).json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let file = p.join("tests.md");
    let text = std::fs::read_to_string(&file).unwrap();
    let at = text.rfind("</tyr-item>").unwrap();
    let text = format!(
        "{}<tyr-link type=\"verifies\" target=\"{t1}\"/>\n{}",
        &text[..at],
        &text[at..]
    );
    std::fs::write(&file, &text).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[link-not-allowed]: T-2"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("unreviewed-link"), "{}", r.stdout);

    let r = tyr(p, &["review", "T-2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("not reviewed: T-2 "), "{}", r.stdout);
    assert!(
        r.stdout.contains(
            ": the model does not allow it (`tyr unlink T-2 verifies T-1`, or link another item)"
        ),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout.ends_with("\nnothing to review; 1 not reviewed\n"),
        "{}",
        r.stdout
    );
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert_eq!(j["links"], json!([]), "{j}");
    assert_eq!(j["skipped"][0]["target"]["key"], "T-1", "{j}");
    assert_eq!(
        j["skipped"][0]["reason"], "the model does not allow it",
        "{j}"
    );
    let s = tyr(p, &["show", "T-2"]).stdout;
    assert!(!s.contains("(unreviewed)"), "{s}");

    // An obsolete target whose text changed: the link is retargeted, not reviewed.
    let r1 = p.join("reqs.md");
    let text = std::fs::read_to_string(&r1)
        .unwrap()
        .replacen("Text.", "Changed.", 1);
    std::fs::write(&r1, text).unwrap();
    assert!(tyr(p, &["review", "--list"]).stdout.contains("(suspect)"));
    assert_eq!(tyr(p, &["obsolete", "R-1"]).code, 0);
    let r = tyr(p, &["review", "T-1"]);
    assert!(
        r.stdout.contains("verifies → R-1 ") && r.stdout.contains(": its target is obsolete"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("warning[link-to-obsolete]: T-1"),
        "{}",
        r.stdout
    );
    assert!(!r.stdout.contains("suspect-link"), "{}", r.stdout);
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

/// <tyr-item id="36f23b7c-e3e1-45c7-9078-6bf8af9564e8" type="integrationtest">
/// Links of one type that go round in a cycle (three items, or an item linking to itself)
/// are a `link-cycle` warning, once per cycle with its path, in the answer of the `link`
/// that closes it and in `check`; links of a type that names no types (`relates`) written
/// both ways are not.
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
    let r = tyr(p, &["link", "R-4", "refines", "R-4"]);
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
    assert!(r.stderr.contains("give links with `link`"), "{}", r.stderr);
    assert_eq!(new("Close it with `</tyr-item>` here.").code, 0);
    assert!(read(p, "reqs.md").contains("Close it with `</tyr-item>` here."));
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
    assert!(text.contains(" reviewed=\"sha256:"), "{text}");
    std::fs::write(
        &file,
        text.replace(" reviewed=\"sha256:", " reviewd=\"sha256:"),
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
        r.stdout.contains("are out of date (`tyr check --fix`)"),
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

/// <tyr-item id="c94400f5-a395-44b0-a30b-23e21ef07ecc" type="integrationtest">
/// `show`, `trace` and `list --linked-to` cross into the customer project in both
/// directions and mark its items; `list --project` lists them, and a query over them counts
/// the links written here with `linked_from`; completion offers them as
/// link targets; `edit` aside, commands that change an item or read its history refuse one.
/// <tyr-link type="verifies" target="c1494835-152e-4d9b-ae3e-2cab40d3b887"></tyr-link>
/// <tyr-link type="verifies" target="16d03173-d21a-4723-abe2-a1e78acc641a"></tyr-link>
/// </tyr-item>
#[test]
fn reading_across_projects() {
    let d = example();
    let p = d.path();
    let ext = "tyr/brake-customer-reqs";

    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout.contains("satisfies → CUS-BRK-1")
            && r.stdout.contains("[tyr/brake-customer-reqs]"),
        "{}",
        r.stdout
    );
    // An item of the other project, by key: its incoming links from here.
    let r = tyr(p, &["show", "CUS-BRK-2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("in project tyr/brake-customer-reqs (read-only here)"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("satisfies ← SYS-BRK-1"), "{}", r.stdout);
    let j = tyr(p, &["show", "CUS-BRK-2", "--format", "json"]).json();
    assert_eq!(j["project"], ext);
    assert_eq!(j["links_in"][0]["item"]["key"], "SYS-BRK-1");
    assert!(j["links_in"][0]["item"].get("project").is_none(), "{j}");

    // Up from software to the customer, down from the customer to the tests.
    let j = tyr(p, &["trace", "SW-BRK-1", "--up", "--format", "json"]).json();
    let sys = j["upstream"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["item"]["key"] == "SYS-BRK-1")
        .unwrap();
    let customers: Vec<&str> = sys["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["item"]["key"].as_str().unwrap())
        .collect();
    assert_eq!(customers, ["CUS-BRK-1", "CUS-BRK-2"]);
    assert_eq!(sys["children"][0]["item"]["project"], ext);
    assert_eq!(sys["children"][0]["link"], "satisfies");
    let r = tyr(p, &["trace", "CUS-BRK-1", "--down"]);
    assert!(
        r.stdout.contains("satisfies ← SYS-BRK-1")
            && r.stdout.contains("refines ← SW-BRK-1")
            && r.stdout.contains("verifies ←"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["trace", "CUS-BRK-1", "--up", "--format", "json"]).json();
    assert_eq!(j["upstream"].as_array().unwrap().len(), 0);

    let j = tyr(p, &["list", "--linked-to", "CUS-BRK-3", "--format", "json"]).json();
    assert_eq!(j["items"][0]["key"], "SYS-BRK-2");
    assert_eq!(j["items"].as_array().unwrap().len(), 1);
    let j = tyr(p, &["list", "--full", "-t", "sys_req", "--format", "json"]).json();
    assert_eq!(j["items"][0]["links"][0]["project"], ext);
    // The list is of this project unless another is asked for.
    let j = tyr(p, &["list", "--format", "json"]).json();
    assert!(
        j["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i.get("project").is_none())
    );
    let j = tyr(
        p,
        &[
            "list",
            "--project",
            "brake-customer-reqs",
            "-f",
            "priority=must",
            "--format",
            "json",
        ],
    )
    .json();
    let keys: Vec<&str> = j["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["CUS-BRK-1", "CUS-BRK-2"]);
    assert_eq!(j["items"][0]["project"], ext);
    // A query over the other project sees the links this project writes into it.
    let uncovered = |p: &std::path::Path| -> Vec<String> {
        let j = tyr(
            p,
            &[
                "list",
                "--project",
                "brake-customer-reqs",
                "-q",
                "!linked_from(\"satisfies\")",
                "--format",
                "json",
            ],
        )
        .json();
        j["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["key"].as_str().unwrap().to_string())
            .collect()
    };
    assert!(uncovered(p).is_empty(), "{:?}", uncovered(p));
    let r = tyr(p, &["unlink", "SYS-BRK-2", "satisfies", "CUS-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(uncovered(p), ["CUS-BRK-3"]);
    let r = tyr(p, &["link", "SYS-BRK-2", "satisfies", "CUS-BRK-3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["list", "--project", "nope"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("no project 'nope'"), "{}", r.stderr);

    let c = complete(p, &["tyr", "link", "SYS-BRK-2", ""]);
    assert!(
        c.contains(&"CUS-BRK-1".to_string()) && c.contains(&"satisfies".to_string()),
        "{c:?}"
    );
    let c = complete(p, &["tyr", "link", "SW-BRK-1", ""]);
    assert!(!c.contains(&"CUS-BRK-1".to_string()), "{c:?}");
    let c = complete(p, &["tyr", "unlink", "SYS-BRK-2", ""]);
    assert!(c.contains(&"CUS-BRK-3".to_string()), "{c:?}");

    // The other project's items cannot be changed from here.
    let before = read(
        &d.top().join("brake-customer-reqs"),
        "requirements/customer.md",
    );
    for args in [
        &["obsolete", "CUS-BRK-1"][..],
        &["link", "CUS-BRK-1", "SYS-BRK-1"][..],
        &["unlink", "CUS-BRK-1", "SYS-BRK-1"][..],
        &["log", "CUS-BRK-1"][..],
        &[
            "create",
            "sys_req",
            "--after",
            "CUS-BRK-1",
            "--title",
            "X",
            "-f",
            "key=SYS-BRK-9",
            "-f",
            "asil=B",
        ][..],
    ] {
        let r = tyr(p, args);
        assert_eq!(r.code, 2, "{args:?} {}", r.stdout);
        assert!(
            r.stderr
                .contains("it belongs to project 'tyr/brake-customer-reqs'"),
            "{args:?} {}",
            r.stderr
        );
    }
    assert_eq!(
        read(
            &d.top().join("brake-customer-reqs"),
            "requirements/customer.md"
        ),
        before
    );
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

/// <tyr-item id="2f0b7c4e-9a1d-4c6b-8e3f-5d7a1b9c0e42" type="integrationtest">
/// `tyr doc FILE --item-text` gives each item the values its layout places, by place and
/// name: the paths' layout in a specification, a list's own layout for the items it
/// shows, the document's for a query's, and nothing with `--outline` alone.
/// <tyr-link type="verifies" target="5ed62838-ec45-43da-8ea4-27a9af1d722d"></tyr-link>
/// </tyr-item>
#[test]
fn doc_gives_layout_values() {
    let d = example();
    let p = d.path();
    let doc = |f: &str, more: &[&str]| -> serde_json::Value {
        let mut args = vec!["doc", f, "--format", "json"];
        args.extend(more);
        tyr(p, &args).json()
    };
    let items = |j: &serde_json::Value| -> Vec<serde_json::Value> {
        j["parts"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.get("item").cloned())
            .collect()
    };
    let sw = doc("requirements/software/brake-sw.md", &["--item-text"]);
    assert_eq!(
        items(&sw)[0]["placed"],
        serde_json::json!({
            "left": [{"name": "key", "value": "SW-BRK-1"}],
            "right": [{"name": "status", "value": "approved"}],
            "after": [{"name": "asil", "value": "D"}, {"name": "latency_ms", "value": 10.0}],
        })
    );
    let sys = doc("requirements/system/brake.md", &["--item-text"]);
    assert_eq!(
        items(&sys)[0]["placed"]["before"][0],
        serde_json::json!({"name": "asil", "value": "D"})
    );
    assert!(
        items(&doc("requirements/system/brake.md", &["--outline"]))[0]
            .get("placed")
            .is_none()
    );
    // The first list names sw-spec; the query's list names none: overview.md's layout,
    // the built-in one.
    let f = p.join("requirements/overview.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(
        &f,
        text.replacen("<tyr-list>", "<tyr-list layout=\"sw-spec\">", 1),
    )
    .unwrap();
    let o = items(&doc("requirements/overview.md", &["--item-text"]));
    assert_eq!(o[0]["item"], "SW-BRK-1");
    assert_eq!(o[0]["placed"]["after"][0]["name"], "asil");
    let found = o.iter().find(|i| i["item"] == "SYS-BRK-2").unwrap();
    assert_eq!(
        found["placed"],
        serde_json::json!({
            "left": [{"name": "key", "value": "SYS-BRK-2"}],
            "right": [{"name": "status", "value": "review"}],
        })
    );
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

/// <tyr-item id="a0d13c47-0b07-4daf-867b-5326e281df66" type="integrationtest">
/// With `-C DIR`, a relative path is looked up under DIR and then under the directory tyr
/// was started in (DIR first when both have it), an absolute path is taken as it is, for
/// `show`, `list` and `check`, also as a pattern; a path in neither names both
/// directories, and an argument that reads like a path but is neither a path nor an item
/// says so, while one that does not stays "no item matches".
/// <tyr-link type="verifies" target="ee4189ca-9c06-4259-a743-3780a580ef75"></tyr-link>
/// </tyr-item>
#[test]
fn paths_with_dir_option() {
    let d = example();
    let start = d.path().parent().unwrap();
    let run = |args: &[&str]| tyr(start, &[&["-C", "brake"], args].concat());
    let keys = |args: &[&str]| -> Vec<String> {
        let r = run(args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
            .lines()
            .filter_map(|l| l.strip_prefix("━━ "))
            .map(|l| l.split("  ").next().unwrap().to_string())
            .collect()
    };
    let sw = ["SW-BRK-1", "SW-BRK-2", "224333b9"];
    // A decoy of the same name where tyr was started: DIR wins.
    std::fs::create_dir_all(start.join("requirements/software")).unwrap();
    std::fs::write(
        start.join("requirements/software/brake-sw.md"),
        "No items.\n",
    )
    .unwrap();
    assert_eq!(keys(&["show", "requirements/software/brake-sw.md"]), sw);
    assert_eq!(
        keys(&["show", "./brake/requirements/software/brake-sw.md"]),
        sw
    );
    let abs = d.path().join("requirements/software/brake-sw.md");
    assert_eq!(keys(&["show", abs.to_str().unwrap()]), sw);
    assert_eq!(keys(&["show", "brake/requirements/software/*.md"]), sw);

    let r = run(&["list", "brake/requirements/software"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("SW-BRK-2") && !r.stdout.contains("SYS-BRK-1"),
        "{}",
        r.stdout
    );
    let r = run(&["check", "brake/requirements/software"]);
    assert!(
        r.stdout.contains("in requirements/software/"),
        "{}",
        r.stdout
    );

    // Found nowhere.
    let r = run(&["list", "nope"]);
    assert_ne!(r.code, 0);
    let dirs = format!(
        "paths are relative to {}, or to {}",
        d.path().display(),
        start.display()
    );
    assert!(r.stderr.contains(&dirs), "{}", r.stderr);
    let r = run(&["show", "./missing.md"]);
    assert!(
        r.stderr.contains(&format!(
            "no file or directory './missing.md' ({dirs}), and no item matches it"
        )),
        "{}",
        r.stderr
    );
    // An absolute path is not looked up relative to anything.
    let gone = if cfg!(windows) {
        r"C:\nonexistent\requirements\markdown.md"
    } else {
        "/nonexistent/requirements/markdown.md"
    };
    let r = run(&["show", gone]);
    assert!(
        r.stderr.contains(&format!(
            "no file or directory '{gone}', and no item matches it"
        )),
        "{}",
        r.stderr
    );
    let r = run(&["show", "SW-BRK-1", "sub/missing.md"]);
    assert!(
        r.stderr
            .contains("and no item matches it (argument 2 of 2)"),
        "{}",
        r.stderr
    );
    let r = run(&["show", "NOPE-1"]);
    assert!(
        r.stderr.contains("no item matches 'NOPE-1'"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="3c5abdf1-c44b-46da-91d4-9f913d1e8234" type="integrationtest">
/// `tyr doc` lists the files with items, in path order with their counts in one column
/// and the totals; `--tree` shows them as a tree of their directories below the scope;
/// a directory narrows both; a file shows its items as `show --use-layout` does, then
/// names `--outline` for the headings and prose, and refuses `--tree`; the JSON gives the
/// scope, the files with their counts and the total; obsolete items are counted and
/// named; a missing path and a file without items are errors. `--containing` lists the documents holding items, each once, in path
/// order, an external one marked; `--tui` is refused where it cannot open one document.
/// <tyr-link type="verifies" target="c90344fb-5997-41fd-ba31-ede180a5dc95"></tyr-link>
/// <tyr-link type="verifies" target="b3c6a763-2f37-44e9-bd63-4ae73231c97f"></tyr-link>
/// </tyr-item>
#[test]
fn doc_command() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    assert_eq!(
        ok(&["doc"]),
        "requirements/overview.md           0 items, 6 references, 2 lists, 1 table\n\
         requirements/software/brake-sw.md  3 items, 1 reference\n\
         requirements/system/brake.md       2 items  owner=Brake team  status=approved\n\
         src/lib.rs                         1 item, 1 reference\n\
         tests/test_latency.cpp             1 item\n\
         tests/test_light.py                1 item\n\
         \n\
         8 items in 6 documents\n"
    );
    assert_eq!(
        ok(&["doc", "--tree"]),
        "./\n\
         ├─ requirements/\n\
         │  ├─ software/\n\
         │  │  └─ brake-sw.md    3 items, 1 reference\n\
         │  ├─ system/\n\
         │  │  └─ brake.md       2 items  owner=Brake team  status=approved\n\
         │  └─ overview.md       0 items, 6 references, 2 lists, 1 table\n\
         ├─ src/\n\
         │  └─ lib.rs            1 item, 1 reference\n\
         └─ tests/\n   \
         ├─ test_latency.cpp  1 item\n   \
         └─ test_light.py     1 item\n\
         \n\
         8 items in 6 documents\n"
    );
    assert_eq!(
        ok(&["doc", "requirements", "--tree"]),
        "requirements/\n\
         ├─ software/\n\
         │  └─ brake-sw.md  3 items, 1 reference\n\
         ├─ system/\n\
         │  └─ brake.md     2 items  owner=Brake team  status=approved\n\
         └─ overview.md     0 items, 6 references, 2 lists, 1 table\n\
         \n\
         5 items in 3 documents\n"
    );
    let list = ok(&["doc", "requirements"]);
    assert!(
        list.ends_with("5 items in 3 documents\n") && !list.contains("src/"),
        "{list}"
    );

    // A file: its items by its layout, as show --use-layout gives them.
    let f = "requirements/software/brake-sw.md";
    assert_eq!(
        ok(&["doc", f, "--plain"]),
        format!(
            "{}\n`tyr doc {f} --outline` shows the headings and prose too\n",
            ok(&["show", f, "--use-layout", "--plain"])
        )
    );
    assert_eq!(
        ok(&["doc", f, "--format", "json"]),
        ok(&["show", f, "--use-layout", "--format", "json"])
    );
    let r = tyr(p, &["doc", f, "--tree"]);
    assert!(
        r.code != 0 && r.stderr.contains("is a file"),
        "{}",
        r.stderr
    );

    let j = tyr(p, &["doc", "requirements", "--format", "json"]).json();
    assert_eq!(
        j,
        serde_json::json!({
            "scope": "requirements/",
            "documents": [
                {"file": "requirements/overview.md", "items": 0, "obsolete": 0, "refs": 6, "lists": 2, "tables": 1},
                {"file": "requirements/software/brake-sw.md", "items": 3, "obsolete": 0, "refs": 1},
                {"file": "requirements/system/brake.md", "items": 2, "obsolete": 0,
                 "fields": {"owner": "Brake team", "status": "approved"}}
            ],
            "items": 5
        })
    );

    let r = tyr(p, &["doc", "nope"]);
    assert!(
        r.code != 0 && r.stderr.contains("no file or directory 'nope'"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["doc", "README.md"]);
    assert!(
        r.code != 0 && r.stderr.contains("no items in 'README.md'"),
        "{}",
        r.stderr
    );

    // The documents holding items: each once, in path order; an external one marked. Then
    // those that only refer to them.
    assert_eq!(
        ok(&["doc", "--containing", "SW-BRK-1"]),
        "requirements/software/brake-sw.md  3 items, 1 reference\n\n3 items in 1 document\n\n\
         Documents that refer to SW-BRK-1\n\
         requirements/overview.md  0 items, 6 references, 2 lists, 1 table\n"
    );
    let many = ok(&[
        "doc",
        "--containing",
        "SYS-BRK-2",
        "--containing",
        "SW-BRK-1",
        "--containing",
        "SW-BRK-2",
        "--containing",
        "CUS-BRK-1",
    ]);
    assert_eq!(
        many,
        "requirements/software/brake-sw.md  3 items, 1 reference\n\
         requirements/system/brake.md       2 items  owner=Brake team  status=approved\n\
         requirements/customer.md           3 items  in project tyr/brake-customer-reqs\n\
         \n\
         8 items in 3 documents\n\
         \n\
         Documents that refer to SYS-BRK-2, SW-BRK-1, SW-BRK-2, CUS-BRK-1\n\
         requirements/overview.md  0 items, 6 references, 2 lists, 1 table\n\
         src/lib.rs                1 item, 1 reference\n"
    );
    let j = tyr(p, &["doc", "--containing", "CUS-BRK-1", "--format", "json"]).json();
    assert_eq!(
        j["documents"][0]["project"], "tyr/brake-customer-reqs",
        "{j}"
    );
    let r = tyr(p, &["doc", "--containing", "NOPE"]);
    assert!(
        r.code != 0 && r.stderr.contains("no item matches 'NOPE'"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["doc", "--containing", "SW-BRK-1", "requirements"]);
    assert_eq!(r.code, 2, "{}", r.stderr);

    // --tui: refused where it cannot open one document (checked before the terminal).
    for (args, msg) in [
        (
            &["doc", "--tui", "--format", "json"][..],
            "cannot be combined with --format",
        ),
        (
            &[
                "doc",
                "--tui",
                "--containing",
                "SW-BRK-1",
                "--containing",
                "SW-BRK-2",
            ][..],
            "opens one document",
        ),
        (&["doc", "--tui", "README.md"][..], "no document to open"),
        (&["doc", "--tui", "--tree"][..], "cannot be used with"),
        (&["doc", "--readonly"][..], "--tui"),
    ] {
        let r = tyr(p, args);
        assert_ne!(r.code, 0, "{args:?}");
        let msg = if cfg!(feature = "tui") || msg.contains("cannot be used") || msg == "--tui" {
            msg
        } else {
            "built without the terminal UI"
        };
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }

    // Obsolete items are counted, and named.
    let r = tyr(p, &["obsolete", "SW-BRK-2"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        ok(&["doc"])
            .contains("requirements/software/brake-sw.md  3 items (1 obsolete), 1 reference\n"),
        "{}",
        ok(&["doc"])
    );
}

/// <tyr-item id="b0b60c0a-f0ee-4c63-95cc-7570af8b945e" type="integrationtest">
/// Reviewed links are opt-in: without `review: true` a `reviewed` attribute is ignored and
/// nothing is reported; with it, a link without a fingerprint is `unreviewed-link`, one
/// whose fingerprint does not match `suspect-link`, a value that is no fingerprint a
/// malformed tag, links of other types and from obsolete items are left alone, `tyr
/// model` shows the settings, and `check --fix` writes no fingerprint.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// <tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"></tyr-link>
/// </tyr-item>
#[test]
fn review_checks() {
    let d = example_without_review();
    let p = d.path();
    let sw = "requirements/software/brake-sw.md";
    let doc = read(p, sw);
    let codes = |code: &str| -> Vec<String> {
        let r = tyr(p, &["check"]);
        r.stdout
            .lines()
            .filter(|l| l.contains(&format!("[{code}]")))
            .map(String::from)
            .collect()
    };
    // Without review: true, a fingerprint is data and nothing is checked.
    let stale = doc.replacen(
        "<tyr-link type=\"refines\" target=",
        "<tyr-link type=\"refines\" reviewed=\"sha256:0000000000000000\" target=",
        1,
    );
    std::fs::write(path(p, sw), &stale).unwrap();
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);

    // Opt in for refines; status is not part of fingerprints.
    let model = read(p, "tyr-model.yaml");
    let reviewed = model
        .replace(
            "    require_outgoing: true      # every",
            "    review: true\n    require_outgoing: true      # every",
        )
        .replace(
            "{name: status, type: status}",
            "{name: status, type: status, suspect: false}",
        );
    assert_ne!(reviewed, model);
    std::fs::write(path(p, "tyr-model.yaml"), &reviewed).unwrap();
    let m = tyr(p, &["model"]).stdout;
    assert!(
        m.contains("refines: sw_req → sys_req (target upstream, outgoing required, reviewed)"),
        "{m}"
    );
    assert!(
        m.contains("status: enum [draft, review, approved] (not in review fingerprints)"),
        "{m}"
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    assert_eq!(j["links"][1]["review"], true, "{j}");

    let suspect = codes("suspect-link");
    assert_eq!(suspect.len(), 1, "{suspect:?}");
    assert!(
        suspect[0].contains(&format!("{sw}:30:1: warning[suspect-link]: SW-BRK-1: 'refines' link to SYS-BRK-1 is suspect: SYS-BRK-1 changed since the link was reviewed (`tyr review SW-BRK-1 --to SYS-BRK-1`)")),
        "{suspect:?}"
    );
    let unreviewed = codes("unreviewed-link");
    assert_eq!(unreviewed.len(), 1, "{unreviewed:?}");
    assert!(
        unreviewed[0]
            .contains("'refines' link to SYS-BRK-2 has not been reviewed (`tyr review SW-BRK-2`)"),
        "{unreviewed:?}"
    );
    // relates is not reviewed; verifies neither.
    assert!(!tyr(p, &["check"]).stdout.contains("'relates' link"));

    // A value that is no fingerprint.
    std::fs::write(
        path(p, sw),
        stale.replace("sha256:0000000000000000", "sha1:abc"),
    )
    .unwrap();
    let bad = codes("malformed-tag");
    assert!(
        bad.len() == 1 && bad[0].contains("reviewed=\"sha1:abc\" is not a fingerprint"),
        "{bad:?}"
    );

    // --fix writes no fingerprint.
    std::fs::write(path(p, sw), &stale).unwrap();
    tyr(p, &["check", "--fix"]);
    assert_eq!(read(p, sw), stale);
    assert_eq!(codes("unreviewed-link").len(), 1);

    // From an obsolete item: nothing.
    assert_eq!(tyr(p, &["obsolete", "SW-BRK-2"]).code, 0);
    assert!(codes("unreviewed-link").is_empty());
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

/// <tyr-item id="373e9f09-285e-4bcf-ad92-d73d9a5d63cb" type="integrationtest">
/// Layouts of the document view: `tyr model` lists them, `tyr check` reports a
/// `<tyr-doc>` naming an unknown layout, written in the wrong place or naming its layout
/// with `layout` instead of `tyr-layout`, and `check --fix`
/// leaves a `<tyr-doc>` block as written while it rewrites item tags.
/// <tyr-link type="verifies" target="5a3e391c-1d42-4539-882e-a48699479e60"></tyr-link>
/// <tyr-link type="verifies" target="0ce1465f-f8ce-4256-afb6-9d33d78c0715"></tyr-link>
/// </tyr-item>
#[test]
fn layouts_and_doc_tag() {
    let d = example();
    let p = d.path();
    let model = path(p, "tyr-model.yaml");
    let m = read(p, "tyr-model.yaml");
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout.contains(
            "layouts (document view):\n  sw-spec  default under requirements/software/**\n"
        ),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    assert_eq!(j["layouts"][0]["items"]["sw_req"]["left"][0], "key", "{j}");

    // A document naming a layout, one naming none the model has, a misplaced tag.
    let doc = "# Notes\n\n```xml tyr\n<tyr-doc tyr-layout=\"sw-spec\"/>\n```\n\nText.\n";
    std::fs::write(path(p, "requirements/notes.md"), doc).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("0 warnings"),
        "a tag in its block is no stray text: {}",
        r.stdout
    );
    std::fs::write(
        path(p, "requirements/notes.md"),
        doc.replace("sw-spec", "nope"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains("notes.md:4:1: error[unknown-layout]: layout 'nope' is not defined (the model has: sw-spec, sys-spec)"),
        "{}",
        r.stdout
    );
    std::fs::write(
        path(p, "requirements/notes.md"),
        format!(
            "{doc}\n<tyr-doc tyr-layout=\"sw-spec\"/>\n<tyr-doc tyr-layout=\"sw-spec\" x=\"1\"/>\n"
        ),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(
        r.stdout.matches("error[misplaced-doc-tag]").count(),
        2,
        "{}",
        r.stdout
    );
    // The layout is named by `tyr-layout`; a plain `layout` is no attribute of the tag.
    std::fs::write(
        path(p, "requirements/notes.md"),
        doc.replace("tyr-layout", "layout"),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains("error[unknown-field]: unknown field 'layout' for tyr-doc (known: owner, status); the layout is named by tyr-layout=\"…\""),
        "{}",
        r.stdout
    );

    // Rewriting item tags rewrites the document's tag too, its layout as written.
    std::fs::write(path(p, "requirements/notes.md"), doc).unwrap();
    let f = "requirements/system/brake.md";
    let fenced = read(p, f).replace("<tyr-doc ", "<tyr-doc tyr-layout=\"sys-spec\" ");
    let plain: String = fenced
        .lines()
        .filter(|l| !matches!(*l, "```xml tyr" | "```"))
        .map(|l| format!("{l}\n"))
        .collect();
    std::fs::write(path(p, f), plain).unwrap();
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout
            .contains("rewrote the tags of 2 items and the document's tag"),
        "{}",
        r.stdout
    );
    assert_eq!(read(p, f), fenced);

    // The model refuses a layout field an item type does not have.
    assert!(m.contains("left: [key]"), "{m}");
    std::fs::write(&model, m.replace("left: [key]", "left: [id, nope]")).unwrap();
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains("layouts 'sw-spec': sw_req: left: 'nope' is not a field of 'sw_req' (nor one of key, id, type, file, line)"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="533d24db-0c34-4f16-beab-6847ee095259" type="integrationtest">
/// `show` and `trace` mark suspect and unreviewed links, in text and JSON. `tyr review`
/// lists them (bare, with a hint, or with `--list`) and changes nothing; with ITEM|PATH it writes the targets' fingerprints on the links
/// that need it, narrowed by `--link` and `--to`, after which `check` is clean and a
/// second run has nothing to review; it gives JSON, refuses a type that is not reviewed
/// and an item of another project, and explains how to opt in when no link type is
/// reviewed.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn review_command() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    let sw = "requirements/software/brake-sw.md";
    let ok = |args: &[&str]| -> String {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}{}", r.stdout, r.stderr);
        r.stdout
    };
    // The example is reviewed: nothing to do.
    assert_eq!(ok(&["review", "--list"]), "nothing to review\n");

    // SYS-BRK-1 changes: the links to it turn suspect; a status change does not count.
    let text = read(p, sys).replace(
        "apply the brakes when the driver presses",
        "apply the brakes within 100 ms when the driver presses",
    );
    std::fs::write(path(p, sys), text).unwrap();
    ok(&["set", "SYS-BRK-2", "status=approved"]);
    // And SW-BRK-2's refines link loses its fingerprint.
    let doc = read(p, sw);
    let i = doc.find("target=\"90d90628").unwrap();
    let a = i + doc[i..].find(" reviewed=").unwrap();
    let b = a + doc[a..].find("\"/>").unwrap() + 1;
    let doc = format!("{}{}", &doc[..a], &doc[b..]);
    std::fs::write(path(p, sw), &doc).unwrap();
    let before = (read(p, sw), read(p, "tests/test_latency.cpp"));

    // show and trace mark them, in text and JSON.
    let s = ok(&["show", "SYS-BRK-1", "--plain"]);
    assert!(
        s.contains("refines ← SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency (suspect)  "),
        "{s}"
    );
    let s = ok(&["trace", "SW-BRK-2", "--up"]);
    assert!(s.contains("Brake light (unreviewed)"), "{s}");
    let j = tyr(p, &["show", "SW-BRK-1", "--format", "json"]).json();
    assert_eq!(j["links_out"][0]["review"], "suspect", "{j}");
    let j = tyr(p, &["trace", "SW-BRK-1", "--up", "--format", "json"]).json();
    let refines = j["upstream"]
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["link"] == "refines")
        .unwrap();
    assert_eq!(refines["review"], "suspect", "{j}");

    let r = tyr(p, &["review"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        r.stdout,
        "SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency\n  \
         refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect)\n\
         SW-BRK-2 53f01fb8 sw_req  Brake light output\n  \
         refines → SYS-BRK-2 90d90628 sys_req  Brake light (unreviewed)\n\
         1cb97a70 test  Measures the time from a simulated pedal press to the actuator command and checks that it stays below 10 ms.\n  \
         verifies → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect)\n\
         3 links to review (2 suspect, 1 unreviewed)\n"
    );
    assert!(
        r.stderr.contains("give ITEM|PATH to mark these reviewed"),
        "{}",
        r.stderr
    );
    assert_eq!(ok(&["review", "--list"]), r.stdout);
    assert!(!tyr(p, &["review", "--list"]).stderr.contains("hint"));
    // Without version control, no reviewed version and no diff to see.
    assert!(!r.stdout.contains("reviewed against") && !r.stderr.contains("tyr diff"));
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert!(j["links"][0].get("reviewed_version").is_none(), "{j}");
    assert_eq!(j["reviewed"], false);
    assert_eq!(j["links"][0]["item"]["key"], "SW-BRK-1");
    assert_eq!(j["links"][0]["type"], "refines");
    assert_eq!(j["links"][0]["target"]["key"], "SYS-BRK-1");
    assert_eq!(j["links"][0]["state"], "suspect");
    assert_eq!(j["links"][1]["state"], "unreviewed");
    assert_eq!(before, (read(p, sw), read(p, "tests/test_latency.cpp")));

    // Narrowed: by type, by target, by path.
    let listed = |args: &[&str]| -> usize {
        let mut a = vec!["review", "--list", "--format", "json"];
        a.extend_from_slice(args);
        tyr(p, &a).json()["links"].as_array().unwrap().len()
    };
    assert_eq!(listed(&["--link", "verifies"]), 1);
    assert_eq!(listed(&["--to", "SYS-BRK-1"]), 2);
    assert_eq!(listed(&["tests"]), 1);
    assert_eq!(listed(&["SW-BRK-2"]), 1);

    // Refusals.
    for (args, msg) in [
        (
            &["review", "--link", "relates", "."][..],
            "'relates' links are not reviewed; the reviewed link types are satisfies, refines, verifies",
        ),
        (&["review", "CUS-BRK-1"][..], "CUS-BRK-1"),
        (
            &["review", "./nowhere.md"][..],
            "no file or directory './nowhere.md'",
        ),
    ] {
        let r = tyr(p, args);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    assert_eq!(before, (read(p, sw), read(p, "tests/test_latency.cpp")));

    // Mark SW-BRK-1's link to SYS-BRK-1 reviewed: one link, one attribute changed.
    let r = ok(&["review", "SW-BRK-1", "--to", "SYS-BRK-1"]);
    assert_eq!(
        r,
        "reviewed: SW-BRK-1 8b8e724f sw_req  Pedal to actuator latency\n  \
         refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (was suspect)\n\
         reviewed 1 link\n"
    );
    let after = read(p, sw);
    assert_eq!(after.lines().count(), before.0.lines().count());
    let changed: Vec<_> = after
        .lines()
        .zip(before.0.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(changed.len(), 1, "{changed:?}");
    assert_eq!(ok(&["review", "SW-BRK-1"]), "nothing to review\n");

    // The rest, by path, as JSON; then check is clean.
    let j = tyr(p, &["review", ".", "--format", "json"]).json();
    assert_eq!(j["reviewed"], true);
    assert_eq!(j["links"].as_array().unwrap().len(), 2, "{j}");
    // Each link says where it stands now and where it stood before.
    assert_eq!(j["links"][0]["state"], "reviewed", "{j}");
    assert_eq!(j["links"][0]["was"], "unreviewed", "{j}");
    let r = tyr(p, &["check", "--strict"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert_eq!(ok(&["review", "."]), "nothing to review\n");

    // Opt-out: no reviewed link type.
    let d = example_without_review();
    let r = tyr(d.path(), &["review", "."]);
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr.contains(
            "no link type is reviewed: add `review: true` to a link type in tyr-model.yaml"
        ),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="581e0be3-3e31-402f-90bb-66da457b50c8" type="integrationtest">
/// With version control, `tyr review --list` names the commit each suspect link was
/// reviewed against, found in the target's history (`reviewed against`, `reviewed_version` in
/// JSON), with a hint per target giving the `tyr diff --base` that shows what changed
/// since; a link reviewed while its target was uncommitted, then changed again, has
/// neither, while the others keep theirs.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_reviewed_version() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let sys = "requirements/system/brake.md";
    let edit = |from: &str, to: &str| {
        let text = read(p, sys);
        assert!(text.contains(from), "no '{from}'");
        std::fs::write(path(p, sys), text.replacen(from, to, 1)).unwrap();
    };
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let first = tyr(p, &["log", "--format", "json"]).json()["commits"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    let short = &first[..8];
    // SYS-BRK-1 changes in a second commit: its links were reviewed in the first.
    edit("when the driver presses", "once the driver presses");
    assert!(git(p, &["commit", "-q", "-am", "Second"]));

    let r = tyr(p, &["review", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains(&format!(
            "refines → SYS-BRK-1 7712bd70 sys_req  Brake on pedal press (suspect) reviewed against {short}\n"
        )),
        "{}",
        r.stdout
    );
    let hint = format!(
        "hint: what changed in SYS-BRK-1 since {short}, the version reviewed: `tyr diff SYS-BRK-1 --base {short}`"
    );
    assert_eq!(r.stderr.matches(&hint).count(), 1, "{}", r.stderr);
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    assert_eq!(j["links"][0]["reviewed_version"]["id"], first, "{j}");
    assert_eq!(j["links"][0]["reviewed_version"]["summary"], "First", "{j}");
    // The diff the hint names works.
    let r = tyr(p, &["diff", "SYS-BRK-1", "--base", short]);
    assert!(
        r.stdout.contains("once the driver"),
        "{}{}",
        r.stdout,
        r.stderr
    );

    // Reviewed while uncommitted, then changed again: that version is in no commit.
    edit("once the driver presses", "as soon as the driver presses");
    let r = tyr(p, &["review", "SW-BRK-1", "--to", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    edit(
        "as soon as the driver presses",
        "whenever the driver presses",
    );
    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let links = j["links"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{j}");
    assert_eq!(links[0]["item"]["key"], "SW-BRK-1");
    assert!(links[0].get("reviewed_version").is_none(), "{j}");
    assert_eq!(links[1]["reviewed_version"]["id"], first, "{j}");
    let r = tyr(p, &["review", "--list"]);
    assert!(
        r.stdout.contains("Brake on pedal press (suspect)\n"),
        "{}",
        r.stdout
    );
    assert_eq!(r.stderr.matches(&hint).count(), 1, "{}", r.stderr);
}

/// <tyr-item id="7a2fa12c-f339-483c-87bf-cc5734adfd15" type="integrationtest">
/// `tyr review --list --format json` says of each link whether its target's history can
/// be read (`history`): true for a target in this project's repository, false for a
/// target of another project that is in no repository and sets no `vcs:`, and for every
/// target without version control.
/// <tyr-link type="verifies" target="2a01040d-e22d-40b0-8840-cda5175e8f33"></tyr-link>
/// </tyr-item>
#[test]
fn review_says_whether_the_target_has_history() {
    let d = example();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let cus = d.top().join("brake-customer-reqs/requirements/customer.md");
    let text = std::fs::read_to_string(&cus).unwrap();
    std::fs::write(&cus, text.replacen("150 ms", "120 ms", 1)).unwrap();
    let sys = "requirements/system/brake.md";
    let text = read(p, sys);
    std::fs::write(
        path(p, sys),
        text.replacen("when the driver", "once the driver", 1),
    )
    .unwrap();
    let histories = || {
        let j = tyr(p, &["review", "--list", "--format", "json"]).json();
        let mut h: Vec<(String, bool)> = j["links"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| {
                let key = l["target"]["key"].as_str().unwrap().to_string();
                (key, l["history"].as_bool().expect("history"))
            })
            .collect();
        h.sort();
        h.dedup();
        h
    };
    let none = |k: &str| (k.to_string(), false);
    assert_eq!(histories(), [none("CUS-BRK-2"), none("SYS-BRK-1")]);

    // Only this project is in a repository.
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    assert_eq!(
        histories(),
        [none("CUS-BRK-2"), ("SYS-BRK-1".to_string(), true)]
    );
}

/// <tyr-item id="8f2c6b4d-1e9a-4d73-a5b0-3c7e9d1f6a24" type="integrationtest">
/// `tyr --project ID` runs a command in an external project as if tyr had been started
/// there: `init` writes the external's id, `create` uses that project's model, and an
/// unknown project names the ones there are.
/// <tyr-link type="verifies" target="d34143d7-0713-4626-996b-6d01e4ad46f2"></tyr-link>
/// </tyr-item>
#[test]
fn a_command_in_an_external_project() {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(
        home.join("tyr-model.yaml"),
        "id: home\nexternals:\n  - {id: acme/regs, path: ../regs}\nitems:\n  - name: req\n",
    )
    .unwrap();
    let r = tyr(&home, &["--project", "regs", "init"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(d.path(), "regs/tyr-model.yaml").contains("\nid: acme/regs\n"));
    let r = tyr(
        &home,
        &[
            "--project",
            "regs",
            "create",
            "sys_req",
            "regs.md",
            "-f",
            "key=REQ-EU-#",
            "--title",
            "Brakes shall hold.",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("key=REQ-EU-1"), "{}", r.stdout);
    assert_eq!(tyr(&home, &["--project", "acme/regs", "check"]).code, 0);
    let r = tyr(&home, &["--project", "nowhere", "check"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("acme/regs"), "{}", r.stderr);
}

/// <tyr-item id="31910201-ec09-4f7f-8764-093feb6f5fd0" type="integrationtest">
/// A write with `--project` into an external project reports what the opened project's
/// links to the item now give: a suspect link after a change, a link to an obsolete item,
/// and a dangling link, with its `tyr unlink`, after a delete.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn writes_into_an_external_report_this_projects_links() {
    let d = example();
    let p = d.path();
    let ext = ["--project", "brake-customer-reqs"];
    let run = |args: &[&str]| {
        let r = tyr(p, &[&ext[..], args].concat());
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let out = run(&[
        "set",
        "CUS-BRK-2",
        "--replace",
        "150 ms",
        "--with",
        "120 ms",
    ]);
    assert!(
        out.contains(
            "warning[suspect-link]: in project 'tyr/brake-example', the link from SYS-BRK-1 to \
             CUS-BRK-2 is suspect now (`tyr review SYS-BRK-1 --to CUS-BRK-2` once it is \
             checked)"
        ),
        "{out}"
    );
    // Already said: not again.
    let out = run(&[
        "set",
        "CUS-BRK-2",
        "--replace",
        "120 ms",
        "--with",
        "100 ms",
    ]);
    assert!(!out.contains("suspect"), "{out}");
    let out = run(&["obsolete", "CUS-BRK-1"]);
    assert!(
        out.contains(
            "warning[link-to-obsolete]: in project 'tyr/brake-example', the 'satisfies' link \
             from SYS-BRK-1 to CUS-BRK-1 is to an obsolete item (`tyr unlink SYS-BRK-1 \
             satisfies tyr/brake-customer-reqs:CUS-BRK-1`, or link the item that replaced it)"
        ),
        "{out}"
    );
    assert!(!run(&["obsolete", "CUS-BRK-1", "--undo"]).is_empty());
    let out = run(&["delete", "CUS-BRK-1"]);
    assert!(
        out.contains(
            "error[dangling-link]: in project 'tyr/brake-example', SYS-BRK-1's 'satisfies' link \
             points to CUS-BRK-1, which is gone (`tyr unlink SYS-BRK-1 satisfies \
             b87445d4-eba1-4e39-88c0-7eb57441c04c`)"
        ),
        "{out}"
    );
    // The command given works here.
    let r = tyr(
        p,
        &[
            "unlink",
            "SYS-BRK-1",
            "satisfies",
            "b87445d4-eba1-4e39-88c0-7eb57441c04c",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    // The opened project itself: no such lines.
    let r = tyr(p, &["set", "SYS-BRK-2", "--title", "Brake light on"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(!r.stdout.contains("in project"), "{}", r.stdout);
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
            "so give its parts with `edits`; nothing was changed\n",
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

/// <tyr-item id="6c4e9b2a-7d1f-4a85-b3e0-9f2d5c8a1e76" type="integrationtest">
/// A query names an item of the customer project by key or `PROJECT:REF`: `reaches`,
/// `reached_by` and `related` follow the links into it; an unknown reference is still an
/// error; `select` gives the incoming links as `linked_from` (`KEY type`), from this project too.
/// <tyr-link type="verifies" target="c1494835-152e-4d9b-ae3e-2cab40d3b887"></tyr-link>
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// </tyr-item>
#[test]
fn queries_name_items_of_other_projects() {
    let d = example();
    let p = d.path();
    let keys = |q: &str| -> Vec<String> {
        let j = tyr(p, &["list", "-q", q, "--format", "json"]).json();
        j["items"]
            .as_array()
            .unwrap_or_else(|| panic!("{q}: {j}"))
            .iter()
            .filter_map(|i| i["key"].as_str().map(str::to_string))
            .collect()
    };
    // SYS-BRK-1 satisfies CUS-BRK-1; SW-BRK-1 refines SYS-BRK-1.
    assert_eq!(keys("related(\"CUS-BRK-1\")"), ["SYS-BRK-1"]);
    let reach = keys("reaches(\"CUS-BRK-1\")");
    assert!(
        reach.contains(&"SYS-BRK-1".to_string()) && reach.contains(&"SW-BRK-1".to_string()),
        "{reach:?}"
    );
    assert_eq!(
        keys("reaches(\"brake-customer-reqs:CUS-BRK-1\", \"satisfies\")"),
        ["SYS-BRK-1"]
    );
    let r = tyr(p, &["list", "-q", "reaches(\"CUS-NOPE-1\")"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("no item matches 'CUS-NOPE-1'"),
        "{}",
        r.stderr
    );

    let j = tyr(
        p,
        &[
            "list",
            "--project",
            "brake-customer-reqs",
            "--select",
            "key,linked_from",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(
        j["rows"][0],
        json!(["CUS-BRK-1", ["SYS-BRK-1 satisfies"]]),
        "{j}"
    );
}

/// <tyr-item id="0b8e5d3f-6a2c-4f71-9d4e-c1a7b3e9f052" type="integrationtest">
/// `tyr init --id` writes that id; `tyr info` names a requirement's alternatives in its
/// rule and JSON, and counts a link of either name.
/// <tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"></tyr-link>
/// <tyr-link type="verifies" target="d34143d7-0713-4626-996b-6d01e4ad46f2"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_alternatives_on_the_command_line() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let r = tyr(p, &["init", "--id", "acme/brakes"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "tyr-model.yaml").contains("\nid: acme/brakes\n"));
    assert_ne!(tyr(p, &["init", "--force", "--id", "Not An Id"]).code, 0);

    std::fs::write(
        p.join("tyr-model.yaml"),
        "items:\n  - name: stk\n  - name: reg\n  - name: sys\nlinks:\n  - {name: satisfies, from: sys, to: stk}\n  - name: complies_with\n    from: sys\n    to: reg\n    require_outgoing: {any_of: [satisfies, complies_with], severity: warn}\n",
    )
    .unwrap();
    std::fs::write(
        p.join("r.md"),
        "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"stk\">\nNeed.\n</tyr-item>\n\n\
         <tyr-item id=\"21111111-1111-4111-8111-111111111111\" type=\"sys\">\nShall.\n<tyr-link type=\"satisfies\" target=\"11111111-1111-4111-8111-111111111111\"/>\n</tyr-item>\n\n\
         <tyr-item id=\"31111111-1111-4111-8111-111111111111\" type=\"sys\">\nShall too.\n</tyr-item>\n",
    )
    .unwrap();
    let j = tyr(p, &["info", "--format", "json"]).json();
    let c = &j["coverage"][0];
    assert_eq!(c["any_of"], json!(["satisfies"]), "{j}");
    assert!(
        c["rule"]
            .as_str()
            .unwrap()
            .contains("complies_with or satisfies"),
        "{j}"
    );
    assert_eq!(
        (c["covered"].clone(), c["total"].clone()),
        (json!(1), json!(2))
    );
    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains("'complies_with' or 'satisfies'"),
        "{}",
        r.stdout
    );
}

/// A project with a multiple enum field `market`, a single field `asil`, and links that
/// record what they reviewed.
fn market_project() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: req\n    files: [markdown]\n    fields:\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, required: true, unique: true}\n      - {name: market, type: {type: enum, values: [eu, uk, us]}, multiple: true}\n      - {name: asil, type: {type: enum, values: [A, D]}}\n  - name: test\n    files: [markdown]\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: verifies, from: test, to: req, review: true}\n",
    )
    .unwrap();
    for (key, more) in [
        ("R-1", vec!["-f", "market=uk, eu"]),
        ("R-2", vec!["-f", "asil=D"]),
    ] {
        let mut args = vec![
            "create", "req", "reqs.md", "--title", key, "--text", "Text.", "-f",
        ];
        let k = format!("key={key}");
        args.push(&k);
        args.extend(more);
        let r = tyr(d.path(), &args);
        assert_eq!(r.code, 0, "{}", r.stderr);
    }
    d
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

/// <tyr-item id="4ef1e9af-882a-47b4-81ec-9ec38f6a40e2" type="integrationtest">
/// Queries see a multiple field as a list (`[]` when unset), refuse comparisons that would
/// silently match nothing with the form to use, and `-f`, `--select` and `--group-by` treat
/// each value on its own.
/// <tyr-link type="verifies" target="5b3c7569-7b97-4016-a6d8-5ff9ee343ffc"></tyr-link>
/// </tyr-item>
#[test]
fn query_multiple_fields() {
    let d = market_project();
    let p = d.path();
    let keys = |args: &[&str]| {
        let mut a = vec!["list", "--select", "key", "--format", "json"];
        a.extend(args);
        let r = tyr(p, &a);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.json()["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r[0].as_str().unwrap().to_string())
            .collect::<Vec<_>>()
    };
    for (q, want) in [
        (r#""uk" in market"#, vec!["R-1"]),
        (r#"!("uk" in market)"#, vec!["R-2"]),
        ("size(market) == 2", vec!["R-1"]),
        ("size(market) == 0", vec!["R-2"]),
        (r#"market.exists(m, m.startsWith("e"))"#, vec!["R-1"]),
        (r#"market.all(m, m != "us")"#, vec!["R-1", "R-2"]),
        (r#""uk" in fields.market"#, vec!["R-1"]),
        (r#""uk" in market && asil == "D""#, vec![]),
        (r#""uk" in market && !linked_from("verifies")"#, vec!["R-1"]),
    ] {
        assert_eq!(keys(&["-q", q]), want, "{q}");
    }
    assert_eq!(keys(&["-q", r#"market == ["eu", "uk"]"#]), ["R-1"]);
    for (q, want) in [
        (
            r#"market in ["eu", "uk"]"#,
            r#"use market.exists(m, m in ["eu", "uk"])"#,
        ),
        (r#"market == "uk""#, r#"use "uk" in market"#),
        (
            r#"fields.market != "uk""#,
            r#"use !("uk" in fields.market)"#,
        ),
        (
            r#"market.startsWith("e")"#,
            r#"use market.exists(m, m.startsWith("e"))"#,
        ),
    ] {
        let r = tyr(p, &["list", "-q", q]);
        assert_eq!(r.code, 2, "{q}");
        assert!(r.stderr.contains(want), "{q}: {}", r.stderr);
    }
    assert_eq!(keys(&["-f", "market=eu"]), ["R-1"]);
    assert_eq!(keys(&["-f", "market=eu,uk"]), ["R-1"]);
    assert_eq!(keys(&["-f", "market=eu,us"]), Vec::<String>::new());
    assert_eq!(keys(&["-f", "market="]), ["R-2"]);

    let r = tyr(p, &["list", "--select", "key,market", "--format", "json"]);
    assert_eq!(
        r.json()["rows"][0],
        serde_json::json!(["R-1", ["eu", "uk"]])
    );
    assert_eq!(r.json()["rows"][1], serde_json::json!(["R-2", []]));
    let r = tyr(p, &["list", "--select", "key,market"]);
    assert!(r.stdout.contains("eu, uk"), "{}", r.stdout);
    let r = tyr(p, &["list", "--group-by", "market", "--format", "json"]);
    let j = r.json();
    assert_eq!(j["groups_overlap"], true);
    let n: Vec<_> = j["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["count"].as_u64().unwrap())
        .collect();
    assert_eq!(n.iter().sum::<u64>(), 3, "{j}");
    let r = tyr(p, &["list", "--group-by", "market"]);
    assert!(
        r.stdout.contains("count once in each value's group"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["list", "--group-by", "asil", "--format", "json"]);
    assert!(r.json().get("groups_overlap").is_none());

    // A name that is single in another item type can still be compared.
    let model = read(p, "tyr-model.yaml").replace(
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: key, type: string, unique: true}\n      - {name: market, type: string}\n",
    );
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    let q = r#"type == "test" && market == "eu""#;
    assert_eq!(keys(&["-q", q]), Vec::<String>::new());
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

/// <tyr-item id="9c3089f9-7b70-4d59-92a0-c840ebe19348" type="integrationtest">
/// `diff` of a multiple field names the values added and removed, and values only
/// reordered are no change.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn diff_multiple_fields() {
    let d = market_project();
    let p = d.path();
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(p, &["init", "-q"]));
    assert!(git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-q", "-m", "First"]));
    let t = read(p, "reqs.md").replacen(r#"market="eu, uk""#, r#"market="uk,eu""#, 1);
    std::fs::write(p.join("reqs.md"), t).unwrap();
    let r = tyr(p, &["diff", "R-1"]);
    assert!(
        r.stdout
            .contains("only the way the item is written changed")
            && !r.stdout.contains("market"),
        "{}",
        r.stdout
    );

    assert_eq!(tyr(p, &["set", "R-1", "market=us,eu"]).code, 0);
    let r = tyr(p, &["diff"]);
    assert!(r.stdout.contains("~ market: +us -uk"), "{}", r.stdout);
    let r = tyr(p, &["diff", "--format", "json"]);
    let s = r.stdout;
    assert!(
        s.contains(r#""added": ["#) && s.contains(r#""removed": ["#),
        "{s}"
    );
}

/// <tyr-item id="4f734c10-b9de-43dd-a5c9-d21cfb742930" type="integrationtest">
/// tyr runs its commands on a thread with a stack of its own size: with the main thread
/// limited to 256 KB, help, check, a query and the MCP server's start still work.
/// <tyr-link type="verifies" target="338105a8-f20c-4afb-9622-298371feacdc"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn runs_with_a_small_main_stack() {
    let d = example();
    let run = |args: &str, input: &str| {
        use std::io::Write;
        let mut child = tyr_core::vcs::command_outside_repository("sh")
            .arg("-c")
            .arg(format!("ulimit -s 256 && exec \"$0\" {args}"))
            .arg(env!("CARGO_BIN_EXE_tyr"))
            .current_dir(d.path())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).to_string(),
        )
    };
    for args in ["--help", "check", "list -q 'type == \"sw_req\"'"] {
        let (code, out) = run(args, "");
        assert_eq!(code, Some(0), "{args}: {out}");
    }
    #[cfg(feature = "mcp")]
    {
        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"0"}}}"#;
        let (code, out) = run("mcp --readonly", &format!("{init}\n"));
        assert_eq!(code, Some(0), "{out}");
        assert!(out.contains("\"serverInfo\""), "{out}");
    }
}

/// Write `text` to the project-relative file `rel` of `dir`, creating its directory.
fn write_file(dir: &std::path::Path, rel: &str, text: &str) {
    let p = path(dir, rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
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
        "notes.md:5:7: error[dangling-ref]: reference to nope, which does not exist",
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
             \"[1cb97a70](../tests/test_latency.cpp#L4)\"), which does not exist: point it at \
             the item meant or remove it (`tyr ref {f} --remove {gone}`)"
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

/// <tyr-item id="cfddc94a-6b8b-4eb5-b52e-180ce16a87a9" type="integrationtest">
/// `tyr info` counts references and lists as text and JSON: in items and outside them,
/// stale and dangling ones, the items referred to and documents without items; a path
/// limits them, and a project without references shows no such counts.
/// <tyr-link type="verifies" target="39a8c2bb-1d07-4a92-be38-e1cbf2174244"></tyr-link>
/// </tyr-item>
#[test]
fn reference_counts_in_info() {
    let d = example();
    let p = d.path();
    // The customer's project has no reference.
    let customer = d.top().join("brake-customer-reqs");
    let r = tyr(&customer, &["info"]);
    assert!(!r.stdout.contains("References"), "{}", r.stdout);
    assert!(
        tyr(&customer, &["info", "--format", "json"])
            .json()
            .get("refs")
            .is_none()
    );

    write_file(
        p,
        "requirements/notes.md",
        "# Overview\n\n<tyr-list>\n\n- <tyr-ref target=\"SYS-BRK-1\"/>\n- <tyr-ref target=\"nope\"/>\n\n</tyr-list>\n",
    );
    let sys = read(p, "requirements/system/brake.md").replacen(
        "### Brake light\n",
        "### Brake light\n\nAs <tyr-ref target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\">[SYS-BRK-1](brake.md#brake-on-pedal-press)</tyr-ref> says.\n",
        1,
    );
    write_file(p, "requirements/system/brake.md", &sys);
    let r = tyr(p, &["info"]);
    assert!(
        r.stdout.contains(
            "References  11 (1 stale, 1 dangling), to 6 items\n  in items          3\n  outside items     8\n  lists             3\n  tables            1\n  queries           2\n"
        ),
        "{}",
        r.stdout
    );
    assert!(
        r.stdout
            .contains(": 5 with items, 2 with only references, lists or tables\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["info", "--format", "json"]).json();
    assert_eq!(
        j["refs"],
        json!({"total": 11, "in_items": 3, "outside_items": 8, "stale": 1, "dangling": 1,
               "items_referred_to": 6, "lists": 3, "tables": 1, "queries": 2, "stale_queries": 0,
               "invalid_queries": 0})
    );
    assert_eq!(j["documents"]["without_items"], 2);
    let j = tyr(p, &["info", "requirements/system", "--format", "json"]).json();
    assert_eq!(j["refs"]["total"], 1);
    assert_eq!(j["documents"]["without_items"], 0);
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
        r.code != 0 && r.stderr.contains("give one item, or `list`"),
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

/// <tyr-item id="1d0c1f0e-4f65-4c43-9a59-0b1f6a3f4c21" type="integrationtest">
/// A link whose target is written by key, local or of the external project, is a
/// `link-by-key` error naming the id, with no missing-link error for the rule it would meet,
/// and `check --fix` writes the id (and the project); so for an external item's id written
/// without its project; an empty target says so.
/// <tyr-link type="verifies" target="33373212-51e4-4b27-9ea2-d152223aafe3"></tyr-link>
/// </tyr-item>
#[test]
fn links_written_by_key() {
    let d = example();
    let p = d.path();
    let sw = p.join("requirements/software/brake-sw.md");
    let sys = p.join("requirements/system/brake.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    let local = "<tyr-link type=\"relates\" target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"/>";
    assert!(text.contains(local));
    let refines = "target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"";
    assert!(text.contains(refines));
    std::fs::write(
        &sw,
        text.replace(local, "<tyr-link type=\"relates\" target=\"SW-BRK-1\"/>")
            .replace(refines, "target=\"SYS-BRK-1\""),
    )
    .unwrap();
    let text = std::fs::read_to_string(&sys).unwrap();
    let external =
        "target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\" project=\"tyr/brake-customer-reqs\"";
    assert!(text.contains(external));
    std::fs::write(&sys, text.replace(external, "target=\"CUS-BRK-2\"")).unwrap();

    let r = tyr(p, &["check"]);
    assert_eq!(r.code, 1);
    assert!(
        r.stdout.contains(concat!(
            "error[link-by-key]: 224333b9: link 'relates' names SW-BRK-1 by key or short id, but a link ",
            "holds its target's id: 8b8e724f-75cb-4fca-b665-e6c6a4643fa8; `tyr check --fix` writes it"
        )) && r.stdout.contains(concat!(
            "error[link-by-key]: SYS-BRK-1: link 'satisfies' names CUS-BRK-2 by key or short id, but a link ",
            "holds its target's id: e2e3234d-4cbb-4936-83b5-cc2eb1bcea83 in project ",
            "'tyr/brake-customer-reqs'; `tyr check --fix` writes it"
        )) && r.stdout.contains("3 errors, 0 warnings"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--fix"]);
    assert_eq!(r.code, 0, "{}", r.stdout);
    assert!(
        r.stdout.contains(
            "requirements/software/brake-sw.md: wrote the target's id in 2 links written by key"
        ),
        "{}",
        r.stdout
    );
    assert!(std::fs::read_to_string(&sw).unwrap().contains(local));
    assert!(std::fs::read_to_string(&sys).unwrap().contains(external));

    // An id of the external project without its project attribute.
    let text = std::fs::read_to_string(&sys).unwrap();
    std::fs::write(
        &sys,
        text.replace(external, "target=\"e2e3234d-4cbb-4936-83b5-cc2eb1bcea83\""),
    )
    .unwrap();
    assert!(tyr(p, &["check"]).stdout.contains(concat!(
        "error[link-by-key]: SYS-BRK-1: link 'satisfies' points to e2e3234d, an item of ",
        "project 'tyr/brake-customer-reqs', but does not name the project; ",
        "`tyr check --fix` writes project=\"tyr/brake-customer-reqs\""
    )));
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert!(std::fs::read_to_string(&sys).unwrap().contains(external));

    let text = std::fs::read_to_string(&sw).unwrap();
    std::fs::write(
        &sw,
        text.replace(local, "<tyr-link type=\"relates\" target=\"\"/>"),
    )
    .unwrap();
    assert!(
        tyr(p, &["check"])
            .stdout
            .contains("error[dangling-link]: 224333b9: link 'relates' has an empty target")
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
            "error[dangling-link]: 8b8e724f: link 'relates' points to {gone}, which does not \
             exist: remove it (`tyr unlink 8b8e724f relates {gone}`)"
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

    // A link to an obsolete item: unlink it, or link the item that replaced it.
    assert_eq!(tyr(p, &["obsolete", "SW-BRK-1"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "warning[link-to-obsolete]: 224333b9: 'relates' link to SW-BRK-1, which is obsolete \
             (`tyr unlink 224333b9 relates SW-BRK-1`, or link the item that replaced it)"
        ),
        "{}",
        r.stdout
    );
    let unlink = command(&r.stdout, "warning[link-to-obsolete]: 224333b9");
    let unlink: Vec<&str> = unlink.iter().map(String::as_str).collect();
    assert_eq!(tyr(p, &unlink).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        !r.stdout.contains("224333b9: 'relates' link"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="5b7e2d64-0c3a-4f0e-8d7b-6a1e9c2f4b83" type="integrationtest">
/// With `link_text: true`, links without their target's key as text are `stale-link-text`
/// warnings, `check --fix` writes the keys (in Markdown and in comments) without making any
/// link suspect, `link` writes the text, and a renamed key makes the text stale again.
/// <tyr-link type="verifies" target="ff2d1630-6d2f-447a-a646-442353f3ffac"></tyr-link>
/// </tyr-item>
#[test]
fn link_text() {
    let d = example();
    let p = d.path();
    // Without link_text, text a person wrote is kept and not checked.
    let sw = p.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&sw).unwrap();
    let relates = "<tyr-link type=\"relates\" target=\"8b8e724f-75cb-4fca-b665-e6c6a4643fa8\"";
    std::fs::write(
        &sw,
        text.replace(
            &format!("{relates}/>"),
            &format!("{relates}>latency</tyr-link>"),
        ),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors, 0 warnings"), "{}", r.stdout);

    let model = p.join("tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    std::fs::write(&model, format!("{m}link_text: true\n")).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(concat!(
            "warning[stale-link-text]: 224333b9: 'relates' link to SW-BRK-1 has the text ",
            "'latency', but its target's key is SW-BRK-1 (link_text: true; `tyr check --fix` ",
            "writes it)"
        )) && r.stdout.contains(concat!(
            "warning[stale-link-text]: SW-BRK-2: 'refines' link to SYS-BRK-2 has no text; it is ",
            "to carry its target's key, SYS-BRK-2"
        )),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout.contains(
            "requirements/software/brake-sw.md: wrote the target's key as the text of 3 links"
        ) && r.stdout.contains("0 errors, 0 warnings"),
        "{}",
        r.stdout
    );
    let text = std::fs::read_to_string(&sw).unwrap();
    assert!(
        text.contains(&format!("{relates}>SW-BRK-1</tyr-link>")),
        "{text}"
    );
    let cpp = read(p, "tests/test_latency.cpp");
    assert!(
        cpp.contains("reviewed=\"sha256:0db8d3d350108b8d\">SW-BRK-1</tyr-link>"),
        "{cpp}"
    );
    assert!(
        tyr(p, &["review", "--list"])
            .stdout
            .contains("nothing to review")
    );

    assert_eq!(tyr(p, &["link", "SW-BRK-2", "relates", "SW-BRK-1"]).code, 0);
    let text = std::fs::read_to_string(&sw).unwrap();
    assert_eq!(
        text.matches(&format!("{relates}>SW-BRK-1</tyr-link>"))
            .count(),
        2
    );

    assert_eq!(tyr(p, &["set", "SW-BRK-1", "-f", "key=SW-BRK-10"]).code, 0);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "'relates' link to SW-BRK-10 has the text 'SW-BRK-1', but its target's key is SW-BRK-10"
        ),
        "{}",
        r.stdout
    );
    tyr(p, &["check", "--fix"]);
    let text = std::fs::read_to_string(&sw).unwrap();
    assert_eq!(text.matches(">SW-BRK-10</tyr-link>").count(), 2, "{text}");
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
    let close = concat!("reviewed=\"sha256:2ffd28f07a1355b7\"/>\n", "</tyr-item>\n");
    assert!(text.contains(close));
    std::fs::write(
        &sw,
        text.replace(close, "reviewed=\"sha256:2ffd28f07a1355b7\"/>\n"),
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

/// <tyr-item id="3e8d1c47-9b2a-4f65-8c0e-7a4d2b9f6e15" type="integrationtest">
/// `log` and `diff` of the whole project show what commits did to the model, a line each,
/// and the external project's changes, marked with its project; a commit of the repository
/// both share is one entry, also when a clock set wrong dates the commit after it earlier,
/// and the external's uncommitted changes head the log.
/// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn history_of_model_and_externals() {
    let d = tempfile::tempdir().unwrap();
    let top = real_path(d.path());
    if !git(&top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (home, regs) = (top.join("home"), top.join("regs"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&regs).unwrap();
    let model = concat!(
        "id: home\nvcs: git\nexternals:\n  - {id: acme/regs, path: ../regs}\n",
        "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
        "links:\n  - {name: complies_with, from: req, to: 'acme/regs:obligation'}\n"
    );
    std::fs::write(home.join("tyr-model.yaml"), model).unwrap();
    std::fs::write(
        regs.join("tyr-model.yaml"),
        concat!(
            "id: acme/regs\nvcs: git\nitems:\n  - name: obligation\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n"
        ),
    )
    .unwrap();
    let c1 = "aaaaaaaa-0000-4000-8000-000000000002";
    std::fs::write(
        regs.join("regs.md"),
        format!(
            "<tyr-item id=\"{c1}\" type=\"obligation\" key=\"EU-1-C1\">\nThe brake shall hold 18 %.\n</tyr-item>\n"
        ),
    )
    .unwrap();
    std::fs::write(
        home.join("reqs.md"),
        format!(
            "<tyr-item id=\"bbbbbbbb-0000-4000-8000-000000000001\" type=\"req\" key=\"R-1\">\nHold on a slope.\n<tyr-link type=\"complies_with\" target=\"{c1}\" project=\"acme/regs\"/>\n</tyr-item>\n"
        ),
    )
    .unwrap();
    assert!(git(&top, &["init", "-q"]));
    assert!(git(&top, &["add", "-A"]));
    assert!(git_at(
        &top,
        "2026-01-01T10:00:00+00:00",
        &["commit", "-q", "-m", "First"]
    ));
    let amend = |from: &str, to: &str| {
        let text = read(&regs, "regs.md").replace(from, to);
        std::fs::write(regs.join("regs.md"), text).unwrap();
    };
    amend("18 %", "20 %");
    // Commits of the two projects are listed by date.
    assert!(git_at(
        &top,
        "2026-01-02T10:00:00+00:00",
        &["commit", "-q", "-am", "Amend"]
    ));
    std::fs::write(
        home.join("tyr-model.yaml"),
        model.replace(
            "'acme/regs:obligation'}",
            "'acme/regs:obligation', review: true}",
        ),
    )
    .unwrap();
    assert!(git_at(
        &top,
        "2026-01-03T10:00:00+01:00",
        &["commit", "-q", "-am", "Review"]
    ));

    let out = tyr(&home, &["log"]).stdout;
    let lines: Vec<&str> = out.lines().collect();
    assert!(lines[0].contains("Review"), "{out}");
    assert_eq!(
        lines[1].split_whitespace().collect::<Vec<_>>().join(" "),
        "model links[complies_with].review: (none) → true",
        "{out}"
    );
    assert!(lines[2].contains("Amend"), "{out}");
    assert!(
        lines[3].contains("modified")
            && lines[3].contains("EU-1-C1")
            && lines[3].contains("[acme/regs]"),
        "{out}"
    );
    // The first commit, shared by both projects, is one entry with the items of both.
    assert_eq!(out.matches("First").count(), 1, "{out}");
    assert!(
        out.contains("added     R-1") && out.contains("added     EU-1-C1"),
        "{out}"
    );

    let j = tyr(
        &home,
        &[
            "diff", "--base", "HEAD~2", "--head", "HEAD", "--format", "json",
        ],
    )
    .json();
    assert_eq!(
        j["model"][0], "links[complies_with].review: (none) → true",
        "{j}"
    );
    assert_eq!(j["items"][0]["item"]["project"], "acme/regs", "{j}");
    assert_eq!(j["items"][0]["item"]["key"], "EU-1-C1", "{j}");
    let out = tyr(&home, &["diff", "-c", "HEAD~1"]).stdout;
    assert!(out.contains("+The brake shall hold 20 %."), "{out}");

    amend("20 %", "22 %");
    let out = tyr(&home, &["log", "-n", "1"]).stdout;
    assert!(
        out.starts_with("uncommitted changes\n") && out.contains("EU-1-C1"),
        "{out}"
    );

    // A clock set wrong: a commit dated before the one it follows still comes first, and
    // a commit of both projects stays one entry.
    let reqs = read(&home, "reqs.md").replace("Hold on a slope.", "Hold on any slope.");
    std::fs::write(home.join("reqs.md"), reqs).unwrap();
    assert!(git_at(
        &top,
        "2026-01-11T10:00:00+00:00",
        &["commit", "-q", "-am", "Both"]
    ));
    amend("22 %", "24 %");
    assert!(git_at(
        &top,
        "2026-01-09T10:00:00+00:00",
        &["commit", "-q", "-am", "Skewed"]
    ));
    let out = tyr(&home, &["log"]).stdout;
    assert_eq!(out.matches("Both").count(), 1, "{out}");
    assert!(out.find("Skewed") < out.find("Both"), "{out}");
}

/// <tyr-item id="b2c94e1d-6a7f-4d38-9e05-3f8a1c6d7b24" type="integrationtest">
/// Prose added between two items and removed again with an empty `--with` leaves the file
/// as it was: one blank line between the items, not the blank lines of both sides.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// </tyr-item>
#[test]
fn removed_prose_leaves_one_blank_line() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let before = read(p, f);
    let add = [
        "doc",
        f,
        "--add",
        "A paragraph between.",
        "--after",
        "SW-BRK-1",
    ];
    assert_eq!(tyr(p, &add).code, 0);
    assert!(read(p, f).contains("```\n\nA paragraph between.\n\n```xml tyr"));
    let remove = ["doc", f, "--replace", "A paragraph between.", "--with", ""];
    assert_eq!(tyr(p, &remove).code, 0);
    assert_eq!(read(p, f), before);
}

/// <tyr-item id="5b598317-abea-4481-a26a-7e817689cb46" type="integrationtest">
/// Prose that stands twice is refused without `--line`, naming it in the hint; with
/// `--line` the first place on or after that line is replaced, and the other kept.
/// <tyr-link type="verifies" target="6d14081b-caec-4ea3-b2c8-ed3a6ce15e1d"></tyr-link>
/// </tyr-item>
#[test]
fn repeated_prose_chosen_by_line() {
    let d = example();
    let p = d.path();
    let f = "requirements/notes.md";
    std::fs::write(
        p.join(f),
        "# Notes\n\n## Rationale\n\nOne.\n\n## Rationale\n\nTwo.\n",
    )
    .unwrap();
    let edit = |line: Option<&str>| {
        let mut a = vec!["doc", f, "--replace", "## Rationale", "--with", "## Why"];
        if let Some(l) = line {
            a.extend(["--line", l]);
        }
        tyr(p, &a)
    };
    let r = edit(None);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("occurs 2 times") && r.stderr.contains("(`line`)"),
        "{}",
        r.stderr
    );
    assert_eq!(edit(Some("4")).code, 0);
    assert_eq!(
        read(p, f),
        "# Notes\n\n## Rationale\n\nOne.\n\n## Why\n\nTwo.\n"
    );
}

/// <tyr-item id="d7a3f610-2c8e-4b95-a41d-8e6b0c9f3a52" type="integrationtest">
/// Grouped by two fields, the groups of the first field's value stay together, by that
/// value's total, then by count.
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// </tyr-item>
#[test]
fn nested_groups_stay_together() {
    let d = example();
    let j = tyr(
        d.path(),
        &["list", "--group-by", "type,asil", "--format", "json"],
    )
    .json();
    let groups: Vec<String> = j["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            format!(
                "{} {} {}",
                g["values"]["type"], g["values"]["asil"], g["count"]
            )
        })
        .collect();
    assert_eq!(
        groups,
        [
            "\"test\" null 3",
            "\"sw_req\" \"B\" 1",
            "\"sw_req\" \"D\" 1",
            "\"sys_req\" \"B\" 1",
            "\"sys_req\" \"D\" 1",
            "\"note\" null 1"
        ],
        "{j}"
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

/// <tyr-item id="2a9c6e81-5b3f-4d07-9e14-7c8b3f0a6d52" type="integrationtest">
/// `check` ends a list with suspect links with a hint naming the `tyr trace … --down`
/// command that lists the items further down from the item holding the link, in text and
/// as `hint` in JSON; without suspect links there is none.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn suspect_links_point_downstream() {
    let d = example();
    let p = d.path();
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);
    let sys = read(p, "requirements/system/brake.md").replace(
        "when the driver presses the brake pedal",
        "as soon as the driver presses the brake pedal",
    );
    std::fs::write(p.join("requirements/system/brake.md"), sys).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(
            "2 suspect links: items further down may need a look too \
             (`tyr trace KEY --down` for 1cb97a70, SW-BRK-1)"
        ),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["check", "--format", "json"]).json();
    assert!(
        j["hint"]
            .as_str()
            .unwrap()
            .contains("for 1cb97a70, SW-BRK-1"),
        "{j}"
    );
}

/// <tyr-item id="81620f4f-2097-44c4-8caf-0ba452ade6e4" type="integrationtest">
/// `link --unreviewed` writes a link of a reviewed type without a fingerprint, says so with
/// the `tyr review` that confirms it, and `check` reports it unreviewed until `review`; the default writes the
/// fingerprint; it has no effect on a type without review nor on an existing link.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn link_unreviewed() {
    let d = example();
    let p = d.path();
    let f = "requirements/software/brake-sw.md";
    let r = tyr(
        p,
        &["link", "--unreviewed", "SW-BRK-2", "refines", "SYS-BRK-1"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("Brake on pedal press (unreviewed)")
            && r.stdout.contains("warning[unreviewed-link]: 'refines' link to SYS-BRK-1 has not been reviewed (`tyr review SW-BRK-2`)"),
        "{}",
        r.stdout
    );
    let sys1 = "7712bd70-d5e9-4d9f-92a2-e1c40e5490e6";
    let tag = format!("<tyr-link type=\"refines\" target=\"{sys1}\"/>");
    assert!(read(p, f).contains(&tag), "{}", read(p, f));
    let j = tyr(
        p,
        &[
            "link",
            "--unreviewed",
            "SW-BRK-2",
            "refines",
            "SYS-BRK-1",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(j["changed"], false, "{j}");
    assert!(
        j.get("unreviewed").is_none(),
        "an existing link stays as it is: {j}"
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains("warning[unreviewed-link]: SW-BRK-2: 'refines' link to SYS-BRK-1"),
        "{}",
        r.stdout
    );
    assert_eq!(tyr(p, &["review", "SW-BRK-2", "--to", "SYS-BRK-1"]).code, 0);
    assert!(!tyr(p, &["check"]).stdout.contains("unreviewed-link"));

    // The default records the target; a type without review is the same either way.
    let r = tyr(
        p,
        &[
            "link",
            "SW-BRK-1",
            "refines",
            "SYS-BRK-2",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(r["reviewed"], true, "{r}");
    let r = tyr(
        p,
        &[
            "link",
            "--unreviewed",
            "SW-BRK-2",
            "relates",
            "SW-BRK-1",
            "--format",
            "json",
        ],
    )
    .json();
    assert_eq!(r["changed"], true, "{r}");
    assert!(
        r.get("unreviewed").is_none() && r.get("reviewed").is_none(),
        "{r}"
    );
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
    assert!(out.contains("moved: SW-BRK-2"), "{out}");
    assert!(
        out.contains("(requirements/software/brake-sw.md:4)"),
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
            "goes after another",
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

/// <tyr-item id="7347c72c-f1cf-4b56-a5de-c63904462d0a" type="integrationtest">
/// `tyr doc FILE --move HEADING` moves a section with what it holds before or after a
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
    assert!(read(p, "requirements/other.md").starts_with("## Not yet approved"));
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
    // A section that is not there.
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

    // A setext heading ends a section; the first heading counts after a byte order mark.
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
    // Refused: next to what the section holds; where the items' type may not be.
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
    assert!(out.contains("warning[stale]"), "{out}");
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

/// <tyr-item id="9626e747-285e-4540-88b2-5f6b4f4e4f48" type="integrationtest">
/// A link of a reviewed type to an obsolete item, written by `link` or by `create`, gets no
/// fingerprint and is not said to be reviewed: `review` does not review one either.
/// <tyr-link type="verifies" target="793fbe5e-46d2-452f-97af-031b20f455b0"></tyr-link>
/// </tyr-item>
#[test]
fn no_fingerprint_on_a_link_to_an_obsolete_item() {
    let d = example();
    let p = d.path();
    let ok = |args: &[&str]| {
        let r = tyr(p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    ok(&["obsolete", "SYS-BRK-2"]);
    let out = ok(&["link", "SW-BRK-1", "refines", "SYS-BRK-2"]);
    assert!(
        !out.contains("reviewed") && out.contains("warning[link-to-obsolete]"),
        "{out}"
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "-f",
            "key=SW-BRK-9",
            "-f",
            "asil=B",
            "--title",
            "Nine",
            "--text",
            "The software shall blink.",
            "-l",
            "refines=SYS-BRK-2",
        ],
    );
    assert_ne!(r.code, 2, "{}", r.stderr);
    let text = read(p, "requirements/software/brake-sw.md");
    let new = "<tyr-link type=\"refines\" target=\"90d90628-8b5a-426d-8caf-9f707e50f4ff\"/>";
    assert_eq!(text.matches(new).count(), 2, "{text}");
    let check = tyr(p, &["check"]).stdout;
    assert!(!check.contains("unreviewed-link"), "{check}");
}

/// <tyr-item id="8b768b9b-06eb-4885-978b-536c062d67cc" type="integrationtest">
/// `tyr log` stops at its depth and says how far back it read and how to go on; the
/// answers read one after another with `--next` list what one long answer lists, for the
/// project (an external project's commits in the same repository interleaved) and for an
/// item, with a filter too, also when a commit is made in between and when the item's
/// file moved since; a depth of 0 gives no commit and a `next` from the newest; the last
/// answer gives no `next`; a `next` tyr did not give, one for another log, or one of
/// another repository, is refused.
/// <tyr-link type="verifies" target="7812c71b-bf8a-4ef0-aa2d-f39ada53e196"></tyr-link>
/// <tyr-link type="verifies" target="06f582b8-bc8f-4e29-963b-3ce5fba1cb67"></tyr-link>
/// <tyr-link type="verifies" target="913dddf3-1468-464f-b49e-7a8fe91f86e2"></tyr-link>
/// </tyr-item>
#[test]
fn log_goes_on_where_it_stopped() {
    let d = example();
    let (top, p) = (d.top(), d.path());
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    // One repository for both projects: the customer's commits are listed too.
    assert!(git(top, &["init", "-q"]));
    assert!(git(top, &["add", "-A"]));
    assert!(git(top, &["commit", "-q", "-m", "First"]));
    let edit = |dir: &std::path::Path, file: &str, from: &str, to: &str| {
        let text = read(dir, file);
        assert!(text.contains(from), "no '{from}' in {file}");
        std::fs::write(dir.join(file), text.replacen(from, to, 1)).unwrap();
    };
    let customer = top.join("brake-customer-reqs");
    // Changes to SYS-BRK-1, to a customer requirement and to no item, in turn.
    let mut last = [String::new(), String::new()];
    for n in 0..12 {
        let k = n % 3;
        if k == 2 {
            std::fs::write(p.join("notes.txt"), format!("{n}\n")).unwrap();
        } else {
            let (dir, file) = if k == 0 {
                (p, "requirements/system/brake.md")
            } else {
                (customer.as_path(), "requirements/customer.md")
            };
            let to = format!(" ({n})");
            edit(
                dir,
                file,
                &format!("the brake pedal{}.", last[k]),
                &format!("the brake pedal{to}."),
            );
            last[k] = to;
        }
        assert!(git(top, &["add", "-A"]));
        assert!(git(top, &["commit", "-q", "-m", &format!("Change {n}")]));
    }
    let ids = |j: &serde_json::Value| -> Vec<String> {
        (j["commits"].as_array().unwrap().iter())
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect()
    };
    // All of it, then page by page: the same commits.
    let pages = |first: &[&str]| -> Vec<String> {
        let mut all = Vec::new();
        let mut next: Option<String> = None;
        for _ in 0..50 {
            let mut args: Vec<&str> = first.to_vec();
            args.extend(["--format", "json"]);
            if let Some(n) = &next {
                args.extend(["--next", n.as_str()]);
            }
            let j = tyr(p, &args).json();
            all.extend(ids(&j));
            match j["next"].as_str() {
                Some(n) => next = Some(n.to_string()),
                None => return all,
            }
        }
        panic!("the log did not end");
    };
    let full = ids(&tyr(
        p,
        &["log", "--depth", "all", "-n", "100", "--format", "json"],
    )
    .json());
    assert_eq!(full.len(), 9, "{full:?}");
    assert_eq!(pages(&["log", "--depth", "3", "-n", "100"]), full);
    assert_eq!(pages(&["log", "--depth", "100", "-n", "2"]), full);
    assert_eq!(pages(&["log", "--depth", "1", "-n", "1"]), full);
    let item = ids(&tyr(
        p,
        &["log", "SYS-BRK-1", "--depth", "all", "--format", "json"],
    )
    .json());
    assert_eq!(item.len(), 5, "{item:?}");
    assert_eq!(pages(&["log", "SYS-BRK-1", "--depth", "2"]), item);
    // With a filter, also with the whole history (more than git counts).
    let text = ids(&tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "--only",
            "text",
            "--depth",
            "all",
            "--format",
            "json",
        ],
    )
    .json());
    assert!(!text.is_empty() && text.len() <= item.len(), "{text:?}");
    assert_eq!(
        pages(&["log", "SYS-BRK-1", "--only", "text", "-n", "1"]),
        text
    );
    // Its last commit listed, the history ends: no `next` for an empty answer.
    let n = text.len().to_string();
    let j = tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "--only",
            "text",
            "-n",
            &n,
            "--format",
            "json",
        ],
    )
    .json();
    assert!(j["next"].is_null(), "{j}");
    // An item's log goes on in the file it was in, though the item moved since.
    let j = tyr(p, &["log", "SYS-BRK-1", "-n", "1", "--format", "json"]).json();
    let mut moved = ids(&j);
    let item_next = j["next"].as_str().unwrap().to_string();

    // The text says how far back it read and how to go on.
    let r = tyr(p, &["log", "--depth", "3"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("History read back to "), "{}", r.stdout);
    assert!(r.stdout.contains("(3 commits looked at)"), "{}", r.stdout);
    assert!(
        r.stdout.contains("the same command with `--next ") && r.stdout.contains("`--depth all`"),
        "{}",
        r.stdout
    );
    assert!(!tyr(p, &["log", "--depth", "all"]).stdout.contains("--next"));
    // A depth of 0 looks at no commit; its `next` starts at the newest.
    let j = tyr(p, &["log", "--depth", "0", "--format", "json"]).json();
    assert_eq!(
        (j["looked_at"].as_u64(), ids(&j).len()),
        (Some(0), 0),
        "{j}"
    );
    let zero = j["next"].as_str().unwrap().to_string();
    let j = tyr(p, &["log", "-n", "1", "--next", &zero, "--format", "json"]).json();
    assert_eq!(ids(&j)[..], full[..1], "{j}");
    let r = tyr(p, &["log", "--depth", "0"]);
    assert!(
        r.stdout.contains("No commit looked at (a depth of 0).")
            && !r.stdout.contains("No commit changed"),
        "{}",
        r.stdout
    );
    // With a depth of 0, `next` would not read on: refused.
    let r = tyr(p, &["log", "--depth", "0", "--next", &zero]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(r.stderr.contains("leave the depth out"), "{}", r.stderr);

    // A commit made between two answers changes nothing in the second.
    let j = tyr(p, &["log", "--depth", "4", "--format", "json"]).json();
    let mut both = ids(&j);
    let next = j["next"].as_str().unwrap().to_string();
    edit(
        p,
        "requirements/system/brake.md",
        "the brake pedal",
        "the pedal",
    );
    assert!(git(top, &["commit", "-q", "-am", "Meanwhile"]));
    let j = tyr(
        p,
        &[
            "log", "--depth", "all", "-n", "100", "--next", &next, "--format", "json",
        ],
    )
    .json();
    assert!(
        j["working_tree"].as_array().is_none_or(|w| w.is_empty()),
        "{j}"
    );
    both.extend(ids(&j));
    assert_eq!(both, full);
    assert!(git(
        p,
        &[
            "mv",
            "requirements/system/brake.md",
            "requirements/system/brakes.md"
        ]
    ));
    assert!(git(top, &["commit", "-q", "-m", "Moved"]));
    let j = tyr(
        p,
        &[
            "log",
            "SYS-BRK-1",
            "--depth",
            "all",
            "--next",
            &item_next,
            "--format",
            "json",
        ],
    )
    .json();
    moved.extend(ids(&j));
    assert_eq!(moved, item);

    // A `next` of another repository is refused, not an empty history.
    let other = example();
    let o = other.path();
    let model = read(o, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(o.join("tyr-model.yaml"), model).unwrap();
    assert!(git(o, &["init", "-q"]));
    assert!(git(o, &["add", "-A"]));
    assert!(git(o, &["commit", "-q", "-m", "Elsewhere"]));
    edit(
        o,
        "requirements/system/brake.md",
        "the brake pedal",
        "the pedal",
    );
    assert!(git(o, &["commit", "-q", "-am", "Elsewhere too"]));
    let j = tyr(o, &["log", "-n", "1", "--format", "json"]).json();
    let elsewhere = j["next"].as_str().unwrap().to_string();
    let r = tyr(p, &["log", "-n", "1", "--next", &elsewhere]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("is not in this repository") && r.stderr.contains("without `--next`"),
        "{}",
        r.stderr
    );

    // Refused: a next tyr did not give, one for another log.
    let r = tyr(p, &["log", "--next", "nonsense"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("run `tyr log` again without `--next`"),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["log", "SYS-BRK-1", "--next", &next]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("is for another log"), "{}", r.stderr);
}

/// <tyr-item id="9b9919fb-909a-4479-b94b-18ee3cf4e62a" type="integrationtest">
/// Documents with fields: the model declares them under `documents:`, `tyr set PATH`
/// (also from a subdirectory, and on a file that is no document yet) writes them into a
/// `<tyr-doc>` (added below a heading, after front matter, and in a source file), checks
/// uniqueness among documents and tells what the write changed, `tyr check` reports
/// unknown, invalid and missing ones and bad ids, `tyr list --type tyr-doc` lists,
/// selects, filters, counts (`1 item`) and queries documents, a query of items sees
/// `doc`, and `tyr show` and `tyr doc` name the fields (also of a document without items).
/// <tyr-link type="verifies" target="20770f89-fb25-44a2-94f9-9e8cddede19d"></tyr-link>
/// <tyr-link type="verifies" target="07c34bad-d990-4338-913a-ce915300d82f"></tyr-link>
/// <tyr-link type="verifies" target="caa36905-40d6-4f87-8f99-8dde42ceb3e5"></tyr-link>
/// <tyr-link type="verifies" target="bbbdefa5-8f88-4a56-b7b0-9cd1e274008d"></tyr-link>
/// <tyr-link type="verifies" target="c8834e29-f366-454a-916d-da304297b361"></tyr-link>
/// <tyr-link type="verifies" target="3933be23-2291-4da6-a465-58662a06b0be"></tyr-link>
/// </tyr-item>
#[test]
fn documents_with_fields() {
    let d = example();
    let p = d.path();
    let sys = "requirements/system/brake.md";
    // From a model without `documents:` (the example's taken out, with its tag).
    let example_model = read(p, "tyr-model.yaml");
    let start = example_model.find("# Fields of the documents").unwrap();
    let end = example_model
        .find("# How the Document perspective")
        .unwrap();
    let model = format!("{}{}", &example_model[..start], &example_model[end..]);
    std::fs::write(path(p, "tyr-model.yaml"), &model).unwrap();
    let tag = "```xml tyr\n<tyr-doc owner=\"Brake team\" status=\"approved\"/>\n```\n\n";
    let text = read(p, sys);
    assert!(text.contains(tag), "{text}");
    std::fs::write(path(p, sys), text.replace(tag, "")).unwrap();

    // Without `documents:`, a document has no fields to set.
    let r = tyr(p, &["set", sys, "owner=ana"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("the model gives them none"),
        "{}",
        r.stderr
    );

    // The model declares them; names of tyr's own and built-in fields are refused.
    for (bad, msg) in [
        (
            "links:\n  - {name: tyr-x, from: sys_req, to: sw_req}\n",
            "names starting with 'tyr-' are tyr's own",
        ),
        (
            "documents:\n  fields:\n    - {name: dir, type: string}\n",
            "documents have it built in",
        ),
        (
            "documents:\n  fields:\n    - {name: doc, type: string}\n",
            "the name is reserved",
        ),
    ] {
        let text = match bad.strip_prefix("links:\n") {
            Some(rule) => model.replacen("links:\n", &format!("links:\n{rule}"), 1),
            None => format!("{model}\n{bad}"),
        };
        std::fs::write(path(p, "tyr-model.yaml"), text).unwrap();
        let r = tyr(p, &["check"]);
        assert!(r.stderr.contains(msg), "{bad}: {}", r.stderr);
    }
    std::fs::write(
        path(p, "tyr-model.yaml"),
        format!(
            "{model}\ndocuments:\n  fields:\n    - {{name: owner, type: string, required: true}}\n    - {{name: state, type: {{type: enum, values: [draft, released]}}}}\n  paths: [\"requirements/system/**\"]\n"
        ),
    )
    .unwrap();
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout.contains("documents (tyr-doc; built in: name, key, dir):\n  required fields under requirements/system/**\n    owner: string (required)\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["model", "--format", "json"]).json();
    assert_eq!(j["documents"]["fields"][0]["name"], "owner", "{j}");

    // A required field missing; `set` writes the tag below the first heading.
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains(&format!(
            "{sys}:1:1: error[missing-field]: required field 'owner' (string) is missing"
        )),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["set", sys, "owner=ana", "state=draft"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, sys).starts_with(
            "# System requirements: braking\n\n```xml tyr\n<tyr-doc owner=\"ana\" state=\"draft\"/>\n```\n\n"
        ),
        "{}",
        read(p, sys)
    );
    let r = tyr(p, &["set", sys, "state=released"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sys).contains("<tyr-doc owner=\"ana\" state=\"released\"/>"));
    for (args, msg) in [
        (vec!["set", sys, "state=gone"], "field 'state'"),
        (
            vec!["set", sys, "owner="],
            "is required and cannot be removed",
        ),
        (vec!["set", sys, "dir=x"], "is a document's own"),
        (
            vec!["set", sys, "--title", "T"],
            "a document's title and text",
        ),
    ] {
        let r = tyr(p, &args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.stderr.contains(msg), "{args:?}: {}", r.stderr);
    }
    // In a source file, in a line comment at the top.
    let r = tyr(p, &["set", "src/lib.rs", "state=draft"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        read(p, "src/lib.rs").starts_with("// <tyr-doc state=\"draft\"/>\n"),
        "{}",
        read(p, "src/lib.rs")
    );
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("missing-field"), "{}", r.stdout);

    // Lists and queries of documents, and of items by their document.
    let j = tyr(p, &["list", "--type", "tyr-doc", "--format", "json"]).json();
    let keys: Vec<&str> = (j["items"].as_array().unwrap().iter())
        .map(|i| i["key"].as_str().unwrap())
        .collect();
    assert!(keys.contains(&sys) && keys.contains(&"src/lib.rs"), "{j}");
    assert!(
        j["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|i| i["type"] == "tyr-doc")
    );
    let r = tyr(
        p,
        &[
            "list",
            "--type",
            "tyr-doc",
            "-q",
            "state == \"draft\"",
            "--select",
            "key,name,dir,state",
        ],
    );
    assert_eq!(r.stdout, "src/lib.rs\tlib.rs\tsrc\tdraft\n");
    let r = tyr(
        p,
        &[
            "list",
            "--type",
            "tyr-doc",
            "--field",
            "owner=ana",
            "--count",
        ],
    );
    // One item: said in the singular.
    assert_eq!(r.stdout, "1 item\n");
    let r = tyr(
        p,
        &["list", "-q", "doc.owner == \"ana\"", "--select", "key"],
    );
    assert_eq!(r.stdout, "SYS-BRK-1\nSYS-BRK-2\n");
    let r = tyr(
        p,
        &[
            "list", "--type", "tyr-doc", "--field", "dir=src", "--select", "key",
        ],
    );
    assert_eq!(r.stdout, "src/lib.rs\n");
    for args in [
        vec!["list", "--type", "tyr-doc", "--type", "sys_req"],
        vec!["list", "--type", "tyr-doc", "--linked-to", "SYS-BRK-1"],
        vec!["list", "--type", "tyr-doc", "--field", "nope=1"],
    ] {
        assert_eq!(tyr(p, &args).code, 2, "{args:?}");
    }

    // A path from the current directory; a file that is no document yet becomes one.
    let r = tyr(
        &p.join("requirements/system"),
        &["set", "brake.md", "state=draft"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, sys).contains("<tyr-doc owner=\"ana\" state=\"draft\"/>"));
    std::fs::write(
        path(p, "requirements/system/notes.md"),
        "---\ntitle: Notes\n---\nNotes\n=====\n\nText.\n",
    )
    .unwrap();
    let r = tyr(p, &["set", "requirements/system/notes.md", "owner=bo"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        read(p, "requirements/system/notes.md"),
        "---\ntitle: Notes\n---\nNotes\n=====\n\n```xml tyr\n<tyr-doc owner=\"bo\"/>\n```\n\nText.\n"
    );
    // A document without items is shown by `doc` with its fields.
    let r = tyr(p, &["doc", "requirements/system/notes.md"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("owner=bo\nno items\n"), "{}", r.stdout);
    std::fs::remove_file(path(p, "requirements/system/notes.md")).unwrap();
    let r = tyr(p, &["set", sys, "state=released"]);
    assert_eq!(r.code, 0, "{}", r.stderr);

    // `show` and `doc` name the fields.
    let r = tyr(p, &["show", "SYS-BRK-1"]);
    assert!(
        r.stdout
            .contains("document: System requirements: braking  owner=ana  state=released\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json();
    assert_eq!(j["doc"]["key"], sys, "{j}");
    assert_eq!(j["doc"]["fields"]["owner"], "ana", "{j}");
    let r = tyr(p, &["doc"]);
    assert!(
        r.stdout.contains("2 items  owner=ana  state=released\n"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["doc", sys, "--outline"]);
    assert!(
        r.stdout
            .starts_with(&format!("{sys}\nowner=ana  state=released\n\n")),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["doc", sys]);
    assert!(
        r.stdout.starts_with("owner=ana  state=released\n\n"),
        "{}",
        r.stdout
    );
    let j = tyr(p, &["doc", sys, "--format", "json"]).json();
    assert_eq!(j["fields"]["state"], "released", "{j}");

    // A unique field is unique among documents; a written tag that moves lines is told.
    let m = read(p, "tyr-model.yaml").replace(
        "{name: owner, type: string, required: true}",
        "{name: owner, type: string, required: true}\n    - {name: code, type: string, unique: true}",
    );
    std::fs::write(path(p, "tyr-model.yaml"), m).unwrap();
    assert_eq!(tyr(p, &["set", sys, "code=A"]).code, 0);
    let r = tyr(p, &["set", "src/lib.rs", "code=A"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr
            .contains(&format!("'A' is used by the document {sys}")),
        "{}",
        r.stderr
    );
    let r = tyr(p, &["set", "tests/test_latency.cpp", "code=B"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("warning[stale]"), "{}", r.stdout);

    // Checks of the tag: unknown and invalid fields, ids, and links to documents.
    let text = read(p, sys).replace(
        "<tyr-doc owner=\"ana\" state=\"released\" code=\"A\"/>",
        "<tyr-doc id=\"nope\" owner=\"ana\" state=\"gone\" layout=\"x\"/>",
    );
    std::fs::write(path(p, sys), &text).unwrap();
    let r = tyr(p, &["check"]);
    for want in [
        "error[invalid-id]: id 'nope' is not a UUID",
        "error[invalid-field-value]: field 'state'",
        "error[unknown-field]: unknown field 'layout' for tyr-doc (known: owner, code, state); the layout is named by tyr-layout=\"…\"",
    ] {
        assert!(r.stdout.contains(want), "{want}: {}", r.stdout);
    }
    let id = tyr(p, &["show", "SYS-BRK-1", "--format", "json"]).json()["id"]
        .as_str()
        .unwrap()
        .to_string();
    std::fs::write(
        path(p, sys),
        text.replace("id=\"nope\"", &format!("id=\"{id}\""))
            .replace(" state=\"gone\" layout=\"x\"", ""),
    )
    .unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout
            .contains(&format!("error[duplicate-id]: id {}", &id[..8])),
        "{}",
        r.stdout
    );
}

/// The brake example with a document field `domain`, an item field `sequence` and three
/// derived fields on software requirements: a key-like `ref`, a number and a text.
fn derived_example() -> Example {
    let ex = example();
    let model = ex.path().join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap();
    let text = text
        .replace(
            "      - {name: latency_ms, type: {type: float, min: 0}}\n",
            concat!(
                "      - {name: latency_ms, type: {type: float, min: 0}}\n",
                "      - {name: sequence, type: int}\n",
                "      - {name: ref, derive: 'COMB-{doc.domain}-{pad(sequence, 3)}', unique: true}\n",
                "      - {name: budget, type: float, derive: '{latency_ms * 2 + sequence}'}\n",
                "      - {name: label, derive: '{asil + \"/\" + status}'}\n",
            ),
        )
        .replace(
            "    - {name: owner, type: string}\n",
            "    - {name: owner, type: string}\n    - {name: domain, type: string}\n",
        );
    std::fs::write(&model, text).unwrap();
    let p = ex.path();
    assert_eq!(
        tyr(
            p,
            &["set", "requirements/software/brake-sw.md", "domain=BRK"]
        )
        .code,
        0
    );
    assert_eq!(tyr(p, &["set", "SW-BRK-1", "sequence=7"]).code, 0);
    assert_eq!(tyr(p, &["set", "SW-BRK-2", "sequence=12"]).code, 0);
    ex
}

/// <tyr-item id="3a8e5c1f-9b2d-4e70-8f46-2c7d1a9e5b03" type="integrationtest">
/// Derived values are read like stored ones: by `list` (select and query), `show` (JSON
/// `derived`, text `name =`) and `tyr model`; a change to the document's field changes them
/// without a change to the items.
/// <tyr-link type="verifies" target="05c2220d-d174-437a-a0d3-4c2d3b1c4648"></tyr-link>
/// </tyr-item>
#[test]
fn derived_values_read_like_stored_ones() {
    let ex = derived_example();
    let p = ex.path();
    let r = tyr(
        p,
        &[
            "list",
            "--type",
            "sw_req",
            "--select",
            "key,ref,budget,label",
        ],
    );
    assert_eq!(
        r.stdout, "SW-BRK-1\tCOMB-BRK-007\t27.0\tD/approved\nSW-BRK-2\tCOMB-BRK-012\t-\tB/draft\n",
        "{}",
        r.stderr
    );
    let r = tyr(p, &["list", "--query", "budget > 20.0", "--select", "key"]);
    assert_eq!(r.stdout, "SW-BRK-1\n");
    let j = tyr(p, &["show", "SW-BRK-1", "--format", "json"]).json();
    assert_eq!(j["fields"]["ref"], json!("COMB-BRK-007"));
    assert_eq!(j["derived"], json!(["ref", "budget", "label"]));
    let r = tyr(p, &["show", "SW-BRK-1"]);
    assert!(
        r.stdout.contains("\n  ref =       COMB-BRK-007\n"),
        "{}",
        r.stdout
    );
    assert!(r.stdout.contains("\n  sequence:   7\n"), "{}", r.stdout);
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout
            .contains("ref: derived: COMB-{doc.domain}-{pad(sequence, 3)} (unique)"),
        "{}",
        r.stdout
    );
    let before = read(p, "requirements/software/brake-sw.md");
    tyr(
        p,
        &["set", "requirements/software/brake-sw.md", "domain=CHS"],
    );
    let after = read(p, "requirements/software/brake-sw.md");
    assert_eq!(
        before.replace("domain=\"BRK\"", "domain=\"CHS\""),
        after,
        "only the document's field changed"
    );
    let r = tyr(
        p,
        &[
            "list",
            "--query",
            "ref.startsWith(\"COMB-CHS\")",
            "--select",
            "ref",
        ],
    );
    assert_eq!(r.stdout, "COMB-CHS-007\nCOMB-CHS-012\n");
    let r = tyr(p, &["info"]);
    assert!(r.stdout.contains(", derived values "), "{}", r.stdout);
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("0 errors"), "{}", r.stdout);
    // A reference may name an item by a derived key; writing its id instead changes no
    // review fingerprint, so a reviewed link stays as it is.
    let r = tyr(
        p,
        &[
            "set",
            "SW-BRK-1",
            "--replace",
            "within 10 ms",
            "--with",
            "within 10 ms, as <tyr-ref target=\"COMB-CHS-012\"/> needs",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    tyr(p, &["review", "1cb97a70", "--to", "SW-BRK-1"]);
    let r = tyr(p, &["check"]);
    assert!(r.stdout.contains("names SW-BRK-2 by key"), "{}", r.stdout);
    tyr(p, &["check", "--fix"]);
    assert!(
        read(p, "requirements/software/brake-sw.md")
            .contains("<tyr-ref target=\"53f01fb8-6050-41b0-82f1-4868135b4f67\">[SW-BRK-2]")
    );
    let r = tyr(p, &["check"]);
    assert!(!r.stdout.contains("to SW-BRK-1 is suspect"), "{}", r.stdout);
}

/// <tyr-item id="c7f2a9d4-1e6b-4038-95ac-7b3e0d2f8c61" type="integrationtest">
/// Derived fields are never written: `set` and `create` refuse them with the fields to
/// set instead; `check` reports a written one (`--fix` removes it), one that cannot be
/// computed and a derived unique value two items share.
/// <tyr-link type="verifies" target="9286a9e8-96a3-4909-a4e0-a84845168d3f"></tyr-link>
/// </tyr-item>
#[test]
fn derived_fields_are_never_written() {
    let ex = derived_example();
    let p = ex.path();
    let r = tyr(p, &["set", "SW-BRK-1", "ref=X"]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains(
            "field 'ref' is derived (COMB-{doc.domain}-{pad(sequence, 3)}), never written; set the document's domain or sequence instead"
        ),
        "{}",
        r.stderr
    );
    let r = tyr(
        p,
        &[
            "create",
            "sw_req",
            "requirements/software/brake-sw.md",
            "--title",
            "T",
            "-f",
            "asil=A",
            "-f",
            "key=SW-BRK-9",
            "-f",
            "budget=1",
        ],
    );
    assert!(
        r.stderr.contains("field 'budget' is derived"),
        "{}",
        r.stderr
    );

    // Written by hand: an error, which --fix removes.
    let f = "requirements/software/brake-sw.md";
    let text = read(p, f).replace(
        "type=\"sw_req\" asil=\"B\" status=\"draft\"",
        "type=\"sw_req\" asil=\"B\" status=\"draft\" label=\"x\"",
    );
    std::fs::write(path(p, f), &text).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[written-derived-field]: SW-BRK-2: field 'label' is derived ({asil + \"/\" + status}): the value written here is ignored; remove it"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["check", "--fix"]);
    assert!(
        r.stdout.contains(&format!(
            "{f}: removed 1 value written under a derived field's name"
        )),
        "{}",
        r.stdout
    );
    assert!(!read(p, f).contains("label="));

    // The same derived unique value twice; and one that cannot be computed.
    tyr(p, &["set", "SW-BRK-2", "sequence=7"]);
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("error[duplicate-unique-value]: SW-BRK-2: derived field 'ref' must be unique, but 'COMB-BRK-007' is also used by 8b8e724f at"),
        "{}",
        r.stdout
    );
    let model = path(p, "tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap().replace(
        "'{latency_ms * 2 + sequence}'",
        "'{latency_ms / (sequence - 7.0)}'",
    );
    std::fs::write(&model, m).unwrap();
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("SW-BRK-1: derived field 'budget' "),
        "{}",
        r.stdout
    );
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

/// <tyr-item id="7ac2fd0b-b130-438b-87fa-1ad68097a034" type="integrationtest">
/// `obsolete`, `delete` and `doc --replace` answer what they changed in the check: a
/// reference to the item now obsolete, the reference a forced delete left dangling, a
/// reference written by key; `delete` without `--force` is refused, naming the reference
/// and the command that removes it, and an item in a source file is refused before that.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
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
    let r = tyr(p, &["delete", "a40ea637"]);
    assert!(
        r.stderr.contains("a40ea637 is in a source file") && !r.stderr.contains("--force"),
        "{}",
        r.stderr
    );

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

/// <tyr-item id="039834b2-2fea-4691-8496-7e65b1210813" type="integrationtest">
/// An external project's item that changed is compared through the repository that holds
/// it: `diff ITEM --base` from this project and `--project ID diff` show the change,
/// `diff ITEM` names the commit that changed it last, and `review --list` names the version its suspect link was reviewed against; `--project ID`
/// `log` and `impact` read the same repository. Without version control in this project,
/// the item is compared in the external project's own.
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn external_item_diffed_through_its_repository() {
    let d = example();
    let p = d.path();
    let top = d.top();
    if !git(top, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    assert!(git(top, &["init", "-q"]));
    assert!(git(top, &["add", "-A"]));
    assert!(git(top, &["commit", "-q", "-m", "First"]));
    let r = tyr(
        p,
        &[
            "--project",
            "brake-customer-reqs",
            "set",
            "CUS-BRK-2",
            "--replace",
            "150 ms",
            "--with",
            "120 ms",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(git(top, &["commit", "-q", "-am", "Amend"]));

    let r = tyr(p, &["diff", "CUS-BRK-2", "--base", "HEAD~1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout.contains("modified  CUS-BRK-2")
            && r.stdout
                .contains("-The brakes shall start to act no later than 150 ms")
            && r.stdout
                .contains("+The brakes shall start to act no later than 120 ms"),
        "{}",
        r.stdout
    );
    let r = tyr(
        p,
        &[
            "--project",
            "brake-customer-reqs",
            "diff",
            "--base",
            "HEAD~1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("modified  CUS-BRK-2"), "{}", r.stdout);
    // Since the last commit nothing changed: the commit that changed it last is named.
    let r = tyr(p, &["diff", "CUS-BRK-2"]);
    assert!(
        r.stdout.contains("CUS-BRK-2 has no uncommitted changes") && r.stdout.contains("Amend"),
        "{}",
        r.stdout
    );

    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let l = &j["links"][0];
    assert_eq!(l["target"]["key"], "CUS-BRK-2", "{j}");
    assert_eq!(l["state"], "suspect", "{j}");
    assert_eq!(l["reviewed_version"]["summary"], "First", "{j}");

    // The external project's log and impact read the same repository.
    let ext = |args: &[&str]| {
        let mut a = vec!["--project", "brake-customer-reqs"];
        a.extend(args);
        let r = tyr(p, &a);
        assert_eq!(r.code, 0, "{}", r.stderr);
        r.stdout
    };
    let log = ext(&["log", "CUS-BRK-2"]);
    assert!(log.contains("Amend"), "{log}");
    assert!(ext(&["log"]).contains("Amend"));
    let impact = ext(&["impact", "--base", "HEAD~1"]);
    assert!(impact.contains("CUS-BRK-2"), "{impact}");

    // This project without version control: the external project's item is compared in
    // the external project's own repository, its revisions named.
    let d = example();
    let p = d.path();
    let lib = d.top().join("brake-customer-reqs");
    let model = read(&lib, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(lib.join("tyr-model.yaml"), model).unwrap();
    assert!(git(&lib, &["init", "-q"]));
    assert!(git(&lib, &["add", "-A"]));
    assert!(git(&lib, &["commit", "-q", "-m", "First"]));
    let f = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&lib, &["commit", "-q", "-am", "Amend"]));
    let r = tyr(p, &["diff", "CUS-BRK-2", "--base", "HEAD~1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .contains("+The brakes shall start to act no later than 120 ms"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="d1a7a39b-5a44-40f6-8378-d2fa30321355" type="integrationtest">
/// An external project in a repository of its own: the command `review --list` hints at
/// for a suspect link to its item runs and shows the change, the JSON gives the version
/// reviewed from that repository, and a version of this project's history given with
/// the item is refused with the reason.
/// <tyr-link type="verifies" target="9da51da3-2803-4f55-abad-cd6ce59057d0"></tyr-link>
/// </tyr-item>
#[test]
fn review_diff_of_an_external_in_another_repository() {
    let d = example();
    let p = d.path();
    let lib = d.top().join("brake-customer-reqs");
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    for dir in [p, lib.as_path()] {
        assert!(git(dir, &["init", "-q"]));
        assert!(git(dir, &["add", "-A"]));
        assert!(git(dir, &["commit", "-q", "-m", "First"]));
    }
    let f = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&lib, &["commit", "-q", "-am", "Amend"]));
    let rev_parse = |dir: &std::path::Path, rev: &str| {
        let o = tyr_core::vcs::command_outside_repository("git")
            .args(["rev-parse", rev])
            .current_dir(dir)
            .output()
            .unwrap();
        String::from_utf8(o.stdout).unwrap().trim().to_string()
    };

    // The hint's command, run as given.
    let r = tyr(p, &["review", "--list"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let start = r
        .stderr
        .find("`tyr diff CUS-BRK-2 --base ")
        .expect(&r.stderr)
        + 1;
    let hint = &r.stderr[start..start + r.stderr[start..].find('`').unwrap()];
    let words: Vec<&str> = hint.split(' ').skip(1).collect();
    let r = tyr(p, &words);
    assert_eq!(r.code, 0, "{hint}: {}", r.stderr);
    assert!(
        r.stdout.contains("modified  CUS-BRK-2")
            && r.stdout
                .contains("+The brakes shall start to act no later than 120 ms"),
        "{}",
        r.stdout
    );

    let j = tyr(p, &["review", "--list", "--format", "json"]).json();
    let l = j["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["target"]["key"] == "CUS-BRK-2")
        .expect("a link to CUS-BRK-2");
    assert_eq!(
        l["reviewed_version"]["id"],
        rev_parse(&lib, "HEAD~1"),
        "{j}"
    );

    // A version of this project's history: not the item's.
    let home = rev_parse(p, "HEAD");
    let r = tyr(p, &["diff", "CUS-BRK-2", "--base", &home]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("is a version of this project's history")
            && r.stderr.contains("another repository"),
        "{}",
        r.stderr
    );
}

/// <tyr-item id="484b7de6-8f84-484f-90b2-a74e83cff8d2" type="integrationtest">
/// `impact --base` with an external project in a repository of its own: a revision that
/// names another commit there (`HEAD~1`) or none (a commit of this project) leaves its
/// changes out with a note giving the reason and the command that compares it in its
/// own, which runs; without a revision its uncommitted changes count.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_base_with_an_external_in_another_repository() {
    let d = example();
    let p = d.path();
    let lib = d.top().join("brake-customer-reqs");
    if !git(p, &["--version"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let model = read(p, "tyr-model.yaml") + "vcs: git\n";
    std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
    for dir in [p, lib.as_path()] {
        assert!(git(dir, &["init", "-q"]));
        assert!(git(dir, &["add", "-A"]));
        assert!(git(dir, &["commit", "-q", "-m", "First"]));
    }
    assert!(git(p, &["commit", "-q", "--allow-empty", "-m", "Second"]));
    let f = lib.join("requirements/customer.md");
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("150 ms", "120 ms", 1)).unwrap();
    assert!(git(&lib, &["commit", "-q", "-am", "Amend"]));
    let changed_keys = |j: &serde_json::Value| -> Vec<String> {
        j["changed"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["item"]["key"].as_str().unwrap_or("").to_string())
            .collect()
    };

    // HEAD~1 here is another commit there: not counted, with the reason.
    let o = tyr_core::vcs::command_outside_repository("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(p)
        .output()
        .unwrap();
    let home = String::from_utf8(o.stdout).unwrap().trim().to_string();
    for base in ["HEAD~1", home.as_str()] {
        let r = tyr(p, &["impact", "--base", base, "--format", "json"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        let j = r.json();
        assert!(!changed_keys(&j).contains(&"CUS-BRK-2".to_string()), "{j}");
        let notes = j["notes"].to_string();
        assert!(
            notes.contains(&format!(
                "project 'tyr/brake-customer-reqs': its changes are not counted: it is in \
                 another repository, where {base} is not this project's commit \
                 (`tyr impact --project tyr/brake-customer-reqs` compares it in its own)"
            )),
            "{j}"
        );
    }

    // The hint's command compares it in its own repository.
    let r = tyr(
        p,
        &[
            "impact",
            "--project",
            "brake-customer-reqs",
            "--base",
            "HEAD~1",
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("CUS-BRK-2"), "{}", r.stdout);

    // Without a revision: its uncommitted changes, against its own last commit.
    let text = std::fs::read_to_string(&f).unwrap();
    std::fs::write(&f, text.replacen("120 ms", "100 ms", 1)).unwrap();
    let j = tyr(p, &["impact", "--format", "json"]).json();
    assert!(changed_keys(&j).contains(&"CUS-BRK-2".to_string()), "{j}");
    assert_eq!(j["notes"].as_array().map_or(0, Vec::len), 0, "{j}");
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

/// <tyr-item id="e779507a-0c90-4cca-b32a-8f82fe13b614" type="integrationtest">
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

/// <tyr-item id="072241b0-d8c1-4707-836f-4daff7056de5" type="integrationtest">
/// `tyr model` lists the autolinks; `tyr model --replace` refuses a rule that does not
/// compile, naming the rule, and writes nothing.
/// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
/// </tyr-item>
#[test]
fn autolinks_in_the_model_command() {
    let d = example();
    let p = d.path();
    let rule = "autolinks:\n  - {name: tracker, match: 'BUG-(\\d+)', url: 'https://issues.example.com/browse/BUG-$1'}\nlinks:\n";
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "\nlinks:\n",
            "--with",
            &format!("\n{rule}"),
        ],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout.contains(
            "autolinks:\n  tracker  BUG-(\\d+) → https://issues.example.com/browse/BUG-$1\n"
        ),
        "{}",
        r.stdout
    );
    let before = read(p, "tyr-model.yaml");
    let r = tyr(
        p,
        &[
            "model",
            "--replace",
            "BUG-$1'}",
            "--with",
            "BUG-$1'}\n  - {name: wiki, match: 'W(', url: 'https://wiki.example.com/$1'}",
        ],
    );
    assert_eq!(r.code, 2, "{}", r.stderr);
    assert!(
        r.stderr
            .contains("autolinks 'wiki': match: 'W(' is not a valid regular expression"),
        "{}",
        r.stderr
    );
    assert_eq!(read(p, "tyr-model.yaml"), before);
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
        r.stdout.contains("  why:\n      Because of BUG-43.\n"),
        "{}",
        r.stdout
    );
    // The Markdown example's MD-19: its mention linked, the one in code not.
    let md = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/markdown");
    let r = tyr(&md, &["show", "MD-19", "--rendered", "--color", "always"]);
    assert_eq!(r.stdout.matches(&link(42)).count(), 1, "{}", r.stdout);
}

/// <tyr-item id="dd41bbc2-fd4b-4700-a7e5-a41d72c662de" type="integrationtest">
/// The user's scenario: an item pinned in the project opened and one pinned with
/// `--project` in its external project are one list, which `tyr pins` and `tyr --project
/// … pins` both show in pin order, each naming the other project's pin `PROJECT:KEY`, the
/// external saying whose list it is (`opened` in JSON); the external opened on its own
/// (`-C`) keeps its own list, empty.
/// <tyr-link type="verifies" target="275e4621-0bc4-4c94-96b6-2d4a2316acee"></tyr-link>
/// </tyr-item>
#[test]
fn pins_of_externals_in_one_list() {
    let e = example();
    let d = e.path();
    let ext = ["--project", "brake-customer-reqs"];
    let r = tyr(d, &["pin", "SYS-BRK-1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(d, &[&ext[..], &["pin", "CUS-BRK-2"]].concat());
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.starts_with("pinned: CUS-BRK-2\n"), "{}", r.stdout);
    let home = tyr(d, &["pins"]).stdout;
    let rows: Vec<&str> = home.lines().collect();
    assert!(rows[0].starts_with("1  SYS-BRK-1 "), "{home}");
    assert!(
        rows[1].starts_with("2  tyr/brake-customer-reqs:CUS-BRK-2 "),
        "{home}"
    );
    assert_eq!(rows[2], "2 pinned (yours, not in the project)");
    let there = tyr(d, &[&ext[..], &["pins"]].concat()).stdout;
    let rows: Vec<&str> = there.lines().collect();
    assert!(
        rows[0].starts_with("1  tyr/brake-example:SYS-BRK-1 "),
        "{there}"
    );
    assert!(rows[1].starts_with("2  CUS-BRK-2 "), "{there}");
    assert_eq!(
        rows[2],
        "2 pinned (yours, tyr/brake-example's list, not in the project)"
    );
    let j = tyr(d, &[&ext[..], &["pins", "--format", "json"]].concat()).json();
    assert_eq!(j["opened"], "tyr/brake-example", "{j}");
    assert_eq!(j["pins"][1]["key"], "CUS-BRK-2", "{j}");
    assert!(j["pins"][1].get("project").is_none(), "{j}");
    let h = tyr(d, &["pins", "--format", "json"]).json();
    assert!(h.get("opened").is_none(), "{h}");
    assert_eq!(h["file"], j["file"]);
    let alone = e.top().join("brake-customer-reqs");
    let r = tyr(d, &["-C", alone.to_str().unwrap(), "pins"]);
    assert_eq!(r.stdout, "no pinned items: `tyr pin ITEM` pins one\n");
}

/// <tyr-item id="26c13d17-daeb-4c04-8892-1aa529cf3378" type="integrationtest">
/// `tyr pin` pins items and a document in the order given, `--at` moves one, `tyr pins`
/// lists them numbered with their count, in text and JSON, from a file in the tests' state
/// directory, never the user's; an unknown item is refused as not found, naming no item
/// with the `tyr pins` hint; `tyr unpin` and `--all` take them off; six processes
/// pinning at once lose none, and no project file changes.
/// <tyr-link type="verifies" target="275e4621-0bc4-4c94-96b6-2d4a2316acee"></tyr-link>
/// </tyr-item>
#[test]
fn pin_and_unpin_items() {
    let e = example();
    let d = e.path();
    let before = read(d, "requirements/software/brake-sw.md");
    let r = tyr(
        d,
        &["pin", "SW-BRK-2", "SYS-BRK-1", "requirements/overview.md"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(
        r.stdout
            .starts_with("pinned: SW-BRK-2, SYS-BRK-1, requirements/overview.md\n"),
        "{}",
        r.stdout
    );
    let r = tyr(d, &["pin", "SYS-BRK-1", "--at", "1"]);
    assert!(r.stdout.contains("\n1  SYS-BRK-1"), "{}", r.stdout);
    let r = tyr(d, &["pins"]);
    let rows: Vec<&str> = r.stdout.lines().collect();
    assert!(rows[0].starts_with("1  SYS-BRK-1 "), "{}", r.stdout);
    assert!(rows[1].starts_with("2  SW-BRK-2 "), "{}", r.stdout);
    assert!(rows[2].contains("tyr-doc"), "{}", r.stdout);
    assert_eq!(rows[3], "3 pinned (yours, not in the project)");
    let j = tyr(d, &["pins", "--format", "json"]).json();
    assert_eq!(j["pins"][1]["key"], "SW-BRK-2");
    assert_eq!(j["pins"][2]["doc"], true);
    let file = j["file"].as_str().unwrap();
    assert!(
        std::path::Path::new(file).starts_with(state_dir()),
        "{file} is not in the tests' state directory"
    );
    let r = tyr(d, &["pin", "SW-NOPE-1"]);
    assert_ne!(r.code, 0);
    assert!(r.stderr.contains("SW-NOPE-1"), "{}", r.stderr);
    let r = tyr(d, &["pin", "--format", "json"]);
    assert!(r.stderr.contains("`tyr pins`"), "{}", r.stderr);
    let r = tyr(d, &["unpin", "SW-BRK-2"]);
    assert!(r.stdout.starts_with("unpinned: SW-BRK-2\n"), "{}", r.stdout);
    // Processes at once: each pin is kept.
    let children: Vec<_> = [
        "SW-BRK-1",
        "SW-BRK-2",
        "SYS-BRK-2",
        "CUS-BRK-1",
        "CUS-BRK-2",
        "CUS-BRK-3",
    ]
    .iter()
    .map(|k| {
        tyr_core::vcs::command_outside_repository(EXE)
            .args(["pin", k])
            .current_dir(d)
            .env("TYR_STATE_DIR", state_dir())
            .env("TYR_CONFIG", d.join(".no-user-config/tyr-config.yml"))
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap()
    })
    .collect();
    for mut c in children {
        assert!(c.wait().unwrap().success());
    }
    let j = tyr(d, &["pins", "--format", "json"]).json();
    assert_eq!(j["pins"].as_array().unwrap().len(), 8, "{j}");
    let r = tyr(d, &["unpin", "--all"]);
    assert!(
        r.stdout
            .ends_with("no pinned items: `tyr pin ITEM` pins one\n"),
        "{}",
        r.stdout
    );
    assert_eq!(read(d, "requirements/software/brake-sw.md"), before);
}

/// <tyr-item id="1b85acf9-9e2a-4373-abf0-2941c459023f" type="integrationtest">
/// An external the model marks `readonly: true` is shown so by `projects`, `info` and
/// `model`; `tyr --project ID` reads it but refuses a write with the same command in its
/// own directory, which then writes it; `model --replace`, `init` and `edit` refuse too.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn a_readonly_external_is_written_only_in_its_own_directory() {
    let e = example();
    let p = e.path();
    let model = p.join("tyr-model.yaml");
    let text = std::fs::read_to_string(&model).unwrap().replace(
        "    path: ../brake-customer-reqs\n",
        "    path: ../brake-customer-reqs\n    readonly: true\n",
    );
    std::fs::write(&model, text).unwrap();
    let ext = e.top().join("brake-customer-reqs");

    let r = tyr(p, &["projects"]);
    assert!(r.stdout.contains("(read-only from here)"), "{}", r.stdout);
    let j = tyr(p, &["projects", "--format", "json"]).json();
    assert_eq!(j["projects"][1]["readonly"], true);
    let r = tyr(p, &["info"]);
    assert!(
        r.stdout.contains("1 reference (read-only from here)"),
        "{}",
        r.stdout
    );
    let r = tyr(p, &["model"]);
    assert!(
        r.stdout
            .contains("at ../brake-customer-reqs  read-only from here"),
        "{}",
        r.stdout
    );

    let r = tyr(
        p,
        &["--project", "brake-customer-reqs", "show", "CUS-BRK-1"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let r = tyr(
        p,
        &[
            "--project",
            "brake-customer-reqs",
            "set",
            "CUS-BRK-1",
            "--title",
            "Braking, now",
        ],
    );
    assert_ne!(r.code, 0);
    let again =
        tyr_core::api::projects::in_own_directory(&ext, "set CUS-BRK-1 --title 'Braking, now'");
    assert!(
        r.stderr.contains(
            "project 'tyr/brake-customer-reqs' is read-only from this one: its entry under \
             `externals` in this project's model says `readonly: true`; change it in its \
             own directory"
        ) && r.stderr.contains(&format!("(`{again}`)")),
        "{}",
        r.stderr
    );
    // The commands that write without an operation refuse it too; `tyr edit` does not open
    // its files.
    let model_before = std::fs::read_to_string(ext.join("tyr-model.yaml")).unwrap();
    for args in [
        &[
            "--project",
            "brake-customer-reqs",
            "model",
            "--replace",
            "version: 1",
            "--with",
            "version: 2",
        ][..],
        &["--project", "brake-customer-reqs", "init", "--force"][..],
        &["--project", "brake-customer-reqs", "edit", "CUS-BRK-1"][..],
    ] {
        let r = tyr_env(p, args, &[("EDITOR", "false"), ("VISUAL", "false")]);
        assert_ne!(r.code, 0, "{args:?}");
        assert!(
            r.stderr.contains("is read-only from this one"),
            "{args:?}: {}",
            r.stderr
        );
    }
    assert_eq!(
        std::fs::read_to_string(ext.join("tyr-model.yaml")).unwrap(),
        model_before
    );
    let before = std::fs::read_to_string(ext.join("requirements/customer.md")).unwrap();
    assert!(!before.contains("Braking, now"));
    let ext_s = ext.display().to_string();
    let r = tyr(
        p,
        &["-C", &ext_s, "set", "CUS-BRK-1", "--title", "Braking, now"],
    );
    assert_eq!(r.code, 0, "{}", r.stderr);
    let after = std::fs::read_to_string(ext.join("requirements/customer.md")).unwrap();
    assert!(after.contains("Braking, now"));
}
