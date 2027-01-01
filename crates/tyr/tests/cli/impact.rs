//! `tyr impact` and the reports that use it: what a change affects, which of it still needs
//! work, and where to look before a change.

use super::*;

/// The id of the item `key` (`R-1`) of [`reviewed_project`].
fn id(key: &str) -> String {
    let lead = key.chars().next().unwrap().to_ascii_lowercase();
    let lead = match lead {
        'r' => 'a',
        't' => 'b',
        _ => 'c',
    };
    format!(
        "{}-0000-4000-8000-00000000000{}",
        lead.to_string().repeat(8),
        &key[2..]
    )
}

/// A repository with one commit: requirements R-1 to R-3, tests T-1 to T-7 whose reviewed
/// links say what they verify, a note N-1 on R-1 whose link is not reviewed, and T-6, which
/// repeats T-1. None without git.
fn reviewed_project() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    write_file(
        p,
        "tyr-model.yaml",
        concat!(
            "vcs: git\nitems:\n",
            "  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
            "  - name: test\n    fields:\n      - {name: key, type: string, unique: true}\n",
            "      - {name: status, type: string, suspect: false}\n",
            "  - name: note\n    fields:\n      - {name: key, type: string, unique: true}\n",
            "links:\n",
            "  - {name: verifies, from: test, to: req, review: true}\n",
            "  - {name: explains, from: note, to: req}\n",
            "  - {name: repeats, from: test, to: test}\n",
        ),
    );
    let item = |kind: &str, key: &str, links: &[(&str, &str)]| {
        let links: String = (links.iter())
            .map(|(l, to)| format!("<tyr-link type=\"{l}\" target=\"{}\"/>\n", id(to)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"{kind}\" key=\"{key}\">\nText of {key}.\n\n{links}</tyr-item>\n\n",
            id(key)
        )
    };
    let reqs: String = (["R-1", "R-2", "R-3"].iter())
        .map(|k| item("req", k, &[]))
        .collect();
    write_file(p, "reqs.md", &reqs);
    let tests = [
        item("test", "T-1", &[("verifies", "R-1")]),
        item("test", "T-2", &[("verifies", "R-1")]),
        item("test", "T-3", &[("verifies", "R-1")]),
        item("test", "T-4", &[("verifies", "R-3")]),
        item("test", "T-5", &[("verifies", "R-1"), ("verifies", "R-2")]),
        item("test", "T-6", &[("repeats", "T-1")]),
        item("note", "N-1", &[("explains", "R-1")]),
    ];
    write_file(p, "tests.md", &tests.concat());
    let r = tyr(p, &["review", "."]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    Some(d)
}

/// Each affected item as `KEY < VIA MARK`.
fn marks(j: &serde_json::Value) -> Vec<String> {
    (j["affected"].as_array().unwrap().iter())
        .map(|a| {
            let mark = match (&a["review"], a["reviewed"] == true) {
                (serde_json::Value::String(r), false) => format!(" {r}"),
                (serde_json::Value::Null, true) => " reviewed".to_string(),
                (serde_json::Value::Null, false) => String::new(),
                _ => panic!("both marks: {a}"),
            };
            format!(
                "{} < {}{mark}",
                a["item"]["key"].as_str().unwrap(),
                a["via"].as_str().unwrap()
            )
        })
        .collect()
}

/// <tyr-item id="8c722e8f-d894-4834-af60-50002086e288" type="integrationtest">
/// After a requirement is reworded, `impact` lists a test whose link was reviewed since, and
/// what lies below it, a test of which only a field that needs no review changed, and one not
/// looked at yet, the first marked as reviewed since and the others as suspect; an item linked
/// by a type that is not reviewed has no mark. One reached by two links is named by the one
/// that still waits. A test that changed itself is counted, its row saying that its link
/// waits. With the change committed the answer between the two commits is the same.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_names_what_was_reviewed_since() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    change(p, "reqs.md", "Text of R-1", "Another text of R-1");
    let impact = |more: &[&str]| tyr(p, &[&["impact", "--format", "json"], more].concat()).json();
    let j = impact(&[]);
    let before = [
        "T-1 < R-1 suspect",
        "T-2 < R-1 suspect",
        "T-3 < R-1 suspect",
        "T-5 < R-1 suspect",
        "N-1 < R-1",
        "T-6 < T-1",
    ];
    assert_eq!(marks(&j), before, "{j}");
    assert_eq!(j.get("also_changed"), None, "{j}");

    change(p, "reqs.md", "Text of R-2", "Another text of R-2");
    for t in ["T-1", "T-5"] {
        assert_eq!(tyr(p, &["review", t, "--to", "R-1"]).code, 0);
    }
    assert_eq!(tyr(p, &["set", "T-2", "status=done"]).code, 0);
    change(p, "tests.md", "Text of T-3", "Another text of T-3");
    let after = [
        "T-1 < R-1 reviewed",
        "T-2 < R-1 suspect",
        "T-5 < R-2 suspect",
        "N-1 < R-1",
        "T-6 < T-1",
    ];
    let check = |j: &serde_json::Value| {
        assert_eq!(marks(j), after, "{j}");
        assert_eq!(j["also_changed"], 1, "{j}");
        for c in j["changed"].as_array().unwrap() {
            let waits = c["item"]["key"] == "T-3";
            assert_eq!(
                c["review"],
                if waits { json!("suspect") } else { json!(null) }
            );
        }
    };
    check(&impact(&[]));
    let r = tyr(p, &["impact"]);
    for part in [
        "verifies R-1 (reviewed since)\n",
        "verifies R-1 (suspect)\n",
        "verifies R-2 (suspect)\n",
        "explains R-1\n",
        "  1 more changed itself: listed above\n",
    ] {
        assert!(r.stdout.contains(part), "{part}: {}", r.stdout);
    }
    let row = |key: &str| {
        let rows = r.stdout.lines().filter(|l| l.starts_with("  modified  "));
        rows.filter(|l| l.contains(key)).collect::<String>()
    };
    assert!(row("T-3").ends_with("(suspect)"), "{}", r.stdout);

    assert!(git(p, &["commit", "-qam", "Second"]));
    check(&impact(&["--base", "HEAD~1", "--head", "HEAD"]));

    // Everything downstream changed itself: said in place of an empty list.
    change(p, "reqs.md", "Text of R-3", "Another text of R-3");
    change(p, "tests.md", "Text of T-4", "Another text of T-4");
    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout
            .contains("\n  (none but 1 that changed itself, listed above)\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="d54a7771-d877-461b-8c21-0616c0ebd701" type="integrationtest">
/// `tyr report` with `--base` or `--since` names the items affected when their links were
/// reviewed since, each marked as `impact` marks it, and its heading says how many more
/// changed themselves.
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// </tyr-item>
#[test]
fn reports_mark_what_a_change_affects() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    change(p, "reqs.md", "Text of R-1", "Another text of R-1");
    assert_eq!(tyr(p, &["review", "T-1", "--to", "R-1"]).code, 0);
    change(p, "tests.md", "Text of T-3", "Another text of T-3");
    for (flag, heading) in [
        (
            "--base",
            "Impact (5 items affected, 1 more changed itself, 3 links made suspect)",
        ),
        (
            "--since",
            "Since HEAD (2 items changed and 1 with only a review, 5 affected, 1 more changed itself)",
        ),
    ] {
        let r = tyr(p, &["report", flag, "HEAD"]);
        assert!(r.stdout.contains(heading), "{heading}: {}", r.stdout);
        for via in [
            "| 1 | verifies R-1 (reviewed since) |",
            "| 1 | verifies R-1 (suspect) |",
            "| 1 | explains R-1 |",
        ] {
            assert!(r.stdout.contains(via), "{via}: {}", r.stdout);
        }
    }
}

/// <tyr-item id="d09a7fc0-ce65-40b5-871f-31d911031f98" type="integrationtest">
/// When no item changed, `impact` names the command that shows what a change of an item would
/// reach, also with a base and in JSON; when one changed it does not.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn an_empty_impact_points_to_trace() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    let says = "`tyr trace ITEM --down` shows what a change of an item would reach";
    for more in [&[][..], &["--base", "HEAD"], &["reqs.md"]] {
        let r = tyr(p, &[&["impact"], more].concat());
        assert!(
            r.stdout.contains("No item changed") && r.stdout.contains(says),
            "{}",
            r.stdout
        );
        let j = tyr(p, &[&["impact", "--format", "json"], more].concat()).json();
        assert!(j["note"].as_str().unwrap().contains(says), "{j}");
    }
    change(p, "reqs.md", "Text of R-1", "Another text of R-1");
    let j = tyr(p, &["impact", "--format", "json"]).json();
    assert_eq!(j.get("note"), None, "{j}");
}

