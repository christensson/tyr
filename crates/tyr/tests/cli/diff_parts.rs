//! `tyr diff` limited to parts, fields, white space or paths: what it leaves out is said.

use super::*;

const MODEL: &str = concat!(
    "id: p/own\nvcs: git\nexternals:\n  - {id: p/lib, path: lib}\n",
    "items:\n  - name: req\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: asil, type: string}\n",
    "links:\n  - {name: refines, from: req, to: req}\n",
    "documents:\n  fields: [{name: owner, type: string}]\n",
);
const LIB: &str =
    "id: p/lib\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n";

fn req(n: u32, attrs: &str, text: &str, to: &[u32]) -> String {
    let uuid = |n: u32| format!("{n:08x}-0000-4000-8000-000000000000");
    let links: String = (to.iter())
        .map(|t| format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", uuid(*t)))
        .collect();
    format!(
        "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\"{attrs}>\n{text}\n{links}</tyr-item>\n\n",
        uuid(n)
    )
}

/// A project and one in its folder, committed.
fn project(files: &[(&str, String)]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let p = d.path();
    write_file(p, "tyr-model.yaml", MODEL);
    write_file(p, "lib/tyr-model.yaml", LIB);
    for (file, text) in files {
        write_file(p, file, text);
    }
    assert!(git(p, &["init", "-q"]) && git(p, &["add", "-A"]));
    assert!(git(p, &["commit", "-qm", "First"]));
    d
}

/// <tyr-item id="2f0c7a51-8d3e-4b96-a1f4-6c5e9b7d2038" type="integrationtest">
/// A diff limited to links, a field or without white space says of an item whose text changed
/// what of it did not change and what did, also of another project's item,
/// and counts such items where it compares several, documents among them, and those that it lists too; an item that did not
/// change at all did not change. Whether something differs is told of what was asked for, and
/// `not_shown` in JSON names the parts.
/// <tyr-link type="verifies" target="f177fe2e-48e8-4a0b-8699-cf44a8a22a11"></tyr-link>
/// </tyr-item>
#[test]
fn a_limited_diff_says_what_else_changed() {
    let d = project(&[
        (
            "a.md",
            [
                req(1, " asil=\"B\"", "It shall hold.", &[]),
                req(2, "", "It shall stay.", &[1]),
                req(3, "", "It shall stand.", &[]),
            ]
            .concat(),
        ),
        (
            "owned.md",
            "<tyr-doc owner=\"ann\"/>\n\n# Owned\n".to_string(),
        ),
        ("lib/l.md", req(7, "", "It shall last.", &[])),
    ]);
    let p = d.path();
    let said = |args: &[&str]| {
        let r = tyr(p, &[&["diff", "--exit-code"], args].concat());
        assert!(r.code < 2, "{args:?}: {}", r.stderr);
        // The commit's id and the date are of this run.
        let out = r.stdout.replace(" to working tree", "");
        let at = git_out(p, &["rev-parse", "--short=8", "HEAD"]);
        (r.code, out.replace(&format!(" from {}", at.trim()), ""))
    };
    // R-1: text and asil; R-2: text and a link; R-3: white space; and R-7, of another project.
    write_file(
        p,
        "a.md",
        &[
            req(1, " asil=\"C\"", "It shall hold fast.", &[]),
            req(2, "", "It shall stay put.", &[1, 3]),
            req(3, "", "It  shall stand.", &[]),
        ]
        .concat(),
    );
    write_file(p, "owned.md", "<tyr-doc owner=\"bob\"/>\n\n# Owned\n");
    write_file(p, "lib/l.md", &req(7, "", "It shall last long.", &[]));
    for (args, want) in [
        (
            &["R-1", "--only", "links"][..],
            "No link of R-1 changed (its asil and text did).\n",
        ),
        (
            &["R-1", "--only", "links,fields", "--field", "key"],
            "No link or key of R-1 changed (its asil and text did).\n",
        ),
        (
            &["R-2", "--field", "asil"],
            "No asil of R-2 changed (its links and text did).\n",
        ),
        (
            &["R-3", "-w"],
            "Nothing of R-3 changed (its white space did).\n",
        ),
        (
            &["R-3", "-w", "--only", "text"],
            "No text of R-3 changed (its white space did).\n",
        ),
        (
            &["p/lib:R-7", "--only", "fields"],
            "No field of R-7 changed (its text did).\n",
        ),
        (
            &["owned.md", "--only", "links"],
            "No link of an item in owned.md changed.\nNot shown: 1 item, changed only in owner\n",
        ),
        (
            &["--field", "key"],
            "No key of an item changed.\n\
             Not shown: 5 items, changed only in asil, links, owner or text\n",
        ),
        (
            &["a.md", "--field", "key"],
            "No key of an item in a.md changed.\n\
             Not shown: 3 items, changed only in asil, links or text\n",
        ),
    ] {
        assert_eq!(said(args), (0, want.to_string()), "{args:?}");
    }
    let (code, links) = said(&["--only", "links"]);
    assert_eq!(code, 1);
    let end = "\nNot shown: 4 items, changed only in asil, owner or text; 1 item above changed there too\n";
    assert!(links.ends_with(end), "{links}");
    let (code, all) = said(&[]);
    assert!(code == 1 && !all.contains("Not shown"), "{all}");

    let json = |args: &[&str]| tyr(p, &[&["diff", "--format", "json"], args].concat()).json();
    let one = json(&["R-2", "--field", "asil"]);
    assert_eq!(one["items"][0]["change"], "unchanged");
    let left = serde_json::json!({"asked": ["asil"], "items": 1, "parts": {"links": 1, "text": 1}});
    assert_eq!(one["not_shown"], left);
    assert!(json(&["R-2"]).get("not_shown").is_none());

    // White space beside words that changed, in another line of the text.
    write_file(
        p,
        "a.md",
        &req(1, "", "It shall hold.\n\nAs  long as asked.", &[]),
    );
    assert!(git(p, &["commit", "-qam", "Lines"]));
    write_file(
        p,
        "a.md",
        &req(1, "", "It shall hold on.\n\nAs long as asked.", &[]),
    );
    let also = "\nNot shown: white space of 1 item above, changed too\n";
    let (code, words) = said(&["R-1", "-w"]);
    assert!(code == 1 && words.ends_with(also), "{words}");
    write_file(
        p,
        "a.md",
        &req(1, "", "It shall hold on.\n\nAs  long as asked.", &[]),
    );
    let (_, words) = said(&["R-1", "-w"]);
    assert!(!words.contains("Not shown"), "{words}");

    // Nothing changed at all.
    assert!(git(p, &["commit", "-qam", "Second"]));
    assert_eq!(
        said(&["R-1", "--only", "links"]),
        (0, "R-1 did not change.\n".to_string())
    );
    assert_eq!(
        said(&["a.md", "--only", "links"]),
        (0, "No item in a.md changed.\n".to_string())
    );
}

/// <tyr-item id="c95b1e84-2a6d-4f37-9e0b-d8f3a4c61725" type="integrationtest">
/// A diff of a folder lists an item that was moved out of it, and one that came into it.
/// <tyr-link type="verifies" target="f28bf03f-7084-4752-b655-a668bdcb5d8c"></tyr-link>
/// </tyr-item>
#[test]
fn a_diff_of_a_folder_lists_what_left_it() {
    let moved = req(1, "", "It shall hold.", &[]);
    let d = project(&[
        ("a/r.md", moved.clone() + &req(2, "", "Stays.", &[])),
        ("b/r.md", req(3, "", "Is there.", &[])),
    ]);
    let p = d.path();
    write_file(p, "a/r.md", &req(2, "", "Stays.", &[]));
    write_file(p, "b/r.md", &(req(3, "", "Is there.", &[]) + &moved));
    for folder in ["a", "b"] {
        let v = tyr(p, &["diff", folder, "--format", "json"]).json();
        let items = v["items"].as_array().unwrap();
        assert_eq!(items.len(), 1, "{folder}: {v}");
        assert_eq!(items[0]["item"]["key"], "R-1", "{folder}");
        let way = serde_json::json!({"from": "a/r.md", "to": "b/r.md"});
        assert_eq!(items[0]["moved"], way, "{folder}");
    }
}
