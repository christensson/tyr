//! A document that a form of the web UI writes into and that went meanwhile, or came.

use super::*;
use serde_json::{Value, json};

const A: &str = "11111111-1111-4111-8111-111111111111";
const B: &str = "22222222-2222-4222-8222-222222222222";

fn item(id: &str, title: &str) -> String {
    format!("<tyr-item id=\"{id}\" type=\"req\">\n\n### {title}\n\nIt turns.\n\n</tyr-item>\n")
}

/// <tyr-item id="0c1f6a52-7d0e-4b53-9a86-2f4f7c1f2d90" type="unittest">
/// A write of a form into a document it saw, `?there=`, which another program deleted
/// meanwhile, makes none: a move of several items, a new item, a chapter moved, a new one and
/// a text, each at the document's end. One into a new file, `?new=`, makes it, and writes into
/// none that another program made meanwhile. Each refusal says why and leaves every file as it
/// was; without either, as another client sends it, the file is made as ever. A document that
/// is as it was seen is written.
/// <tyr-link type="verifies" target="b83aaa98-f91c-4af6-bb1f-dcf77872eab5"></tyr-link>
/// </tyr-item>
#[tokio::test(flavor = "multi_thread")]
async fn no_form_makes_a_document_anew() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().canonicalize().unwrap();
    let model = "name: Pump\nid: demo/pump\nitems:\n  - name: req\n";
    std::fs::write(root.join("tyr-model.yaml"), model).unwrap();
    let from = format!("# A\n\n## Parts\n\n{}\n{}", item(A, "One"), item(B, "Two"));
    std::fs::write(root.join("a.md"), &from).unwrap();
    let plain = "# Plain\n\nIts text.\n";
    std::fs::write(root.join("b.md"), plain).unwrap();
    let (port, token, _, _) = serve(&root).await;
    let bearer = format!("Bearer {token}");
    let write = |op: &str, query: &str, args: &Value| {
        let path = format!("/api/v1/projects/_/ops/{op}{query}");
        let (b, body) = (bearer.clone(), args.to_string());
        blocking(move || {
            let headers = [("Authorization", &*b), ("Content-Type", "application/json")];
            let r = http(port, "POST", &path, &headers, &body);
            let v: Value = serde_json::from_str(&r.body).unwrap();
            let said = v["error"]["message"].as_str().unwrap_or_default();
            (r.status, said.to_string())
        })
    };
    let b = root.join("b.md");
    let back = || {
        std::fs::write(root.join("a.md"), &from).unwrap();
        let _ = std::fs::remove_file(&b);
    };
    for (op, done, args) in [
        ("move", "moved", json!({"items": [A, B], "to": "b.md"})),
        (
            "create",
            "written",
            json!({"type": "req", "title": "New", "file": "b.md"}),
        ),
        (
            "edit_doc",
            "moved",
            json!({"file": "a.md", "move": "Parts", "to": "b.md"}),
        ),
        (
            "edit_doc",
            "written",
            json!({"file": "b.md", "add": "## C"}),
        ),
    ] {
        back();
        let (status, said) = write(op, "?there=b.md", &args).await;
        assert_eq!(said, format!("b.md is gone: nothing {done}"), "{op}");
        assert_eq!(status, 404);
        assert!(!b.exists(), "{op}");
        // Typed as a new file, or sent by another client, it is made.
        for query in ["?new=b.md", ""] {
            assert_eq!(write(op, query, &args).await, (200, String::new()), "{op}");
            assert!(b.exists());
            back();
        }
        std::fs::write(&b, plain).unwrap();
        let (status, said) = write(op, "?new=b.md", &args).await;
        let why = "b.md is there by now: enter writes into it";
        assert_eq!((status, &*said), (409, why), "{op}");
        assert_eq!(std::fs::read_to_string(&b).unwrap(), plain);
        assert_eq!(std::fs::read_to_string(root.join("a.md")).unwrap(), from);
        let wrote = write(op, "?there=b.md", &args).await;
        assert_eq!(wrote, (200, String::new()), "{op}");
        assert!(std::fs::read_to_string(&b).unwrap().starts_with(plain));
    }
}