/// <tyr-item id="7b8a8ad2-d6f5-465f-8360-d7e7a4a7f906" type="integrationtest">
/// `impact` lists the changed items in the order to look at them, not in file order: another
/// text, other fields, added, removed, those that affect nothing, reviewed. Each modified one
/// says which parts changed, and one that affects nothing says why.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_puts_changed_wording_first() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    let text = read(p, "reqs.md");
    let (r1, rest) = text
        .split_once("<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002")
        .unwrap();
    // R-1 gone, R-2 with another key, R-3 with another text; R-4 new, above them.
    let new = r1.replace("00000001", "00000004").replace("R-1", "R-4");
    let rest = format!("<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000002{rest}")
        .replacen("key=\"R-2\"", "key=\"R-20\"", 1)
        .replacen("Text of R-3", "Another text of R-3", 1);
    write_file(p, "reqs.md", &format!("{new}{rest}"));
    // T-1's link is written another way, T-2 has another status, T-4 is reviewed.
    change(p, "tests.md", "Text of T-1.\n\n", "Text of T-1.\n\n\n");
    change(p, "tests.md", "key=\"T-2\"", "key=\"T-2\" status=\"done\"");
    assert_eq!(tyr(p, &["review", "T-4"]).code, 0);
    let r = tyr(p, &["impact"]);
    let rows: Vec<String> = (r.stdout.lines().skip(1))
        .take_while(|l| l.starts_with("  "))
        .map(|l| {
            let mut words = l.split_whitespace();
            let (what, key) = (words.next().unwrap(), words.next().unwrap());
            let note = l.split_once("  (").map_or("", |(_, n)| n);
            format!("{what} {key} {note}")
        })
        .collect();
    assert_eq!(
        rows,
        [
            "modified R-3 text)",
            "modified R-20 fields)",
            "added R-4 ",
            "removed R-1 ",
            "modified T-1 only the way it is written)",
            "modified T-2 only fields that need no review)",
            "reviewed T-4 ",
        ],
        "{}",
        r.stdout
    );
    let j = tyr(p, &["impact", "--format", "json"]).json();
    assert_eq!(j["changed"][0]["parts"], json!(["text"]), "{j}");
}

