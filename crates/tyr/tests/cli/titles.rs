//! Titles, read from headings and written into them.

use super::*;

/// Titles as written, with the row, the anchor and the fingerprint that tyr wrote for an item
/// of each before it kept their characters.
const EARLIER: &[(&str, &str, &str, &str)] = &[
    (r"Range [°C]", r"Range °C", "range-c", "0fb22d2799fec9d0"),
    (
        r"Limit t_max_ of the store",
        r"Limit t_max of the store",
        "limit-t_max-of-the-store",
        "b85a075f157f767a",
    ),
    (
        r"Array a[0] and b[1]",
        r"Array a0 and b1",
        "array-a0-and-b1",
        "527efc53341ac954",
    ),
    (
        r"Keep \#3 and \*all\*",
        r"Keep \\#3 and \\all\\",
        "keep-3-and-all",
        "6292065199fa4cb9",
    ),
    (r"\+4 °C", r"\\+4 °C", "4-c", "6f39d2a857c40af4"),
    (
        r"Multiplies 2 * 3",
        r"Multiplies 2 3",
        "multiplies-2-3",
        "0aaaebb0f82b1048",
    ),
    (
        r"f(char *p, int *q) returns",
        r"f(char p, int q) returns",
        "fchar-p-int-q-returns",
        "979926aed5d3349d",
    ),
    (
        r"SELECT * FROM t",
        r"SELECT FROM t",
        "select-from-t",
        "a3584db9a246397c",
    ),
    (
        r"Reads /dev/* at start",
        r"Reads /dev/ at start",
        "reads-dev-at-start",
        "9fbc19d34362a377",
    ),
    (r"x_ and _y", r"x and y", "x-and-y", "aa8f3a7580f0f69c"),
    (
        r"returns int*",
        r"returns int",
        "returns-int",
        "66d896930f7d8942",
    ),
    (
        r"Return 2 * 3 as **six**",
        r"Return 2 3 as six",
        "return-2-3-as-six",
        "7bb3a9886133e5a7",
    ),
    (
        r"__init__ works",
        r"init works",
        "init-works",
        "0907e3f3604f50fd",
    ),
    (
        r"See [the guide](g.md) now",
        r"See the guide now",
        "see-the-guide-now",
        "2c8d5afc02f3c165",
    ),
    (
        r"**bold** kept *it*",
        r"bold kept it",
        "bold-kept-it",
        "4feab4dc0943977d",
    ),
    (
        r"snake_case and 2*3",
        r"snake_case and 2*3",
        "snake_case-and-23",
        "c6781e692ceeeb7c",
    ),
    (r"5 *3* 2", r"5 3 2", "5-3-2", "5074d87e2de50869"),
];

