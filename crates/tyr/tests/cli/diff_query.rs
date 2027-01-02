//! `tyr diff` limited by a query, and as release notes (ADR 0066).

use super::history::git_at;
use super::*;

const PUMP: &str = "\
vcs: git
field_types:
  - {name: option, type: enum, values: [display, radio]}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true}
      - {name: needs, type: option, multiple: true}
      - {name: owner, type: string}
documents:
  fields: [{name: needs, type: option, multiple: true}]
";

/// The pump without options.
const BASIC: &str = "type == \"req\" && (needs + doc.needs).size() == 0";

fn req(n: usize, attrs: &str, text: &str) -> String {
    format!(
        "```xml tyr\n<tyr-item id=\"{n:08}-3333-4333-8333-333333333333\" type=\"req\"{attrs}>\n```\n\n\
         ### Limit {n}\n\n{text}\n\n```xml tyr\n<tyr-field name=\"key\">R-{n}</tyr-field>\n</tyr-item>\n```\n\n"
    )
}

/// A pump with the tags `v1` and `v2`; `None` where git is not installed.
fn pump() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    if !git(p, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let write = |file: &str, tag: &str, items: &[String]| {
        std::fs::write(p.join(file), format!("# Part\n\n{tag}{}", items.concat())).unwrap();
    };
    let commit = |name: &str, date: &str| {
        assert!(git(p, &["add", "-A"]));
        assert!(git_at(p, date, &["commit", "-qm", name]) && git(p, &["tag", name]));
    };
    std::fs::write(p.join("tyr-model.yaml"), PUMP).unwrap();
    let display = "```xml tyr\n<tyr-doc needs=\"display\"/>\n```\n\n";
    write(
        "flow.md",
        "",
        &[
            req(1, "", "The pump stops within 60 ms."),
            req(2, " needs=\"radio\"", "The pump sends its state."),
            req(3, "", "The pump shows its state."),
            req(4, "", "The pump beeps."),
            req(5, " owner=\"ann\"", "The pump starts."),
        ],
    );
    write("lamp.md", display, &[req(6, "", "The lamp is lit.")]);
    commit("v1", "2026-01-05T10:00:00+0000");
    std::fs::write(
        p.join("tyr-model.yaml"),
        PUMP.replace("  fields: [", "  fields: [{name: part, type: string}, "),
    )
    .unwrap();
    write(
        "flow.md",
        "",
        &[
            req(1, "", "The pump stops within 40 ms."),
            req(2, " needs=\"radio\"", "The pump sends its state at once."),
            req(3, " needs=\"display\"", "The pump shows its state."),
            req(5, " owner=\"bo\"", "The pump starts."),
        ],
    );
    write("lamp.md", "", &[req(6, "", "The lamp is lit.")]);
    commit("v2", "2026-06-05T10:00:00+0000");
    Some(d)
}