/// <tyr-item id="bbf2c91b-43db-4461-9021-8fc3d5dbb033" type="integrationtest">
/// `impact` names what refers to a modified item in its text, apart from the affected items: an
/// item once with all it names, and a line of a document's text. An affected item, one that
/// changed itself, an obsolete one, a list's entry and a reference to an item that did not
/// change are not named so.
/// <tyr-link type="verifies" target="b211c339-e551-4fe6-ae7d-703894c432cf"></tyr-link>
/// </tyr-item>
#[test]
fn impact_names_what_refers_to_a_change() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    let to = |k: &str| format!("<tyr-ref target=\"{}\">{k}</tyr-ref>", id(k));
    let note = |n: usize, more: &str, text: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"note\" key=\"N-{n}\"{more}>\n{text}\n</tyr-item>\n\n",
            id(&format!("N-{n}"))
        )
    };
    let (r1, r2, r3) = (to("R-1"), to("R-2"), to("R-3"));
    let notes = [
        format!("As {r1} says.\n\n"),
        note(2, "", &format!("Beside {r2}, {r1} and {r1} again.")),
        note(3, "", &format!("Not {r3}.")),
        note(4, " obsolete=\"true\"", &format!("Once {r1}.")),
        note(5, "", &format!("Old {r1}.")),
        format!("<tyr-list>\n- {r1}\n</tyr-list>\n"),
    ];
    write_file(p, "notes.md", &notes.concat());
    change(
        p,
        "tests.md",
        "Text of T-1.",
        &format!("Text of T-1, by {r1}."),
    );
    assert_eq!(tyr(p, &["check", "--fix"]).code, 0);
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "Notes"]));
    change(p, "reqs.md", "Text of R-1", "Another text of R-1");
    change(p, "reqs.md", "Text of R-2", "Another text of R-2");
    change(p, "notes.md", "Old ", "New ");
    let j = tyr(p, &["impact", "--format", "json"]).json();
    let refers: Vec<String> = (j["refers"].as_array().unwrap().iter())
        .map(|r| {
            let to: Vec<&str> = (r["to"].as_array().unwrap().iter())
                .map(|t| t.as_str().unwrap())
                .collect();
            let line = r["line"].to_string();
            let at = r["item"]["key"].as_str().unwrap_or(&line);
            format!("{at} {}", to.join(" "))
        })
        .collect();
    assert_eq!(refers, ["1 R-1", "N-2 R-2 R-1"], "{j}");
    let r = tyr(p, &["impact"]);
    assert!(
        r.stdout
            .contains("\nRefer to a change\n  notes.md:1  ref R-1\n  N-2 ")
            && r.stdout.contains("  ref R-2, R-1\n"),
        "{}",
        r.stdout
    );
}

