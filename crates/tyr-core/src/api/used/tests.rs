//! What a write in a project says of the links of the one that opened it.

use std::path::Path;

use crate::api::{Access, Home, Workspace, ops};

const ITEM: &str = "00000001-0000-4000-8000-0000000000d1";

fn write(top: &Path, dir: &str, model: &str, text: &str) {
    std::fs::create_dir_all(top.join(dir)).unwrap();
    std::fs::write(top.join(dir).join("tyr-model.yaml"), model).unwrap();
    std::fs::write(top.join(dir).join("r.md"), text).unwrap();
}

/// Beside each other in `top`: `lib` with [`ITEM`], and `main`, whose `items` types have a
/// link type to it, and which lists it and the `others`. `lib`, opened by `main`.
fn opened(top: &Path, items: &str, others: &str, from: &str) -> Workspace {
    let req = "items:\n  - name: req\n    fields: [{name: status, type: string}]\n";
    let item = format!("<tyr-item id=\"{ITEM}\" type=\"req\">\nIt starts.\n</tyr-item>\n");
    write(top, "lib", &format!("id: lib\n{req}"), &item);
    let links =
        "links:\n  - {name: uses, from: test, to: 'lib:req', direction: up, review: true}\n";
    let model =
        format!("id: main\n{items}{links}externals:\n  - {{id: lib, path: ../lib}}\n{others}");
    write(top, "main", &model, from);
    let ws = Workspace::open(&top.join("lib"), Access::ReadWrite).unwrap();
    ws.with_home(Some(Home {
        dir: top.join("main"),
        vcs: None,
        id: "lib".into(),
        read_only: None,
    }))
}

/// An item of `main` linked to [`ITEM`], not reviewed.
fn linked(n: usize, more: &str) -> String {
    format!(
        "<tyr-item id=\"0000000{n}-0000-4000-8000-0000000000d2\" type=\"test\"{more}>\nT{n}\n         <tyr-link type=\"uses\" target=\"{ITEM}\" project=\"lib\"/>\n         </tyr-item>\n\n"
    )
}

fn run(ws: &mut Workspace, op: &str, args: serde_json::Value) -> String {
    let out = ops::find(op).unwrap().run(ws, args).unwrap();
    out.to_json()["findings"].to_string()
}

/// <tyr-item id="1d6d5410-897f-47c7-810f-9f79d9fb905d" type="unittest">
/// A write into an external reads of the project that opened it that project alone: it does
/// the same work when that one lists sixteen others as when it lists one, and names its links
/// as before.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_reads_the_opening_project_alone() {
    let d = tempfile::tempdir().unwrap();
    let work = |others: usize| {
        let top = d.path().join(others.to_string());
        let mut listed = String::new();
        for k in 1..=others {
            let items: String = (0..20)
                .map(|n| {
                    format!(
                        "<tyr-item id=\"{k:04x}{n:04x}-0000-4000-8000-0000000000d3\"                          type=\"req\">\nR{n}\n</tyr-item>\n\n"
                    )
                })
                .collect();
            write(
                &top,
                &format!("o{k}"),
                &format!("id: o{k}\nitems:\n  - name: req\n"),
                &items,
            );
            listed += &format!("  - {{id: o{k}, path: ../o{k}}}\n");
        }
        let mut ws = opened(&top, "items:\n  - name: test\n", &listed, &linked(1, ""));
        let args = serde_json::json!({"items": [ITEM], "text": "It stops."});
        let (out, made) = crate::alloc_count::allocations(|| {
            run(&mut ws, "obsolete", serde_json::json!({"item": ITEM}))
        });
        assert!(
            out.contains("[link-to-obsolete]: in project 'main'"),
            "{out}"
        );
        run(&mut ws, "set", args);
        made
    };
    let (one, many) = (work(1), work(16));
    // Each of the others lies in the model that is read: a line, not a project.
    assert!(many < one * 3 / 2, "{one} and {many} allocations");
}