/// <tyr-item id="4cc1b868-ab91-47b2-bb1f-328ef7edda5e" type="integrationtest">
/// `tyr diff -q` names the query first; lists what changed for a variant, also what came in
/// and went out, with the reason; and says last how many items it finds and what is not
/// shown, also where it lists nothing. JSON has the same in `query`, `found`, `left_out`,
/// and without a query none of these.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn what_changed_for_one_variant() {
    let Some(d) = pump() else { return };
    let p = d.path();
    let versions = ["--base", "v1", "--head", "v2"];
    let run = |more: &[&str]| tyr(p, &[&["diff"], &versions[..], more].concat());
    let ids = |text: &str| {
        let short = |rev: &str| git_out(p, &["rev-parse", rev])[..8].to_string();
        text.replace(&short("v1"), "<v1>")
            .replace(&short("v2"), "<v2>")
    };
    let args = [
        "-q", BASIC, "--only", "text", "--field", "needs", "--style", "words",
    ];
    let r = run(&args);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert_eq!(
        ids(&r.stdout),
        concat!(
            "<v1> 2026-01-05 v1  →  <v2> 2026-06-05 v2\n",
            "Only what this query finds in either version: ",
            "type == \"req\" && (needs + doc.needs).size() == 0\n",
            "\n",
            "modified  R-1 00000001 req  Limit 1  flow.md:4\n",
            "text\n",
            "### Limit 1\n",
            "\n",
            "The pump stops within [-60-] {+40+} ms.\n",
            "\n",
            "went out  R-3 00000003 req  Limit 3  flow.md:30\n",
            "fields\n",
            "+ needs: display\n",
            "\n",
            "removed   R-4 00000004 req  Limit 4  flow.md:43\n",
            "text\n",
            "[-### Limit 4\n",
            "\n",
            "The pump beeps.-]\n",
            "\n",
            "came in   R-6 00000006 req  Limit 6  lamp.md:4\n",
            "  not changed itself; its document: needs: display → (none)\n",
            "\n",
            "The query finds 4 items at <v1>, 3 at <v2>: 1 more, 2 fewer (1 removed)\n",
            "Not shown: 1 item it finds, changed only in owner\n",
            "Not shown: 1 req, 1 tyr-doc it does not find; 1 change of the model\n",
        )
    );
    let r = run(&["-q", "key == \"R-9\""]);
    assert_eq!(
        ids(&r.stdout).lines().skip(3).collect::<Vec<_>>(),
        [
            "No item to show.",
            "",
            "The query finds no item in either version",
            "Not shown: 5 req, 1 tyr-doc it does not find; 1 change of the model",
        ]
    );
    let j = run(&["-q", BASIC, "--format", "json", "--field", "needs"]).json();
    assert_eq!(j["query"], BASIC);
    assert_eq!(
        j["found"],
        json!({"base": 4, "head": 3, "change": {"more": 1, "new": 0, "fewer": 2, "removed": 1}})
    );
    assert_eq!(
        j["left_out"],
        json!({"types": {"req": 1, "tyr-doc": 1}, "items": 2, "parts": {"owner": 1, "text": 1}, "model": 1})
    );
    assert!(j.get("incomplete").is_none(), "{j}");
    let last = j["items"].as_array().unwrap().last().unwrap();
    assert_eq!(last["query"], "entered");
    assert_eq!(last["change"], "unchanged");
    assert_eq!(last["because"], "its document: needs: display → (none)");
    let j = run(&["--format", "json"]).json();
    let keys: Vec<&String> = j.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["base", "head", "items", "model", "vcs"]);
}

/// <tyr-item id="680fd4d6-7771-4ce6-b4de-d62d17091907" type="integrationtest">
/// A query changes nothing of `tyr diff --exit-code`: 1 when anything differs, also where
/// it finds none of it; 0 when nothing does; 1 when it could not be asked of one version,
/// which the first and the last line then say. A query with an item, and with `--tui`, is
/// refused with the reason.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_turns_no_gate_green() {
    let Some(d) = pump() else { return };
    let p = d.path();
    let code = |args: &[&str]| tyr(p, &[&["diff", "--exit-code"], args].concat()).code;
    let none = "key == \"R-9\"";
    assert_eq!(code(&["--base", "v1", "--head", "v2", "-q", none]), 1);
    assert_eq!(code(&["-c", "v2", "-q", none]), 1);
    assert_eq!(code(&["-q", none]), 0);
    // As without the query: the links did not change.
    let links = ["--base", "v1", "--head", "v2", "--only", "links", "lamp.md"];
    assert_eq!(code(&links), code(&[&links[..], &["-q", none]].concat()));

    // Only the new model has the field: nothing says that nothing changed.
    let args = ["--base", "v1", "--head", "v2", "-q", "doc.part == \"x\""];
    assert_eq!(code(&args), 1);
    let r = tyr(p, &[&["diff"], &args[..]].concat());
    let lines: Vec<&str> = r.stdout.lines().collect();
    let says = "Incomplete: this project cannot be asked at v1: 'part' is no field of documents";
    assert!(lines[0].starts_with(says), "{}", r.stdout);
    assert_eq!(lines.last(), lines.first(), "{}", r.stdout);

    let r = tyr(p, &["diff", "R-1", "-q", BASIC]);
    assert_eq!(r.code, 2);
    assert!(
        r.stderr.contains("an item or a query, not both"),
        "{}",
        r.stderr
    );
    if cfg!(feature = "tui") {
        let r = tyr(p, &["diff", "-q", BASIC, "--tui"]);
        assert_eq!(r.code, 2);
        assert!(r.stderr.contains("limited by a query yet"), "{}", r.stderr);
    }
}