/// <tyr-item id="593d7039-743e-445e-b02f-3c9bbf984a89" type="integrationtest">
/// An affected item is marked by the link that waits for a review, also when a reviewed link
/// or one to a removed item reaches it from nearer; the distance stays the nearest.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_names_the_link_that_waits() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    // T-6 verifies R-1 and repeats T-5, which verifies R-1 too; repeats is reviewed here.
    change(p, "tyr-model.yaml", "to: test}", "to: test, review: true}");
    let link = |kind: &str, to: &str| format!("<tyr-link type=\"{kind}\" target=\"{}\"/>", id(to));
    let both = format!("{}\n{}", link("verifies", "R-1"), link("repeats", "T-5"));
    change(p, "tests.md", &link("repeats", "T-1"), &both);
    assert_eq!(tyr(p, &["review", "."]).code, 0);
    change(p, "tests.md", "Text of T-5", "Another text of T-5");
    assert!(git(
        p,
        &["commit", "-qam", "T-5 reworded, T-6 not reviewed"]
    ));

    change(p, "reqs.md", "Text of R-1", "Another text of R-1");
    assert_eq!(tyr(p, &["review", "T-6", "--to", "R-1"]).code, 0);
    let t6 = |j: serde_json::Value| {
        let mark = marks(&j).into_iter().find(|m| m.starts_with("T-6"));
        let row = j["affected"].as_array().unwrap().iter();
        let distance = row.clone().find(|a| a["item"]["key"] == "T-6").unwrap()["distance"].clone();
        (mark.unwrap(), distance)
    };
    let impact = || tyr(p, &["impact", "--format", "json"]).json();
    assert_eq!(t6(impact()), ("T-6 < T-5 suspect".to_string(), json!(1)));

    // The same with R-1 removed.
    let text = read(p, "reqs.md");
    let end = text.find("</tyr-item>").unwrap() + "</tyr-item>".len();
    write_file(p, "reqs.md", &text[end..]);
    assert_eq!(t6(impact()), ("T-6 < T-5 suspect".to_string(), json!(1)));
}

