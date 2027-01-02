//! `tyr list`: queries, words, columns, groups and pages.

use super::*;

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
    // `items` is empty: how many there are says that something was found.
    assert_eq!(j["count"], rows.len(), "{j}");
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
/// `list --offset` skips matches before `--limit` and says how many matched, and that an offset past the last leaves none; `--search`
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
    // Past the last one: said, since the count alone reads as an answer.
    let n = all.len();
    let past = format!("{n} items\nnote: offset {n} leaves none to list: there are {n} items\n");
    assert_eq!(tyr(p, &["list", "--offset", &n.to_string()]).stdout, past);
    let last = (n - 1).to_string();
    assert!(
        !tyr(p, &["list", "--offset", &last])
            .stdout
            .contains("note:")
    );
    let docs = tyr(p, &["list", "--type", "tyr-doc", "--offset", "99"]).stdout;
    assert!(
        docs.contains("note: offset 99 leaves none to list: there are"),
        "{docs}"
    );
    assert!(docs.contains(" documents\n"), "{docs}");
    let count = tyr(p, &["list", "--count", "--offset", "99"]).stdout;
    assert_eq!(count, format!("{n} items\n"));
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

/// The id of item `n` of [`climate`].
fn climate_id(n: usize) -> String {
    format!("{n:08}-0000-4000-8000-000000000000")
}

/// Two projects: one whose ten requirements hold `°C`, three in their text and seven in a
/// field, and `probe-kit`, which it lists.
fn climate() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let fields = concat!(
        "    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: acceptance, type: markdown}\n",
        "      - {name: rationale, type: text}\n",
        "      - {name: found_in, type: string}\n",
        "      - {name: source, type: string, multiple: true}\n",
        "      - {name: priority, type: {type: enum, values: [must, manager]}}\n",
        "      - {name: copy, type: string, derive: rationale}\n",
    );
    let files = "files:\n  - {name: markdown, tags: hidden}\n";
    write_file(
        d.path(),
        "app/tyr-model.yaml",
        &format!(
            "id: demo/app\nexternals:\n  - {{id: probe-kit, path: ../kit}}\n{files}items:\n  - name: req\n{fields}"
        ),
    );
    write_file(
        d.path(),
        "kit/tyr-model.yaml",
        &format!("id: probe-kit\n{files}items:\n  - name: part\n{fields}"),
    );
    let item = |ty: &str, n: usize, text: &str, fields: &[(&str, &str)]| {
        let mut s = format!(
            "<tyr-item id=\"{}\" type=\"{ty}\">\n{text}\n",
            climate_id(n)
        );
        for (name, value) in fields {
            s.push_str(&format!("<tyr-field name=\"{name}\">{value}</tyr-field>\n"));
        }
        s + "</tyr-item>\n\n"
    };
    let mut text = String::new();
    for n in 1..=10 {
        let key = format!("R-{n}");
        let mut fields = vec![("key", key.as_str()), ("priority", "manager")];
        let said = match n {
            2 | 5 | 9 => format!("Rule {n}\n\nWorks at 20 °C."),
            _ => {
                fields.push(("acceptance", "Seen at **-20 °C**."));
                format!("Rule {n}")
            }
        };
        match n {
            1 => fields.push(("rationale", "The manager asked.")),
            2..=4 => fields.push(("source", "mail, shift manager")),
            _ => {}
        }
        text.push_str(&item("req", n, &said, &fields));
    }
    write_file(d.path(), "app/r.md", &text);
    let part = [
        ("key", "K-1"),
        ("acceptance", "Accuracy of 0.1 K"),
        ("found_in", "0.2.0"),
    ];
    write_file(d.path(), "kit/k.md", &item("part", 20, "A probe", &part));
    d
}