/// <tyr-item id="cf8ff7d6-6eaa-42c5-95d4-9561a66974ac" type="integrationtest">
/// `tyr diff --markdown` writes a draft of release notes: new, changed with marked words, now
/// applies and no longer applies, each with its reason; the command and what is left out in
/// comments, which nothing in a query ends, also an item that only moved; what is incomplete where a
/// reader sees it. Without a query it is of all items; an item, links, JSON and
/// `--exit-code` are refused.
/// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn release_notes_as_markdown() {
    let Some(d) = pump() else { return };
    let p = d.path();
    let versions = ["--base", "v1", "--head", "v2", "--markdown"];
    let run = |more: &[&str]| tyr(p, &[&["diff"], &versions[..], more].concat());
    let short = |rev: &str| git_out(p, &["rev-parse", rev])[..8].to_string();
    let r = run(&["-q", BASIC, "--field", "needs"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    let text = r
        .stdout
        .replace(&short("v1"), "<v1>")
        .replace(&short("v2"), "<v2>");
    let query =
        tyr_core::shell::command_here("-q 'type == \"req\" && (needs + doc.needs).size() == 0'");
    assert_eq!(
        text,
        concat!(
            "<!--\n",
            "A draft of release notes, to be edited. It is no evidence: `tyr report` makes that.\n",
            "Made by: tyr diff --base v1 --head v2 --markdown ",
            "QUERY --field needs\n",
            "-->\n\n",
            "# Changes from v1 to v2\n\n",
            "## Changed\n\n",
            "### Limit 1 (R-1)\n\n",
            "> The pump stops within <del>60</del> <ins>40</ins> ms.\n\n",
            "## Now applies\n\n",
            "### Limit 6 (R-6)\n\n",
            "- its document: needs: display → (none)\n\n",
            "## No longer applies\n\n",
            "### Limit 3 (R-3)\n\n",
            "- `needs`: + `display`\n\n",
            "### Limit 4 (R-4)\n\n",
            "- removed\n\n",
            "<!--\n",
            "The query finds 4 items at <v1>, 3 at <v2>: 1 more, 2 fewer (1 removed)\n",
            "Not shown: 1 item it finds, changed only in owner\n",
            "Not shown: 1 req, 1 tyr-doc it does not find; 1 change of the model\n",
            "-->\n",
        )
        .replace("QUERY", &query)
    );
    // Of all items: nothing applies anew, and what is not shown is still counted.
    let r = run(&[]);
    assert!(!r.stdout.contains("applies\n\n### Limit 6"), "{}", r.stdout);
    let counted = "Not shown: 2 items it finds, changed only in needs or owner";
    assert!(r.stdout.contains(counted), "{}", r.stdout);
    // Nothing in a query ends a comment early.
    let r = run(&["-q", "key == \"--> <b>\""]);
    assert!(r.stdout.contains("No change to tell of."), "{}", r.stdout);
    assert_eq!(r.stdout.matches("-->").count(), 2, "{}", r.stdout);
    // What could not be asked stands outside the comments.
    let r = run(&["-q", "doc.part == \"x\""]);
    let outside = r
        .stdout
        .split("-->")
        .nth(1)
        .unwrap()
        .split("<!--")
        .next()
        .unwrap();
    assert!(
        outside.contains("> **Incomplete:** this project"),
        "{}",
        r.stdout
    );

    // Of a new item, what the draft does not show is named: it needs an option.
    let new = req(7, " needs=\"radio\"", "The pump rings.");
    std::fs::write(p.join("ring.md"), format!("# Ring\n\n{new}")).unwrap();
    let r = tyr(p, &["diff", "--markdown"]);
    assert!(
        r.stdout.contains("## New\n\n### Limit 7 (R-7)")
            && r.stdout.contains("Not shown of new items: needs (1)\n"),
        "{}",
        r.stdout
    );
    std::fs::remove_file(p.join("ring.md")).unwrap();

    // An item that only moved is named, not shown.
    std::fs::rename(p.join("lamp.md"), p.join("light.md")).unwrap();
    let r = tyr(p, &["diff", "--markdown"]);
    assert!(
        r.stdout
            .contains("Not shown: moved, or only written in another way: R-6\n")
            && !r.stdout.contains("Nothing else changed"),
        "{}",
        r.stdout
    );

    for (more, says) in [
        (&["R-1"][..], "not an item"),
        (&["--only", "links"], "show no links"),
        (&["--format", "json"], "--markdown writes text"),
        (&["--exit-code"], "cannot be used with"),
    ] {
        let r = run(more);
        assert_eq!(r.code, 2, "{more:?}");
        assert!(r.stderr.contains(says), "{}", r.stderr);
    }
}

/// <tyr-item id="302c3f90-8094-41d3-8cba-0006ef8109fa" type="integrationtest">
/// A new item that took a sentence of another one says so in the text of `tyr diff`, in its JSON
/// (`stood_in`), under the commit in `tyr log -p` and in the release notes; by a query that
/// does not find the other item the notes don't name it.
/// <tyr-link type="verifies" target="f39cc46e-bcc4-4c8a-99b4-a5cb12b21b5b"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_requirement_names_the_old_one() {
    let Some(d) = pump() else { return };
    let p = d.path();
    assert!(git(p, &["checkout", "-q", "--", "."]));
    let ring = "The bell shall ring until the door of the pump room is closed.";
    let file = |text: &str| std::fs::write(p.join("ring.md"), text).unwrap();
    let both = format!("The bell is red. {ring}");
    file(&req(20, "", &both));
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "bell"]));
    file(&format!(
        "{}{}",
        req(20, "", "The bell is red."),
        req(21, "", ring)
    ));
    let words = "its text stood in R-20";
    let run = |a: &[&str]| tyr(p, a).stdout;
    let text = run(&["diff"]);
    assert!(text.contains(&format!("\n  {words}\n")), "{text}");
    let json: serde_json::Value =
        serde_json::from_str(&run(&["diff", "R-21", "--format", "json"])).unwrap();
    let stood = &json["items"][0]["stood_in"];
    assert_eq!(stood["whole"], true, "{json}");
    assert_eq!(stood["items"][0]["key"], "R-20", "{json}");
    let notes = run(&["diff", "--markdown"]);
    let new = format!("(R-21)\n\n- {words}\n\n");
    assert!(notes.contains(&new), "{notes}");
    let notes = run(&["diff", "--markdown", "-q", "key == \"R-21\""]);
    assert!(notes.contains("(R-21)\n\n"), "{notes}");
    assert!(!notes.contains("R-20"), "{notes}");
    assert!(git(p, &["add", "-A"]) && git(p, &["commit", "-qm", "split"]));
    let log = run(&["log", "-p", "-n", "1"]);
    assert!(log.contains(words), "{log}");
}