/// <tyr-item id="6e9724ab-a9c6-4b22-afa8-5dd9b8d2c4d9" type="integrationtest">
/// `impact` says "reviewed since" only of a link reviewed after the base: not when a change
/// was undone or a removed item put back, which leaves the fingerprint as it was. With
/// `--head` a review made after that version does not count.
/// <tyr-link type="verifies" target="3f17f373-2016-43c0-b2c0-37ca165fcff6"></tyr-link>
/// </tyr-item>
#[test]
fn impact_claims_no_review_that_nobody_made() {
    let Some(d) = reviewed_project() else {
        return;
    };
    let p = d.path();
    let first = read(p, "reqs.md");
    let of_r1 = |more: &[&str]| -> Vec<String> {
        let j = tyr(p, &[&["impact", "--format", "json"], more].concat()).json();
        let all = marks(&j).into_iter();
        all.filter(|m| m.contains("< R-1") && m.starts_with('T'))
            .collect()
    };
    let end = first.find("</tyr-item>").unwrap() + "</tyr-item>".len();
    for other in [
        first.replace("Text of R-1", "Another text"),
        first[end..].to_string(),
    ] {
        write_file(p, "reqs.md", &other);
        assert!(git(p, &["commit", "-qam", "Change"]));
        write_file(p, "reqs.md", &first);
        assert_eq!(
            of_r1(&[]),
            ["T-1 < R-1", "T-2 < R-1", "T-3 < R-1", "T-5 < R-1"]
        );
        assert!(git(p, &["commit", "-qam", "Back"]));
    }
    change(p, "reqs.md", "Text of R-1", "Another text of R-1");
    assert!(git(p, &["commit", "-qam", "Reword"]));
    assert_eq!(tyr(p, &["review", "T-1", "--to", "R-1"]).code, 0);
    let now = of_r1(&["--base", "HEAD~1"]);
    assert_eq!(now[..2], ["T-1 < R-1 reviewed", "T-2 < R-1 suspect"]);
    let then = of_r1(&["--base", "HEAD~1", "--head", "HEAD"]);
    assert_eq!(then[..2], ["T-1 < R-1 suspect", "T-2 < R-1 suspect"]);
}