/// <tyr-item id="a6977616-4b38-49bf-b29b-79abae133c68" type="integrationtest">
/// `list --search` finds words in text fields too, after those in titles, keys and texts, each
/// such row ending in the fields that hold them (`found_in` in the JSON, also with `--select`);
/// a value of a fixed set or a derived one is not searched, and `--sort` decides the order as
/// ever. A field of the model named `found_in` is still selected by that name. `--count` counts them all.
/// <tyr-link type="verifies" target="dedc7ed9-94a7-48dd-b650-da1a4b98e3d6"></tyr-link>
/// </tyr-item>
#[test]
fn words_in_text_fields() {
    let d = climate();
    let p = &d.path().join("app");
    let r = tyr(p, &["list", "-s", "°C"]);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(lines.len(), 10, "{}", r.stdout);
    for (line, key) in lines.iter().zip([2, 5, 9, 1, 3, 4, 6, 7, 8, 10]) {
        assert!(line.contains(&format!("  R-{key} ")), "{key}: {}", r.stdout);
        let marked = line.ends_with("  in acceptance");
        assert_eq!(marked, ![2, 5, 9].contains(&key), "{}", r.stdout);
    }
    // The names of the fields as written, for each word that only they hold.
    let j = tyr(p, &["list", "-s", "manager", "--format", "json"]).json();
    let found: Vec<_> = (j["items"].as_array().unwrap().iter())
        .map(|i| (i["key"].as_str().unwrap(), i["found_in"].to_string()))
        .collect();
    let source = r#"["source"]"#.to_string();
    assert_eq!(
        found,
        [
            ("R-1", r#"["rationale"]"#.to_string()),
            ("R-2", source.clone()),
            ("R-3", source.clone()),
            ("R-4", source),
        ]
    );
    let r = tyr(
        p,
        &[
            "list",
            "-s",
            "rule mail °c",
            "--sort=-key",
            "--select",
            "key,tyr-found-in",
        ],
    );
    assert_eq!(
        r.stdout,
        "R-4\tacceptance, source\nR-3\tacceptance, source\nR-2\tsource\n"
    );
    assert_eq!(tyr(p, &["list", "-s", "must"]).stdout, "");
    assert_eq!(
        tyr(p, &["list", "-s", "°C", "--count"]).stdout,
        "10 items\n"
    );
    assert!(
        !tyr(p, &["list", "--format", "json"])
            .stdout
            .contains("found_in")
    );
}

/// <tyr-item id="b40910de-3839-4c03-b6e7-79121b9e3680" type="integrationtest">
/// Words that no item here has, but one of a listed project, are said to be there, with the
/// command that lists them; not when an item here has them, nobody has, or another filter may be
/// why nothing is listed.
/// <tyr-link type="verifies" target="55c0ce7f-dce9-4551-9813-0d5565d0abe6"></tyr-link>
/// </tyr-item>
#[test]
fn words_found_in_another_project() {
    let d = climate();
    let p = &d.path().join("app");
    let r = tyr(p, &["list", "-s", "accuracy 0.1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let command = "tyr list --project probe-kit --search \"accuracy 0.1\"";
    assert_eq!(
        r.stdout,
        format!("note: none here; probe-kit has 1 item with these words: `{command}`\n")
    );
    let there = tyr(
        p,
        &["list", "--project", "probe-kit", "--search", "accuracy 0.1"],
    );
    assert!(there.stdout.contains("K-1"), "{}", there.stdout);
    let field = ["list", "-s", "accuracy", "--select", "key,found_in"];
    assert_eq!(tyr(&d.path().join("kit"), &field).stdout, "K-1\t0.2.0\n");
    let elsewhere = |args: &[&str]| {
        let mut a = vec!["list", "--format", "json", "-s"];
        a.extend(args);
        tyr(p, &a).json()["elsewhere"].clone()
    };
    let one = serde_json::json!([{"project": "probe-kit", "count": 1}]);
    assert_eq!(elsewhere(&["accuracy"]), one);
    for other in [
        &["accuracy", "-t", "req"][..],
        &["rule"],
        &["nowhere"],
        &["accuracy", "r.md"],
    ] {
        assert!(elsewhere(other).is_null(), "{other:?}");
    }
    // More than are counted.
    let many: String = (100..210)
        .map(|n| {
            format!(
                "<tyr-item id=\"{}\" type=\"part\">\nHose\n</tyr-item>\n\n",
                climate_id(n)
            )
        })
        .collect();
    write_file(d.path(), "kit/more.md", &many);
    let r = tyr(p, &["list", "-s", "hose"]);
    assert!(
        r.stdout.contains("probe-kit has more than 100 items"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="8ad664f8-bd6f-4307-b82f-bdc2dde13e6f" type="integrationtest">
/// Words found in fields decide nothing but a list: a change of many items and a list written in
/// a document take a query, and refuse words as before.
/// <tyr-link type="verifies" target="dedc7ed9-94a7-48dd-b650-da1a4b98e3d6"></tyr-link>
/// </tyr-item>
#[test]
fn words_choose_nothing_to_write() {
    let d = climate();
    let p = &d.path().join("app");
    let before = read(p, "r.md");
    let r = tyr(p, &["set", "--query", "manager", "-f", "priority=must"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert_eq!(read(p, "r.md"), before);
    write_file(
        p,
        "list.md",
        "# List\n\n<tyr-list>\n<tyr-query q=\"manager\"/>\n</tyr-list>\n",
    );
    let r = tyr(p, &["check"]);
    assert!(
        r.stdout.contains("[invalid-query]"),
        "{}{}",
        r.stdout,
        r.stderr
    );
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

/// <tyr-item id="9b1e6c37-2f84-4d0a-b5c9-7e3a1d8f6c25" type="integrationtest">
/// `list --sort` orders the matches by an enum in the model's order (that of another
/// project's model with `--project`), `-NAME` descending, items without the value last,
/// in text and JSON alike; `--sort` with `--count` is refused, and so is a property that
/// does not sort.
/// <tyr-link type="verifies" target="bf8f5a3b-513c-4461-9bc7-4c16e6e9e4fe"></tyr-link>
/// </tyr-item>
#[test]
fn list_sorts_by_fields() {
    let d = example();
    let p = d.path();
    // QM is first in the model, last by the alphabet.
    assert_eq!(tyr(p, &["set", "SYS-BRK-2", "asil=QM"]).code, 0);
    let r = tyr(p, &["list", "--sort=-asil,key", "--select", "key,asil"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let lines: Vec<&str> = r.stdout.lines().collect();
    assert_eq!(
        lines[..4],
        [
            "SW-BRK-1\tD",
            "SYS-BRK-1\tD",
            "SW-BRK-2\tB",
            "SYS-BRK-2\tQM"
        ]
    );
    assert!(
        lines[4..].iter().all(|l| l.ends_with("\t-")),
        "{}",
        r.stdout
    );
    let j = tyr(
        p,
        &[
            "list", "--sort", "asil", "--select", "key", "--limit", "2", "--format", "json",
        ],
    )
    .json();
    assert_eq!(
        j["rows"],
        serde_json::json!([["SYS-BRK-2"], ["SW-BRK-2"]]),
        "{j}"
    );
    assert_eq!(j["count"], 8, "{j}");
    // Another project's enum: must, should, could.
    let customer = p.parent().unwrap().join("brake-customer-reqs");
    assert_eq!(
        tyr(&customer, &["set", "CUS-BRK-1", "priority=could"]).code,
        0
    );
    let r = tyr(
        p,
        &[
            "--project",
            "tyr/brake-customer-reqs",
            "list",
            "--sort",
            "priority",
            "--select",
            "key",
        ],
    );
    assert_eq!(
        r.stdout, "CUS-BRK-2\nCUS-BRK-3\nCUS-BRK-1\n",
        "{}",
        r.stderr
    );
    let r = tyr(p, &["list", "--sort", "asil", "--count"]);
    assert_eq!(r.code, 2);
    let r = tyr(p, &["list", "--sort", "text"]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    assert!(
        r.stderr.contains("'text' cannot order the list"),
        "{}",
        r.stderr
    );
}

/// The product line examples with a safety level, shown by labels, on the platform's
/// requirements.
fn safety_examples() -> common::Example {
    let d = examples(&["wiper-vehicle", "wiper-platform"]);
    let model = d.top().join("wiper-platform/tyr-model.yaml");
    let m = std::fs::read_to_string(&model).unwrap();
    let field = "      - {name: needs, type: feature, multiple: true}   # applies";
    assert!(m.contains(field), "{m}");
    let safety = "      - {name: safety, type: {type: enum, values: [qm, asil_b], labels: {asil_b: ASIL B}}, multiple: true}\n";
    std::fs::write(&model, m.replace(field, &format!("{safety}{field}"))).unwrap();
    d
}

/// <tyr-item id="58478529-6798-4105-b369-249e9298e936" type="integrationtest">
/// `list` compares an enum field by the model's order, as `--sort` does, so that every value from
/// one on is found, and refuses, with exit status 2, a value that the list lacks.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn enum_values_are_compared_in_the_models_order() {
    let d = example();
    let set = tyr(d.path(), &["set", "SW-BRK-1", "asil=QM"]);
    assert_eq!(set.code, 0, "{}", set.stderr);
    let levels = |q: &str| -> Vec<String> {
        let r = tyr(
            d.path(),
            &["list", "-q", q, "--sort", "asil", "--select", "asil"],
        );
        assert_eq!(r.code, 0, "{q}: {}", r.stderr);
        let mut all: Vec<String> = r.stdout.lines().map(str::to_string).collect();
        all.dedup();
        all
    };
    assert_eq!(levels("has(fields.asil)"), ["QM", "B", "D"]);
    assert_eq!(levels("asil >= \"A\""), ["B", "D"]);
    assert_eq!(levels("asil < \"C\""), ["QM", "B"]);
    assert_eq!(levels("!(asil > \"QM\")"), ["QM"]);
    let r = tyr(d.path(), &["list", "-q", "asil >= \"E\""]);
    assert_eq!(r.code, 2, "{}", r.stdout);
    let why = "'E' is no value of asil (QM, A, B, C, D)";
    assert!(r.stderr.contains(why), "{}", r.stderr);
}

/// <tyr-item id="edf0fdf6-8037-43c6-a8e0-69439993ddb0" type="integrationtest">
/// `list` refuses, with exit status 2, a query or a `--field` for what the project cannot
/// have: a label (naming the value, and the list form), an unknown value, a misspelt field
/// behind an `&&`, an unknown type, a field or type of the other project (naming its
/// command), documents among items. A value no item has yet still gives an empty list.
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// </tyr-item>
#[test]
fn impossible_queries_are_refused() {
    let d = safety_examples();
    let platform = d.top().join("wiper-platform");
    for (args, want) in [
        (
            vec!["-q", r#"safety == "ASIL B""#],
            r#"'ASIL B' is no value of safety: use 'asil_b' (shown as ASIL B); safety holds several values: use "asil_b" in safety"#,
        ),
        (
            vec!["-q", r#"!("ASIL B" in safety)"#],
            "'ASIL B' is no value of safety: use 'asil_b' (shown as ASIL B)",
        ),
        (
            vec!["-q", r#""asil_c" in safety"#],
            "'asil_c' is no value of safety (qm, asil_b); did you mean 'asil_b'?",
        ),
        (
            vec!["-q", r#"type == "x" && "asil_b" in saftey"#],
            "unknown variable 'saftey' in query; did you mean 'safety'?",
        ),
        (
            vec!["-q", r#"type == "prdreq""#],
            "unknown item type 'prdreq' (the model defines: prd_req, test); did you mean 'prd_req'?",
        ),
        (
            vec!["-q", r#"type == "tyr-doc""#],
            "list them with `tyr list --type tyr-doc`",
        ),
        (
            vec!["--type", "tyr-doc", "-q", r#""rian" in needs"#],
            "'rian' is no value of needs",
        ),
        (vec!["-f", "safety=qm,ASIL B"], "use 'asil_b'"),
        (
            vec!["-f", "saftey"],
            "'saftey' is not a field of the model; did you mean 'safety'?",
        ),
        (
            vec!["--type", "tyr-doc", "-f", "needs=rian"],
            "did you mean 'rain'?",
        ),
    ] {
        let mut a = vec!["list"];
        a.extend(&args);
        let r = tyr(&platform, &a);
        assert_eq!(r.code, 2, "{args:?}: {}", r.stdout);
        assert!(r.stderr.contains(want), "{args:?}: {}", r.stderr);
    }
    for args in [["-q", r#""asil_b" in safety"#], ["-f", "safety=asil_b"]] {
        let r = tyr(&platform, &["list", "--count", args[0], args[1]]);
        assert_eq!((r.code, r.stdout.trim()), (0, "0 items"), "{}", r.stderr);
    }
    let vehicle = d.top().join("wiper-vehicle");
    for args in [
        ["-q", r#"type == "prd_req""#],
        ["-q", r#""asil_b" in safety"#],
        ["-f", "safety"],
        ["--type=tyr-doc", "-fneeds=rain"],
        ["--type=tyr-doc", r#"-q"rain" in needs"#],
    ] {
        let r = tyr(&vehicle, &["list", args[0], args[1]]);
        assert_eq!(r.code, 2, "{args:?}");
        let want = "another project has it: `tyr list --project tyr/wiper-platform";
        assert!(r.stderr.contains(want), "{args:?}: {}", r.stderr);
    }
}