/// <tyr-item id="cf86a2e4-ce1e-4ed7-9769-4d5a7da660d1" type="integrationtest">
/// A list asked with a yes or no used as a list is refused with exit status 2 and what to
/// write, also its count and a change by query, which writes nothing. An old version whose
/// model has such an exception still opens and is compared with, and `check` reports it once.
/// <tyr-link type="verifies" target="16ddf475-ce61-4183-b342-3f1a4a5dfb4d"></tyr-link>
/// </tyr-item>
#[test]
fn a_yes_or_no_used_as_a_list_is_refused_and_an_old_slip_read() {
    let d = tempfile::tempdir().unwrap();
    let dir = common::real_path(d.path());
    if !git(&dir, &["init", "-q"]) {
        eprintln!("git is not installed: skipped");
        return;
    }
    let case = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../validation/cases")
        .join("invalid-query-list");
    let model = std::fs::read_to_string(case.join("tyr-model.yaml")).unwrap();
    std::fs::write(dir.join("tyr-model.yaml"), format!("vcs: git\n{model}")).unwrap();
    std::fs::copy(case.join("r.md"), dir.join("r.md")).unwrap();
    for args in [&["add", "-A"][..], &["commit", "-qm", "The slip"]] {
        assert!(git(&dir, args));
    }
    let slip = "type == \"req\" && linked_from(\"reviews\").size() > 0";
    for args in [
        &["list", "-q", slip][..],
        &["list", "-q", slip, "--count"],
        &["set", "-q", slip, "key=R-9"],
    ] {
        let r = tyr(&dir, args);
        assert_eq!((r.code, r.stdout.as_str()), (2, ""), "{args:?}");
        let want = "error: linked_from(\"reviews\") is true or false, not a list or an item: write it alone";
        assert!(r.stderr.contains(want), "{}", r.stderr);
    }
    let fixed = model
        .replace(
            "linked_from(\"reviews\").size() > 0",
            "linked_from(\"reviews\")",
        )
        .replace(
            "linked_from(\"verifies\") == 1",
            "linked_from(\"verifies\")",
        )
        .replace(
            "!linked_from(\"verifies\") != size(links)",
            "!linked_from(\"verifies\")",
        );
    std::fs::write(dir.join("tyr-model.yaml"), format!("vcs: git\n{fixed}")).unwrap();
    let text = std::fs::read_to_string(dir.join("r.md")).unwrap();
    let text = text.replace("The test of R-3.", "The one test of R-3.");
    std::fs::write(dir.join("r.md"), text).unwrap();
    let r = tyr(&dir, &["check"]);
    assert_eq!(
        r.stdout.matches("[invalid-query]").count(),
        1,
        "{}",
        r.stdout
    );
    let r = tyr(&dir, &["diff", "--base", "HEAD"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(r.stdout.contains("T-3"), "{}", r.stdout);
}