/// <tyr-item id="dac2950b-d8eb-4d02-ac5e-16a1c5c3b940" type="integrationtest">
/// A link that lost its review is said to have: `impact`, `log`, `diff`, `log -p` and `report`
/// with `--base` and `--since` name it and show its item as modified, also where another link
/// of the item was reviewed. A review written in another way is only written differently, and
/// an item only reviewed is still that. In text and JSON, also of one item and two commits.
/// <tyr-link type="verifies" target="fe646c77-3bc7-48a0-8f27-79fede5f5410"></tyr-link>
/// </tyr-item>
#[test]
fn a_removed_review_is_said() {
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases/report-change-review-lost");
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    for f in ["tyr-model.yaml", "r.md", "t.md"] {
        std::fs::copy(case.join("base").join(f), p.join(f)).unwrap();
    }
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "First"]));
    std::fs::copy(case.join("t.md"), p.join("t.md")).unwrap();

    let row = |text: &str, key: &str| {
        let line = text.lines().find(|l| l.contains(&format!("  {key} ")));
        let line = line.unwrap_or_else(|| panic!("no {key} in {text}"));
        let words = line.rsplit_once("  (").map_or("", |(_, w)| w);
        format!(
            "{} {}",
            line.split_whitespace().next().unwrap(),
            words.trim_end_matches(')')
        )
    };
    for args in [
        &["--base", "HEAD"][..],
        &["--base", "HEAD~1", "--head", "HEAD"],
    ] {
        let impact = tyr(p, &[&["impact"], args].concat()).stdout;
        assert_eq!(row(&impact, "T-1"), "modified only a review removed");
        assert_eq!(
            row(&impact, "T-2"),
            "modified only its links and a review removed"
        );
        assert_eq!(row(&impact, "T-3"), "modified only the way it is written");
        assert_eq!(row(&impact, "T-4"), "reviewed ");
        assert_eq!(row(&impact, "T-5"), "modified review removed, text");
        let j = tyr(p, &[&["impact", "--format", "json"], args].concat()).json();
        let one = (j["changed"].as_array().unwrap().iter())
            .find(|c| c["item"]["key"] == "T-1")
            .unwrap();
        assert_eq!(one["change"], "modified", "{one}");
        assert_eq!(one["affects"], false, "{one}");
        assert_eq!(one["parts"], json!(["review removed"]), "{one}");

        let diff = tyr(p, &[&["diff"], args].concat()).stdout;
        let of = |key: &str| {
            let from = diff.find(&format!("modified  {key} ")).unwrap();
            let rest = &diff[from + 8..];
            rest[..rest.find("modified  T-").unwrap_or(rest.len())].to_string()
        };
        for (key, target) in [("T-1", "R-1"), ("T-2", "R-1"), ("T-5", "R-2")] {
            let said = of(key);
            let line = said.lines().find(|l| l.ends_with("(review removed)"));
            let line = line.unwrap_or_else(|| panic!("{said}"));
            assert!(line.starts_with("~ verifies → ") && line.contains(target));
        }
        assert!(of("T-2").contains("(reviewed)") && of("T-4").contains("(reviewed)"));
        for key in ["T-3", "T-4"] {
            assert!(!of(key).contains("review removed"), "{diff}");
        }
        let one = tyr(p, &[&["diff", "T-1", "--format", "json"], args].concat()).json();
        assert_eq!(one["items"][0]["links"][0]["change"], "unreviewed", "{one}");
        assert!(one["items"][0].get("formatting_only").is_none(), "{one}");

        let report = tyr(p, &[&["report"], args].concat()).stdout;
        for target in ["R-1", "R-2"] {
            let line = format!("- review removed: `verifies` → {target}\n");
            assert!(report.contains(&line), "{report}");
        }
        assert_eq!(report.matches("- review removed").count(), 3, "{report}");
        assert!(
            report.contains(
                "2 reviews done (2 of links without a review at the base) · **3 reviews removed**"
            ),
            "{report}"
        );
        assert_eq!(report.matches("only the way it is").count(), 1, "{report}");
        let log = tyr(p, &["log"]).stdout;
        assert_eq!(row(&log, "T-1"), "modified review removed");
        assert_eq!(row(&log, "T-2"), "modified review removed");
        assert_eq!(row(&log, "T-3"), "modified affects nothing downstream");
        assert_eq!(row(&log, "T-4"), "reviewed ");
        assert_eq!(row(&log, "T-5"), "modified review removed");
        let log = tyr(p, &["log", "-p", "T-1"]).stdout;
        assert!(log.contains("(review removed)"), "{log}");
        // The same between two commits.
        if args.len() == 2 {
            let since = tyr(p, &["report", "--since", "HEAD"]).stdout;
            let line = "| T-1 Holds. | modified | review removed | t.md:1 |";
            assert!(since.contains(line), "{since}");
            assert!(git(p, &["commit", "-qam", "Second"]));
        }
    }
    // What is no fingerprint is no review, and none was done.
    let text = read(p, "t.md");
    let (from, _) = text.rsplit_once(" reviewed=\"").unwrap();
    let rest = &text[from.len()..];
    let rest = &rest[rest.find("/>").unwrap()..];
    write_file(p, "t.md", &format!("{from} reviewed=\"yes\"{rest}"));
    let report = tyr(p, &["report", "--base", "HEAD"]).stdout;
    assert!(
        report.contains("0 reviews done · **1 review removed**"),
        "{report}"
    );
}