/// <tyr-item id="2f3d3e28-d2dc-4464-99a6-e0630c557787" type="integrationtest">
/// Titles that read otherwise than in an earlier version turn no reviewed link suspect: the
/// fingerprints it wrote still hold, also of a field derived from the title. Only the lists
/// that show such a title are out of date, once: `tyr check --fix` rewrites them, and
/// nothing else.
/// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn titles_of_an_earlier_version() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let model = "name: titles\nversion: 1\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: shown, type: string, derive: \"{title}\"}\nlinks:\n  - {name: refines, from: req, to: req, review: true}\n";
    write_file(p, "tyr-model.yaml", model);
    let id = |k: usize| format!("{k:08x}-0000-4000-8000-000000000000");
    let (mut targets, mut uses, mut list) = (String::new(), String::new(), String::new());
    for (k, (written, row, anchor, print)) in EARLIER.iter().enumerate() {
        let (n, target, from) = (k + 1, id(k + 1), id(k + 101));
        targets += &format!(
            "<tyr-item id=\"{target}\" type=\"req\" key=\"R-{n}\">\n\n## {written}\n\nThe text.\n\n</tyr-item>\n\n"
        );
        uses += &format!(
            "<tyr-item id=\"{from}\" type=\"req\" key=\"S-{n}\">\n\n## Use {n}\n\nThe text.\n\n<tyr-link type=\"refines\" target=\"{target}\" reviewed=\"v2:sha256:{print}\"/>\n</tyr-item>\n\n"
        );
        list += &format!(
            "- <tyr-ref target=\"{target}\" show=\"key-title\">[R-{n}: {row}](r.md#{anchor})</tyr-ref>\n"
        );
    }
    write_file(p, "r.md", &format!("# Targets\n\n{targets}"));
    write_file(p, "s.md", &format!("# Uses\n\n{uses}"));
    write_file(p, "l.md", &format!("# List\n\n{list}"));
    let codes = || {
        let j = tyr(p, &["check", "--strict", "--format", "json"]).json();
        let of =
            |d: &serde_json::Value| (d["code"].as_str().unwrap().to_string(), d["file"].clone());
        let all = j["diagnostics"].as_array().unwrap();
        all.iter().map(of).collect::<Vec<_>>()
    };
    let found = codes();
    assert_eq!(found.len(), 12, "{found:?}");
    assert!(
        found.iter().all(|(c, f)| c == "stale-ref" && f == "l.md"),
        "{found:?}"
    );
    let (r, s) = (read(p, "r.md"), read(p, "s.md"));
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert_eq!(codes(), []);
    assert_eq!((read(p, "r.md"), read(p, "s.md")), (r, s));
    let list = read(p, "l.md");
    for row in [
        r"[R-1: Range \[°C\]](r.md#range-c)",
        r"[R-2: Limit t_max\_ of the store](r.md#limit-t_max_-of-the-store)",
        r"[R-4: Keep #3 and \*all\*](r.md#keep-3-and-all)",
        r"[R-6: Multiplies 2 * 3](r.md#multiplies-2--3)",
        r"[R-16: snake_case and 2*3](r.md#snake_case-and-23)",
    ] {
        assert!(list.contains(row), "{row}\n{list}");
    }
}

/// <tyr-item id="1b005e4f-c827-4f7e-b2b6-132bbe317618" type="integrationtest">
/// A title with characters that could be markup reads as it was given, in Markdown and in a
/// comment: made by `create`, listed, in the report, moved to another file, and set again
/// as `show` gives it, written or shown, which changes nothing. A `#` at its end does not
/// close its heading, and a title that would make an unknown tag is refused.
/// <tyr-link type="verifies" target="0803e489-969c-45b5-8a62-42f15333469e"></tyr-link>
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
/// <tyr-link type="verifies" target="14f064d0-edc7-499f-8e5d-2731fce958be"></tyr-link>
/// </tyr-item>
#[test]
fn a_title_reads_as_given() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let model = "name: titles\nversion: 1\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n  - name: impl\n    files: [py]\n    fields: [{name: key, type: string, unique: true}]\n";
    write_file(p, "tyr-model.yaml", model);
    for f in ["a.md", "b.md"] {
        write_file(p, f, "# Doc\n");
    }
    write_file(p, "a.py", "x = 1\n");
    write_file(p, "b.py", "y = 1\n");
    // Given, shown, and in a table of the report.
    let titles = [
        ("Fix #", "Fix #", "Fix #"),
        (
            "Range [°C] (a) [b](c d)",
            "Range [°C] (a) [b](c d)",
            r"Range \[°C\] (a) \[b\](c d)",
        ),
        (
            "int *p, t_ < 3 > 2 & x",
            "int *p, t_ < 3 > 2 & x",
            r"int \*p, t\_ &lt; 3 &gt; 2 &amp; x",
        ),
        (
            r"Keep \*all\* | C:\dir",
            r"Keep *all* | C:\dir",
            r"Keep \*all\* \| C:\\dir",
        ),
        ("`a[0]` ` #", "`a[0]` ` #", r"`a[0]` \` #"),
        (
            "1. First \u{1f600} \u{5e9}\u{5dc}",
            "1. First \u{1f600} \u{5e9}\u{5dc}",
            "1. First \u{1f600} \u{5e9}\u{5dc}",
        ),
    ];
    for (item_type, from, to) in [("req", "a.md", "b.md"), ("impl", "a.py", "b.py")] {
        for (given, shown, in_report) in titles {
            let r = tyr(
                p,
                &[
                    "create", item_type, from, "--title", given, "-f", "key=K-#", "--format",
                    "json",
                ],
            );
            assert_eq!(r.code, 0, "{}", r.stderr);
            let id = r.json()["id"].as_str().unwrap().to_string();
            let show = || tyr(p, &["show", &id, "--format", "json"]).json();
            let was = show();
            assert_eq!(was["title"], shown, "{from}");
            let written = was["title_source"].as_str().unwrap_or(shown);
            for title in [written, shown] {
                let r = tyr(p, &["set", &id, "--title", title, "--format", "json"]);
                assert_eq!(r.json()["changed"], serde_json::json!([]), "{title}");
            }
            assert_eq!(tyr(p, &["move", &id, "--to", to]).code, 0);
            let now = show();
            assert_eq!(
                (&now["title"], &now["title_source"]),
                (&was["title"], &was["title_source"])
            );
            assert!(tyr(p, &["list", "b.md", "b.py"]).stdout.contains(shown));
            let report = tyr(p, &["report"]).stdout;
            assert!(
                report.contains(&format!("| {in_report} |")),
                "{in_report}\n{report}"
            );
            // Another word changes, and nothing else; then only the markup goes.
            let r = tyr(
                p,
                &[
                    "set",
                    &id,
                    "--title",
                    &format!("{written} **x**"),
                    "--format",
                    "json",
                ],
            );
            let change = r.json()["changed"][0].clone();
            assert_eq!(change["old"], shown);
            let more = change["new"].as_str().unwrap().to_string();
            assert!(more.ends_with(" x"), "{more}");
            let r = tyr(
                p,
                &[
                    "set",
                    &id,
                    "--title",
                    &format!("{written} x"),
                    "--format",
                    "json",
                ],
            );
            let change = &r.json()["changed"][0];
            assert!(
                change["old"].as_str().unwrap().ends_with("**x**"),
                "{change}"
            );
            assert_eq!(show()["title"], more);
        }
        let r = tyr(p, &["create", item_type, from, "--title", "<tyr-x> y"]);
        assert_eq!(r.code, 2, "{}", r.stdout);
        assert!(r.stderr.contains("`<tyr-x>` is no tag"), "{}", r.stderr);
    }
}

