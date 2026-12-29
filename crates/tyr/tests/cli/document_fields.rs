//! A change of a document's own fields in `tyr diff`, `log`, `impact` and `report`.

use super::*;

/// A repository with `r.md`, a draft whose `domain` its two requirements' keys read and one
/// reviewed test verifies one of them, the second commit approving it with another domain;
/// the external project `lib` beside it, with a document of its own. `None` without git.
fn approved() -> Option<tempfile::TempDir> {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    let model = |more: &str| {
        format!(
            "vcs: git\nfiles:\n  - {{name: markdown, tags: hidden}}\ndocuments:\n  fields:\n    - {{name: state, type: string}}\n    - {{name: domain, type: string}}\nitems:\n  - name: req\n    fields:\n      - {{name: seq, type: string}}\n      - {{name: key, derive: '{{doc.domain}}-{{seq}}', unique: true}}\n  - name: test\n    fields: [{{name: key, type: string, unique: true}}]\nlinks:\n  - {{name: verifies, from: test, to: req, review: true}}\n{more}"
        )
    };
    let lib = "id: demo/app\nexternals:\n  - {id: demo/lib, path: ../lib}\n";
    write_file(p, "app/tyr-model.yaml", &model(lib));
    write_file(p, "lib/tyr-model.yaml", &model("id: demo/lib\n"));
    let req = |n: usize| {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" seq=\"{n}\">\nText {n}.\n</tyr-item>\n\n",
            used_id('a', n)
        )
    };
    let tag = "# Reqs\n\n<tyr-doc state=\"draft\" domain=\"WIP\"/>\n\n";
    write_file(p, "app/r.md", &format!("{tag}{}{}", req(1), req(2)));
    write_file(
        p,
        "app/t.md",
        &format!(
            "<tyr-item id=\"{}\" type=\"test\" key=\"T-1\">\nTests.\n<tyr-link type=\"verifies\" target=\"{}\"/>\n</tyr-item>\n",
            used_id('b', 1),
            used_id('a', 1)
        ),
    );
    write_file(p, "lib/l.md", tag);
    let app = p.join("app");
    assert_eq!(tyr(&app, &["review", "T-1"]).code, 0);
    for dir in ["app", "lib"] {
        let dir = p.join(dir);
        if !(git(&dir, &["init", "-q"])
            && git(&dir, &["add", "-A"])
            && git(&dir, &["commit", "-qm", "First"]))
        {
            eprintln!("git is not installed: skipped");
            return None;
        }
    }
    let r = tyr(&app, &["set", "r.md", "state=approved", "domain=BRK"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    assert!(git(&app, &["commit", "-qam", "Approve"]));
    Some(d)
}

const WORDS: &str = "domain: WIP → BRK, state: draft → approved (changes key of 2 items)";

/// <tyr-item id="f3dae105-84f7-4c6b-ad97-5c903ebfb044" type="integrationtest">
/// After a commit that sets a document's fields, `diff` shows each with its old and new
/// value and the derived field of its items with it, with `--summary` their names, and exits
/// 1 with `--exit-code`; `log` and `impact` give the values on the document's row, `impact`
/// with nothing affected, and `log` read a commit at a time lists it as read at once. JSON
/// has the document as an item of type `tyr-doc`, its path as id. The document's items are
/// not listed, and the reviewed link to one of them stays reviewed.
/// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
/// </tyr-item>
#[test]
fn an_approved_document_shows() {
    let Some(d) = approved() else { return };
    let p = d.path().join("app");
    let out = |args: &[&str]| {
        let r = tyr(&p, args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        r.stdout
    };
    let r = tyr(&p, &["diff", "-c", "HEAD", "--exit-code"]);
    assert_eq!(r.code, 1, "{}", r.stderr);
    for part in [
        "r.md",
        "draft",
        "approved",
        "WIP",
        "BRK",
        "changes key of 2 items",
    ] {
        assert!(r.stdout.contains(part), "{part}: {}", r.stdout);
    }
    let j = tyr(&p, &["diff", "-c", "HEAD", "--format", "json"]).json();
    let items = j["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{j}");
    assert_eq!(items[0]["item"]["type"], "tyr-doc");
    assert_eq!(items[0]["item"]["id"], "r.md");
    assert_eq!(
        items[0]["derived"],
        json!({"fields": ["key"], "types": ["req"], "items": 2})
    );
    let s = out(&["diff", "-c", "HEAD", "--summary"]);
    assert!(
        s.contains("r.md") && s.contains("domain") && s.contains("state"),
        "{s}"
    );
    assert!(!s.contains("approved"), "{s}");

    let s = out(&["log", "-n", "1"]);
    assert!(s.contains(WORDS), "{s}");
    let j = tyr(&p, &["log", "--format", "json"]).json();
    let changed = &j["commits"][0]["changed"];
    assert_eq!(changed.as_array().unwrap().len(), 1, "{j}");
    assert_eq!(changed[0]["fields"][1]["new"], "approved");
    let a = tyr(&p, &["log", "-n", "1", "--format", "json"]).json();
    let next = a["next"].as_str().unwrap();
    let b = tyr(&p, &["log", "-n", "1", "--next", next, "--format", "json"]).json();
    assert_eq!(b["commits"][0]["changed"], j["commits"][1]["changed"]);
    let s = out(&["log", "--field", "state", "-p"]);
    assert!(s.contains("Approve") && s.contains("First"), "{s}");

    let s = out(&["impact", "--base", "HEAD~1"]);
    assert!(s.contains(WORDS), "{s}");
    let j = tyr(&p, &["impact", "--base", "HEAD~1", "--format", "json"]).json();
    assert_eq!(j["changed"].as_array().unwrap().len(), 1, "{j}");
    assert_eq!(j["affected"], json!([]), "{j}");
    let r = tyr(&p, &["check", "--strict"]);
    assert!(!r.stdout.contains("suspect"), "{}", r.stdout);

    // Named with this project's own id.
    let j = tyr(
        &p,
        &["diff", "demo/app:r.md", "-c", "HEAD", "--format", "json"],
    )
    .json();
    assert_eq!(j["items"][0]["fields"][1]["new"], "approved", "{j}");

    // Without version control the commands say why they cannot.
    let model = read(&p, "tyr-model.yaml").replace("vcs: git", "vcs: none");
    write_file(&p, "tyr-model.yaml", &model);
    let r = tyr(&p, &["diff", "r.md"]);
    assert_eq!(r.code, 2);
    assert!(r.stderr.contains("vcs: git"), "{}", r.stderr);
}

/// <tyr-item id="04ebf216-9508-4d7c-be08-6da14fc0c155" type="integrationtest">
/// Both reports of a change list the document whose fields changed as one changed item, with
/// the old and new values, called a document, and the derived field of its items; no link is
/// made suspect. With `vcs: none` the baseline report is given as before.
/// <tyr-link type="verifies" target="81da46cc-e983-49fd-8f26-e4d2d36b19f1"></tyr-link>
/// <tyr-link type="verifies" target="2d5adbd2-4568-4b17-805c-c9b30f69d99a"></tyr-link>
/// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
/// </tyr-item>
#[test]
fn reports_list_an_approved_document() {
    let Some(d) = approved() else { return };
    let p = d.path().join("app");
    let r = tyr(&p, &["report", "--base", "HEAD~1"]);
    assert_eq!(r.code, 0, "{}", r.stderr);
    for part in [
        "(document, modified)",
        "approved",
        "BRK",
        "changes `key` of 2 items",
    ] {
        assert!(r.stdout.contains(part), "{part}: {}", r.stdout);
    }
    // A field of a document is no review.
    let log = tyr(&p, &["log"]).stdout;
    let row = log
        .lines()
        .find(|l| l.contains("modified") && l.contains("approved"));
    assert!(row.is_some_and(|l| !l.contains("review removed")), "{log}");
    let r = tyr(&p, &["report", "--since", "HEAD~1"]);
    let row = r.stdout.lines().find(|l| l.contains("draft → approved"));
    assert!(row.is_some_and(|l| l.contains("r.md")), "{}", r.stdout);
    let j = tyr(&p, &["report", "--base", "HEAD~1", "--format", "json"]).json();
    assert_eq!(j["changed"]["count"], 1, "{j}");
    assert_eq!(j["impact"]["made_suspect"]["count"], 0, "{j}");

    // Where the model gives documents no fields, no report lists one, also a new file's.
    let model = read(&p, "tyr-model.yaml");
    let (a, b) = (
        model.find("documents:").unwrap(),
        model.find("items:").unwrap(),
    );
    let model = format!("{}{}", &model[..a], &model[b..]).replace("{doc.domain}", "K");
    write_file(&p, "tyr-model.yaml", &model);
    write_file(&p, "new.md", "# New\n\n<tyr-doc state=\"draft\"/>\n");
    let j = tyr(&p, &["report", "--base", "HEAD", "--format", "json"]).json();
    assert_eq!(j["changed"]["count"], 0, "{j}");
}

/// <tyr-item id="15fc0327-a619-4e8d-8f19-7eb250d1d266" type="integrationtest">
/// A document of an external project whose field changed is listed with it, as its items are,
/// and `diff PROJECT:PATH` shows it.
/// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
/// </tyr-item>
#[test]
fn another_projects_document_shows() {
    let Some(d) = approved() else { return };
    let p = d.path().join("app");
    change(d.path(), "lib/l.md", "draft", "released");
    for args in [&["diff"][..], &["diff", "demo/lib:l.md"], &["impact"]] {
        let mut args = args.to_vec();
        args.extend(["--format", "json"]);
        let r = tyr(&p, &args);
        assert_eq!(r.code, 0, "{args:?}: {}", r.stderr);
        let j = r.json();
        let rows = match j["changed"].as_array() {
            Some(rows) => rows,
            None => j["items"].as_array().unwrap(),
        };
        assert_eq!(rows.len(), 1, "{args:?}: {j}");
        assert_eq!(rows[0]["item"]["project"], "demo/lib", "{j}");
        assert_eq!(rows[0]["item"]["file"], "l.md", "{j}");
        assert_eq!(rows[0]["fields"][0]["new"], "released", "{j}");
    }
}