/// <tyr-item id="aef00b48-e5db-4d98-984a-5109cd923c60" type="integrationtest">
/// A changed rule of the model is said by `impact` in a line of its own, with the `tyr diff` of
/// the same versions, which lists it: where no item changed, for paths, and for versions named. So
/// is a definition taken from another project that changed there. A comment in the model file, and
/// a rule of a listed project that is not taken, are no change, as `diff` has it.
/// <tyr-link type="verifies" target="8b5fed53-0f6c-4d15-b009-8027e0b7913d"></tyr-link>
/// </tyr-item>
#[test]
fn impact_says_that_the_model_changed() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    if !git(top, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let lib = |values: &str, rule: &str| {
        format!(
            "id: x/lib\nvcs: git\nfield_types:\n  - {{name: level, type: enum, values: [{values}]}}\nitems:\n  - name: need\nlinks:\n  - {{name: about, from: need, to: need{rule}}}\n"
        )
    };
    let app = |rule: &str| {
        format!(
            "id: x/app\nvcs: git\nexternals:\n  - {{id: x/lib, path: ../lib, uses: {{field_types: [level]}}}}\nitems:\n  - name: req\n    fields: [{{name: level, type: level}}]\nlinks:\n  - {{name: about, from: req, to: req{rule}}}\n"
        )
    };
    write_file(top, "lib/tyr-model.yaml", &lib("low, high", ""));
    write_file(top, "app/tyr-model.yaml", &app(""));
    let text = "<tyr-item id=\"aaaaaaaa-0000-4000-8000-000000000001\" type=\"req\" level=\"low\">\nStop.\n</tyr-item>\n";
    write_file(top, "app/a/r.md", text);
    assert!(git(top, &["add", "-A"]) && git(top, &["commit", "-qm", "First"]));
    assert!(git(top, &["tag", "v1"]));
    let dir = top.join("app");

    // `args` of both commands: the line, and that `diff` with what it names lists the model.
    let said = |args: &[&str], versions: &[&str]| {
        let r = tyr(&dir, &[&["impact"], args, versions].concat());
        let words = [&["tyr", "diff"], versions].concat().join(" ");
        let line = format!("The model changed: `{words}` shows how\n");
        assert!(r.stdout.contains(&line), "{}{}", r.stdout, r.stderr);
        let json = tyr(
            &dir,
            &[&["impact", "--format", "json"], args, versions].concat(),
        )
        .json();
        assert_eq!(json["model_changed"], line.trim_end(), "{json}");
        let diff = tyr(&dir, &[&["diff", "--format", "json"], versions].concat()).json();
        assert!(!diff["model"].as_array().unwrap().is_empty(), "{diff}");
    };
    let silent = || {
        let r = tyr(&dir, &["impact"]);
        assert_eq!(r.code, 0, "{}", r.stderr);
        assert!(!r.stdout.contains("The model changed"), "{}", r.stdout);
        let json = tyr(&dir, &["impact", "--format", "json"]).json();
        assert!(json["model_changed"].is_null(), "{json}");
        let diff = tyr(&dir, &["diff", "--format", "json"]).json();
        assert!(diff["model"].is_null(), "{diff}");
    };
    silent();
    write_file(top, "app/tyr-model.yaml", &format!("# Ours.\n{}", app("")));
    silent();
    write_file(top, "app/tyr-model.yaml", &app(", review: true"));
    said(&[], &[]);
    said(&["a"], &[]);
    assert!(git(top, &["commit", "-qam", "Second"]));
    silent();
    said(&[], &["--base", "v1"]);
    said(&[], &["--base", "v1", "--head", "HEAD"]);

    // The project it takes `level` from.
    write_file(
        top,
        "lib/tyr-model.yaml",
        &lib("low, high", ", review: true"),
    );
    silent();
    write_file(top, "lib/tyr-model.yaml", &lib("low, mid, high", ""));
    said(&[], &[]);
    // Of that project, from here: the command names it.
    let r = tyr(&dir, &["impact", "--project", "x/lib"]);
    let line = "The model changed: `tyr --project x/lib diff` shows how";
    assert!(r.stdout.contains(line), "{}{}", r.stdout, r.stderr);
    let r = tyr(&dir, &["--project", "x/lib", "diff"]);
    assert!(r.stdout.contains("mid"), "{}{}", r.stdout, r.stderr);
}