/// <tyr-item id="e0815113-44be-4f91-ad7d-7195c5ae5ed8" type="integrationtest">
/// A `#` at the end of a title gets a backslash only where it would close a heading: not in a
/// first line, a setext heading or a title that a pattern of the model takes.
/// <tyr-link type="verifies" target="1406392e-e4fd-466f-9b07-77f64980315a"></tyr-link>
/// </tyr-item>
#[test]
fn a_final_hash_is_escaped_in_a_heading_only() {
    let d = tempfile::tempdir().unwrap();
    let p = &common::real_path(d.path());
    let model = "name: t\nversion: 1\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n  - name: note\n    title: {regex: 'T: (.*)'}\n    fields: [{name: key, type: string, unique: true}]\n";
    write_file(p, "tyr-model.yaml", model);
    let item = |n: u32, of: &str, text: &str| {
        format!(
            "<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"{of}\" key=\"K-{n}\">\n\n{text}\n\nMore.\n\n</tyr-item>\n\n"
        )
    };
    let text = |titles: [&str; 4]| {
        let [line, setext, pattern, heading] = titles;
        ["# Doc\n\n".to_string()]
            .into_iter()
            .chain([
                item(1, "req", line),
                item(2, "req", &format!("{setext}\n---")),
                item(3, "note", &format!("T: {pattern}")),
                item(4, "req", &format!("## {heading}")),
            ])
            .collect::<String>()
    };
    let first = text(["Fix #", "Fix #", "Fix #", r"Fix \#"]);
    write_file(p, "a.md", &first);
    let set = |title: &str| {
        for k in ["K-1", "K-2", "K-3", "K-4"] {
            let r = tyr(p, &["set", k, "--title", title]);
            assert_eq!(r.code, 0, "{}", r.stderr);
        }
        read(p, "a.md")
    };
    assert_eq!(set("Fix #"), first);
    assert_eq!(set("New #"), text(["New #", "New #", "New #", r"New \#"]));
    let r = tyr(p, &["create", "note", "a.md", "--title", "Made #"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(read(p, "a.md").contains("### Made #\n"));
}