/// <tyr-item id="b9c7c029-6bca-43c9-895c-6481d6ec19f9" type="unittest">
/// The project that opened an external says what its links there give also when its items need
/// a definition it takes from a third project, which is not loaded for it; and nothing when that
/// project is gone, as its own files can't be read then.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn an_opening_project_with_a_taken_definition_names_its_links() {
    let d = tempfile::tempdir().unwrap();
    let shared = "id: shared\nfield_types:\n  - {name: verdict, type: enum, values: [good, bad]}\nitems:\n  - name: req\n";
    write(d.path(), "shared", shared, "");
    let mut ws = opened(
        d.path(),
        "items:\n  - name: test\n    fields: [{name: verdict, type: verdict, required: true}]\n",
        "  - {id: shared, path: ../shared, uses: {field_types: [verdict]}}\n",
        &linked(1, " verdict=\"good\""),
    );
    let item = serde_json::json!({"item": ITEM});
    let out = run(&mut ws, "obsolete", item.clone());
    assert!(
        out.contains("[link-to-obsolete]: in project 'main'"),
        "{out}"
    );
    run(
        &mut ws,
        "obsolete",
        serde_json::json!({"item": ITEM, "undo": true}),
    );
    std::fs::remove_dir_all(d.path().join("shared")).unwrap();
    let out = run(&mut ws, "obsolete", item);
    assert!(!out.contains("in project 'main'"), "{out}");
}

/// <tyr-item id="03cdd485-82cd-497a-91ac-ded787a4a1e6" type="unittest">
/// The links a write names are those in the opening project's files at that moment, with
/// nothing read in between: one written there just now is named, one taken out is not, and a
/// delete names the one that leads nowhere.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn a_write_names_the_links_there_are_now() {
    let d = tempfile::tempdir().unwrap();
    let file = d.path().join("main").join("r.md");
    let mut ws = opened(d.path(), "items:\n  - name: test\n", "", "");
    let mut obsolete = |from: String| {
        std::fs::write(&file, from).unwrap();
        let out = run(&mut ws, "obsolete", serde_json::json!({"item": ITEM}));
        run(
            &mut ws,
            "obsolete",
            serde_json::json!({"item": ITEM, "undo": true}),
        );
        out
    };
    assert_eq!(obsolete(String::new()), "null");
    let out = obsolete(linked(1, "") + &linked(2, ""));
    assert_eq!(out.matches("link-to-obsolete").count(), 2, "{out}");
    let out = obsolete(linked(2, ""));
    assert_eq!(out.matches("link-to-obsolete").count(), 1, "{out}");
    let out = run(&mut ws, "delete", serde_json::json!({"items": [ITEM]}));
    assert!(
        out.contains("error[dangling-link]: in project 'main'"),
        "{out}"
    );
}

/// <tyr-item id="7b0b4e74-734a-49e0-acb6-2e4945aad245" type="unittest">
/// An item of an external changed in the user's editor names the link of the project that opened
/// the external that is suspect by it; the read before the edit is judged as it was.
/// <tyr-link type="verifies" target="1685da31-4904-4d08-b5df-5a878300808d"></tyr-link>
/// </tyr-item>
#[test]
fn an_edit_outside_names_the_opening_projects_link() {
    let d = tempfile::tempdir().unwrap();
    let before = opened(d.path(), "items:\n  - name: test\n", "", &linked(1, ""));
    let mut main = Workspace::open(&d.path().join("main"), Access::ReadWrite).unwrap();
    run(&mut main, "review", serde_json::json!({"items": ["."]}));
    let file = d.path().join("lib").join("r.md");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("It starts.", "It stops.")).unwrap();
    let mut now = before.clone();
    now.refresh().unwrap();
    let said = crate::api::edited::edited(&before, &now).unwrap().findings;
    let named = |l: &&String| l.contains("[suspect-link]: in project 'main'");
    assert_eq!(said.iter().filter(named).count(), 1, "{said:?}");
}
